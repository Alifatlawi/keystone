//! Starter models: quick templates for common structure types.
//!
//! Templates hold geometry, sections, patterns (with their action categories)
//! and cases but no load combinations: the core holds no code rules. Every
//! front end that creates a model from a template (New model window, start-up
//! model, `keystone new`, the iPad bridge) passes it through
//! `keystone_loads::combinations::with_code_combinations`, which saves the
//! combination wizard settings of the template's standard (ASCE 7-22 LRFD) and
//! generates the combinations. Tests pinned to the old fixed combinations call
//! [`legacy_test_combinations`].
//!
//! Templates per project standard: [`apply_standards`] gives a template
//! model the standard's units, action categories, spectra and seismic mass
//! (File › New model, "Standards" step); the template functions themselves
//! are unchanged.

use crate::ids::*;
use crate::loads::*;
use crate::properties::material::Material;
use crate::model::*;
use crate::edit::mesh::divide_area;
use crate::properties::section::{FrameSection, SectionShape};
use crate::{AreaLoadKind, AreaMesh, Diaphragm, MeshMethod, ShellKind, ShellSection};
use crate::loads::spectrum::{SpectrumFunction, SpectrumKind};

mod blank;
mod continuous_beam;
mod mixed_building;
mod portal_frame_2d;
mod pratt_truss_2d;
mod slab_building;
mod space_frame;
mod standards;

pub use blank::*;
pub use continuous_beam::*;
pub use mixed_building::*;
pub use portal_frame_2d::*;
pub use pratt_truss_2d::*;
pub use slab_building::*;
pub use space_frame::*;
pub use standards::{apply_standards, example_ec8};

struct Defaults {
    column: SectionId,
    beam: SectionId,
    brace: SectionId,
    dead: PatternId,
    live: PatternId,
}

fn add_defaults(m: &mut Model) -> Defaults {
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    m.materials.insert(Material::concrete("CONC", 28.0e6));
    let column = m.sections.insert(FrameSection::new(
        "COL",
        steel,
        SectionShape::ISection { depth: 0.30, flange_width: 0.30, flange_thickness: 0.019, web_thickness: 0.011, root_radius: 0.0 },
    ));
    let beam = m.sections.insert(FrameSection::new(
        "BEAM",
        steel,
        SectionShape::ISection { depth: 0.40, flange_width: 0.18, flange_thickness: 0.0135, web_thickness: 0.0086, root_radius: 0.0 },
    ));
    let brace = m.sections.insert(FrameSection::new(
        "PIPE",
        steel,
        SectionShape::Pipe { diameter: 0.114, thickness: 0.006 },
    ));
    let (dead, _) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let (live, _) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 12, use_pdelta: false, target: None }));
    // Mass from loads: the DEAD pattern (self weight plus applied dead loads) is the
    // whole seismic mass, so element self mass is off; with both, self weight would
    // be counted twice.
    m.options.mass_source.element_self_mass = false;
    m.options.mass_source.patterns = vec![PatternFactor { pattern: dead, factor: 1.0 }];
    Defaults { column, beam, brace, dead, live }
}

/// Test fixture only: the fixed combinations the templates carried before
/// the code combinations of the combination wizard (T-E): 1.4D, 1.2D+1.6L and
/// their envelope, plus 1.2D+1.0W+L when there is a WIND case, in that order
/// (so ids and files of the models built by older tests stay the same).
/// These are not complete code combinations; new models get theirs from
/// `keystone_loads::combinations::with_code_combinations`.
pub fn legacy_test_combinations(m: &mut Model) {
    let case = |m: &Model, n: &str| m.cases.find(n).map(ResultSource::Case);
    let (Some(d), Some(l)) = (case(m, "DEAD"), case(m, "LIVE")) else { return };
    let c1 = m.add_combo("1.4D", ComboType::LinearAdd, &[(d, 1.4)]);
    let c2 = m.add_combo("1.2D+1.6L", ComboType::LinearAdd, &[(d, 1.2), (l, 1.6)]);
    m.add_combo("ENVELOPE", ComboType::Envelope, &[(ResultSource::Combo(c1), 1.0), (ResultSource::Combo(c2), 1.0)]);
    if let Some(w) = case(m, "WIND") {
        m.add_combo("1.2D+1.0W+L", ComboType::LinearAdd, &[(d, 1.2), (w, 1.0), (l, 1.0)]);
    }
}

/// [`legacy_test_combinations`] on a template model, for test fixtures.
pub fn with_legacy_test_combinations(mut m: Model) -> Model {
    legacy_test_combinations(&mut m);
    m
}

