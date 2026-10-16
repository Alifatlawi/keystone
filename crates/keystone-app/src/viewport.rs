//! The model view: drawing, navigation, picking and the drawing tools.

use crate::render::picking::{ObjectRef, PickMode, PickScene};
use crate::render::{self, Gfx, GridLine, SceneResults, ViewColors, ViewParams};
use crate::state::*;
use crate::views::{ClipState, ViewFilter};
use eframe::egui::{self, Align2, Color32, FontId, Mesh, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use keystone_core::*;
use keystone_io::tables::fmt_num;
use keystone_solver::element::{Mat3, local_axes};
use keystone_solver::shell::{RESULTANT_LABELS, shell_axes};
use keystone_solver::{FORCE_LABELS, StaticResult};
use std::collections::HashMap;

/// An object under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
}

/// What happened in a model window this frame (handled by the workbench).
#[derive(Debug, Default, Clone, Copy)]
pub struct TileEvents {
    /// A pointer button went down in the window (activates it).
    pub pressed: bool,
    /// Right-click (not a drag) at a position, on an object or on empty space.
    pub context: Option<(Pos2, Option<Picked>)>,
    /// The pointer is over the window.
    pub hovered: bool,
}

/// What the picking geometry was built for: model revision, view plane, and the
/// visibility and clipping keys of the window.
type PickKey = (u64, ViewPlane, (u64, u64), u64);

#[derive(Default)]
pub struct Viewport {
    box_start: Option<Pos2>,
    last_rect: Option<Rect>,
    /// Picking geometry for (model revision, view plane, visibility and clipping).
    pick: Option<(PickKey, PickScene)>,
    /// Snap candidates (drawing aids).
    pub(crate) snap: crate::drawing::SnapCache,
}

/// Picking hit-test tolerance for centre lines, in pixels.
const PICK_PIXELS: f64 = 6.0;

impl Viewport {
    /// Picking geometry of the objects shown in the current view (hidden objects
    /// and objects wholly outside the clip region are left out).
    fn pick_scene(&mut self, state: &State) -> &PickScene {
        let filter = ViewFilter::of(state);
        let key = (state.model_rev, state.view, filter.key(), scene_style(state).key());
        if self.pick.as_ref().is_none_or(|(k, _)| *k != key) {
            let model = &state.model;
            let (view, tol) = (state.view, model.merge_tolerance());
            let inside = |p: [f64; 3]| view.contains(&model.grid, p, tol);
            let scene = PickScene::from_model_where(model, |o| match o {
                ObjectRef::Frame(f) => {
                    let (a, b) = model.frame_endpoints(f);
                    state.display.show_frames && inside(a) && inside(b) && filter.frame(f, a, b)
                }
                ObjectRef::Area(a) => {
                    let pts = model.area_points(a);
                    state.display.show_areas && pts.iter().all(|p| inside(*p)) && filter.area(a, &pts)
                }
            });
            self.pick = Some((key, scene));
        }
        &self.pick.as_ref().expect("pick scene").1
    }
}

/// The classes shown and the colour mode (Display options), for the GPU scene.
fn scene_style(state: &State) -> render::mesh_builder::SceneStyle {
    let d = &state.display;
    let frame_colors = crate::design_ui::display::current_colors(state);
    render::mesh_builder::SceneStyle { colors: d.color_mode, frames: d.show_frames, areas: d.show_areas, frame_colors }
}

/// Frame or area under the pointer ray. Solid views pick the nearest visible
/// solid (falling back to a centre-line tolerance for thin members); wireframe
/// views prefer frames within the pixel tolerance, then areas. With clipping
/// the ray starts where it enters the clip region and hits beyond it are ignored.
fn pick_object(pick: &PickScene, ray: &crate::camera::Ray, scale: f64, solid: bool, clip: &ClipState) -> Option<ObjectRef> {
    let radius = PICK_PIXELS / scale.max(1e-9);
    let (ray, reach) = clip.clip_ray(ray)?;
    let ray = &ray;
    let within = |h: Option<(ObjectRef, f64)>| h.filter(|h| h.1 <= reach + radius);
    let is_frame = |o: ObjectRef| matches!(o, ObjectRef::Frame(_));
    let is_area = |o: ObjectRef| matches!(o, ObjectRef::Area(_));
    let hit = if solid {
        within(pick.ray_pick(ray, PickMode::Solid)).or_else(|| within(pick.ray_pick_where(ray, PickMode::Wire { radius }, is_frame)))
    } else {
        within(pick.ray_pick_where(ray, PickMode::Wire { radius }, is_frame)).or_else(|| within(pick.ray_pick_where(ray, PickMode::Wire { radius }, is_area)))
    };
    hit.map(|h| h.0)
}

struct Palette {
    background: Color32,
    grid: Color32,
    grid_text: Color32,
    joint: Color32,
    support: Color32,
    selected: Color32,
    text: Color32,
    faint: Color32,
    deformed: Color32,
    positive: Color32,
    negative: Color32,
    load: Color32,
}

/// Relative luminance (0..1) of an sRGB colour.
pub(crate) fn luminance(c: Color32) -> f32 {
    let l = egui::Rgba::from(c);
    0.2126 * l.r() + 0.7152 * l.g() + 0.0722 * l.b()
}

impl Palette {
    /// Colours that contrast with the window background.
    fn new(background: Color32) -> Self {
        let mut p = Self::preset(luminance(background) < 0.25);
        p.background = background;
        p
    }

    fn preset(dark: bool) -> Self {
        if dark {
            Self {
                background: Color32::BLACK,
                grid: Color32::from_rgb(62, 72, 88),
                grid_text: Color32::from_rgb(140, 158, 182),
                joint: Color32::from_rgb(200, 205, 215),
                support: Color32::from_rgb(90, 200, 120),
                selected: Color32::from_rgb(255, 160, 40),
                text: Color32::from_rgb(220, 225, 232),
                faint: Color32::from_rgb(70, 80, 95),
                deformed: Color32::from_rgb(255, 214, 90),
                positive: Color32::from_rgba_unmultiplied(80, 150, 255, 120),
                negative: Color32::from_rgba_unmultiplied(255, 90, 90, 120),
                load: Color32::from_rgb(255, 120, 200),
            }
        } else {
            Self {
                background: Color32::from_rgb(250, 251, 253),
                grid: Color32::from_rgb(214, 220, 230),
                grid_text: Color32::from_rgb(90, 105, 130),
                joint: Color32::from_rgb(40, 45, 55),
                support: Color32::from_rgb(20, 140, 70),
                selected: Color32::from_rgb(230, 110, 0),
                text: Color32::from_rgb(25, 30, 40),
                faint: Color32::from_rgb(190, 198, 210),
                deformed: Color32::from_rgb(200, 120, 0),
                positive: Color32::from_rgba_unmultiplied(40, 110, 230, 110),
                negative: Color32::from_rgba_unmultiplied(220, 50, 50, 110),
                load: Color32::from_rgb(200, 30, 140),
            }
        }
    }
}

const SECTION_COLORS: [Color32; 8] = [
    Color32::from_rgb(86, 156, 214),
    Color32::from_rgb(78, 201, 176),
    Color32::from_rgb(197, 134, 192),
    Color32::from_rgb(220, 160, 90),
    Color32::from_rgb(160, 200, 90),
    Color32::from_rgb(230, 110, 110),
    Color32::from_rgb(120, 140, 230),
    Color32::from_rgb(200, 190, 100),
];

pub(crate) fn section_color(id: SectionId) -> Color32 {
    SECTION_COLORS[id.0 as usize % SECTION_COLORS.len()]
}

const SHELL_COLORS: [Color32; 6] = [
    Color32::from_rgb(185, 160, 110),
    Color32::from_rgb(120, 150, 175),
    Color32::from_rgb(130, 175, 135),
    Color32::from_rgb(170, 135, 160),
    Color32::from_rgb(110, 165, 165),
    Color32::from_rgb(175, 130, 115),
];

pub(crate) fn shell_color(id: ShellSectionId) -> Color32 {
    SHELL_COLORS[id.0 as usize % SHELL_COLORS.len()]
}

fn unpack(c: u32) -> Color32 {
    let [r, g, b, _] = c.to_le_bytes();
    Color32::from_rgb(r, g, b)
}

/// Wireframe colour of a frame in the current colour mode.
fn frame_color(state: &State, id: FrameId) -> Color32 {
    if let Some(c) = crate::design_ui::display::frame_color(state, id) {
        return c;
    }
    match state.display.color_mode {
        ColorMode::Section => section_color(state.model.frames[id].section),
        mode => render::mesh_builder::frame_color(&state.model, id, mode).map_or(Color32::GRAY, unpack),
    }
}

/// Wireframe colour of an area in the current colour mode.
fn area_color(state: &State, id: AreaId) -> Color32 {
    match state.display.color_mode {
        ColorMode::Section => shell_color(state.model.areas[id].section),
        mode => render::mesh_builder::area_color(&state.model, id, mode).map_or(Color32::GRAY, unpack),
    }
}

struct AreaGeom {
    id: AreaId,
    pts: Vec<[f64; 3]>,
    screen: Vec<Pos2>,
}

impl AreaGeom {
    fn centroid3(&self) -> [f64; 3] {
        let n = self.pts.len() as f64;
        let mut c = [0.0; 3];
        for p in &self.pts {
            c = add(c, *p, 1.0 / n);
        }
        c
    }

    fn centroid(&self) -> Pos2 {
        let n = self.screen.len() as f32;
        let sum = self.screen.iter().fold(Vec2::ZERO, |acc, p| acc + p.to_vec2());
        (sum / n).to_pos2()
    }
}

/// Triangles of a 3- or 4-sided polygon, choosing the diagonal that keeps a
/// concave quad inside its outline.
fn polygon_triangles(pts: &[Pos2]) -> Vec<[usize; 3]> {
    if pts.len() != 4 {
        return (1..pts.len().saturating_sub(1)).map(|k| [0, k, k + 1]).collect();
    }
    let cross = |a: usize, b: usize, c: usize| (pts[b] - pts[a]).x * (pts[c] - pts[a]).y - (pts[b] - pts[a]).y * (pts[c] - pts[a]).x;
    if cross(0, 1, 2) * cross(0, 2, 3) >= 0.0 { vec![[0, 1, 2], [0, 2, 3]] } else { vec![[1, 2, 3], [1, 3, 0]] }
}

