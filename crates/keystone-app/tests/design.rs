//! Design workflow: steel and concrete frame design after the analysis,
//! ratio colours in the solid and wireframe views, preferences, per-member
//! overwrites, the check sheet and the design results table.
//!
//! The screenshot tests need a GPU adapter, so they are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test design -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::design::{self as design_ui, DesignKind, RowKind};
use keystone_app::state::{DisplayMode, ResultView, State};
use keystone_app::tables::schema::{ResultTable, TableId};
use keystone_core::*;
use keystone_loads::notional;
use keystone_design::concrete::aci318::{BeamBars, BeamMode};
use keystone_design::{CheckStatus, CodeEdition, CodeFamily, ConcreteCode, DesignStandard, SteelCodeChoice};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

fn harness(m: Model) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_step_dt(0.05)
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

/// Steel building: 3 x 2 bays, 3 storeys, light roof beams along X (some
/// overstressed), round HSS and angle braces (checked) and a brace with a
/// general section (not supported).
fn steel_building() -> Model {
    let mut m = templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let steel = m.materials.find("STEEL").unwrap();
    let light = m.sections.insert(FrameSection::new(
        "W-LIGHT",
        steel,
        SectionShape::ISection { depth: 0.25, flange_width: 0.125, flange_thickness: 0.009, web_thickness: 0.006, root_radius: 0.0 },
    ));
    let angle = m.sections.insert(FrameSection::new(
        "L-100",
        steel,
        SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.0 },
    ));
    let pipe = m.sections.find("PIPE").unwrap();
    let roof: Vec<FrameId> = m
        .frames
        .ids()
        .filter(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] > 10.0 && b[2] > 10.0 && (a[1] - b[1]).abs() < 1e-9
        })
        .collect();
    for f in roof {
        m.frames[f].section = light;
    }
    // Braces in the end bays of the Y = 0 elevation.
    m.add_frame_between([0.0, 0.0, 0.0], [6.0, 0.0, 3.5], pipe);
    m.add_frame_between([18.0, 0.0, 0.0], [12.0, 0.0, 3.5], pipe);
    m.add_frame_between([0.0, 10.0, 0.0], [6.0, 10.0, 3.5], angle);
    let general = m.sections.insert(FrameSection::new(
        "GEN-BRACE",
        steel,
        SectionShape::General(SectionProperties { area: 2.0e-3, i33: 2.0e-6, i22: 2.0e-6, torsion: 1.0e-8, ..Default::default() }),
    ));
    m.add_frame_between([18.0, 10.0, 0.0], [12.0, 10.0, 3.5], general);
    m
}

/// The slab building with concrete columns and beams.
fn concrete_building() -> Model {
    let mut m = templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let conc = m.materials.find("CONC").unwrap();
    for (name, shape) in [("COL", SectionShape::Rectangle { depth: 0.45, width: 0.45 }), ("BEAM", SectionShape::Rectangle { depth: 0.55, width: 0.3 })] {
        let id = m.sections.find(name).unwrap();
        m.sections[id].material = conc;
        m.sections[id].shape = shape;
    }
    m
}

/// Runs the analysis (synchronously) so the design can start at once.
fn analyse(state: &mut State) {
    let res = keystone_solver::analyze(&state.model).expect("analysis");
    state.results = Some(Arc::new(res));
    state.results_rev = keystone_app::state::next_revision();
    state.result_view = ResultView::None;
}

/// Starts a design and steps the app until it has finished.
fn design(h: &mut Harness<'_, KeystoneApp>, kind: DesignKind) {
    let ctx = h.ctx.clone();
    design_ui::start(h.state_mut().state_mut(), kind, &ctx);
    let t0 = Instant::now();
    while h.state().state().design.busy_with().is_some() || h.state().state().job.is_some() {
        assert!(t0.elapsed() < Duration::from_secs(120), "design did not finish");
        std::thread::sleep(Duration::from_millis(20));
        h.step();
    }
    h.run_steps(3);
    assert!(design_ui::valid_run(h.state().state(), kind).is_some(), "{kind:?} design results");
}

fn view_3d(s: &mut State) {
    s.camera.set_view(-58.0, 26.0);
    s.fit_requested = true;
}

/// The beam with the largest ratio that passes, and the column with the largest ratio.
fn governing(s: &State, kind: DesignKind) -> (FrameId, FrameId) {
    let run = design_ui::valid_run(s, kind).unwrap();
    let horizontal = |f: FrameId| {
        let (a, b) = s.model.frame_endpoints(f);
        (a[2] - b[2]).abs() < 1e-6
    };
    let vertical = |f: FrameId| {
        let (a, b) = s.model.frame_endpoints(f);
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    };
    let best = |pred: &dyn Fn(FrameId) -> bool| {
        run.rows
            .iter()
            .filter(|r| pred(r.frame) && r.is_checked())
            .max_by(|a, b| a.color_ratio.unwrap_or(0.0).total_cmp(&b.color_ratio.unwrap_or(0.0)))
            .map(|r| r.frame)
            .unwrap()
    };
    (best(&horizontal), best(&vertical))
}

