//! Named support types and partial-fixity releases against hand
//! calculations.
//!
//! Partial fixity (a rotational spring k between the beam end j and its
//! joint), beam fixed at i, joint j fixed, uniform load w, no shear
//! deformation. Slope-deflection with the beam-end rotation θ at j (support
//! rotation zero):
//!   M_ji = wL²/12 + (4EI/L)·θ,   M_ij = −wL²/12 + (2EI/L)·θ,
//! and the spring carries M_ji: M_ji + k·θ = 0, so θ = −(wL²/12)/(k + 4EI/L):
//!   M_j = (wL²/12) · k / (k + 4EI/L)
//!   M_i = (wL²/12) · (k + 6EI/L) / (k + 4EI/L)
//! k → ∞ gives wL²/12 at both ends; k = 0 gives 0 and wL²/8 (propped
//! cantilever). With α = kL/EI: M_j = (wL²/12)·α/(α + 4).

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;

fn setup(p: SectionProperties) -> (Model, SectionId) {
    let mut m = Model::new("supports and releases");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: 0.3,
        alpha: 1.2e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)));
    (m, sec)
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})");
}

/// End moments (M at i, M at j, as positive hogging values) of a fixed-fixed
/// beam with a rotational partial-fixity spring `k` on M3 at end j.
fn beam_with_spring(k: f64, released: bool) -> (f64, f64, f64, f64) {
    let (l, w, i) = (6.0, 12.0e3, 8.0e-5);
    let (mut m, sec) = setup(SectionProperties { area: 0.01, i33: i, i22: 4.0e-5, torsion: 1.0e-5, ..Default::default() });
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, sec);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::FIXED;
    m.frames[f].releases.j[5] = released;
    m.frames[f].releases.spring_j[5] = k;
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Dead, 0.0);
    m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let fr = &s.frames[&f];
    let (mi, mj) = (-fr.forces[0][5], -fr.forces.last().unwrap()[5]);
    // The support moment at b equals the spring moment.
    let ry = s.reactions[&b][4].abs();
    (mi, mj, ry, E * i / l)
}

#[test]
fn partial_fixity_end_moment_matches_slope_deflection() {
    let (l, w) = (6.0, 12.0e3);
    let fem = w * l * l / 12.0;
    for alpha in [0.5, 2.0, 4.0, 25.0] {
        let ei_l = E * 8.0e-5 / l;
        let k = alpha * ei_l;
        let (mi, mj, ry, _) = beam_with_spring(k, true);
        let expect_j = fem * k / (k + 4.0 * ei_l);
        let expect_i = fem * (k + 6.0 * ei_l) / (k + 4.0 * ei_l);
        assert_close(mj, expect_j, 1e-10, &format!("M_j at α = {alpha}"));
        assert_close(mi, expect_i, 1e-10, &format!("M_i at α = {alpha}"));
        assert_close(ry, expect_j, 1e-10, &format!("support moment at α = {alpha}"));
    }
    // α = 4 (k = 4EI/L): M_j = wL²/24, M_i = 5wL²/48 (hand values).
    let ei_l = E * 8.0e-5 / l;
    let (mi, mj, _, _) = beam_with_spring(4.0 * ei_l, true);
    assert_close(mj, w * l * l / 24.0, 1e-10, "M_j = wL²/24");
    assert_close(mi, 5.0 * w * l * l / 48.0, 1e-10, "M_i = 5wL²/48");
}

#[test]
fn partial_fixity_limits() {
    let (l, w) = (6.0, 12.0e3);
    // A released component with no spring is a hinge: propped cantilever.
    let (mi, mj, _, _) = beam_with_spring(0.0, true);
    assert_close(mi, w * l * l / 8.0, 1e-10, "k = 0: M_i = wL²/8");
    assert!(mj.abs() < 1e-6 * mi);
    // A very stiff spring tends to the fixed end.
    let (mi, mj, _, ei_l) = beam_with_spring(1.0e6 * E * 8.0e-5 / l, true);
    assert_close(mj, w * l * l / 12.0, 1e-5, "k → ∞: M_j");
    assert_close(mi, w * l * l / 12.0, 1e-5, "k → ∞: M_i");
    assert!(ei_l > 0.0);
    // A spring on a component that is not released does nothing.
    let (mi, mj, _, _) = beam_with_spring(1.0e3, false);
    assert_close(mi, w * l * l / 12.0, 1e-10, "not released: M_i");
    assert_close(mj, w * l * l / 12.0, 1e-10, "not released: M_j");
}