fn fill_polygon(painter: &egui::Painter, pts: &[Pos2], color: Color32) {
    let mut mesh = Mesh::default();
    for t in polygon_triangles(pts) {
        tri(&mut mesh, pts[t[0]], pts[t[1]], pts[t[2]], color);
    }
    painter.add(Shape::mesh(mesh));
}

struct FrameGeom {
    id: FrameId,
    a: [f64; 3],
    b: [f64; 3],
    sa: Pos2,
    sb: Pos2,
}

fn add(a: [f64; 3], b: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Draws one model window into `area` and handles its navigation, picking and
/// drawing tools. `key` identifies the window (GPU target, widget ids); `active`
/// is true for the window whose fields are checked out into `state`.
pub fn show(ui: &mut Ui, state: &mut State, vp: &mut Viewport, gfx: Option<&mut Gfx>, key: u32, area: Rect, active: bool) -> TileEvents {
    let response = ui.interact(area, ui.scope_id().with(("model_window", key)), Sense::click_and_drag());
    let painter = ui.painter_at(area);
    let mut events = TileEvents {
        pressed: (response.hovered() || response.is_pointer_button_down_on()) && ui.input(|i| i.pointer.any_pressed()),
        hovered: response.hovered(),
        ..Default::default()
    };
    let ppp = ui.ctx().pixels_per_point();
    let want_solid = state.display_mode == DisplayMode::Extruded && gfx.is_some();
    let flying = state.flying && active;
    // The offscreen image must sit on whole pixels so the overlays line up.
    let rect = if want_solid { render::pixel_aligned(response.rect, ppp) } else { response.rect };
    let pal = Palette::new(state.background);
    // Filled in once we know whether the hardware view rendered.
    let background = painter.add(Shape::Noop);
    let tol = state.model.merge_tolerance();

    // ---- navigation -------------------------------------------------------------------
    if state.fit_requested || vp.last_rect.is_none() {
        fit(state, rect);
        state.fit_requested = false;
    }
    vp.last_rect = Some(rect);
    state.viewport_rect = rect;
    if response.hovered() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        if flying {
            if scroll != 0.0 {
                state.fly_speed = (state.fly_speed * (scroll as f64 * 0.003).exp()).clamp(0.05, 1.0e4);
            }
        } else if let Some(hp) = response.hover_pos() {
            if scroll != 0.0 {
                state.camera.zoom_at(rect, hp, (scroll as f64 * 0.0018).exp());
            }
            if zoom != 1.0 {
                state.camera.zoom_at(rect, hp, zoom as f64);
            }
        }
    }
    if response.dragged_by(PointerButton::Middle) {
        let d = response.drag_delta();
        state.camera.pan(d.x, d.y);
    }
    if response.dragged_by(PointerButton::Secondary) {
        let d = response.drag_delta();
        if flying {
            state.camera.fly_look(rect, d.x, d.y);
        } else if state.view == ViewPlane::ThreeD {
            state.camera.orbit(d.x, d.y);
        } else {
            state.camera.pan(d.x, d.y);
        }
    }

    let cam = state.camera;
    let project = |p: [f64; 3]| cam.project(rect, p);
    // Overlays skip anything at or behind the eye (fly-through / perspective).
    let in_front = |p: [f64; 3]| cam.depth(rect, p) >= cam.near_depth(rect);
    let model = &state.model;
    let view = state.view;
    // Partial view and clipping of this window (also applied by the GPU view).
    let filter = ViewFilter::of(state);
    let clip = state.clip;

    // ---- visible geometry -------------------------------------------------------------
    // Frames wholly in front of the eye get overlays; the others are only drawn
    // as clipped centre lines in the wireframe.
    let mut clipped_frames: Vec<(FrameId, Pos2, Pos2)> = Vec::new();
    let frames: Vec<FrameGeom> = model
        .frames
        .iter()
        .filter_map(|(id, _)| {
            if !state.display.show_frames {
                return None;
            }
            let (a, b) = model.frame_endpoints(id);
            if !(view.contains(&model.grid, a, tol) && view.contains(&model.grid, b, tol)) || !filter.frame(id, a, b) {
                return None;
            }
            if in_front(a) && in_front(b) {
                return Some(FrameGeom { id, a, b, sa: project(a), sb: project(b) });
            }
            let (a, b) = clip.clip_segment(a, b).unwrap_or((a, b));
            if let Some((sa, sb)) = cam.project_segment(rect, a, b) {
                clipped_frames.push((id, sa, sb));
            }
            None
        })
        .collect();
    let joints: Vec<(JointId, Pos2)> = model
        .joints
        .iter()
        .filter(|(id, j)| view.contains(&model.grid, j.position, tol) && in_front(j.position) && filter.joint(*id, j.position))
        .map(|(id, j)| (id, project(j.position)))
        .collect();
    let areas: Vec<AreaGeom> = model
        .areas
        .ids()
        .filter(|_| state.display.show_areas)
        .filter_map(|id| {
            let pts = model.area_points(id);
            (pts.len() >= 3 && pts.iter().all(|p| view.contains(&model.grid, *p, tol) && in_front(*p)) && filter.area(id, &pts))
                .then(|| AreaGeom { id, screen: pts.iter().map(|p| project(*p)).collect(), pts })
        })
        .collect();

    // ---- hover picking ----------------------------------------------------------------
    let hover = response.hover_pos();
    let hovered_joint = hover.and_then(|h| {
        joints
            .iter()
            .map(|(id, p)| (*id, p.distance(h)))
            .filter(|(_, d)| *d < 8.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    });
    let hovered_object = match (hovered_joint, hover) {
        (None, Some(h)) => pick_object(vp.pick_scene(state), &cam.ray(rect, h), cam.scale, want_solid, &clip),
        _ => None,
    };
    let hovered_frame = match hovered_object {
        Some(ObjectRef::Frame(f)) => Some(f),
        _ => None,
    };
    let hovered_area = match hovered_object {
        Some(ObjectRef::Area(a)) => Some(a),
        _ => None,
    };

    // ---- hardware view ----------------------------------------------------------------
    let results = state.results.clone();
    let result_view = if results.is_some() { state.result_view } else { ResultView::None };
    let time = ui.input(|i| i.time);
    let amplitude = if state.display.animate && matches!(result_view, ResultView::Mode(..)) {
        ui.ctx().request_repaint();
        (time * std::f64::consts::TAU * 0.6).sin()
    } else {
        1.0
    };
    let design_view = crate::design_ui::display_active(state);
    let contour_data = match (&results, result_view) {
        (Some(res), ResultView::AreaForces(src, comp)) => res.envelope(src).and_then(|(max, _)| contour_values(state, &areas, max, comp)),
        _ => None,
    };
    let solid_image = match gfx {
        Some(gfx) if want_solid => {
            let origin = render::scene_origin(model);
            let frame = cam.frame(rect, origin);
            let solid = match &results {
                Some(res) => solid_results(state, res, result_view, amplitude),
                None => SolidResults::default(),
            };
            let corner_values: Option<HashMap<AreaId, [f32; 4]>> = contour_data.as_ref().map(|(vals, _)| {
                areas
                    .iter()
                    .zip(vals)
                    .filter_map(|(a, v)| {
                        let v = v.as_ref().filter(|v| !v.is_empty())?;
                        Some((a.id, std::array::from_fn(|k| v[k.min(v.len() - 1)] as f32)))
                    })
                    .collect()
            });
            let results_key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (state.results_rev, format!("{result_view:?} {view:?}")).hash(&mut h);
                h.finish()
            };
            let tol = model.merge_tolerance();
            let lines = grid_lines(state);
            let params = ViewParams {
                model,
                model_rev: state.model_rev,
                selection: &state.selection,
                camera: &cam,
                frame: &frame,
                ppp,
                plane: view.coordinate(&model.grid).map(|(axis, v)| (axis, v, tol)),
                hover: hovered_object,
                colors: ViewColors { background: pal.background, grid: pal.grid, selected: pal.selected },
                grid: &lines,
                results: results.as_ref().map(|_| SceneResults { key: results_key, deform: solid.deform, contour: corner_values.as_ref() }),
                deform_scale: solid.scale,
                contour_range: contour_data.as_ref().map(|(_, range)| *range),
                // Design ratios: slabs and walls fade so the members stand out.
                fade: if design_view { [0.0, 0.6] } else { solid.fade },
                style: scene_style(state),
                visibility: &state.visibility,
                clip,
            };
            gfx.render_window(key, &params)
        }
        _ => None,
    };
    let solid = solid_image.is_some();
    painter.set(
        background,
        match solid_image {
            Some(tex) => Shape::image(tex, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE),
            None => Shape::rect_filled(rect, 0.0, pal.background),
        },
    );
    draw_grid(&painter, state, rect, &pal, !solid);
    draw_aid_underlay(&painter, state, rect, hover, active && !flying);
    if !solid {
        for (id, sa, sb) in &clipped_frames {
            let color = if result_view != ResultView::None { pal.faint } else { frame_color(state, *id) };
            painter.line_segment([*sa, *sb], Stroke::new(2.0, color));
        }
    }

    // ---- model / results drawing --------------------------------------------------------
    let showing_results = result_view != ResultView::None;
    let contours = matches!(result_view, ResultView::AreaForces(..));
    let mut placed_labels = Vec::new();
    let mut legend = None;
    if let (ResultView::AreaForces(_, comp), Some((values, range))) = (result_view, &contour_data) {
        if !solid {
            draw_contours(&painter, &areas, values, *range);
        }
        legend = Some((comp, *range));
    }

    for a in &areas {
        let area = &model.areas[a.id];
        let selected = state.selection.areas.contains(&a.id);
        let hovered = hovered_area == Some(a.id);
        let base = if showing_results || design_view { pal.faint } else { area_color(state, a.id) };
        // The part inside the clip region (the whole area without clipping).
        let shown: Vec<Pos2> = if clip.is_active() && !solid { clip.clip_polygon(&a.pts).into_iter().map(project).collect() } else { a.screen.clone() };
        if shown.len() < 3 {
            continue;
        }
        if !contours && !solid {
            let fill = if selected {
                pal.selected.gamma_multiply(0.35)
            } else {
                base.gamma_multiply(if hovered { 0.45 } else if showing_results { 0.18 } else { 0.28 })
            };
            fill_polygon(&painter, &shown, fill);
        }
        let mut outline = shown.clone();
        outline.push(shown[0]);
        if solid {
            // Drawn on the GPU.
        } else if selected {
            painter.add(Shape::dashed_line(&outline, Stroke::new(2.0, pal.selected), 8.0, 4.0));
        } else {
            painter.add(Shape::line(outline, Stroke::new(if hovered { 2.0 } else { 1.0 }, base)));
        }
        let mut label = String::new();
        if state.display.frame_labels {
            label.push_str(&area.name);
        }
        if state.display.section_labels {
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(model.shell_sections.name_of(area.section));
        }
        if !label.is_empty() {
            let (at, anchor) = if state.display.loads.is_some() && !showing_results {
                (a.centroid() + vec2(-6.0, -4.0), Align2::RIGHT_BOTTOM)
            } else {
                (a.centroid(), Align2::CENTER_CENTER)
            };
            text_no_overlap(&painter, &mut placed_labels, at, anchor, label, FontId::proportional(10.5), pal.grid_text);
        }
    }

    for f in &frames {
        let frame = &model.frames[f.id];
        let selected = state.selection.frames.contains(&f.id);
        let color = if showing_results { pal.faint } else { frame_color(state, f.id) };
        let width = if f.id == hovered_frame.unwrap_or(FrameId(0)) { 3.0 } else { 2.0 };
        // The part of the centre line inside the clip region.
        let (la, lb) = match clip.clip_segment(f.a, f.b) {
            Some((a, b)) if clip.is_active() => (project(a), project(b)),
            _ => (f.sa, f.sb),
        };
        if solid {
            // Drawn on the GPU.
        } else if selected {
            painter.add(Shape::dashed_line(&[la, lb], Stroke::new(3.0, pal.selected), 8.0, 4.0));
        } else {
            painter.line_segment([la, lb], Stroke::new(width, color));
        }
        if frame.releases.any() && !showing_results {
            let dir = (f.sb - f.sa).normalized();
            for (end, flags, base) in [(f.sa, frame.releases.i, 1.0f32), (f.sb, frame.releases.j, -1.0)] {
                if flags[4] || flags[5] {
                    painter.circle_stroke(end + dir * 9.0 * base, 3.0, Stroke::new(1.2, pal.text));
                }
            }
        }
        let mid = f.sa + (f.sb - f.sa) * 0.5;
        let mut label = String::new();
        if state.display.frame_labels {
            label.push_str(&frame.name);
        }
        if state.display.section_labels {
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(model.sections.name_of(frame.section));
        }
        if !label.is_empty() {
            painter.text(mid + vec2(0.0, -8.0), Align2::CENTER_BOTTOM, label, FontId::proportional(11.0), pal.text);
        }
        if state.display.local_axes {
            if let Some(rot) = local_axes(f.a, f.b, frame.angle) {
                let pm = lerp(f.a, f.b, 0.5);
                let size = 22.0 / cam.scale;
                let colors = [Color32::from_rgb(230, 70, 70), Color32::from_rgb(70, 200, 90), Color32::from_rgb(80, 140, 255)];
                for (k, c) in colors.into_iter().enumerate() {
                    let axis = [rot[(k, 0)], rot[(k, 1)], rot[(k, 2)]];
                    let tip = project(add(pm, axis, size));
                    painter.arrow(project(pm), tip - project(pm), Stroke::new(1.5, c));
                }
            }
        }
    }

    if design_view {
        let lines: Vec<(FrameId, Pos2, Pos2)> = frames.iter().map(|f| (f.id, f.sa, f.sb)).collect();
        let colors = crate::design_ui::display::OverlayColors { text: pal.text, background: pal.background, frame: pal.grid };
        crate::design_ui::display::draw_overlay(&painter, state, &lines, rect, &colors);
    }

    if state.display.show_joints || !state.selection.joints.is_empty() {
        for (id, p) in &joints {
            let joint = &model.joints[*id];
            let selected = state.selection.joints.contains(id);
            let r = if Some(*id) == hovered_joint { 4.5 } else { 3.0 };
            if state.display.show_joints || selected {
                painter.circle_filled(*p, r, if selected { pal.selected } else { pal.joint });
            }
            if state.display.show_supports {
                draw_support(&painter, *p, joint, &pal);
            }
            if state.display.joint_labels {
                painter.text(*p + vec2(5.0, -5.0), Align2::LEFT_BOTTOM, &joint.name, FontId::proportional(11.0), pal.grid_text);
            }
        }
    } else {
        for (id, p) in joints.iter().filter(|_| state.display.show_supports) {
            draw_support(&painter, *p, &model.joints[*id], &pal);
        }
    }

    if let Some(pattern) = state.display.loads.filter(|_| !showing_results) {
        draw_loads(&painter, state, pattern, &frames, &areas, rect, &pal);
    }

    if let Some(res) = &results {
        match result_view {
            ResultView::None => {}
            ResultView::Deformed(src) => {
                if let Some((max, min)) = res.envelope(src) {
                    let scale = deformation_scale(state, max, min) * state.display.scale as f64;
                    if !solid {
                        draw_deformed(&painter, state, &frames, &areas, max, scale, &cam, rect, Stroke::new(2.0, pal.deformed));
                    }
                    if max != min {
                        draw_deformed(&painter, state, &frames, &areas, min, scale, &cam, rect, Stroke::new(1.5, pal.positive.to_opaque()));
                    }
                }
            }
            ResultView::Mode(case, k) => {
                if let Some(mode) = res.modal(case).and_then(|m| m.modes.get(k)) {
                    let scale = deformation_scale(state, &mode.shape, &mode.shape) * state.display.scale as f64 * amplitude;
                    if !solid {
                        draw_deformed(&painter, state, &frames, &areas, &mode.shape, scale, &cam, rect, Stroke::new(2.0, pal.deformed));
                    }
                }
            }
            ResultView::Forces(src, comp) => {
                if let Some((max, min)) = res.envelope(src) {
                    draw_diagrams(&painter, state, &frames, max, min, comp, &cam, rect, &pal);
                }
            }
            ResultView::Reactions(src) => {
                if let Some((max, _)) = res.envelope(src) {
                    draw_reactions(&painter, state, max, &cam, rect, &pal);
                }
            }
            ResultView::AreaForces(..) => {
                if let Some((comp, (lo, hi))) = legend {
                    draw_legend(&painter, state, rect, comp, lo, hi, &pal);
                }
            }
        }
    }

    if clip.is_active() {
        draw_clip_outlines(&painter, state, rect);
    }

    // ---- interaction --------------------------------------------------------------------
    let drawing = is_drawing(state) && !flying;
    let snap = locate_aid(state, vp, &response, rect, hover, drawing);
    if response.hovered() {
        state.cursor = hover.and_then(|h| match view {
            ViewPlane::ThreeD => snap.or_else(|| crate::drawing::free_point(state, rect, h)),
            _ => plane_point(state, rect, h),
        });
    }
    if let Some(p) = snap {
        let sp = project(p);
        if let (Tool::DrawFrame, Some(from)) = (state.tool, state.draw_from) {
            painter.add(Shape::dashed_line(&[project(from), sp], Stroke::new(1.5, pal.selected), 6.0, 4.0));
        }
        draw_aid_feedback(&painter, state, rect, hover);
        if state.tool == Tool::DrawArea {
            let n = state.area_draft.len();
            state.status.push_str(&format!(" — area corner {} of 3-4", n + 1));
            if n >= 3 {
                state.status.push_str(" (right-click or Enter to finish)");
            }
        }
    } else if state.tool == Tool::DrawFrame && state.draw_from.is_some() {
        if let (Some(from), Some(h)) = (state.draw_from, hover) {
            painter.add(Shape::dashed_line(&[project(from), h], Stroke::new(1.0, pal.faint), 6.0, 4.0));
        }
    }

    if state.tool == Tool::DrawArea && !state.area_draft.is_empty() {
        let mut pts: Vec<Pos2> = state.area_draft.iter().map(|p| project(*p)).collect();
        if let Some(h) = snap.map(project).or(hover) {
            pts.push(h);
        }
        if pts.len() >= 3 {
            fill_polygon(&painter, &pts, pal.selected.gamma_multiply(0.15));
        }
        let mut outline = pts.clone();
        outline.push(pts[0]);
        painter.add(Shape::dashed_line(&outline, Stroke::new(1.5, pal.selected), 6.0, 4.0));
        for p in &pts[..state.area_draft.len()] {
            painter.circle_filled(*p, 3.5, pal.selected);
        }
    }

    // Right-click ends a frame chain or finishes an area; otherwise it asks for
    // the information window (on an object) or the context menu (empty space).
    let picking = state.aids.picking.is_some() && !flying;
    let chain_active = picking || (state.tool == Tool::DrawFrame && state.draw_from.is_some()) || (state.tool == Tool::DrawArea && !state.area_draft.is_empty());
    if response.secondary_clicked() && !chain_active && !flying {
        let picked = hovered_joint.map(Picked::Joint).or(hovered_frame.map(Picked::Frame)).or(hovered_area.map(Picked::Area));
        events.context = response.interact_pointer_pos().or(hover).map(|p| (p, picked));
    }
    let tool = if flying {
        None
    } else if picking {
        pick_clicks(state, &response, snap);
        None
    } else {
        Some(state.tool)
    };
    match tool {
        None => {}
        Some(Tool::Select) => {
            if response.drag_started_by(PointerButton::Primary) {
                vp.box_start = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
            }
            if let (Some(start), Some(now)) = (vp.box_start, response.interact_pointer_pos().or(hover)) {
                let r = Rect::from_two_pos(start, now);
                let crossing = now.x < start.x;
                if crossing {
                    for s in Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, pal.selected), 5.0, 3.0) {
                        painter.add(s);
                    }
                } else {
                    painter.rect_stroke(r, 0.0, Stroke::new(1.0, pal.selected), StrokeKind::Inside);
                }
                if response.drag_stopped_by(PointerButton::Primary) {
                    let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    if !additive {
                        state.selection.clear();
                    }
                    for (id, p) in &joints {
                        if r.contains(*p) {
                            state.selection.joints.insert(*id);
                        }
                    }
                    let picked = vp.pick_scene(state).box_select(r, |p| cam.project_checked(rect, p.to_array()), crossing);
                    for o in picked {
                        match o {
                            ObjectRef::Frame(f) => state.selection.frames.insert(f),
                            ObjectRef::Area(a) => state.selection.areas.insert(a),
                        };
                    }
                    vp.box_start = None;
                }
            }
            if response.clicked_by(PointerButton::Primary) {
                let toggle = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                if !toggle {
                    state.selection.clear();
                }
                if let Some(j) = hovered_joint {
                    if !state.selection.joints.insert(j) {
                        state.selection.joints.remove(&j);
                    }
                } else if let Some(f) = hovered_frame {
                    if !state.selection.frames.insert(f) {
                        state.selection.frames.remove(&f);
                    }
                } else if let Some(a) = hovered_area {
                    if !state.selection.areas.insert(a) {
                        state.selection.areas.remove(&a);
                    }
                }
            }
        }
        Some(Tool::DrawFrame) => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    crate::drawing::place_point(state, p);
                }
            }
            if response.secondary_clicked() {
                state.draw_from = None;
            }
        }
        Some(Tool::DrawJoint) => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    crate::drawing::place_point(state, p);
                }
            }
        }
        Some(Tool::DrawArea) => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    crate::drawing::place_point(state, p);
                }
            }
            if response.secondary_clicked() {
                if state.area_draft.len() >= 3 {
                    state.finish_area();
                } else {
                    state.area_draft.clear();
                }
            }
        }
    }

    // ---- hover tooltip ------------------------------------------------------------------
    if state.tool == Tool::Select && vp.box_start.is_none() && !flying && state.aids.picking.is_none() {
        let tip = tooltip_text(state, hovered_joint, hovered_frame, hovered_area, None);
        if let Some(text) = tip {
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(egui::RichText::new(text).monospace().size(11.5));
            });
        }
    }

    // Result caption (the view itself is named in the window title bar).
    if let Some(text) = caption(state) {
        painter.text(rect.left_top() + vec2(10.0, 8.0), Align2::LEFT_TOP, text, FontId::proportional(13.0), pal.grid_text);
    }
    if flying {
        let text = format!(
            "Fly-through: W/S forward/back, A/D sideways, Q/E down/up, right-drag to look, wheel: speed ({} m/s), Esc to leave",
            fmt_num(state.fly_speed)
        );
        let galley = painter.layout(text, FontId::proportional(12.0), pal.text, rect.width() - 24.0);
        let at = rect.center_bottom() + vec2(-galley.size().x / 2.0, -galley.size().y - 12.0);
        painter.rect_filled(Rect::from_min_size(at, galley.size()).expand(5.0), 4.0, pal.background.gamma_multiply(0.85));
        painter.galley(at, galley, pal.text);
    }
    draw_axes_triad(&painter, rect, &cam);
    events
}

