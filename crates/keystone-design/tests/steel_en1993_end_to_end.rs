//! Analysis → EN 1993-1-1 design round trips on small models.

use keystone_core::{
    FrameLoadKind, FrameSection, LoadDirection, Material, Model, PatternType, ResultSource,
    SectionShape, restraint, templates,
};
use keystone_design::steel::en1993::{self, Ec3Params, LtbMethod, SectionClass};
use keystone_design::*;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

fn eurocode_steel(fy_mpa: f64, fu_mpa: f64) -> Material {
    let mut m = Material::steel("S", fy_mpa * 1e6, fu_mpa * 1e6);
    m.e = 210.0e9;
    m
}

/// Simply supported 8 m span carrying a factored 25 kN/m (no self-weight),
/// beam 450 × 200 × 16 × 9.5 mm in S355.
fn simple_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let steel = m.materials.find("STEEL").unwrap();
    m.materials[steel] = Material {
        name: "S355".into(),
        ..eurocode_steel(355.0, 490.0)
    };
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
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

#[test]
fn simply_supported_beam_governed_by_ltb() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    assert_eq!(c.status, CheckStatus::Pass, "{c:#?}");
    // MEd = wL²/8 = 25e3·64/8 = 200 000 N·m at midspan; VEd = 100 kN at the supports.
    let g = c.governing.as_ref().unwrap();
    assert_close(g.station, 4.0, 1e-9, "governing station");
    assert_close(g.forces[5].abs(), 200_000.0, 1e-6, "MEd");
    assert_eq!(g.check, "6.3.2 lateral-torsional buckling");
    // Classes: y bending class 1 (flange 5.95 ≤ 9ε, web 44 ≤ 72ε).
    assert_eq!(g.class, SectionClass::Class1);
    let member = c.member.as_ref().unwrap();
    // C1 from the parabola (quarter points 0.75, 1, 0.75):
    //   A1 = (1 + 5·0.5625 + 10·1 + 5·0.5625)/21 = 16.625/21 → C1 = 1.123903
    // Mcr(C1 = 1, L = 8 m): π²E·Iz/L² = 691 839 N;
    //   √(Iw/Iz + G·It/691 839) = √(0.047089 + 0.078239) = 0.354017 → 244 923 N·m
    // Mcr = 1.123903·244 923 = 275 270 N·m; λ̄LT = √(640 338/275 270) = 1.525196
    // General case, curve b: Φ = 0.5[1 + 0.34·1.325196 + 2.326221] = 1.888394
    //   χLT = 1/(Φ + √(Φ² − λ̄²)) = 0.333127; Mb,Rd = 0.333127·640 338 = 213 314 N·m
    // Ratio = 200 000/213 314 = 0.937586
    assert_close(member.ltb.c1, 1.123_903, 1e-6, "C1");
    assert_close(member.ltb.mcr, 275_269.6, 1e-5, "Mcr");
    assert_close(member.ltb.chi_lt, 0.333_127, 1e-5, "χLT");
    assert_close(member.ltb.mb_rd, 213_313.7, 1e-5, "Mb,Rd");
    assert_close(c.ratio, 0.937_586, 1e-5, "governing ratio");
    // Section: 200 000/640 338 = 0.312335; shear 100 000/845 047 = 0.118337.
    assert_close(c.max_section_ratio, 0.312_335, 1e-5, "section ratio");
    assert_close(c.max_shear_2, 0.118_337, 1e-5, "shear ratio");
    assert!(member.interaction.is_none(), "no compression → no Annex B");

    // Rolled-section method (curve c, λ̄LT,0 = 0.4, β = 0.75), kc = 1/√C1 = 0.943269:
    //   Φ = 0.5[1 + 0.49·1.125196 + 0.75·2.326221] = 1.648006 → χLT = 0.379718
    //   f = 1 − 0.5·0.056731·[1 − 2·0.725196²] > 1 → f = 1
    //   Mb,Rd = 0.379718·640 338 = 243 148 N·m → ratio 0.822543
    let rolled = Ec3Params {
        ltb_method: LtbMethod::RolledSections,
        ..Default::default()
    };
    let c = en1993::check_frame(&m, frame, &results, &[source], &rolled);
    assert_close(c.member.as_ref().unwrap().ltb.f, 1.0, 1e-12, "f");
    assert_close(c.ratio, 0.822_543, 1e-5, "rolled-method ratio");
}

