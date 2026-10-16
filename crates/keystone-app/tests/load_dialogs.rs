//! Assign › Joint loads… / Frame loads… / Area loads… (T-F) and Free
//! loads…: the dialogs apply loads to the selection, "Apply & Next" keeps
//! them open, "Replace" replaces the loads of the same type, and the
//! properties panel's assign tools open them too. Frame strain loads and
//! free loads (shape tabs, delete from the list) are entered and analysed.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test load_dialogs -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::ViewPlane;
use keystone_core::*;
use std::path::PathBuf;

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

fn harness(m: Model, gpu: bool) -> Harness<'static, KeystoneApp> {
    harness_sized(m, gpu, 900.0)
}

/// A taller window shows the whole properties panel (widgets scrolled out of
/// view are not in the accessibility tree).
fn harness_sized(m: Model, gpu: bool, height: f32) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, height]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn execute(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    let c = command(cmd);
    assert!(!c.is_planned(), "{cmd:?} is still planned");
    assert!(c.is_enabled(h.state().state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// A one-storey 2 × 1 bay frame with a slab panel and a wall.
fn model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5));
    let mat = m.materials.ids().next().unwrap();
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
    let corners: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect();
    m.add_area(corners, slab);
    let wall: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 3.5], [0.0, 3.5]].iter().map(|p| m.joint_at([p[0], 0.0, p[1]], 1e-6).unwrap()).collect();
    m.add_area(wall, slab);
    m
}

fn first_beam(m: &Model) -> FrameId {
    m.frames.iter().find(|(_, f)| m.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).unwrap()
}

#[test]
fn frame_loads_dialog() {
    let mut h = harness(model(), false);
    let beam = first_beam(&h.state().state().model);
    h.state_mut().state_mut().selection.frames.insert(beam);
    h.run_steps(2);
    execute(&mut h, Cmd::FrameLoads);
    let before = h.state().state().model.frame_loads.len();
    // A point moment at mid-span (the default distance), then "Apply & Next" keeps the dialog.
    click(&mut h, "Point moment");
    click(&mut h, "Apply & Next");
    let m = &h.state().state().model;
    assert_eq!(m.frame_loads.len(), before + 1);
    let l = m.frame_loads.iter().last().unwrap();
    assert_eq!(l.frame, beam);
    assert!(matches!(l.kind, FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at, .. } if at == 0.5), "{:?}", l.kind);
    assert!(h.query_by_label("Apply & Next").is_some(), "Apply & Next keeps the dialog open");
    // A uniform gravity load per projected length; "OK" applies and closes.
    click(&mut h, "Uniform");
    click(&mut h, "projected length");
    click(&mut h, "OK");
    let m = &h.state().state().model;
    let l = m.frame_loads.iter().last().unwrap();
    assert!(l.projected && matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, .. }));
    assert!(h.query_by_label("Apply & Next").is_none(), "OK closes the dialog");
    // Replace: the uniform load replaces the previous one of its type only.
    execute(&mut h, Cmd::FrameLoads);
    click(&mut h, "Replace");
    click(&mut h, "Apply & Next");
    let m = &h.state().state().model;
    let pattern = m.frame_loads.iter().last().unwrap().pattern;
    let on_beam: Vec<&FrameLoad> = m.frame_loads.iter().filter(|l| l.frame == beam && l.pattern == pattern && l.generated.is_none()).collect();
    assert_eq!(on_beam.iter().filter(|l| matches!(l.kind, FrameLoadKind::Distributed { .. })).count(), 1);
    assert_eq!(on_beam.iter().filter(|l| matches!(l.kind, FrameLoadKind::PointMoment { .. })).count(), 1);
    // Absolute distances: the default is half the shortest selected frame.
    click(&mut h, "Point force");
    click(&mut h, "absolute (m)");
    click(&mut h, "Add to existing loads");
    click(&mut h, "Apply & Next");
    let m = &h.state().state().model;
    let l = m.frame_loads.iter().last().unwrap();
    assert!(l.absolute && matches!(l.kind, FrameLoadKind::Point { at, .. } if (at - 3.0).abs() < 1e-9), "{l:?}");
    // The analysis takes them all.
    h.state_mut().state_mut().session.analyze().expect("analysis");
    // The command needs selected frames.
    h.state_mut().state_mut().selection.clear();
    assert!(!command(Cmd::FrameLoads).is_enabled(h.state().state()));
}