/// An ASCE 7 design spectrum and response spectrum cases in X and Y using the
/// model's modal case. The scale is 1/R with R = 8 (special moment frame).
fn add_spectrum_cases(m: &mut Model) {
    let Some(modal) = m.cases.find("MODAL") else { return };
    let f = m.spectra.insert(SpectrumFunction { name: "ASCE7".into(), kind: SpectrumKind::Asce7(crate::Asce7Spectrum::new(1.0, 0.6, 8.0)) });
    for (name, direction) in [("RSX", 0), ("RSY", 1)] {
        m.cases.insert(LoadCase::new(name, LoadCaseKind::ResponseSpectrum {
            modal_case: modal,
            loads: vec![SpectrumLoad { direction, function: f, scale: 1.0 / 8.0 }],
            modal_combination: ModalCombination::Cqc,
            directional_combination: DirectionalCombination::Srss,
            damping: 0.05,
            rules: SpectrumRules::default(),
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_validate() {
        for m in [
            continuous_beam(&[6.0, 8.0, 6.0]),
            portal_frame_2d(3, 6.0, 4, 3.5),
            pratt_truss_2d(6, 4.0, 4.0),
            space_frame(2, 6.0, 2, 5.0, 3, 3.5),
            slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2),
            mixed_building(&MixedBuilding::default()),
            mixed_building(&MixedBuilding { bays_x: 1, bays_y: 1, podium_heights: vec![4.0], steel_storeys: 1, ..Default::default() }),
        ] {
            let errors: Vec<_> = m.validate().into_iter().filter(|i| i.severity == Severity::Error).collect();
            assert!(errors.is_empty(), "{}: {errors:?}", m.title);
        }
    }

    #[test]
    fn space_frame_counts() {
        let m = space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        assert_eq!(m.joints.len(), 3 * 3 * 4);
        // 9 columns x 3 stories + per story (3x2 + 3x2) beams
        assert_eq!(m.frames.len(), 27 + 3 * 12);
    }

    #[test]
    fn mixed_building_layout() {
        let m = mixed_building(&MixedBuilding::default());
        // 20 column lines x 8 levels, plus per steel floor a mid-span joint on
        // the 16 girders and on the 4 Y-façade beams with braces.
        assert_eq!(m.joints.len(), 20 * 8 + 5 * 20);
        // Columns 20 x 7; podium beams 31 per floor; per steel floor 32 girder
        // halves, 15 + 4 beams along Y, 12 secondary beams and 16 braces.
        assert_eq!(m.frames.len(), 140 + 2 * 31 + 5 * (32 + 19 + 12 + 16));
        assert_eq!((m.areas.len(), m.diaphragms.len(), m.storeys.len()), (84, 7, 7));
        // Two-storey column tiers (20 x 2), girders (16 x 5) and braced façade beams (4 x 5).
        assert_eq!(m.member_sets.len(), 40 + 80 + 20);
        assert_eq!(m.section_lists.len(), 3);
        let group = |name: &str| m.groups.find(name).map(|g| m.groups[g].objects.frames.len()).unwrap_or(0);
        assert_eq!(group(mixed_groups::BRACES), 80);
        assert_eq!(group(mixed_groups::STEEL_COLUMNS), 100);
        assert_eq!(group(mixed_groups::CONCRETE_COLUMNS) + group(mixed_groups::CONCRETE_BEAMS), 40 + 62);
        // Every steel frame chooses its section from a list; braces and beams are pin-ended.
        let steel = m.materials.find("S345").unwrap();
        for (_, f) in m.frames.iter() {
            assert_eq!(f.auto_select.is_some(), m.sections[f.section].material == steel);
        }
        let z: Vec<f64> = m.storeys.values().map(|s| s.elevation).collect();
        assert!((z[6] - 26.5).abs() < 1e-9, "{z:?}");
        assert_eq!(m.options.area_mesh.method, MeshMethod::Auto { size: 1.0 });
        // Mass from DEAD only.
        assert!(!m.options.mass_source.element_self_mass);
        assert_eq!(m.options.mass_source.patterns.len(), 1);
    }

    #[test]
    fn slab_building_counts() {
        let m = slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2);
        // 9 base joints + 5 x 5 joints per floor (2 bays x 2 mesh cells each way)
        assert_eq!(m.joints.len(), 9 + 2 * 25);
        // columns 9 x 2; per floor one beam per bay edge: x-direction 3 lines x 2 bays,
        // y-direction 3 lines x 2 bays (the slab mesh does not split them)
        assert_eq!(m.frames.len(), 18 + 2 * 12);
        assert_eq!(m.areas.len(), 2 * 4 * 4);
        assert_eq!(m.diaphragms.len(), 2);
    }
}
