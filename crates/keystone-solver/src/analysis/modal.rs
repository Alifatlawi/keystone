//! Modal analysis of the prepared model: mass assembly and eigenmodes.

use crate::elements::frame::Vec12;
use crate::error::AnalysisError;
use crate::linalg::eigen::{EigenSolution, subspace_iteration};
use crate::results::*;
use crate::assembly::Owner;
use super::prepared::Prepared;
use super::linear_static::StiffnessState;
use keystone_core::*;
use nalgebra::DVector;

impl<'a> Prepared<'a> {
    /// Lumped mass per joint DOF (global axes).
    pub(crate) fn joint_masses(&self, warnings: &mut Vec<Message>) -> Vec<[f64; 6]> {
        let src = &self.model.options.mass_source;
        let nj = self.node_count();
        let mut joint_mass = vec![[0.0; 6]; nj];
        if src.element_self_mass {
            for (e, el) in self.elements.iter().enumerate() {
                // Half at each end (a tapered element: by the lever rule).
                let ends = el.end_masses();
                for (&j, m) in self.element_joints[e].iter().zip(ends) {
                    for d in 0..3 {
                        joint_mass[j][d] += m;
                    }
                }
            }
            for (s, shell) in self.shells.iter().enumerate() {
                let share = shell.mass_per_area * shell.area / shell.nodes as f64;
                for &j in &self.shell_joints[s] {
                    for d in 0..3 {
                        joint_mass[j][d] += share;
                    }
                }
            }
        }
        if src.joint_mass {
            for (j, mass) in joint_mass.iter_mut().enumerate() {
                let m = self.node_mass(j);
                for d in 0..6 {
                    mass[d] += m[d];
                }
            }
        }
        let patterns = src.pattern_factors(self.model);
        if !patterns.is_empty() {
            // Gravity loads → equivalent joint loads → mass = downward force / g.
            let loads = self.case_loads_with(&patterns, warnings, "mass source", true, src.pattern_self_weight);
            let mut fz = vec![0.0; nj];
            for (j, l) in loads.joint.iter().enumerate() {
                fz[j] += l[2];
            }
            for (e, el) in self.elements.iter().enumerate() {
                if loads.elements[e].is_empty() {
                    continue;
                }
                let (_, f0) = el.local_matrices(0.0, &loads.elements[e]);
                let fg = -(el.transformation().transpose() * f0);
                for (n, &j) in self.element_joints[e].iter().enumerate() {
                    fz[j] += fg[6 * n + 2];
                }
            }
            for (s, shell) in self.shells.iter().enumerate() {
                if loads.shells[s].is_empty() {
                    continue;
                }
                let (_, f0) = shell.local_matrices(&loads.shells[s]);
                let fg = -(shell.transformation().transpose() * f0);
                for (n, &j) in self.shell_joints[s].iter().enumerate() {
                    fz[j] += fg[6 * n + 2];
                }
            }
            for j in 0..nj {
                if fz[j] < 0.0 {
                    for d in 0..3 {
                        joint_mass[j][d] += -fz[j] / GRAVITY;
                    }
                }
            }
        }
        // A joint tied to an edge passes its mass to the edge's joints.
        for c in &self.edge_constraints {
            let m = std::mem::take(&mut joint_mass[c.node]);
            for d in 0..6 {
                joint_mass[c.a][d] += (1.0 - c.t) * m[d];
                joint_mass[c.b][d] += c.t * m[d];
            }
        }
        joint_mass
    }

    /// Lumped mass per equation. Diaphragm masters sit at the centre of mass, so
    /// the transformed mass matrix is diagonal.
    pub(crate) fn mass_vector(&self, warnings: &mut Vec<Message>) -> Vec<f64> {
        let joint_mass = self.joint_masses(warnings);
        let mut m = vec![0.0; self.neq];
        for (j, masses) in joint_mass.iter().enumerate() {
            for d in 0..6 {
                for (p, c) in self.dof[j][d].terms() {
                    m[p] += c * c * masses[d];
                }
            }
        }
        m
    }

