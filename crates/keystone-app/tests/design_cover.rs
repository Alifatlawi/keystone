//! Concrete cover and rebar grade input (T-I): nominal cover to the links,
//! link and bar diameters with the derived axis distance and d in the
//! concrete design preferences and the per-member overwrites, old settings
//! (axis distances) shown as such and converted on request, rebar grades
//! from the model's rebar materials, axis names per code.
//!
//! The screenshot tests need a GPU adapter and are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test design_cover -- --ignored --test-threads=1`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::design::{self as design_ui, DesignKind};
use keystone_core::*;
use keystone_design::ConcreteCode;
use keystone_design::concrete::aci318::{ConcreteDesignParams, NominalCover};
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

/// A one-storey concrete frame (columns 450 × 450, beams 300 × 550) with a
/// B500B rebar material.
fn concrete_frame() -> (Model, MaterialId) {
    let mut m = templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5);
    let conc = m.materials.find("CONC").unwrap();
    for (name, shape) in [("COL", SectionShape::Rectangle { depth: 0.45, width: 0.45 }), ("BEAM", SectionShape::Rectangle { depth: 0.55, width: 0.3 })] {
        let id = m.sections.find(name).unwrap();
        m.sections[id].material = conc;
        m.sections[id].shape = shape;
    }
    let mut b500 = Material::steel("B500B", 500.0e6, 540.0e6);
    b500.kind = MaterialKind::Rebar;
    let grade = m.materials.insert(b500);
    (m, grade)
}

/// The first horizontal frame (a beam).
fn a_beam(m: &Model) -> FrameId {
    m.frames.iter().find(|(_, f)| (m.joints[f.joint_i].position[2] - m.joints[f.joint_j].position[2]).abs() < 1e-9).map(|(id, _)| id).unwrap()
}

/// Settings as an older file has them: axis distances, no nominal cover.
fn legacy(p: &mut ConcreteDesignParams) {
    p.nominal_cover = None;
    p.cover_top = 0.05;
    p.cover_bottom = 0.055;
    p.cover_side = 0.045;
}

#[test]
fn preferences_show_nominal_cover_and_derived_values() {
    let (m, _) = concrete_frame();
    let mut h = harness(m, false);
    design_ui::windows::open_preferences(h.state_mut().state_mut(), DesignKind::Concrete);
    h.run_steps(3);
    // ACI 318-19: specified cover to the ties.
    h.get_by_label("Cover top");
    h.get_by_label("Tie / stirrup Ø");
    h.get_by_label("Axis distance a");
    h.get_by_label("60 mm / 60 mm / 60 mm");
    h.get_by_label("k33 / k22");
    // EN 1992-1-1: cnom to the links, y / z axis names.
    h.state_mut().state_mut().design.settings.concrete_code = ConcreteCode::En1992_1_1;
    h.run_steps(3);
    h.get_by_label("cnom top");
    h.get_by_label("Link Øw");
    h.get_by_label("ky / kz");
    h.get_by_label("ly / L, lz / L");
    assert!(h.query_by_label("k33 / k22").is_none());
    assert!(h.query_by_label("Use nominal cover").is_none(), "new settings have a nominal cover");
}

#[test]
fn old_settings_are_flagged_and_converted_exactly() {
    let (m, _) = concrete_frame();
    let mut h = harness(m, false);
    {
        let s = h.state_mut().state_mut();
        legacy(&mut s.design.settings.concrete.defaults);
        design_ui::windows::open_preferences(s, DesignKind::Concrete);
    }
    h.run_steps(3);
    h.get_by_label("Axis distance top");
    let before = h.state().state().design.settings.concrete.defaults.axis_distances();
    h.get_by_label("Use nominal cover").click();
    h.run_steps(3);
    let p = h.state().state().design.settings.concrete.defaults;
    // 50 − 10 − 10 = 30, 55 − 20 = 35, 45 − 20 = 25 mm; the bars stay where they were.
    let c = p.nominal_cover.expect("converted");
    for (a, b) in [(c.top, 0.03), (c.bottom, 0.035), (c.side, 0.025)] {
        assert!((a - b).abs() < 1e-12, "{a} vs {b}");
    }
    for (a, b) in p.axis_distances().iter().zip(before) {
        assert!((a - b).abs() < 1e-15, "{a} vs {b}");
    }
    assert!(h.state().state().dirty);
    h.get_by_label("Cover top");
}

#[test]
fn rebar_grade_replaces_the_yield_strength() {
    let (m, grade) = concrete_frame();
    let mut h = harness(m, false);
    {
        let s = h.state_mut().state_mut();
        s.design.settings.concrete.defaults.rebar_material = Some(grade);
        design_ui::windows::open_preferences(s, DesignKind::Concrete);
    }
    h.run_steps(3);
    assert!(h.query_all_by_value("B500B").count() >= 1, "grade shown");
    assert!(h.query_all_by_value("500 MPa").count() >= 1, "its fy shown");
    let s = h.state().state();
    assert_eq!(s.design.settings.concrete.defaults.resolved(&s.model).fy, 500.0e6);
}

