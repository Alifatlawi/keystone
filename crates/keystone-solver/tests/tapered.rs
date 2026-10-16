//! Tapered (non-prismatic) members against closed forms, published haunch
//! constants and fine models of prismatic sub-elements.
//!
//! - Cantilevers with I(x) = I0·(1 − αx/L) and with the depth of a rectangle
//!   varying linearly (I ∝ h³, shear deformation included): closed-form tip
//!   deflection and rotation by virtual work.
//! - Haunched fixed-fixed beams: PCA, *Handbook of Frame Constants* (1958),
//!   as reproduced in Hibbeler, *Structural Analysis*, Table 13-1 (straight
//!   haunches, rectangular section of constant width): carry-over factor C,
//!   stiffness factor k (K = k·E·I_C/L) and uniform-load fixed-end moment
//!   coefficient m (FEM = m·w·L²); and Hibbeler's two-span haunched girder
//!   (slope-deflection example: M_AB = 348.48, M_BA = 301.44 k·ft).
//! - Convergence of 25, 50 and 100 prismatic sub-elements to the tapered
//!   element; modes of a tapered cantilever and P-Delta of a tapered column
//!   against fine prismatic models.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})");
}

fn material(m: &mut Model, unit_mass: f64) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: 0.25,
        alpha: 1.0e-5,
        unit_weight: unit_mass * GRAVITY,
        unit_mass,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn general(area: f64, i33: f64, i22: f64) -> SectionShape {
    SectionShape::General(SectionProperties { area, torsion: 1.0e-4, i33, i22, ..Default::default() })
}

fn rect(depth: f64) -> SectionShape {
    SectionShape::Rectangle { depth, width: 0.3 }
}

/// No shear deformation (the published constants are for bending only).
const NO_SHEAR: PropertyModifiers = PropertyModifiers { as2: 0.0, as3: 0.0, ..PropertyModifiers::ONE };

fn static_result(r: &AnalysisResults, case: CaseId) -> StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s.clone(),
        _ => panic!("not static"),
    }
}

/// A plane (XZ) model with one material.
fn plane_model(unit_mass: f64) -> (Model, MaterialId) {
    let mut m = Model::new("tapered");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let mat = material(&mut m, unit_mass);
    (m, mat)
}

/// Cantilever along X fixed at x = 0 with a tip load P (−Z): tip deflection
/// and rotation.
fn cantilever_tip(section: FrameSection, l: f64, p: f64, pieces: usize) -> (f64, f64) {
    let (mut m, mat) = plane_model(0.0);
    let s = m.sections.insert(FrameSection { material: mat, ..section });
    let a = m.add_joint([0.0; 3]);
    let b = m.add_joint([l, 0.0, 0.0]);
    m.add_frame(a, b, s);
    m.joints[a].restraint = restraint::FIXED;
    // Interior joints with a negligible mass split the member for analysis.
    for k in 1..pieces {
        let j = m.add_joint([l * k as f64 / pieces as f64, 0.0, 0.0]);
        m.joints[j].mass = [1e-30, 0.0, 0.0, 0.0, 0.0, 0.0];
    }
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = static_result(&analyze(&m).unwrap(), case);
    let u = r.displacements[&b];
    (-u[2], u[4])
}

