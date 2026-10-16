//! Templates per project standard: the parts of a template that depend on
//! the standards and are model data (the core holds no code rules). The
//! New model window (and any front end that creates a model for a
//! standard) calls [`apply_standards`] on a template model; the material
//! grades, the code combinations and the design settings of the standard
//! are added by `keystone_library`, `keystone_loads` and `keystone_design`.
//!
//! The template functions themselves are unchanged, so models built by
//! them (and the tests and verification models that use them) stay as they
//! were.

use crate::loads::combination_settings::CombinationCode;
use crate::loads::spectrum::{SoilClass, SpectrumKind};
use crate::loads::{ActionCategory, ImposedCategory, LoadCaseKind, PatternType};
use crate::model::standards::{ProjectStandards, SpectrumStandard};
use crate::model::Model;

/// Example EN 1998-1 design spectrum of the templates: ag = 0.25 g, ground
/// type B, type 1 spectrum, 5 % damping, behaviour factor q = 4. These are
/// placeholders like the ASCE 7 example (SDS = 1.0, SD1 = 0.6, R = 8): the
/// engineer replaces them with the project's values.
pub const EXAMPLE_EC8: SpectrumKind = SpectrumKind::Eurocode8 { ag: 0.25, soil: SoilClass::B, spectrum_type: 1, damping: 0.05, q: Some(4.0) };

/// Gives a template model the defaults of `standards` that live in the
/// model: the standards themselves, the display units of the standard's
/// template, the action categories of the patterns in the terms of the
/// combination standard (EN 1990: live loads are imposed category B
/// offices, roof live loads category H), the type of the response spectrum
/// functions and the seismic mass.
pub fn apply_standards(m: &mut Model, standards: &ProjectStandards) {
    m.standards = Some(standards.clone());
    m.display_units = standards.units.units();
    if standards.combination == Some(CombinationCode::En1990) {
        for (_, p) in m.patterns.iter_mut() {
            if p.action.is_none() {
                p.action = match p.kind {
                    PatternType::Live => Some(ActionCategory::Imposed(ImposedCategory::B)),
                    PatternType::RoofLive => Some(ActionCategory::Imposed(ImposedCategory::H)),
                    _ => None,
                };
            }
        }
    }
    if standards.spectrum == Some(SpectrumStandard::En1998) {
        use_en1998_spectra(m);
    }
    // Templates without a mass source (none today) keep the default.
    if !m.options.mass_source.patterns.is_empty() {
        standards.seismic_mass.apply(m);
    }
}

/// Replaces the ASCE 7 spectrum functions of a template by the example
/// EN 1998-1 design spectrum. The behaviour factor is in the EN function,
/// so the response spectrum cases using it get a scale of 1 (the ASCE 7
/// example divides by R in the case).
fn use_en1998_spectra(m: &mut Model) {
    let mut replaced = Vec::new();
    for (id, f) in m.spectra.iter_mut() {
        if matches!(f.kind, SpectrumKind::Asce7 { .. }) {
            f.kind = EXAMPLE_EC8;
            if f.name == "ASCE7" {
                f.name = "EC8".into();
            }
            replaced.push(id);
        }
    }
    for (_, case) in m.cases.iter_mut() {
        if let LoadCaseKind::ResponseSpectrum { loads, .. } = &mut case.kind {
            for l in loads.iter_mut().filter(|l| replaced.contains(&l.function)) {
                l.scale = 1.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::standards::Region;
    use crate::templates::*;

    #[test]
    fn eurocode_template_defaults() {
        let s = ProjectStandards::for_region(Region::Eurocode);
        let mut m = space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        apply_standards(&mut m, &s);
        assert_eq!(m.standards.as_ref(), Some(&s));
        assert_eq!(m.display_units, crate::UnitSystem::KN_M_C);
        let live = m.patterns.find("LIVE").unwrap();
        assert_eq!(m.patterns[live].category(), ActionCategory::Imposed(ImposedCategory::B));
        // EC8 spectrum with q in the function; cases at scale 1.
        let f = m.spectra.values().next().unwrap();
        assert_eq!((f.name.as_str(), f.kind.label()), ("EC8", "Eurocode 8"));
        for c in m.cases.values() {
            if let LoadCaseKind::ResponseSpectrum { loads, .. } = &c.kind {
                assert!(loads.iter().all(|l| l.scale == 1.0));
            }
        }
        // Mass: G + 0.3 Q (φ = 1.0, ψ2 = 0.3 for category B).
        let dead = m.patterns.find("DEAD").unwrap();
        let ms = &m.options.mass_source;
        assert!(!ms.element_self_mass);
        assert_eq!(ms.patterns.iter().map(|p| (p.pattern, p.factor)).collect::<Vec<_>>(), vec![(dead, 1.0), (live, 0.3)]);
        let errors: Vec<_> = m.validate().into_iter().filter(|i| i.severity == crate::Severity::Error).collect();
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn us_template_defaults_keep_the_template() {
        let s = ProjectStandards::for_region(Region::Us);
        let plain = space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        let mut m = plain.clone();
        apply_standards(&mut m, &s);
        assert_eq!(m.display_units, crate::UnitSystem::KIP_FT_F);
        // Same patterns, spectra, cases and mass source as the plain template.
        assert_eq!(m.patterns, plain.patterns);
        assert_eq!(m.spectra, plain.spectra);
        assert_eq!(m.cases, plain.cases);
        assert_eq!(m.options, plain.options);
        // Storage live load in the mass when chosen.
        let mut storage = s.clone();
        storage.seismic_mass = crate::SeismicMass::Asce7 { storage_live: true };
        let mut m2 = plain.clone();
        apply_standards(&mut m2, &storage);
        assert_eq!(m2.options.mass_source.patterns.len(), 2);
        assert_eq!(m2.options.mass_source.patterns[1].factor, 0.25);
    }

    #[test]
    fn mixed_building_for_each_region_validates() {
        for r in Region::ALL {
            let mut m = mixed_building(&MixedBuilding::default());
            apply_standards(&mut m, &ProjectStandards::for_region(r));
            let errors: Vec<_> = m.validate().into_iter().filter(|i| i.severity == crate::Severity::Error).collect();
            assert!(errors.is_empty(), "{r:?}: {errors:?}");
            assert_eq!(m.standards.as_ref().map(|s| s.region), Some(r));
        }
    }
}
