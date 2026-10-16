//! Define › Section Designer…: a section from a rectangle and a placed
//! channel, a polygon drawn on the grid, Apply as a frame section, the
//! Frame sections window linking back, and an analysis with it. Runs
//! without a GPU; the screenshots are a separate, ignored test:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test section_designer -- --ignored`
//!
//! Expected screenshots: `section_designer_01_new` (the window on a new
//! section: the 300 × 200 rectangle on the grid with its centroid and
//! principal axes, the property table), `section_designer_02_built_up`
//! (a channel added beside the rectangle and a drawn triangle: parts list,
//! the triangle selected with its corners, principal axes turned, J, Cw,
//! shear centre and shear areas after the finite elements),
//! `section_designer_03_frame_sections` (Frame sections on the applied
//! section: "Section Designer: 3 parts" and "Edit in Section Designer…").

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::properties::designer::PartGeometry;
use keystone_core::SectionShape;
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn open_designer(h: &mut Harness<'_, KeystoneApp>) {
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Section Designer…").click();
    h.run_steps(4);
}

fn click(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    h.step();
}

/// Adds a channel and draws a triangle on the drawing, then applies.
fn build(h: &mut Harness<'_, KeystoneApp>, shot: &mut dyn FnMut(&mut Harness<'_, KeystoneApp>, &str)) {
    open_designer(h);
    assert!(h.query_by_label("Section drawing").is_some());
    assert!(h.query_by_label("Parts").is_some());
    shot(h, "section_designer_01_new");
    h.get_by_value("Add shape").click();
    h.run_steps(2);
    h.get_all_by_label("Channel").last().expect("Channel in the list").click();
    h.run_steps(3);
    h.get_by_label("Draw polygon").click();
    h.run_steps(2);
    let r = h.get_by_label("Section drawing").rect();
    let (c, d) = (r.center(), 0.3 * r.width().min(r.height()));
    let corners = [c + egui::vec2(-d, d * 0.2), c + egui::vec2(-d * 0.6, d * 0.2), c + egui::vec2(-d * 0.8, d * 0.8)];
    for p in corners {
        click(h, p);
    }
    click(h, corners[0]);
    h.run_steps(4);
    shot(h, "section_designer_02_built_up");
    h.get_by_label("Apply").click();
    h.run_steps(3);
}

#[test]
fn build_apply_and_analyse_a_designed_section() {
    let b = Harness::builder().with_size([1440.0, 1000.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(3);
    build(&mut h, &mut |_, _| {});
    let (id, sec) = {
        let m = &h.state().state().model;
        let (id, s) = m.sections.iter().find(|(_, s)| matches!(s.shape, SectionShape::Designed(_))).expect("a designed section after Apply");
        (id, s.clone())
    };
    let SectionShape::Designed(d) = &sec.shape else { unreachable!() };
    assert_eq!(d.parts.len(), 3, "rectangle, channel and the drawn triangle");
    assert!(matches!(&d.parts[1].geometry, PartGeometry::Shape { shape: SectionShape::Channel { .. }, .. }));
    match &d.parts[2].geometry {
        PartGeometry::Polygon { points, .. } => assert_eq!(points.len(), 3),
        _ => panic!("the drawn part is a polygon"),
    }
    assert!(sec.validate().is_ok(), "{:?}", sec.validate());
    let p = &d.computed;
    assert!(p.area > 0.059 && p.torsion > 0.0 && p.fe.is_some(), "computed on Apply: {p:?}");
    // The stored properties are those of a fresh computation.
    let mut again = (**d).clone();
    h.state().state().model.compute_designed(sec.material, &mut again, true).unwrap();
    assert_eq!(again.computed, d.computed);

    // Frame sections shows it and links back.
    h.get_all_by_label("Define").next().unwrap().click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    h.run_steps(3);
    h.get_all_by_label(&sec.name).next().expect("listed").click();
    h.run_steps(3);
    assert!(h.query_by_label("Edit in Section Designer…").is_some());

    // Assigned to every frame, the model analyses.
    let mut m = h.state().state().model.clone();
    let frames: Vec<_> = m.frames.ids().collect();
    for f in frames {
        m.frames[f].section = id;
    }
    let r = keystone_solver::analyze(&m).expect("analysis with a designed section");
    assert!(!r.cases.is_empty());
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_section_designer() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut shot = |h: &mut Harness<'_, KeystoneApp>, name: &str| {
        h.run_steps(8);
        let img = h.render().expect("render failed");
        img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
    };
    let mut h =
        Harness::builder().with_size([1440.0, 1000.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    build(&mut h, &mut shot);
    h.get_all_by_label("Define").next().unwrap().click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    h.run_steps(3);
    shot(&mut h, "section_designer_03_frame_sections");
}
