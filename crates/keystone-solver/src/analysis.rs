//! Model preparation, assembly, solution and result recovery.

use crate::combos::evaluate_combinations;
use crate::element::{DistLoad, ElemLoads, ElementProps, FrameElement, Mat12, PointLoad, Vec12, local_axes};
use crate::error::AnalysisError;
use crate::modal::subspace_iteration;
use crate::ordering::reverse_cuthill_mckee;
use crate::results::*;
use crate::skyline::{PivotProblem, Skyline};
use keystone_core::*;
use nalgebra::Vector3;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// Runs every load case and combination in the model.
pub fn analyze(model: &Model) -> Result<AnalysisResults, AnalysisError> {
    let start = Instant::now();
    let prepared = Prepared::new(model)?;
    let mut warnings = prepared.warnings.clone();
    let mut stats = AnalysisStats {
        joints: prepared.joint_ids.len(),
        frames: prepared.elements.len(),
        equations: prepared.neq,
        profile: 0,
        pdelta_iterations: None,
        elapsed_ms: 0.0,
    };

    let zero_axial = vec![0.0; prepared.elements.len()];
    let solved = |c: &&LoadCase| !matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. });
    let needs_pdelta = model.cases.values().filter(solved).any(|c| c.uses_pdelta());
    let needs_base = model.cases.values().filter(solved).any(|c| !c.uses_pdelta());

    let base = if needs_base { Some(prepared.factorize(&zero_axial, &mut warnings, false)?) } else { None };
    if let Some(b) = &base {
        stats.profile = b.matrix.profile();
    }
    let pdelta = if needs_pdelta {
        let opts = model.options.p_delta.as_ref().ok_or_else(|| {
            AnalysisError::InvalidModel("a load case uses P-Delta stiffness but no P-Delta loads are defined".into())
        })?;
        let (axial, iterations) = prepared.pdelta_axial_forces(opts, &mut warnings)?;
        stats.pdelta_iterations = Some(iterations);
        let f = prepared.factorize(&axial, &mut warnings, true)?;
        stats.profile = stats.profile.max(f.matrix.profile());
        Some(f)
    } else {
        None
    };

    let mut cases = BTreeMap::new();
    for (id, case) in model.cases.iter() {
        let pick = |use_pdelta: bool| if use_pdelta { pdelta.as_ref().unwrap() } else { base.as_ref().unwrap() };
        let result = match &case.kind {
            LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                let state = pick(*use_pdelta);
                let case_loads = prepared.case_loads(loads, &mut warnings, &case.name);
                CaseResult::Static(prepared.solve_static(state, &case_loads))
            }
            LoadCaseKind::Modal { modes, use_pdelta } => {
                let state = pick(*use_pdelta);
                CaseResult::Modal(prepared.modal(state, *modes, &mut warnings, &case.name)?)
            }
            LoadCaseKind::ResponseSpectrum { .. } => continue,
        };
        cases.insert(id, result);
    }

    // Response spectrum cases use the modal results computed above.
    for (id, case) in model.cases.iter() {
        if let LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping } = &case.kind {
            let Some(CaseResult::Modal(modal)) = cases.get(modal_case) else {
                return Err(AnalysisError::Spectrum(format!("case '{}': its modal case has no results", case.name)));
            };
            let r = crate::spectrum::response_spectrum(
                model,
                &case.name,
                modal,
                loads,
                *modal_combination,
                *directional_combination,
                *damping,
            )?;
            cases.insert(id, CaseResult::Spectrum(r));
        }
    }

    let combos = evaluate_combinations(model, &cases)?;
    stats.elapsed_ms = start.elapsed().as_secs_f64() * 1e3;
    warnings.dedup();
    Ok(AnalysisResults { cases, combos, warnings, stats })
}

/// A factorised stiffness state (unstressed or P-Delta).
struct StiffnessState {
    matrix: Skyline,
    diag: Vec<f64>,
    axial: Vec<f64>,
}

struct CaseLoads {
    elements: Vec<ElemLoads>,
    joint: Vec<[f64; 6]>,
    prescribed: Vec<[f64; 6]>,
}