    /// Modes of a modal case. Without a `target`, `modes` modes; with one,
    /// modes are found until the cumulative effective mass reaches the target
    /// in every checked direction (at most `modes`): the solution starts with
    /// up to 12 modes and doubles the number until the target is reached, the
    /// maximum is hit or no more modes exist; then only the modes needed are
    /// kept.
    pub(crate) fn modal(
        &self,
        state: &StiffnessState,
        modes: usize,
        target: Option<&MassTarget>,
        warnings: &mut Vec<Message>,
        case: &str,
    ) -> Result<ModalResult, AnalysisError> {
        let mass = self.mass_vector(warnings);
        if mass.iter().all(|&m| m == 0.0) {
            warnings.push(
                Message::warning(format!("Modal case '{case}': the model has no mass, so no modes were computed"))
                    .cause("the mass source takes no element self mass and no load patterns, or the materials have zero mass density")
                    .help("Set the mass source (Analyze › Analysis options…) or give the materials a mass per volume.")
                    .open(Topic::AnalysisOptions),
            );
        }
        let influence = self.influence();
        let mut total_mass = [0.0; 6];
        for d in 0..6 {
            total_mass[d] = influence[d].iter().zip(&mass).map(|(r, m)| r * r * m).sum();
        }
        let solve = |n: usize| subspace_iteration(&*state.matrix, &state.diag, &mass, n).map_err(|e| AnalysisError::Modal(format!("case '{case}': {e}")));

        // Directions without mass (inactive DOFs, plane models) are not checked.
        let target = target
            .map(|t| {
                let mut t = *t;
                for d in 0..3 {
                    t.directions[d] &= total_mass[d] > 0.0;
                }
                t
            })
            .filter(|t| t.directions.iter().any(|d| *d));
        let sol = match target {
            None => {
                let sol = solve(modes)?;
                if sol.eigenvalues.len() < modes {
                    warnings.push(
                        Message::warning(format!("Modal case '{case}': only {} of the {modes} requested modes exist", sol.eigenvalues.len()))
                            .cause("the model has fewer degrees of freedom with mass than modes requested (a small model, or rigid diaphragms and restraints remove them)")
                            .help("Request fewer modes; the results of the modes found are complete.")
                            .open(Topic::LoadCases),
                    );
                }
                sol
            }
            Some(t) => {
                let cumulative = |sol: &EigenSolution| -> Vec<[f64; 6]> {
                    let mut sum = [0.0; 6];
                    sol.vectors
                        .iter()
                        .map(|phi| {
                            for d in 0..6 {
                                let g: f64 = phi.iter().zip(&mass).zip(&influence[d]).map(|((p, m), r)| p * m * r).sum();
                                if total_mass[d] > 0.0 {
                                    sum[d] += g * g / total_mass[d];
                                }
                            }
                            sum
                        })
                        .collect()
                };
                let mut n = modes.clamp(1, 12);
                loop {
                    let mut sol = solve(n)?;
                    let cum = cumulative(&sol);
                    let exhausted = sol.eigenvalues.len() < n;
                    match t.modes_needed(&cum) {
                        Some(k) => {
                            sol.eigenvalues.truncate(k);
                            sol.vectors.truncate(k);
                            break sol;
                        }
                        None if exhausted || n >= modes => {
                            let last = cum.last().copied().unwrap_or_default();
                            let short: Vec<String> = (0..3)
                                .filter(|&d| t.directions[d] && last[d] < t.ratio - 1e-9)
                                .map(|d| format!("{} {:.1} %", ["UX", "UY", "UZ"][d], 100.0 * last[d]))
                                .collect();
                            warnings.push(
                                Message::warning(format!(
                                    "Modal case '{case}': {} modes reach only {} of the mass, below the {:.0} % target",
                                    sol.eigenvalues.len(),
                                    short.join(", "),
                                    100.0 * t.ratio
                                ))
                                .cause(if exhausted {
                                    "the model has no more modes: mass sits on joints whose motion is restrained or tied (it never takes part), or the target is above what the free mass can reach".to_string()
                                } else {
                                    format!("the maximum number of modes ({modes}) is reached first; local modes (single members, slab panels) may each take little mass")
                                })
                                .help("Raise the maximum number of modes in the modal case. EN 1998-1 4.3.3.3.1(5) allows instead k ≥ 3·√n modes with Tk ≤ 0.20 s (n storeys); ASCE 7-22 12.9.1.1 allows a residual mode for the missing mass.")
                                .open(Topic::LoadCases),
                            );
                            break sol;
                        }
                        None => n = (2 * n).min(modes),
                    }
                }
            }
        };

        let empty = self.empty_loads();
        let mut cumulative = [0.0; 6];
        let mut out = Vec::with_capacity(sol.eigenvalues.len());
        for (lambda, phi) in sol.eigenvalues.iter().zip(&sol.vectors) {
            let omega = lambda.max(0.0).sqrt();
            let mut gamma = [0.0; 6];
            let mut ratio = [0.0; 6];
            for d in 0..6 {
                gamma[d] = phi.iter().zip(&mass).zip(&influence[d]).map(|((p, m), r)| p * m * r).sum();
                ratio[d] = if total_mass[d] > 0.0 { gamma[d] * gamma[d] / total_mass[d] } else { 0.0 };
                cumulative[d] += ratio[d];
            }
            let displacements: Vec<[f64; 6]> = (0..self.node_count())
                .map(|j| std::array::from_fn(|d| self.dof[j][d].value(phi)))
                .collect();
            let end_forces: Vec<Vec12> = self
                .elements
                .iter()
                .enumerate()
                .map(|(e, el)| el.local_matrices(state.axial[e], &empty.elements[e]).0 * self.local_displacements(e, &displacements))
                .collect();
            let shell_forces: Vec<DVector<f64>> = self
                .shells
                .iter()
                .enumerate()
                .map(|(s, sh)| sh.local_matrices(&empty.shells[s]).0 * self.shell_local_displacements(s, &displacements))
                .collect();
            let shape = self.recover(&displacements, &end_forces, &shell_forces, &empty, &state.axial);
            out.push(Mode {
                period: if omega > 0.0 { 2.0 * std::f64::consts::PI / omega } else { f64::INFINITY },
                frequency: omega / (2.0 * std::f64::consts::PI),
                circular_frequency: omega,
                eigenvalue: *lambda,
                participation_factor: gamma,
                mass_ratio: ratio,
                cumulative_ratio: cumulative,
                shape,
            });
        }
        Ok(ModalResult { modes: out, total_mass })
    }

