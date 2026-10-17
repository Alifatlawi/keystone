//! Define › Snow loads…: the window takes the selected roof areas, previews
//! the EN 1991-1-3 arrangements, generates them as one undo step, switches
//! to ASCE 7-22 and regenerates in place, and reopens with the saved
//! definition.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test snow_loads -- --ignored`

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

/// A 6 m × 10 m duopitch roof at 30° on four columns, ridge along X, the
/// two slopes as shell areas (both selected).
fn roof_model() -> Model {
    let mut m = templates::blank(1, 6.0, 2, 5.0, 1, 3.0);
    let beam = m.sections.find("BEAM").unwrap();
    let col = m.sections.find("COL").unwrap();
    let mat = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", mat, ShellKind::Shell, 0.1));
    let zr = 3.0 + 5.0 * 30f64.to_radians().tan();
    let line: Vec<(JointId, JointId)> =
        [(0.0, 3.0), (5.0, zr), (10.0, 3.0)].iter().map(|&(y, z)| (m.add_joint([0.0, y, z]), m.add_joint([6.0, y, z]))).collect();
    for &(a, b) in &line {
        m.add_frame(a, b, beam);
    }
    for k in [0, 2] {
        for j in [line[k].0, line[k].1] {
            let p = m.joints[j].position;
            let base = m.add_joint([p[0], p[1], 0.0]);
            m.joints[base].restraint = restraint::FIXED;
            m.add_frame(base, j, col);
        }
    }
    for k in 0..2 {
        m.add_frame(line[k].0, line[k + 1].0, beam);
        m.add_frame(line[k].1, line[k + 1].1, beam);
        m.add_area(vec![line[k].0, line[k].1, line[k + 1].1, line[k + 1].0], shell);
    }
    m
}

fn snow_patterns(h: &Harness<'_, KeystoneApp>) -> Vec<String> {
    let m = &h.state().state().model;
    m.patterns.values().filter(|p| p.kind == PatternType::Snow).map(|p| p.name.clone()).collect()
}

fn select_roof(h: &mut Harness<'_, KeystoneApp>) {
    let s = h.state_mut().state_mut();
    s.selection.clear();
    let areas: Vec<AreaId> = s.model.areas.ids().collect();
    s.selection.areas.extend(areas);
}

#[test]
fn snow_window_generates_and_regenerates() {
    let mut h = harness(roof_model(), false);
    select_roof(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    // The preview shows the duopitch roof and its three arrangements.
    h.get_by_label("Duopitch (gable)");
    assert!(h.get_all_by_label("S-ii").count() >= 2, "results row and sketch button");
    let steps = h.state().state().history().descriptions.len();
    click(&mut h, "Generate");
    assert_eq!(snow_patterns(&h), ["S", "S-ii", "S-iii"]);
    assert_eq!(h.state().state().history().descriptions.len(), steps + 1, "one undo step");
    assert!(h.state().state().status.starts_with("Generated snow loads (EN 1991-1-3"), "{}", h.state().state().status);
    let m = &h.state().state().model;
    assert_eq!(m.area_loads.len(), 6);
    assert!(m.snow.is_some());

    // ASCE 7-22: the unbalanced surcharge (7.6.1) ends inside the leeward
    // shell area, which takes it as free rectangular loads (no longer refused).
    let s_id = m.patterns.find("S").unwrap();
    click(&mut h, "ASCE 7-22");
    assert!(h.query_by_label_contains("changes inside area").is_none());
    assert!(h.get_all_by_label("S-UB1").count() >= 1, "the unbalanced arrangement is previewed");
    // Without unbalanced loads it regenerates in place (30° ≥ 15°: no
    // minimum load), the S pattern keeps its id, the drifted ones go.
    click(&mut h, "Gable roofs, wind from each side");
    click(&mut h, "Regenerate");
    assert_eq!(snow_patterns(&h), ["S"]);
    assert_eq!(h.state().state().model.patterns.find("S"), Some(s_id));
    assert!(h.state().state().status.starts_with("Generated snow loads (ASCE 7-22"), "{}", h.state().state().status);

    // Undo returns to the EN loads; reopening the window shows the saved definition.
    h.state_mut().state_mut().undo();
    h.run_steps(3);
    assert_eq!(snow_patterns(&h), ["S", "S-ii", "S-iii"]);
    execute(&mut h, Cmd::SnowLoads);
    h.get_by_label("Regenerate");
    click(&mut h, "Remove generated");
    assert!(snow_patterns(&h).is_empty());
    assert!(h.state().state().model.snow.is_none() && h.state().state().model.area_loads.is_empty());
}

#[test]
fn snow_window_reports_problems() {
    // Nothing selected: the roof has nothing to load, Generate is disabled.
    let mut h = harness(roof_model(), false);
    execute(&mut h, Cmd::SnowLoads);
    h.get_by_label_contains("has nothing to load");
    let before = h.state().state().model.patterns.len();
    click(&mut h, "Generate");
    assert_eq!(h.state().state().model.patterns.len(), before);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_snow_loads() {
    let mut h = harness(roof_model(), true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 25.0);
        s.fit_requested = true;
    }
    select_roof(&mut h);
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Snow loads…").click();
    h.run_steps(3);
    shot(&mut h, "snow_01_en1991_preview");
    // The sketch buttons come after the results table.
    h.get_all_by_label("S-ii").last().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "snow_02_en1991_drifted_sketch");
    click(&mut h, "Generate");
    {
        let s = h.state_mut().state_mut();
        s.display.loads = s.model.patterns.find("S-ii");
        s.selection.clear();
    }
    shot(&mut h, "snow_03_generated_loads");
    // The trace of the EN 1991-1-3 loads (the ASCE case below is refused:
    // the surcharge edge falls inside an area, so it has no trace).
    click(&mut h, "Calculation trace");
    shot(&mut h, "snow_05_trace");
    click(&mut h, "ASCE 7-22");
    shot(&mut h, "snow_04_asce7_surcharge_inside_area");
}

