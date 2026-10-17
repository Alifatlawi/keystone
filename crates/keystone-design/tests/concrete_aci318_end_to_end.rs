//! ACI 318-19 design after a keystone_solver analysis.
//!
//! Material: the template "CONC" (f'c = 28 MPa, Ec = 4700√28 MPa); bars
//! fy = fyt = 420 MPa; bar centres 60 mm from the faces (defaults).

use keystone_core::{
    AnalysisOptions, FrameLoadKind, FrameSection, LoadDirection, Model, PatternType, ResultSource,
    SectionShape, restraint, templates,
};
use keystone_design::CheckStatus;
use keystone_design::concrete::ColumnSection;
use keystone_design::concrete::aci318::*;
use std::f64::consts::PI;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs().max(1e-12),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

/// Simply supported 8 m concrete beam, 300 × 600 mm, factored 40 kN/m (no self-weight).
fn concrete_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle {
        depth: 0.6,
        width: 0.3,
    };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(
        dead,
        frame,
        FrameLoadKind::uniform(LoadDirection::Gravity, 40.0e3),
    );
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

#[test]
fn simply_supported_beam_bottom_steel_matches_hand_value() {
    let (m, source) = concrete_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let designs = design_model(&m, &results, &[source], &ConcreteDesignSettings::default());
    assert_eq!(designs.len(), 1);
    let d = &designs[0];
    assert_eq!(d.kind, Some(ConcreteMemberKind::Beam));
    assert_eq!(d.status, CheckStatus::Pass, "{d:#?}");
    let beam = d.beam.as_ref().unwrap();
    assert_eq!(beam.stations.len(), 17);

    // Midspan: Mu = 40·8²/8 = 320 kN·m (sagging, +M3 → bottom steel), d = 540 mm
    // a = 540 − √(540² − 2·320e6/(0.9·0.85·28·300)) = 101.8167 mm
    // As = 0.85·28·300·101.8167/420 = 1730.884 mm² (> As,min = 540 mm²); no top steel.
    let mid = &beam.stations[8];
    assert_close(mid.station, 4.0, 1e-12, "midspan station");
    let pos = mid.positive.as_ref().unwrap();
    assert_close(pos.value.mu, 320.0e3, 1e-6, "Mu");
    assert_close(mid.as_bottom, 1730.884e-6, 1e-5, "As bottom at midspan");
    assert_eq!(mid.as_top, 0.0);
    assert_close(beam.max_as_bottom, 1730.884e-6, 1e-5, "max As bottom");
    let g = d.governing.as_ref().unwrap();
    assert_close(g.station, 4.0, 1e-12, "governing station");
    assert_eq!(g.item, "bottom flexure (+M3)");

    // Quarter point x = 2 m: Mu = 40·2·6/2 = 240 kN·m → As = 1262.608 mm².
    assert_close(
        beam.stations[4].as_bottom,
        1262.608e-6,
        1e-5,
        "As at x = 2 m",
    );

    // Support: Vu = 160 kN, Vc = 145.728 kN, Vs = 160/0.75 − 145.728 = 67.605 kN
    // Av/s = 67 605/(420·540) = 0.298084 mm²/mm > Av,min/s = 0.25; s_max = 270 mm.
    let support = &beam.stations[0];
    let sh = support.shear.as_ref().unwrap();
    assert_close(sh.value.vu, 160.0e3, 1e-6, "Vu");
    assert_close(support.av_s, 0.298_083_6e-3, 1e-5, "Av/s at the support");
    assert_close(sh.value.s_max, 0.27, 1e-12, "s max");
    assert_close(beam.max_av_s, 0.298_083_6e-3, 1e-5, "max Av/s");
    assert!(!beam.torsion_required);

    // Envelope of +1.0 and −0.5 times the load: the min side needs top steel
    // for −160 kN·m and the max side the same bottom steel as before.
    let mut m2 = m.clone();
    let c1 = m2.add_combo("D", keystone_core::ComboType::LinearAdd, &[(source, 1.0)]);
    let c2 = m2.add_combo(
        "-0.5D",
        keystone_core::ComboType::LinearAdd,
        &[(source, -0.5)],
    );
    let env = m2.add_combo(
        "ENV",
        keystone_core::ComboType::Envelope,
        &[
            (ResultSource::Combo(c1), 1.0),
            (ResultSource::Combo(c2), 1.0),
        ],
    );
    let results = keystone_solver::analyze(&m2).unwrap();
    let frame = m2.frames.first_id().unwrap();
    let d = design_frame(
        &m2,
        frame,
        &results,
        &[ResultSource::Combo(env)],
        &ConcreteDesignParams::default(),
    );
    let mid = &d.beam.as_ref().unwrap().stations[8];
    assert_close(mid.as_bottom, 1730.884e-6, 1e-5, "envelope As bottom");
    // −160 kN·m with d = 540: a = 540 − √(291 600 − 2·160e6/6426) = 48.2660 mm,
    // As = 7140·48.2660/420 = 820.52 mm².
    let a = 0.54 - (0.54f64.powi(2) - 2.0 * 160.0e3 / (0.9 * 0.85 * 28.0e6 * 0.3)).sqrt();
    let expected_top = 0.85 * 28.0e6 * 0.3 * a / 420.0e6;
    assert_close(mid.as_top, expected_top, 1e-5, "envelope As top");
    assert_close(expected_top, 820.52e-6, 1e-4, "hand value of As top");
    assert_eq!(
        mid.negative.as_ref().unwrap().side,
        keystone_design::EnvelopeSide::Min
    );
}