#[test]
fn cantilever_with_linearly_varying_inertia() {
    let (l, p, i0, alpha): (f64, f64, f64, f64) = (4.0, 1.0e4, 2.0e-4, 0.5);
    let taper = Taper {
        segments: vec![TaperSegment {
            variation: TaperVariation::Properties { i33: InertiaVariation::Linear, i22: InertiaVariation::Linear },
            ..TaperSegment::to(general(0.01, i0 * (1.0 - alpha), i0))
        }],
    };
    let sec = FrameSection::tapered("T", MaterialId(0), general(0.01, i0, i0), taper);
    // δ = P·L³/(E·I0)·[1.5α² − α − (1−α)²·ln(1−α)]/α³,
    // θ = P·L²/(E·I0)·[α + (1−α)·ln(1−α)]/α².
    let ln = (1.0 - alpha).ln();
    let delta = p * l.powi(3) / (E * i0) * (1.5 * alpha * alpha - alpha - (1.0 - alpha).powi(2) * ln) / alpha.powi(3);
    let theta = p * l * l / (E * i0) * (alpha + (1.0 - alpha) * ln) / (alpha * alpha);
    assert_close(delta * E * i0 / (p * l.powi(3)), 0.386_294_361, 1e-8, "coefficient");
    for pieces in [1, 3] {
        let (d, t) = cantilever_tip(sec.clone(), l, p, pieces);
        assert_close(d, delta, 1e-10, "tip deflection");
        assert_close(t, theta, 1e-10, "tip rotation");
    }
}

#[test]
fn cantilever_with_linearly_varying_depth_and_shear() {
    // A rectangle 0.3 wide whose depth goes from 0.8 to 0.4 (α = 0.5): exact
    // properties from the interpolated dimensions; shear area 5/6·A.
    let (l, p, alpha, d0): (f64, f64, f64, f64) = (5.0, 2.0e5, 0.5, 0.8);
    let sec = FrameSection::tapered("T", MaterialId(0), rect(d0), Taper::linear(rect(d0 * (1.0 - alpha))));
    let i0 = 0.3 * d0.powi(3) / 12.0;
    let g = E / (2.0 * 1.25);
    let ln = (1.0 - alpha).ln();
    // Bending: P·L³/(E·I0)·[−ln(1−α) − α − α²/2]/α³; shear: P·L/(G·5/6·b·d0)·(−ln(1−α))/α.
    let bending = p * l.powi(3) / (E * i0) * (-ln - alpha - alpha * alpha / 2.0) / alpha.powi(3);
    let shear = p * l / (g * 5.0 / 6.0 * 0.3 * d0) * (-ln) / alpha;
    let (d, _) = cantilever_tip(sec, l, p, 1);
    assert_close(d, bending + shear, 1e-10, "tip deflection with shear");
}

/// A rectangular beam of constant width with straight haunches: depth
/// (1 + r)·h_C at the supports falling linearly to h_C at a·L.
fn haunched(l: f64, (ai, ri): (f64, f64), (aj, rj): (f64, f64), hc: f64) -> FrameSection {
    let seg = |a: f64, end: f64| TaperSegment { length: a * l, absolute: true, ..TaperSegment::to(rect(end)) };
    let taper = Taper {
        segments: vec![
            seg(ai, hc),
            TaperSegment { length: 1.0, ..TaperSegment::to(rect(hc)) },
            seg(aj, (1.0 + rj) * hc),
        ],
    };
    FrameSection { modifiers: NO_SHEAR, ..FrameSection::tapered("H", MaterialId(0), rect((1.0 + ri) * hc), taper) }
}