// ---------------------------------------------------------------------------------------------
// Without a GPU
// ---------------------------------------------------------------------------------------------

#[test]
fn design_runs_in_the_background_and_follows_the_results() {
    let mut s = State::new(steel_building());
    assert!(!design_ui::display_active(&s));
    assert!(design_ui::valid_run(&s, DesignKind::Steel).is_none());
    // Starting without results runs the analysis first, then the design.
    let ctx = egui::Context::default();
    design_ui::start(&mut s, DesignKind::Steel, &ctx);
    assert_eq!(s.design.busy_with(), Some(DesignKind::Steel));
    let t0 = Instant::now();
    while s.design.busy_with().is_some() {
        assert!(t0.elapsed() < Duration::from_secs(120));
        std::thread::sleep(Duration::from_millis(10));
        s.poll_analysis();
        design_ui::update(&mut s, &ctx);
    }
    let run = design_ui::valid_run(&s, DesignKind::Steel).expect("steel run");
    assert_eq!(run.rows.len(), design_ui::member_count(&s.model, DesignKind::Steel));
    let unsupported: Vec<_> = run.rows.iter().filter(|r| matches!(r.status, CheckStatus::NotSupported(_))).collect();
    assert_eq!(unsupported.len(), 1, "the general-section brace is outside the AISC scope");
    let angle = s.model.sections.find("L-100").unwrap();
    let angle_row = run.rows.iter().find(|r| s.model.frames[r.frame].section == angle).unwrap();
    assert!(angle_row.ratio.is_some(), "angles are designed");
    assert!(unsupported[0].ratio.is_none() && unsupported[0].reason().is_some());
    assert!(run.rows.iter().any(|r| r.status == CheckStatus::Overstressed), "light roof beams are overstressed");
    assert!(run.rows.iter().filter(|r| r.status == CheckStatus::Pass).count() > 20);
    assert!(design_ui::display_active(&s), "ratios are shown when the design finishes");
    // Every steel frame gets a colour; the unsupported one is grey.
    let colors = design_ui::display::current_colors(&s).unwrap();
    assert_eq!(colors.frames.len(), run.rows.len());
    let [r, g, b, _] = colors.frames[&unsupported[0].frame].to_le_bytes();
    assert_eq!([r, g, b], design_ui::display::NOT_SUPPORTED);
    // The table lists every designed member.
    let (headers, rows) = design_ui::table::build(&s, &s.units());
    assert_eq!(headers[0], "Frame");
    assert_eq!(rows.len(), run.rows.len());
    // Other result views hide the ratios; an edit clears results and the design with them.
    s.result_view = ResultView::Deformed(ResultSource::Combo(s.model.combos.first_id().unwrap()));
    assert!(!design_ui::display_active(&s));
    s.result_view = ResultView::None;
    let f = s.model.frames.first_id().unwrap();
    s.edit("Moved", |m| m.frames[f].angle = 10.0);
    assert!(design_ui::valid_run(&s, DesignKind::Steel).is_none());
    assert!(!design_ui::display_active(&s) && !design_ui::table::available(&s));
}

#[test]
fn concrete_design_reports_required_steel_and_column_ratios() {
    let mut s = State::new(concrete_building());
    analyse(&mut s);
    let rev = s.results_rev;
    let res = s.results.clone().unwrap();
    let run = design_ui::run_design(DesignKind::Concrete, &s.model, &res, rev, &s.design.settings);
    let beams: Vec<_> = run.rows.iter().filter(|r| r.kind == RowKind::ConcreteBeam).collect();
    let columns: Vec<_> = run.rows.iter().filter(|r| r.kind == RowKind::ConcreteColumn).collect();
    assert!(!beams.is_empty() && !columns.is_empty());
    assert!(beams.iter().all(|b| b.as_top.is_some_and(|a| a > 0.0) && b.as_bottom.is_some_and(|a| a > 0.0) && b.ratio.is_none()));
    assert!(columns.iter().all(|c| c.ratio.is_some_and(|r| r > 0.0) && c.rho.is_some()));
    let label = design_ui::display::label_text(&s.units(), beams[0]).unwrap();
    assert!(label.starts_with("T ") && label.contains(" B "), "{label}");
    // A steel design of this model has nothing to check.
    assert_eq!(design_ui::member_count(&s.model, DesignKind::Steel), 0);
    let ctx = egui::Context::default();
    design_ui::start(&mut s, DesignKind::Steel, &ctx);
    assert!(s.design.busy_with().is_none() && s.status.contains("no steel frames"));
}

/// EN 1992-1-1 with B500 bars on the concrete building.
fn use_ec2(s: &mut State) {
    let d = &mut s.design.settings;
    d.concrete_code = ConcreteCode::En1992_1_1;
    d.concrete.defaults.fy = 500.0e6;
    d.concrete.defaults.fyt = 500.0e6;
}

