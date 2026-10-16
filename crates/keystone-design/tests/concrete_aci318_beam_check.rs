//! ACI 318-19 beams in check mode: utilisation of the provided bars.
//!
//! f'c = 28 MPa (β1 = 0.85), fy = fyt = 420 MPa; units in the comments:
//! N, mm, MPa, kN·m.

use keystone_core::{FrameLoadKind, LoadDirection, Model, ResultSource, SectionShape, templates};
use keystone_design::CheckStatus;
use keystone_design::concrete::aci318::*;

fn close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs().max(1e-12), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

fn mat() -> ConcreteMaterial {
    ConcreteMaterial::new(28.0e6, 4700.0 * 28f64.sqrt() * 1e6, 420.0e6, 420.0e6, 1.0)
}

#[test]
fn flexural_check_of_given_steel() {
    // b = 300, d = 540, As = 1500, no compression steel, Mu = 200 kN·m:
    // a = 1500·420/(0.85·28·300) = 88.235, c = 88.235/0.85 = 103.806, εt = 0.003·(540 − 103.806)/103.806 = 0.012606 → φ = 0.90
    // Mn = 1500·420·(540 − 88.235/2) = 312.406 kN·m, φMn = 281.165 kN·m, Mu/φMn = 0.71133.
    let c = check_flexure(0.3, 0.6, 0.54, 1500.0e-6, 0.06, 0.0, 200.0e3, &mat());
    close(c.capacity.a, 0.088_235_3, 1e-6, "a");
    close(c.capacity.eps_t, 0.012_606, 1e-4, "εt");
    close(c.capacity.phi, 0.90, 1e-12, "φ");
    close(c.capacity.phi_mn, 281.1653e3, 1e-6, "φMn");
    close(c.ratio, 0.711_325, 1e-5, "Mu/φMn");
    assert!(!c.below_min);
}

fn concrete_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle { depth: 0.6, width: 0.3 };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(dead, frame, FrameLoadKind::uniform(LoadDirection::Gravity, 40.0e3));
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

#[test]
fn beam_check_mode_reports_a_ratio() {
    let (m, source) = concrete_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = ConcreteDesignParams {
        beam_mode: BeamMode::Check,
        beam_bars: BeamBars { top_count: 0, bottom_count: 4, bottom_diameter: 0.025, stirrup_legs: 2, stirrup_spacing: 0.15, ..Default::default() },
        // Bar centres 60 mm from the faces (axis distances given).
        nominal_cover: None,
        ..Default::default()
    };
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Pass, "{:?}", d.notes);
    // Midspan Mu = 320 kN·m, 4Ø25 = 1963.50 mm²: a = 1963.50·420/7140 = 115.500, c = 135.882,
    // εt = 0.003·(540 − 135.882)/135.882 = 0.008922 → φ = 0.90; Mn = 1963.50·420·(540 − 57.750) = 397.696 kN·m,
    // Mu/φMn = 320/357.927 = 0.89404.
    close(d.ratio.unwrap(), 0.894_038, 1e-5, "governing ratio");
    let g = d.governing.as_ref().unwrap();
    assert_eq!(g.item, "bottom flexure (+M3)");
    close(g.station, 4.0, 1e-12, "governing station");
    let beam = d.beam.as_ref().unwrap();
    assert_eq!(beam.mode, BeamMode::Check);
    close(beam.provided.unwrap()[1], 1963.495e-6, 1e-6, "provided bottom steel");
    // Support: Vu = 160 kN, Vc = 0.17·√28·300·540 = 145.728 kN, Av/s = 2·78.54/150 = 1.0472,
    // Vs = 1.0472·420·540 = 237.504 kN ≤ 0.66·√28·300·540 = 565.77 kN, φVn = 0.75·383.232 = 287.424 kN,
    // Vu/φVn = 0.55667.
    let sc = beam.stations[0].shear_check.as_ref().unwrap();
    close(sc.value.phi_vn, 287.4243e3, 1e-6, "φVn");
    close(sc.value.ratio, 0.556_668, 1e-5, "Vu/φVn");
    // The required steel is still reported.
    close(beam.stations[8].as_bottom, 1730.884e-6, 1e-5, "required As at midspan");
    // The trace carries the check.
    let t = d.trace.as_ref().unwrap();
    assert!(t.sections.iter().any(|s| s.heading.contains("provided bars")));
    assert!(t.all_passed());
    // Three bars do not suffice.
    let three = ConcreteDesignParams { beam_bars: BeamBars { bottom_count: 3, ..params.beam_bars }, ..params };
    let d = design_frame(&m, frame, &results, &[source], &three);
    assert_eq!(d.status, CheckStatus::Overstressed);
    assert!(d.ratio.unwrap() > 1.0);
    // Design mode keeps reporting steel only.
    let d = design_frame(&m, frame, &results, &[source], &ConcreteDesignParams::default());
    assert!(d.ratio.is_none() && d.beam.as_ref().unwrap().provided.is_none());
}
