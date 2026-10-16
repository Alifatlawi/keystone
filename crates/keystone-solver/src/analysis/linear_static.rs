//! Linear static solution: factorisation, back-substitution and result recovery.

use crate::elements::frame::{Mat12, Vec12};
use crate::error::AnalysisError;
use crate::linalg::skyline::{PivotProblem, Skyline};
use crate::results::*;
use crate::assembly::DofMap;
use super::prepared::Prepared;
use super::loads::CaseLoads;
use keystone_core::*;
use nalgebra::{DMatrix, DVector, Vector3};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// A factorised stiffness state (unstressed or P-Delta).
pub(crate) struct StiffnessState {
    pub(crate) matrix: Skyline,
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
        warnings: &mut Vec<String>,
        pdelta: bool,
    ) -> Result<StiffnessState, AnalysisError> {
        let mut k = self.assemble_stiffness(axial, scales.as_deref());
        let diag: Vec<f64> = (0..self.neq).map(|i| k.diag(i)).collect();
        self.factor_checked(&mut k, warnings, pdelta)?;
        Ok(StiffnessState { matrix: k, diag, axial: axial.to_vec(), scales })
    }

    /// Factorises `k` in place, reporting ill-conditioning and mechanisms by joint.
    pub(crate) fn factor_checked(&self, k: &mut Skyline, warnings: &mut Vec<String>, pdelta: bool) -> Result<(), AnalysisError> {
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
        Ok(())
    }

    /// Solves one static case and recovers all results.
    pub(crate) fn solve_static(&self, state: &StiffnessState, loads: &CaseLoads) -> StaticResult {
        let (displacements, end_forces, shell_forces) = self.solve_raw(state, loads);
        self.recover(&displacements, &end_forces, &shell_forces, loads)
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

        let displacements: Vec<[f64; 6]> = (0..self.joint_ids.len())
            .map(|j| {
                let mut u = loads.prescribed[j];
                for d in 0..6 {
                    if self.dof[j][d].n > 0 {
                        u[d] = self.dof[j][d].value(&rhs);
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

    pub(crate) fn recover(&self, displacements: &[[f64; 6]], end_forces: &[Vec12], shell_forces: &[DVector<f64>], loads: &CaseLoads) -> StaticResult {
        let mut result = self.recover_raw(displacements, end_forces, shell_forces, loads);
        result.clean_roundoff(1e-11);
        result
    }

    /// Like [`Self::recover`] without removing round-off. Every value is linear in
    /// (displacements, end forces, loads), which time history recovery relies on.
    pub(crate) fn recover_raw(&self, displacements: &[[f64; 6]], end_forces: &[Vec12], shell_forces: &[DVector<f64>], loads: &CaseLoads) -> StaticResult {
        let nj = self.joint_ids.len();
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

        // One result per frame object, assembled from its pieces.
        let frames: BTreeMap<FrameId, FrameResult> = self
            .stations
            .par_iter()
            .enumerate()
            .map(|(o, st)| {
                let mut forces = Vec::with_capacity(st.xs.len());
                let mut deflections = Vec::with_capacity(st.xs.len());
                for (e, xs) in &st.runs {
                    let (e, el) = (*e, &self.elements[*e]);
                    let el_loads = &loads.elements[e];
                    forces.extend(xs.iter().map(|&x| el.section_forces(&end_forces[e], el_loads, x)));
                    let u_local = self.local_displacements(e, displacements);
                    deflections.extend(el.deflections(&end_forces[e], el_loads, &u_local, xs));
                }
                (self.frame_ids[o], FrameResult { stations: st.xs.clone(), forces, deflections })
            })
            .collect();
        let areas: BTreeMap<AreaId, AreaResult> = self
            .shells
            .par_iter()
            .enumerate()
            .map(|(s, shell)| {
                let u = self.shell_local_displacements(s, displacements);
                (self.area_ids[s], AreaResult { forces: shell.resultants(&u, &loads.shells[s]) })
            })
            .collect();

        StaticResult {
            displacements: self.joint_ids.iter().copied().zip(displacements.iter().copied()).collect(),
            reactions,
            frames,
            areas,
            base_reaction: base,
        }
    }
}
