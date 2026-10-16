//! Analysis → design round trips on small models.

use keystone_core::{
    FrameLoadKind, FrameSection, LoadDirection, Model, ResultSource, SectionProperties, SectionShape,
    templates,
};
use keystone_design::*;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

/// Simply supported 8 m span along X carrying a factored 25 kN/m uniform
/// load (no self-weight), using the 450 mm test beam (Fy = 345 MPa).
fn simple_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape = SectionShape::ISection {
        depth: 0.45,
        flange_width: 0.2,
        flange_thickness: 0.016,
        web_thickness: 0.0095,
        root_radius: 0.0,
    };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(
        dead,
        frame,
        FrameLoadKind::uniform(LoadDirection::Gravity, 25.0e3),
    );
    // 0.5 m stations so the quarter points used by Cb fall on stations.
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

#[test]
fn simply_supported_beam_ratio_matches_hand_calculation() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let checks = check_model(&m, &results, &[source], &SteelDesignSettings::default());
    assert_eq!(checks.len(), 1);
    let c = &checks[0];
    assert_eq!(c.status, CheckStatus::Pass, "{c:#?}");

    // Mu = w·L²/8 = 25e3·64/8 = 200 000 N·m at midspan.
    let g = c.governing.as_ref().unwrap();
    assert_close(g.station, 4.0, 1e-9, "governing station");
    assert_close(g.forces[5].abs(), 200_000.0, 1e-6, "Mu");
    assert_eq!(g.equation, "H1-1b");
    // Cb from the parabolic diagram: 12.5/(2.5 + 3·0.75 + 4·1 + 3·0.75) = 12.5/11 = 1.13636.
    let cap = c.capacity.as_ref().unwrap();
    assert_close(cap.flexure_33.cb, 12.5 / 11.0, 1e-6, "Cb");
    // Lb = 8 m > Lr = 5.6735 m → elastic LTB.
    // Lb/rts = 8/0.053878 = 148.484; Fcr = Cb·π²E/148.484²·√(1 + 0.078·9.6691e-4·148.484²)
    //   = 1.13636·89.532e6·√2.66280 = 1.13636·146.098e6 = 166.02 MPa
    // Mn = Fcr·Sx = 166.02e6·1.59700e-3 = 265 132 N·m; φMn = 238 619 N·m
    assert_eq!(cap.flexure_33.equation, "F2-3 LTB (elastic)");
    assert_close(cap.flexure_33.nominal, 265_132.5, 1e-5, "Mn");
    // Ratio = Mu/(φMn) = 200 000/238 619 = 0.83816 (Pr = 0 → H1-1b reduces to Mr/Mc).
    assert_close(c.ratio, 0.838_155, 1e-5, "D/C");
    // Shear: Vu = wL/2 = 100 kN at the supports; φVn = 884 925 N → 0.11300.
    assert_close(c.max_shear_2, 100_000.0 / 884_925.0, 1e-6, "shear ratio");

    // ASD with the same load treated as an ASD combination: Mn/Ω = 265 132/1.67 = 158 762 N·m
    // → 200 000/158 762 = 1.25975, overstressed.
    let asd = SteelDesignParams {
        method: DesignMethod::Asd,
        ..Default::default()
    };
    let frame = m.frames.first_id().unwrap();
    let c = check_frame(&m, frame, &results, &[source], &asd);
    assert_eq!(c.status, CheckStatus::Overstressed);
    assert_close(c.ratio, 1.259_746, 1e-5, "ASD D/C");
}