/// An axial partial-fixity spring at the fixed end of a bar pulled at its
/// free end: the two act in series, u = P/k + P·L/(E·A).
#[test]
fn axial_partial_fixity_acts_in_series() {
    let (l, p, area, k) = (4.0, 50.0e3, 2.0e-3, 2.0e7);
    let (mut m, sec) = setup(SectionProperties { area, i33: 1e-5, i22: 1e-5, torsion: 1e-5, ..Default::default() });
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, sec);
    m.joints[a].restraint = restraint::FIXED;
    m.frames[f].releases.i[0] = true;
    m.frames[f].releases.spring_i[0] = k;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(s.displacements[&b][0], p / k + p * l / (E * area), 1e-10, "tip displacement");
    assert_close(s.frames[&f].forces[0][0], p, 1e-10, "axial force");
}

/// A support type with rotated axes (an inclined roller, B = 30°) assigned
/// from the type: the reaction is normal to the rolling plane,
/// R = P / (2 cos 30°), the same as setting the joint's values by hand.
#[test]
fn inclined_roller_from_a_support_type() {
    let (l, p) = (6.0, 40.0e3);
    let (mut m, sec) = setup(SectionProperties { area: 0.01, i33: 8.0e-5, i22: 4.0e-5, torsion: 1.0e-5, ..Default::default() });
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, sec);
    let pinned = m.preset_support_type(SupportPreset::Pinned);
    m.assign_support_type([a], pinned);
    let mut inclined = SupportPreset::Roller.support_type();
    inclined.name = "Inclined roller".into();
    inclined.axes = Some([0.0, 30.0, 0.0]);
    let roller = m.support_types.insert(inclined);
    m.assign_support_type([b], roller);
    assert_eq!(m.joints[b].local_axes, Some([0.0, 30.0, 0.0]));
    assert_eq!(m.joints[b].restraint, [false, false, true, false, false, false]);
    assert_eq!(m.support_type_of(b), Some(roller));
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_frame_load(pat, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.5, value: p });
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let (sn, cs) = 30f64.to_radians().sin_cos();
    let n = [-sn, 0.0, cs]; // local 3 of the roller
    let size = p / (2.0 * cs);
    let rb = s.reactions[&b];
    for d in 0..3 {
        assert!((rb[d] - size * n[d]).abs() < 1e-9 * p, "roller reaction {rb:?} not along {n:?}");
    }
    assert_close(s.reactions[&a][0], p / 2.0 * sn / cs, 1e-10, "pin horizontal reaction");
}

/// A spring support type: the joint gets the spring, and editing the type
/// changes the joint's stiffness (u = P/k).
#[test]
fn spring_support_type_and_type_edit() {
    let (l, p) = (3.0, 10.0e3);
    let (mut m, sec) = setup(SectionProperties { area: 0.01, i33: 8.0e-5, i22: 4.0e-5, torsion: 1.0e-5, ..Default::default() });
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([l, 0.0, 0.0]);
    m.add_frame(a, b, sec);
    let fixed = m.preset_support_type(SupportPreset::Fixed);
    m.assign_support_type([a], fixed);
    // A vertical spring under the tip of a cantilever acts in parallel with
    // the cantilever's bending stiffness 3EI/L³.
    let k1 = 5.0e6;
    let t = m.support_types.insert(SupportType {
        name: "Spring".into(),
        dofs: [DofSupport::Free, DofSupport::Free, DofSupport::Spring(k1), DofSupport::Free, DofSupport::Free, DofSupport::Free],
        axes: None,
    });
    m.assign_support_type([b], t);
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let kb = 3.0 * E * 8.0e-5 / l.powi(3);
    let r = analyze(&m).unwrap();
    assert_close(-static_result(&r, case).displacements[&b][2], p / (k1 + kb), 1e-10, "u = P/(k + 3EI/L³)");
    let mut edited = m.support_types[t].clone();
    edited.dofs[2] = DofSupport::Spring(2.0 * k1);
    assert_eq!(m.update_support_type(t, edited), 1);
    let r = analyze(&m).unwrap();
    assert_close(-static_result(&r, case).displacements[&b][2], p / (2.0 * k1 + kb), 1e-10, "after the type edit");
}
