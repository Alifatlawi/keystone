//! Hardware 3D view: renders the real application off-screen in the solid
//! (extruded) display mode, checks pixels and picking, and saves screenshots.
//!
//! Needs a GPU adapter, so the rendering tests are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test gpu -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use keystone_app::KeystoneApp;
use keystone_render::mesh_builder::section_color;
use keystone_app::state::{DisplayMode, ResultView, ViewPlane};
use keystone_core::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn harness() -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) -> image::RgbaImage {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
    img
}

fn wait_for_results(h: &mut Harness<'_, KeystoneApp>) {
    for _ in 0..500 {
        h.step();
        if h.state().state().results.is_some() || h.state().state().job.is_none() && !h.state().state().messages.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("analysis did not finish");
}

fn building() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5))
}

/// A 6 m x 5 m slab on four columns with edge beams, meshed 4 x 4.
fn slab_model() -> Model {
    let mut m = Model::new("Slab on columns");
    m.grid = GridSystem { x: vec![0.0, 6.0], y: vec![0.0, 5.0], z: vec![0.0, 3.5], ..Default::default() };
    let mat = m.materials.insert(Material::concrete("C30", 30.0e6));
    let col = m.sections.insert(FrameSection::new("COL400", mat, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let beam = m.sections.insert(FrameSection::new("B300x500", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
    let slab = m.shell_sections.insert(ShellSection::new("SLAB200", mat, ShellKind::Shell, 0.2));
    let corners = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]];
    let top: Vec<JointId> = corners.iter().map(|&[x, y]| m.add_joint([x, y, 3.5])).collect();
    for (&[x, y], &t) in corners.iter().zip(&top) {
        let base = m.add_joint([x, y, 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, t, col);
    }
    for k in 0..4 {
        m.add_frame(top[k], top[(k + 1) % 4], beam);
    }
    let area = m.add_area(top, slab);
    let (dead, _) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    m.add_area_load(dead, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 3.0e3 });
    keystone_core::edit::mesh::divide_area(&mut m, area, 4, 4);
    m
}

fn set_model(h: &mut Harness<'_, KeystoneApp>, model: Model, mode: DisplayMode) {
    let s = h.state_mut().state_mut();
    s.replace_model(model, None);
    s.display_mode = mode;
    h.run_steps(3);
}

/// sRGB byte → linear.
fn lin(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Pixels in the viewport that look like a lit surface of colour `rgba`
/// (the same chromaticity, some brightness): `p ≈ k · c` in linear light.
fn count_lit(img: &image::RgbaImage, rect: egui::Rect, rgba: u32) -> usize {
    let [r, g, b, _] = rgba.to_le_bytes();
    let c = [lin(r), lin(g), lin(b)];
    let cc: f64 = c.iter().map(|v| v * v).sum();
    let mut n = 0;
    for y in rect.min.y as u32..(rect.max.y as u32).min(img.height()) {
        for x in rect.min.x as u32..(rect.max.x as u32).min(img.width()) {
            let p = img.get_pixel(x, y).0;
            let p = [lin(p[0]), lin(p[1]), lin(p[2])];
            let k = (p[0] * c[0] + p[1] * c[1] + p[2] * c[2]) / cc;
            let err: f64 = (0..3).map(|i| (p[i] - k * c[i]).powi(2)).sum::<f64>().sqrt();
            if (0.25..=1.3).contains(&k) && err < 0.02 {
                n += 1;
            }
        }
    }
    n
}

fn non_background(img: &image::RgbaImage, rect: egui::Rect) -> usize {
    let bg = img.get_pixel(rect.min.x as u32 + 3, rect.max.y as u32 - 3).0;
    let mut n = 0;
    for y in rect.min.y as u32..(rect.max.y as u32).min(img.height()) {
        for x in rect.min.x as u32..(rect.max.x as u32).min(img.width()) {
            let p = img.get_pixel(x, y).0;
            if (0..3).any(|i| p[i].abs_diff(bg[i]) > 12) {
                n += 1;
            }
        }
    }
    n
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_gpu_smoke() {
    let mut h = harness();
    assert!(h.state().gpu_available(), "the wgpu harness should provide a hardware view");
    // Pixel counts below are for one window filling the central area.
    h.get_by_label("One window").click();
    set_model(&mut h, building(), DisplayMode::Extruded);
    // The default background is black; use a colour so that a missing (black) image shows.
    h.state_mut().state_mut().background = egui::Color32::from_rgb(16, 20, 26);
    let img = shot(&mut h, "extruded_building_3d");
    let rect = h.state().state().viewport_rect;
    let bg = img.get_pixel(rect.min.x as u32 + 3, rect.max.y as u32 - 3).0;
    assert!(bg[..3].iter().any(|&c| c > 0), "viewport is black: the offscreen image did not reach egui");
    let busy = non_background(&img, rect);
    assert!(busy > 20_000, "too few model pixels ({busy})");
    let s = h.state().state();
    let col = s.model.sections.find("COL").unwrap();
    let beam = s.model.sections.find("BEAM").unwrap();
    for sec in [col, beam] {
        let n = count_lit(&img, rect, section_color(sec));
        assert!(n > 1500, "section {sec:?}: only {n} pixels in its solid colour");
    }
    let stats = h.state().gfx_stats().unwrap();
    assert!(stats.scene_builds >= 1 && stats.frames_rendered >= 1);

    // Nothing changes between frames: the views are not re-rendered (in every window).
    for (layout, windows) in [("One window", 1), ("Four windows", 4)] {
        h.get_by_label(layout).click();
        h.run_steps(4);
        assert_eq!(h.state().windows().len(), windows);
        assert_eq!(h.state().gpu_window_count(), windows, "{layout}: GPU targets of closed windows must be freed");
        let before = h.state().gfx_stats().unwrap();
        h.run_steps(3);
        let after = h.state().gfx_stats().unwrap();
        assert_eq!(after.frames_rendered, before.frames_rendered, "{layout}: unchanged frames were re-rendered");
        assert!(after.frames_skipped >= before.frames_skipped + 3 * windows as u64);
    }
    h.get_by_label("One window").click();
    h.run_steps(3);
    assert_eq!(h.state().gpu_window_count(), 1, "closed windows keep GPU targets");

    // Wireframe mode draws no solid pixels.
    h.state_mut().state_mut().display_mode = DisplayMode::Wireframe;
    let img = shot(&mut h, "extruded_off_wire");
    let n = count_lit(&img, rect, section_color(beam));
    assert!(n < 400, "wireframe should not show solid beams ({n} pixels)");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_gpu_screenshots() {
    let mut h = harness();
    set_model(&mut h, building(), DisplayMode::Extruded);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(3);
        s.fit_requested = true;
    }
    shot(&mut h, "extruded_plan");
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ElevationXZ(0);
        s.fit_requested = true;
    }
    shot(&mut h, "extruded_elevation");
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 28.0);
        s.fit_requested = true;
        let some: Vec<_> = s.model.frames.ids().skip(12).take(10).collect();
        s.selection.frames.extend(some);
        s.display.frame_labels = true;
    }
    shot(&mut h, "extruded_selection");
    // Hover a roof beam: tinted on the GPU, tooltip from the CPU picking scene.
    let beam = {
        let m = &h.state().state().model;
        m.frames.ids().find(|&f| m.frame_endpoints(f).0[2] == 10.5 && m.frame_endpoints(f).1[2] == 10.5).unwrap()
    };
    let pos = midpoint_on_screen(&h, beam);
    h.hover_at(pos);
    for _ in 0..8 {
        h.step();
        std::thread::sleep(Duration::from_millis(60));
    }
    shot(&mut h, "extruded_hover");
    h.remove_cursor();
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.display.frame_labels = false;
        s.camera.perspective = true;
    }
    shot(&mut h, "extruded_perspective");
    {
        let s = h.state_mut().state_mut();
        s.camera.perspective = false;
        s.camera.set_view(-35.0, 22.0);
        s.camera.scale = 260.0;
        s.camera.target = [6.0, 0.0, 6.6];
    }
    shot(&mut h, "extruded_closeup");
    {
        let s = h.state_mut().state_mut();
        s.camera.perspective = true;
        s.camera.set_view(-120.0, -12.0);
        s.camera.target = [0.6, 0.6, 6.8];
    }
    shot(&mut h, "extruded_closeup_below");

    set_model(&mut h, slab_model(), DisplayMode::Extruded);
    shot(&mut h, "extruded_slab");
    set_model(&mut h, keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)), DisplayMode::Extruded);
    shot(&mut h, "extruded_slab_building");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_gpu_results() {
    let mut h = harness();
    set_model(&mut h, building(), DisplayMode::Extruded);
    h.get_by_label("Run").click();
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    shot(&mut h, "extruded_deformed");
    let src = match h.state().state().result_view {
        ResultView::Deformed(s) => s,
        _ => ResultSource::Case(h.state().state().model.cases.first_id().unwrap()),
    };
    h.state_mut().state_mut().result_view = ResultView::Forces(src, 5);
    shot(&mut h, "extruded_moment");
    let modal = h.state().state().model.cases.find("MODAL").unwrap();
    {
        let s = h.state_mut().state_mut();
        s.display.animate = false;
        s.result_view = ResultView::Mode(modal, 0);
    }
    shot(&mut h, "extruded_mode_1");

    set_model(&mut h, slab_model(), DisplayMode::Extruded);
    h.get_by_label("Run").click();
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    shot(&mut h, "extruded_slab_deformed");
    let src = ResultSource::Case(h.state().state().model.cases.find("DEAD").unwrap());
    h.state_mut().state_mut().result_view = ResultView::AreaForces(src, 3);
    shot(&mut h, "extruded_slab_contour");
}

