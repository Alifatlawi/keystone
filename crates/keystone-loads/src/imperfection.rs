//! Equivalent sway imperfections of EN 1993-1-1 5.3.2 for building frames.
//!
//! The global initial sway imperfection (5.3.2(3) a), Eq. (5.5)) is
//!
//! ```text
//! φ = φ0 · αh · αm,   φ0 = 1/200,
//! αh = 2/√h with 2/3 ≤ αh ≤ 1.0   (h: height of the structure in m),
//! αm = √(0.5 · (1 + 1/m))         (m: columns in a row, counting only those
//!                                  carrying at least 50 % of the average
//!                                  column load in the vertical plane considered).
//! ```
//!
//! 5.3.2(7) allows the sway to be replaced by equivalent horizontal forces
//! φ·NEd, and for multi-storey frames (5.3.2(9)B) these act at every floor
//! and roof level. Keystone applies them in the same way as the AISC notional
//! loads ([`crate::notional`]): a pattern of type Notional per gravity pattern
//! and direction whose ratio is φ, so that at analysis time every joint gets
//! φ times the gravity load that pattern puts on it (the forces of a storey add
//! up to φ times its vertical load). The EN 1990 combination generator adds
//! them to the ULS combinations of the persistent and transient situations
//! with the factor of their gravity action, one direction at a time
//! (5.3.2(8)) and in both signs.
//!
//! Not automated: the exemption of 5.3.2(4)B (sway imperfections may be
//! disregarded where HEd ≥ 0.15·VEd), the storey-height φ for floor diaphragms
//! (5.3.2(5)B), the torsional effect of antimetric sway (5.3.2(10)) and bow
//! imperfections (5.3.2(3) b), which belong in the member checks.

use crate::notional::{self, NotionalOutcome, NotionalSpec};
use keystone_core::{FrameId, Model, NotionalDirection, PatternId};

/// Basic value φ0 of the global initial sway imperfection (5.3.2(3) a)).
pub const PHI_0: f64 = 1.0 / 200.0;

/// The global sway imperfection and its factors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwayImperfection {
    /// Height of the structure h, m.
    pub height: f64,
    /// Columns in a row m.
    pub columns: usize,
    pub phi_0: f64,
    /// αh = 2/√h, limited to [2/3, 1].
    pub alpha_h: f64,
    /// αm = √(0.5·(1 + 1/m)).
    pub alpha_m: f64,
    /// φ = φ0·αh·αm.
    pub phi: f64,
}

/// φ of Eq. (5.5) for a structure of height `height` (m) with `columns`
/// columns in a row (at least 1).
pub fn sway_imperfection(height: f64, columns: usize) -> SwayImperfection {
    let m = columns.max(1);
    let alpha_h = if height > 0.0 { (2.0 / height.sqrt()).clamp(2.0 / 3.0, 1.0) } else { 1.0 };
    let alpha_m = (0.5 * (1.0 + 1.0 / m as f64)).sqrt();
    SwayImperfection { height, columns: m, phi_0: PHI_0, alpha_h, alpha_m, phi: PHI_0 * alpha_h * alpha_m }
}

/// Vertical frame objects (columns), within a small slope tolerance.
fn columns(model: &Model) -> Vec<(FrameId, [f64; 3], [f64; 3])> {
    model
        .frames
        .iter()
        .filter_map(|(id, f)| {
            let a = model.joints.get(f.joint_i)?.position;
            let b = model.joints.get(f.joint_j)?.position;
            let (lo, hi) = if a[2] <= b[2] { (a, b) } else { (b, a) };
            let dz = hi[2] - lo[2];
            let horizontal = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2)).sqrt();
            (dz > 0.0 && horizontal <= 1e-3 * dz).then_some((id, lo, hi))
        })
        .collect()
}

/// Height of the structure: from the lowest column base to the highest
/// column top, or the vertical extent of the joints when there are no columns.
pub fn structure_height(model: &Model) -> f64 {
    let cols = columns(model);
    let (lo, hi) = if cols.is_empty() {
        model.joints.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (_, j)| (lo.min(j.position[2]), hi.max(j.position[2])))
    } else {
        cols.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| (lo.min(c.1[2]), hi.max(c.2[2])))
    };
    if hi > lo { hi - lo } else { 0.0 }
}

/// Columns in a row for sway in `direction`: the columns standing on the
/// lowest level are grouped into rows parallel to the direction (same Y for
/// sway in X, same X for sway in Y); the smallest row count is returned (fewer
/// columns give the larger αm). The 50 % load criterion of 5.3.2(3) is not
/// checked; give m by hand where columns carry little load.
pub fn columns_in_row(model: &Model, direction: NotionalDirection) -> usize {
    let cols = columns(model);
    let Some(base) = cols.iter().map(|c| c.1[2]).reduce(f64::min) else { return 1 };
    let tol = 1e-3 * structure_height(model).max(1.0);
    // The coordinate across the rows: Y for sway in X, X for sway in Y.
    let across = match direction {
        NotionalDirection::X => 1,
        NotionalDirection::Y => 0,
    };
    let mut rows: Vec<(f64, usize)> = Vec::new();
    for c in cols.iter().filter(|c| (c.1[2] - base).abs() <= tol) {
        match rows.iter_mut().find(|r| (r.0 - c.1[across]).abs() <= tol) {
            Some(r) => r.1 += 1,
            None => rows.push((c.1[across], 1)),
        }
    }
    rows.iter().map(|r| r.1).min().unwrap_or(1)
}

/// What [`add_sway_imperfection_patterns`] creates.
#[derive(Debug, Clone, PartialEq)]
pub struct SwaySpec {
    /// Gravity patterns the equivalent forces are derived from.
    pub gravity: Vec<PatternId>,
    /// Directions with their sway imperfection (φ may differ per direction
    /// through m).
    pub directions: Vec<(NotionalDirection, SwayImperfection)>,
}