/// A dome of 24 × 3 shell facets (sphere R = 10 m, eaves r = 6 m at z = 4 m
/// round (5, 5)), the eave ring fixed; all facets selected.
fn dome_model() -> Model {
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let mat = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("DOME", mat, ShellKind::Shell, 0.1));
    let (r, rb, segs, rings) = (10.0f64, 6.0f64, 24usize, 3usize);
    let te = (rb / r).asin();
    let zc = 4.0 - r * te.cos();
    let p = |i: usize, k: usize| {
        let (t, f) = (te * i as f64 / rings as f64, std::f64::consts::TAU * k as f64 / segs as f64);
        [5.0 + r * t.sin() * f.cos(), 5.0 + r * t.sin() * f.sin(), zc + r * t.cos()]
    };
    let crown = m.add_joint(p(0, 0));
    let mut ring = vec![vec![crown; segs]];
    for i in 1..=rings {
        ring.push((0..segs).map(|k| m.add_joint(p(i, k))).collect());
    }
    for &j in &ring[rings] {
        m.joints[j].restraint = restraint::FIXED;
    }
    for i in 0..rings {
        for k in 0..segs {
            let k1 = (k + 1) % segs;
            let mut js = vec![ring[i + 1][k], ring[i + 1][k1]];
            if i == 0 {
                js.push(crown);
            } else {
                js.extend([ring[i][k1], ring[i][k]]);
            }
            m.add_area(js, shell);
        }
    }
    m
}

/// EN 1991-1-3 overhang and snow guards from the roof options: the −Y eave
/// overhangs and a guard at that eave; Generate writes them as free line
/// loads on the −Y area (one undo step) and the definition keeps them.
#[test]
fn snow_window_overhang_and_guards() {
    let mut h = harness(roof_model(), false);
    select_roof(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    click(&mut h, "−Y edge");
    click(&mut h, "Add snow guard");
    assert!(h.get_all_by_label_contains("snow guard").count() >= 1);
    let steps = h.state().state().history().descriptions.len();
    click(&mut h, "Generate");
    assert_eq!(h.state().state().history().descriptions.len(), steps + 1, "one undo step");
    let m = &h.state().state().model;
    let s = m.patterns.find("S").unwrap();
    let lines: Vec<&FreeLoad> = m.free_loads.iter().filter(|l| l.pattern == s && matches!(l.shape, FreeShape::Line { .. })).collect();
    assert_eq!(lines.len(), 3, "overhang (down), guard (down and towards −Y): {lines:#?}");
    let r = &m.snow.as_ref().unwrap().roofs[0];
    assert_eq!(r.overhang, vec![keystone_core::snow::RoofEdge::MinY]);
    assert_eq!(r.guards.len(), 1);
}

/// ASCE 7-22 on a dome: the window shows the dome, the wind directions and
/// generates the balanced and four unbalanced arrangements.
#[test]
fn snow_window_dome() {
    let mut h = harness(dome_model(), false);
    select_roof(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    click(&mut h, "ASCE 7-22");
    assert!(h.get_all_by_label("Dome").count() >= 2, "the shape in the summary and the dome's option");
    h.get_by_label("wind directions");
    click(&mut h, "Generate");
    assert_eq!(snow_patterns(&h), ["S", "S-UB1", "S-UB2", "S-UB3", "S-UB4"]);
    // EN 1991-1-3 refuses domes with the reason.
    click(&mut h, "EN 1991-1-3");
    h.get_by_label_contains("no shape coefficients for domes");
}

/// The EN overhang and guard options with their results rows, and the
/// unbalanced load on a dome in the sketch.
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_snow_extras() {
    let mut h = harness(roof_model(), true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 25.0);
        s.fit_requested = true;
    }
    select_roof(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    click(&mut h, "−Y edge");
    click(&mut h, "+Y edge");
    click(&mut h, "Add snow guard");
    shot(&mut h, "snow_06_en1991_overhang_guards");

    let mut h = harness(dome_model(), true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 30.0);
        s.fit_requested = true;
    }
    select_roof(&mut h);
    execute(&mut h, Cmd::SnowLoads);
    click(&mut h, "ASCE 7-22");
    h.get_all_by_label("S-UB1").last().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "snow_07_asce7_dome_unbalanced");
}