/// Exact intersection of the pointer ray with the plane of a 2D view.
fn plane_point(state: &State, rect: Rect, h: Pos2) -> Option<[f64; 3]> {
    let (axis, value) = state.view.coordinate(&state.model.grid)?;
    let ray = state.camera.ray(rect, h);
    if ray.dir[axis].abs() < 1e-12 {
        return None;
    }
    let t = (value - ray.origin[axis]) / ray.dir[axis];
    let mut p = ray.at(t).to_array();
    p[axis] = value;
    Some(p)
}

fn fit(state: &mut State, rect: Rect) {
    if let Some((yaw, pitch)) = state.view.camera_angles() {
        state.camera.set_view(yaw, pitch);
    }
    let tol = state.model.merge_tolerance();
    let g = &state.model.grid;
    let mut pts: Vec<[f64; 3]> = state
        .model
        .joints
        .values()
        .map(|j| j.position)
        .filter(|p| state.view.contains(g, *p, tol))
        .collect();
    pts.extend(grid_points(state));
    // Leave room for the grid-line extensions, bubbles and level labels.
    let (lo, hi) = state.model.bounds();
    let e = grid_extension(keystone_core::distance(lo, hi).max(1.0)) * 1.6;
    let snapshot = pts.clone();
    for p in snapshot {
        for k in 0..3 {
            let mut a = p;
            a[k] -= e;
            let mut b = p;
            b[k] += e;
            pts.push(a);
            pts.push(b);
        }
    }
    state.camera.fit(rect, &pts);
}

