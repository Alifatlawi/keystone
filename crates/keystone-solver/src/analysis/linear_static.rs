//! Linear static solution: factorisation, back-substitution and result recovery.

use crate::elements::frame::{Mat12, Vec12};
use crate::error::AnalysisError;
use crate::linalg::factorization::SkylineFactor;
use crate::linalg::{Factorization, PivotProblem, SymmetricMatrix};
use crate::results::*;
use crate::assembly::DofMap;
use super::prepared::Prepared;
use super::loads::CaseLoads;
use keystone_core::*;
use nalgebra::{DMatrix, DVector, Vector3};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// When the sparse solver finds a mechanism or ill-conditioning, systems whose
/// skyline stores at most this many numbers (about 200 MB; a few seconds to
/// factorise) are factorised again with the skyline, so the messages name the
/// same joints and DOFs as the reference solver did before the sparse solver
/// existed. Larger systems report the sparse solver's own findings: the same
/// pivot checks, applied in its elimination order (see `docs/architecture.md`).
const SKYLINE_DIAGNOSIS_PROFILE: usize = 25_000_000;

/// A factorised stiffness state (unstressed or P-Delta).
pub(crate) struct StiffnessState {
    pub(crate) matrix: Box<dyn Factorization>,
    pub(crate) diag: Vec<f64>,
    pub(crate) axial: Vec<f64>,
    /// Direct analysis method stiffness factors per element, [EA, EI].
    pub(crate) scales: Option<Vec<[f64; 2]>>,
}

impl<'a> Prepared<'a> {
    pub(crate) fn factorize(
        &self,
        axial: &[f64],
        scales: Option<Vec<[f64; 2]>>,
        warnings: &mut Vec<Message>,
        pdelta: bool,
    ) -> Result<StiffnessState, AnalysisError> {
        let k = self.assemble_stiffness(axial, scales.as_deref())?;
        let diag: Vec<f64> = (0..self.neq).map(|i| k.diag(i)).collect();
        let matrix = self.factor_checked(k, warnings, pdelta)?;
        Ok(StiffnessState { matrix, diag, axial: axial.to_vec(), scales })
    }

    /// Factorises `k`, reporting ill-conditioning and mechanisms by joint.
    pub(crate) fn factor_checked(
        &self,
        k: SymmetricMatrix,
        warnings: &mut Vec<Message>,
        pdelta: bool,
    ) -> Result<Box<dyn Factorization>, AnalysisError> {
        let factored = match k {
            SymmetricMatrix::Skyline(k) => SkylineFactor::factor(k).map(|f| Box::new(f) as Box<dyn Factorization>),
            SymmetricMatrix::Sparse(k, symbolic) => {
                let sparse = crate::linalg::sparse::SparseLdlt::factor(&k, symbolic);
                let problem = sparse.as_ref().map_or(true, |f| !f.diagnostics().warnings.is_empty());
                if problem && self.skyline_profile() <= SKYLINE_DIAGNOSIS_PROFILE {
                    // The reference solver names the joints (see SKYLINE_DIAGNOSIS_PROFILE).
                    drop(sparse);
                    let skyline = k.to_skyline(&self.first);
                    drop(k);
                    SkylineFactor::factor(skyline).map(|f| Box::new(f) as Box<dyn Factorization>)
                } else {
                    sparse.map(|f| Box::new(f) as Box<dyn Factorization>)
                }
            }
        };
        match factored {
            Ok(factor) => {
                for w in &factor.diagnostics().warnings {
                    warnings.push(self.ill_conditioning(w.equation, w.digits_lost));
                }
                Ok(factor)
            }
            Err(PivotProblem::NonPositive { equation, .. }) => Err(self.mechanism(equation, pdelta)),
        }
    }

    /// Solves one static case and recovers all results.
    pub(crate) fn solve_static(&self, state: &StiffnessState, loads: &CaseLoads) -> StaticResult {
        let (displacements, end_forces, shell_forces) = self.solve_raw(state, loads);
        self.recover(&displacements, &end_forces, &shell_forces, loads, &state.axial)
    }