/// Beams checked with 3Ø16 top and bottom and 2 legs Ø10 at 200 mm.
fn check_beams(s: &mut State) {
    let p = &mut s.design.settings.concrete.defaults;
    p.beam_mode = BeamMode::Check;
    p.beam_bars = BeamBars { top_count: 3, top_diameter: 0.016, bottom_count: 3, bottom_diameter: 0.016, stirrup_legs: 2, stirrup_spacing: 0.2 };
    // Bar centres 60 mm from the faces, given as axis distances (with the
    // default nominal cover of 40 mm, Ø16 bars would sit at 58 mm).
    p.nominal_cover = None;
}

#[test]
fn ec2_concrete_design_and_beam_utilisation() {
    let mut s = State::new(concrete_building());
    analyse(&mut s);
    use_ec2(&mut s);
    let res = s.results.clone().unwrap();
    let run = design_ui::run_design(DesignKind::Concrete, &s.model, &res, s.results_rev, &s.design.settings);
    assert_eq!(run.code, "EN 1992-1-1");
    let beams: Vec<_> = run.rows.iter().filter(|r| r.kind == RowKind::ConcreteBeam).collect();
    let columns: Vec<_> = run.rows.iter().filter(|r| r.kind == RowKind::ConcreteColumn).collect();
    assert!(!beams.is_empty() && !columns.is_empty());
    assert!(beams.iter().all(|b| b.as_top.is_some_and(|a| a > 0.0) && b.ratio.is_none() && b.color_ratio.is_some()));
    assert!(columns.iter().all(|c| c.ratio.is_some_and(|r| r > 0.0) && c.rho.is_some()));
    let (beam, column) = (beams[0].frame, columns[0].frame);
    s.design.concrete = Some(run);
    // Check sheets come from the EN 1992-1-1 engine.
    let (trace, detailed) = design_ui::sheet::record(&s, beam).expect("a calculation record");
    assert!(detailed && trace.title.starts_with("EN 1992-1-1"), "{}", trace.title);
    let lines = design_ui::sheet::lines(&trace, &s.units());
    assert!(lines.iter().any(|l| matches!(l, design_ui::sheet::Line::Title(_, c) if c.starts_with("EN 1992-1-1 6.2"))));
    assert!(design_ui::sheet::record(&s, column).is_some_and(|(t, _)| t.sections.iter().any(|x| x.heading.contains("radial"))));
    // The table lists the code with its edition and NDP set; the trace carries the edition.
    let (_, rows) = design_ui::table::build(&s, &s.units());
    assert!(rows.iter().all(|(_, cells)| cells.contains(&"EN 1992-1-1:2004 + NDPs: recommended".to_string())));
    assert_eq!(trace.edition, Some(keystone_design::CodeEdition::EN_1992_1_1_2004));

    // Beam check mode: ratios for beams, coloured by them, labelled with them.
    check_beams(&mut s);
    for code in [ConcreteCode::En1992_1_1, ConcreteCode::Aci318_19] {
        s.design.settings.concrete_code = code;
        let run = design_ui::run_design(DesignKind::Concrete, &s.model, &res, s.results_rev, &s.design.settings);
        let beams: Vec<_> = run.rows.iter().filter(|r| r.kind == RowKind::ConcreteBeam && r.is_checked()).collect();
        assert!(!beams.is_empty());
        for b in &beams {
            let r = b.ratio.expect("check mode gives a ratio");
            assert!(r > 0.0 && b.color_ratio == Some(r) && b.provided.is_some(), "{code:?}: {b:?}");
            assert_eq!(b.status == CheckStatus::Overstressed, r > 1.0, "{code:?}: {b:?}");
        }
        let label = design_ui::display::label_text(&s.units(), beams[0]).unwrap();
        assert!(!label.starts_with("T "), "check mode labels show the ratio: {label}");
    }
}

/// Selects AISC 360-22 for the steel design.
fn use_aisc_22(s: &mut State) {
    s.design.settings.set_standard(DesignStandard::of(CodeEdition::AISC_360_22)).unwrap();
}

#[test]
fn aisc_360_22_design_and_check_sheet_show_the_edition() {
    let mut s = State::new(steel_building());
    analyse(&mut s);
    // The edition selector lists both AISC 360 editions; 360-16 stays the default.
    assert_eq!(
        keystone_design::common::registry::editions_of(CodeFamily::Aisc360).collect::<Vec<_>>(),
        [CodeEdition::AISC_360_16, CodeEdition::AISC_360_22]
    );
    assert_eq!(s.design.settings.steel_standard().edition, CodeEdition::AISC_360_16);
    let res = s.results.clone().unwrap();
    let run16 = design_ui::run_design(DesignKind::Steel, &s.model, &res, s.results_rev, &s.design.settings);
    use_aisc_22(&mut s);
    let run = design_ui::run_design(DesignKind::Steel, &s.model, &res, s.results_rev, &s.design.settings);
    assert_eq!(run.code, "AISC 360-22 LRFD");
    assert_eq!(run.standard, "AISC 360-22 LRFD");
    // Same ratios as 360-16 for this building (compact I-shapes, round HSS, angles).
    let ratios = |r: &design_ui::DesignRun| r.rows.iter().map(|x| x.ratio).collect::<Vec<_>>();
    assert_eq!(ratios(&run), ratios(&run16));
    let (beam, _) = {
        s.design.steel = Some(run);
        governing(&s, DesignKind::Steel)
    };
    let (trace, detailed) = design_ui::sheet::record(&s, beam).expect("a calculation record");
    assert!(detailed && trace.title.starts_with("AISC 360-22 LRFD"), "{}", trace.title);
    assert_eq!(trace.edition, Some(CodeEdition::AISC_360_22));
    let lines = design_ui::sheet::lines(&trace, &s.units());
    // Clause tags are short on the sheet ("F2-1") and qualified by the edition on hover.
    assert!(lines.iter().any(|l| matches!(l, design_ui::sheet::Line::Title(_, c) if c.starts_with("F2"))));
    assert!(trace.clause_refs().all(|r| r.to_string().starts_with("AISC 360-22 ")));
    let (_, rows) = design_ui::table::build(&s, &s.units());
    assert!(rows.iter().all(|(_, cells)| cells.contains(&"AISC 360-22 LRFD".to_string())));
}

