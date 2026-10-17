//! Pattern live load definitions and live load reduction settings in `.ksm`
//! files: written only when used, read back exactly.

use keystone_core::{LivePatternSet, PatternRule, templates};
use keystone_design::DesignSettings;
use keystone_io::{document_from_str, document_to_string};
use keystone_loads::live_reduction::{LiveReduction, MemberInput, ReductionCode};

#[test]
fn written_only_when_used_and_read_back() {
    let mut m = templates::continuous_beam(&[6.0, 6.0, 6.0]);
    templates::legacy_test_combinations(&mut m);
    let plain = document_to_string(&m, &DesignSettings::default()).unwrap();
    assert!(!plain.contains("live_patterns") && !plain.contains("live_reduction"));

    let live = m.patterns.find("LIVE").unwrap();
    keystone_loads::pattern_live::apply(&mut m, &LivePatternSet { rule: PatternRule::Aci318, ..LivePatternSet::new(live) }).unwrap();
    let frame = m.frames.ids().next().unwrap();
    let mut design = DesignSettings { live_reduction: Some(LiveReduction::for_code(ReductionCode::Asce7_22)), ..DesignSettings::default() };
    design.live_reduction.as_mut().unwrap().members.insert(frame, MemberInput { kll: Some(1.0), ..MemberInput::default() });
    let text = document_to_string(&m, &design).unwrap();
    assert!(text.contains("live_patterns") && text.contains("live_reduction"));
    let back = document_from_str(&text).unwrap();
    assert_eq!(back.model, m);
    assert_eq!(back.design, design);
}
