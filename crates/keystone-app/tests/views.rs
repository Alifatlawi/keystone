//! View management: section box, clip planes, partial views (show only /
//! hide), saved views restored in another window, and picking that ignores
//! clipped and hidden objects. Drives the real application off-screen, checks
//! pixels and state, and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test views -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::{DisplayMode, ViewPlane};
use keystone_app::views::{ClipPlane, ClipState, storey_objects};
use keystone_core::*;
use std::path::PathBuf;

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

fn building() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5))
}

fn slab_building() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2))
}

fn set_model(h: &mut Harness<'_, KeystoneApp>, model: Model, mode: DisplayMode) {
    let s = h.state_mut().state_mut();
    s.replace_model(model, None);
    s.display_mode = mode;
    h.run_steps(3);
}

fn one_window(h: &mut Harness<'_, KeystoneApp>) {
    h.get_by_label("One window").click();
    h.run_steps(3);
}

/// Clicks a menu item: the top-level menu, then the entry.
fn menu(h: &mut Harness<'_, KeystoneApp>, title: &str, item: &str) {
    h.get_all_by_label(title).next().expect("menu").click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

/// Frames whose end points satisfy `f`.
fn frames_where(m: &Model, f: impl Fn([f64; 3], [f64; 3]) -> bool) -> Vec<FrameId> {
    m.frames.ids().filter(|&id| {
        let (a, b) = m.frame_endpoints(id);
        f(a, b)
    }).collect()
}

/// The roof beam along X on the front face between x = 6 and 12 at `z`.
fn front_beam(m: &Model, z: f64) -> FrameId {
    frames_where(m, |a, b| a[1] == 0.0 && b[1] == 0.0 && a[2] == z && b[2] == z && a[0].min(b[0]) == 6.0)[0]
}

fn frame_mid(h: &Harness<'_, KeystoneApp>, f: FrameId) -> egui::Pos2 {
    let s = h.state().state();
    let (a, b) = s.model.frame_endpoints(f);
    s.camera.project(s.viewport_rect, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0])
}

/// Pixels around `pos` (7 x 7) bright enough to be a member or slab; grid
/// lines and the black background are darker.
fn model_pixels(img: &image::RgbaImage, pos: egui::Pos2) -> usize {
    let mut n = 0;
    for dy in -3..=3 {
        for dx in -3..=3 {
            let p = img.get_pixel((pos.x as i32 + dx) as u32, (pos.y as i32 + dy) as u32).0;
            n += (p[0].max(p[1]).max(p[2]) >= 110) as usize;
        }
    }
    n
}

/// Nothing of the model is drawn at `pos` (grid lines may be).
fn is_background(_h: &Harness<'_, KeystoneApp>, img: &image::RgbaImage, pos: egui::Pos2) -> bool {
    model_pixels(img, pos) <= 2
}