#[test]
fn check_sheet_lines_use_display_units() {
    let mut s = State::new(steel_building());
    analyse(&mut s);
    let res = s.results.clone().unwrap();
    let run = design_ui::run_design(DesignKind::Steel, &s.model, &res, s.results_rev, &s.design.settings);
    s.design.steel = Some(run);
    let (beam, _) = governing(&s, DesignKind::Steel);
    // The engine's detailed record, or a summary built from the check results.
    let (trace, _detailed) = design_ui::sheet::record(&s, beam).expect("a calculation record");
    let lines = design_ui::sheet::lines(&trace, &s.units());
    assert!(lines.iter().any(|l| matches!(l, design_ui::sheet::Line::Heading(_))));
    assert!(lines.iter().any(|l| matches!(l, design_ui::sheet::Line::Check { .. })));
    assert!(lines.iter().any(|l| matches!(l, design_ui::sheet::Line::Result(r) if r.contains("kN"))), "values in display units");
    let text = design_ui::sheet::plain_text(&trace.title, &[("Member".into(), "x".into())], &lines);
    assert!(text.starts_with(&trace.title) && text.lines().count() > 10);
    // Not supported members have no record but do not fail.
    let run = design_ui::valid_run(&s, DesignKind::Steel).unwrap();
    let general = run.rows.iter().find(|r| matches!(r.status, CheckStatus::NotSupported(_))).unwrap().frame;
    assert!(design_ui::sheet::record(&s, general).is_none());
    // The angle brace has a detailed record with the E5 and H2 steps.
    let angle = s.model.sections.find("L-100").unwrap();
    let brace = run.rows.iter().find(|r| s.model.frames[r.frame].section == angle).unwrap().frame;
    let (trace, detailed) = design_ui::sheet::record(&s, brace).expect("angle record");
    assert!(detailed);
    let text = design_ui::sheet::plain_text(&trace.title, &[], &design_ui::sheet::lines(&trace, &s.units()));
    assert!(text.contains("H2"), "{text}");
}

/// A truss-like frame with single-angle diagonals, a tee top chord and a
/// double-angle bottom chord, with the direct analysis method on.
fn angle_truss() -> Model {
    let mut m = Model::new("Angles and tees");
    let steel = m.materials.insert(Material::steel("S355", 355.0e6, 490.0e6));
    let sec = |m: &mut Model, name: &str, shape| m.sections.insert(FrameSection::new(name, steel, shape));
    let tee = sec(&mut m, "T-200", SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.010, root_radius: 0.0 });
    let l = sec(&mut m, "L-90", SectionShape::Angle { depth: 0.09, width: 0.09, flange_thickness: 0.008, web_thickness: 0.008, root_radius: 0.0 });
    let two_l = sec(
        &mut m,
        "2L-100",
        SectionShape::DoubleAngle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, separation: 0.01, root_radius: 0.0 },
    );
    let n = 6;
    let (span, h) = (3.0, 2.0);
    let bottom: Vec<JointId> = (0..=n).map(|k| m.add_joint([k as f64 * span, 0.0, 0.0])).collect();
    let top: Vec<JointId> = (0..=n).map(|k| m.add_joint([k as f64 * span, 0.0, h])).collect();
    for k in 0..n {
        m.add_frame(bottom[k], bottom[k + 1], two_l);
        m.add_frame(top[k], top[k + 1], tee);
        let (a, b) = if k < n / 2 { (bottom[k], top[k + 1]) } else { (top[k], bottom[k + 1]) };
        m.add_frame(a, b, l);
    }
    for k in 0..=n {
        m.add_frame(bottom[k], top[k], l);
    }
    m.joints[bottom[0]].restraint = [true, true, true, true, false, true];
    m.joints[bottom[n]].restraint = [false, true, true, true, false, true];
    let (dead, _) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    for &j in &top[1..n] {
        m.add_joint_load(dead, j, [0.0, 0.0, -40.0e3, 0.0, 0.0, 0.0]);
    }
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    m.options.p_delta = Some(PDeltaOptions {
        loads: vec![PatternFactor { pattern: dead, factor: 1.4 }],
        direct_analysis: Some(DirectAnalysis::default()),
        ..Default::default()
    });
    for (_, c) in m.cases.iter_mut() {
        if let LoadCaseKind::LinearStatic { use_pdelta, .. } = &mut c.kind {
            *use_pdelta = true;
        }
    }
    notional::add_notional_patterns(
        &mut m,
        &notional::NotionalSpec { gravity: vec![dead], directions: vec![NotionalDirection::X], ratio: 0.002 },
    );
    m.add_combo("1.4D", ComboType::LinearAdd, &[(ResultSource::Case(m.cases.find("DEAD").unwrap()), 1.4)]);
    m
}

