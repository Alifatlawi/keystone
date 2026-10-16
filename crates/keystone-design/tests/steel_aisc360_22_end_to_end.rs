//! AISC 360-22 end to end: the verification building designed to AISC
//! 360-16 and to AISC 360-22, and small models whose members use the clauses
//! that changed.

use keystone_core::{
    DirectAnalysis, FrameId, FrameLoadKind, FrameSection, LoadCaseKind, LoadDirection, Material, Model, PDeltaOptions,
    PatternFactor, PatternType, ResultSource, SectionShape, TauB, templates,
};
use keystone_design::common::trace::TraceStep;
use keystone_design::steel::aisc360_22;
use keystone_design::*;

fn building() -> Model {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    serde_json::from_value(doc["model"].clone()).unwrap()
}

fn settings(edition: CodeEdition) -> DesignSettings {
    let mut s = DesignSettings::default();
    s.set_standard(DesignStandard::of(edition)).unwrap();
    s
}

fn checks(r: &SteelCheckResults) -> &[MemberCheck] {
    match r {
        SteelCheckResults::Aisc360_16(v) => v,
        other => panic!("not AISC 360: {:?}", other.code()),
    }
}

#[test]
fn building_designed_to_360_22_matches_360_16() {
    // The building has compact rolled I-shapes (COL 300×300×19×11, BEAM
    // 400×180×13.5×8.6) and round HSS braces (114×6): none of the clauses
    // that changed from 360-16 to 360-22 applies to them (no slender minor-axis
    // flanges, no rectangular HSS, no bars, no bracing offset), so every ratio
    // is the same; only the clause references and the stress name Fn change.
    let m = building();
    let results = keystone_solver::analyze(&m).unwrap();
    let sources = DesignSettings::automatic_sources(&m);
    let s16 = settings(CodeEdition::AISC_360_16);
    let s22 = settings(CodeEdition::AISC_360_22);
    assert_eq!(s16.steel.standard, None, "the legacy edition is not stored");
    assert_eq!(s22.steel_label(), "AISC 360-22 LRFD");
    let r16 = check_steel_model(&m, &results, &sources, &s16.steel);
    let r22 = check_steel_model(&m, &results, &sources, &s22.steel);
    let (c16, c22) = (checks(&r16), checks(&r22));
    assert_eq!(c16.len(), c22.len());
    assert!(c16.len() > 100);
    let mut checked = 0;
    for (a, b) in c16.iter().zip(c22) {
        assert_eq!(a.frame, b.frame);
        assert_eq!(a.status, b.status, "{}", a.frame_name);
        assert_eq!(a.ratio, b.ratio, "frame {}", a.frame_name);
        assert_eq!(a.capacity, b.capacity, "frame {}", a.frame_name);
        assert_eq!(a.governing, b.governing, "frame {}", a.frame_name);
        if let (Some(t16), Some(t22)) = (&a.trace, &b.trace) {
            checked += 1;
            assert_eq!(t16.edition, Some(CodeEdition::AISC_360_16));
            assert_eq!(t22.edition, Some(CodeEdition::AISC_360_22));
            assert!(t22.title.starts_with("AISC 360-22 LRFD"), "{}", t22.title);
            assert!(t22.clause_refs().all(|r| r.to_string().starts_with("AISC 360-22")));
            // The same numbers step by step, only the chapter E stress is Fn.
            let values = |t: &keystone_design::common::trace::CheckTrace| -> Vec<f64> {
                t.steps().filter_map(|s| match s { TraceStep::Value { value, .. } => Some(*value), _ => None }).collect()
            };
            assert_eq!(values(t16), values(t22), "frame {}", a.frame_name);
        }
    }
    assert!(checked > 100);
    // The design table stamps the edition.
    assert_eq!(s22.code_profile().lines()[0], "Steel design: AISC 360-22 LRFD");
    assert!(s22.code_profile().warnings().iter().all(|w| w.edition != CodeEdition::AISC_360_22));
}