/// Constants of a haunched member between joints A (x = 0) and B (x = L):
/// [C_AB, k_AB, m_AB, m_BA].
fn haunch_constants(section: FrameSection, l: f64, hc: f64, split: Option<usize>) -> [f64; 4] {
    let ic = 0.3 * hc.powi(3) / 12.0;
    let build = |m: &mut Model, mat| -> (JointId, JointId, FrameId) {
        let a = m.add_joint([0.0; 3]);
        let b = m.add_joint([l, 0.0, 0.0]);
        let f = match split {
            None => {
                let s = m.sections.insert(FrameSection { material: mat, ..section.clone() });
                m.add_frame(a, b, s)
            }
            // Prismatic sub-elements with the properties at their midpoints.
            Some(n) => {
                let mut prev = a;
                let mut first = None;
                for k in 0..n {
                    let x = l * (k as f64 + 0.5) / n as f64;
                    let p = section.properties_at(l, x);
                    let s = m.sections.insert(FrameSection {
                        modifiers: NO_SHEAR,
                        ..FrameSection::new(format!("P{k}"), mat, SectionShape::General(p))
                    });
                    let next = if k + 1 == n { b } else { m.add_joint([l * (k + 1) as f64 / n as f64, 0.0, 0.0]) };
                    let f = m.add_frame(prev, next, s);
                    first.get_or_insert(f);
                    prev = next;
                }
                first.unwrap()
            }
        };
        (a, b, f)
    };
    // Stiffness and carry-over: moment M at A (translations held), B fixed.
    let (mut m, mat) = plane_model(0.0);
    let (a, b, _) = build(&mut m, mat);
    m.joints[a].restraint = restraint::PINNED;
    m.joints[b].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("M", PatternType::Other, 0.0);
    let mo = 1.0e5;
    m.add_joint_load(pat, a, [0.0, 0.0, 0.0, 0.0, mo, 0.0]);
    let r = static_result(&analyze(&m).unwrap(), case);
    let k = mo / r.displacements[&a][4] * l / (E * ic);
    let c = r.reactions[&b][4] / mo;
    // Fixed-end moments of a uniform load.
    let (mut m, mat) = plane_model(0.0);
    let (a, b, _) = build(&mut m, mat);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Other, 0.0);
    let w = 1.0e4;
    let frames: Vec<FrameId> = m.frames.ids().collect();
    for f in frames {
        m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    }
    let r = static_result(&analyze(&m).unwrap(), case);
    let wl2 = w * l * l;
    [c, k, -r.reactions[&a][4] / wl2, r.reactions[&b][4] / wl2]
}

#[test]
fn haunched_beam_matches_the_pca_tables() {
    let (l, hc) = (10.0, 0.5);
    // Symmetric straight haunches a = 0.3, r = 1.0: C = 0.705, k = 10.85, m = 0.1034.
    let [c, k, ma, mb] = haunch_constants(haunched(l, (0.3, 1.0), (0.3, 1.0), hc), l, hc, None);
    eprintln!("a = 0.3, r = 1: C = {c:.5}, k = {k:.4}, m = {ma:.5} / {mb:.5}");
    assert_close(c, 0.705, 1e-3, "carry-over factor");
    assert_close(k, 10.85, 5e-4, "stiffness factor");
    assert_close(ma, 0.1034, 5e-4, "FEM coefficient at A");
    assert_close(mb, 0.1034, 5e-4, "FEM coefficient at B");
    // a = 0.2, r = 1.5 both ends: C = 0.691, k = 9.08, m = 0.1021.
    let [c, k, ma, _] = haunch_constants(haunched(l, (0.2, 1.5), (0.2, 1.5), hc), l, hc, None);
    assert_close(c, 0.691, 1e-3, "carry-over factor");
    assert_close(k, 9.08, 6e-4, "stiffness factor");
    assert_close(ma, 0.1021, 5e-4, "FEM coefficient");
    // Unequal haunches aA = 0.3, aB = 0.2, r = 1: C_AB = 0.622, k_AB = 10.06, m_AB = 0.1089, m_BA = 0.0942.
    let [c, k, ma, mb] = haunch_constants(haunched(l, (0.3, 1.0), (0.2, 1.0), hc), l, hc, None);
    assert_close(c, 0.622, 1e-3, "carry-over factor A→B");
    assert_close(k, 10.06, 5e-4, "stiffness factor at A");
    assert_close(ma, 0.1089, 5e-4, "FEM coefficient at A");
    assert_close(mb, 0.0942, 6e-4, "FEM coefficient at B");
}