fn grid_extension(model_size: f64) -> f64 {
    0.06 * model_size
}

pub(crate) fn grid_points(state: &State) -> Vec<[f64; 3]> {
    let g = &state.model.grid;
    let tol = state.model.merge_tolerance();
    let or0 = |v: &Vec<f64>| if v.is_empty() { vec![0.0] } else { v.clone() };
    let (xs, ys, zs) = (or0(&g.x), or0(&g.y), or0(&g.z));
    let mut out = Vec::with_capacity(xs.len() * ys.len() * zs.len());
    for &x in &xs {
        for &y in &ys {
            for &z in &zs {
                let p = [x, y, z];
                if state.view.contains(g, p, tol) {
                    out.push(p);
                }
            }
        }
    }
    out
}

// ---- drawing aids (snapping, work plane, guide lines: see `crate::drawing`) ----------------

/// True when clicks in a model window place points (a drawing tool or point picking).
fn is_drawing(state: &State) -> bool {
    matches!(state.tool, Tool::DrawFrame | Tool::DrawJoint | Tool::DrawArea) || state.aids.picking.is_some()
}

/// The drawing point under the pointer (snapped, on the work plane, or held by
/// Shift); remembered in `state.aids` for the hovered window.
fn locate_aid(state: &mut State, vp: &mut Viewport, response: &egui::Response, rect: Rect, hover: Option<Pos2>, drawing: bool) -> Option<[f64; 3]> {
    let navigating = response.dragged_by(PointerButton::Middle) || response.dragged_by(PointerButton::Secondary);
    let shift = response.ctx.input(|i| i.modifiers.shift);
    let hit = match hover {
        Some(h) if drawing && !navigating => crate::drawing::locate(state, &mut vp.snap, rect, h, shift),
        _ => None,
    };
    if response.hovered() {
        state.aids.last_hit = hit;
        let from = crate::drawing::previous_point(state);
        state.aids.direction = match (hit, from) {
            (Some(hit), Some(from)) => (glam::DVec3::from_array(hit.point) - glam::DVec3::from_array(from)).try_normalize().map(|d| d.to_array()),
            _ => None,
        };
        if let Some(hit) = &hit {
            state.status = crate::drawing::status_text(state, hit);
        }
    }
    hit.map(|h| h.point)
}

/// Guide lines (every window) and the work plane (active 3D window while drawing), under the model.
fn draw_aid_underlay(painter: &egui::Painter, state: &State, rect: Rect, hover: Option<Pos2>, active: bool) {
    crate::drawing::paint_guides(painter, state, rect);
    if active && is_drawing(state) {
        crate::drawing::paint_work_plane(painter, state, rect, hover);
    }
}

/// Snap marker, label and length readout at the pointer.
fn draw_aid_feedback(painter: &egui::Painter, state: &State, rect: Rect, hover: Option<Pos2>) {
    if let (Some(hit), Some(h)) = (state.aids.last_hit, hover) {
        crate::drawing::paint_feedback(painter, state, rect, &hit, h);
    }
}

/// Clicks while picking points for a guide line or the work plane; right-click cancels.
fn pick_clicks(state: &mut State, response: &egui::Response, snap: Option<[f64; 3]>) {
    if response.clicked_by(PointerButton::Primary) {
        if let Some(p) = snap {
            crate::drawing::place_point(state, p);
        }
    }
    if response.secondary_clicked() {
        state.aids.picking = None;
        state.status = "Point picking cancelled".into();
    }
}

/// Grid lines in world coordinates, as [`draw_grid`] draws them (for the GPU).
pub(crate) fn grid_lines(state: &State) -> Vec<GridLine> {
    let g = &state.model.grid;
    let mut out = Vec::new();
    if g.x.is_empty() && g.y.is_empty() && g.z.is_empty() {
        return out;
    }
    let span = |v: &Vec<f64>| -> (f64, f64) { if v.is_empty() { (0.0, 0.0) } else { (v[0], *v.last().unwrap()) } };
    let (x0, x1) = span(&g.x);
    let (y0, y1) = span(&g.y);
    let (z0, z1) = span(&g.z);
    let ext = {
        let (lo, hi) = state.model.bounds();
        grid_extension(keystone_core::distance(lo, hi).max(1.0))
    };
    let mut line = |a: [f64; 3], b: [f64; 3], dashed: bool| out.push(GridLine { a, b, dashed });
    match state.view {
        ViewPlane::Plan(_) | ViewPlane::ThreeD => {
            let z = match state.view {
                ViewPlane::Plan(k) => g.z.get(k).copied().unwrap_or(0.0),
                _ => z0,
            };
            for &x in &g.x {
                line([x, y0 - ext, z], [x, y1 + ext, z], false);
            }
            for &y in &g.y {
                line([x0 - ext, y, z], [x1 + ext, y, z], false);
            }
            if state.view == ViewPlane::ThreeD {
                for &zl in g.z.iter().skip(1) {
                    let c = [[x0, y0, zl], [x1, y0, zl], [x1, y1, zl], [x0, y1, zl]];
                    for k in 0..4 {
                        line(c[k], c[(k + 1) % 4], true);
                    }
                }
            }
        }
        ViewPlane::ElevationXZ(k) => {
            let y = g.y.get(k).copied().unwrap_or(0.0);
            for &x in &g.x {
                line([x, y, z0], [x, y, z1 + ext], false);
            }
            for &z in &g.z {
                line([x0 - ext, y, z], [x1 + ext, y, z], false);
            }
        }
        ViewPlane::ElevationYZ(k) => {
            let x = g.x.get(k).copied().unwrap_or(0.0);
            for &y in &g.y {
                line([x, y, z0], [x, y, z1 + ext], false);
            }
            for &z in &g.z {
                line([x, y0 - ext, z], [x, y1 + ext, z], false);
            }
        }
    }
    out
}