/// Simply supported 8 m beam carrying a factored 25 kN/m with `shape`.
fn beam(shape: SectionShape) -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let b = m.sections.find("BEAM").unwrap();
    m.sections[b].shape = shape;
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(dead, frame, FrameLoadKind::uniform(LoadDirection::Gravity, 25.0e3));
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

#[test]
fn changed_clauses_change_the_ratio_end_to_end() {
    // Rectangular HSS 400 × 200 × 6 mm beam (noncompact flanges, F7-2):
    // Mu = 25e3·8²/8 = 200 000 N·m. LTB does not reduce a tube this short
    // compared with Lr, so flange local buckling governs:
    // 360-22: φMn = 0.9·290 218 = 261 196 N·m → ratio 0.765709
    // 360-16: φMn = 0.9·290 322 = 261 289 N·m → ratio 0.765436 (+0.036 % in 360-22)
    let (m, src) = beam(SectionShape::Tube { depth: 0.4, width: 0.2, flange_thickness: 0.006, web_thickness: 0.006, corner_radius: 0.0 });
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = SteelDesignParams::default();
    let c16 = check_frame(&m, frame, &results, &[src], &params);
    let c22 = aisc360_22::check_frame(&m, frame, &results, &[src], &params);
    let f22 = &c22.capacity.as_ref().unwrap().flexure_33;
    assert_eq!(f22.equation, "F7-2 flange local buckling");
    assert!((c22.ratio - 200_000.0 / (0.9 * 290_218.18)).abs() < 1e-6, "{}", c22.ratio);
    assert!((c16.ratio - 200_000.0 / (0.9 * 290_321.65)).abs() < 1e-6, "{}", c16.ratio);
    assert!(c22.ratio > c16.ratio);

    // A 900 × 200 × 6 mm tube has a slender web: 360-16 is not supported in
    // Keystone, 360-22 checks it by F7.3(c).
    let (m, src) = beam(SectionShape::Tube { depth: 0.9, width: 0.2, flange_thickness: 0.006, web_thickness: 0.006, corner_radius: 0.0 });
    let results = keystone_solver::analyze(&m).unwrap();
    let c16 = check_frame(&m, frame, &results, &[src], &params);
    let c22 = aisc360_22::check_frame(&m, frame, &results, &[src], &params);
    assert!(matches!(c16.status, CheckStatus::NotSupported(_)), "{:?}", c16.status);
    assert_eq!(c22.status, CheckStatus::Pass);
    assert_eq!(c22.capacity.as_ref().unwrap().flexure_33.equation, "F7-7 web local buckling");
    // 200 000/(0.9·883 665) = 0.251479
    assert!((c22.ratio - 200_000.0 / (0.9 * 883_664.76)).abs() < 1e-6, "{}", c22.ratio);
}

/// A 4 m column of the 450 beam section, fixed at the base and held
/// laterally at the top, under 400 kN, optionally with the direct analysis
/// method (iterated τb).
fn column(dam: bool) -> (Model, FrameId, Vec<ResultSource>) {
    let mut m = Model::new("column");
    let steel = m.materials.insert(Material::steel("S345", 345.0e6, 450.0e6));
    let sec = m.sections.insert(FrameSection::new(
        "W450",
        steel,
        SectionShape::ISection { depth: 0.45, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 },
    ));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 4.0]);
    m.joints[a].restraint = [true; 6];
    m.joints[b].restraint = [true, true, false, false, false, false];
    let col = m.add_frame(a, b, sec);
    let (gravity, case) = m.add_pattern_with_case("GRAV", PatternType::Dead, 0.0);
    m.add_joint_load(gravity, b, [0.0, 0.0, -400.0e3, 0.0, 0.0, 0.0]);
    if dam {
        m.options.p_delta = Some(PDeltaOptions {
            loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }],
            direct_analysis: Some(DirectAnalysis { tau_b: TauB::Iterate, asd: false }),
            ..Default::default()
        });
        if let LoadCaseKind::LinearStatic { use_pdelta, .. } = &mut m.cases[case].kind {
            *use_pdelta = true;
        }
    }
    (m, col, vec![ResultSource::Case(case)])
}

