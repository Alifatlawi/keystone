//! Linear time history analysis.
//!
//! **Modal superposition.** Each mode obeys q̈ + 2ζω q̇ + ω² q = p(t) with
//! p = φᵀF(t) for pattern loads and p = -Γ_d · a_g(t) for a ground acceleration
//! in direction d (mass-normalised modes, so the displacements are relative to
//! the ground). Loads are sampled at the output times and taken as linear within
//! each step; for such loading the step is integrated exactly, by the
//! exponential of the augmented state matrix of (q, v, p, dp/dt). The result is
//! therefore exact for any step size, given the sampled load.
//!
//! **Direct integration.** The full system M ü + C u̇ + K u = F(t) with Rayleigh
//! damping C = a0·M + a1·K is advanced by the Newmark family (γ, β) with the
//! Hilber-Hughes-Taylor α modification, using one factorisation of the
//! effective stiffness (1+α)(1 + a1·c1)·K + (c0 + (1+α)·a0·c1)·M.
//!
//! **Recovery.** Every recovered quantity is linear in the joint displacements
//! and the applied loads. Each step's full result vector (the order of
//! [`StaticResult::flatten`]) is the displacement response plus, for pattern
//! loads, f(t) times the pattern's "locked" response (its fixed-end forces with
//! all joints held). Modal superposition sums the stored mode shape results;
//! direct integration recovers element forces from the displacements of every
//! step. The envelope of each value over all steps (and the initial state) is
//! kept, together with joint displacement and base reaction histories.
//!
//! Reactions come from element forces, so for a ground acceleration they are
//! the elastic forces of the relative motion (as for response spectrum cases);
//! damping forces are not included.

use crate::elements::frame::{Mat12, Vec12};
use crate::error::AnalysisError;
use crate::results::*;
use super::prepared::Prepared;
use keystone_core::*;
use nalgebra::{DMatrix, DVector};
use rayon::prelude::*;
use nalgebra::Matrix4;

/// Newmark / HHT-α parameters and Rayleigh damping of a direct integration case.
#[derive(Debug, Clone, Copy)]
pub(super) struct Newmark {
    pub gamma: f64,
    pub beta: f64,
    pub alpha: f64,
    pub damping: RayleighDamping,
}

/// Exact one-step propagator of q̈ + 2ζω q̇ + ω² q = p(t) for p linear within
/// the step: [q1, v1] = A·[q0, v0] + B·[p0, p1].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ExactStep {
    a: [[f64; 2]; 2],
    b: [[f64; 2]; 2],
}

/// exp(S) of a 4 × 4 matrix by scaling and squaring of the Taylor series.
fn expm4(s: &Matrix4<f64>) -> Matrix4<f64> {
    let norm = (0..4)
        .map(|i| (0..4).map(|j| s[(i, j)].abs()).sum::<f64>())
        .fold(0.0, f64::max);
    let squarings = if norm > 1.0 {
        norm.log2().ceil() as i32
    } else {
        0
    };
    let x = s / 2f64.powi(squarings);
    let mut term = Matrix4::identity();
    let mut sum = Matrix4::identity();
    for k in 1..=24 {
        term = term * x / k as f64;
        sum += term;
    }
    for _ in 0..squarings {
        sum = sum * sum;
    }
    sum
}

impl ExactStep {
    /// `omega` > 0 (rad/s), `zeta` ≥ 0 (any value), step `h` > 0.
    pub fn new(omega: f64, zeta: f64, h: f64) -> Self {
        // Balanced state y = [ω q, v, p/ω, (p1 - p0)/ω] gives y' = S y / h with
        // entries of order ω h, so the exponential is well scaled.
        let t = omega * h;
        #[rustfmt::skip]
        let s = Matrix4::new(
            0.0, t, 0.0, 0.0,
            -t, -2.0 * zeta * t, t, 0.0,
            0.0, 0.0, 0.0, 1.0,
            0.0, 0.0, 0.0, 0.0,
        );
        let e = expm4(&s);
        let w = omega;
        Self {
            a: [[e[(0, 0)], e[(0, 1)] / w], [e[(1, 0)] * w, e[(1, 1)]]],
            b: [
                [(e[(0, 2)] - e[(0, 3)]) / (w * w), e[(0, 3)] / (w * w)],
                [(e[(1, 2)] - e[(1, 3)]) / w, e[(1, 3)] / w],
            ],
        }
    }