    pub(crate) fn joint_vector(&self, joints: &[usize], displacements: &[[f64; 6]]) -> DVector<f64> {
        DVector::from_iterator(6 * joints.len(), joints.iter().flat_map(|&j| displacements[j]))
    }

    /// Returns joint displacements (global), frame end forces and shell nodal forces (local).
    pub(crate) fn solve_raw(&self, state: &StiffnessState, loads: &CaseLoads) -> (Vec<[f64; 6]>, Vec<Vec12>, Vec<DVector<f64>>) {
        let frame_mats: Vec<(Mat12, Vec12)> = (0..self.elements.len())
            .into_par_iter()
            .map(|e| self.element(e, state.scales.as_deref()).local_matrices(state.axial[e], &loads.elements[e]))
            .collect();
        let shell_mats: Vec<(DMatrix<f64>, DVector<f64>)> =
            self.shells.par_iter().zip(&loads.shells).map(|(s, l)| s.local_matrices(l)).collect();

        let mut rhs = vec![0.0; self.neq];
        let scatter = |rhs: &mut Vec<f64>, maps: &[DofMap], f: &[f64]| {
            for (m, &v) in maps.iter().zip(f) {
                if v != 0.0 {
                    for (p, c) in m.terms() {
                        rhs[p] += c * v;
                    }
                }
            }
        };
        for (j, load) in loads.joint.iter().enumerate() {
            scatter(&mut rhs, &self.dof[j], load);
        }
        let has_prescribed = loads.prescribed.iter().any(|p| p.iter().any(|&v| v != 0.0));
        for (e, (k, f0)) in frame_mats.iter().enumerate() {
            let t = self.elements[e].transformation();
            let joints = &self.element_joints[e];
            let mut fg = -(t.transpose() * f0);
            if has_prescribed {
                let ug = Vec12::from_iterator(joints.iter().flat_map(|&j| loads.prescribed[j]));
                if ug.iter().any(|&v| v != 0.0) {
                    fg -= t.transpose() * k * t * ug;
                }
            }
            scatter(&mut rhs, &self.maps(joints), fg.as_slice());
        }
        for (s, (k, f0)) in shell_mats.iter().enumerate() {
            let t = self.shells[s].transformation();
            let joints = &self.shell_joints[s];
            let mut fg = -(t.transpose() * f0);
            if has_prescribed {
                let ug = self.joint_vector(joints, &loads.prescribed);
                if ug.iter().any(|&v| v != 0.0) {
                    fg -= t.transpose() * k * &t * ug;
                }
            }
            scatter(&mut rhs, &self.maps(joints), fg.as_slice());
        }
        state.matrix.solve(&mut rhs);

        let displacements: Vec<[f64; 6]> = (0..self.node_count())
            .map(|j| {
                let mut u = loads.prescribed[j];
                // At a joint with local axes a global DOF may combine free and
                // imposed local displacements.
                // (A hinged edge's node adds its released motion to the line node's imposed one.)
                let rotated = self.joint_rot[j].is_some() || self.hinge_of.contains_key(&j);
                for d in 0..6 {
                    if self.dof[j][d].n > 0 {
                        let v = self.dof[j][d].value(&rhs);
                        u[d] = if rotated && u[d] != 0.0 { u[d] + v } else { v };
                    }
                }
                u
            })
            .collect();
        let end_forces = frame_mats
            .par_iter()
            .enumerate()
            .map(|(e, (k, f0))| k * self.local_displacements(e, &displacements) + f0)
            .collect();
        let shell_forces = shell_mats
            .par_iter()
            .enumerate()
            .map(|(s, (k, f0))| k * self.shell_local_displacements(s, &displacements) + f0)
            .collect();
        (displacements, end_forces, shell_forces)
    }

    pub(crate) fn local_displacements(&self, e: usize, displacements: &[[f64; 6]]) -> Vec12 {
        let ug = Vec12::from_iterator(self.element_joints[e].iter().flat_map(|&j| displacements[j]));
        self.elements[e].transformation() * ug
    }