#[test]
fn overwrites_edit_the_nominal_cover_and_convert_old_values() {
    let (m, _) = concrete_frame();
    let beam = a_beam(&m);
    let mut h = harness(m, false);
    {
        let s = h.state_mut().state_mut();
        let mut p = s.design.settings.concrete.defaults;
        legacy(&mut p);
        s.design.settings.concrete.overrides.insert(beam, p);
        s.selection.frames.insert(beam);
    }
    h.run_steps(3);
    h.get_by_label("Axis dist. top (mm)");
    h.get_by_label("Cover sketch");
    h.get_by_label("Use nominal cover").click();
    h.run_steps(3);
    let p = h.state().state().design.settings.concrete.overrides[&beam];
    assert!(p.nominal_cover.is_some());
    assert!((p.cover_top - 0.05).abs() < 1e-15);
    h.get_by_label("Cover top (mm)");
    // d of the 550 mm beam: 550 − 55 = 495 mm (bottom bars).
    h.get_by_label("495 mm (bottom bars), 500 mm (top bars)");
}

// ---- screenshots -------------------------------------------------------------------------------

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_cover_preferences_and_overwrites() {
    let (m, grade) = concrete_frame();
    let beam = a_beam(&m);
    let mut h = harness(m, true);
    {
        let s = h.state_mut().state_mut();
        s.design.settings.concrete.defaults.rebar_material = Some(grade);
        s.design.settings.concrete.defaults.link_material = Some(grade);
        design_ui::windows::open_preferences(s, DesignKind::Concrete);
    }
    h.run_steps(3);
    shot(&mut h, "design_26_concrete_cover_aci");
    {
        let s = h.state_mut().state_mut();
        s.design.settings.concrete_code = ConcreteCode::En1992_1_1;
        s.design.settings.concrete.defaults.nominal_cover = Some(NominalCover { top: 0.03, bottom: 0.035, side: 0.03 });
        s.design.settings.concrete.defaults.bar_diameter = 0.025;
        s.design.settings.concrete.defaults.stirrup_diameter = 0.008;
        s.design.settings.concrete.defaults.sync_axis_distances();
    }
    h.run_steps(3);
    h.get_by_label("Effective depth d").scroll_to_me();
    shot(&mut h, "design_27_concrete_cover_ec2");
    {
        let s = h.state_mut().state_mut();
        legacy(&mut s.design.settings.concrete.defaults);
    }
    h.run_steps(3);
    h.get_by_label("Use nominal cover").scroll_to_me();
    shot(&mut h, "design_28_concrete_cover_legacy");
    {
        let s = h.state_mut().state_mut();
        s.design_ui.prefs = None;
        s.design.settings.concrete.defaults = ConcreteDesignParams::default();
        let p = ConcreteDesignParams { nominal_cover: Some(NominalCover::uniform(0.035)), bar_diameter: 0.025, ..Default::default() };
        let mut p = p;
        p.sync_axis_distances();
        s.design.settings.concrete.overrides.insert(beam, p);
        s.selection.frames.insert(beam);
    }
    h.run_steps(3);
    h.get_by_label("Cover sketch").scroll_to_me();
    shot(&mut h, "design_29_concrete_cover_overwrites");
}

// ---- EN 1993-1-1 sway imperfections --------------------------------------------------------------

fn open_notional_dialog(h: &mut Harness<'_, KeystoneApp>) {
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Notional loads…").click();
    h.run_steps(3);
}

#[test]
fn sway_imperfections_from_the_notional_loads_window() {
    // 2 × 1 bays, one storey of 3.5 m: h = 3.5 m → αh = 2/√3.5 = 1.069 → 1.0;
    // 3 columns in each row along X (m = 3, αm = 0.8165), 2 along Y (αm = 0.8660).
    let (m, _) = concrete_frame();
    let mut h = harness(m, false);
    h.state_mut().state_mut().design.settings.set_steel_choice(keystone_design::SteelCodeChoice::En1993);
    open_notional_dialog(&mut h);
    h.get_by_label("Height h");
    h.get_by_label("Columns in a row, X");
    h.get_by_label("Generate").click();
    h.run_steps(3);
    let s = h.state().state();
    let p = s.model.patterns.find("IMP-DEAD-X").expect("X pattern");
    let phi_x = s.model.patterns[p].notional.unwrap().ratio;
    assert!((phi_x - 0.5f64.sqrt() * (1.0 + 1.0 / 3.0f64).sqrt() / 200.0).abs() < 1e-12, "{phi_x}");
    let p = s.model.patterns.find("IMP-DEAD-Y").expect("Y pattern");
    let phi_y = s.model.patterns[p].notional.unwrap().ratio;
    assert!((phi_y - (0.75f64).sqrt() / 200.0).abs() < 1e-12, "{phi_y}");
    assert!(s.status.starts_with("Sway imperfections"), "{}", s.status);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn design_sway_imperfections_window() {
    let (m, _) = concrete_frame();
    let mut h = harness(m, true);
    h.state_mut().state_mut().design.settings.set_steel_choice(keystone_design::SteelCodeChoice::En1993);
    open_notional_dialog(&mut h);
    h.get_by_label("Preview totals").click();
    h.run_steps(3);
    shot(&mut h, "design_30_sway_imperfections");
}