    #[inline]
    pub fn step(&self, q: f64, v: f64, p0: f64, p1: f64) -> (f64, f64) {
        (
            self.a[0][0] * q + self.a[0][1] * v + self.b[0][0] * p0 + self.b[0][1] * p1,
            self.a[1][0] * q + self.a[1][1] * v + self.b[1][0] * p0 + self.b[1][1] * p1,
        )
    }
}

/// Envelope and history accumulator over the output times.
struct Recorder {
    max: Vec<f64>,
    min: Vec<f64>,
    joints: Vec<usize>,
    histories: Vec<Vec<[f64; 6]>>,
    base: Vec<[f64; 6]>,
}

impl Recorder {
    fn new(len: usize, joints: Vec<usize>, steps: usize) -> Self {
        Self {
            max: vec![f64::NEG_INFINITY; len],
            min: vec![f64::INFINITY; len],
            histories: joints
                .iter()
                .map(|_| Vec::with_capacity(steps + 1))
                .collect(),
            joints,
            base: Vec::with_capacity(steps + 1),
        }
    }

    fn record(&mut self, v: &[f64]) {
        for ((hi, lo), &x) in self.max.iter_mut().zip(self.min.iter_mut()).zip(v) {
            *hi = hi.max(x);
            *lo = lo.min(x);
        }
        for (h, &j) in self.histories.iter_mut().zip(&self.joints) {
            h.push(v[6 * j..6 * j + 6].try_into().unwrap());
        }
        self.base.push(v[v.len() - 6..].try_into().unwrap());
    }

    fn finish(
        self,
        template: &StaticResult,
        joint_ids: &[JointId],
        times: Vec<f64>,
    ) -> TimeHistoryResult {
        let mut max = template.with_values(&self.max);
        let mut min = template.with_values(&self.min);
        max.clean_roundoff(1e-9);
        min.clean_roundoff(1e-9);
        TimeHistoryResult {
            max,
            min,
            times,
            joint_histories: self
                .joints
                .iter()
                .map(|&j| joint_ids[j])
                .zip(self.histories)
                .collect(),
            base_reaction_history: self.base,
        }
    }
}

/// A pattern load prepared for time history analysis.
struct PatternLoad {
    /// Equivalent joint loads (global, joint space).
    joint: Vec<[f64; 6]>,
    /// Flattened response with every joint held fixed (fixed-end forces only).
    locked: Vec<f64>,
}

