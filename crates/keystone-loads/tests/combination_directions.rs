//! Directional combination of separate seismic cases, end to end: the
//! template building with response spectrum cases RSX and RSY gets its code
//! combinations from the saved wizard settings, is analysed, and the
//! combination results are checked against the hand combination of the case
//! results (EN 1998-1 4.3.3.5.1; ASCE 7-22 12.5.1.2).

use keystone_core::loads::combination_settings::{CombinationCode, SeismicDirections};
use keystone_core::*;
use keystone_loads::combinations as cg;
use keystone_solver::{AnalysisResults, CaseResult};

/// (max, min) reactions at a joint for a case.
fn case_reaction(r: &AnalysisResults, case: CaseId, joint: JointId) -> ([f64; 6], [f64; 6]) {
    match &r.cases[&case] {
        CaseResult::Static(s) => (s.reactions[&joint], s.reactions[&joint]),
        CaseResult::Spectrum(s) => (s.max.reactions[&joint], s.min.reactions[&joint]),
        other => panic!("unexpected {other:?}"),
    }
}

fn combo_reaction(r: &AnalysisResults, combo: ComboId, joint: JointId) -> ([f64; 6], [f64; 6]) {
    let c = &r.combos[&combo];
    (c.max.reactions[&joint], c.min.reactions[&joint])
}

fn factor(m: &Model, combo: ComboId, source: ResultSource) -> f64 {
    m.combos[combo].items.iter().filter(|i| i.source == source).map(|i| i.factor).sum()
}

fn close(a: f64, b: f64, scale: f64) -> bool {
    (a - b).abs() <= 1e-9 * scale.max(1.0)
}

fn building() -> Model {
    // Two bays by one, so both spectra load every column.
    keystone_loads::combinations::with_code_combinations(templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5))
}

#[test]
fn template_100_30_matches_hand_combination() {
    let m = building();
    let s = m.combination_settings.as_ref().unwrap();
    assert_eq!(s.code, CombinationCode::Asce7);
    assert_eq!(s.asce7.seismic_directions, SeismicDirections::Percent30);
    let (d, l, rsx, rsy) = (m.cases.find("DEAD").unwrap(), m.cases.find("LIVE").unwrap(), m.cases.find("RSX").unwrap(), m.cases.find("RSY").unwrap());
    // LRFD 6 with 100 % X and 30 % Y: (1.2 + 0.2·SDS) D + E + L, SDS = 1.0 of the template spectrum.
    let name = "LRFD 6: 1.4D + 1.0E[RSX] + 0.3E[RSY] + 1.0L";
    let combo = m.combos.find(name).unwrap_or_else(|| panic!("{:#?}", m.combos.values().map(|c| &c.name).collect::<Vec<_>>()));
    assert_eq!(factor(&m, combo, ResultSource::Case(d)), 1.4);
    assert_eq!(factor(&m, combo, ResultSource::Case(l)), 1.0);
    assert_eq!(factor(&m, combo, ResultSource::Case(rsx)), 1.0);
    assert_eq!(factor(&m, combo, ResultSource::Case(rsy)), 0.3);
    assert!(m.combos.find("LRFD 6: 1.4D + 0.3E[RSX] + 1.0E[RSY] + 1.0L").is_some());
    // Spectral cases are unsigned: no "- E" variants.
    assert!(m.combos.values().all(|c| !c.name.contains("- 1.0E[RS")));
    let r = keystone_solver::analyze(&m).unwrap();
    let joint = m.joints.first_id().unwrap();
    let (dv, _) = case_reaction(&r, d, joint);
    let (lv, _) = case_reaction(&r, l, joint);
    let (x, _) = case_reaction(&r, rsx, joint);
    let (y, _) = case_reaction(&r, rsy, joint);
    let (max, min) = combo_reaction(&r, combo, joint);
    for k in 0..6 {
        // Spectral maxima are positive envelopes; the combination is 1.4D + L ± (x + 0.3y).
        let static_part = 1.4 * dv[k] + lv[k];
        let seismic = x[k] + 0.3 * y[k];
        assert!(x[k] >= 0.0 && y[k] >= 0.0);
        assert!(close(max[k], static_part + seismic, static_part.abs() + seismic), "component {k}: {} vs {}", max[k], static_part + seismic);
        assert!(close(min[k], static_part - seismic, static_part.abs() + seismic), "component {k}");
    }
    // Both directions do something at this joint (the check is not trivial).
    assert!(x[0] > 0.0 && y[1] > 0.0);
}

#[test]
fn srss_of_directions_matches_hand_combination() {
    let mut m = building();
    {
        let s = m.combination_settings.as_mut().unwrap();
        s.code = CombinationCode::En1990;
        s.en1990.seismic_directions = SeismicDirections::Srss;
    }
    cg::regenerate(&mut m).unwrap();
    let (d, l, rsx, rsy) = (m.cases.find("DEAD").unwrap(), m.cases.find("LIVE").unwrap(), m.cases.find("RSX").unwrap(), m.cases.find("RSY").unwrap());
    let srss = m.combos.iter().find(|(_, c)| c.kind == ComboType::Srss).map(|(id, _)| id).unwrap();
    assert_eq!(m.combos[srss].name, "SEISMIC SRSS: E[RSX], E[RSY]");
    // 6.12b: G + AEd + ψ2·Q, ψ2 = 0.3 for a live load (category B).
    let combo = m.combos.iter().find(|(_, c)| c.name.starts_with("ULS 6.12b") && c.items.iter().any(|i| i.source == ResultSource::Combo(srss))).map(|(id, _)| id).unwrap();
    assert_eq!(factor(&m, combo, ResultSource::Case(d)), 1.0);
    assert_eq!(factor(&m, combo, ResultSource::Case(l)), 0.3);
    // No 6.12b combination with one direction alone.
    assert!(m.combos.values().filter(|c| c.name.starts_with("ULS 6.12b")).all(|c| c.items.iter().all(|i| i.source != ResultSource::Case(rsx))));
    let r = keystone_solver::analyze(&m).unwrap();
    let joint = m.joints.first_id().unwrap();
    let (dv, _) = case_reaction(&r, d, joint);
    let (lv, _) = case_reaction(&r, l, joint);
    let (x, _) = case_reaction(&r, rsx, joint);
    let (y, _) = case_reaction(&r, rsy, joint);
    let (max, min) = combo_reaction(&r, combo, joint);
    for k in 0..6 {
        let static_part = dv[k] + 0.3 * lv[k];
        let e = x[k].hypot(y[k]);
        assert!(close(max[k], static_part + e, static_part.abs() + e), "component {k}");
        assert!(close(min[k], static_part - e, static_part.abs() + e), "component {k}");
    }
    // Regenerating replaces the auxiliary combination too (no duplicates).
    let before = m.combos.len();
    cg::regenerate(&mut m).unwrap();
    assert_eq!(m.combos.len(), before);
    assert_eq!(m.combos.values().filter(|c| c.kind == ComboType::Srss).count(), 1);
}
