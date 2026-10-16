//! Design-code editions: the edition stored in the design settings (old
//! settings load as the legacy editions), dispatch through the registry,
//! edition-qualified clause references in traces, NDP sets and the project's
//! code profile.

use keystone_core::{FrameSection, Material, Model, PatternType, ResultSource, SectionShape, restraint, templates};
use keystone_design::common::ndp;
use keystone_design::common::registry;
use keystone_design::concrete::en1992::Ec2Ndp;
use keystone_design::{
    AnnexId, CodeEdition, CodeFamily, ConcreteCode, ConcreteResults, DesignCode, DesignSettings, DesignStandard, SteelCheckResults,
    SteelCodeChoice, check_steel_model, design_concrete_model,
};

fn portal() -> (Model, keystone_solver::AnalysisResults, Vec<ResultSource>) {
    let m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
    let results = keystone_solver::analyze(&m).unwrap();
    let sources = DesignSettings::default().steel_sources(&m);
    (m, results, sources)
}

fn column() -> (Model, keystone_solver::AnalysisResults, Vec<ResultSource>) {
    let mut m = Model::new("column");
    let conc = m.materials.insert(Material::concrete("C30", 30.0e6));
    let sec = m.sections.insert(FrameSection::new("C500x400", conc, SectionShape::Rectangle { depth: 0.5, width: 0.4 }));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 3.0]);
    m.joints[base].restraint = restraint::FIXED;
    m.add_frame(base, top, sec);
    let (pat, case) = m.add_pattern_with_case("A", PatternType::Dead, 0.0);
    m.add_joint_load(pat, top, [40.0e3, 25.0e3, -1500.0e3, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    (m, results, vec![ResultSource::Case(case)])
}

#[test]
fn old_settings_load_as_the_legacy_editions() {
    // Design sections written before editions existed.
    for (json, steel, concrete) in [
        ("{}", "AISC 360-16", "ACI 318-19"),
        (r#"{"steel":{"code":"En1993_1_1"},"concrete_code":"En1992_1_1"}"#, "EN 1993-1-1:2005", "EN 1992-1-1:2004"),
    ] {
        let s: DesignSettings = serde_json::from_str(json).unwrap();
        assert_eq!(s.steel_standard().edition.to_string(), steel);
        assert_eq!(s.concrete_standard().edition.to_string(), concrete);
        assert_eq!(s.steel.standard, None);
        assert_eq!(s.concrete_standard, None);
        // Written back, no edition field appears (the format fixtures stay unchanged).
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("standard"), "{text}");
    }
    let s: DesignSettings = serde_json::from_str("{}").unwrap();
    assert!(s.is_default());
    assert_eq!(s.steel_label(), "AISC 360-16 LRFD");
    assert_eq!(s.concrete_label(), "ACI 318-19");
}

#[test]
fn a_stored_edition_round_trips_and_unknown_editions_are_refused() {
    let mut s = DesignSettings::default();
    s.steel.code = DesignCode::En1993_1_1;
    // An explicit standard in the file reads back as written.
    s.steel.standard = Some(DesignStandard { edition: CodeEdition::EN_1993_1_1_2005, ndp: Some(AnnexId::recommended()) });
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains(r#""standard":{"edition":"EN 1993-1-1:2005","ndp":"recommended"}"#), "{text}");
    let back: DesignSettings = serde_json::from_str(&text).unwrap();
    assert_eq!(back, s);
    assert_eq!(back.steel_standard(), DesignStandard::legacy(CodeFamily::En1993_1_1));
    // Selecting the legacy standard stores nothing.
    let mut t = DesignSettings::default();
    t.set_standard(DesignStandard::legacy(CodeFamily::En1993_1_1)).unwrap();
    assert_eq!(t.steel.code, DesignCode::En1993_1_1);
    assert_eq!(t.steel.standard, None);
    // An edition this version does not implement is refused with a clear message,
    // never designed to a different edition.
    let newer = r#"{"concrete_code":"Aci318_19","concrete_standard":{"edition":"ACI 318-25"}}"#;
    let err = serde_json::from_str::<DesignSettings>(newer).unwrap_err().to_string();
    assert!(err.contains("ACI 318-25 is not available"), "{err}");
    assert!(serde_json::from_str::<DesignSettings>(r#"{"concrete_standard":{"edition":"SBC 304-2018"}}"#).is_err());
    // (AISC 360-22 is implemented since E3; EN 1993-1-1:2022 is not yet.)
    assert!(t.set_standard(DesignStandard::of(CodeEdition::EN_1993_1_1_2022)).is_err());
    // Changing the code drops a standard of the other code.
    t.set_steel_choice(SteelCodeChoice::AiscLrfd);
    assert_eq!(t.steel_standard().edition, CodeEdition::AISC_360_16);
}

#[test]
fn dispatch_finds_the_edition_in_the_registry_and_results_are_unchanged() {
    let (m, results, sources) = portal();
    let mut s = DesignSettings::default();
    let none = check_steel_model(&m, &results, &sources, &s.steel);
    s.steel.standard = Some(DesignStandard::of(CodeEdition::AISC_360_16));
    let explicit = check_steel_model(&m, &results, &sources, &s.steel);
    assert_eq!(none, explicit);
    assert!(matches!(none, SteelCheckResults::Aisc360_16(_)));
    // Each family's registered edition is the one the dispatch runs.
    s.set_steel_choice(SteelCodeChoice::En1993);
    assert_eq!(s.steel.edition(), CodeEdition::EN_1993_1_1_2005);
    assert!(matches!(check_steel_model(&m, &results, &sources, &s.steel), SteelCheckResults::En1993_1_1(_)));
    let (c, cres, csrc) = column();
    let d = DesignSettings::default();
    let by_code = design_concrete_model(&c, &cres, &csrc, ConcreteCode::En1992_1_1, &d.concrete);
    let by_edition = design_concrete_model(&c, &cres, &csrc, CodeEdition::EN_1992_1_1_2004, &d.concrete);
    assert_eq!(by_code, by_edition);
    assert!(matches!(by_edition, ConcreteResults::En1992_1_1(_)));
    assert_eq!(registry::editions_of(CodeFamily::Aci318).collect::<Vec<_>>(), [CodeEdition::ACI_318_19]);
}

#[test]
fn traces_carry_the_edition_of_their_clauses() {
    let (m, results, sources) = portal();
    let mut s = DesignSettings::default();
    for (choice, edition) in [(SteelCodeChoice::AiscLrfd, "AISC 360-16"), (SteelCodeChoice::En1993, "EN 1993-1-1:2005")] {
        s.set_steel_choice(choice);
        let checks = check_steel_model(&m, &results, &sources, &s.steel);
        let t = (0..checks.len()).find_map(|k| checks.trace(k)).expect("a trace");
        assert_eq!(t.edition.map(|e| e.to_string()).as_deref(), Some(edition));
        let refs: Vec<String> = t.clause_refs().map(|r| r.to_string()).collect();
        assert!(!refs.is_empty());
        // Every clause of the code is qualified by the edition; other documents are cited as they are.
        assert!(refs.iter().all(|r| r.starts_with(edition) || r.starts_with("EN 1993-1-5")), "{refs:?}");
        assert!(serde_json::to_string(t).unwrap().contains(&format!(r#""edition":"{edition}""#)));
    }
    let (c, cres, csrc) = column();
    let d = DesignSettings::default();
    for (code, edition) in [(ConcreteCode::Aci318_19, "ACI 318-19"), (ConcreteCode::En1992_1_1, "EN 1992-1-1:2004")] {
        let out = design_concrete_model(&c, &cres, &csrc, code, &d.concrete);
        let t = out.trace(0).expect("a trace");
        assert_eq!(t.edition.map(|e| e.to_string()).as_deref(), Some(edition));
        let refs: Vec<String> = t.clause_refs().map(|r| r.to_string()).collect();
        assert!(refs.iter().any(|r| r.starts_with(edition)), "{refs:?}");
        // "EN 1992-1-1 6.2.2" becomes "EN 1992-1-1:2004 6.2.2", never "EN 1992-1-1:2004 EN 1992-1-1 6.2.2".
        assert!(refs.iter().all(|r| !r.contains("EN 1992-1-1 ") && !r.contains("ACI 318-19 ACI")), "{refs:?}");
    }
}

#[test]
fn ndp_sets_are_applied_and_project_changes_are_reported() {
    let mut s = DesignSettings::default();
    s.set_steel_choice(SteelCodeChoice::En1993);
    s.set_concrete_code(ConcreteCode::En1992_1_1);
    let rec = AnnexId::recommended();
    assert_eq!(s.ndp_set(CodeFamily::En1993_1_1).unwrap().meta.annex, rec);
    assert!(s.ndp_changes(CodeFamily::En1993_1_1).is_empty() && s.ndp_changes(CodeFamily::En1992_1_1).is_empty());
    // A project override of individual NDPs (existing behaviour) is kept and reported.
    s.steel.ec3.defaults.gamma_m1 = 1.1;
    s.concrete.ec2.alpha_cc = 0.85;
    s.steel.ec3.overrides.insert(keystone_core::FrameId(1), keystone_design::steel::en1993::Ec3Params { beta_lt: 0.8, ..Default::default() });
    assert_eq!(s.ndp_changes(CodeFamily::En1993_1_1), ["gamma_m1", "beta_lt"]);
    assert_eq!(s.ndp_changes(CodeFamily::En1992_1_1), ["alpha_cc"]);
    assert_eq!(s.steel_label(), "EN 1993-1-1:2005 + NDPs: recommended (modified)");
    assert_eq!(s.concrete_label(), "EN 1992-1-1:2004 + NDPs: recommended (modified)");
    // Applying the set restores its values everywhere and keeps member data.
    s.steel.ec3.defaults.k33 = 0.7;
    s.apply_ndp_set(CodeFamily::En1993_1_1, &rec).unwrap();
    s.apply_ndp_set(CodeFamily::En1992_1_1, &rec).unwrap();
    assert!(s.ndp_changes(CodeFamily::En1993_1_1).is_empty() && s.ndp_changes(CodeFamily::En1992_1_1).is_empty());
    assert_eq!(s.steel.ec3.defaults.k33, 0.7);
    assert_eq!(s.concrete.ec2, Ec2Ndp::default());
    assert_eq!(s.steel.standard, None, "the recommended set of the legacy edition is not stored");
    assert!(s.apply_ndp_set(CodeFamily::En1993_1_1, &AnnexId("zz".into())).is_err());
    assert!(s.apply_ndp_set(CodeFamily::Aisc360, &rec).is_err());
    // The sets of an edition, recommended first.
    let sets: Vec<_> = ndp::sets_of(CodeEdition::EN_1992_1_1_2004).map(|s| s.meta.annex.clone()).collect();
    assert_eq!(sets, [rec]);
    assert!(ndp::sets_of(CodeEdition::AISC_360_16).next().is_none());
}