impl Prepared<'_> {
    /// f(t)·scale (times g for ground accelerations) of every load at every output time.
    fn th_samples(
        &self,
        case: &str,
        loads: &[TimeHistoryLoad],
        steps: usize,
        dt: f64,
    ) -> Result<Vec<Vec<f64>>, AnalysisError> {
        loads
            .iter()
            .map(|l| {
                let f = self.model.time_functions.get(l.function).ok_or_else(|| {
                    AnalysisError::TimeHistory(format!("case '{case}': missing time function"))
                })?;
                let factor = match l.source {
                    TimeHistorySource::GroundAcceleration { .. } => l.scale * GRAVITY,
                    TimeHistorySource::Pattern(_) => l.scale,
                };
                Ok((0..=steps)
                    .map(|n| f.value(n as f64 * dt) * factor)
                    .collect())
            })
            .collect()
    }

    fn th_pattern(
        &self,
        pattern: PatternId,
        axial: &[f64],
        warnings: &mut Vec<Message>,
        case: &str,
    ) -> PatternLoad {
        let nj = self.node_count();
        let mut loads = self.case_loads(
            &[PatternFactor {
                pattern,
                factor: 1.0,
            }],
            warnings,
            case,
        );
        if loads.prescribed.iter().flatten().any(|&v| v != 0.0) {
            warnings.push(
                Message::warning(format!("Case '{case}': imposed support displacements are not applied in time history analysis"))
                    .cause("a load pattern of the case contains joint displacements")
                    .help("Analyse the displacements in a static case, or remove them from the pattern used here.")
                    .open(Topic::LoadCases),
            );
            loads.prescribed = vec![[0.0; 6]; nj];
        }
        let mut joint = loads.joint.clone();
        let mut end_forces = vec![Vec12::zeros(); self.elements.len()];
        for (e, el) in self.elements.iter().enumerate() {
            if loads.elements[e].is_empty() {
                continue;
            }
            let (_, f0) = el.local_matrices(axial[e], &loads.elements[e]);
            let fg = -(el.transformation().transpose() * f0);
            for (n, &j) in self.element_joints[e].iter().enumerate() {
                for d in 0..6 {
                    joint[j][d] += fg[6 * n + d];
                }
            }
            end_forces[e] = f0;
        }
        let mut shell_forces: Vec<DVector<f64>> = self
            .shell_joints
            .iter()
            .map(|j| DVector::zeros(6 * j.len()))
            .collect();
        for (s, shell) in self.shells.iter().enumerate() {
            if loads.shells[s].is_empty() {
                continue;
            }
            let (_, f0) = shell.local_matrices(&loads.shells[s]);
            let fg = -(shell.transformation().transpose() * &f0);
            for (n, &j) in self.shell_joints[s].iter().enumerate() {
                for d in 0..6 {
                    joint[j][d] += fg[6 * n + d];
                }
            }
            shell_forces[s] = f0;
        }
        let zero = vec![[0.0; 6]; nj];
        let locked = self
            .recover_raw(&zero, &end_forces, &shell_forces, &loads, axial)
            .flatten();
        PatternLoad { joint, locked }
    }

    /// Maps a joint-space vector onto the equations (Tᵀ v).
    fn to_equations(&self, v: &[[f64; 6]]) -> Vec<f64> {
        let mut out = vec![0.0; self.neq];
        for (j, vals) in v.iter().enumerate() {
            for d in 0..6 {
                if vals[d] != 0.0 {
                    for (p, c) in self.dof[j][d].terms() {
                        out[p] += c * vals[d];
                    }
                }
            }
        }
        out
    }

    /// Joints whose displacement histories are kept (indices into `joint_ids`).
    fn history_joints(
        &self,
        case: &str,
        loads: &[TimeHistoryLoad],
        steps: usize,
        warnings: &mut Vec<Message>,
    ) -> Vec<usize> {
        let nj = self.joint_ids.len();
        let budget = (TimeHistoryResult::HISTORY_BUDGET / (steps + 1)).max(1);
        if nj <= budget {
            return (0..nj).collect();
        }
        let patterns: Vec<PatternId> = loads
            .iter()
            .filter_map(|l| match l.source {
                TimeHistorySource::Pattern(p) => Some(p),
                TimeHistorySource::GroundAcceleration { .. } => None,
            })
            .collect();
        let loaded: std::collections::HashSet<JointId> = self
            .model
            .joint_loads
            .iter()
            .filter(|l| patterns.contains(&l.pattern))
            .map(|l| l.joint)
            .collect();
        let free = |j: usize| {
            !self.model.joints[self.joint_ids[j]]
                .restraint
                .iter()
                .all(|&r| r)
        };
        let priority = |j: usize| {
            let jid = self.joint_ids[j];
            loaded.contains(&jid) || self.model.joints[jid].mass.iter().any(|&m| m > 0.0)
        };
        let mut chosen: Vec<usize> = (0..nj).filter(|&j| free(j) && priority(j)).collect();
        chosen.extend((0..nj).filter(|&j| free(j) && !priority(j)));
        chosen.truncate(budget);
        chosen.sort_unstable();
        warnings.push(
            Message::info(format!(
                "Case '{case}': displacement histories are kept for {} of {nj} joints (memory limit); envelopes cover every joint",
                chosen.len()
            ))
            .help("Plots of other joints are not available; fewer time steps keep more joints."),
        );
        chosen
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn time_history_modal(
        &self,
        case: &str,
        modal: &ModalResult,
        axial: &[f64],
        loads: &[TimeHistoryLoad],
        damping: f64,
        steps: usize,
        dt: f64,
        warnings: &mut Vec<Message>,
    ) -> Result<TimeHistoryResult, AnalysisError> {
        let first = modal.modes.first().ok_or_else(|| {
            AnalysisError::TimeHistory(format!("case '{case}': the modal case produced no modes"))
        })?;
        let samples = self.th_samples(case, loads, steps, dt)?;
        for d in 0..3 {
            let used = loads
                .iter()
                .any(|l| l.source == TimeHistorySource::GroundAcceleration { direction: d });
            let captured = modal.modes.last().map_or(0.0, |m| m.cumulative_ratio[d]);
            if used && modal.total_mass[d] > 0.0 && captured < 0.9 {
                warnings.push(
                    Message::warning(format!(
                        "Case '{case}': the modes capture only {:.0} % of the mass in {}",
                        100.0 * captured,
                        ["X", "Y", "Z"][d]
                    ))
                    .cause("the modal case has too few modes for this direction")
                    .help("Request more modes in the modal case until about 90 % of the mass participates.")
                    .open(Topic::LoadCases),
                );
            }
        }

        // Pattern loads: joint-space vectors and locked responses.
        let mut patterns: Vec<Option<PatternLoad>> = Vec::with_capacity(loads.len());
        for l in loads {
            patterns.push(match l.source {
                TimeHistorySource::Pattern(p) => Some(self.th_pattern(p, axial, warnings, case)),
                TimeHistorySource::GroundAcceleration { .. } => None,
            });
        }

        // Modal force coefficient of each load in each mode.
        let coeff: Vec<Vec<f64>> = modal
            .modes
            .iter()
            .map(|mode| {
                loads
                    .iter()
                    .zip(&patterns)
                    .map(|(l, pat)| match (l.source, pat) {
                        (TimeHistorySource::GroundAcceleration { direction }, _) => {
                            -mode.participation_factor[direction]
                        }
                        (TimeHistorySource::Pattern(_), Some(p)) => self
                            .node_displacements(&mode.shape)
                            .iter()
                            .zip(&p.joint)
                            .map(|(phi, f)| phi.iter().zip(f).map(|(a, b)| a * b).sum::<f64>())
                            .sum(),
                        _ => 0.0,
                    })
                    .collect()
            })
            .collect();

        // Modal coordinates at every output time.
        let mut skipped = 0;
        let q: Vec<Vec<f64>> = modal
            .modes
            .iter()
            .zip(&coeff)
            .map(|(mode, c)| {
                let omega = mode.circular_frequency;
                let mut out = vec![0.0; steps + 1];
                if !(omega > 0.0) || !omega.is_finite() {
                    skipped += 1;
                    return out;
                }
                let force = |n: usize| c.iter().zip(&samples).map(|(c, g)| c * g[n]).sum::<f64>();
                let stepper = ExactStep::new(omega, damping, dt);
                let (mut qn, mut vn) = (0.0, 0.0);
                let mut p0 = force(0);
                for n in 0..steps {
                    let p1 = force(n + 1);
                    (qn, vn) = stepper.step(qn, vn, p0, p1);
                    out[n + 1] = qn;
                    p0 = p1;
                }
                out
            })
            .collect();
        if skipped > 0 {
            warnings.push(
                Message::warning(format!("Case '{case}': {skipped} mode(s) with zero frequency were left out"))
                    .cause("a mechanism or a free part of the structure (rigid-body modes)")
                    .help("Check the supports and releases; Analyze › Check model… finds unconnected parts.")
                    .open(Topic::ModelCheck),
            );
        }

        let shapes: Vec<Vec<f64>> = modal.modes.iter().map(|m| m.shape.flatten()).collect();
        let len = shapes[0].len();
        let joints = self.history_joints(case, loads, steps, warnings);
        let mut rec = Recorder::new(len, joints, steps);
        let mut v = vec![0.0; len];
        const CHUNK: usize = 4096;
        for n in 0..=steps {
            v.par_chunks_mut(CHUNK).enumerate().for_each(|(c, chunk)| {
                let off = c * CHUNK;
                chunk.fill(0.0);
                for (shape, qk) in shapes.iter().zip(&q) {
                    let a = qk[n];
                    if a != 0.0 {
                        for (x, s) in chunk.iter_mut().zip(&shape[off..]) {
                            *x += a * s;
                        }
                    }
                }
                for (pat, g) in patterns.iter().zip(&samples) {
                    if let Some(p) = pat {
                        if g[n] != 0.0 {
                            for (x, s) in chunk.iter_mut().zip(&p.locked[off..]) {
                                *x += g[n] * s;
                            }
                        }
                    }
                }
            });
            rec.record(&v);
        }
        let times = (0..=steps).map(|n| n as f64 * dt).collect();
        Ok(rec.finish(&first.shape, &self.joint_ids, times))
    }

    pub(super) fn time_history_direct(
        &self,
        case: &str,
        loads: &[TimeHistoryLoad],
        params: Newmark,
        steps: usize,
        dt: f64,
        warnings: &mut Vec<Message>,
    ) -> Result<TimeHistoryResult, AnalysisError> {
        let Newmark {
            gamma,
            beta,
            alpha,
            damping,
        } = params;
        if 2.0 * beta < gamma {
            warnings.push(
                Message::warning(format!("Case '{case}': Newmark parameters with 2·β < γ are only conditionally stable"))
                    .help("Use β ≥ γ/2 (for example γ = 0.5, β = 0.25), or a time step well below the shortest period of interest.")
                    .open(Topic::LoadCases),
            );
        }
        let samples = self.th_samples(case, loads, steps, dt)?;
        let zero_axial = vec![0.0; self.elements.len()];
        let k = self.assemble_stiffness(&zero_axial, None)?;
        let mass = self.mass_vector(warnings);
        if mass.iter().all(|&m| m == 0.0) {
            warnings.push(
                Message::warning(format!("Case '{case}': the model has no mass, so the response is quasi-static"))
                    .cause("the mass source takes no self mass and no load patterns, or the materials have zero mass density")
                    .help("Set the mass source or give the materials a mass per volume.")
                    .open(Topic::AnalysisOptions),
            );
        }
        let neq = self.neq;

        // Load vectors on the equations.
        let influence = self.influence();
        let mut vectors: Vec<Vec<f64>> = Vec::with_capacity(loads.len());
        let mut locked: Vec<Option<Vec<f64>>> = Vec::with_capacity(loads.len());
        for l in loads {
            match l.source {
                TimeHistorySource::GroundAcceleration { direction } => {
                    vectors.push(
                        mass.iter()
                            .zip(&influence[direction])
                            .map(|(m, r)| -m * r)
                            .collect(),
                    );
                    locked.push(None);
                }
                TimeHistorySource::Pattern(p) => {
                    let pl = self.th_pattern(p, &zero_axial, warnings, case);
                    vectors.push(self.to_equations(&pl.joint));
                    locked.push(Some(pl.locked));
                }
            }
        }
        let force = |n: usize| -> Vec<f64> {
            let mut f = vec![0.0; neq];
            for (b, g) in vectors.iter().zip(&samples) {
                if g[n] != 0.0 {
                    f.iter_mut().zip(b).for_each(|(fi, bi)| *fi += g[n] * bi);
                }
            }
            f
        };

        // Integration constants and the effective stiffness.
        let h = dt;
        let a0c = 1.0 / (beta * h * h);
        let a1c = gamma / (beta * h);
        let a2c = 1.0 / (beta * h);
        let a3c = 1.0 / (2.0 * beta) - 1.0;
        let a4c = gamma / beta - 1.0;
        let a5c = h * (gamma / (2.0 * beta) - 1.0);
        let (cm, ck) = (damping.mass_coeff, damping.stiffness_coeff);
        let mut keff = k.clone();
        keff.scale((1.0 + alpha) * (1.0 + a1c * ck));
        let mass_factor = a0c + (1.0 + alpha) * a1c * cm;
        for (i, &m) in mass.iter().enumerate() {
            if m != 0.0 {
                keff.add(i, i, mass_factor * m);
            }
        }
        let keff = self.factor_checked(keff, &mut Vec::new(), false)?;

        // Displacement recovery: element stiffness in local axes, no span loads.
        let empty = self.empty_loads();
        let frame_k: Vec<Mat12> = self
            .elements
            .par_iter()
            .enumerate()
            .map(|(e, el)| el.local_matrices(0.0, &empty.elements[e]).0)
            .collect();
        let shell_k: Vec<DMatrix<f64>> = self
            .shells
            .par_iter()
            .enumerate()
            .map(|(s, sh)| sh.local_matrices(&empty.shells[s]).0)
            .collect();
        let respond = |x: &[f64], n: usize| -> Vec<f64> {
            let displacements: Vec<[f64; 6]> = (0..self.node_count())
                .map(|j| {
                    std::array::from_fn(|d| {
                        if self.dof[j][d].n > 0 {
                            self.dof[j][d].value(x)
                        } else {
                            0.0
                        }
                    })
                })
                .collect();
            let end_forces: Vec<Vec12> = frame_k
                .par_iter()
                .enumerate()
                .map(|(e, km)| km * self.local_displacements(e, &displacements))
                .collect();
            let shell_forces: Vec<DVector<f64>> = shell_k
                .par_iter()
                .enumerate()
                .map(|(s, km)| km * self.shell_local_displacements(s, &displacements))
                .collect();
            let mut v = self
                .recover_raw(&displacements, &end_forces, &shell_forces, &empty, &zero_axial)
                .flatten();
            for (lk, g) in locked.iter().zip(&samples) {
                if let Some(r) = lk {
                    if g[n] != 0.0 {
                        v.iter_mut().zip(r).for_each(|(vi, ri)| *vi += g[n] * ri);
                    }
                }
            }
            v
        };

        let mut u = vec![0.0; neq];
        let mut v = vec![0.0; neq];
        let mut f0 = force(0);
        // Starting at rest: M a = F(0) on the DOFs that carry mass.
        let mut a: Vec<f64> = f0
            .iter()
            .zip(&mass)
            .map(|(f, m)| if *m > 0.0 { f / m } else { 0.0 })
            .collect();

        let first = respond(&u, 0);
        let joints = self.history_joints(case, loads, steps, warnings);
        let mut rec = Recorder::new(first.len(), joints, steps);
        rec.record(&first);
        let template = self.recover_raw(
            &vec![[0.0; 6]; self.node_count()],
            &vec![Vec12::zeros(); self.elements.len()],
            &self
                .shell_joints
                .iter()
                .map(|j| DVector::zeros(6 * j.len()))
                .collect::<Vec<_>>(),
            &empty,
            &zero_axial,
        );

        let mut w = vec![0.0; neq];
        let mut tmp = vec![0.0; neq];
        for n in 0..steps {
            let f1 = force(n + 1);
            for i in 0..neq {
                w[i] = (1.0 + alpha) * (a4c * v[i] + a5c * a[i]) + alpha * v[i];
                tmp[i] = u[i] - ck * w[i];
            }
            let ku = k.multiply(&tmp);
            let mut du: Vec<f64> = (0..neq)
                .map(|i| {
                    let fa = (1.0 + alpha) * f1[i] - alpha * f0[i];
                    fa - ku[i] + mass[i] * (a2c * v[i] + a3c * a[i] + cm * w[i])
                })
                .collect();
            keff.solve(&mut du);
            for i in 0..neq {
                let a_new = a0c * du[i] - a2c * v[i] - a3c * a[i];
                v[i] += h * ((1.0 - gamma) * a[i] + gamma * a_new);
                a[i] = a_new;
                u[i] += du[i];
            }
            f0 = f1;
            rec.record(&respond(&u, n + 1));
        }
        let times = (0..=steps).map(|n| n as f64 * dt).collect();
        Ok(rec.finish(&template, &self.joint_ids, times))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed-form step of the underdamped oscillator for linear-in-step loading.
    fn closed_form(
        omega: f64,
        zeta: f64,
        h: f64,
        q0: f64,
        v0: f64,
        p0: f64,
        p1: f64,
    ) -> (f64, f64) {
        let wd = omega * (1.0 - zeta * zeta).sqrt();
        let slope = (p1 - p0) / h;
        let b = slope / (omega * omega);
        let a = p0 / (omega * omega) - 2.0 * zeta * slope / omega.powi(3);
        let c1 = q0 - a;
        let c2 = (v0 - b + zeta * omega * c1) / wd;
        let e = (-zeta * omega * h).exp();
        let (s, c) = (wd * h).sin_cos();
        let q1 = e * (c1 * c + c2 * s) + a + b * h;
        let v1 = e * ((-zeta * omega * c1 + wd * c2) * c + (-zeta * omega * c2 - wd * c1) * s) + b;
        (q1, v1)
    }

    #[test]
    fn exact_step_matches_closed_form() {
        // The closed form loses digits when ω·h is small, so only well-conditioned cases here.
        for &(omega, zeta, h) in &[
            (10.0, 0.05, 0.01),
            (2.0, 0.0, 0.3),
            (300.0, 0.02, 0.05),
            (0.5, 0.2, 0.1),
        ] {
            let s = ExactStep::new(omega, zeta, h);
            for &(q0, v0, p0, p1) in &[
                (1.0, 0.0, 0.0, 0.0),
                (0.0, 1.0, 0.0, 0.0),
                (0.0, 0.0, 1.0, 0.0),
                (0.0, 0.0, 0.0, 1.0),
                (0.3, -2.0, 5.0, -1.0),
            ] {
                let (q, v) = s.step(q0, v0, p0, p1);
                let (qe, ve) = closed_form(omega, zeta, h, q0, v0, p0, p1);
                let scale_q = qe.abs().max(
                    1e-3 * (q0.abs() + v0.abs() / omega + (p0.abs() + p1.abs()) / (omega * omega)),
                );
                let scale_v = ve
                    .abs()
                    .max(1e-3 * (omega * q0.abs() + v0.abs() + (p0.abs() + p1.abs()) / omega));
                assert!(
                    (q - qe).abs() <= 1e-10 * scale_q,
                    "q: {q} vs {qe} (w={omega}, z={zeta}, h={h})"
                );
                assert!(
                    (v - ve).abs() <= 1e-10 * scale_v,
                    "v: {v} vs {ve} (w={omega}, z={zeta}, h={h})"
                );
            }
        }
    }

    #[test]
    fn exact_step_small_omega_h() {
        // ω·h = 5e-4; reference values from the closed form in 40-digit arithmetic.
        let s = ExactStep::new(0.5, 0.2, 0.001);
        let cases = [
            (
                (0.0, 0.0, 1.0, 0.0),
                (3.333_083_263_339_722_5e-7, 4.999_333_070_864_002e-4),
            ),
            (
                (0.0, 0.0, 0.0, 1.0),
                (1.666_583_315_834_611_1e-7, 4.999_666_579_174_333e-4),
            ),
            (
                (0.3, -2.0, 5.0, -1.0),
                (0.298_001_662_455_793_07, -1.997_675_082_650_530_3),
            ),
        ];
        for ((q0, v0, p0, p1), (qe, ve)) in cases {
            let (q, v) = s.step(q0, v0, p0, p1);
            assert!((q - qe).abs() <= 1e-12 * qe.abs(), "q: {q} vs {qe}");
            assert!((v - ve).abs() <= 1e-12 * ve.abs(), "v: {v} vs {ve}");
        }
    }

    #[test]
    fn exact_step_static_limit() {
        // A constant load held for many steps converges to the static displacement p/ω².
        let (omega, zeta, h) = (5.0, 0.1, 0.05);
        let s = ExactStep::new(omega, zeta, h);
        let (mut q, mut v) = (0.0, 0.0);
        for _ in 0..4000 {
            (q, v) = s.step(q, v, 2.0, 2.0);
        }
        assert!((q - 2.0 / 25.0).abs() < 1e-12);
        assert!(v.abs() < 1e-12);
    }
}