/// A member or slab is drawn at `pos`.
fn is_drawn(img: &image::RgbaImage, pos: egui::Pos2) -> bool {
    model_pixels(img, pos) >= 6
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_views_section_box() {
    let mut h = harness();
    one_window(&mut h);
    set_model(&mut h, slab_building(), DisplayMode::Extruded);
    // Select everything of the first bay (x 0..6, y 0..5) on every level.
    {
        let s = h.state_mut().state_mut();
        let m = &s.session.model;
        let inside = |p: [f64; 3]| p[0] <= 6.0 + 1e-6 && p[1] <= 5.0 + 1e-6;
        s.session.selection.frames = frames_where(m, |a, b| inside(a) && inside(b)).into_iter().collect();
        s.session.selection.areas = m.areas.ids().filter(|&a| m.area_points(a).iter().all(|p| inside(*p))).collect();
    }
    menu(&mut h, "View", "Clipping…");
    h.get_by_label("Section box from selection").click();
    h.run_steps(3);
    {
        let s = h.state().state();
        let b = s.clip.section_box;
        assert!(b.enabled);
        // The selection's extents (0..6, 0..5, 0..7) grown by 2 % of the model size, at least 0.3 m.
        let (lo, hi) = s.model.bounds();
        let pad = (0.02 * keystone_core::distance(lo, hi)).max(0.3);
        let (want_lo, want_hi) = ([0.0, 0.0, 0.0], [6.0, 5.0, 7.0]);
        for k in 0..3 {
            assert!((b.min[k] - (want_lo[k] - pad)).abs() < 1e-9, "min {:?}, pad {pad}, bounds {lo:?} {hi:?}", b.min);
            assert!((b.max[k] - (want_hi[k] + pad)).abs() < 1e-9, "max {:?}", b.max);
        }
    }
    h.state_mut().state_mut().selection.clear();
    shot(&mut h, "views_01_section_box_dialog");
    h.state_mut().state_mut().camera.set_view(-50.0, 30.0);
    h.state_mut().state_mut().fit_requested = true;
    // Close the clipping window again.
    h.get_by_label("Close window").click();
    h.run_steps(3);
    let img = shot(&mut h, "views_02_section_box_slab");
    // A beam of the far bay is cut away; one inside the box is drawn.
    let (far, near) = {
        let m = &h.state().state().model;
        let far = frames_where(m, |a, b| a[1] == 10.0 && b[1] == 10.0 && a[2] == 7.0 && b[2] == 7.0 && a[0].min(b[0]) == 6.0)[0];
        (far, front_beam_low(m))
    };
    let (pf, pn) = (frame_mid(&h, far), frame_mid(&h, near));
    assert!(is_background(&h, &img, pf), "a beam outside the section box is drawn");
    assert_eq!(changes_when_hidden(&mut h, far, pf), 0, "a beam outside the section box is drawn");
    assert!(is_drawn(&img, pn), "a beam inside the section box is missing");
    assert!(changes_when_hidden(&mut h, near, pn) > 4, "a beam inside the section box is missing");
    let title = h.state().windows().title(h.state().state(), 0);
    assert_eq!(title, "3D View");
}

/// The front beam of the first bay at the first floor (x 0..6, y = 0, z = 3.5).
fn front_beam_low(m: &Model) -> FrameId {
    frames_where(m, |a, b| a[1] == 0.0 && b[1] == 0.0 && a[2] == 3.5 && b[2] == 3.5 && a[0].min(b[0]) == 0.0)[0]
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_views_clip_plane_storey() {
    let mut h = harness();
    one_window(&mut h);
    for (mode, name) in [(DisplayMode::Extruded, "views_03_clip_plane_solid"), (DisplayMode::Wireframe, "views_04_clip_plane_wire")] {
        set_model(&mut h, building(), mode);
        {
            let s = h.state_mut().state_mut();
            // Cut through the middle of the second storey (3.5 .. 7 m), keeping what lies below.
            s.clip.planes[0] = ClipPlane { enabled: true, axis: 2, value: 5.25, keep_above: false };
            s.camera.set_view(-60.0, 24.0);
            s.fit_requested = true;
        }
        shot(&mut h, name);
        let m = h.state().state().model.clone();
        // Beams above the plane leave no trace; one below it is drawn.
        for z in [10.5, 7.0] {
            let f = front_beam(&m, z);
            let p = frame_mid(&h, f);
            let n = changes_when_hidden(&mut h, f, p);
            assert_eq!(n, 0, "{mode:?}: the beam at z = {z} above the clip plane is drawn");
        }
        let f = front_beam(&m, 3.5);
        let p = frame_mid(&h, f);
        assert!(changes_when_hidden(&mut h, f, p) > 4, "{mode:?}: a beam below the clip plane is missing");
        // The column from 3.5 to 7 m is drawn up to the plane only.
        let col = frames_where(&m, |a, b| a[0] == 6.0 && a[1] == 0.0 && b[0] == 6.0 && b[1] == 0.0 && a[2].min(b[2]) == 3.5)[0];
        let (below, above) = {
            let s = h.state().state();
            (s.camera.project(s.viewport_rect, [6.0, 0.0, 4.5]), s.camera.project(s.viewport_rect, [6.0, 0.0, 6.2]))
        };
        assert!(changes_when_hidden(&mut h, col, below) > 4, "{mode:?}: column below the plane is missing");
        assert_eq!(changes_when_hidden(&mut h, col, above), 0, "{mode:?}: column above the plane is drawn");
        if mode == DisplayMode::Extruded {
            // Close up on the cut columns: their insides show flat, like section caps.
            let s = h.state_mut().state_mut();
            s.camera.set_view(-60.0, 40.0);
            s.camera.scale = 220.0;
            s.camera.target = [6.0, 0.0, 5.0];
            shot(&mut h, "views_03b_clip_plane_closeup");
        }
    }
}

/// Pixels in the 7 x 7 box around `pos` that change when frame `f` is hidden
/// as well: zero when `f` is not drawn there (whatever else is), many when it is.
fn changes_when_hidden(h: &mut Harness<'_, KeystoneApp>, f: FrameId, pos: egui::Pos2) -> usize {
    h.run_steps(3);
    let a = h.render().expect("render failed");
    let saved = h.state().state().visibility.clone();
    {
        let s = h.state_mut().state_mut();
        let model = s.model.clone();
        let sel = keystone_app::state::Selection { frames: [f].into_iter().collect(), ..Default::default() };
        s.visibility.hide_selection(&model, &sel);
    }
    h.run_steps(3);
    let b = h.render().expect("render failed");
    h.state_mut().state_mut().visibility = saved;
    h.run_steps(2);
    let mut n = 0;
    for dy in -3..=3 {
        for dx in -3..=3 {
            let (x, y) = ((pos.x as i32 + dx) as u32, (pos.y as i32 + dy) as u32);
            let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            n += (0..3).any(|k| p[k].abs_diff(q[k]) > 24) as usize;
        }
    }
    n
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_views_partial_views() {
    let mut h = harness();
    one_window(&mut h);
    set_model(&mut h, building(), DisplayMode::Extruded);
    let m = h.state().state().model.clone();
    // The front frame line (y = 0).
    let front: Vec<FrameId> = frames_where(&m, |a, b| a[1] == 0.0 && b[1] == 0.0);
    h.state_mut().state_mut().selection.frames = front.iter().copied().collect();
    menu(&mut h, "View", "Show only selection");
    {
        let s = h.state().state();
        assert_eq!(s.visibility.hidden_counts().1, m.frames.len() - front.len());
        let (title, ..) = (h.state().windows().title(s, 0), ());
        assert_eq!(title, "3D View");
    }
    h.state_mut().state_mut().selection.clear();
    let img = shot(&mut h, "views_05_show_only_selection");
    let back = frames_where(&m, |a, b| a[1] == 10.0 && b[1] == 10.0 && a[2] == 10.5 && b[2] == 10.5)[0];
    assert!(is_background(&h, &img, frame_mid(&h, back)), "a hidden beam is drawn");
    assert!(is_drawn(&img, frame_mid(&h, front_beam(&m, 10.5))), "a shown beam is missing");
    // Box selection over the whole window picks only what is shown.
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
    h.remove_cursor();
    {
        let s = h.state().state();
        let expected: std::collections::BTreeSet<FrameId> = front.iter().copied().collect();
        assert_eq!(s.selection.frames, expected, "box selection must skip hidden frames");
        assert!(s.selection.joints.iter().all(|&j| s.model.joints[j].position[1] == 0.0), "box selection picked hidden joints");
    }
    // Hide the selected roof beams, then show everything again.
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.selection.frames = frames_where(&m, |a, b| a[1] == 0.0 && b[1] == 0.0 && a[2] == 10.5 && b[2] == 10.5).into_iter().collect();
    }
    menu(&mut h, "View", "Hide selection");
    assert!(h.state().state().selection.is_empty());
    let img = shot(&mut h, "views_06_hide_selection");
    assert!(is_background(&h, &img, frame_mid(&h, front_beam(&m, 10.5))), "a hidden roof beam is drawn");
    menu(&mut h, "View", "Show all");
    assert!(h.state().state().visibility.is_empty());

    // Show only storey 2 (3.5 .. 7 m), in wireframe with labels.
    {
        let s = h.state_mut().state_mut();
        let set = storey_objects(&s.model, 2);
        let model = s.model.clone();
        s.visibility.show_only(&model, &set);
        s.display_mode = DisplayMode::Wireframe;
        s.display.frame_labels = true;
    }
    let img = shot(&mut h, "views_07_show_only_storey");
    assert!(is_background(&h, &img, frame_mid(&h, front_beam(&m, 10.5))), "the roof is drawn in the storey view");
    {
        let s = h.state_mut().state_mut();
        s.display.frame_labels = false;
        s.display_mode = DisplayMode::Extruded;
        s.visibility.show_all();
        s.view = ViewPlane::ElevationXZ(0);
        s.fit_requested = true;
    }
    // Show only the plane of the elevation, in 3D.
    h.run_steps(2);
    menu(&mut h, "View", "Show only this plane in 3D");
    {
        let s = h.state().state();
        assert_eq!(s.view, ViewPlane::ThreeD);
        assert_eq!(s.visibility.hidden_counts().1, m.frames.len() - front.len());
    }
    shot(&mut h, "views_08_plane_in_3d");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_views_saved_view_other_window() {
    let mut h = harness();
    set_model(&mut h, building(), DisplayMode::Extruded);
    assert_eq!(h.state().windows().len(), 2);
    // Window 1 (3D): a partial, clipped, labelled view.
    {
        let s = h.state_mut().state_mut();
        let model = s.model.clone();
        let set = storey_objects(&model, 3);
        let mut keep = set.clone();
        keep.frames.extend(storey_objects(&model, 2).frames);
        s.visibility.show_only(&model, &keep);
        s.clip.planes[1] = ClipPlane { enabled: true, axis: 0, value: 13.0, keep_above: false };
        s.camera.set_view(-40.0, 35.0);
        s.camera.perspective = true;
        s.display.section_labels = true;
        s.fit_requested = true;
    }
    h.run_steps(3);
    menu(&mut h, "View", "Save view…");
    h.get_by_label("OK").click();
    h.run_steps(2);
    let saved = h.state().state().saved_views.clone();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name, "View 1");
    shot(&mut h, "views_09_saved_view_source");

    // Window 2 (plan) restores it from the manager.
    {
        let (w, s) = h.state_mut().windows_mut();
        w.activate(s, 1);
        s.display.section_labels = false;
    }
    h.run_steps(2);
    assert_eq!(h.state().state().view, ViewPlane::Plan(3));
    menu(&mut h, "View", "Manage saved views…");
    shot(&mut h, "views_10_saved_views_manager");
    h.get_by_label("Restore").click();
    h.run_steps(3);
    {
        let app = h.state();
        let s = app.state();
        assert_eq!(app.windows().active, 1);
        assert_eq!(s.view, ViewPlane::ThreeD);
        assert_eq!(s.camera, saved[0].camera);
        assert_eq!(s.clip, saved[0].clip);
        assert_eq!(s.visibility, saved[0].visibility);
        assert!(s.display.section_labels);
        // Window 1 kept its own view.
        let (vis, clip) = app.windows().view_masks(s, 0);
        assert_eq!(vis, &saved[0].visibility);
        assert_eq!(clip, &saved[0].clip);
        assert!(app.windows().title(s, 1).starts_with("3D View"));
    }
    h.get_by_label("Close window").click();
    h.run_steps(2);
    shot(&mut h, "views_11_saved_view_restored");
    // Rename and delete in the manager.
    menu(&mut h, "View", "Manage saved views…");
    h.state_mut().state_mut().saved_views[0].name = "Upper storeys".into();
    h.run_steps(2);
    shot(&mut h, "views_12_manager_renamed");
    h.get_by_label("Delete").click();
    h.run_steps(2);
    assert!(h.state().state().saved_views.is_empty());
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_views_picking_ignores_clipped() {
    let mut h = harness();
    one_window(&mut h);
    for mode in [DisplayMode::Wireframe, DisplayMode::Extruded] {
        set_model(&mut h, building(), mode);
        let m = h.state().state().model.clone();
        let roof = front_beam(&m, 10.5);
        // Without clipping the click selects the roof beam.
        let pos = frame_mid(&h, roof);
        click(&mut h, pos);
        assert!(h.state().state().selection.frames.contains(&roof), "{mode:?}: the roof beam is not pickable to begin with");
        h.state_mut().state_mut().selection.clear();
        // A clip plane below the roof: the same click no longer selects it.
        h.state_mut().state_mut().clip = ClipState { planes: [ClipPlane { enabled: true, axis: 2, value: 8.75, keep_above: false }, ClipPlane::default(), ClipPlane::default()], ..Default::default() };
        h.run_steps(2);
        click(&mut h, pos);
        let sel = h.state().state().selection.clone();
        assert!(!sel.frames.contains(&roof), "{mode:?}: a clipped beam was picked");
        h.state_mut().state_mut().selection.clear();
        // Box selection of the whole window skips the clipped roof.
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
        {
            let s = h.state().state();
            assert!(!s.selection.frames.is_empty());
            for &f in &s.selection.frames {
                let (a, b) = s.model.frame_endpoints(f);
                assert!(a[2].min(b[2]) < 8.75, "{mode:?}: box selection picked clipped frame {f:?}");
            }
            assert!(s.selection.joints.iter().all(|&j| s.model.joints[j].position[2] < 8.75), "{mode:?}: box selection picked clipped joints");
        }
        h.remove_cursor();
        // Hidden objects are not pickable either.
        let level7 = front_beam(&m, 7.0);
        {
            let s = h.state_mut().state_mut();
            s.selection.clear();
            s.clip = ClipState::default();
            let model = s.model.clone();
            let sel = keystone_app::state::Selection { frames: [level7].into_iter().collect(), ..Default::default() };
            s.visibility.hide_selection(&model, &sel);
        }
        h.run_steps(2);
        let pos7 = frame_mid(&h, level7);
        click(&mut h, pos7);
        assert!(!h.state().state().selection.frames.contains(&level7), "{mode:?}: a hidden beam was picked");
        if mode == DisplayMode::Extruded {
            h.state_mut().state_mut().clip.planes[0] = ClipPlane { enabled: true, axis: 2, value: 8.75, keep_above: false };
            h.hover_at(pos);
            h.run_steps(3);
            shot(&mut h, "views_13_picking_clipped");
        }
        h.remove_cursor();
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.visibility.show_all();
        s.clip = ClipState::default();
    }
}
