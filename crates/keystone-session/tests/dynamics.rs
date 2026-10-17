//! Dynamics settings (roadmap T-H): modal cases with a mass participation
//! target, mass source presets per standard (EN 1998-1 ψE = φ·ψ2, ASCE 7-22
//! effective seismic weight), the self-weight double-counting guard and the
//! per-case "to solve" flag.

use keystone_core::templates::space_frame;
use keystone_core::*;
use keystone_solver::{CaseResult, analyze, joint_masses};
use std::path::PathBuf;

fn building() -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    keystone_io::load_model(&path).unwrap()
}

fn total_mass(m: &Model) -> f64 {
    joint_masses(m).unwrap().iter().map(|(_, v)| v[0]).sum()
}

fn close(a: f64, b: f64, rel: f64, what: &str) {
    assert!((a - b).abs() <= rel * b.abs().max(1e-30), "{what}: {a} vs {b}");
}

/// The building verification model: with "modes until 90 % in X and Y" the
/// analysis finds the smallest number of modes that reaches 90 % in both
/// directions, and the fixed-number case it replaces is unchanged.
#[test]
fn modes_until_target_on_the_building() {
    let mut m = building();
    let modal = m.cases.find("MODAL").unwrap();
    let fixed = analyze(&m).unwrap();
    let LoadCaseKind::Modal { modes, target, .. } = &mut m.cases[modal].kind else { panic!() };
    assert_eq!((*modes, *target), (12, None));
    *modes = 100;
    *target = Some(MassTarget::default());
    let r = analyze(&m).unwrap();
    let res = r.modal(modal).unwrap();
    let n = res.modes.len();
    let last = res.modes[n - 1].cumulative_ratio;
    assert!(last[0] >= 0.9 && last[1] >= 0.9, "target reached: {last:?}");
    let before = res.modes[n - 2].cumulative_ratio;
    assert!(before[0] < 0.9 || before[1] < 0.9, "no more modes than needed ({n}): {before:?}");
    assert!(!r.warnings.iter().any(|w| w.text.contains("target")), "no target warning");
    // The same modes as the fixed-number solution.
    let f = fixed.modal(modal).unwrap();
    for (a, b) in res.modes.iter().zip(&f.modes).take(n.min(f.modes.len())) {
        close(a.period, b.period, 1e-8, "period");
    }
    eprintln!("building: {n} modes reach UX {:.3}, UY {:.3}", last[0], last[1]);

    // A maximum below what is needed: all modes up to the maximum and a warning.
    let LoadCaseKind::Modal { modes, .. } = &mut m.cases[modal].kind else { panic!() };
    *modes = 2;
    let r = analyze(&m).unwrap();
    assert_eq!(r.modal(modal).unwrap().modes.len(), 2);
    assert!(r.warnings.iter().any(|w| w.text.contains("below the 90 % target")), "{:?}", r.warnings);
}

/// One storey, four columns; G = 4 × 100 kN and Q (category B, offices) =
/// 4 × 50 kN as joint loads on the floor joints, no self weight.
fn storey_with_loads() -> (Model, PatternId, PatternId) {
    let mut m = space_frame(1, 6.0, 1, 5.0, 1, 3.5);
    m.frame_loads.clear();
    let g = m.patterns.find("DEAD").unwrap();
    m.patterns[g].self_weight = 0.0;
    let q = m.patterns.find("LIVE").unwrap();
    m.patterns[q].action = Some(ActionCategory::Imposed(ImposedCategory::B));
    let top: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.position[2] > 1.0).map(|(id, _)| id).collect();
    assert_eq!(top.len(), 4);
    for &j in &top {
        for (p, f) in [(g, 100.0e3), (q, 50.0e3)] {
            m.joint_loads.push(JointLoad { pattern: p, joint: j, values: [0.0, 0.0, -f, 0.0, 0.0, 0.0], generated: None, local: false, system: None });
        }
    }
    (m, g, q)
}