/// Prismatic sub-elements (midpoint properties) converge to the tapered
/// element at second order; 100 of them agree to about 1e-4.
#[test]
fn prismatic_sub_elements_converge_to_the_tapered_element() {
    let (l, hc) = (10.0, 0.5);
    let sec = haunched(l, (0.3, 1.0), (0.2, 1.0), hc);
    let exact = haunch_constants(sec.clone(), l, hc, None);
    let mut errors = Vec::new();
    for n in [25, 50, 100] {
        let approx = haunch_constants(sec.clone(), l, hc, Some(n));
        let err = (0..4).map(|q| ((approx[q] - exact[q]) / exact[q]).abs()).fold(0.0, f64::max);
        eprintln!("{n} prismatic sub-elements: largest difference {err:.2e}");
        errors.push(err);
    }
    assert!(errors[2] < 2e-4, "{errors:?}");
    // Halving the sub-elements' length divides the difference by about 4.
    assert!(errors[0] / errors[1] > 3.0 && errors[1] / errors[2] > 3.0, "{errors:?}");
}

/// Hibbeler's two-span haunched girder: depth 4 ft at A, B and C and 2 ft
/// between the haunches (6 ft long at A and C, 4 ft at B), spans 20 ft, A
/// and C fixed, B on a roller, w = 8 k/ft. By symmetry θ_B = 0, so the end
/// moments are the fixed-end moments: 0.1089·w·L² = 348.48 and
/// 0.0942·w·L² = 301.44 k·ft.
#[test]
fn hibbeler_two_span_haunched_girder() {
    let (l, w) = (20.0, 8.0);
    let (mut m, mat) = plane_model(0.0);
    let seg = |len: f64, end: f64, abs: bool| TaperSegment { length: len, absolute: abs, ..TaperSegment::to(rect(end)) };
    let taper = |ha: f64, hb: f64| Taper { segments: vec![seg(ha, 2.0, true), seg(1.0, 2.0, false), seg(hb, 4.0, true)] };
    let ab = m.sections.insert(FrameSection { modifiers: NO_SHEAR, ..FrameSection::tapered("AB", mat, rect(4.0), taper(6.0, 4.0)) });
    let bc = m.sections.insert(FrameSection { modifiers: NO_SHEAR, ..FrameSection::tapered("BC", mat, rect(4.0), taper(4.0, 6.0)) });
    let a = m.add_joint([0.0; 3]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let c = m.add_joint([2.0 * l, 0.0, 0.0]);
    let f1 = m.add_frame(a, b, ab);
    let f2 = m.add_frame(b, c, bc);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[c].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::PINNED;
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Other, 0.0);
    for f in [f1, f2] {
        m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    }
    let r = static_result(&analyze(&m).unwrap(), case);
    let m_a = r.frames[&f1].forces[0][5];
    let m_b = *r.frames[&f1].forces.last().map(|f| &f[5]).unwrap();
    eprintln!("M_A = {m_a:.2}, M_B = {m_b:.2} k·ft");
    assert_close(-m_a, 348.48, 1e-3, "M_AB");
    assert_close(-m_b, 301.44, 1e-3, "M_BA");
    assert!(r.displacements[&b][4].abs() < 1e-12, "θ_B = 0 by symmetry");
    assert_close(r.reactions[&b][2], 2.0 * w * l - 2.0 * r.reactions[&a][2], 1e-12, "vertical equilibrium");
}

/// A tapered section whose ends are the same gives the prismatic results.
#[test]
fn constant_taper_gives_the_prismatic_results() {
    let shape = SectionShape::ISection { depth: 0.5, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.01, root_radius: 0.021 };
    let build = |tapered: bool| {
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let mat = m.materials.first_id().unwrap();
        let sec = if tapered {
            FrameSection::tapered("T", mat, shape.clone(), Taper::linear(shape.clone()))
        } else {
            FrameSection::new("T", mat, shape.clone())
        };
        let s = m.sections.insert(sec);
        let ids: Vec<FrameId> = m.frames.ids().collect();
        for f in ids {
            m.frames[f].section = s;
        }
        let r = analyze(&m).unwrap();
        serde_json::to_value(&r).unwrap()
    };
    let (a, b) = (build(false), build(true));
    let mut worst = (0.0, String::new());
    compare(&a, &b, "", &mut worst);
    assert!(worst.0 < 1e-10, "largest relative difference {:e} at {}", worst.0, worst.1);
}