    pub(crate) fn shell_local_displacements(&self, s: usize, displacements: &[[f64; 6]]) -> DVector<f64> {
        self.shells[s].transformation() * self.joint_vector(&self.shell_joints[s], displacements)
    }

    pub(crate) fn recover(&self, displacements: &[[f64; 6]], end_forces: &[Vec12], shell_forces: &[DVector<f64>], loads: &CaseLoads, axial: &[f64]) -> StaticResult {
        let mut result = self.recover_raw(displacements, end_forces, shell_forces, loads, axial);
        result.clean_roundoff(1e-11);
        result
    }

    /// Like [`Self::recover`] without removing round-off. Every value is linear in
    /// (displacements, end forces, loads), which time history recovery relies
    /// on. `axial` is the axial force of each element in the stiffness state
    /// (used by elements on an elastic foundation to recover their interior).
    pub(crate) fn recover_raw(
        &self,
        displacements: &[[f64; 6]],
        end_forces: &[Vec12],
        shell_forces: &[DVector<f64>],
        loads: &CaseLoads,
        axial: &[f64],
    ) -> StaticResult {
        let nj = self.node_count();
        let nm = self.joint_ids.len();
        // Reactions: forces the elements need from the joint, minus applied joint loads.
        let mut nodal = vec![[0.0; 6]; nj];
        for (e, f) in end_forces.iter().enumerate() {
            let fg = self.elements[e].transformation().transpose() * f;
            for (n, &j) in self.element_joints[e].iter().enumerate() {
                for d in 0..6 {
                    nodal[j][d] += fg[6 * n + d];
                }
            }
        }
        for (s, f) in shell_forces.iter().enumerate() {
            let fg = self.shells[s].transformation().transpose() * f;
            for (n, &j) in self.shell_joints[s].iter().enumerate() {
                for d in 0..6 {
                    nodal[j][d] += fg[6 * n + d];
                }
            }
        }
        // A hinged edge's node passes its forces to the line's node (u_d = u_o + released
        // motion: the pair is one free body for the reactions).
        for h in &self.edges.hinges {
            let f = std::mem::replace(&mut nodal[h.node], [0.0; 6]);
            for d in 0..6 {
                nodal[h.original][d] += f[d];
            }
        }
        let mut reactions = BTreeMap::new();
        let mut generated_reactions = BTreeMap::new();
        let mut constraint_forces = BTreeMap::new();
        let mut diaphragm_forces = BTreeMap::new();
        let mut generated_constraint_forces = BTreeMap::new();
        let mut base = [0.0; 6];
        for j in 0..nj {
            let constrained = self.constrained.get(j).is_some_and(|c| c.iter().any(|&v| v));
            // DOFs (UX, UY, RZ) a floor diaphragm takes over at this node.
            let floor: [bool; 6] = match (self.diaphragm(j), &self.joint_rot[j], self.slaved.get(j)) {
                (Some(_), None, Some(s)) => std::array::from_fn(|d| matches!(d, 0 | 1 | 5) && s[d] && !self.constrained.get(j).is_some_and(|c| c[d])),
                _ => [false; 6],
            };
            let in_floor = floor.iter().any(|&v| v);
            if !self.reaction_dof[j].iter().any(|&r| r) && !constrained && !in_floor {
                continue;
            }
            let mut r = [0.0; 6];
            for d in 0..6 {
                if self.reaction_dof[j][d] {
                    r[d] = nodal[j][d] - loads.joint[j][d];
                }
            }
            let slaved = self.slaved.get(j).is_some_and(|s| s.iter().any(|&v| v));
            let area_spring = self.area_spring(j).is_some() || self.line_spring(j).is_some();
            if slaved && (area_spring || self.spring(j).iter().any(|&k| k != 0.0)) {
                // A constrained DOF with a spring: the constraint's force is
                // in nodal − load as well, so the spring's own force is taken.
                let fs = self.spring_force(j, &displacements[j]);
                match &self.joint_rot[j] {
                    Some(rot) => {
                        let mut local = super::prepared::rotate_6(rot, &r, true);
                        let ls = super::prepared::rotate_6(rot, &fs, true);
                        for d in (0..6).filter(|&d| self.slaved[j][d]) {
                            local[d] = ls[d];
                        }
                        r = super::prepared::rotate_6(rot, &local, false);
                    }
                    None => {
                        for d in (0..6).filter(|&d| self.slaved[j][d] && self.reaction_dof[j][d]) {
                            r[d] = fs[d];
                        }
                    }
                }
            }
            if let (Some(rot), false) = (&self.joint_rot[j], area_spring) {
                // Keep the components along the supported local axes (the
                // others are round-off of zero); reported in global axes.
                let (restraint, spring) = (self.restraint(j), self.spring(j));
                let mut local = super::prepared::rotate_6(rot, &r, true);
                for (d, v) in local.iter_mut().enumerate() {
                    if !(restraint[d] || spring[d] > 0.0) {
                        *v = 0.0;
                    }
                }
                r = super::prepared::rotate_6(rot, &local, false);
            }
            if constrained {
                // What the joint needs beyond its loads and supports, in the
                // DOFs its joint constraints take over.
                let mut c: [f64; 6] = std::array::from_fn(|d| nodal[j][d] - loads.joint[j][d] - r[d]);
                match &self.joint_rot[j] {
                    Some(rot) => {
                        let mut local = super::prepared::rotate_6(rot, &c, true);
                        for d in (0..6).filter(|&d| !self.constrained[j][d]) {
                            local[d] = 0.0;
                        }
                        c = super::prepared::rotate_6(rot, &local, false);
                    }
                    None => {
                        for d in (0..6).filter(|&d| !self.constrained[j][d]) {
                            c[d] = 0.0;
                        }
                    }
                }
                if j < nm {
                    constraint_forces.insert(self.joint_ids[j], c);
                } else {
                    generated_constraint_forces.insert((j - nm) as u32, c);
                }
            }
            if in_floor {
                // The force the floor diaphragm exerts on the node.
                let c: [f64; 6] = std::array::from_fn(|d| if floor[d] { nodal[j][d] - loads.joint[j][d] - r[d] } else { 0.0 });
                let id = if j < nm { MeshNodeId::Joint(self.joint_ids[j]) } else { MeshNodeId::Generated((j - nm) as u32) };
                diaphragm_forces.insert(id, c);
            }
            if !self.reaction_dof[j].iter().any(|&v| v) {
                continue;
            }
            let p = Vector3::from(self.positions[j]);
            let force = Vector3::new(r[0], r[1], r[2]);
            let moment = Vector3::new(r[3], r[4], r[5]) + p.cross(&force);
            for d in 0..3 {
                base[d] += force[d];
                base[3 + d] += moment[d];
            }
            if j < nm {
                reactions.insert(self.joint_ids[j], r);
            } else {
                generated_reactions.insert((j - nm) as u32, r);
            }
        }

        // Elastic foundations of frames (line springs) are supports too.
        let mut spring_totals: BTreeMap<usize, [f64; 6]> = BTreeMap::new();
        for (e, el) in self.elements.iter().enumerate() {
            if el.foundation.is_none() {
                continue;
            }
            let u_local = self.local_displacements(e, displacements);
            let r = el.foundation_results(axial[e], &loads.elements[e], &u_local, &end_forces[e], &[]);
            let rt = el.rot.transpose();
            let e1 = Vector3::new(el.rot[(0, 0)], el.rot[(0, 1)], el.rot[(0, 2)]);
            let ecc = el.eccentricity.map_or([0.0; 3], |e| e[0]);
            let start = Vector3::from(self.positions[self.element_joints[e][0]]) + Vector3::from(ecc);
            let total = spring_totals.entry(self.element_frame[e]).or_insert([0.0; 6]);
            for (x, f) in &r.reactions {
                let force = rt * Vector3::new(f[0], f[1], f[2]);
                let moment = rt * Vector3::new(f[3], f[4], f[5]) + (start + e1 * *x).cross(&force);
                for d in 0..3 {
                    base[d] += force[d];
                    base[3 + d] += moment[d];
                    total[d] += force[d];
                    total[3 + d] += moment[d];
                }
            }
        }

        // One result per frame object, assembled from its pieces.
        // Per frame object: its result and its line spring forces per length.
        type FrameAndSprings = (FrameId, FrameResult, Option<Vec<[f64; 6]>>);
        let per_frame: Vec<FrameAndSprings> = self
            .stations
            .par_iter()
            .enumerate()
            .map(|(o, st)| {
                let mut forces = Vec::with_capacity(st.xs.len());
                let mut deflections = Vec::with_capacity(st.xs.len());
                // Line spring forces per length at the stations (when the
                // object has line springs).
                let mut springs: Option<Vec<[f64; 6]>> = spring_totals.contains_key(&o).then(|| Vec::with_capacity(st.xs.len()));
                for (e, xs) in &st.runs {
                    let (e, el) = (*e, &self.elements[*e]);
                    let el_loads = &loads.elements[e];
                    let u_local = self.local_displacements(e, displacements);
                    if el.foundation.is_some() {
                        let r = el.foundation_results(axial[e], el_loads, &u_local, &end_forces[e], xs);
                        forces.extend(r.forces);
                        deflections.extend(r.deflections);
                        if let Some(s) = springs.as_mut() {
                            s.extend(r.per_length);
                        }
                        continue;
                    }
                    if let Some(s) = springs.as_mut() {
                        s.extend(xs.iter().map(|_| [0.0; 6]));
                    }
                    forces.extend(xs.iter().map(|&x| el.section_forces(&end_forces[e], el_loads, x)));
                    deflections.extend(el.deflections(&end_forces[e], el_loads, &u_local, xs));
                }
                (self.frame_ids[o], FrameResult { stations: st.xs.clone(), forces, deflections }, springs)
            })
            .collect();
        let mut frames: BTreeMap<FrameId, FrameResult> = BTreeMap::new();
        let mut line_springs: BTreeMap<FrameId, LineSpringResult> = BTreeMap::new();
        for (o, (fid, fr, springs)) in per_frame.into_iter().enumerate() {
            if let Some(per_length) = springs {
                line_springs.insert(fid, LineSpringResult { per_length, total: spring_totals[&o] });
            }
            frames.insert(fid, fr);
        }
        let area_springs = self.area_spring_results(displacements);
        let shell_resultants: Vec<Vec<[f64; 8]>> = self
            .shells
            .par_iter()
            .enumerate()
            .map(|(s, shell)| {
                let u = self.shell_local_displacements(s, displacements);
                shell.resultants(&u, &loads.shells[s])
            })
            .collect();
        let areas: BTreeMap<AreaId, AreaResult> = self
            .area_ids
            .iter()
            .enumerate()
            .map(|(o, &aid)| {
                let range = self.area_shells[o].clone();
                // Forces on the elements at their corners, global axes.
                let nodal_of = |s: usize, pad: bool| -> Vec<[f64; 6]> {
                    let fg = self.shells[s].transformation().transpose() * &shell_forces[s];
                    let n = self.shell_joints[s].len();
                    let mut v: Vec<[f64; 6]> = (0..n).map(|k| std::array::from_fn(|d| fg[6 * k + d])).collect();
                    if pad {
                        v.resize(4, [0.0; 6]);
                    }
                    v
                };
                let Some(nodes) = &self.area_nodes[o] else {
                    return (aid, AreaResult { forces: shell_resultants[range.start].clone(), mesh: None, nodal: nodal_of(range.start, false) });
                };
                let nodal: Vec<[f64; 6]> = range.clone().flat_map(|s| nodal_of(s, true)).collect();
                // Corner values, four per element (triangles repeat their value).
                let mut forces = Vec::with_capacity(4 * range.len());
                for s in range.clone() {
                    let r = &shell_resultants[s];
                    forces.extend((0..4).map(|k| r[k.min(r.len() - 1)]));
                }
                // The area's own joints: average of the elements meeting there.
                let mut sum: std::collections::HashMap<usize, ([f64; 8], usize)> = std::collections::HashMap::new();
                for s in range.clone() {
                    for (k, &j) in self.shell_joints[s].iter().enumerate() {
                        let e = sum.entry(j).or_insert(([0.0; 8], 0));
                        for c in 0..8 {
                            e.0[c] += shell_resultants[s][k][c];
                        }
                        e.1 += 1;
                    }
                }
                let corner = self.model.areas[aid]
                    .joints
                    .iter()
                    .map(|j| match sum.get(&self.joint_index[j]) {
                        Some((v, n)) => v.map(|x| x / *n as f64),
                        None => [0.0; 8],
                    })
                    .collect();
                let mesh = MeshedAreaResult { displacements: nodes.iter().map(|&j| displacements[j]).collect(), forces };
                (aid, AreaResult { forces: corner, mesh: Some(mesh), nodal })
            })
            .collect();

        StaticResult {
            displacements: self.joint_ids.iter().copied().zip(displacements.iter().copied()).collect(),
            reactions,
            frames,
            areas,
            generated_reactions,
            constraint_forces,
            frame_nodes: displacements[self.curve_node_start.min(displacements.len())..].to_vec(),
            diaphragm_forces,
            generated_constraint_forces,
            line_springs,
            area_springs,
            base_reaction: base,
        }
    }