/// EN 1998-1 3.2.4 / 4.2.4: mass of G + ψE·Q with ψE = φ·ψ2 = 0.8 × 0.3 = 0.24
/// (category B, storeys with correlated occupancies). Hand total:
/// (400 + 0.24 × 200) kN / g = 448 kN / 9.80665 m/s² = 45 683.3 kg.
/// Independent storeys (φ = 0.5): (400 + 0.15 × 200) / g = 43 847.9 kg.
#[test]
fn en1998_mass_with_psi_e_matches_hand_total() {
    let (mut m, g, q) = storey_with_loads();
    m.options.mass_source.element_self_mass = false;
    m.options.mass_source.preset = Some(MassPreset::En1998 { occupancy: En1998Occupancy::Correlated });
    let rows = m.options.mass_source.pattern_factors(&m);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].pattern, rows[0].factor), (g, 1.0));
    assert_eq!(rows[1].pattern, q);
    close(rows[1].factor, 0.24, 1e-12, "ψE");
    close(total_mass(&m), 448.0e3 / GRAVITY, 1e-12, "EN mass (φ = 0.8)");
    close(448.0e3 / GRAVITY, 45_683.3, 1e-5, "hand value");
    m.options.mass_source.preset = Some(MassPreset::En1998 { occupancy: En1998Occupancy::Independent });
    close(total_mass(&m), 430.0e3 / GRAVITY, 1e-12, "EN mass (φ = 0.5)");
    // ASCE 7-22 12.7.2: office live load is not seismic weight; as storage
    // (category E) 25 % of it is.
    m.options.mass_source.preset = Some(MassPreset::asce7());
    close(total_mass(&m), 400.0e3 / GRAVITY, 1e-12, "ASCE mass, office live");
    m.patterns[q].action = Some(ActionCategory::Imposed(ImposedCategory::E));
    close(total_mass(&m), 450.0e3 / GRAVITY, 1e-12, "ASCE mass, storage live");
    // Without a preset the entered factors apply, as before.
    m.options.mass_source.preset = None;
    m.options.mass_source.patterns = vec![PatternFactor { pattern: g, factor: 1.0 }];
    close(total_mass(&m), 400.0e3 / GRAVITY, 1e-12, "custom");
}

/// Element self mass plus loads with the patterns' self weight ignored gives
/// the same mass as the self weight from the loads; the old combination of
/// both counts it twice (and is reported).
#[test]
fn self_weight_is_not_counted_twice() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    m.frame_loads.clear();
    let dead = m.patterns.find("DEAD").unwrap();
    assert_eq!(m.patterns[dead].self_weight, 1.0);
    // Template: from loads (self mass off, DEAD with its self weight).
    let from_loads = total_mass(&m);
    assert!(from_loads > 0.0);
    assert!(m.options.mass_source.self_weight_counted_twice(&m).is_empty());
    m.options.mass_source.element_self_mass = true;
    assert_eq!(m.options.mass_source.self_weight_counted_twice(&m), vec![dead]);
    close(total_mass(&m), 2.0 * from_loads, 1e-9, "counted twice");
    m.options.mass_source.pattern_self_weight = false;
    assert!(m.options.mass_source.self_weight_counted_twice(&m).is_empty());
    close(total_mass(&m), from_loads, 1e-9, "element self mass + applied loads");
}

/// A case switched off is not analysed unless a combination or an analysed
/// case needs it.
#[test]
fn cases_not_to_solve_are_skipped_unless_needed() {
    let mut m = building();
    let live = m.cases.find("LIVE").unwrap();
    let modal = m.cases.find("MODAL").unwrap();
    m.cases[modal].solve = false;
    let all = analyze(&m).unwrap();
    assert!(matches!(all.cases.get(&modal), Some(CaseResult::Modal(_))), "the RS cases need the modal case");
    m.cases[live].solve = false;
    let used = m.combos.values().any(|c| c.items.iter().any(|i| i.source == ResultSource::Case(live)));
    let r = analyze(&m).unwrap();
    assert_eq!(r.cases.contains_key(&live), used, "LIVE is analysed only for the combinations");
    for c in m.combos.values().filter(|c| !c.items.is_empty()) {
        assert!(r.combos.values().count() > 0, "combination {} evaluated", c.name);
    }
    // Remove the combinations and RS cases: LIVE and MODAL are skipped.
    let mut m2 = m.clone();
    let rs: Vec<CaseId> = m2.cases.iter().filter(|(_, c)| c.modal_dependency().is_some()).map(|(id, _)| id).collect();
    for id in rs {
        m2.delete_case(id);
    }
    let combos: Vec<ComboId> = m2.combos.ids().collect();
    for id in combos {
        m2.combos.remove(id);
    }
    let r = analyze(&m2).unwrap();
    assert!(!r.cases.contains_key(&live) && !r.cases.contains_key(&modal));
    assert!(r.warnings.iter().any(|w| w.text.starts_with("2 load case(s) not analysed")), "{:?}", r.warnings);
    // Results of the other cases are unchanged by skipping.
    let dead = m.cases.find("DEAD").unwrap();
    assert_eq!(r.cases.get(&dead), all.cases.get(&dead));
}