/// Largest relative difference of two result trees (relative to the
/// larger value, with a floor for values that are round-off of zero).
fn compare(a: &serde_json::Value, b: &serde_json::Value, path: &str, worst: &mut (f64, String)) {
    use serde_json::Value;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (mut x, mut y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            // A mode shape's sign is arbitrary.
            if path.contains(".shape.") || path.contains("participation_factor") {
                (x, y) = (x.abs(), y.abs());
            }
            // Values that are round-off of zero: modal quantities are O(1)
            // to O(100), the static ones (N, m) far larger.
            let floor = if path.contains(".Modal.") { 1.0 } else { 1e-6 };
            let scale = x.abs().max(y.abs()).max(floor);
            let d = (x - y).abs() / scale;
            if d > worst.0 {
                *worst = (d, format!("{path}: {x} vs {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}");
            x.iter().zip(y).enumerate().for_each(|(k, (p, q))| compare(p, q, &format!("{path}[{k}]"), worst));
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                if k == "stats" {
                    continue;
                }
                compare(v, &y[k], &format!("{path}.{k}"), worst);
            }
        }
        _ => {}
    }
}

/// A tapered cantilever (rectangle 0.8 → 0.4 deep, 6 m): its first two
/// bending frequencies, split into 40 tapered pieces, against 200 prismatic
/// sub-elements.
#[test]
fn modes_of_a_tapered_cantilever() {
    let (l, n) = (6.0, 40);
    let freq = |tapered: bool, pieces: usize| -> Vec<f64> {
        let (mut m, mat) = plane_model(7850.0);
        let sec = FrameSection::tapered("T", mat, rect(0.8), Taper::linear(rect(0.4)));
        let a = m.add_joint([0.0; 3]);
        m.joints[a].restraint = restraint::FIXED;
        if tapered {
            let s = m.sections.insert(sec);
            let b = m.add_joint([l, 0.0, 0.0]);
            m.add_frame(a, b, s);
            for k in 1..pieces {
                let j = m.add_joint([l * k as f64 / pieces as f64, 0.0, 0.0]);
                m.joints[j].mass = [1e-30, 0.0, 0.0, 0.0, 0.0, 0.0];
            }
        } else {
            let mut prev = a;
            for k in 0..pieces {
                let x = l * (k as f64 + 0.5) / pieces as f64;
                let s = m.sections.insert(FrameSection::new(format!("P{k}"), mat, rect(0.8 - 0.4 * x / l)));
                let next = m.add_joint([l * (k + 1) as f64 / pieces as f64, 0.0, 0.0]);
                m.add_frame(prev, next, s);
                prev = next;
            }
        }
        let case = m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 3, use_pdelta: false, target: None }));
        let r = analyze(&m).unwrap();
        r.modal(case).unwrap().modes.iter().map(|md| md.circular_frequency).collect()
    };
    let fine = freq(false, 200);
    let tapered = freq(true, n);
    eprintln!("tapered ({n} pieces) {tapered:?}, 200 prismatic {fine:?}");
    // Bending modes (the axial mode is far above the first two).
    assert_close(tapered[0], fine[0], 1e-3, "first mode");
    assert_close(tapered[1], fine[1], 2e-3, "second mode");
}