/// Grid bubbles and level labels, plus the lines themselves unless `lines` is false.
fn draw_grid(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette, lines: bool) {
    let g = &state.model.grid;
    if g.x.is_empty() && g.y.is_empty() && g.z.is_empty() {
        return;
    }
    let cam = state.camera;
    let p = |v: [f64; 3]| cam.project_checked(rect, v).filter(|_| cam.depth(rect, v) >= cam.near_depth(rect));
    let span = |v: &Vec<f64>| -> (f64, f64) {
        if v.is_empty() { (0.0, 0.0) } else { (v[0], *v.last().unwrap()) }
    };
    let (x0, x1) = span(&g.x);
    let (y0, y1) = span(&g.y);
    let (z0, z1) = span(&g.z);
    let stroke = Stroke::new(1.0, pal.grid);
    let font = FontId::proportional(11.0);
    let segment = |a: [f64; 3], b: [f64; 3]| {
        if let Some((a, b)) = cam.project_segment(rect, a, b) {
            painter.line_segment([a, b], stroke);
        }
    };
    let bubble = |pos: Pos2, text: String| {
        painter.circle_stroke(pos, 9.0, Stroke::new(1.0, pal.grid_text));
        painter.text(pos, Align2::CENTER_CENTER, text, FontId::proportional(10.0), pal.grid_text);
    };
    // Bubble beyond the start `a` of a grid line running from `a` to `b`.
    let end_bubble = |a: [f64; 3], b: [f64; 3], text: String| {
        if let (Some(sa), Some(sb)) = (p(a), p(b)) {
            bubble(sa + (sa - sb).normalized() * 12.0, text);
        }
    };
    let ext = {
        let (lo, hi) = state.model.bounds();
        grid_extension(keystone_core::distance(lo, hi).max(1.0))
    };
    let level = |z: f64| format!("Z={}", fmt_num(state.units().to_display(Quantity::Length, z)));
    match state.view {
        ViewPlane::Plan(_) | ViewPlane::ThreeD => {
            let z = match state.view {
                ViewPlane::Plan(k) => g.z.get(k).copied().unwrap_or(0.0),
                _ => z0,
            };
            for (i, &x) in g.x.iter().enumerate() {
                let (a, b) = ([x, y0 - ext, z], [x, y1 + ext, z]);
                if lines {
                    segment(a, b);
                }
                end_bubble(a, b, GridSystem::x_label(i));
            }
            for (j, &y) in g.y.iter().enumerate() {
                let (a, b) = ([x0 - ext, y, z], [x1 + ext, y, z]);
                if lines {
                    segment(a, b);
                }
                end_bubble(a, b, (j + 1).to_string());
            }
            if state.view == ViewPlane::ThreeD && lines {
                for &zl in g.z.iter().skip(1) {
                    let c = [[x0, y0, zl], [x1, y0, zl], [x1, y1, zl], [x0, y1, zl], [x0, y0, zl]];
                    let pts: Option<Vec<Pos2>> = c.iter().map(|v| p(*v)).collect();
                    if let Some(pts) = pts {
                        for s in Shape::dashed_line(&pts, Stroke::new(1.0, pal.grid), 4.0, 6.0) {
                            painter.add(s);
                        }
                    }
                }
            }
        }
        ViewPlane::ElevationXZ(k) => {
            let y = g.y.get(k).copied().unwrap_or(0.0);
            for (i, &x) in g.x.iter().enumerate() {
                let (a, b) = ([x, y, z0], [x, y, z1 + ext]);
                if lines {
                    segment(a, b);
                }
                if let Some(top) = p(b) {
                    bubble(top + vec2(0.0, -12.0), GridSystem::x_label(i));
                }
            }
            for &z in &g.z {
                let (a, b) = ([x0 - ext, y, z], [x1 + ext, y, z]);
                if lines {
                    segment(a, b);
                }
                if let Some(sa) = p(a) {
                    painter.text(sa + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, level(z), font.clone(), pal.grid_text);
                }
            }
        }
        ViewPlane::ElevationYZ(k) => {
            let x = g.x.get(k).copied().unwrap_or(0.0);
            for (j, &y) in g.y.iter().enumerate() {
                let (a, b) = ([x, y, z0], [x, y, z1 + ext]);
                if lines {
                    segment(a, b);
                }
                if let Some(top) = p(b) {
                    bubble(top + vec2(0.0, -12.0), (j + 1).to_string());
                }
            }
            for &z in &g.z {
                let (a, b) = ([x, y0 - ext, z], [x, y1 + ext, z]);
                if lines {
                    segment(a, b);
                }
                if let Some(sa) = p(a) {
                    painter.text(sa + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, level(z), font.clone(), pal.grid_text);
                }
            }
        }
    }
}

fn draw_support(painter: &egui::Painter, p: Pos2, joint: &Joint, pal: &Palette) {
    let r = joint.restraint;
    let stroke = Stroke::new(1.5, pal.support);
    if r.iter().all(|&x| x) {
        let rect = Rect::from_center_size(p + vec2(0.0, 7.0), vec2(16.0, 6.0));
        painter.rect_filled(rect, 1.0, pal.support);
    } else if r[0] && r[1] && r[2] {
        let pts = vec![p, p + vec2(-7.0, 11.0), p + vec2(7.0, 11.0)];
        painter.add(Shape::convex_polygon(pts, pal.support, Stroke::NONE));
    } else if r[..3].iter().any(|&x| x) {
        let pts = vec![p, p + vec2(-7.0, 10.0), p + vec2(7.0, 10.0)];
        painter.add(Shape::convex_polygon(pts, Color32::TRANSPARENT, stroke));
        painter.line_segment([p + vec2(-8.0, 13.0), p + vec2(8.0, 13.0)], stroke);
    } else if r[3..].iter().any(|&x| x) {
        painter.rect_stroke(Rect::from_center_size(p, vec2(9.0, 9.0)), 0.0, stroke, StrokeKind::Outside);
    }
    if joint.spring.iter().any(|&k| k > 0.0) {
        let pts: Vec<Pos2> = (0..=6).map(|k| p + vec2(if k % 2 == 0 { -4.0 } else { 4.0 }, 4.0 + k as f32 * 2.5)).collect();
        painter.add(Shape::line(pts, stroke));
    }
}

/// Unit screen direction of a world-space direction at point `at`.
fn screen_dir(cam: &crate::camera::Camera, rect: Rect, at: [f64; 3], dir: [f64; 3]) -> Vec2 {
    let s = 1.0 / cam.scale;
    let v = cam.project(rect, add(at, dir, s)) - cam.project(rect, at);
    if v.length() < 1e-6 { Vec2::ZERO } else { v.normalized() }
}

fn global_direction(d: LoadDirection, rot: Option<&Mat3>) -> [f64; 3] {
    let row = |k: usize| rot.map(|r| [r[(k, 0)], r[(k, 1)], r[(k, 2)]]).unwrap_or([0.0; 3]);
    match d {
        LoadDirection::GlobalX => [1.0, 0.0, 0.0],
        LoadDirection::GlobalY => [0.0, 1.0, 0.0],
        LoadDirection::GlobalZ => [0.0, 0.0, 1.0],
        LoadDirection::Gravity => [0.0, 0.0, -1.0],
        LoadDirection::Local1 => row(0),
        LoadDirection::Local2 => row(1),
        LoadDirection::Local3 => row(2),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_loads(painter: &egui::Painter, state: &State, pattern: PatternId, frames: &[FrameGeom], areas: &[AreaGeom], rect: Rect, pal: &Palette) {
    let m = &state.model;
    let u = state.units();
    let cam = &state.camera;
    let tol = m.merge_tolerance();
    let stroke = Stroke::new(1.5, pal.load);
    let font = FontId::proportional(10.5);
    for l in m.joint_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(j) = m.joints.get(l.joint) else { continue };
        if !state.view.contains(&m.grid, j.position, tol) || cam.depth(rect, j.position) < cam.near_depth(rect) || !ViewFilter::of(state).joint(l.joint, j.position) {
            continue;
        }
        let at = cam.project(rect, j.position);
        let f = [l.values[0], l.values[1], l.values[2]];
        let mag = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if mag > 0.0 {
            let d = screen_dir(cam, rect, j.position, [f[0] / mag, f[1] / mag, f[2] / mag]);
            let tail = at - d * 34.0;
            painter.arrow(tail, d * 30.0, stroke);
            painter.text(tail - d * 4.0, Align2::CENTER_CENTER, fmt_num(u.to_display(Quantity::Force, mag)), font.clone(), pal.load);
        }
        let mmag = (l.values[3].powi(2) + l.values[4].powi(2) + l.values[5].powi(2)).sqrt();
        if mmag > 0.0 {
            painter.circle_stroke(at, 12.0, stroke);
            painter.text(at + vec2(14.0, -12.0), Align2::LEFT_BOTTOM, format!("M {}", fmt_num(u.to_display(Quantity::Moment, mmag))), font.clone(), pal.load);
        }
    }
    let visible: std::collections::HashMap<FrameId, &FrameGeom> = frames.iter().map(|f| (f.id, f)).collect();
    for l in m.frame_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(fg) = visible.get(&l.frame) else { continue };
        let frame = &m.frames[l.frame];
        let Some(rot) = local_axes(fg.a, fg.b, frame.angle) else { continue };
        let dir_of = |d: LoadDirection| global_direction(d, Some(&rot));
        match l.kind {
            FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                let dir = dir_of(direction);
                let peak = value_start.abs().max(value_end.abs()).max(f64::MIN_POSITIVE);
                let mut tails = Vec::new();
                for k in 0..=6 {
                    let t = start + (end - start) * k as f64 / 6.0;
                    let w = value_start + (value_end - value_start) * k as f64 / 6.0;
                    let at3 = lerp(fg.a, fg.b, t);
                    let d = screen_dir(cam, rect, at3, dir) * w.signum() as f32;
                    let len = 26.0 * (w.abs() / peak) as f32;
                    let at = cam.project(rect, at3);
                    if len > 1.0 {
                        painter.arrow(at - d * len, d * (len - 2.0), Stroke::new(1.0, pal.load));
                    }
                    tails.push(at - d * len);
                }
                painter.add(Shape::line(tails.clone(), Stroke::new(1.0, pal.load)));
                let text = if (value_start - value_end).abs() < 1e-12 {
                    fmt_num(u.to_display(Quantity::ForcePerLength, value_start))
                } else {
                    format!("{}…{}", fmt_num(u.to_display(Quantity::ForcePerLength, value_start)), fmt_num(u.to_display(Quantity::ForcePerLength, value_end)))
                };
                painter.text(tails[3] + vec2(0.0, -3.0), Align2::CENTER_BOTTOM, text, font.clone(), pal.load);
            }
            FrameLoadKind::Point { direction, at, value } => {
                let at3 = lerp(fg.a, fg.b, at);
                let d = screen_dir(cam, rect, at3, dir_of(direction)) * value.signum() as f32;
                let p = cam.project(rect, at3);
                painter.arrow(p - d * 32.0, d * 30.0, stroke);
                painter.text(p - d * 36.0, Align2::CENTER_CENTER, fmt_num(u.to_display(Quantity::Force, value.abs())), font.clone(), pal.load);
            }
            FrameLoadKind::Temperature { delta } => {
                let p = fg.sa + (fg.sb - fg.sa) * 0.5;
                painter.text(p + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("ΔT={}", fmt_num(u.to_display(Quantity::TemperatureChange, delta))), font.clone(), pal.load);
            }
        }
    }
    let visible: HashMap<AreaId, &AreaGeom> = areas.iter().map(|a| (a.id, a)).collect();
    let mut per_area: HashMap<AreaId, usize> = HashMap::new();
    let mut placed = Vec::new();
    for l in m.area_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(a) = visible.get(&l.area) else { continue };
        let index = per_area.entry(l.area).or_default();
        let c3 = a.centroid3();
        let c = cam.project(rect, c3);
        let text_at = c + vec2(0.0, 8.0 + 12.0 * *index as f32);
        *index += 1;
        let text = match l.kind {
            AreaLoadKind::Uniform { direction, value } => {
                let rot = shell_axes(&a.pts);
                let d = screen_dir(cam, rect, c3, global_direction(direction, rot.as_ref())) * value.signum() as f32;
                if d.length() > 0.2 {
                    painter.arrow(c - d * 28.0, d * 26.0, stroke);
                } else {
                    painter.circle_stroke(c, 5.0, stroke);
                    painter.line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], stroke);
                    painter.line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], stroke);
                }
                fmt_num(u.to_display(Quantity::Pressure, value.abs()))
            }
            AreaLoadKind::Temperature { delta } => format!("ΔT={}", fmt_num(u.to_display(Quantity::TemperatureChange, delta))),
        };
        text_no_overlap(painter, &mut placed, text_at, Align2::CENTER_TOP, text, font.clone(), pal.load);
    }
}