    /// Rigid-body influence vectors per equation (unit translation / rotation
    /// about the origin) for [UX, UY, UZ, RX, RY, RZ].
    pub(crate) fn influence(&self) -> Vec<Vec<f64>> {
        (0..6)
            .map(|dir| {
                self.owners
                    .iter()
                    .map(|owner| {
                        // Released directions of hinged edges are relative motions.
                        if matches!(*owner, Owner::Joint(j, _) if self.hinge_of.contains_key(&j)) {
                            return 0.0;
                        }
                        let (d, [x, y, z], rot): (usize, [f64; 3], Option<nalgebra::Matrix3<f64>>) = match *owner {
                            Owner::Joint(j, d) => (d, self.positions[j], self.joint_rot[j]),
                            Owner::Master(m, d) => (d, self.masters[m].position, self.masters[m].local.flatten()),
                        };
                        let rigid = |d: usize| match (dir, d) {
                            (0..=2, _) if d == dir => 1.0,
                            (3, 1) => -z,
                            (3, 2) => y,
                            (3, 3) => 1.0,
                            (4, 0) => z,
                            (4, 2) => -x,
                            (4, 4) => 1.0,
                            (5, 0) => -y,
                            (5, 1) => x,
                            (5, 5) => 1.0,
                            _ => 0.0,
                        };
                        match rot {
                            // A local DOF: the rigid-body motion along its axis.
                            Some(r) => {
                                let (base, l) = (d - d % 3, d % 3);
                                (0..3).map(|g| r[(l, g)] * rigid(base + g)).sum()
                            }
                            None => rigid(d),
                        }
                    })
                    .collect()
            })
            .collect()
    }
}
