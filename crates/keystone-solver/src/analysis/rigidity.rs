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
//!
//! A storey without a rigid diaphragm has no unique centre of rigidity (its
//! floor deforms in its plane). [`storey_centres_of_rigidity`] then makes its
//! floor rigid for this calculation only (a temporary diaphragm of every
//! joint at its level; mesh joints of areas whose corners are all on it
//! follow), the other floors as modelled, and applies the same three unit
//! loads: the centre of the storey's lateral load resisting elements with a
//! rigid floor, Σk·x / Σk for independent elements. This is what the CSI
//! programs recommend doing by hand (analyse with rigid diaphragms to find the
//! centres); the result is reported with [`RigidityBasis::FloorMadeRigid`].
//! One factorisation per such storey.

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
    rigidity_of(model, None)
}

/// How a storey's centre of rigidity was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RigidityBasis {
    /// The storey's own rigid diaphragm.
    Diaphragm,
    /// The storey has no rigid diaphragm: its floor was made rigid for this
    /// calculation only.
    FloorMadeRigid,
}

/// Centre of rigidity of one storey.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyRigidity {
    pub storey: StoreyId,
    pub basis: RigidityBasis,
    /// The unit-load results (the diaphragm is the storey's, or the
    /// temporary one of a floor made rigid, which is not in the model).
    pub rigidity: DiaphragmRigidity,
}

/// The rigid diaphragm of a storey: the one linked to it, else the only one
/// of the joints at its level.
pub fn storey_floor_diaphragm(model: &Model, id: StoreyId, tol: f64) -> Option<DiaphragmId> {
    let s = model.storeys.get(id)?;
    model.storey_diaphragm(id).or_else(|| keystone_core::model::storeys::diaphragm_at(model, s.elevation, tol))
}

/// Centres of rigidity of every storey: of its rigid diaphragm, or, for a
/// storey without one whose level has no diaphragm at all, with its floor
/// made rigid for the calculation (see the module notes). Storeys whose
/// level has joints of several diaphragms, or fewer than two joints, are
/// left out.
pub fn storey_centres_of_rigidity(model: &Model) -> Result<Vec<StoreyRigidity>, AnalysisError> {
    let tol = keystone_core::model::storeys::levels::level_tolerance(model);
    let storeys = model.storeys_bottom_up();
    let mut out = Vec::new();
    let with_diaphragm: Vec<(StoreyId, Option<DiaphragmId>)> = storeys.iter().map(|(id, _)| (*id, storey_floor_diaphragm(model, *id, tol))).collect();
    if with_diaphragm.iter().any(|(_, d)| d.is_some()) {
        let rigid = centres_of_rigidity(model)?;
        for (id, d) in &with_diaphragm {
            if let Some(r) = d.and_then(|d| rigid.iter().find(|r| r.diaphragm == d)) {
                out.push(StoreyRigidity { storey: *id, basis: RigidityBasis::Diaphragm, rigidity: r.clone() });
            }
        }
    }
    let active = model.options.active_dofs;
    if !(active[0] && active[1] && active[5]) {
        return Ok(out);
    }
    for ((id, s), (_, d)) in storeys.iter().zip(&with_diaphragm) {
        if d.is_some() {
            continue;
        }
        let level: Vec<JointId> = model.joints.iter().filter(|(_, j)| (j.position[2] - s.elevation).abs() <= tol).map(|(j, _)| j).collect();
        if level.len() < 2 || level.iter().any(|&j| model.joints[j].diaphragm.is_some()) {
            continue;
        }
        let mut m = model.clone();
        let temp = m.diaphragms.insert(Diaphragm { name: format!("~rigid floor {}", s.name) });
        for &j in &level {
            m.joints[j].diaphragm = Some(temp);
        }
        if let Some(r) = rigidity_of(&m, Some(temp))?.into_iter().next() {
            out.push(StoreyRigidity { storey: *id, basis: RigidityBasis::FloorMadeRigid, rigidity: r });
        }
    }
    Ok(out)
}

/// Centres of rigidity of the floor diaphragms (only `only` when given).
fn rigidity_of(model: &Model, only: Option<DiaphragmId>) -> Result<Vec<DiaphragmRigidity>, AnalysisError> {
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
    let wanted: Vec<bool> = prepared.masters[..floors]
        .iter()
        .map(|m| match (m.source, only) {
            (MasterSource::Diaphragm(id), Some(o)) => id == o,
            _ => true,
        })
        .collect();
    let mut rhs: Vec<Vec<f64>> = Vec::with_capacity(3 * eqs.len());
    for (e, _) in eqs.iter().zip(&wanted).filter(|(_, w)| **w) {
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
        .zip(&wanted)
        .filter(|(_, w)| **w)
        .map(|(x, _)| x)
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
