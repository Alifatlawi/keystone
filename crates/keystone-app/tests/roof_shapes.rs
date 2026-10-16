//! Snow and wind windows with the roof shapes and rules added for Phase 8:
//! a parapet drift on a flat roof (EN 1991-1-3 6.2), and the ASCE 7-22
//! envelope procedure (Chapter 28) on the building verification model.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test roof_shapes -- --ignored`
//! (expected images: snow_06_parapet_drift, wind_05_asce7_envelope).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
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
    assert!(c.is_enabled(h.state().state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// A flat 12 × 8 m roof slab on four columns (the slab selected).
fn flat_roof() -> Model {
    let mut m = templates::blank(1, 12.0, 1, 8.0, 1, 4.0);
    let col = m.sections.find("COL").unwrap();
    let mat = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", mat, ShellKind::Shell, 0.2));
    let corners: Vec<JointId> = [[0.0, 0.0], [12.0, 0.0], [12.0, 8.0], [0.0, 8.0]].iter().map(|p| m.add_joint([p[0], p[1], 4.0])).collect();
    for &j in &corners {
        let p = m.joints[j].position;
        let base = m.add_joint([p[0], p[1], 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, j, col);
    }
    m.add_area(corners, shell);
    m
}

fn select_areas(h: &mut Harness<'_, KeystoneApp>) {
    let s = h.state_mut().state_mut();
    s.selection.clear();
    let areas: Vec<AreaId> = s.model.areas.ids().collect();
    s.selection.areas.extend(areas);
}

fn building() -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    keystone_io::load_model(&path).unwrap()
}

fn pattern_names(h: &Harness<'_, KeystoneApp>, kind: PatternType) -> Vec<String> {
    h.state().state().model.patterns.values().filter(|p| p.kind == kind).map(|p| p.name.clone()).collect()
}

#[test]
fn snow_parapet_drift_from_the_window() {
    let mut h = harness(flat_roof(), false);
    select_areas(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    click(&mut h, "Add parapet");
    // The default parapet runs along the −X edge, 1 m high: 6.2 drift.
    assert!(h.get_all_by_label("S-par-X").count() >= 1, "the drift arrangement is previewed");
    click(&mut h, "Generate");
    assert_eq!(pattern_names(&h, PatternType::Snow), ["S", "S-par-X"]);
    let m = &h.state().state().model;
    assert_eq!(m.snow.as_ref().unwrap().roofs[0].obstructions.len(), 1);
    assert!(!m.free_loads.is_empty(), "the drift covers part of the slab: a free load");
}

#[test]
fn wind_envelope_procedure_from_the_window() {
    let mut h = harness(building(), false);
    execute(&mut h, Cmd::WindLoads);
    click(&mut h, "Envelope (Ch. 28)");
    click(&mut h, "Generate");
    // Two directions × (4 basic + 4 torsional) + 2 minimum.
    assert_eq!(pattern_names(&h, PatternType::Wind).len(), 18);
    assert!(h.state().state().status.starts_with("Generated wind loads (ASCE 7-22"), "{}", h.state().state().status);
    let w = h.state().state().model.wind.as_ref().unwrap();
    assert!(matches!(&w.code, keystone_core::wind::WindCode::Asce7_22(p) if matches!(p.procedure, keystone_core::wind::Asce7Procedure::Envelope(_))));
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_roof_shapes() {
    let mut h = harness(flat_roof(), true);
    select_areas(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    click(&mut h, "Add parapet");
    shot(&mut h, "snow_06_parapet_drift");
    let mut h = harness(building(), true);
    execute(&mut h, Cmd::WindLoads);
    click(&mut h, "Envelope (Ch. 28)");
    shot(&mut h, "wind_05_asce7_envelope");
}