struct Prepared<'a> {
    model: &'a Model,
    joint_ids: Vec<JointId>,
    positions: Vec<[f64; 3]>,
    frame_ids: Vec<FrameId>,
    elements: Vec<FrameElement>,
    element_joints: Vec<[usize; 2]>,
    frame_index: HashMap<FrameId, usize>,
    /// Equation number of each joint DOF (None = restrained, inactive or no stiffness).
    eq: Vec<[Option<usize>; 6]>,
    /// DOFs that report reactions.
    reaction_dof: Vec<[bool; 6]>,
    eq_owner: Vec<(usize, usize)>,
    first: Vec<usize>,
    neq: usize,
    stations: Vec<Vec<f64>>,
    warnings: Vec<String>,
}

impl<'a> Prepared<'a> {
    fn new(model: &'a Model) -> Result<Self, AnalysisError> {
        let errors: Vec<String> = model
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .map(|i| i.message)
            .collect();
        if !errors.is_empty() {
            return Err(AnalysisError::InvalidModel(errors.join("; ")));
        }

        let joint_ids: Vec<JointId> = model.joints.ids().collect();
        let joint_index: HashMap<JointId, usize> = joint_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        let positions: Vec<[f64; 3]> = joint_ids.iter().map(|&id| model.joints[id].position).collect();

        let mut frame_ids = Vec::new();
        let mut elements = Vec::new();
        let mut element_joints = Vec::new();
        for (fid, frame) in model.frames.iter() {
            let ji = joint_index[&frame.joint_i];
            let jj = joint_index[&frame.joint_j];
            let rot = local_axes(positions[ji], positions[jj], frame.angle)
                .ok_or_else(|| AnalysisError::InvalidModel(format!("frame '{}' has zero length", frame.name)))?;
            let section = &model.sections[frame.section];
            let material = &model.materials[section.material];
            let p = section.properties();
            let m = section.modifiers;
            let e = material.e;
            let g = material.shear_modulus();
            let area = p.area * m.area;
            let props = ElementProps {
                ea: e * area,
                gj: g * p.torsion * m.torsion,
                ei33: e * p.i33 * m.i33,
                ei22: e * p.i22 * m.i22,
                gas2: g * p.as2 * m.as2,
                gas3: g * p.as3 * m.as3,
                mass_per_length: material.unit_mass * p.area * m.mass,
                weight_per_length: material.unit_weight * p.area * m.weight,
                thermal_per_degree: e * area * material.alpha,
            };
            let mut releases = [false; 12];
            releases[..6].copy_from_slice(&frame.releases.i);
            releases[6..].copy_from_slice(&frame.releases.j);
            let rf = frame.offsets.rigid_factor.clamp(0.0, 1.0);
            elements.push(FrameElement {
                length: distance(positions[ji], positions[jj]),
                rigid_i: frame.offsets.i.max(0.0) * rf,
                rigid_j: frame.offsets.j.max(0.0) * rf,
                rot,
                props,
                releases,
            });
            element_joints.push([ji, jj]);
            frame_ids.push(fid);
        }
        let frame_index: HashMap<FrameId, usize> = frame_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();

        // Which DOFs carry stiffness? DOFs with none are dropped (e.g. rotations
        // at joints where every member is pinned).
        let nj = joint_ids.len();
        let mut diag = vec![[0.0f64; 6]; nj];
        let base: Vec<Mat12> = elements.par_iter().map(|e| e.global_stiffness(0.0)).collect();
        let (mut tscale, mut rscale) = (0.0f64, 0.0f64);
        for (k, [ji, jj]) in base.iter().zip(&element_joints) {
            for d in 0..6 {
                diag[*ji][d] += k[(d, d)];
                diag[*jj][d] += k[(6 + d, 6 + d)];
            }
            for d in 0..3 {
                tscale = tscale.max(k[(d, d)].abs()).max(k[(6 + d, 6 + d)].abs());
                rscale = rscale.max(k[(3 + d, 3 + d)].abs()).max(k[(9 + d, 9 + d)].abs());
            }
        }
        let active = model.options.active_dofs;
        let mut has_stiffness = vec![[false; 6]; nj];
        let mut reaction_dof = vec![[false; 6]; nj];
        let mut warnings = Vec::new();
        for (j, &jid) in joint_ids.iter().enumerate() {
            let joint = &model.joints[jid];
            for d in 0..6 {
                let scale = if d < 3 { tscale } else { rscale };
                has_stiffness[j][d] = diag[j][d] > 1.0e-10 * scale || joint.spring[d] > 0.0;
                reaction_dof[j][d] = active[d] && (joint.restraint[d] || joint.spring[d] > 0.0);
            }
        }

        // Node ordering (RCM) over joints that have equations.
        let free = |j: usize, d: usize, model: &Model| {
            active[d] && !model.joints[joint_ids[j]].restraint[d] && has_stiffness[j][d]
        };
        let has_eq: Vec<bool> = (0..nj).map(|j| (0..6).any(|d| free(j, d, model))).collect();
        let mut adjacency = vec![Vec::new(); nj];
        for &[a, b] in &element_joints {
            if has_eq[a] && has_eq[b] {
                adjacency[a].push(b);
                adjacency[b].push(a);
            }
        }
        let order = reverse_cuthill_mckee(&adjacency);
        let mut eq = vec![[None; 6]; nj];
        let mut eq_owner = Vec::new();
        for &j in &order {
            for d in 0..6 {
                if free(j, d, model) {
                    eq[j][d] = Some(eq_owner.len());
                    eq_owner.push((j, d));
                }
            }
        }
        let neq = eq_owner.len();

        let mut first: Vec<usize> = (0..neq).collect();
        for &[a, b] in &element_joints {
            let dofs: Vec<usize> = eq[a].iter().chain(eq[b].iter()).flatten().copied().collect();
            if let Some(&lo) = dofs.iter().min() {
                for &d in &dofs {
                    first[d] = first[d].min(lo);
                }
            }
        }

        // Warn about loads that land on DOFs without stiffness.
        for l in &model.joint_loads {
            let j = joint_index[&l.joint];
            let jt = &model.joints[l.joint];
            for d in 0..6 {
                if l.values[d] != 0.0 && active[d] && !jt.restraint[d] && !has_stiffness[j][d] {
                    warnings.push(format!(
                        "load on joint '{}' {} is ignored: no element provides stiffness there",
                        jt.name, DOF_LABELS[d]
                    ));
                }
            }
        }

        let stations = Self::stations(model, &frame_ids, &elements);
        Ok(Self {
            model,
            joint_ids,
            positions,
            frame_ids,
            elements,
            element_joints,
            frame_index,
            eq,
            reaction_dof,
            eq_owner,
            first,
            neq,
            stations,
            warnings,
        })
    }

