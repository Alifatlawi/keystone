//! Centres of rigidity of rigid diaphragms by unit loads.
//!
//! The centre of rigidity of a diaphragm is the point in its plane where a
//! horizontal force turns that diaphragm by nothing, while every other
//! diaphragm and joint of the structure moves freely (unloaded). It is found
//! from three load cases on the elastic stiffness (no P-Delta), each with a
//! unit action at the diaphragm's master (the centre of mass of its joints):
//! a force Fx = 1, a force Fy = 1 and a moment Mz = 1, which turn the
//! diaphragm by θx, θy and θt. A force Fy at x turns it by θy + (x − xm)·θt,
//! zero at x = xm − θy/θt; a force Fx at y turns it by θx − (y − ym)·θt, zero
//! at y = ym + θx/θt.
//!
//! For a single storey this is the classical Σk·x / Σk of the lateral load
//! resisting elements (with their full coupling, braces, walls and frame
//! action included); for a multi-storey building it is the definition ETABS
//! uses (the other floors unloaded). All three cases share one factorisation.

use super::prepared::Prepared;
use crate::assembly::{MasterSource, Owner};
use crate::error::AnalysisError;
use keystone_core::*;
use serde::Serialize;

/// Stiffness centre of one rigid diaphragm.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiaphragmRigidity {
    pub diaphragm: DiaphragmId,
    /// Centre of mass of the diaphragm's joints (the master point), m.
    pub master: [f64; 3],
    /// Centre of rigidity [x, y], m (`None` when the diaphragm does not turn
    /// under a moment, e.g. when it is restrained).
    pub centre: Option<[f64; 2]>,
    /// Diaphragm rotation under a unit Fx, Fy and Mz at the master (rad).
    pub rotations: [f64; 3],
    /// Translations [ux, uy] of the master under the unit forces Fx and Fy.
    pub translations: [f64; 2],
}

/// Centres of rigidity of every rigid diaphragm of the model (diaphragms with
/// at least two joints, with UX, UY and RZ active).
pub fn centres_of_rigidity(model: &Model) -> Result<Vec<DiaphragmRigidity>, AnalysisError> {
    let prepared = Prepared::new(model)?;
    // Floor diaphragms only (they come first among the masters).
    let floors = prepared.masters.iter().take_while(|m| matches!(m.source, MasterSource::Diaphragm(_))).count();
    if floors == 0 {
        return Ok(Vec::new());
    }
    let mut warnings = Vec::new();
    let zero = vec![0.0; prepared.elements.len()];
    let state = prepared.factorize(&zero, None, &mut warnings, false)?;
    let mut eqs = vec![[usize::MAX; 3]; floors];
    for (eq, owner) in prepared.owners.iter().enumerate() {
        if let Owner::Master(m, d) = *owner {
            if m >= floors {
                continue;
            }
            let k = match d {
                0 => 0,
                1 => 1,
                _ => 2,
            };
            eqs[m][k] = eq;
        }
    }
    let mut rhs: Vec<Vec<f64>> = Vec::with_capacity(3 * eqs.len());
    for e in &eqs {
        for &eq in e {
            let mut b = vec![0.0; prepared.neq];
            b[eq] = 1.0;
            rhs.push(b);
        }
    }
    state.matrix.solve_many(&mut rhs);
    let out = prepared
        .masters[..floors]
        .iter()
        .zip(&eqs)
        .enumerate()
        .map(|(m, (master, e))| {
            let [fx, fy, mz] = [&rhs[3 * m], &rhs[3 * m + 1], &rhs[3 * m + 2]];
            let rot = [fx[e[2]], fy[e[2]], mz[e[2]]];
            let [xm, ym, _] = master.position;
            // The stiffness is positive definite, so θt > 0 unless RZ has no equation.
            let centre = (rot[2] > 0.0 && rot[2].is_finite()).then(|| [xm - rot[1] / rot[2], ym + rot[0] / rot[2]]);
            let MasterSource::Diaphragm(id) = master.source else { unreachable!("floor diaphragms come first") };
            DiaphragmRigidity { diaphragm: id, master: master.position, centre, rotations: rot, translations: [fx[e[0]], fy[e[1]]] }
        })
        .collect();
    Ok(out)
}
