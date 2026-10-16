//! The newer seismic and wind options in their windows: roof pressures
//! from the selection in Define › Wind loads… (generation with area loads,
//! one undo step) and the orthogonal 100 % + 30 % cases in Define ›
//! Seismic loads….
//!
//! The first two tests drive the windows without a GPU. The screenshot test
//! needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test seismic_wind_options -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::*;
use std::path::PathBuf;

const FT: f64 = 0.3048;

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

/// A 48 × 32 ft gable building (eaves 18 ft, ridge 26 ft along X), the
/// slopes divided at 4, 22, 26 and 44 ft so the ASCE distance bands fall on
/// area edges for wind from either end. Returns the model and the roof areas.
fn gable() -> (Model, Vec<AreaId>) {
    let mut m = Model::new("gable");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.4, thickness: 0.02 }));
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", steel, ShellKind::Shell, 0.01));
    let (lx, ly, eave, ridge) = (48.0 * FT, 32.0 * FT, 18.0 * FT, 26.0 * FT);
    let xs = [0.0, 4.0 * FT, 22.0 * FT, 26.0 * FT, 44.0 * FT, lx];
    let joint = |m: &mut Model, p: [f64; 3]| {
        if let Some((id, _)) = m.joints.iter().find(|(_, j)| (0..3).all(|k| (j.position[k] - p[k]).abs() < 1e-9)) {
            return id;
        }
        m.add_joint(p)
    };
    let mut areas = Vec::new();
    for w in xs.windows(2) {
        let a = joint(&mut m, [w[0], 0.0, eave]);
        let b = joint(&mut m, [w[1], 0.0, eave]);
        let c = joint(&mut m, [w[1], 0.5 * ly, ridge]);
        let d = joint(&mut m, [w[0], 0.5 * ly, ridge]);
        let e = joint(&mut m, [w[1], ly, eave]);
        let f = joint(&mut m, [w[0], ly, eave]);
        areas.push(m.add_area(vec![a, b, c, d], shell));
        areas.push(m.add_area(vec![d, c, e, f], shell));
    }
    for p in [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] {
        let top = joint(&mut m, [p[0], p[1], eave]);
        let base = m.add_joint([p[0], p[1], 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, top, col);
    }
    (m, areas)
}

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    b.build_eframe(|_cc| KeystoneApp::new(None))
}

fn open(h: &mut Harness<'_, KeystoneApp>, item: &str) {
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(3);
}

/// Opens the wind window on the gable model with the roof areas selected,
/// adds the roof and returns the harness (screenshots when `gpu`).
fn wind_roof(gpu: bool) -> Harness<'static, KeystoneApp> {
    let mut h = harness(gpu);
    let (m, areas) = gable();
    h.state_mut().state_mut().replace_model(m, None);
    h.state_mut().state_mut().selection.areas = areas.iter().copied().collect();
    h.run_steps(2);
    open(&mut h, "Wind loads…");
    h.get_by_label("Add from selection").click();
    h.run_steps(3);
    h
}

#[test]
fn wind_roof_from_the_selection() {
    let mut h = wind_roof(false);
    assert!(h.get_all_by_label("Roof zones").next().is_some(), "the preview lists the roof zones");
    let steps = h.state().state().history().descriptions.len();
    h.get_by_label("Generate").click();
    h.run_steps(3);
    let s = h.state().state();
    assert_eq!(s.history().descriptions.len(), steps + 1, "one undo step");
    let w = s.model.wind.as_ref().expect("generated");
    assert_eq!(w.roofs.len(), 1);
    assert_eq!(w.roofs[0].areas.len(), 10);
    // Case 1 per wind sign × 2 roof variants × ±GCpi (16), cases 2–4 (10), minimum (2).
    assert_eq!(w.patterns.len(), 28, "{:?}", w.patterns.iter().map(|&p| s.model.patterns[p].name.clone()).collect::<Vec<_>>());
    assert!(!s.model.area_loads.is_empty());
    assert!(s.model.cases.values().any(|c| c.description.contains("roof pressures")));
}

#[test]
fn seismic_orthogonal_cases_from_the_window() {
    let mut h = harness(false);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    h.state_mut().state_mut().replace_model(keystone_io::load_model(&path).unwrap(), None);
    open(&mut h, "Seismic loads…");
    h.get_by_label("Also the orthogonal cases, 100 % + 30 %").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Also the orthogonal cases, 100 % + 30 %").click();
    h.run_steps(3);
    h.get_by_label("Generate").click();
    h.run_steps(3);
    let s = h.state().state();
    let def = s.model.seismic.as_ref().expect("generated");
    assert!(def.orthogonal);
    assert_eq!(def.cases.len(), 12);
    assert!(s.model.cases.values().any(|c| c.name == "EQX+e-0.3Y"));
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_seismic_wind_options() {
    let mut h = wind_roof(true);
    shot(&mut h, "wind_05_roof_zones");
    h.get_by_label("EN 1991-1-4").click();
    h.run_steps(3);
    shot(&mut h, "wind_06_en1991_roof_zones");

    let mut h = harness(true);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    h.state_mut().state_mut().replace_model(keystone_io::load_model(&path).unwrap(), None);
    open(&mut h, "Seismic loads…");
    h.get_by_label("Capped SDS for Cs (12.8.1.3)").click();
    h.run_steps(2);
    h.get_by_label("Also the orthogonal cases, 100 % + 30 %").scroll_to_me();
    h.run_steps(10);
    h.get_by_label("Also the orthogonal cases, 100 % + 30 %").click();
    h.run_steps(3);
    shot(&mut h, "seismic_05_asce7_options");
    // The window body scrolls: bring the code choice back into view first.
    h.get_by_label("EN 1998-1").scroll_to_me();
    h.run_steps(10);
    h.get_by_label("EN 1998-1").click();
    h.run_steps(3);
    h.get_by_label("δ factor on the lateral forces (4.3.3.2.4)").scroll_to_me();
    h.run_steps(10);
    h.get_by_label("δ factor on the lateral forces (4.3.3.2.4)").click();
    h.run_steps(3);
    shot(&mut h, "seismic_06_en1998_delta");
}