#[test]
fn joint_and_area_load_dialogs() {
    let mut h = harness(model(), false);
    // Imposed displacement of a support.
    let base = {
        let s = h.state_mut().state_mut();
        let j = s.model.joint_at([0.0, 0.0, 0.0], 1e-6).unwrap();
        s.selection.joints.insert(j);
        j
    };
    h.run_steps(2);
    execute(&mut h, Cmd::JointLoads);
    click(&mut h, "Imposed displacement");
    click(&mut h, "OK");
    let m = &h.state().state().model;
    assert_eq!(m.joint_displacements.len(), 1);
    assert_eq!(m.joint_displacements[0].joint, base);
    assert_eq!(m.joint_displacements[0].values[2], -0.01);
    // Joint loads in joint local axes.
    h.state_mut().state_mut().edit("axes", |m| m.joints[base].local_axes = Some([30.0, 0.0, 0.0]));
    execute(&mut h, Cmd::JointLoads);
    click(&mut h, "Force and moment");
    click(&mut h, "Joint local 1, 2, 3");
    click(&mut h, "OK");
    let m = &h.state().state().model;
    let l = m.joint_loads.iter().last().unwrap();
    assert!(l.local && l.joint == base);

    // Hydrostatic pressure on the wall up to its top.
    let wall = {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let a = s.model.areas.ids().last().unwrap();
        s.selection.areas.insert(a);
        a
    };
    h.run_steps(2);
    execute(&mut h, Cmd::AreaLoads);
    click(&mut h, "Hydrostatic");
    click(&mut h, "Level at the top of the selection");
    click(&mut h, "Apply & Next");
    let m = &h.state().state().model;
    let l = m.area_loads.iter().last().unwrap();
    assert_eq!(l.area, wall);
    assert!(matches!(l.kind, AreaLoadKind::Hydrostatic { level, unit_weight, .. } if level == 3.5 && unit_weight == 9.81e3), "{:?}", l.kind);
    // A linear load through the area's corners.
    click(&mut h, "Linear (3 points)");
    click(&mut h, "Points from the first selected area");
    click(&mut h, "OK");
    let m = &h.state().state().model;
    assert!(matches!(m.area_loads.iter().last().unwrap().kind, AreaLoadKind::Linear { .. }));
    h.state_mut().state_mut().session.analyze().expect("analysis");
}

#[test]
fn assign_tools_open_the_load_dialogs() {
    let mut h = harness_sized(model(), false, 2600.0);
    let beam = first_beam(&h.state().state().model);
    {
        let s = h.state_mut().state_mut();
        s.edit("load", |m| {
            let p = m.patterns.first_id().unwrap();
            m.add_frame_load(p, beam, FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at: 0.25, value: 5.0e3 });
        });
        s.selection.frames.insert(beam);
    }
    h.run_steps(2);
    click(&mut h, "Assign tools");
    // The loads section lists the selection's loads and opens the dialog.
    assert!(h.query_by_label("Moment about Local 3").is_some(), "the frame's point moment is listed");
    click(&mut h, "Frame loads…");
    assert!(h.query_by_label("Apply & Next").is_some(), "the frame load dialog opened");
}

#[test]
fn strain_loads_in_the_frame_dialog() {
    let mut h = harness(model(), false);
    let beam = first_beam(&h.state().state().model);
    h.state_mut().state_mut().selection.frames.insert(beam);
    h.run_steps(2);
    execute(&mut h, Cmd::FrameLoads);
    click(&mut h, "Strain / lack of fit");
    click(&mut h, "Axial displacement Δ");
    click(&mut h, "Apply & Next");
    click(&mut h, "Curvature κ about 3");
    click(&mut h, "OK");
    let m = &h.state().state().model;
    let kinds: Vec<&FrameLoadKind> = m.frame_loads.iter().filter(|l| l.frame == beam).map(|l| &l.kind).collect();
    assert!(kinds.contains(&&FrameLoadKind::Strain { strain: FrameStrain::Elongation, value: 0.005 }), "{kinds:?}");
    assert!(kinds.contains(&&FrameLoadKind::Strain { strain: FrameStrain::Curvature3, value: 1.0e-3 }), "{kinds:?}");
    h.state_mut().state_mut().session.analyze().expect("analysis");
}