fn deformation_scale(state: &State, a: &StaticResult, b: &StaticResult) -> f64 {
    let (lo, hi) = state.model.bounds();
    let size = keystone_core::distance(lo, hi).max(1e-6);
    let mut max = a.max_translation().max(b.max_translation());
    for r in [a, b] {
        for f in r.frames.values() {
            for d in &f.deflections {
                max = max.max(d[0].abs()).max(d[1].abs()).max(d[2].abs());
            }
        }
    }
    if max <= 0.0 { 0.0 } else { 0.07 * size / max }
}

#[allow(clippy::too_many_arguments)]
fn draw_deformed(painter: &egui::Painter, state: &State, frames: &[FrameGeom], areas: &[AreaGeom], r: &StaticResult, scale: f64, cam: &crate::camera::Camera, rect: Rect, stroke: Stroke) {
    for a in areas {
        let mut pts: Vec<Pos2> = state.model.areas[a.id]
            .joints
            .iter()
            .zip(&a.pts)
            .map(|(j, p)| {
                let d = r.displacements.get(j).copied().unwrap_or([0.0; 6]);
                cam.project(rect, add(*p, [d[0], d[1], d[2]], scale))
            })
            .collect();
        pts.push(pts[0]);
        painter.add(Shape::line(pts, Stroke::new(1.0, stroke.color)));
    }
    for f in frames {
        let Some(fr) = r.frames.get(&f.id) else { continue };
        let len = keystone_core::distance(f.a, f.b);
        let pts: Vec<Pos2> = fr
            .stations
            .iter()
            .zip(&fr.deflections)
            .map(|(&x, d)| cam.project(rect, add(lerp(f.a, f.b, x / len), *d, scale)))
            .collect();
        painter.add(Shape::line(pts, stroke));
    }
    let tol = state.model.merge_tolerance();
    for (id, d) in &r.displacements {
        let j = &state.model.joints[*id];
        if state.view.contains(&state.model.grid, j.position, tol) && state.display.show_joints && ViewFilter::of(state).joint(*id, j.position) {
            if let Some(p) = cam.project_checked(rect, add(j.position, [d[0], d[1], d[2]], scale)) {
                painter.circle_filled(p, 2.0, stroke.color);
            }
        }
    }
}

/// Offset direction for a force component: local 2 for P/V2/T/M3, local 3 for V3/M2.
/// Moments are drawn on the tension side.
fn diagram_axis(rot: &Mat3, comp: usize) -> ([f64; 3], f64) {
    let row = |k: usize| [rot[(k, 0)], rot[(k, 1)], rot[(k, 2)]];
    match comp {
        2 => (row(2), 1.0),
        4 => (row(2), 1.0),
        5 => (row(1), -1.0),
        _ => (row(1), 1.0),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_diagrams(painter: &egui::Painter, state: &State, frames: &[FrameGeom], max: &StaticResult, min: &StaticResult, comp: usize, cam: &crate::camera::Camera, rect: Rect, pal: &Palette) {
    let mut peak = 0.0f64;
    for r in [max, min] {
        for f in frames {
            if let Some(fr) = r.frames.get(&f.id) {
                for v in &fr.forces {
                    peak = peak.max(v[comp].abs());
                }
            }
        }
    }
    if peak <= 0.0 {
        return;
    }
    let (lo, hi) = state.model.bounds();
    let size = keystone_core::distance(lo, hi).max(1e-6);
    let scale = 0.08 * size / peak * state.display.scale as f64;
    let units = state.units();
    let q = if comp < 3 { Quantity::Force } else { Quantity::Moment };
    let label_values = state.display.show_values && frames.len() <= 400;
    let sides: &[&StaticResult] = if max == min { &[max] } else { &[max, min] };
    let mut placed = Vec::new();
    for (side, r) in sides.iter().enumerate() {
        for f in frames {
            let Some(fr) = r.frames.get(&f.id) else { continue };
            let frame = &state.model.frames[f.id];
            let Some(rot) = local_axes(f.a, f.b, frame.angle) else { continue };
            let (axis, sign) = diagram_axis(&rot, comp);
            let len = keystone_core::distance(f.a, f.b);
            let base: Vec<Pos2> = fr.stations.iter().map(|&x| cam.project(rect, lerp(f.a, f.b, x / len))).collect();
            let vals: Vec<f64> = fr.forces.iter().map(|v| v[comp]).collect();
            let tip: Vec<Pos2> = fr
                .stations
                .iter()
                .zip(&vals)
                .map(|(&x, &v)| cam.project(rect, add(lerp(f.a, f.b, x / len), axis, sign * v * scale)))
                .collect();
            if state.display.fill_diagrams {
                let mut mesh = Mesh::default();
                for k in 0..base.len().saturating_sub(1) {
                    let (v0, v1) = (vals[k], vals[k + 1]);
                    let color = |v: f64| if v >= 0.0 { pal.positive } else { pal.negative };
                    if v0 * v1 < 0.0 {
                        let t = (v0 / (v0 - v1)) as f32;
                        let z = base[k] + (base[k + 1] - base[k]) * t;
                        tri(&mut mesh, base[k], tip[k], z, color(v0));
                        tri(&mut mesh, z, tip[k + 1], base[k + 1], color(v1));
                    } else {
                        let c = color(if v0 != 0.0 { v0 } else { v1 });
                        tri(&mut mesh, base[k], tip[k], tip[k + 1], c);
                        tri(&mut mesh, base[k], tip[k + 1], base[k + 1], c);
                    }
                }
                painter.add(Shape::mesh(mesh));
            }
            let outline = if side == 0 { pal.text } else { pal.grid_text };
            painter.add(Shape::line(tip.clone(), Stroke::new(1.0, outline)));
            painter.line_segment([base[0], *base.last().unwrap()], Stroke::new(1.5, pal.faint));
            if label_values {
                if let Some((k, v)) = vals.iter().copied().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())) {
                    if v.abs() > 1e-6 * peak {
                        text_no_overlap(painter, &mut placed, tip[k], Align2::CENTER_BOTTOM, keystone_io::tables::fmt_result(units.to_display(q, v), units.to_display(q, peak), q), FontId::proportional(10.5), pal.text);
                    }
                }
            }
        }
    }
}

/// Draws text unless it would overlap text already placed this frame.
fn text_no_overlap(painter: &egui::Painter, placed: &mut Vec<Rect>, pos: Pos2, anchor: Align2, text: String, font: FontId, color: Color32) {
    let galley = painter.layout_no_wrap(text, font, color);
    let rect = anchor.anchor_size(pos, galley.size());
    if placed.iter().any(|r| r.intersects(rect)) {
        return;
    }
    placed.push(rect.expand(2.0));
    painter.galley(rect.min, galley, color);
}

fn tri(mesh: &mut Mesh, a: Pos2, b: Pos2, c: Pos2, color: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(a, color);
    mesh.colored_vertex(b, color);
    mesh.colored_vertex(c, color);
    mesh.add_triangle(i, i + 1, i + 2);
}

