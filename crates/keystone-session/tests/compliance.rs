//! The code compliance record on models whose numbers are known by hand.

use keystone_core::seismic::*;
use keystone_core::*;
use keystone_design::common::serviceability::settings::DriftInputs;
use keystone_session::Session;
use keystone_session::review::Status;
use keystone_session::review::compliance::{ASCE_7_22, ComplianceOptions, EN_1998_1, Topic};

const H: f64 = 4.0;
const E: f64 = 200.0e9;
/// Square 0.3 m column: I = 0.3⁴/12.
const I: f64 = 0.3 * 0.3 * 0.3 * 0.3 / 12.0;

/// A cantilever column (fixed base, free top, height 4 m) as one storey,
/// a dead load P on top and a lateral load F in X in a seismic case.
fn column(p: f64, f: f64, code: SeismicCode) -> Session {
    let mut m = Model::new("column");
    let mat = m.materials.insert(Material::steel("S", 355e6, 490e6));
    let sec = m.sections.insert(FrameSection::new("C", mat, SectionShape::Rectangle { depth: 0.3, width: 0.3 }));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, H]);
    m.joints[a].restraint = [true; 6];
    m.add_frame(a, b, sec);
    let (dead, _) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    m.add_joint_load(dead, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let (eq, eq_case) = m.add_pattern_with_case("EQX", PatternType::Quake, 0.0);
    m.add_joint_load(eq, b, [f, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.set_storeys(vec![Storey::new("L1", H, H)]);
    let mut def = SeismicLoads::new(code);
    def.cases = vec![eq_case];
    m.seismic = Some(def);
    let mut s = Session::new(m);
    s.analyze().unwrap();
    s
}

fn asce(cd: f64) -> SeismicCode {
    SeismicCode::Asce7_22(Asce7Elf { cd, ie: Some(1.0), ..Default::default() })
}

/// θ of a cantilever: Δe = F·h³/(3EI) (bending; the shear deformation of the
/// 0.3 m square adds about 0.2 %), so θ = P·Δe/(F·h) = P·h²/(3EI), whatever F.
fn theta_by_hand(p: f64) -> f64 {
    p * H * H / (3.0 * E * I)
}

#[test]
fn asce_stability_coefficient_matches_the_hand_value() {
    let p = 1.0e6;
    let s = column(p, 50.0e3, asce(5.5));
    let c = s.compliance();
    assert_eq!(c.seismic_code.as_deref(), Some("ASCE 7-22"));
    let t = c.check("compliance.theta.L1.X").unwrap_or_else(|| panic!("{:#?}\n{:?}", c.checks.iter().map(|c| &c.id).collect::<Vec<_>>(), c.notes));
    assert_eq!(t.code, ASCE_7_22);
    assert_eq!(t.clause, "12.8.7");
    let theta = t.result.as_ref().unwrap().value;
    // P·h²/(3EI) = 1e6·16/(3·2e11·6.75e-4) = 0.039506.
    assert!((theta_by_hand(p) - 0.039_506).abs() < 1e-5);
    assert!((theta / theta_by_hand(p) - 1.0).abs() < 5e-3, "{theta} vs {}", theta_by_hand(p));
    // Px is the dead load exactly, Vx the lateral load.
    let px = t.inputs.iter().find(|v| v.label == "Px").unwrap().value;
    let vx = t.inputs.iter().find(|v| v.label == "Vx").unwrap().value;
    assert!((px - p).abs() < 1e-6 * p && (vx - 50.0e3).abs() < 1e-6 * 50.0e3, "{px} {vx}");
    // θ = Px·Δe/(Vx·h) with the drift the analysis gave.
    let de = t.inputs.iter().find(|v| v.label.starts_with("Δe")).unwrap().value;
    assert!((theta - px * de / (vx * H)).abs() < 1e-12);
    // θmax = 0.5/(1.0·5.5) = 0.0909.
    let (cmp, lim) = t.limit.as_ref().unwrap();
    assert_eq!(*cmp, "≤");
    assert!((lim.value - 0.5 / 5.5).abs() < 1e-12);
    assert_eq!(t.status, Status::Pass, "{}", t.message);
    // No Y line: the case loads X only.
    assert!(c.check("compliance.theta.L1.Y").is_none());
    // The model review shows the governing line.
    let r = s.model_review();
    let item = r.item("compliance.theta").unwrap();
    assert_eq!(item.status, Status::Pass);
    assert!(item.message.contains("12.8.7"), "{}", item.message);
}

#[test]
fn asce_theta_above_the_limits_warns_or_fails() {
    // P = 3000 kN: θ ≈ 0.1185 > 0.10.
    let p = 3.0e6;
    // Cd = 5.5: θmax = 0.0909 < θ: fail.
    let c = column(p, 50.0e3, asce(5.5)).compliance();
    let t = c.check("compliance.theta.L1.X").unwrap();
    assert!((t.result.as_ref().unwrap().value / theta_by_hand(p) - 1.0).abs() < 5e-3);
    assert_eq!(t.status, Status::Fail, "{}", t.message);
    // Cd = 2: θmax = min(0.25, 0.25) = 0.25: P-Delta must be considered (warning, with 1/(1 − θ)).
    let c = column(p, 50.0e3, asce(2.0)).compliance();
    let t = c.check("compliance.theta.L1.X").unwrap();
    assert!((t.limit.as_ref().unwrap().1.value - 0.25).abs() < 1e-12);
    assert_eq!(t.status, Status::Warn, "{}", t.message);
    assert!(t.message.contains("1/(1 − θ)"), "{}", t.message);
}

#[test]
fn en_theta_uses_q_times_the_elastic_drift() {
    let p = 1.0e6;
    let q = 1.5;
    let code = SeismicCode::En1998_1(En1998Lf { q, ..Default::default() });
    let c = column(p, 50.0e3, code).compliance();
    let t = c.check("compliance.theta.L1.X").unwrap();
    assert_eq!(t.code, EN_1998_1);
    assert_eq!(t.clause, "4.4.2.2");
    // θ = Ptot·q·de/(Vtot·h) = q·P·h²/(3EI) = 0.05926: P-Delta not needed.
    let theta = t.result.as_ref().unwrap().value;
    assert!((theta / (q * theta_by_hand(p)) - 1.0).abs() < 5e-3, "{theta}");
    assert_eq!(t.status, Status::Pass);
    // q = 3: θ ≈ 0.1185, between 0.1 and 0.2: × 1/(1 − θ).
    let code = SeismicCode::En1998_1(En1998Lf { q: 3.0, ..Default::default() });
    let c = column(p, 50.0e3, code).compliance();
    let t = c.check("compliance.theta.L1.X").unwrap();
    assert_eq!(t.status, Status::Warn, "{}", t.message);
}

#[test]
fn drift_lines_carry_cd_and_ie_and_flag_other_factors() {
    let mut s = column(1.0e6, 50.0e3, asce(5.5));
    let mut d = DriftInputs::for_model(&s.model);
    d.seismic = true;
    d.cd = 5.5;
    d.ie = 1.0;
    d.allowable = 0.020;
    d.sources = vec![(ResultSource::Case(s.model.cases.find("EQX").unwrap()), true)];
    s.check_drift(&d).unwrap();
    let c = s.compliance();
    let line = c.check("compliance.drift.L1").unwrap_or_else(|| panic!("{:?} {:?}", c.checks.iter().map(|c| &c.id).collect::<Vec<_>>(), c.notes));
    // Δ/h = Cd·Δe/(Ie·h); Δe = F·h³/(3EI) = 50e3·64/(3·2e11·6.75e-4) = 7.90 mm.
    let de = 50.0e3 * H.powi(3) / (3.0 * E * I);
    let ratio = line.result.as_ref().unwrap().value;
    assert!((ratio / (5.5 * de / H) - 1.0).abs() < 5e-3, "{ratio}");
    assert_eq!(line.status, if 5.5 * de / H <= 0.02 { Status::Pass } else { Status::Fail });
    assert!(c.check("compliance.drift.factors").is_none());
    // A drift check with another Cd is flagged.
    d.cd = 4.0;
    s.check_drift(&d).unwrap();
    assert_eq!(s.compliance().check("compliance.drift.factors").unwrap().status, Status::Warn);
}

#[test]
fn equilibrium_and_modal_mass_are_in_the_record() {
    let s = column(1.0e6, 50.0e3, asce(5.5));
    let c = s.compliance();
    let eq = c.check("compliance.equilibrium").unwrap();
    assert_eq!(eq.status, Status::Pass, "{}", eq.message);
    assert_eq!(eq.inputs[0].value, 2.0);
    // Without results there are no checks, only a note.
    let mut m = s.model.clone();
    m.title = "copy".into();
    let fresh = Session::new(m).compliance_with(&ComplianceOptions::default());
    assert!(fresh.checks.is_empty() && !fresh.analysed);
    assert!(c.topic(Topic::Stability).count() == 1);
    assert_eq!(c.editions(), vec![ASCE_7_22.to_string()]);
}

/// The demonstration building (ASCE 7-22 seismic loads, a scaled response
/// spectrum, storeys): every seismic topic has lines with their clause.
#[test]
fn mixed_building_has_a_full_seismic_record() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/mixed.ksm");
    let mut s = Session::open(path).unwrap();
    s.analyze().unwrap();
    let c = s.compliance();
    let ids: Vec<&str> = c.checks.iter().map(|c| c.id.as_str()).collect();
    for topic in [Topic::Equilibrium, Topic::ModalMass, Topic::Irregularity, Topic::Stability] {
        assert!(c.topic(topic).next().is_some(), "{topic:?}: {ids:?}\n{:#?}", c.notes);
    }
    for k in c.topic(Topic::Stability) {
        assert_eq!(k.clause, "12.8.7");
        let theta = k.result.as_ref().unwrap().value;
        assert!(theta > 0.0 && theta < 0.25, "{}: {theta}", k.title);
    }
    assert!(c.topic(Topic::Irregularity).all(|k| k.code == ASCE_7_22 && k.clause.starts_with("Table 12.3-")));
    // Each spectrum direction compares Vt with V: passes when Vt reaches V
    // (scaled or not), fails otherwise.
    let scaled: Vec<_> = c.topic(Topic::SpectrumScaling).collect();
    assert!(!scaled.is_empty(), "{ids:?} {:?}", c.notes);
    for k in scaled {
        let Some(r) = k.result.as_ref().map(|r| r.value) else {
            // No static base shear known in this direction.
            assert_eq!(k.status, Status::Warn, "{}: {}", k.title, k.message);
            eprintln!("{}: {}", k.title, k.message);
            continue;
        };
        assert_eq!(k.status == Status::Pass, r >= 1.0 - 1e-9, "{}: {}", k.title, k.message);
        assert!(k.inputs.iter().any(|v| v.label.starts_with("V (static")));
    }
}
