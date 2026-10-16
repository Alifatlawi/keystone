//! Dynamics settings (T-H) are additive parts of the `.ksm` format: a modal
//! mass participation target, case descriptions and the "to solve" flag, the
//! mass source preset and self-weight basis, and the new spectrum parameters
//! (EC8 γI, β, vertical component; ASCE 7 R/Ie/Cd). Files without them read
//! and write unchanged.

use keystone_core::templates::space_frame;
use keystone_core::*;

#[test]
fn dynamics_settings_round_trip() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    let plain = keystone_io::to_string(&m).unwrap();
    for key in ["\"target\"", "\"description\"", "\"solve\"", "\"preset\"", "\"pattern_self_weight\"", "\"gamma_i\"", "\"reduction\""] {
        assert!(!plain.contains(key), "{key} is not written while unset");
    }
    assert_eq!(keystone_io::to_string(&keystone_io::from_str(&plain).unwrap()).unwrap(), plain, "unchanged on a round trip");

    let modal = m.cases.find("MODAL").unwrap();
    m.cases[modal].kind = LoadCaseKind::Modal { modes: 40, use_pdelta: false, target: Some(MassTarget { ratio: 0.95, directions: [true, true, true] }) };
    m.cases[modal].description = "Modes for the RS cases".into();
    let live = m.cases.find("LIVE").unwrap();
    m.cases[live].solve = false;
    let part = m.patterns.find("LIVE").unwrap();
    m.options.mass_source.preset = Some(MassPreset::Asce7 { storage_live: true, partitions: Some(part), roof_snow: true });
    m.options.mass_source.pattern_self_weight = false;
    let mut ec8 = Ec8Spectrum::new(0.25, SoilClass::C, 1, Some(1.5));
    ec8.gamma_i = 1.2;
    ec8.beta = 0.1;
    ec8.component = Ec8Component::Vertical;
    m.spectra.insert(SpectrumFunction { name: "EC8V".into(), kind: SpectrumKind::Eurocode8(ec8) });
    let mut asce = Asce7Spectrum::new(1.0, 0.6, 8.0);
    asce.reduction = Some(Asce7Reduction { r: 8.0, ie: 1.25, cd: 5.5 });
    m.spectra.insert(SpectrumFunction { name: "ASCE".into(), kind: SpectrumKind::Asce7(asce) });
    let text = keystone_io::to_string(&m).unwrap();
    assert_eq!(keystone_io::from_str(&text).unwrap(), m);

    let mut en = m.clone();
    en.options.mass_source.preset = Some(MassPreset::En1998 { occupancy: En1998Occupancy::Independent });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&en).unwrap()).unwrap(), en);
    // Deleting the partition pattern clears it from the preset.
    m.delete_pattern(part);
    assert_eq!(m.options.mass_source.preset, Some(MassPreset::Asce7 { storage_live: true, partitions: None, roof_snow: true }));
}