/// A tapered cantilever column under axial compression and a lateral tip
/// load: P-Delta tip deflection of one tapered element and of ten tapered
/// pieces against 100 prismatic sub-elements.
#[test]
fn pdelta_of_a_tapered_column() {
    let h = 6.0;
    let run = |pieces: usize, prismatic: bool| -> f64 {
        let (mut m, mat) = plane_model(0.0);
        let base = m.add_joint([0.0; 3]);
        m.joints[base].restraint = restraint::FIXED;
        let sec = FrameSection::tapered("T", mat, rect(0.6), Taper::linear(rect(0.3)));
        let top;
        if prismatic {
            let mut prev = base;
            for k in 0..pieces {
                let z = h * (k as f64 + 0.5) / pieces as f64;
                let s = m.sections.insert(FrameSection::new(format!("P{k}"), mat, SectionShape::General(sec.properties_at(h, z))));
                let next = m.add_joint([0.0, 0.0, h * (k + 1) as f64 / pieces as f64]);
                m.add_frame(prev, next, s);
                prev = next;
            }
            top = prev;
        } else {
            let s = m.sections.insert(sec);
            top = m.add_joint([0.0, 0.0, h]);
            m.add_frame(base, top, s);
            for k in 1..pieces {
                let j = m.add_joint([0.0, 0.0, h * k as f64 / pieces as f64]);
                m.joints[j].mass = [1e-30, 0.0, 0.0, 0.0, 0.0, 0.0];
            }
        }
        let gravity = m.add_pattern("GRAV", PatternType::Dead, 0.0);
        // About 40 % of the elastic buckling load of this column.
        m.add_joint_load(gravity, top, [0.0, 0.0, -1.0e7, 0.0, 0.0, 0.0]);
        let lateral = m.add_pattern("LAT", PatternType::Wind, 0.0);
        m.add_joint_load(lateral, top, [1.0e4, 0.0, 0.0, 0.0, 0.0, 0.0]);
        m.options.p_delta =
            Some(PDeltaOptions { loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }], max_iterations: 50, tolerance: 1e-10, direct_analysis: None });
        let case = m.cases.insert(LoadCase::new("LAT-PD", LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: lateral, factor: 1.0 }], use_pdelta: true }));
        static_result(&analyze(&m).unwrap(), case).displacements[&top][0]
    };
    let fine = run(100, true);
    let one = run(1, false);
    let ten = run(10, false);
    let first_order = {
        // Same column without the axial load: flexibility only.
        let sec = FrameSection::tapered("T", MaterialId(0), rect(0.6), Taper::linear(rect(0.3)));
        let (d, _) = cantilever_tip(FrameSection { modifiers: PropertyModifiers::ONE, ..sec }, h, 1.0e4, 1);
        d
    };
    eprintln!("P-Delta tip: one element {one:.6e}, ten pieces {ten:.6e}, 100 prismatic {fine:.6e}; first order {first_order:.6e}");
    assert!(fine > 1.3 * first_order, "the axial load amplifies the sway");
    assert_close(ten, fine, 1e-3, "ten tapered pieces");
    assert_close(one, fine, 1.5e-2, "one tapered element");
}