/// Free loads on the slab: a circle and a rectangle varying in X on the
/// selected slab, one deleted from the list, then analysed (Σ FZ = the
/// load left).
#[test]
fn free_loads_dialog() {
    let mut h = harness(model(), false);
    let slab = {
        let s = h.state_mut().state_mut();
        let a = s.model.areas.ids().next().unwrap();
        s.selection.areas.insert(a);
        a
    };
    h.run_steps(2);
    execute(&mut h, Cmd::FreeLoads);
    click(&mut h, "Circular");
    click(&mut h, "Apply & Next");
    let m = &h.state().state().model;
    assert_eq!(m.free_loads.len(), 1);
    let c = &m.free_loads[0];
    assert!(matches!(c.shape, FreeShape::Circle { .. }) && c.areas == vec![slab] && c.projected, "{c:?}");
    click(&mut h, "Rectangular");
    click(&mut h, "linear in X");
    click(&mut h, "Apply & Next");
    let m = &h.state().state().model;
    assert_eq!(m.free_loads.len(), 2);
    assert!(matches!(m.free_loads[1].variation, FreeVariation::Linear { .. }));
    // Delete the circle from the list.
    h.get_all_by_label("Delete").next().unwrap().click();
    h.run_steps(3);
    let m = &h.state().state().model;
    assert_eq!(m.free_loads.len(), 1);
    assert!(matches!(m.free_loads[0].shape, FreeShape::Rectangle { .. }));
    let total = m.free_loads[0].nominal_total();
    click(&mut h, "Cancel");
    assert!(h.query_by_label("Apply & Next").is_none());
    // Analyse the free load alone (its own pattern and case): Σ FZ = the
    // rectangle's total (it lies inside the slab).
    let case = {
        let s = h.state_mut().state_mut();
        let mut id = None;
        s.edit("case", |m| {
            let (p, c) = m.add_pattern_with_case("FREE", PatternType::Live, 0.0);
            m.free_loads[0].pattern = p;
            id = Some(c);
        });
        id.unwrap()
    };
    let r = keystone_solver::analyze(&h.state().state().model).unwrap();
    let keystone_solver::CaseResult::Static(s) = &r.cases[&case] else { panic!() };
    assert!((s.base_reaction[2] - total).abs() < 1e-6 * total, "{} vs {total}", s.base_reaction[2]);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_free_and_strain_loads() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
        let a = s.model.areas.ids().next().unwrap();
        s.selection.areas.insert(a);
    }
    execute(&mut h, Cmd::FreeLoads);
    click(&mut h, "linear in X");
    shot(&mut h, "loads_08_free_rectangle");
    click(&mut h, "Apply & Next");
    click(&mut h, "Circular");
    click(&mut h, "centre to rim");
    click(&mut h, "Apply & Next");
    click(&mut h, "Line");
    shot(&mut h, "loads_09_free_line");
    click(&mut h, "OK");
    shot(&mut h, "loads_10_free_viewport");
    let beam = first_beam(&h.state().state().model);
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.selection.frames.insert(beam);
    }
    execute(&mut h, Cmd::FrameLoads);
    click(&mut h, "Strain / lack of fit");
    click(&mut h, "Curvature κ about 3");
    shot(&mut h, "loads_11_frame_strain");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_load_dialogs() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    let beam = first_beam(&h.state().state().model);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
        s.selection.frames.insert(beam);
    }
    execute(&mut h, Cmd::FrameLoads);
    click(&mut h, "Trapezoidal");
    shot(&mut h, "loads_01_frame_trapezoidal");
    click(&mut h, "Uniform");
    click(&mut h, "projected length");
    shot(&mut h, "loads_02_frame_projected");
    click(&mut h, "Point moment");
    click(&mut h, "Apply & Next");
    shot(&mut h, "loads_03_frame_moment");
    click(&mut h, "Cancel");
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let j = s.model.joint_at([0.0, 0.0, 0.0], 1e-6).unwrap();
        s.selection.joints.insert(j);
    }
    execute(&mut h, Cmd::JointLoads);
    shot(&mut h, "loads_04_joint");
    click(&mut h, "Imposed displacement");
    shot(&mut h, "loads_05_joint_settlement");
    click(&mut h, "Cancel");
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let a = s.model.areas.ids().last().unwrap();
        s.selection.areas.insert(a);
    }
    execute(&mut h, Cmd::AreaLoads);
    click(&mut h, "Hydrostatic");
    click(&mut h, "Level at the top of the selection");
    shot(&mut h, "loads_06_area_hydrostatic");
    click(&mut h, "OK");
    shot(&mut h, "loads_07_viewport_loads");
}