#[test]
fn bracing_offset_and_direct_analysis_notes() {
    // Girts on one flange (ya = 0.225 m) every 1 m (Lc22 = 1 m), twist
    // restrained at the ends only (Lcz = 4 m).
    let (m, frame, sources) = column(false);
    let results = keystone_solver::analyze(&m).unwrap();
    let mut params = SteelDesignParams { unbraced_length_ratio_minor: 0.25, ..Default::default() };
    let plain16 = check_frame(&m, frame, &results, &sources, &params);
    let plain22 = aisc360_22::check_frame(&m, frame, &results, &sources, &params);
    assert_eq!(plain16.ratio, plain22.ratio);
    params.bracing_offset_minor = 0.225;
    let off16 = check_frame(&m, frame, &results, &sources, &params);
    let off22 = aisc360_22::check_frame(&m, frame, &results, &sources, &params);
    // 360-16 has no E4(d): the offset changes nothing (and says so in the trace).
    assert_eq!(off16.ratio, plain16.ratio);
    let notes16: Vec<String> = off16.trace.as_ref().unwrap().steps().filter_map(|s| match s { TraceStep::Note(n) => Some(n.clone()), _ => None }).collect();
    assert!(notes16.iter().any(|n| n.contains("AISC 360-16 has no provision")), "{notes16:?}");
    // 360-22: twisting about the girts lowers the compressive strength.
    let p0 = plain22.capacity.as_ref().unwrap().compression.available;
    let p1 = off22.capacity.as_ref().unwrap().compression.available;
    assert!(p1 < p0, "{p1} < {p0}");
    assert!(off22.capacity.as_ref().unwrap().compression.equation.starts_with("E4(d)"));
    // Offsets on both axes: E4(f), by analysis only.
    params.bracing_offset_major = 0.1;
    assert!(matches!(aisc360_22::check_frame(&m, frame, &results, &sources, &params).status, CheckStatus::NotSupported(ref r) if r.contains("E4(f)")));

    // Direct analysis with iterated τb: both editions note Pns = Fy·Ae of
    // the slender-web section (C2.3), the value the analysis takes.
    let (m, frame, sources) = column(true);
    let results = keystone_solver::analyze(&m).unwrap();
    let params = SteelDesignParams::default();
    let c16 = check_frame(&m, frame, &results, &sources, &params);
    let c22 = aisc360_22::check_frame(&m, frame, &results, &sources, &params);
    for c in [&c16, &c22] {
        let note = c.notes.iter().find(|n| n.starts_with("C2.3")).expect("C2.3 note");
        assert!(note.contains("3390.0 kN") && note.contains("3578.0 kN"), "{note}");
    }
}