/// Self weight and mass of a tapered member follow its varying area; a
/// restrained temperature rise gives N = α·ΔT·L/∫dx/EA.
#[test]
fn self_weight_mass_and_temperature() {
    let (l, rho) = (8.0, 2500.0);
    let (mut m, mat) = plane_model(rho);
    let sec = m.sections.insert(FrameSection::tapered("T", mat, rect(1.0), Taper::linear(rect(0.5))));
    let a = m.add_joint([0.0; 3]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, sec);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::FIXED;
    let (_, dead) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let (tp, temp) = m.add_pattern_with_case("T", PatternType::Other, 0.0);
    m.add_frame_load(tp, f, FrameLoadKind::Temperature { delta: 30.0 });
    let r = analyze(&m).unwrap();
    let s = static_result(&r, dead);
    let weight = rho * GRAVITY * 0.3 * 0.75 * l;
    assert_close(s.reactions[&a][2] + s.reactions[&b][2], weight, 1e-6, "total self weight");
    // Simply supported, the reactions place the weight at the centre of
    // gravity L·(d0 + 2d1)/(3(d0 + d1)) = 4/9·L (the deeper end carries more).
    let x_cg = l * (1.0 + 2.0 * 0.5) / (3.0 * 1.5);
    let mut ss = m.clone();
    ss.joints[a].restraint = restraint::PINNED;
    ss.joints[b].restraint = restraint::ROLLER_Z;
    let rb = static_result(&analyze(&ss).unwrap(), dead).reactions[&b][2];
    assert_close(rb * l, weight * x_cg, 1e-6, "first moment of the weight");
    // Restrained temperature: N = α·ΔT·E·b·d0·α_d/(−ln(1 − α_d)) with α_d = 0.5.
    let t = static_result(&r, temp);
    let n = 1.0e-5 * 30.0 * E * 0.3 * 1.0 * 0.5 / -(0.5f64.ln());
    assert_close(-t.frames[&f].forces[0][0], n, 1e-9, "restrained thermal force");
    // Joint masses by the lever rule: total and first moment.
    let mass: std::collections::BTreeMap<JointId, [f64; 6]> = joint_masses(&m).unwrap().into_iter().collect();
    let total = rho * 0.3 * 0.75 * l;
    assert_close(mass[&a][0] + mass[&b][0], total, 1e-9, "total mass");
    assert_close(mass[&b][0] * l, total * x_cg, 1e-9, "first moment of the mass");
}

/// End releases, rigid end offsets and elastic foundations work with a
/// tapered member: a propped tapered cantilever against prismatic
/// sub-elements, an offset cantilever against the same member starting at
/// the face, and a tapered beam on springs in equilibrium.
#[test]
fn releases_offsets_and_foundation() {
    let l = 8.0;
    let sec = || FrameSection::tapered("T", MaterialId(0), rect(0.9), Taper::linear(rect(0.45)));
    // Propped cantilever: fixed at A, moment released at the j end.
    let propped = |pieces: Option<usize>| -> f64 {
        let (mut m, mat) = plane_model(0.0);
        let a = m.add_joint([0.0; 3]);
        let b = m.add_joint([l, 0.0, 0.0]);
        m.joints[a].restraint = restraint::FIXED;
        m.joints[b].restraint = restraint::PINNED;
        let (pat, case) = m.add_pattern_with_case("W", PatternType::Other, 0.0);
        match pieces {
            None => {
                let s = m.sections.insert(FrameSection { material: mat, ..sec() });
                let f = m.add_frame(a, b, s);
                m.frames[f].releases.j[4] = true;
                m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e4));
            }
            Some(n) => {
                let full = sec();
                let mut prev = a;
                for k in 0..n {
                    let x = l * (k as f64 + 0.5) / n as f64;
                    let s = m.sections.insert(FrameSection::new(format!("P{k}"), mat, SectionShape::General(full.properties_at(l, x))));
                    let next = if k + 1 == n { b } else { m.add_joint([l * (k + 1) as f64 / n as f64, 0.0, 0.0]) };
                    let f = m.add_frame(prev, next, s);
                    m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e4));
                    prev = next;
                }
            }
        }
        static_result(&analyze(&m).unwrap(), case).reactions[&a][4]
    };
    assert_close(propped(None), propped(Some(200)), 1e-4, "fixed-end moment of the propped cantilever");

    // Rigid offset of 0.5 m at A: the taper is laid out over the clear
    // length, so the member equals one starting at the face.
    let tip = |offset: bool| -> f64 {
        let (mut m, mat) = plane_model(0.0);
        let s = m.sections.insert(FrameSection { material: mat, ..sec() });
        let a = m.add_joint([if offset { 0.0 } else { 0.5 }, 0.0, 0.0]);
        let b = m.add_joint([l + 0.5, 0.0, 0.0]);
        let f = m.add_frame(a, b, s);
        if offset {
            m.frames[f].offsets = EndOffsets { i: 0.5, j: 0.0, rigid_factor: 1.0 };
        }
        m.joints[a].restraint = restraint::FIXED;
        let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
        m.add_joint_load(pat, b, [0.0, 0.0, -1.0e5, 0.0, 0.0, 0.0]);
        static_result(&analyze(&m).unwrap(), case).displacements[&b][2]
    };
    assert_close(tip(true), tip(false), 1e-10, "offset cantilever");

    // On an elastic foundation (line springs): equilibrium and symmetry of a
    // symmetric double taper loaded uniformly.
    let (mut m, mat) = plane_model(0.0);
    let taper = Taper { segments: vec![TaperSegment::to(rect(0.45)), TaperSegment::to(rect(0.9))] };
    let s = m.sections.insert(FrameSection::tapered("D", mat, rect(0.9), taper));
    let a = m.add_joint([0.0; 3]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, s);
    m.frames[f].line_spring = Some(LineSpring { stiffness: [0.0, 0.0, 5.0e7], global: true });
    m.joints[a].restraint = [true, true, false, true, false, true];
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Other, 0.0);
    m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e4));
    let r = static_result(&analyze(&m).unwrap(), case);
    let (ua, ub) = (r.displacements[&a][2], r.displacements[&b][2]);
    assert_close(ua, ub, 1e-9, "symmetric settlement");
    assert!(ua < 0.0);
}