fn draw_reactions(painter: &egui::Painter, state: &State, r: &StaticResult, cam: &crate::camera::Camera, rect: Rect, pal: &Palette) {
    let units = state.units();
    let tol = state.model.merge_tolerance();
    let mut placed = Vec::new();
    for (id, v) in &r.reactions {
        let j = &state.model.joints[*id];
        if !state.view.contains(&state.model.grid, j.position, tol) || cam.depth(rect, j.position) < cam.near_depth(rect) || !ViewFilter::of(state).joint(*id, j.position) {
            continue;
        }
        let at = cam.project(rect, j.position);
        let mut lines = Vec::new();
        for (k, name) in ["Fx", "Fy", "Fz"].iter().enumerate() {
            if v[k].abs() > 1e-9 {
                let mut dir = [0.0; 3];
                dir[k] = v[k].signum();
                let d = screen_dir(cam, rect, j.position, dir);
                painter.arrow(at - d * 36.0, d * 30.0, Stroke::new(2.0, pal.support));
                lines.push(format!("{name}={}", keystone_io::tables::fmt_result(units.to_display(Quantity::Force, v[k]), 0.0, Quantity::Force)));
            }
        }
        for (k, name) in ["Mx", "My", "Mz"].iter().enumerate() {
            if v[3 + k].abs() > 1e-9 {
                lines.push(format!("{name}={}", keystone_io::tables::fmt_result(units.to_display(Quantity::Moment, v[3 + k]), 0.0, Quantity::Moment)));
            }
        }
        if !lines.is_empty() {
            text_no_overlap(painter, &mut placed, at + vec2(8.0, 16.0), Align2::LEFT_TOP, lines.join("\n"), FontId::monospace(10.5), pal.text);
        }
    }
}

/// Display quantity and unit label of a shell resultant (moments are per unit length).
pub(crate) fn resultant_unit(u: &UnitSystem, comp: usize) -> (Quantity, String) {
    if (3..6).contains(&comp) {
        (Quantity::Force, format!("{}-{}/{}", u.force.label(), u.length.label(), u.length.label()))
    } else {
        (Quantity::ForcePerLength, Quantity::ForcePerLength.label(u))
    }
}

/// Legend value with a precision suited to the span of the scale.
fn legend_num(v: f64, span: f64) -> String {
    if span <= 0.0 || !span.is_finite() {
        return fmt_num(v);
    }
    let decimals = (2 - span.log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{v:.decimals$}");
    if s.parse::<f64>() == Ok(0.0) { format!("{:.decimals$}", 0.0) } else { s }
}

fn ramp(t: f64) -> Color32 {
    let [r, g, b] = render::colormap::ramp_rgb(t);
    Color32::from_rgb(r, g, b)
}

/// Result data drawn on the solids.
#[derive(Default)]
struct SolidResults<'a> {
    deform: Option<&'a StaticResult>,
    scale: f64,
    fade: [f32; 2],
}

/// Deformed shape (with its scale) and fading of the solids for a result view.
fn solid_results<'a>(state: &State, res: &'a keystone_solver::AnalysisResults, view: ResultView, amplitude: f64) -> SolidResults<'a> {
    const FADE: f32 = 0.6;
    match view {
        ResultView::None => SolidResults::default(),
        ResultView::Deformed(src) => match res.envelope(src) {
            Some((max, min)) => SolidResults { deform: Some(max), scale: deformation_scale(state, max, min) * state.display.scale as f64, fade: [0.0; 2] },
            None => SolidResults::default(),
        },
        ResultView::Mode(case, k) => match res.modal(case).and_then(|m| m.modes.get(k)) {
            Some(mode) => SolidResults {
                deform: Some(&mode.shape),
                scale: deformation_scale(state, &mode.shape, &mode.shape) * state.display.scale as f64 * amplitude,
                fade: [0.0; 2],
            },
            None => SolidResults::default(),
        },
        ResultView::Forces(..) | ResultView::Reactions(..) => SolidResults { fade: [FADE; 2], ..Default::default() },
        ResultView::AreaForces(..) => SolidResults { fade: [FADE, 0.0], ..Default::default() },
    }
}

