//! Project standards and the detailed display units (T-A) are an additive
//! part of the `.ksm` format: saved when set, absent (and the file
//! unchanged) otherwise.

use keystone_core::units::{LengthUnit, RotationUnit, UnitCategory};
use keystone_core::*;
use std::path::PathBuf;

#[test]
fn standards_and_unit_choices_round_trip() {
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    let without = keystone_io::to_string(&m).unwrap();
    assert!(!without.contains("\"standards\""));
    assert!(!without.contains("section_property") && !without.contains("\"decimals\""));
    for r in Region::ALL {
        let mut s = ProjectStandards::for_region(r);
        s.seismic_mass = Some(MassPreset::En1998 { occupancy: En1998Occupancy::Independent });
        s.annex = "de".into();
        m.standards = Some(s);
        m.display_units.section = Some(LengthUnit::Cm);
        m.display_units.section_property = Some(LengthUnit::Mm);
        m.display_units.displacement = Some(LengthUnit::Mm);
        m.display_units.rotation = Some(RotationUnit::Deg);
        m.display_units.decimals.set(UnitCategory::Moment, Some(1));
        let text = keystone_io::to_string(&m).unwrap();
        let back = keystone_io::from_str(&text).unwrap();
        assert_eq!(back, m, "{r:?}");
    }
}

#[test]
fn verification_models_have_no_standards_and_write_back_unchanged() {
    for name in ["portal", "building", "slab"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../verification/{name}.ksm"));
        let m = keystone_io::load_model(&path).unwrap();
        assert!(m.standards.is_none(), "{name}");
        let u = m.display_units;
        assert_eq!(u, u.base(), "{name}: only base units in the file");
        let text = keystone_io::to_string(&m).unwrap();
        assert!(!text.contains("\"standards\"") && !text.contains("\"decimals\""), "{name}");
    }
}