impl SwaySpec {
    /// Both directions with the height and the columns in a row found in the
    /// model, from the default gravity patterns.
    pub fn from_model(model: &Model) -> Self {
        let h = structure_height(model);
        Self {
            gravity: notional::default_gravity_patterns(model),
            directions: NotionalDirection::ALL.iter().map(|&d| (d, sway_imperfection(h, columns_in_row(model, d)))).collect(),
        }
    }
}

/// Creates (or updates) one pattern of equivalent sway forces per gravity
/// pattern and direction, ratio φ, each with a linear static case of the same
/// name ("IMP-<gravity>-<direction>"). Existing notional patterns of the same
/// gravity pattern and direction (also AISC notional loads) are updated to φ.
pub fn add_sway_imperfection_patterns(model: &mut Model, spec: &SwaySpec) -> NotionalOutcome {
    let mut out = NotionalOutcome::default();
    for &(direction, imperfection) in &spec.directions {
        let one = NotionalSpec { gravity: spec.gravity.clone(), directions: vec![direction], ratio: imperfection.phi };
        let o = notional::add_notional_patterns_named(model, &one, "IMP");
        out.patterns.extend(o.patterns);
        out.cases.extend(o.cases);
        out.updated += o.updated;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{PatternType, templates};

    fn close(a: f64, b: f64, what: &str) {
        assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{what}: {a} vs {b}");
    }

    #[test]
    fn phi_by_hand() {
        // h = 7 m: αh = 2/√7 = 0.755929; m = 3: αm = √(0.5·(1 + 1/3)) = 0.816497;
        // φ = 0.755929·0.816497/200 = 1/324.04 = 0.00308607.
        let s = sway_imperfection(7.0, 3);
        close(s.alpha_h, 0.755_928_946, "αh");
        close(s.alpha_m, 0.816_496_581, "αm");
        close(s.phi, 0.003_086_067, "φ");
        // αh limits: h = 3 m gives 1.155 → 1.0; h = 16 m gives 0.5 → 2/3.
        close(sway_imperfection(3.0, 1).alpha_h, 1.0, "αh max");
        close(sway_imperfection(16.0, 1).alpha_h, 2.0 / 3.0, "αh min");
        // One column: αm = 1, φ = φ0·αh; many columns: αm → √0.5.
        close(sway_imperfection(3.0, 1).phi, 1.0 / 200.0, "φ = φ0");
        assert!((sway_imperfection(16.0, 1_000_000).alpha_m - 0.5f64.sqrt()).abs() < 1e-6, "αm → √0.5");
        // Zero columns count as one.
        assert_eq!(sway_imperfection(7.0, 0).columns, 1);
    }

    #[test]
    fn height_and_columns_from_the_model() {
        // 3 × 2 bays (X × Y), 2 storeys of 3.5 m: h = 7 m; 4 columns in each
        // row along X (3 rows), 3 in each row along Y (4 rows).
        let m = templates::space_frame(3, 6.0, 2, 5.0, 2, 3.5);
        close(structure_height(&m), 7.0, "h");
        assert_eq!(columns_in_row(&m, NotionalDirection::X), 4);
        assert_eq!(columns_in_row(&m, NotionalDirection::Y), 3);
        let spec = SwaySpec::from_model(&m);
        // X: αm = √(0.5·1.25) = 0.790569, φ = 0.755929·0.790569/200 = 0.00298807.
        close(spec.directions[0].1.phi, 0.002_988_072, "φ X");
        // Y: m = 3 as above: φ = 0.00308607.
        close(spec.directions[1].1.phi, 0.003_086_067, "φ Y");
    }

    #[test]
    fn patterns_carry_phi_and_their_forces_add_up_to_phi_times_gravity() {
        let mut m = templates::space_frame(3, 6.0, 2, 5.0, 2, 3.5);
        let spec = SwaySpec::from_model(&m);
        let out = add_sway_imperfection_patterns(&mut m, &spec);
        assert_eq!(out.patterns.len(), 2 * spec.gravity.len());
        assert_eq!(out.cases.len(), out.patterns.len());
        let dead = m.patterns.find("DEAD").unwrap();
        let x = out.patterns.iter().copied().find(|&p| m.patterns[p].notional.is_some_and(|n| n.gravity == dead && n.direction == NotionalDirection::X)).unwrap();
        assert_eq!(m.patterns[x].name, "IMP-DEAD-X");
        assert_eq!(m.patterns[x].kind, PatternType::Notional);
        close(m.patterns[x].notional.unwrap().ratio, spec.directions[0].1.phi, "ratio = φ");
        // Analysis: the base shear in X of the imperfection case is φ times the
        // total gravity load of DEAD (5.3.2(7): φ·NEd per storey, summed).
        let results = keystone_solver::analyze(&m).unwrap();
        let case = notional::case_of_pattern(&m, x).unwrap();
        let gravity_case = notional::case_of_pattern(&m, dead).unwrap();
        let sum = |c, k: usize| results.envelope(keystone_core::ResultSource::Case(c)).unwrap().0.reactions.values().map(|r| r[k]).sum::<f64>();
        let vertical = sum(gravity_case, 2);
        let shear = sum(case, 0);
        assert!(vertical > 0.0);
        close(-shear, spec.directions[0].1.phi * vertical, "ΣHx = φ·ΣV");
        // Running again updates the ratio instead of adding patterns.
        let again = add_sway_imperfection_patterns(&mut m, &spec);
        assert!(again.cases.is_empty());
        assert_eq!(again.updated, out.patterns.len());
    }
}