#[test]
fn angles_tees_and_double_angles_get_ratios() {
    let mut s = State::new(angle_truss());
    analyse(&mut s);
    let res = s.results.clone().unwrap();
    let run = design_ui::run_design(DesignKind::Steel, &s.model, &res, s.results_rev, &s.design.settings);
    assert!(!run.rows.is_empty());
    for r in &run.rows {
        assert!(r.ratio.is_some(), "{:?}: {:?}", s.model.frames[r.frame].name, r.status);
    }
}

// ---------------------------------------------------------------------------------------------
// Screenshots
// ---------------------------------------------------------------------------------------------

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_steel_building_aisc() {
    let mut h = harness(steel_building());
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        s.display_mode = DisplayMode::Extruded;
    }
    // Start without results: the analysis runs first.
    design(&mut h, DesignKind::Steel);
    assert!(h.state().gpu_available(), "the solid view needs a GPU");
    assert!(design_ui::display_active(h.state().state()));
    shot(&mut h, "design_01_steel_aisc_solid");
    h.state_mut().state_mut().display_mode = DisplayMode::Wireframe;
    shot(&mut h, "design_02_steel_aisc_wire");
    // Navigator results tab with the design entry.
    h.get_by_label("Results tab").click();
    h.run_steps(3);
    h.get_by_label("Design ratios");
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    shot(&mut h, "design_03_steel_navigator");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_ec3_preferences_and_check() {
    let mut h = harness(steel_building());
    {
        let s = h.state_mut().state_mut();
        s.design.settings.set_steel_choice(SteelCodeChoice::En1993);
        s.design.settings.steel.ec3.defaults.gamma_m1 = 1.1;
        design_ui::windows::open_preferences(s, DesignKind::Steel);
        view_3d(s);
    }
    h.run_steps(3);
    h.get_by_label("γM1");
    shot(&mut h, "design_04_ec3_preferences");
    h.state_mut().state_mut().design_ui.prefs = None;
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    let s = h.state().state();
    let run = design_ui::valid_run(s, DesignKind::Steel).unwrap();
    assert_eq!(run.code, "EN 1993-1-1");
    assert_eq!(run.standard, "EN 1993-1-1:2005 + NDPs: recommended (modified)", "γM1 = 1.1 differs from the recommended set");
    assert!(run.rows.iter().filter(|r| r.is_checked()).count() > 20);
    shot(&mut h, "design_05_ec3_ratios");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_overwrites_in_properties_panel() {
    let mut h = harness(steel_building());
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    let (beam, _) = governing(h.state().state(), DesignKind::Steel);
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        s.selection.frames.insert(beam);
    }
    h.run_steps(3);
    h.get_by_label("K33").focus();
    h.run_steps(2);
    h.get_by_label("K33").type_text("1.5");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    h.get_by_label("Lb / L (LTB)").focus();
    h.run_steps(2);
    h.get_by_label("Lb / L (LTB)").type_text("0.5");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    {
        let s = h.state().state();
        let p = s.design.settings.steel.overrides.get(&beam).expect("overwrite stored");
        assert_eq!((p.k33, p.unbraced_length_ratio_ltb), (1.5, 0.5));
        assert_eq!(s.design.settings.steel.overrides.len(), 1, "only the selected frame");
        assert!(s.dirty, "overwrites are saved with the model");
    }
    shot(&mut h, "design_06_overwrites_properties");
    // A second selected frame shows the differing values as "varies".
    let other = h.state().state().model.frames.ids().find(|&f| f != beam && !h.state().state().design.settings.steel.overrides.contains_key(&f)).unwrap();
    h.state_mut().state_mut().selection.frames.insert(other);
    shot(&mut h, "design_07_overwrites_varies");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_check_sheets() {
    let mut h = harness(steel_building());
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    let (beam, column) = governing(h.state().state(), DesignKind::Steel);
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        s.selection.frames.insert(beam);
        design_ui::sheet::open(s, beam);
    }
    h.run_steps(4);
    h.get_by_label("Copy as text");
    shot(&mut h, "design_08_check_sheet_beam");
    {
        let s = h.state_mut().state_mut();
        s.selection.frames = [column].into();
        design_ui::sheet::open(s, column);
    }
    shot(&mut h, "design_09_check_sheet_column");
    // Another combination re-traces the member.
    {
        let s = h.state_mut().state_mut();
        let first = s.model.combos.first_id().unwrap();
        s.design_ui.sheet.source = Some(ResultSource::Combo(first));
    }
    shot(&mut h, "design_10_check_sheet_other_combo");
    // The information window's design tab.
    {
        let s = h.state_mut().state_mut();
        s.design_ui.sheet.frame = None;
    }
    h.run_steps(2);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_aisc360_22_preferences_and_check_sheet() {
    let mut h = harness(steel_building());
    {
        let s = h.state_mut().state_mut();
        use_aisc_22(s);
        design_ui::windows::open_preferences(s, DesignKind::Steel);
        view_3d(s);
    }
    h.run_steps(3);
    // The 360-22 bracing offsets of E4(d)/(e) are offered with the edition.
    h.get_by_label("Bracing offset ya (m)");
    shot(&mut h, "design_37_aisc22_preferences");
    h.state_mut().state_mut().design_ui.prefs = None;
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    assert_eq!(design_ui::valid_run(h.state().state(), DesignKind::Steel).unwrap().standard, "AISC 360-22 LRFD");
    let (beam, _) = governing(h.state().state(), DesignKind::Steel);
    {
        let s = h.state_mut().state_mut();
        s.selection.frames.insert(beam);
        design_ui::sheet::open(s, beam);
    }
    h.run_steps(4);
    h.get_by_label("Copy as text");
    shot(&mut h, "design_38_aisc22_check_sheet_beam");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_angle_tee_sheets_and_direct_analysis() {
    let mut h = harness(angle_truss());
    {
        let s = h.state_mut().state_mut();
        s.camera.set_view(0.0, 0.0);
        s.fit_requested = true;
        s.display_mode = DisplayMode::Extruded;
    }
    design(&mut h, DesignKind::Steel);
    shot(&mut h, "design_20_angles_tees_ratios");
    let pick = |s: &State, section: &str| {
        let id = s.model.sections.find(section).unwrap();
        let run = design_ui::valid_run(s, DesignKind::Steel).unwrap();
        run.rows
            .iter()
            .filter(|r| s.model.frames[r.frame].section == id)
            .max_by(|a, b| a.color_ratio.unwrap_or(0.0).total_cmp(&b.color_ratio.unwrap_or(0.0)))
            .map(|r| r.frame)
            .unwrap()
    };
    for (section, name) in [("L-90", "design_21_check_sheet_angle"), ("T-200", "design_22_check_sheet_tee"), ("2L-100", "design_23_check_sheet_double_angle")] {
        {
            let s = h.state_mut().state_mut();
            let f = pick(s, section);
            s.selection.frames = [f].into();
            design_ui::sheet::open(s, f);
        }
        h.run_steps(4);
        shot(&mut h, name);
    }
    {
        let s = h.state_mut().state_mut();
        s.design_ui.sheet.frame = None;
    }
    h.run_steps(2);
    h.get_all_by_label("Analyze").next().expect("Analyze menu").click();
    h.run_steps(2);
    h.get_by_label("Analysis options…").click();
    h.run_steps(3);
    shot(&mut h, "design_24_direct_analysis_options");
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Notional loads…").click();
    h.run_steps(3);
    h.get_by_label("Preview totals").click();
    h.run_steps(3);
    shot(&mut h, "design_25_notional_loads");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_concrete_slab_building() {
    let mut h = harness(concrete_building());
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        s.display_mode = DisplayMode::Extruded;
    }
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Concrete);
    shot(&mut h, "design_11_concrete_solid");
    h.state_mut().state_mut().display_mode = DisplayMode::Wireframe;
    shot(&mut h, "design_12_concrete_wire");
    let (beam, column) = governing(h.state().state(), DesignKind::Concrete);
    {
        let s = h.state_mut().state_mut();
        s.selection.frames.insert(beam);
        design_ui::sheet::open(s, beam);
    }
    shot(&mut h, "design_13_concrete_sheet_beam");
    {
        let s = h.state_mut().state_mut();
        s.selection.frames = [column].into();
        design_ui::sheet::open(s, column);
    }
    shot(&mut h, "design_14_concrete_sheet_column");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_ec2_concrete_preferences_colours_and_sheets() {
    let mut h = harness(concrete_building());
    {
        let s = h.state_mut().state_mut();
        use_ec2(s);
        s.design.settings.concrete.ec2.alpha_cc = 0.85;
        design_ui::windows::open_preferences(s, DesignKind::Concrete);
        view_3d(s);
        s.display_mode = DisplayMode::Extruded;
    }
    h.run_steps(3);
    h.get_by_label("γc");
    shot(&mut h, "design_18_ec2_preferences");
    h.state_mut().state_mut().design_ui.prefs = None;
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Concrete);
    assert_eq!(design_ui::valid_run(h.state().state(), DesignKind::Concrete).unwrap().code, "EN 1992-1-1");
    assert_eq!(design_ui::valid_run(h.state().state(), DesignKind::Concrete).unwrap().standard, "EN 1992-1-1:2004 + NDPs: recommended (modified)");
    shot(&mut h, "design_19_ec2_solid");
    let (beam, column) = governing(h.state().state(), DesignKind::Concrete);
    {
        let s = h.state_mut().state_mut();
        s.selection.frames.insert(beam);
        design_ui::sheet::open(s, beam);
    }
    shot(&mut h, "design_20_ec2_sheet_beam");
    {
        let s = h.state_mut().state_mut();
        s.selection.frames = [column].into();
        design_ui::sheet::open(s, column);
    }
    shot(&mut h, "design_21_ec2_sheet_column");
    // Beam check mode: beams coloured and labelled by the utilisation of the given bars.
    {
        let s = h.state_mut().state_mut();
        s.design_ui.sheet.frame = None;
        s.selection.frames.clear();
        check_beams(s);
    }
    design(&mut h, DesignKind::Concrete);
    shot(&mut h, "design_22_ec2_beam_check_colours");
    let (beam, _) = governing(h.state().state(), DesignKind::Concrete);
    {
        let s = h.state_mut().state_mut();
        s.selection.frames.insert(beam);
        design_ui::sheet::open(s, beam);
    }
    shot(&mut h, "design_23_ec2_sheet_beam_check");
    // The same bars checked to ACI 318-19.
    {
        let s = h.state_mut().state_mut();
        s.design_ui.sheet.frame = None;
        s.selection.frames.clear();
        s.design.settings.concrete_code = ConcreteCode::Aci318_19;
    }
    design(&mut h, DesignKind::Concrete);
    shot(&mut h, "design_24_aci_beam_check_colours");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_results_table() {
    let mut h = harness(steel_building());
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    view_3d(h.state_mut().state_mut());
    h.get_by_label("Design").click();
    h.run_steps(2);
    h.get_by_label("Design results table").click();
    h.run_steps(4);
    let (ed, s) = h.state_mut().table_editor_mut();
    assert_eq!(ed.table(), TableId::Result(ResultTable::Design));
    let n = design_ui::valid_run(s, DesignKind::Steel).unwrap().rows.len();
    h.run_steps(2);
    assert_eq!(h.state().table_editor().total_rows(), n);
    assert_eq!(h.state().table_editor().headers()[3], "Status");
    shot(&mut h, "design_15_results_table");
}

#[test]
fn serviceability_checks_run_from_the_design_state() {
    let mut s = State::new(steel_building());
    design_ui::service::run_deflection(&mut s);
    assert!(s.status.contains("run the analysis"), "no results: nothing to check");
    analyse(&mut s);
    design_ui::service::open_deflection(&mut s);
    // The live-only case is checked against L/360 by default.
    assert!(s.design_ui.service.deflection.sources.iter().any(|(_, k)| k.is_some()));
    design_ui::service::run_deflection(&mut s);
    let checks = design_ui::service::deflections(&s).expect("deflection results");
    assert!(checks.iter().filter(|c| c.source.is_some()).count() > 10);
    assert!(design_ui::display_active(&s) && design_ui::display::caption(&s).as_deref() == Some("Deflection ratios"));
    assert!(design_ui::display::current_colors(&s).is_some_and(|c| !c.frames.is_empty()));
    design_ui::service::open_drift(&mut s);
    design_ui::service::run_drift(&mut s);
    let drift = &s.design.drift.as_ref().expect("drift results").1;
    assert!(!drift.storeys.is_empty());
    // Drift colours replace the deflection colours and cover the columns.
    assert!(design_ui::service::drift_shown(&s) && !design_ui::service::deflection_shown(&s));
    assert_eq!(
        design_ui::display::caption(&s).as_deref(),
        Some("Storey drift ratios")
    );
    let ratios = design_ui::display::drift_frame_ratios(&s.model, drift);
    assert!(
        ratios.len() >= 8,
        "columns of the storeys are coloured: {}",
        ratios.len()
    );
    assert!(ratios.values().all(|r| r.is_finite() && *r >= 0.0));
    assert!(design_ui::display::current_colors(&s).is_some_and(|c| c.frames.len() == ratios.len()));
    // The inputs went into the design settings (saved with the model).
    assert!(
        s.design.settings.service.drift.is_some() && s.design.settings.service.deflection.is_some()
    );
    assert!(s.dirty);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_serviceability_windows() {
    let mut h = harness(steel_building());
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        analyse(s);
        design_ui::service::open_deflection(s);
        design_ui::service::run_deflection(s);
    }
    h.run_steps(3);
    h.get_by_label("Check deflections");
    shot(&mut h, "design_16_deflection_check");
    {
        let s = h.state_mut().state_mut();
        s.design_ui.service.deflection.open = false;
        design_ui::service::open_drift(s);
        design_ui::service::run_drift(s);
    }
    h.run_steps(3);
    h.get_by_label("Check storey drift");
    shot(&mut h, "design_17_storey_drift");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_drift_colouring() {
    let mut h = harness(steel_building());
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        analyse(s);
        design_ui::service::open_drift(s);
        design_ui::service::run_drift(s);
        s.design_ui.service.drift.open = false;
    }
    h.run_steps(3);
    shot(&mut h, "design_18_drift_colouring");
}

#[test]
fn concrete_columns_have_interaction_diagrams() {
    for code in [ConcreteCode::Aci318_19, ConcreteCode::En1992_1_1] {
        let mut s = State::new(concrete_building());
        analyse(&mut s);
        if code == ConcreteCode::En1992_1_1 {
            use_ec2(&mut s);
        }
        let rev = s.results_rev;
        let res = s.results.clone().unwrap();
        s.design.concrete = Some(design_ui::run_design(DesignKind::Concrete, &s.model, &res, rev, &s.design.settings));
        let (beam, column) = governing(&s, DesignKind::Concrete);
        assert!(!design_ui::interaction::available(&s, beam), "beams have no interaction diagram");
        assert!(design_ui::interaction::available(&s, column));
        let d = design_ui::interaction::data(&mut s, column).unwrap();
        let run = design_ui::valid_run(&s, DesignKind::Concrete).unwrap();
        let ratio = run.row(column).unwrap().ratio.unwrap();
        assert!((d.interaction.governing_demand().unwrap().ratio - ratio).abs() < 1e-12, "{code:?}");
        assert!(!d.curve.is_empty() && !d.contour.is_empty());
        // The curve reaches the pure axial capacity.
        let top = d.curve.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!((top - d.interaction.section.phi_pn_max()).abs() < 1e-9 * top);
    }
}

/// The steel building doubled in each direction: many members to label.
fn dense_steel_building() -> Model {
    let mut m = templates::space_frame(6, 5.0, 4, 5.0, 6, 3.5);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_interaction_diagrams() {
    let mut h = harness(concrete_building());
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Concrete);
    let (_, column) = governing(h.state().state(), DesignKind::Concrete);
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        s.selection.frames = [column].into();
        design_ui::sheet::open(s, column);
    }
    h.run_steps(4);
    h.get_by_label("Interaction diagram…").click();
    h.run_steps(4);
    assert_eq!(h.state().state().design_ui.interaction.frame, Some(column));
    {
        // The sheet out of the way so the diagram is fully visible.
        let s = h.state_mut().state_mut();
        s.design_ui.sheet.frame = None;
    }
    shot(&mut h, "design_30_interaction_diagram");
    h.state_mut().state_mut().design_ui.interaction.view = design_ui::interaction::DiagramView::MM;
    shot(&mut h, "design_31_interaction_contour");
    // EN 1992-1-1 column.
    {
        let s = h.state_mut().state_mut();
        s.design_ui.interaction.view = design_ui::interaction::DiagramView::PM;
        s.design_ui.interaction.frame = None;
        use_ec2(s);
    }
    design(&mut h, DesignKind::Concrete);
    let (_, column) = governing(h.state().state(), DesignKind::Concrete);
    design_ui::interaction::open(h.state_mut().state_mut(), column);
    shot(&mut h, "design_32_interaction_diagram_ec2");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_mpa_check_sheet() {
    let mut h = harness(steel_building());
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    let (_, column) = governing(h.state().state(), DesignKind::Steel);
    {
        let s = h.state_mut().state_mut();
        assert_eq!(s.units(), UnitSystem::KN_M_C);
        view_3d(s);
        s.selection.frames.insert(column);
        design_ui::sheet::open(s, column);
    }
    h.run_steps(4);
    let (trace, _) = design_ui::sheet::record(h.state().state(), column).unwrap();
    let all = format!("{:?}", design_ui::sheet::lines(&trace, &UnitSystem::KN_M_C));
    assert!(all.contains("MPa") && !all.contains("kN/m²"), "stresses in MPa");
    shot(&mut h, "design_33_mpa_check_sheet");
    // Material table: E, Fy, Fu and f'c in MPa as well.
    {
        let s = h.state_mut().state_mut();
        s.design_ui.sheet.frame = None;
        s.selection.frames.clear();
    }
    h.run_steps(2);
    h.get_by_label("Design").click();
    h.run_steps(2);
    h.get_by_label("Design results table").click();
    h.run_steps(3);
    h.state_mut().table_editor_mut().0.set_table(TableId::Materials);
    h.run_steps(4);
    let headers = h.state().table_editor().headers().join(" | ");
    assert!(headers.contains("E (MPa)") && headers.contains("Fy (MPa)"), "{headers}");
    shot(&mut h, "design_34_mpa_materials_table");
    // EN 1993-1-1 sheets state how C1 was obtained.
    {
        let s = h.state_mut().state_mut();
        s.design.settings.set_steel_choice(SteelCodeChoice::En1993);
    }
    design(&mut h, DesignKind::Steel);
    let (beam, _) = governing(h.state().state(), DesignKind::Steel);
    let (trace, _) = design_ui::sheet::record(h.state().state(), beam).unwrap();
    let all = format!("{:?}", design_ui::sheet::lines(&trace, &UnitSystem::KN_M_C));
    assert!(all.contains("C1 method"), "the sheet states the C1 method");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_ratio_labels_dense_3d() {
    let mut h = harness(dense_steel_building());
    {
        let s = h.state_mut().state_mut();
        view_3d(s);
        s.display_mode = DisplayMode::Wireframe;
    }
    analyse(h.state_mut().state_mut());
    design(&mut h, DesignKind::Steel);
    assert!(h.state().state().design_ui.display.labels);
    shot(&mut h, "design_35_ratio_labels_dense_3d");
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    shot(&mut h, "design_36_ratio_labels_dense_solid");
}