/// Pinned–pinned 6 m concrete column (plane XZ), 400 × 400 mm, axial
/// compression P at the top and joint moments that put the member in
/// single curvature with end moments `m_bottom` and `m_top`.
fn pinned_column(p: f64, m_bottom: f64, m_top: f64) -> (Model, ResultSource) {
    let mut m = Model::new("column");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let conc = m
        .materials
        .insert(keystone_core::Material::concrete("C28", 28.0e6));
    let sec = m.sections.insert(FrameSection::new(
        "C400",
        conc,
        SectionShape::Rectangle {
            depth: 0.4,
            width: 0.4,
        },
    ));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 6.0]);
    m.joints[base].restraint = restraint::PINNED;
    m.joints[top].restraint = [true, true, false, false, false, false];
    m.add_frame(base, top, sec);
    let (pat, case) = m.add_pattern_with_case("ULT", PatternType::Dead, 0.0);
    // Opposite global couples at the two ends give single curvature.
    m.add_joint_load(pat, top, [0.0, 0.0, -p, 0.0, -m_top, 0.0]);
    m.add_joint_load(pat, base, [0.0, 0.0, 0.0, 0.0, m_bottom, 0.0]);
    (m, ResultSource::Case(case))
}

#[test]
fn pinned_column_with_end_moments_is_magnified() {
    let (m, source) = pinned_column(1000.0e3, 100.0e3, 50.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let ab = PI * 0.025f64.powi(2) / 4.0;
    let params = ConcreteDesignParams {
        column_mode: ColumnMode::Check,
        column_layout: Some(ColumnLayout::Rectangular {
            bars_along_3: 3,
            bars_along_2: 3,
        }),
        bar_diameter: 0.025,
        // Bar centres 60 mm from the faces (axis distances given).
        nominal_cover: None,
        ..Default::default()
    };
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.kind, Some(ConcreteMemberKind::Column));
    let col = d.column.as_ref().unwrap();
    assert_eq!(col.bar_count, 8);
    assert_close(col.bar_area, ab, 1e-12, "bar area");

    // Analysis: P = −1000 kN throughout; M3 = 100 → 50 kN·m, same sign (single curvature).
    // Hand values (see the section tests): kℓu/r = 51.96 > 28, Pc = 3636.41 kN,
    // Cm = 0.8, δ = 1.263149 → Mc = 126.315 kN·m about local 3.
    let mag = col.slenderness.iter().find(|s| s.axis == "M3").unwrap();
    assert!(mag.slender);
    assert_close(mag.m1_m2, -0.5, 1e-6, "M1/M2");
    assert_close(mag.pu, 1000.0e3, 1e-9, "Pu");
    assert_close(mag.delta.unwrap(), 1.263_148_6, 1e-6, "δns");
    assert_close(mag.mc, 126_314.86, 1e-6, "Mc");
    // About local 2 there is no moment: M2,min = 27 kN·m is magnified with Cm = 1:
    // δ = 1/(1 − 1000/(0.75·3636.41)) = 1.578936 → 42.631 kN·m.
    let mag2 = col.slenderness.iter().find(|s| s.axis == "M2").unwrap();
    assert_close(mag2.cm, 1.0, 1e-12, "Cm with M2,min");
    assert_close(
        mag2.mc,
        27.0e3 / (1.0 - 1000.0 / (0.75 * 3_636.410_023)),
        1e-6,
        "Mc about 2",
    );

    // Every station is designed for at least Mc; the governing ratio is
    // the radial ratio of (1000 kN, 42.63 kN·m, 126.31 kN·m) on the surface.
    let g = d.governing.as_ref().unwrap();
    assert_close(g.design[0], 1000.0e3, 1e-9, "governing Pu");
    assert_close(g.design[2].abs(), 126_314.86, 1e-6, "governing Mu3");
    assert_close(g.design[1].abs(), mag2.mc, 1e-9, "governing Mu2");
    let section = ColumnSection::rectangular(
        0.4,
        0.4,
        0.06,
        3,
        3,
        ab,
        d.material.unwrap(),
        Confinement::Tied,
    );
    let direct = section
        .surface()
        .ratio(g.design[0], g.design[1], g.design[2]);
    assert_close(d.ratio.unwrap(), direct.ratio, 1e-12, "ratio");
    assert!(d.ratio.unwrap() < 1.0 && d.ratio.unwrap() > 0.3);
    assert_eq!(d.status, CheckStatus::Pass);
    assert!(
        d.notes.iter().any(|n| n.contains("6.6.4.5")),
        "{:?}",
        d.notes
    );
    // No shear in the column (end couples only produce constant shear
    // (100 − 50)/6 = 8.33 kN): below the Av,min threshold.
    let v = col.shear_2.as_ref().unwrap();
    assert_close(v.value.vu, 50.0e3 / 6.0, 1e-6, "V2");
    assert_eq!(v.value.av_s_required, 0.0);
}