    /// Output stations: evenly spaced, plus load discontinuities and rigid-zone ends.
    fn stations(model: &Model, frame_ids: &[FrameId], elements: &[FrameElement]) -> Vec<Vec<f64>> {
        let n = model.options.output_stations.max(2);
        let mut extra: HashMap<FrameId, Vec<f64>> = HashMap::new();
        for l in &model.frame_loads {
            let rel: Vec<f64> = match l.kind {
                FrameLoadKind::Distributed { start, end, .. } => vec![start, end],
                FrameLoadKind::Point { at, .. } => vec![at],
                FrameLoadKind::Temperature { .. } => vec![],
            };
            extra.entry(l.frame).or_default().extend(rel);
        }
        frame_ids
            .iter()
            .zip(elements)
            .map(|(fid, e)| {
                let l = e.length;
                let mut xs: Vec<f64> = (0..n).map(|k| l * k as f64 / (n - 1) as f64).collect();
                xs.extend(extra.get(fid).into_iter().flatten().map(|r| r.clamp(0.0, 1.0) * l));
                xs.push(e.rigid_i);
                xs.push(l - e.rigid_j);
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                xs.dedup_by(|a, b| (*a - *b).abs() <= 1e-9 * l);
                xs
            })
            .collect()
    }

    fn element_dofs(&self, e: usize) -> [Option<usize>; 12] {
        let [a, b] = self.element_joints[e];
        let mut out = [None; 12];
        out[..6].copy_from_slice(&self.eq[a]);
        out[6..].copy_from_slice(&self.eq[b]);
        out
    }