/// Imposed strains on a tapered member (depth 1.0 → 0.5 m): an axial strain
/// ε restrained at both ends gives N = −ε·L/∫ds/EA (the same harmonic mean
/// as the restrained temperature, not the mean E·A), and an imposed
/// curvature κ is the same all along the member (not scaled by the depth
/// like a temperature gradient), so a simply supported member bows κ·L²/8
/// at mid-span whatever its section.
#[test]
fn imposed_strains_on_a_tapered_member() {
    let (l, eps, kappa) = (8.0, 2.0e-4, 1.0e-3);
    let (mut m, mat) = plane_model(0.0);
    let sec = m.sections.insert(FrameSection::tapered("T", mat, rect(1.0), Taper::linear(rect(0.5))));
    let a = m.add_joint([0.0; 3]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, sec);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::FIXED;
    let (ep, ecase) = m.add_pattern_with_case("EPS", PatternType::Other, 0.0);
    m.add_frame_load(ep, f, FrameLoadKind::Strain { strain: FrameStrain::Axial, value: eps });
    let s = static_result(&analyze(&m).unwrap(), ecase);
    let n = eps * E * 0.3 * 1.0 * 0.5 / -(0.5f64.ln());
    assert_close(-s.frames[&f].forces[0][0], n, 1e-9, "restrained axial strain");

    let mut ss = m.clone();
    ss.frame_loads.clear();
    ss.joints[a].restraint = restraint::PINNED;
    ss.joints[b].restraint = restraint::ROLLER_Z;
    let (kp, kcase) = ss.add_pattern_with_case("KAPPA", PatternType::Other, 0.0);
    ss.add_frame_load(kp, f, FrameLoadKind::Strain { strain: FrameStrain::Curvature3, value: kappa });
    let s = static_result(&analyze(&ss).unwrap(), kcase);
    let fr = &s.frames[&f];
    let mid = (0..fr.stations.len()).min_by(|&x, &y| (fr.stations[x] - l / 2.0).abs().total_cmp(&(fr.stations[y] - l / 2.0).abs())).unwrap();
    assert!((fr.stations[mid] - l / 2.0).abs() < 1e-9, "a station at mid-span");
    let bow = fr.deflections[mid].iter().map(|v| v * v).sum::<f64>().sqrt();
    assert_close(bow, kappa * l * l / 8.0, 1e-6, "mid-span bow κL²/8");
    assert!(s.frames[&f].forces.iter().all(|r| r[5].abs() < 1e-6 * E), "no moment in a determinate member");
}