    /// Forces of the area springs on each area with springs: per analysis
    /// element the mean force per unit area in the element's local axes, and
    /// the resultant (global, moments about the origin). Node forces are
    /// −w·K·u with the same lumping as the stiffness (`lump_area_springs`).
    fn area_spring_results(&self, displacements: &[[f64; 6]]) -> BTreeMap<AreaId, AreaSpringResult> {
        let mut out = BTreeMap::new();
        if self.area_springs.is_empty() {
            return out;
        }
        for (o, aid) in self.area_ids.iter().enumerate() {
            let Some(spring) = self.model.areas[*aid].springs.filter(|s| !s.is_zero()) else { continue };
            let local = [spring.in_plane, spring.in_plane, spring.normal];
            let mut per_area = Vec::with_capacity(self.area_shells[o].len());
            let mut total = [0.0; 6];
            for s in self.area_shells[o].clone() {
                let r = &self.shells[s].rot;
                let weights = self.shells[s].node_weights();
                let mut force = Vector3::zeros();
                for (&j, w) in self.shell_joints[s].iter().zip(&weights) {
                    let u = &displacements[j];
                    // Local displacement, local spring force, back to global.
                    let ul = Vector3::from_fn(|l, _| (0..3).map(|g| r[(l, g)] * u[g]).sum::<f64>());
                    let fl = Vector3::from_fn(|l, _| -w * local[l] * ul[l]);
                    let fg = r.transpose() * fl;
                    let p = Vector3::from(self.positions[j]);
                    let m = p.cross(&fg);
                    for d in 0..3 {
                        total[d] += fg[d];
                        total[3 + d] += m[d];
                    }
                    force += fg;
                }
                let area: f64 = weights.iter().sum();
                let fl = r * force;
                per_area.push(if area > 0.0 { [fl.x / area, fl.y / area, fl.z / area] } else { [0.0; 3] });
            }
            out.insert(*aid, AreaSpringResult { per_area, total });
        }
        out
    }

