//! Storey sidesway amplification Δ2nd/Δ1st (AISC 360 C2.2b(d), Appendix
//! 7.2.1(b)) against AISC Design Example C.1B (v16.0): the moment frame of
//! grid lines B–C (W12×65 columns, 20 ft, pinned bases; W18×40 beam, 30 ft;
//! the W18×40 is given in Example C.1C, which repeats the same frame) with
//! the leaning columns lumped into one representative column; LRFD gravity
//! 2.40 kip/ft on the beam, 36.0 kips on each frame column, 144 kips on the
//! leaning column and the notional load 0.576 kip at the roof. Published
//! (nominal stiffness): Δ1st = 0.145 in., Δ2nd = 0.204 in., ratio 1.41 ≤ 1.5,
//! the effective length method may be used.

use keystone_core::{
    FrameLoadKind, LoadCase, LoadCaseKind, LoadDirection, Material, PDeltaOptions, PatternFactor, PatternType, Releases, ResultSource,
    SectionShape, Storey, templates,
};
use keystone_design::steel::aisc360::sidesway::{RatioMethod, SideswayOptions, first_order_twins, storey_amplification};

const IN: f64 = 0.0254;
const FT: f64 = 12.0 * IN;
const KSI: f64 = 6.894_757e6;
const KIP: f64 = 4_448.221_6;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

struct Frame {
    model: keystone_core::Model,
    second: ResultSource,
    first: ResultSource,
}