    fn describe_equation(&self, equation: usize) -> (String, &'static str) {
        let (j, d) = self.eq_owner[equation];
        (self.model.joints[self.joint_ids[j]].name.clone(), DOF_LABELS[d])
    }

    fn factorize(&self, axial: &[f64], warnings: &mut Vec<String>, pdelta: bool) -> Result<StiffnessState, AnalysisError> {
        let matrices: Vec<Mat12> =
            self.elements.par_iter().zip(axial.par_iter()).map(|(e, &p)| e.global_stiffness(p)).collect();
        let mut k = Skyline::new(self.first.clone());
        for (e, km) in matrices.iter().enumerate() {
            let dofs = self.element_dofs(e);
            for a in 0..12 {
                let Some(p) = dofs[a] else { continue };
                for b in a..12 {
                    if let Some(q) = dofs[b] {
                        k.add(p, q, km[(a, b)]);
                    }
                }
            }
        }
        for (j, &jid) in self.joint_ids.iter().enumerate() {
            let spring = self.model.joints[jid].spring;
            for d in 0..6 {
                if let Some(p) = self.eq[j][d] {
                    k.add(p, p, spring[d]);
                }
            }
        }
        let diag: Vec<f64> = (0..self.neq).map(|i| k.diag(i)).collect();
        match k.factor() {
            Ok(conditioning) => {
                for w in conditioning {
                    let (joint, dof) = self.describe_equation(w.equation);
                    warnings.push(format!(
                        "ill-conditioning at joint '{joint}' {dof}: {:.1} digits of precision lost",
                        w.digits_lost
                    ));
                }
            }
            Err(PivotProblem::NonPositive { equation, .. }) => {
                let (joint, dof) = self.describe_equation(equation);
                return Err(if pdelta {
                    AnalysisError::Buckled { joint, dof }
                } else {
                    AnalysisError::Unstable { joint, dof }
                });
            }
        }
        Ok(StiffnessState { matrix: k, diag, axial: axial.to_vec() })
    }

