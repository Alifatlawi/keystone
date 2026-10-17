//! Ribbed / waffle / hollow-block shell sections (Define › Shell sections…)
//! and line supports and line hinges on area edges (Assign › Area › Area
//! edges…): the window, the table, the properties row and the drawing.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test slabs_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::ViewPlane;
use keystone_app::tables::schema::{Ctx, TableId, build_rows};
use keystone_core::*;
use std::collections::BTreeSet;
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
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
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

/// A one-storey 2 × 1 bay frame with two hollow-block slab panels and a wall
/// under the first bay's edge at x = 0.
fn model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5));
    let mat = m.materials.insert(Material::concrete("C30/37", 30.0e6));
    let ribs = RibbedSlab { angle: 90.0, ..RibbedSlab::hollow_block(0.2, 0.12, 0.52, 1.2e3) };
    let hb = m.shell_sections.insert(ShellSection::ribbed("HB27", mat, ShellKind::Shell, 0.07, ribs));
    let wall = m.shell_sections.insert(ShellSection::new("WALL", mat, ShellKind::Shell, 0.25));
    let at = |m: &Model, x: f64, y: f64, z: f64| m.joint_at([x, y, z], 1e-6).unwrap();
    for x0 in [0.0, 6.0] {
        let c = vec![at(&m, x0, 0.0, 3.5), at(&m, x0 + 6.0, 0.0, 3.5), at(&m, x0 + 6.0, 5.0, 3.5), at(&m, x0, 5.0, 3.5)];
        let a = m.add_area(c, hb);
        m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 6, n23: 5 }));
    }
    let w = vec![at(&m, 0.0, 0.0, 0.0), at(&m, 0.0, 5.0, 0.0), at(&m, 0.0, 5.0, 3.5), at(&m, 0.0, 0.0, 3.5)];
    let wa = m.add_area(w, wall);
    m.areas[wa].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 5, n23: 4 }));
    m
}

/// The first slab and the joints at the ends of its edge on the wall (x = 0).
fn slab_and_wall_edge(m: &Model) -> (AreaId, BTreeSet<JointId>) {
    let a = m.areas.iter().find(|(_, a)| m.shell_sections.name_of(a.section) == "HB27").map(|(id, _)| id).unwrap();
    let j: BTreeSet<JointId> = [[0.0, 0.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect();
    (a, j)
}

#[test]
fn assign_line_supports_and_hinges() {
    let mut h = harness(model(), false);
    // The command needs selected areas.
    assert!(!command(Cmd::AreaEdges).is_enabled(h.state().state()));
    let (slab, joints) = slab_and_wall_edge(&h.state().state().model);
    let wall = {
        let s = h.state_mut().state_mut();
        s.selection.areas.insert(slab);
        s.selection.joints = joints.clone();
        s.model.areas.iter().find(|(_, a)| s.model.shell_sections.name_of(a.section) == "WALL").map(|(id, _)| id).unwrap()
    };
    // Assign › Area › Area edges…: a moment hinge on the slab's edge on the wall.
    execute(&mut h, Cmd::AreaEdges);
    h.get_by_label("Line hinge").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    {
        let m = &h.state().state().model;
        assert_eq!(m.areas[slab].edges.len(), 1, "only the edge between the two selected joints");
        assert_eq!(m.areas[slab].edges[0].hinge, Some(LineHingePreset::Moment.hinge()));
        assert!(m.areas[slab].edges[0].support.is_none());
    }
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    // The wall base gets a fixed line support (all its edges selected: no joints).
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.selection.areas.insert(wall);
        let base: BTreeSet<JointId> = [[0.0, 0.0], [0.0, 5.0]].iter().map(|p| s.model.joint_at([p[0], p[1], 0.0], 1e-6).unwrap()).collect();
        s.selection.joints = base;
    }
    execute(&mut h, Cmd::AreaEdges);
    h.get_by_label("Line support").click();
    h.run_steps(2);
    h.get_by_label("Fixed (clamped)").click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    {
        let m = &h.state().state().model;
        assert_eq!(m.areas[wall].edges.len(), 1);
        assert_eq!(m.areas[wall].edges[0].support, Some(LineSupportPreset::Fixed.support()));
        // The table lists both edges; the slab's properties show the hinge.
        let rows = build_rows(&Ctx::new(m), TableId::AreaEdges);
        assert_eq!(rows.len(), 2);
        assert!(TableId::AreaEdges.is_shown(m) && !TableId::AreaEdges.can_add());
        assert!(rows.iter().any(|r| r.cells[4] == "moment hinge"), "{rows:?}");
        assert!(rows.iter().any(|r| r.cells[2] == "Fixed (clamped)"), "{rows:?}");
    }
    // One undo step each.
    h.state_mut().state_mut().undo();
    assert!(h.state().state().model.areas[wall].edges.is_empty());
    // The model analyses (the slab spans onto the wall through the hinge).
    let r = h.state_mut().state_mut().session.analyze().expect("analysis");
    assert!(!r.cases.is_empty());
    // The shell sections table shows the slab type, depth and weight.
    let m = &h.state().state().model;
    let rows = build_rows(&Ctx::new(m), TableId::ShellSections);
    let hb = rows.iter().find(|r| r.cells[0] == "HB27").unwrap();
    assert_eq!(hb.cells[6], "Hollow block");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_ribbed_slabs_and_area_edges() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        let (slab, joints) = slab_and_wall_edge(&s.model);
        let targets = s.model.edge_targets(&BTreeSet::from([slab]), &joints);
        let r = s.session.assign_area_edges(&targets, EdgeChange::Hinge(Some(LineHingePreset::Moment.hinge())));
        s.apply(r);
        // Line supports (hinged) along the slabs' far edges, fixed under the wall.
        let all: BTreeSet<AreaId> = s.model.areas.ids().collect();
        let far: BTreeSet<JointId> = [[12.0, 0.0], [12.0, 5.0]].iter().map(|p| s.model.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect();
        let t = s.model.edge_targets(&all, &far);
        let r = s.session.assign_area_edges(&t, EdgeChange::Support(Some(LineSupportPreset::Hinged.support())));
        s.apply(r);
        let base: BTreeSet<JointId> = [[0.0, 0.0], [0.0, 5.0]].iter().map(|p| s.model.joint_at([p[0], p[1], 0.0], 1e-6).unwrap()).collect();
        let t = s.model.edge_targets(&all, &base);
        let r = s.session.assign_area_edges(&t, EdgeChange::Support(Some(LineSupportPreset::Fixed.support())));
        s.apply(r);
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
        s.selection.areas.insert(slab);
        s.selection.joints = joints;
    }
    shot(&mut h, "slabs_01_edges_model");
    execute(&mut h, Cmd::AreaEdges);
    h.get_by_label("Line hinge").click();
    shot(&mut h, "slabs_02_area_edges_hinge");
    h.get_by_label("Line support").click();
    shot(&mut h, "slabs_03_area_edges_support");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    execute(&mut h, Cmd::ShellSections);
    shot(&mut h, "slabs_04_hollow_block_section");
}