fn example_c1b() -> Frame {
    let mut m = templates::portal_frame_2d(1, 30.0 * FT, 1, 20.0 * FT);
    m.frame_loads.clear();
    m.joint_loads.clear();
    let mut steel = Material::steel("A992", 50.0 * KSI, 65.0 * KSI);
    steel.e = 29_000.0 * KSI;
    steel.nu = 29_000.0 / (2.0 * 11_200.0) - 1.0;
    let col = m.sections.find("COL").or_else(|| m.sections.find("COLUMN")).expect("column section");
    let beam = m.sections.find("BEAM").expect("beam section");
    let mat = m.sections[col].material;
    m.materials[mat] = steel;
    m.sections[beam].material = mat;
    // W12×65 (r = kdes − tf = 1.20 − 0.605) and W18×40 (0.927 − 0.525).
    m.sections[col].shape =
        SectionShape::ISection { depth: 12.1 * IN, flange_width: 12.0 * IN, flange_thickness: 0.605 * IN, web_thickness: 0.39 * IN, root_radius: 0.595 * IN };
    m.sections[beam].shape =
        SectionShape::ISection { depth: 17.9 * IN, flange_width: 6.02 * IN, flange_thickness: 0.525 * IN, web_thickness: 0.315 * IN, root_radius: 0.402 * IN };
    let joint_at = |m: &keystone_core::Model, x: f64, z: f64| {
        m.joints.iter().find(|(_, j)| (j.position[0] - x).abs() < 1e-6 && (j.position[2] - z).abs() < 1e-6).map(|(id, _)| id).unwrap()
    };
    let (b0, c0) = (joint_at(&m, 0.0, 0.0), joint_at(&m, 30.0 * FT, 0.0));
    let (b1, c1) = (joint_at(&m, 0.0, 20.0 * FT), joint_at(&m, 30.0 * FT, 20.0 * FT));
    for j in [b0, c0] {
        m.joints[j].restraint = [true, true, true, true, false, true];
    }
    // The representative leaning column, pinned at both ends, linked to C.
    let l0 = m.add_joint([60.0 * FT, 0.0, 0.0]);
    let l1 = m.add_joint([60.0 * FT, 0.0, 20.0 * FT]);
    m.joints[l0].restraint = [true, true, true, true, false, true];
    let lean = m.add_frame(l0, l1, col);
    let link = m.add_frame(c1, l1, col);
    m.frames[lean].releases = Releases::PINNED;
    m.frames[link].releases = Releases::PINNED;

    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    let beam_frame = m.frames.iter().find(|(_, f)| f.section == beam).map(|(id, _)| id).unwrap();
    m.add_frame_load(dead, beam_frame, FrameLoadKind::uniform(LoadDirection::Gravity, 2.40 * KIP / FT));
    m.add_joint_load(dead, b1, [0.0, 0.0, -36.0 * KIP, 0.0, 0.0, 0.0]);
    m.add_joint_load(dead, c1, [0.0, 0.0, -36.0 * KIP, 0.0, 0.0, 0.0]);
    m.add_joint_load(dead, l1, [0.0, 0.0, -144.0 * KIP, 0.0, 0.0, 0.0]);
    let (notional, _) = m.add_pattern_with_case("N", PatternType::Wind, 0.0);
    m.add_joint_load(notional, b1, [0.576 * KIP, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let loads = vec![PatternFactor { pattern: dead, factor: 1.0 }, PatternFactor { pattern: notional, factor: 1.0 }];
    m.options.p_delta = Some(PDeltaOptions { loads: vec![PatternFactor { pattern: dead, factor: 1.0 }], ..Default::default() });
    let first = m.cases.insert(LoadCase::new("G+N first order", LoadCaseKind::LinearStatic { loads: loads.clone(), use_pdelta: false }));
    let second = m.cases.insert(LoadCase::new("G+N P-Delta", LoadCaseKind::LinearStatic { loads, use_pdelta: true }));
    m.set_storeys(vec![Storey::new("Roof", 20.0 * FT, 20.0 * FT)]);
    Frame { model: m, second: ResultSource::Case(second), first: ResultSource::Case(first) }
}

#[test]
fn example_c1b_storey_ratio() {
    let f = example_c1b();
    let m = &f.model;
    assert_eq!(first_order_twins(m).len(), 1);
    let results = keystone_solver::analyze(m).unwrap();
    let report = storey_amplification(m, &results, &[f.second, f.first], SideswayOptions { alpha: 1.0, rm: 0.925 });
    assert!(!report.direct_analysis);
    let two = report.rows.iter().find(|r| r.source == f.second && r.direction == 0).expect("two-run row");
    assert_eq!(two.method, RatioMethod::TwoRuns);
    // Δ1st = 0.145 in. (published, nominal stiffness). Keystone's sections
    // (plates with root fillets) are within 1.5 % of the Manual's I.
    assert_close(two.drift_first / IN, 0.145, 0.03, "Δ1st");
    // Δ2nd/Δ1st = 0.204/0.145 = 1.41 (the example's software includes P-δ;
    // Keystone's P-Delta stiffness of one element per column comes within 3 %:
    // Δ1st = 0.1485 in. with the gravity sway of the combined case, ratio 1.442).
    assert_close(two.ratio, 1.41, 0.03, "Δ2nd/Δ1st");
    assert_eq!(two.limit, 1.5);
    // B2 from the first-order run (A-8-6, A-8-7) with the example's RM = 0.925
    // (Pmf = 144 of Pstory = 288 kips): Pe,story = 0.925·0.576·240/0.145 = 881.9
    // kips, B2 = 1/(1 − 288/881.9) = 1.485 with the published ΔH; here with
    // Keystone's own ΔH of the notional load case.
    let b2 = report.rows.iter().find(|r| r.source == f.first && r.direction == 0).expect("B2 row");
    assert_eq!(b2.method, RatioMethod::B2);
    assert_close(b2.p_story.unwrap() / KIP, 288.0, 1e-6, "Pstory");
    let dh = b2.drift_first;
    assert_close(dh / IN, 0.145, 0.03, "ΔH of the notional load");
    let pe = 0.925 * 0.576 * KIP * 240.0 * IN / dh;
    assert_close(b2.pe_story.unwrap(), pe, 1e-9, "Pe,story");
    assert_close(b2.ratio, 1.0 / (1.0 - 288.0 * KIP / pe), 1e-9, "B2");
    assert_close(b2.ratio, 1.485, 0.03, "B2 vs the published drift");
    // Both within 1.5: the effective length method may be used.
    assert_eq!(report.passes(), Some(true));
    assert!(report.conclusion().contains("effective length method may be used"), "{}", report.conclusion());
    assert!(report.trace.sections.iter().any(|s| s.heading.starts_with("Roof")));
}

#[test]
fn heavier_leaning_load_fails_the_limit() {
    // Twice the leaning load: B2 with RM = 0.85 exceeds 1.5.
    let mut f = example_c1b();
    let dead = f.model.patterns.find("DEAD").unwrap();
    let l1 = f.model.joints.iter().find(|(_, j)| (j.position[0] - 60.0 * FT).abs() < 1e-6 && j.position[2] > 1.0).map(|(id, _)| id).unwrap();
    f.model.add_joint_load(dead, l1, [0.0, 0.0, -144.0 * KIP, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&f.model).unwrap();
    let report = storey_amplification(&f.model, &results, &[f.first], SideswayOptions::default());
    assert_eq!(report.passes(), Some(false));
    assert!(report.conclusion().contains("not permitted"));
}