    /// Converts pattern loads into per-element local loads and joint load vectors.
    fn case_loads(&self, factors: &[PatternFactor], warnings: &mut Vec<String>, case: &str) -> CaseLoads {
        let nj = self.joint_ids.len();
        let mut out = CaseLoads {
            elements: vec![ElemLoads::default(); self.elements.len()],
            joint: vec![[0.0; 6]; nj],
            prescribed: vec![[0.0; 6]; nj],
        };
        let joint_index: HashMap<JointId, usize> = self.joint_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        for pf in factors {
            let f = pf.factor;
            let Some(pattern) = self.model.patterns.get(pf.pattern) else { continue };
            if pattern.self_weight != 0.0 {
                for (e, el) in self.elements.iter().enumerate() {
                    let w = el.props.weight_per_length * pattern.self_weight * f;
                    push_dist(&mut out.elements[e], el, LoadDirection::Gravity, 0.0, el.length, w, w);
                }
            }
            for l in self.model.joint_loads.iter().filter(|l| l.pattern == pf.pattern) {
                let j = joint_index[&l.joint];
                for d in 0..6 {
                    out.joint[j][d] += l.values[d] * f;
                }
            }
            for l in self.model.joint_displacements.iter().filter(|l| l.pattern == pf.pattern) {
                let j = joint_index[&l.joint];
                let joint = &self.model.joints[l.joint];
                for d in 0..6 {
                    if l.values[d] == 0.0 {
                        continue;
                    }
                    if joint.restraint[d] {
                        out.prescribed[j][d] += l.values[d] * f;
                    } else {
                        warnings.push(format!(
                            "case '{case}': imposed displacement at joint '{}' {} ignored (DOF is not restrained)",
                            joint.name, DOF_LABELS[d]
                        ));
                    }
                }
            }
            for l in self.model.frame_loads.iter().filter(|l| l.pattern == pf.pattern) {
                let e = self.frame_index[&l.frame];
                let el = &self.elements[e];
                let len = el.length;
                match l.kind {
                    FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                        let (mut a, mut b) = (start.clamp(0.0, 1.0) * len, end.clamp(0.0, 1.0) * len);
                        let (mut wa, mut wb) = (value_start * f, value_end * f);
                        if b < a {
                            std::mem::swap(&mut a, &mut b);
                            std::mem::swap(&mut wa, &mut wb);
                        }
                        push_dist(&mut out.elements[e], el, direction, a, b, wa, wb);
                    }
                    FrameLoadKind::Point { direction, at, value } => {
                        let x = at.clamp(0.0, 1.0) * len;
                        for (dir, c) in direction_components(direction, el).into_iter().enumerate() {
                            if c != 0.0 {
                                out.elements[e].point.push(PointLoad { dir, x, p: c * value * f });
                            }
                        }
                    }
                    FrameLoadKind::Temperature { delta } => {
                        out.elements[e].thermal_force += el.props.thermal_per_degree * delta * f;
                    }
                }
            }
        }
        out
    }

    /// Solves one static case and recovers all results.
    fn solve_static(&self, state: &StiffnessState, loads: &CaseLoads) -> StaticResult {
        let (displacements, end_forces) = self.solve_raw(state, loads);
        self.recover(&displacements, &end_forces, loads)
    }

    /// Returns joint displacements (global) and element end forces (local).
    fn solve_raw(&self, state: &StiffnessState, loads: &CaseLoads) -> (Vec<[f64; 6]>, Vec<Vec12>) {
        let mats: Vec<(Mat12, Vec12)> = self
            .elements
            .par_iter()
            .enumerate()
            .map(|(e, el)| el.local_matrices(state.axial[e], &loads.elements[e]))
            .collect();
        let mut rhs = vec![0.0; self.neq];
        for (j, load) in loads.joint.iter().enumerate() {
            for d in 0..6 {
                if let Some(p) = self.eq[j][d] {
                    rhs[p] += load[d];
                }
            }
        }
        let has_prescribed = loads.prescribed.iter().any(|p| p.iter().any(|&v| v != 0.0));
        for (e, (k, f0)) in mats.iter().enumerate() {
            let dofs = self.element_dofs(e);
            let t = self.elements[e].transformation();
            let mut fg = -(t.transpose() * f0);
            if has_prescribed {
                let [a, b] = self.element_joints[e];
                let mut ug = Vec12::zeros();
                for d in 0..6 {
                    ug[d] = loads.prescribed[a][d];
                    ug[6 + d] = loads.prescribed[b][d];
                }
                if ug.iter().any(|&v| v != 0.0) {
                    fg -= t.transpose() * k * t * ug;
                }
            }
            for a in 0..12 {
                if let Some(p) = dofs[a] {
                    rhs[p] += fg[a];
                }
            }
        }
        state.matrix.solve(&mut rhs);

        let displacements: Vec<[f64; 6]> = (0..self.joint_ids.len())
            .map(|j| {
                let mut u = loads.prescribed[j];
                for d in 0..6 {
                    if let Some(p) = self.eq[j][d] {
                        u[d] = rhs[p];
                    }
                }
                u
            })
            .collect();
        let end_forces = mats
            .par_iter()
            .enumerate()
            .map(|(e, (k, f0))| k * self.local_displacements(e, &displacements) + f0)
            .collect();
        (displacements, end_forces)
    }

    fn local_displacements(&self, e: usize, displacements: &[[f64; 6]]) -> Vec12 {
        let [a, b] = self.element_joints[e];
        let mut ug = Vec12::zeros();
        for d in 0..6 {
            ug[d] = displacements[a][d];
            ug[6 + d] = displacements[b][d];
        }
        self.elements[e].transformation() * ug
    }

    fn recover(&self, displacements: &[[f64; 6]], end_forces: &[Vec12], loads: &CaseLoads) -> StaticResult {
        let nj = self.joint_ids.len();
        // Reactions: forces the elements need from the joint, minus applied joint loads.
        let mut nodal = vec![[0.0; 6]; nj];
        for (e, f) in end_forces.iter().enumerate() {
            let fg = self.elements[e].transformation().transpose() * f;
            let [a, b] = self.element_joints[e];
            for d in 0..6 {
                nodal[a][d] += fg[d];
                nodal[b][d] += fg[6 + d];
            }
        }
        let mut reactions = BTreeMap::new();
        let mut base = [0.0; 6];
        for j in 0..nj {
            if !self.reaction_dof[j].iter().any(|&r| r) {
                continue;
            }
            let mut r = [0.0; 6];
            for d in 0..6 {
                if self.reaction_dof[j][d] {
                    r[d] = nodal[j][d] - loads.joint[j][d];
                }
            }
            let p = Vector3::from(self.positions[j]);
            let force = Vector3::new(r[0], r[1], r[2]);
            let moment = Vector3::new(r[3], r[4], r[5]) + p.cross(&force);
            for d in 0..3 {
                base[d] += force[d];
                base[3 + d] += moment[d];
            }
            reactions.insert(self.joint_ids[j], r);
        }

        let frames: BTreeMap<FrameId, FrameResult> = self
            .elements
            .par_iter()
            .enumerate()
            .map(|(e, el)| {
                let xs = &self.stations[e];
                let el_loads = &loads.elements[e];
                let forces = xs.iter().map(|&x| el.section_forces(&end_forces[e], el_loads, x)).collect();
                let u_local = self.local_displacements(e, displacements);
                let deflections = el.deflections(&end_forces[e], el_loads, &u_local, xs);
                (self.frame_ids[e], FrameResult { stations: xs.clone(), forces, deflections })
            })
            .collect();

        let mut result = StaticResult {
            displacements: self.joint_ids.iter().copied().zip(displacements.iter().copied()).collect(),
            reactions,
            frames,
            base_reaction: base,
        };
        result.clean_roundoff(1e-11);
        result
    }

    fn pdelta_axial_forces(&self, opts: &PDeltaOptions, warnings: &mut Vec<String>) -> Result<(Vec<f64>, usize), AnalysisError> {
        let loads = self.case_loads(&opts.loads, warnings, "P-Delta");
        let mut axial = vec![0.0; self.elements.len()];
        let mut previous: Option<Vec<f64>> = None;
        let max_iterations = opts.max_iterations.max(2);
        for iteration in 1..=max_iterations {
            let mut scratch = Vec::new();
            let state = self.factorize(&axial, &mut scratch, iteration > 1)?;
            let (disp, forces) = self.solve_raw(&state, &loads);
            let u: Vec<f64> = disp.iter().flatten().copied().collect();
            let new_axial: Vec<f64> = forces.iter().map(|f| 0.5 * (f[6] - f[0])).collect();
            if let Some(prev) = &previous {
                let norm = u.iter().map(|v| v * v).sum::<f64>().sqrt();
                let change = u.iter().zip(prev).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
                if change <= opts.tolerance * norm || norm == 0.0 {
                    return Ok((new_axial, iteration));
                }
            }
            previous = Some(u);
            axial = new_axial;
        }
        Err(AnalysisError::PDeltaNotConverged(max_iterations))
    }

    /// Lumped mass per equation.
    fn mass_vector(&self, warnings: &mut Vec<String>) -> Vec<f64> {
        let src = &self.model.options.mass_source;
        let nj = self.joint_ids.len();
        let mut joint_mass = vec![[0.0; 6]; nj];
        if src.element_self_mass {
            for (e, el) in self.elements.iter().enumerate() {
                let half = 0.5 * el.props.mass_per_length * el.length;
                for &j in &self.element_joints[e] {
                    for d in 0..3 {
                        joint_mass[j][d] += half;
                    }
                }
            }
        }
        if src.joint_mass {
            for (j, &jid) in self.joint_ids.iter().enumerate() {
                for d in 0..6 {
                    joint_mass[j][d] += self.model.joints[jid].mass[d];
                }
            }
        }
        if !src.patterns.is_empty() {
            // Gravity loads → equivalent joint loads → mass = downward force / g.
            let loads = self.case_loads(&src.patterns, warnings, "mass source");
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
                let [a, b] = self.element_joints[e];
                fz[a] += fg[2];
                fz[b] += fg[8];
            }
            for j in 0..nj {
                if fz[j] < 0.0 {
                    for d in 0..3 {
                        joint_mass[j][d] += -fz[j] / GRAVITY;
                    }
                }
            }
        }
        let mut m = vec![0.0; self.neq];
        for j in 0..nj {
            for d in 0..6 {
                if let Some(p) = self.eq[j][d] {
                    m[p] = joint_mass[j][d];
                }
            }
        }
        m
    }

    fn modal(&self, state: &StiffnessState, modes: usize, warnings: &mut Vec<String>, case: &str) -> Result<ModalResult, AnalysisError> {
        let mass = self.mass_vector(warnings);
        if mass.iter().all(|&m| m == 0.0) {
            warnings.push(format!("modal case '{case}': the model has no mass; no modes computed"));
        }
        let sol = subspace_iteration(&state.matrix, &state.diag, &mass, modes)
            .map_err(|e| AnalysisError::Modal(format!("case '{case}': {e}")))?;
        if sol.eigenvalues.len() < modes {
            warnings.push(format!(
                "modal case '{case}': only {} modes exist (number of mass DOFs)",
                sol.eigenvalues.len()
            ));
        }

        // Rigid-body influence vectors for participation.
        let influence: Vec<Vec<f64>> = (0..6)
            .map(|dir| {
                let mut r = vec![0.0; self.neq];
                for (p, &(j, d)) in self.eq_owner.iter().enumerate() {
                    let [x, y, z] = self.positions[j];
                    r[p] = match (dir, d) {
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
                }
                r
            })
            .collect();
        let mut total_mass = [0.0; 6];
        for d in 0..6 {
            total_mass[d] = influence[d].iter().zip(&mass).map(|(r, m)| r * r * m).sum();
        }

        let empty = CaseLoads {
            elements: vec![ElemLoads::default(); self.elements.len()],
            joint: vec![[0.0; 6]; self.joint_ids.len()],
            prescribed: vec![[0.0; 6]; self.joint_ids.len()],
        };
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
            let displacements: Vec<[f64; 6]> = (0..self.joint_ids.len())
                .map(|j| {
                    let mut u = [0.0; 6];
                    for d in 0..6 {
                        if let Some(p) = self.eq[j][d] {
                            u[d] = phi[p];
                        }
                    }
                    u
                })
                .collect();
            let end_forces: Vec<Vec12> = self
                .elements
                .iter()
                .enumerate()
                .map(|(e, el)| el.local_matrices(state.axial[e], &empty.elements[e]).0 * self.local_displacements(e, &displacements))
                .collect();
            let shape = self.recover(&displacements, &end_forces, &empty);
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
}

/// Unit-load components in local axes for a load direction.
fn direction_components(direction: LoadDirection, el: &FrameElement) -> [f64; 3] {
    let global = |v: Vector3<f64>| {
        let l = el.rot * v;
        [l.x, l.y, l.z].map(|c| if c.abs() < 1e-12 { 0.0 } else { c })
    };
    match direction {
        LoadDirection::Local1 => [1.0, 0.0, 0.0],
        LoadDirection::Local2 => [0.0, 1.0, 0.0],
        LoadDirection::Local3 => [0.0, 0.0, 1.0],
        LoadDirection::GlobalX => global(Vector3::x()),
        LoadDirection::GlobalY => global(Vector3::y()),
        LoadDirection::GlobalZ => global(Vector3::z()),
        LoadDirection::Gravity => global(-Vector3::z()),
    }
}

fn push_dist(loads: &mut ElemLoads, el: &FrameElement, direction: LoadDirection, a: f64, b: f64, wa: f64, wb: f64) {
    if b <= a || (wa == 0.0 && wb == 0.0) {
        return;
    }
    for (dir, c) in direction_components(direction, el).into_iter().enumerate() {
        if c != 0.0 {
            loads.dist.push(DistLoad { dir, a, b, wa: c * wa, wb: c * wb });
        }
    }
}