#[test]
fn pinned_column_governed_by_minor_axis_buckling() {
    // Vertical 4 m column 300 × 150 × 10 × 9 mm in S235, pinned at both ends
    // (torsion restrained at the base), 500 kN axial load at the top.
    let mut m = Model::new("column");
    let steel = m.materials.insert(eurocode_steel(235.0, 360.0));
    let sec = m.sections.insert(FrameSection::new(
        "COL",
        steel,
        SectionShape::ISection {
            depth: 0.30,
            flange_width: 0.15,
            flange_thickness: 0.010,
            web_thickness: 0.009,
            root_radius: 0.0,
        },
    ));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 4.0]);
    m.joints[base].restraint = [true, true, true, false, false, true];
    m.joints[top].restraint = [true, true, false, false, false, false];
    assert_eq!(restraint::PINNED[..3], [true; 3]);
    let frame = m.add_frame(base, top, sec);
    let (pattern, case) = m.add_pattern_with_case("AXIAL", PatternType::Dead, 0.0);
    m.add_joint_load(pattern, top, [0.0, 0.0, -500.0e3, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let source = ResultSource::Case(case);
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    assert_eq!(c.status, CheckStatus::Pass, "{c:#?}");
    let g = c.governing.as_ref().unwrap();
    assert_close(g.forces[0], -500.0e3, 1e-6, "P (compression negative)");
    // Pure compression: web 31.1 ≤ 33ε → class 1. A·fy = 5.52e-3·235e6 = 1 297 200 N.
    // Ncr,z = π²·210e9·5.64201e-6/4² = 730 858 N → λ̄z = √(1 297 200/730 858) = 1.332254
    // Curve b: Φ = 0.5[1 + 0.34·1.132254 + 1.774900] = 1.579933 → χz = 0.411655
    // (y-y: λ̄y = 0.354769, χy = 0.964328; torsional: λ̄T = 0.829013, χT = 0.706388)
    // Nb,Rd = 0.411655·1 297 200 = 533 998 N → ratio 500 000/533 998 = 0.936332
    assert_eq!(g.check, "6.3.1 flexural buckling z-z");
    let b = &c.member.as_ref().unwrap().buckling;
    assert_close(b.chi_z, 0.411_655, 1e-5, "χz");
    assert_close(b.nb_rd, 533_998.4, 1e-5, "Nb,Rd");
    assert_close(c.ratio, 0.936_332, 1e-5, "governing ratio");
    // Cross-section: 500 000/1 297 200 = 0.385446.
    assert_close(c.max_section_ratio, 0.385_446, 1e-5, "section ratio");

    // A 10 % heavier load at the same length fails: 550/534.0 = 1.029966.
    m.joint_loads.clear();
    m.add_joint_load(pattern, top, [0.0, 0.0, -550.0e3, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    assert_eq!(c.status, CheckStatus::Overstressed);
    assert_close(c.ratio, 1.029_966, 1e-5, "overstressed ratio");
}

#[test]
fn unsupported_cases_are_reported_not_passed() {
    let (mut m, source) = simple_beam();
    let steel = m.materials.find("S355").unwrap();
    let angle = m.sections.insert(FrameSection::new(
        "L100",
        steel,
        SectionShape::Angle {
            depth: 0.1,
            width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            root_radius: 0.0,
        },
    ));
    // Slender web needing a shear buckling check: hw/tw = 592/4 = 148 > 72ε = 58.6.
    let tube = m.sections.insert(FrameSection::new(
        "RHS600",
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
    let a = m.add_frame(j0, j1, angle);
    let t = m.add_frame(j0, j1, tube);
    let results = keystone_solver::analyze(&simple_beam().0).unwrap();
    let checks = en1993::check_model(&m, &results, &[source], &en1993::Ec3DesignSettings::default());
    let by = |id| checks.iter().find(|c| c.frame == id).unwrap();
    // Angles are supported since the angle/tee/double-angle checks; this frame
    // has no results in the analysed model.
    assert_eq!(by(a).status, CheckStatus::NoResults);
    match &by(t).status {
        CheckStatus::NotSupported(r) => assert!(r.contains("shear buckling"), "{r}"),
        s => panic!("tube: {s:?}"),
    }

    // A class 4 channel in compression is not supported (no effective centroid shift).
    let mut m = Model::new("channel strut");
    let st = m.materials.insert(eurocode_steel(355.0, 490.0));
    let ch = m.sections.insert(FrameSection::new(
        "C",
        st,
        SectionShape::Channel {
            depth: 0.3,
            flange_width: 0.09,
            flange_thickness: 0.012,
            web_thickness: 0.006, // web c/t = 276/6 = 46 > 42ε
            root_radius: 0.0,
        },
    ));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 3.0]);
    m.joints[base].restraint = [true, true, true, false, false, true];
    m.joints[top].restraint = [true, true, false, false, false, false];
    let f = m.add_frame(base, top, ch);
    let (pat, case) = m.add_pattern_with_case("N", PatternType::Dead, 0.0);
    m.add_joint_load(pat, top, [0.0, 0.0, -100.0e3, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let c = en1993::check_frame(
        &m,
        f,
        &results,
        &[ResultSource::Case(case)],
        &Ec3Params::default(),
    );
    match &c.status {
        CheckStatus::NotSupported(r) => assert!(r.contains("channel"), "{r}"),
        s => panic!("class 4 channel: {s:?}"),
    }
    assert_eq!(c.ratio, 0.0);
}

#[test]
fn design_code_selector_and_backward_compatible_settings() {
    // Settings saved before the design-code selector existed still load, as AISC.
    let old = r#"{"defaults":{"k33":2.0},"overrides":{}}"#;
    let s: SteelDesignSettings = serde_json::from_str(old).unwrap();
    assert_eq!(s.code, DesignCode::Aisc360_16);
    assert_eq!(s.defaults.k33, 2.0);
    assert_eq!(s.ec3, en1993::Ec3DesignSettings::default());

    // Round trip with EN 1993-1-1 selected and an NDP changed.
    let mut s = SteelDesignSettings {
        code: DesignCode::En1993_1_1,
        ..Default::default()
    };
    s.ec3.defaults.gamma_m1 = 1.1;
    let json = serde_json::to_string(&s).unwrap();
    let back: SteelDesignSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    // Partial EC3 parameters take the recommended NDP values.
    let p: Ec3Params = serde_json::from_str(r#"{"gamma_m1": 1.1}"#).unwrap();
    assert_eq!((p.gamma_m0, p.gamma_m1, p.gamma_m2), (1.0, 1.1, 1.25));
    assert_eq!((p.lambda_lt_0, p.beta_lt), (0.4, 0.75));

    // Dispatch on the selected code.
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    match check_steel_model(&m, &results, &[source], &back) {
        SteelCheckResults::En1993_1_1(c) => {
            // γM1 = 1.1 → Mb,Rd = 213 314/1.1 → ratio 0.937586·1.1 = 1.031345
            assert_close(c[0].ratio, 1.031_345, 1e-5, "ratio with γM1 = 1.1");
        }
        other => panic!("expected EC3 results, got {:?}", other.code()),
    }
    let aisc = check_steel_model(&m, &results, &[source], &SteelDesignSettings::default());
    assert_eq!(aisc.code(), DesignCode::Aisc360_16);
    assert_eq!(aisc.len(), 1);
}

#[test]
fn beam_column_uses_annex_b_through_the_driver() {
    // Horizontal 4 m pinned member, section 300 × 150 × 10 × 9 S235, 10 kN/m
    // gravity load plus 300 kN compression at the roller end.
    let mut m = templates::continuous_beam(&[4.0]);
    let steel = m.materials.find("STEEL").unwrap();
    m.materials[steel] = eurocode_steel(235.0, 360.0);
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape = SectionShape::ISection {
        depth: 0.30,
        flange_width: 0.15,
        flange_thickness: 0.010,
        web_thickness: 0.009,
        root_radius: 0.0,
    };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(
        dead,
        frame,
        FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3),
    );
    let j = m.frames[frame].joint_j;
    m.add_joint_load(dead, j, [-300.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.output_stations = 17;
    let source = ResultSource::Case(m.cases.find("DEAD").unwrap());
    let results = keystone_solver::analyze(&m).unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    assert_eq!(c.status, CheckStatus::Pass, "{c:#?}");
    let member = c.member.as_ref().unwrap();
    // NEd = 300 kN, My,Ed = 10e3·16/8 = 20 kN·m at midspan, Mz,Ed = 0.
    assert_close(member.n_ed, 300.0e3, 1e-6, "NEd");
    assert_close(member.my_ed, 20.0e3, 1e-6, "My,Ed");
    let bc = member.interaction.as_ref().unwrap();
    // Simply supported span under uniform load: Cmy = CmLT = 0.95 (Table B.3, αh = 0).
    assert_close(bc.cmy, 0.95, 1e-9, "Cmy");
    assert_close(bc.cmlt, 0.95, 1e-9, "CmLT");
    // χy = 0.964328, χz = 0.411655 (as for the 4 m column);
    // LTB: C1 = 1.123903 → Mcr = 164 003 N·m, λ̄LT = √(143 679/164 003) = 0.935988,
    //   curve a → χLT = 0.709848.
    assert_close(member.ltb.mcr, 164_003.4, 1e-5, "Mcr");
    assert_close(bc.chi_lt, 0.709_848, 1e-5, "χLT");
    // ny = 0.239822, nz = 0.561799;
    // kyy = 0.95·min(1 + 0.154769·0.239822, 1.191858) = 0.95·1.037117 = 0.985261
    // kzy (Table B.2) = max(1 − 0.1·1.332254·0.561799/0.7, 1 − 0.1·0.561799/0.7)
    //     = max(0.893078, 0.919743) = 0.919743
    // My term = 20e3/(0.709848·143 679) = 0.196097
    // (6.61) = 0.239822 + 0.985261·0.196097 = 0.433029
    // (6.62) = 0.561799 + 0.919743·0.196097 = 0.742158 → governs
    assert_eq!(bc.table, "B.2");
    assert_close(bc.kyy, 0.985_261, 1e-5, "kyy");
    assert_close(bc.kzy, 0.919_743, 1e-5, "kzy");
    assert_close(bc.eq_6_61, 0.433_029, 1e-5, "(6.61)");
    assert_close(bc.eq_6_62, 0.742_158, 1e-5, "(6.62)");
    assert_close(c.ratio, 0.742_158, 1e-5, "governing ratio");
    assert_eq!(
        c.governing.as_ref().unwrap().check,
        "6.3.3 (6.62), Table B.2"
    );
    // Cross-section at midspan: n = 300/1297.2 = 0.231267 < 0.25 but NEd > 0.5·hw·tw·fy
    // = 296.1 kN, so MN,y = 143 679·(1 − 0.231267)/(1 − 0.5·0.456522) = 143 119 N·m and
    // the ratio is max(0.139744, n = 0.231267) = 0.231267 (6.2.9.1).
    assert_close(c.max_section_ratio, 0.231_267, 1e-5, "section ratio");
}
