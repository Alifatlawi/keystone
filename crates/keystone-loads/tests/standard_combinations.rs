//! Code combinations of a new model follow its project standards (T-A).

use keystone_core::loads::combination_settings::{CombinationCode, SeismicDirections};
use keystone_core::{ProjectStandards, Region, templates};
use keystone_loads::combinations::{with_code_combinations, with_standard_combinations};

fn template(region: Region) -> keystone_core::Model {
    let mut m = templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5);
    templates::apply_standards(&mut m, &ProjectStandards::for_region(region));
    m
}

#[test]
fn eurocode_models_get_en1990_combinations() {
    let m = with_standard_combinations(template(Region::Eurocode));
    let s = m.combination_settings.as_ref().expect("wizard settings saved");
    assert_eq!(s.code, CombinationCode::En1990);
    assert_eq!(s.en1990.seismic_directions, SeismicDirections::Percent30);
    assert_eq!(s.generated.len(), m.combos.len());
    let names: Vec<&str> = m.combos.values().map(|c| c.name.as_str()).collect();
    assert!(names.iter().any(|n| n.contains("6.12b")), "{names:?}");
    assert!(names.iter().any(|n| n.contains("1.35G + 1.5Q(B)")), "{names:?}");
    // No ASCE combinations.
    assert!(!names.iter().any(|n| n.starts_with("LRFD")), "{names:?}");
}

#[test]
fn us_and_saudi_models_match_the_us_templates() {
    let plain = with_code_combinations(templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5));
    for r in [Region::Us, Region::Saudi] {
        let m = with_standard_combinations(template(r));
        assert_eq!(m.combination_settings, plain.combination_settings, "{r:?}");
        assert_eq!(m.combos, plain.combos, "{r:?}");
    }
}

#[test]
fn framework_only_and_unset_standards() {
    // Egypt: no combination standard, so no combinations.
    let m = with_standard_combinations(template(Region::Egypt));
    assert!(m.combos.is_empty() && m.combination_settings.is_none());
    // Without standards: as before (ASCE 7-22 LRFD).
    let m = with_standard_combinations(templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5));
    assert_eq!(m.combination_settings.unwrap().code, CombinationCode::Asce7);
}