    /// Displacements of every node from a result (model joints from its
    /// joint map, generated joints from the meshed areas' results).
    pub(crate) fn node_displacements(&self, r: &StaticResult) -> Vec<[f64; 6]> {
        let mut out: Vec<[f64; 6]> = r.displacements.values().copied().collect();
        out.resize(self.curve_node_start, [0.0; 6]);
        out.extend(r.frame_nodes.iter().copied());
        out.resize(self.node_count(), [0.0; 6]);
        for (o, nodes) in self.area_nodes.iter().enumerate() {
            let (Some(nodes), Some(res)) = (nodes, r.areas.get(&self.area_ids[o]).and_then(|a| a.mesh.as_ref())) else { continue };
            for (&j, d) in nodes.iter().zip(&res.displacements) {
                if j >= self.joint_ids.len() {
                    out[j] = *d;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linalg::sparse::SparseLdlt;

    type Named = (String, &'static str);

    /// What each solver reports by itself (no skyline re-check): the (joint,
    /// DOF) of a mechanism, or those of the ill-conditioning warnings.
    fn native(model: &Model) -> [Result<Vec<Named>, Named>; 2] {
        let mut model = model.clone();
        model.options.equation_solver = EquationSolver::Sparse;
        let p = Prepared::new(&model).unwrap();
        let axial = vec![0.0; p.elements.len()];
        let SymmetricMatrix::Sparse(k, symbolic) = p.assemble_stiffness(&axial, None).unwrap() else {
            panic!("expected the sparse storage");
        };
        let skyline = SkylineFactor::factor(k.to_skyline(&p.first)).map(|f| f.diagnostics().clone());
        let sparse = SparseLdlt::factor(&k, symbolic).map(|f| f.diagnostics().clone());
        [skyline, sparse].map(|r| match r {
            Ok(d) => Ok(d.warnings.iter().map(|w| p.describe_equation(w.equation)).collect()),
            Err(PivotProblem::NonPositive { equation, .. }) => Err(p.describe_equation(equation)),
        })
    }

    fn section(m: &mut Model, factor: f64) -> SectionId {
        let mat = m.materials.insert(Material::steel("S", 355e6, 490e6));
        let mut props = SectionShape::Rectangle { depth: 0.4, width: 0.2 }.properties();
        props.area *= factor;
        props.i33 *= factor;
        props.i22 *= factor;
        props.torsion *= factor;
        m.sections.insert(FrameSection::new(format!("S{factor}"), mat, SectionShape::General(props)))
    }

    #[test]
    fn sparse_pivot_checks_find_mechanisms() {
        // Plane portal on pins with a beam pinned at both ends: a sway mechanism.
        let mut m = Model::new("mechanism");
        m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
        let s = section(&mut m, 1.0);
        let j: Vec<JointId> = [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [6.0, 0.0, 4.0], [6.0, 0.0, 0.0]]
            .iter()
            .map(|&p| m.add_joint(p))
            .collect();
        m.joints[j[0]].restraint = restraint::PINNED;
        m.joints[j[3]].restraint = restraint::PINNED;
        m.add_frame(j[0], j[1], s);
        let beam = m.add_frame(j[1], j[2], s);
        m.frames[beam].releases = Releases::PINNED;
        m.add_frame(j[3], j[2], s);
        let [skyline, sparse] = native(&m);
        // Both find it, at a DOF the sway moves (UX of the top joints, the
        // rotations of the columns): each solver names the one it eliminated
        // last, the skyline 4 RY (a base pin) and the sparse solver 2 UX.
        eprintln!("mechanism named by the skyline {skyline:?}, by the sparse solver {sparse:?}");
        let (Err(a), Err(b)) = (&skyline, &sparse) else { panic!("{skyline:?} {sparse:?}") };
        for (joint, dof) in [a, b] {
            assert!(["UX", "RY"].contains(dof), "{joint} {dof}");
        }
    }

    #[test]
    fn sparse_pivot_checks_find_ill_conditioning() {
        // A cantilever whose upper half is 1e8 times stiffer than its lower half.
        let mut m = Model::new("stiff link");
        let soft = section(&mut m, 1.0);
        let stiff = section(&mut m, 1.0e8);
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([0.0, 0.0, 3.0]);
        let c = m.add_joint([0.0, 0.0, 6.0]);
        m.joints[a].restraint = restraint::FIXED;
        m.add_frame(a, b, soft);
        m.add_frame(b, c, stiff);
        let [skyline, sparse] = native(&m);
        eprintln!("ill-conditioning named by the skyline {skyline:?}, by the sparse solver {sparse:?}");
        let (Ok(a), Ok(b)) = (&skyline, &sparse) else { panic!("{skyline:?} {sparse:?}") };
        assert!(!a.is_empty() && !b.is_empty(), "{a:?} {b:?}");
        // The digits are lost across the stiff member, at the end each solver
        // eliminates last: here both name joint 3 (UZ, RX, RY, RZ).
        for (joint, _) in a.iter().chain(b) {
            assert!(["2", "3"].contains(&joint.as_str()), "{a:?} {b:?}");
        }
    }
}