#[test]
fn beam_column_switches_to_h1_1a() {
    let (mut m, source) = simple_beam();
    // 200 kN axial compression applied at the roller end (joint j, free in X).
    let dead = m.patterns.find("DEAD").unwrap();
    let frame = m.frames.first_id().unwrap();
    let j = m.frames[frame].joint_j;
    m.add_joint_load(dead, j, [-200.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let c = check_frame(
        &m,
        frame,
        &results,
        &[source],
        &SteelDesignParams::default(),
    );
    let g = c.governing.as_ref().unwrap();
    assert_close(g.forces[0], -200.0e3, 1e-6, "P (compression negative)");
    // Compression, Lc = 8 m about both axes: ry = 0.045386 → Lc/r = 176.27
    // Fe = π²E/176.27² = 63.532 MPa; torsional (E4-2) = 216.92 MPa does not govern.
    // Fy/Fe = 5.43 > 2.25 → Fcr = 0.877·63.532 = 55.718 MPa (E3-3)
    // E7: the web (h/tw = 44 > 35.875) is slender by Table B4.1a but
    //     λr·√(Fy/Fcr) = 35.875·√(345/55.718) = 89.27 ≥ 44 → no reduction, Ae = Ag.
    // Pn = 55.718e6·0.010371 = 577 851 N; φPn = 520 066 N
    let cap = c.capacity.as_ref().unwrap();
    assert_close(cap.compression.available, 520_065.7, 1e-5, "φPn");
    assert_close(cap.compression.ae, 0.010_371, 1e-9, "Ae");
    // Pr/Pc = 200 000/520 066 = 0.38457 ≥ 0.2 → H1-1a:
    // 0.38457 + 8/9·(200 000/238 619) = 0.38457 + 0.74503 = 1.12959
    assert_eq!(g.equation, "H1-1a");
    assert_close(c.ratio, 1.129_594, 1e-5, "D/C");
    assert_eq!(c.status, CheckStatus::Overstressed);
    assert!(c.notes.is_empty(), "Lc/r = 176 < 200: {:?}", c.notes);
}

#[test]
fn midspan_bracing_splits_the_ltb_segments() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let mut settings = SteelDesignSettings::default();
    settings.overrides.insert(
        frame,
        SteelDesignParams {
            unbraced_length_ratio_ltb: 0.5,
            ..Default::default()
        },
    );
    let c = &check_model(&m, &results, &[source], &settings)[0];
    // Each 4 m half: M ∝ x(8 − x) → Mmax = 16 (x = 4), MA = 7, MB = 12, MC = 15 (x = 1, 2, 3)
    // Cb = 12.5·16/(40 + 21 + 48 + 45) = 200/154 = 1.29870
    // Inelastic LTB (Lp = 1.9233 < 4 < Lr = 5.6735): 1.29870·491 267 = 638 009 > Mp → Mn = Mp = 622 300 N·m
    // Ratio = 200 000/(0.9·622 300.5) = 200 000/560 070.4 = 0.357098
    let cap = c.capacity.as_ref().unwrap();
    assert_close(cap.flexure_33.cb, 200.0 / 154.0, 1e-6, "Cb");
    assert_close(cap.flexure_33.lb, 4.0, 1e-12, "Lb");
    assert_close(cap.flexure_33.nominal, 622_300.5, 1e-5, "Mn");
    assert_close(c.ratio, 0.357_098, 1e-5, "D/C");
}

#[test]
fn combination_envelope_uses_both_sides() {
    let (mut m, source) = simple_beam();
    // Envelope of +1.0·DEAD and −0.5·DEAD: the max side carries the sagging
    // diagram, the min side the hogging one. Their magnitudes govern equally
    // with the larger (1.0) factor.
    let c1 = m.add_combo("D", keystone_core::ComboType::LinearAdd, &[(source, 1.0)]);
    let c2 = m.add_combo(
        "-0.5D",
        keystone_core::ComboType::LinearAdd,
        &[(source, -0.5)],
    );
    let env = m.add_combo(
        "ENV",
        keystone_core::ComboType::Envelope,
        &[
            (ResultSource::Combo(c1), 1.0),
            (ResultSource::Combo(c2), 1.0),
        ],
    );
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let c = check_frame(
        &m,
        frame,
        &results,
        &[ResultSource::Combo(env)],
        &SteelDesignParams::default(),
    );
    assert_close(c.ratio, 0.838_155, 1e-5, "envelope D/C");
    assert_eq!(
        c.governing.as_ref().unwrap().source,
        ResultSource::Combo(env)
    );
}

#[test]
fn check_model_reports_unsupported_and_skips_non_steel() {
    let (mut m, source) = simple_beam();
    let steel = m.materials.find("STEEL").unwrap();
    let conc = m.materials.find("CONC").unwrap();
    let general = m.sections.insert(FrameSection::new(
        "GEN",
        steel,
        SectionShape::General(SectionProperties {
            area: 0.002,
            i33: 2.0e-6,
            i22: 1.0e-6,
            torsion: 1.0e-8,
            ..Default::default()
        }),
    ));
    let rc = m.sections.insert(FrameSection::new(
        "RC",
        conc,
        SectionShape::Rectangle {
            depth: 0.5,
            width: 0.3,
        },
    ));
    // Slender-web tube: h/t = (600 − 12)/4 = 147 > 5.70·√(E/Fy) = 137.2.
    let tube = m.sections.insert(FrameSection::new(
        "HSS600",
        steel,
        SectionShape::Tube {
            depth: 0.6,
            width: 0.2,
            flange_thickness: 0.004,
            web_thickness: 0.004,
            corner_radius: 0.0,
        },
    ));
    let j0 = m.add_joint([0.0, 0.0, 3.0]);
    let j1 = m.add_joint([4.0, 0.0, 3.0]);
    let j2 = m.add_joint([8.0, 0.0, 3.0]);
    let a = m.add_frame(j0, j1, general);
    m.add_frame(j1, j2, rc);
    let t = m.add_frame(j0, j2, tube);
    // Only the original beam has analysis results; unsupported shapes are
    // reported before results are looked up.
    let beam_results = keystone_solver::analyze(&simple_beam().0).unwrap();
    let checks = check_model(
        &m,
        &beam_results,
        &[source],
        &SteelDesignSettings::default(),
    );
    assert_eq!(checks.len(), 3, "concrete frame skipped");
    let by_frame = |id| checks.iter().find(|c| c.frame == id).unwrap();
    match &by_frame(a).status {
        CheckStatus::NotSupported(r) => assert!(r.contains("General"), "{r}"),
        s => panic!("general section: {s:?}"),
    }
    match &by_frame(t).status {
        CheckStatus::NotSupported(r) => assert!(r.contains("slender web"), "{r}"),
        s => panic!("tube: {s:?}"),
    }
    assert!(by_frame(t).classification.is_some());
}

#[test]
fn settings_round_trip_through_json() {
    let mut settings = SteelDesignSettings::default();
    settings.overrides.insert(
        keystone_core::FrameId(7),
        SteelDesignParams {
            method: DesignMethod::Asd,
            k22: 0.8,
            cb: Some(1.3),
            ..Default::default()
        },
    );
    let json = serde_json::to_string(&settings).unwrap();
    let back: SteelDesignSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, settings);
    // Missing fields take their defaults.
    let partial: SteelDesignParams = serde_json::from_str(r#"{"k33": 2.0}"#).unwrap();
    assert_eq!(
        partial,
        SteelDesignParams {
            k33: 2.0,
            ..Default::default()
        }
    );
}