/// Nodal values of a resultant for each area, averaged over the areas that share a
/// joint and face the same way (smooth contours).
fn smoothed_values(state: &State, areas: &[AreaGeom], r: &StaticResult, comp: usize) -> Vec<Option<Vec<f64>>> {
    let model = &state.model;
    let normal = |a: &AreaGeom| shell_axes(&a.pts).map(|m| [m[(2, 0)], m[(2, 1)], m[(2, 2)]]);
    let normals: Vec<Option<[f64; 3]>> = areas.iter().map(normal).collect();
    let mut at_joint: HashMap<JointId, Vec<([f64; 3], f64)>> = HashMap::new();
    for (a, n) in areas.iter().zip(&normals) {
        let (Some(res), Some(n)) = (r.areas.get(&a.id), n) else { continue };
        for (&j, f) in model.areas[a.id].joints.iter().zip(&res.forces) {
            at_joint.entry(j).or_default().push((*n, f[comp]));
        }
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    areas
        .iter()
        .zip(&normals)
        .map(|(a, n)| {
            let n = (*n)?;
            r.areas.get(&a.id)?;
            let values = model.areas[a.id].joints.iter().map(|j| {
                let (sum, count) = at_joint.get(j).into_iter().flatten().filter(|(m, _)| dot(n, *m) > 0.99).fold((0.0, 0), |(s, c), (_, v)| (s + v, c + 1));
                sum / count.max(1) as f64
            });
            Some(values.collect())
        })
        .collect()
}

/// Smoothed nodal values of a shell resultant for each area and their (min, max) range.
#[allow(clippy::type_complexity)]
fn contour_values(state: &State, areas: &[AreaGeom], r: &StaticResult, comp: usize) -> Option<(Vec<Option<Vec<f64>>>, (f64, f64))> {
    let values = smoothed_values(state, areas, r, comp);
    let (lo, hi) = values.iter().flatten().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    lo.is_finite().then_some((values, (lo, hi)))
}

/// Draws smooth contours of a shell resultant over the range `(lo, hi)`.
fn draw_contours(painter: &egui::Painter, areas: &[AreaGeom], values: &[Option<Vec<f64>>], (lo, hi): (f64, f64)) {
    let t = |v: f64| if hi - lo > 1e-9 * hi.abs().max(lo.abs()).max(1e-30) { (v - lo) / (hi - lo) } else { 0.5 };
    let n = match areas.len() {
        0..=300 => 6,
        301..=1500 => 3,
        _ => 1,
    };
    let mut mesh = Mesh::default();
    for (a, vals) in areas.iter().zip(values) {
        let Some(vals) = vals else { continue };
        let s = &a.screen;
        let (p, v) = if s.len() == 4 {
            ([s[0], s[1], s[2], s[3]], [vals[0], vals[1], vals[2], vals[3]])
        } else {
            ([s[0], s[1], s[2], s[2]], [vals[0], vals[1], vals[2], vals[2]])
        };
        let base = mesh.vertices.len() as u32;
        for i in 0..=n {
            for j in 0..=n {
                let (u, w) = (i as f32 / n as f32, j as f32 / n as f32);
                let wts = [(1.0 - u) * (1.0 - w), u * (1.0 - w), u * w, (1.0 - u) * w];
                let pos = (0..4).fold(Vec2::ZERO, |acc, k| acc + p[k].to_vec2() * wts[k]).to_pos2();
                let val = (0..4).map(|k| v[k] * wts[k] as f64).sum::<f64>();
                mesh.colored_vertex(pos, ramp(t(val)));
            }
        }
        let k = |i: usize, j: usize| base + (i * (n + 1) + j) as u32;
        for i in 0..n {
            for j in 0..n {
                mesh.add_triangle(k(i, j), k(i + 1, j), k(i + 1, j + 1));
                mesh.add_triangle(k(i, j), k(i + 1, j + 1), k(i, j + 1));
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}

#[allow(clippy::too_many_arguments)]
fn draw_legend(painter: &egui::Painter, state: &State, rect: Rect, comp: usize, lo: f64, hi: f64, pal: &Palette) {
    let u = state.units();
    let (q, unit) = resultant_unit(&u, comp);
    let ticks = if hi - lo > 0.0 { 6 } else { 1 };
    let span = u.to_display(q, hi) - u.to_display(q, lo);
    let labels: Vec<_> = (0..ticks)
        .map(|k| {
            let f = if ticks > 1 { k as f64 / (ticks - 1) as f64 } else { 0.5 };
            let text = legend_num(u.to_display(q, lo + (hi - lo) * f), span);
            (f, painter.layout_no_wrap(text, FontId::proportional(11.0), pal.text))
        })
        .collect();
    let title = painter.layout_no_wrap(format!("{} ({unit})", RESULTANT_LABELS[comp]), FontId::proportional(12.0), pal.text);
    let label_w = labels.iter().map(|(_, g)| g.size().x).fold(0.0, f32::max);
    let width = title.size().x.max(16.0 + 8.0 + label_w) + 20.0;
    let panel = Rect::from_min_size(pos2(rect.right() - 12.0 - width, rect.top() + 34.0), vec2(width, 262.0));
    painter.rect(panel, 4.0, pal.background.gamma_multiply(0.92), Stroke::new(1.0, pal.grid), StrokeKind::Inside);
    painter.galley(panel.min + vec2(10.0, 8.0), title, pal.text);
    let bar = Rect::from_min_size(panel.min + vec2(10.0, 36.0), vec2(16.0, 212.0));
    let mut mesh = Mesh::default();
    let steps = 48;
    for k in 0..=steps {
        let f = k as f64 / steps as f64;
        let y = bar.bottom() - bar.height() * f as f32;
        mesh.colored_vertex(pos2(bar.left(), y), ramp(f));
        mesh.colored_vertex(pos2(bar.right(), y), ramp(f));
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i + 1);
            mesh.add_triangle(i - 2, i + 1, i);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(bar, 0.0, Stroke::new(1.0, pal.grid_text), StrokeKind::Outside);
    for (f, galley) in labels {
        let y = bar.bottom() - bar.height() * f as f32;
        painter.line_segment([pos2(bar.right(), y), pos2(bar.right() + 4.0, y)], Stroke::new(1.0, pal.grid_text));
        let size = galley.size();
        painter.galley(pos2(bar.right() + 8.0, y - size.y / 2.0), galley, pal.text);
    }
}

fn caption(state: &State) -> Option<String> {
    if let Some(text) = crate::design_ui::display::caption(state) {
        return Some(text);
    }
    let mut s = String::new();
    if let Some(res) = &state.results {
        let m = &state.model;
        let extra = match state.result_view {
            ResultView::None => String::new(),
            ResultView::Deformed(src) => format!("Deformed shape: {}", m.source_name(src)),
            ResultView::Forces(src, c) => format!("{} diagram: {}", FORCE_LABELS[c], m.source_name(src)),
            ResultView::Reactions(src) => format!("Reactions: {}", m.source_name(src)),
            ResultView::Mode(case, k) => {
                let period = res.modal(case).and_then(|r| r.modes.get(k)).map(|md| md.period).unwrap_or(0.0);
                format!("{} mode {} (T = {} s)", m.cases.name_of(case), k + 1, fmt_num(period))
            }
            ResultView::AreaForces(src, c) => {
                let envelope = res.envelope(src).is_some_and(|(a, b)| !std::ptr::eq(a, b));
                format!("{} contour: {}{}", RESULTANT_LABELS[c], m.source_name(src), if envelope { " (max)" } else { "" })
            }
        };
        s.push_str(&extra);
    }
    (!s.is_empty()).then_some(s)
}

// ---- clipping overlay ------------------------------------------------------------------

/// Colour of the clip plane and section box outlines.
const CLIP_COLOR: Color32 = Color32::from_rgb(70, 200, 235);

/// Outlines of the active clip planes (rectangles over the model extents) and
/// of the section box, dashed.
fn draw_clip_outlines(painter: &egui::Painter, state: &State, rect: Rect) {
    let cam = &state.camera;
    let clip = &state.clip;
    let (mut lo, mut hi) = state.model.bounds();
    if !lo.iter().chain(&hi).all(|v| v.is_finite()) {
        (lo, hi) = ([0.0; 3], [1.0; 3]);
    }
    let pad = 0.04 * keystone_core::distance(lo, hi).max(1.0);
    let stroke = Stroke::new(1.5, CLIP_COLOR);
    let dashed = |a: [f64; 3], b: [f64; 3]| {
        if let Some((sa, sb)) = cam.project_segment(rect, a, b) {
            painter.add(Shape::dashed_line(&[sa, sb], stroke, 7.0, 4.0));
        }
    };
    for p in clip.planes.iter().filter(|p| p.enabled) {
        let axis = p.axis.min(2);
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let corner = |su: f64, sv: f64| {
            let mut c = [0.0; 3];
            c[axis] = p.value;
            c[u] = su;
            c[v] = sv;
            c
        };
        let (u0, u1, v0, v1) = (lo[u] - pad, hi[u] + pad, lo[v] - pad, hi[v] + pad);
        let c = [corner(u0, v0), corner(u1, v0), corner(u1, v1), corner(u0, v1)];
        for k in 0..4 {
            dashed(c[k], c[(k + 1) % 4]);
        }
        if let Some(at) = cam.project_checked(rect, c[2]) {
            let side = if p.keep_above { ">" } else { "<" };
            let value = fmt_num(state.units().to_display(Quantity::Length, p.value));
            painter.text(at + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, format!("{} {side} {value}", ["X", "Y", "Z"][axis]), FontId::proportional(11.0), CLIP_COLOR);
        }
    }
    if clip.section_box.enabled {
        for (a, b) in clip.section_box.edges() {
            dashed(a, b);
        }
    }
}

fn draw_axes_triad(painter: &egui::Painter, rect: Rect, cam: &crate::camera::Camera) {
    let origin = rect.left_bottom() + vec2(34.0, -34.0);
    let probe = Rect::from_center_size(pos2(0.0, 0.0), vec2(2.0, 2.0));
    let mut c = *cam;
    c.target = [0.0; 3];
    c.scale = 1.0;
    c.perspective = false;
    let o = c.project(probe, [0.0; 3]);
    for (k, (name, color)) in [("X", Color32::from_rgb(230, 80, 80)), ("Y", Color32::from_rgb(80, 200, 100)), ("Z", Color32::from_rgb(90, 150, 255))].into_iter().enumerate() {
        let mut d = [0.0; 3];
        d[k] = 1.0;
        let v = (c.project(probe, d) - o) * 22.0;
        painter.arrow(origin, v, Stroke::new(1.8, color));
        painter.text(origin + v * 1.25, Align2::CENTER_CENTER, name, FontId::proportional(11.0), color);
    }
}

pub(crate) fn area_tooltip(state: &State, id: AreaId, src: Option<ResultSource>) -> String {
    let m = &state.model;
    let u = state.units();
    let area = &m.areas[id];
    let pts = m.area_points(id);
    let joints: Vec<&str> = area.joints.iter().map(|&j| m.joints.name_of(j)).collect();
    let mut s = format!(
        "Area {}  section {}  A={} {}\nJoints {}",
        area.name,
        m.shell_sections.name_of(area.section),
        fmt_num(u.to_display(Quantity::Area, polygon_area(&pts))),
        Quantity::Area.label(&u),
        joints.join(", ")
    );
    let src = src.or(match state.result_view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => Some(s),
        _ => None,
    });
    if let (Some(res), Some(src)) = (&state.results, src) {
        if let Some((max, min)) = res.envelope(src) {
            let sides: &[(&str, &StaticResult)] = if std::ptr::eq(max, min) { &[("", max)] } else { &[(" max", max), (" min", min)] };
            for (side, r) in sides {
                let Some(ar) = r.areas.get(&id) else { continue };
                let n = ar.forces.len().max(1) as f64;
                s.push_str(&format!("\nResultants at centre{side}:"));
                for c in 0..8 {
                    let v = ar.forces.iter().map(|f| f[c]).sum::<f64>() / n;
                    let v = if v.abs() < 1e-6 { 0.0 } else { v };
                    let (q, unit) = resultant_unit(&u, c);
                    s.push_str(&format!("{}{:<3} = {:>10} {:<8}", if c % 2 == 0 { "\n" } else { "  " }, RESULTANT_LABELS[c], fmt_num(u.to_display(q, v)), unit));
                }
            }
        }
    }
    s
}

/// Hover text of an object; with `src` the results of that source are added
/// whatever is displayed.
pub(crate) fn tooltip_text(state: &State, joint: Option<JointId>, frame: Option<FrameId>, area: Option<AreaId>, src: Option<ResultSource>) -> Option<String> {
    let m = &state.model;
    let u = state.units();
    let len = |v: f64| fmt_num(u.to_display(Quantity::Length, v));
    if let Some(j) = joint {
        let jt = &m.joints[j];
        let mut s = format!("Joint {}  ({}, {}, {}) {}", jt.name, len(jt.position[0]), len(jt.position[1]), len(jt.position[2]), u.length.label());
        let shown = match state.result_view {
            ResultView::Deformed(s) | ResultView::Reactions(s) => Some(s),
            _ => None,
        };
        if let (Some(res), Some(src)) = (&state.results, src.or(shown)) {
            if let Some((max, _)) = res.envelope(src) {
                if let Some(d) = max.displacements.get(&j) {
                    let peak = d[..3].iter().fold(0.0f64, |a, x| a.max(u.to_display(Quantity::Length, *x).abs()));
                    let len = |v: f64| keystone_io::tables::fmt_result(u.to_display(Quantity::Length, v), peak, Quantity::Length);
                    let rpeak = d[3..].iter().fold(0.0f64, |a, x| a.max(x.abs()));
                    let rot = |v: f64| {
                        let v = keystone_io::tables::denoise(v, rpeak, Quantity::Dimensionless);
                        if v == 0.0 { "0".to_string() } else { format!("{v:.3e}") }
                    };
                    s.push_str(&format!("\nU1={} U2={} U3={} {}", len(d[0]), len(d[1]), len(d[2]), u.length.label()));
                    s.push_str(&format!("\nR1={} R2={} R3={} rad", rot(d[3]), rot(d[4]), rot(d[5])));
                }
                if let Some(r) = max.reactions.get(&j) {
                    let peak = r[..3].iter().fold(0.0f64, |a, x| a.max(u.to_display(Quantity::Force, *x).abs()));
                    let f = |v: f64| keystone_io::tables::fmt_result(u.to_display(Quantity::Force, v), peak, Quantity::Force);
                    s.push_str(&format!("\nReaction F=({}, {}, {}) {}", f(r[0]), f(r[1]), f(r[2]), u.force.label()));
                }
            }
        }
        return Some(s);
    }
    let Some(f) = frame else { return area.map(|a| area_tooltip(state, a, src)) };
    let fr = &m.frames[f];
    let mut s = format!(
        "Frame {}  section {}  L={} {}",
        fr.name,
        m.sections.name_of(fr.section),
        len(m.frame_length(f)),
        u.length.label()
    );
    let shown = match state.result_view {
        ResultView::Forces(s, _) | ResultView::Deformed(s) => Some(s),
        _ => None,
    };
    if let (Some(res), Some(src)) = (&state.results, src.or(shown)) {
        if let Some((max, min)) = res.envelope(src) {
            if let (Some(a), Some(b)) = (max.frames.get(&f), min.frames.get(&f)) {
                // Largest |force| and |moment| of the frame, for rounding off noise.
                let peak = |range: std::ops::Range<usize>, q: Quantity| {
                    a.forces.iter().chain(&b.forces).flat_map(|v| v[range.clone()].iter().map(|x| u.to_display(q, *x).abs())).fold(0.0, f64::max)
                };
                let peaks = [peak(0..3, Quantity::Force), peak(3..6, Quantity::Moment)];
                for c in 0..6 {
                    let q = if c < 3 { Quantity::Force } else { Quantity::Moment };
                    let hi = a.forces.iter().map(|v| v[c]).fold(f64::NEG_INFINITY, f64::max);
                    let lo = b.forces.iter().map(|v| v[c]).fold(f64::INFINITY, f64::min);
                    let ends = (a.forces[0][c], a.forces.last().unwrap()[c]);
                    let fv = |v: f64| keystone_io::tables::fmt_result(u.to_display(q, v), peaks[c / 3], q);
                    s.push_str(&format!(
                        "\n{:<2}  i={:>10}  j={:>10}  max={:>10}  min={:>10}",
                        FORCE_LABELS[c],
                        fv(ends.0),
                        fv(ends.1),
                        fv(hi),
                        fv(lo),
                    ));
                }
            }
        }
    }
    if let Some(line) = crate::design_ui::display::tooltip_line(state, f) {
        s.push('\n');
        s.push_str(&line);
    }
    Some(s)
}