#[test]
fn column_design_mode_finds_the_minimum_steel_ratio() {
    let (m, source) = pinned_column(2200.0e3, 150.0e3, 150.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    // Short column (k·ℓu = 0.3·6 = 1.8 m) to keep the demand unmagnified.
    let params = ConcreteDesignParams {
        unsupported_ratio_33: 0.3,
        unsupported_ratio_22: 0.3,
        ..Default::default()
    };
    let d = design_frame(&m, frame, &results, &[source], &params);
    let col = d.column.as_ref().unwrap();
    assert_eq!(col.mode, ColumnMode::Design);
    // Default layout for 400 mm with 60 mm cover: ⌈280/150⌉ + 1 = 3 bars per face.
    assert_eq!(col.bar_count, 8);
    assert!(col.rho > 0.01 && col.rho < 0.08, "ρ = {}", col.rho);
    assert!(col.ratio <= 1.0 && col.ratio > 0.995, "ratio {}", col.ratio);
    assert_eq!(d.status, CheckStatus::Pass);
    // 0.1 % less steel would not do.
    let section = ColumnSection::rectangular(
        0.4,
        0.4,
        0.06,
        3,
        3,
        (col.rho - 0.001) * 0.16 / 8.0,
        d.material.unwrap(),
        Confinement::Tied,
    );
    let g = d.governing.as_ref().unwrap();
    assert!(
        section
            .surface()
            .ratio(g.design[0], g.design[1], g.design[2])
            .ratio
            > 1.0
    );
    // Uniform moment (single curvature, 150 kN·m both ends) with Pu = 2200 kN.
    assert_close(g.design[0], 2200.0e3, 1e-9, "Pu");
    assert_close(g.design[2].abs(), 150.0e3, 1e-6, "Mu3");

    // An overloaded column reports 8 % as insufficient.
    let (m, source) = pinned_column(6000.0e3, 150.0e3, 150.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Overstressed);
    assert_close(d.column.as_ref().unwrap().rho, 0.08, 1e-9, "ρ max");
}

#[test]
fn unsupported_shapes_and_non_concrete_frames() {
    let (mut m, source) = concrete_beam();
    let conc = m.materials.find("CONC").unwrap();
    let tee = m.sections.insert(FrameSection::new(
        "T",
        conc,
        SectionShape::Tee {
            depth: 0.6,
            flange_width: 1.0,
            flange_thickness: 0.15,
            web_thickness: 0.3,
            root_radius: 0.0,
        },
    ));
    let j0 = m.add_joint([0.0, 0.0, 3.0]);
    let j1 = m.add_joint([8.0, 0.0, 3.0]);
    let t = m.add_frame(j0, j1, tee);
    let steel_frame = {
        let col = m.sections.find("COL").unwrap();
        m.add_frame(j0, j1, col)
    };
    let results = keystone_solver::analyze(&concrete_beam().0).unwrap();
    let designs = design_model(&m, &results, &[source], &ConcreteDesignSettings::default());
    assert_eq!(designs.len(), 2, "steel frame skipped");
    assert!(designs.iter().all(|d| d.frame != steel_frame));
    // Tee sections are designed as T-beams (here without results for it).
    let tee_design = designs.iter().find(|d| d.frame == t).unwrap();
    assert_eq!(tee_design.status, CheckStatus::NoResults);
    // Other open shapes are outside the scope.
    let pipe = m.sections.insert(FrameSection::new("P", conc, SectionShape::Pipe { diameter: 0.5, thickness: 0.1 }));
    m.frames[t].section = pipe;
    let d = design_frame(&m, t, &results, &[source], &ConcreteDesignParams::default());
    match &d.status {
        CheckStatus::NotSupported(r) => assert!(r.contains("rectangular and Tee"), "{r}"),
        s => panic!("pipe: {s:?}"),
    }
}

#[test]
fn settings_round_trip_through_json() {
    let mut settings = ConcreteDesignSettings::default();
    settings.overrides.insert(
        keystone_core::FrameId(3),
        ConcreteDesignParams {
            member_type: ConcreteMemberType::Column,
            column_layout: Some(ColumnLayout::Circular { bars: 10 }),
            confinement: Confinement::Spiral,
            column_mode: ColumnMode::Check,
            ..Default::default()
        },
    );
    let json = serde_json::to_string(&settings).unwrap();
    let back: ConcreteDesignSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, settings);
    // Parameters read on their own without a nominal cover keep the axis
    // distances (settings read from files turn the former default axis
    // distances into the equivalent nominal cover; see concrete_cover_migration.rs).
    let partial: ConcreteDesignParams = serde_json::from_str(r#"{"fy": 500e6}"#).unwrap();
    assert_eq!(
        partial,
        ConcreteDesignParams {
            fy: 500.0e6,
            nominal_cover: None,
            ..Default::default()
        }
    );
}
