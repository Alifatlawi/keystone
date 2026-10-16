//! Action categories on patterns and the combination wizard settings are an
//! additive part of the `.ksm` format: saved when set, absent (and the file
//! unchanged) otherwise.

use keystone_core::loads::combination_settings::*;
use keystone_core::templates::space_frame;
use keystone_core::*;

#[test]
fn action_categories_and_wizard_settings_round_trip() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    let without = keystone_io::to_string(&m).unwrap();
    assert!(!without.contains("\"action\"") && !without.contains("combination_settings"));
    let live = m.patterns.find("LIVE").unwrap();
    m.patterns[live].action = Some(ActionCategory::Imposed(ImposedCategory::C));
    let (_, snow) = m.add_pattern_with_case("SNOW", PatternType::Snow, 0.0);
    let mut s = CombinationSettings::new(CombinationCode::En1990);
    s.en1990.uls_method = UlsMethod::Eq610ab;
    s.en1990.params.imposed[2] = Psi::new(0.6, 0.6, 0.5);
    s.en1990.seismic_directions = SeismicDirections::Srss;
    s.asce7.overstrength = Some(3.0);
    s.actions.push(CaseAction {
        case: snow,
        category: ActionCategory::Snow(SnowSite::High),
        both_signs: false,
        include: true,
        group: Some("ROOF".into()),
        direction: None,
    });
    s.actions.push(CaseAction {
        case: m.cases.find("RSX").unwrap(),
        category: ActionCategory::Seismic,
        both_signs: false,
        include: true,
        group: None,
        direction: Some(PlanDirection::X),
    });
    s.groups.push(ActionGroup { name: "ROOF".into(), relation: ActionRelation::Alternatives });
    s.generated = vec![ComboId(3), ComboId(4)];
    m.combination_settings = Some(s);
    let text = keystone_io::to_string(&m).unwrap();
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
}

/// The committed verification models (no categories, no settings) load
/// without them and are written back without them (the byte-for-byte check
/// of the format is `file_format.rs`).
#[test]
fn files_without_settings_are_unchanged() {
    for name in ["portal", "building", "slab"] {
        let path = format!("{}/../../verification/{name}.ksm", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        let doc = keystone_io::document_from_str(&text).unwrap();
        assert!(doc.model.combination_settings.is_none());
        assert!(doc.model.patterns.values().all(|p| p.action.is_none()));
        let again = keystone_io::document_to_string(&doc.model, &doc.design).unwrap();
        assert!(!again.contains("combination_settings") && !again.contains("\"action\""), "{name}");
        assert_eq!(keystone_io::document_from_str(&again).unwrap().model, doc.model, "{name}");
    }
}