/// Presses and releases the primary button at `pos`.
fn click_at(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

fn midpoint_on_screen(h: &Harness<'_, KeystoneApp>, f: FrameId) -> egui::Pos2 {
    let s = h.state().state();
    let (a, b) = s.model.frame_endpoints(f);
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
    s.camera.project(s.viewport_rect, mid)
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_gpu_click_picking() {
    let mut h = harness();
    // One large model window, so that no joint lies within the pick radius of the beams.
    h.get_by_label("One window").click();
    h.run_steps(2);
    for mode in [DisplayMode::Wireframe, DisplayMode::Extruded] {
        set_model(&mut h, building(), mode);
        // A roof beam along X on the front face (y = 0), in front of everything.
        let target = {
            let m = &h.state().state().model;
            m.frames
                .ids()
                .find(|&f| {
                    let (a, b) = m.frame_endpoints(f);
                    a[1] == 0.0 && b[1] == 0.0 && a[2] == 10.5 && b[2] == 10.5 && a[0].min(b[0]) == 6.0
                })
                .unwrap()
        };
        let pos = midpoint_on_screen(&h, target);
        click_at(&mut h, pos);
        let sel = &h.state().state().selection;
        assert_eq!(sel.frames.iter().copied().collect::<Vec<_>>(), vec![target], "{mode:?}: 3D click did not select the beam");

        // Plan view at the roof: click a Y beam.
        {
            let s = h.state_mut().state_mut();
            s.selection.clear();
            s.view = ViewPlane::Plan(3);
            s.fit_requested = true;
        }
        h.remove_cursor();
        h.run_steps(3);
        let target = {
            let m = &h.state().state().model;
            m.frames
                .ids()
                .find(|&f| {
                    let (a, b) = m.frame_endpoints(f);
                    a[0] == 6.0 && b[0] == 6.0 && a[2] == 10.5 && b[2] == 10.5
                })
                .unwrap()
        };
        let pos = midpoint_on_screen(&h, target);
        click_at(&mut h, pos);
        assert!(h.state().state().selection.frames.contains(&target), "{mode:?}: plan click did not select the beam");
        if mode == DisplayMode::Extruded {
            shot(&mut h, "extruded_plan_click");
        }

        // Window selection over the whole view picks every visible frame of the level only.
        {
            let s = h.state_mut().state_mut();
            s.selection.clear();
        }
        let r = h.state().state().viewport_rect;
        let (from, to) = (r.min + egui::vec2(4.0, 30.0), r.max - egui::vec2(4.0, 4.0));
        h.hover_at(from);
        h.step();
        h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.step();
        for k in 1..=6 {
            h.hover_at(from + (to - from) * (k as f32 / 6.0));
            h.step();
        }
        h.event(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.step();
        let s = h.state().state();
        let roof_beams = s.model.frames.ids().filter(|&f| {
            let (a, b) = s.model.frame_endpoints(f);
            a[2] == 10.5 && b[2] == 10.5
        });
        let expected: std::collections::BTreeSet<FrameId> = roof_beams.collect();
        assert_eq!(s.selection.frames, expected, "{mode:?}: window selection in plan");
        h.remove_cursor();
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
    }
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn gpu_scene_timings() {
    let mut h = harness();
    let cases = [
        ("slab building (3x3 bays, 3 storeys, mesh 3)", keystone_core::templates::with_legacy_test_combinations(templates::slab_building(3, 6.0, 3, 5.0, 3, 3.5, 3))),
        ("space frame 20x20x16 (~20k frames)", keystone_core::templates::with_legacy_test_combinations(templates::space_frame(20, 6.0, 20, 5.0, 16, 3.5))),
    ];
    for (name, model) in cases {
        let (joints, frames, areas) = (model.joints.len(), model.frames.len(), model.areas.len());
        set_model(&mut h, model, DisplayMode::Extruded);
        let stats = h.state().gfx_stats().unwrap();
        // Orbit: every frame re-renders.
        let t = Instant::now();
        let n = 20;
        for _ in 0..n {
            h.state_mut().state_mut().camera.orbit(3.0, 0.0);
            h.step();
        }
        let per_frame = t.elapsed().as_secs_f64() * 1e3 / n as f64;
        println!(
            "{name}: {joints} joints, {frames} frames, {areas} areas; mesh build {:.1} ms, upload {:.1} ms; {per_frame:.1} ms per orbit step (CPU side of the whole UI, {} build)",
            stats.last_build_ms,
            stats.last_upload_ms,
            if cfg!(debug_assertions) { "debug" } else { "release" }
        );
        shot(&mut h, &format!("extruded_timing_{frames}"));
    }
}

/// Without `.wgpu()` the harness has no render state: the app must keep the
/// wireframe painter even when the solid mode is requested.
#[test]
fn no_gpu_falls_back_to_wireframe() {
    let mut h = Harness::builder().with_size([1200.0, 800.0]).with_accessibility_check(false).build_eframe(|_cc| KeystoneApp::new(None));
    assert!(!h.state().gpu_available());
    h.state_mut().state_mut().replace_model(building(), None);
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    h.run_steps(3);
    assert!(h.state().gfx_stats().is_none());
    // Hover and click still pick through the CPU picking scene.
    let f = h.state().state().model.frames.ids().nth(20).unwrap();
    let pos = midpoint_on_screen(&h, f);
    click_at(&mut h, pos);
    assert!(h.state().state().selection.frames.contains(&f));
    // The Solid button is shown but disabled.
    let solid = h.get_by_label("Solid");
    assert!(solid.accesskit_node().is_disabled());
}