/// C2.3 in the analysis: a 4 m cantilever of the slender-web 450 section
/// (10 pieces) under Pr = 2500 kN and H = 10 kN at the top, direct analysis
/// with iterated τb. Pns = Fy·Ae = 3389.959 kN (Ae of E7 at Fn = Fy) instead
/// of Fy·Ag = 3577.995 kN:
///   αPr/Pns = 2500/3389.959 = 0.737472 → τb = 4·0.737472·0.262528 = 0.774428
///   (with Fy·Ag: 0.698715 → τb = 0.842049).
/// Drift Δ = H/(P·k)·(tan kh − kh), k = √(P/EI*), EI* = 0.8·τb·E·I33
/// (shear deformation made negligible by the shear area modifiers).
#[test]
fn direct_analysis_takes_pns_of_the_effective_area() {
    let mut m = Model::new("slender column");
    m.options.active_dofs = keystone_core::AnalysisOptions::PLANE_FRAME_XZ;
    let steel = m.materials.insert(Material::steel("S345", 345.0e6, 450.0e6));
    let shape = SectionShape::ISection { depth: 0.45, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 };
    let sec = m.sections.insert(FrameSection::new("W450", steel, shape.clone()));
    // Shear deformation out of the way of the hand formula (flexure only).
    m.sections[sec].modifiers.as2 = 1e6;
    m.sections[sec].modifiers.as3 = 1e6;
    let n = 10;
    let joints: Vec<_> = (0..=n).map(|k| m.add_joint([0.0, 0.0, 4.0 * k as f64 / n as f64])).collect();
    m.joints[joints[0]].restraint = [true; 6];
    for w in joints.windows(2) {
        m.add_frame(w[0], w[1], sec);
    }
    let top = joints[n];
    let gravity = m.add_pattern("GRAV", PatternType::Dead, 0.0);
    m.add_joint_load(gravity, top, [0.0, 0.0, -2.5e6, 0.0, 0.0, 0.0]);
    let (_, case) = m.add_pattern_with_case("LAT", PatternType::Wind, 0.0);
    let lateral = m.patterns.find("LAT").unwrap();
    m.add_joint_load(lateral, top, [1.0e4, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.p_delta = Some(PDeltaOptions {
        loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }],
        max_iterations: 50,
        tolerance: 1e-10,
        direct_analysis: Some(DirectAnalysis { tau_b: TauB::Iterate, asd: false }),
    });
    if let LoadCaseKind::LinearStatic { use_pdelta, .. } = &mut m.cases[case].kind {
        *use_pdelta = true;
    }
    // Every piece gets Pns = Fy·Ae, for either AISC 360 edition; EN 1993-1-1 none.
    let pns = keystone_design::steel::aisc360::check::direct_analysis_pns(&m);
    assert_eq!(pns.len(), n);
    assert!(pns.values().all(|&p| (p - 3_389_958.9).abs() < 1.0), "{pns:?}");
    for edition in [CodeEdition::AISC_360_16, CodeEdition::AISC_360_22] {
        assert_eq!(settings(edition).steel.analysis_inputs(&m).pns, pns);
    }
    let mut ec3 = DesignSettings::default();
    ec3.steel.code = DesignCode::En1993_1_1;
    assert!(ec3.steel.analysis_inputs(&m).pns.is_empty());
    // Nothing without an iterated τb.
    let mut one = m.clone();
    one.options.p_delta.as_mut().unwrap().direct_analysis = Some(DirectAnalysis { tau_b: TauB::One, asd: false });
    assert!(keystone_design::steel::aisc360::check::direct_analysis_pns(&one).is_empty());

    let drift = |r: &keystone_solver::AnalysisResults| match &r.cases[&case] {
        keystone_solver::CaseResult::Static(s) => s.displacements[&top][0],
        _ => unreachable!(),
    };
    let i33 = m.sections[sec].properties().i33;
    let hand = |tau: f64| {
        let k = (2.5e6 / (0.8 * tau * 2.0e11 * i33)).sqrt();
        1.0e4 / (2.5e6 * k) * ((k * 4.0).tan() - k * 4.0)
    };
    let tau = |pns: f64| {
        let r = 2.5e6 / pns;
        4.0 * r * (1.0 - r)
    };
    assert!((tau(3_389_958.9) - 0.774_428).abs() < 1e-6 && (tau(345e6 * shape.properties().area) - 0.842_049).abs() < 1e-6);
    let with_ae = drift(&keystone_solver::analyze_with(&m, &settings(CodeEdition::AISC_360_22).steel.analysis_inputs(&m)).unwrap());
    let with_ag = drift(&keystone_solver::analyze(&m).unwrap());
    assert!((with_ae / hand(tau(3_389_958.9)) - 1.0).abs() < 2e-4, "{with_ae} vs {}", hand(tau(3_389_958.9)));
    assert!((with_ag / hand(tau(345e6 * shape.properties().area)) - 1.0).abs() < 2e-4, "{with_ag}");
    assert!(with_ae > 1.05 * with_ag, "{with_ae} vs {with_ag}");
}
