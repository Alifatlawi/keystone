//! The model view: drawing, navigation, picking and the drawing tools.

use keystone_render::picking::{ObjectRef, PickMode, PickScene};
use crate::render_glue::{Gfx, ViewColors, ViewParams};
use keystone_render::{self as render, GridLine, SceneResults};
use crate::state::*;
use crate::views::{ClipState, ViewFilter};
use eframe::egui::{self, Align2, Color32, FontId, Mesh, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use keystone_core::*;
use crate::util::fmt_num;
use keystone_solver::elements::frame::{Mat3, local_axes};
use keystone_solver::elements::shell::{RESULTANT_LABELS, shell_axes};
use keystone_solver::StaticResult;
use std::collections::HashMap;

pub mod camera;
mod area_edges;
mod colors;
mod diagrams;
mod free_loads;
mod grid;
mod input;
mod labels;
pub(crate) mod line_select;
mod load_areas;
pub(crate) mod mesh;
pub(crate) mod openings;
mod overlays;
pub mod probes;
pub(crate) mod quick_draw;
pub(crate) mod region_select;
mod result_labels;
mod results;
pub(crate) mod result_lines;
pub(crate) mod section_cuts;
pub(crate) mod value_labels;
pub mod view_cube;
pub(crate) use colors::*;
pub(crate) use diagrams::*;
pub(crate) use grid::*;
pub(crate) use input::*;
pub(crate) use labels::*;
pub(crate) use overlays::*;
pub(crate) use result_labels::*;
pub(crate) use results::*;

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
    /// The lasso being dragged (screen points), or `None` for a box.
    lasso: Option<Vec<Pos2>>,
    last_rect: Option<Rect>,
    /// Picking geometry for (model revision, view plane, visibility and clipping).
    pick: Option<(PickKey, PickScene)>,
    /// Snap candidates (drawing aids).
    pub(crate) snap: crate::drawing::SnapCache,
    /// Floor load areas: tributary map and cell graph.
    floor: load_areas::FloorCache,
    /// The analysis mesh for Display › Analysis mesh.
    mesh: mesh::MeshCache,
    /// Fill triangles of polygon areas and areas with openings.
    openings: openings::OpeningCache,
    /// The view cube (turn in progress).
    cube: view_cube::CubeState,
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
                    state.display.show_frames && inside(a) && inside(b) && frame_in_view(model, view, f, tol) && filter.frame(f, a, b)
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
    let frame_colors = crate::design::display::current_colors(state).or_else(|| crate::selection::group_colours(state));
    render::mesh_builder::SceneStyle { colors: d.color_mode, frames: d.show_frames, areas: d.show_areas, frame_colors }
}

/// Frame or area under the pointer ray. Solid views pick the nearest visible
/// solid (falling back to a centre-line tolerance for thin members); wireframe
/// views prefer frames within the pixel tolerance, then areas. With clipping
/// the ray starts where it enters the clip region and hits beyond it are ignored.
fn pick_object(pick: &PickScene, ray: &crate::viewport::camera::Ray, scale: f64, solid: bool, clip: &ClipState) -> Option<ObjectRef> {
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

pub(crate) struct AreaGeom {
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

pub(crate) fn fill_polygon(painter: &egui::Painter, pts: &[Pos2], color: Color32) {
    let mut mesh = Mesh::default();
    for t in polygon_triangles(pts) {
        tri(&mut mesh, pts[t[0]], pts[t[1]], pts[t[2]], color);
    }
    painter.add(Shape::mesh(mesh));
}

pub(crate) struct FrameGeom {
    id: FrameId,
    a: [f64; 3],
    b: [f64; 3],
    sa: Pos2,
    sb: Pos2,
    /// A curved frame: its segments (start, end, rotation about local 1,
    /// where it starts along the object, its length) and their points on
    /// screen (`None` for a straight frame).
    curve: Option<(Vec<FrameSegment>, Vec<Pos2>)>,
}

/// One straight segment of a curved frame (see [`FrameGeom`]).
#[derive(Clone, Copy)]
pub(crate) struct FrameSegment {
    a: [f64; 3],
    b: [f64; 3],
    angle: f64,
    x0: f64,
    len: f64,
}

impl FrameGeom {
    /// The geometry of frame `id` for overlays (`project`: model to screen).
    fn of(model: &Model, id: FrameId, project: impl Fn([f64; 3]) -> Pos2) -> Self {
        let (a, b) = model.frame_endpoints(id);
        let curve = model.frame_is_curved(id).then(|| {
            let mut x0 = 0.0;
            let segs: Vec<FrameSegment> = model
                .frame_segments(id)
                .into_iter()
                .map(|(a, b, angle)| {
                    let len = keystone_core::distance(a, b);
                    let s = FrameSegment { a, b, angle, x0, len };
                    x0 += len;
                    s
                })
                .collect();
            let screen = std::iter::once(a).chain(segs.iter().map(|s| s.b)).map(&project).collect();
            (segs, screen)
        });
        Self { id, a, b, sa: project(a), sb: project(b), curve }
    }

    /// Length along the frame (along its segments when curved).
    fn length(&self) -> f64 {
        match &self.curve {
            Some((segs, _)) => segs.last().map_or(0.0, |s| s.x0 + s.len),
            None => keystone_core::distance(self.a, self.b),
        }
    }

    /// The segment holding position `x` along a curved frame.
    fn segment(&self, x: f64) -> Option<&FrameSegment> {
        let (segs, _) = self.curve.as_ref()?;
        let k = segs.partition_point(|s| s.x0 + s.len < x).min(segs.len() - 1);
        Some(&segs[k])
    }

    /// The point at distance `x` along the frame.
    fn point_at(&self, x: f64) -> [f64; 3] {
        match self.segment(x) {
            Some(s) => lerp(s.a, s.b, if s.len > 0.0 { ((x - s.x0) / s.len).clamp(0.0, 1.0) } else { 0.0 }),
            None => {
                let len = self.length();
                lerp(self.a, self.b, if len > 0.0 { x / len } else { 0.0 })
            }
        }
    }

    /// Local axes at distance `x` along the frame (the segment's on a curved frame).
    fn axes_at(&self, model: &Model, x: f64) -> Option<Mat3> {
        match self.segment(x) {
            Some(s) => local_axes(s.a, s.b, s.angle),
            None => local_axes(self.a, self.b, model.frames[self.id].local_angle(self.a, self.b)),
        }
    }

    /// The frame's line on screen: its ends, with the segment points of a curved frame.
    fn screen_line(&self) -> Vec<Pos2> {
        match &self.curve {
            Some((_, pts)) => pts.clone(),
            None => vec![self.sa, self.sb],
        }
    }
}

/// Every point of frame `id` (its segment points when curved) lies in `view`'s plane.
pub(crate) fn frame_in_view(model: &Model, view: ViewPlane, id: FrameId, tol: f64) -> bool {
    if view == ViewPlane::ThreeD {
        return true;
    }
    if model.frame_is_curved(id) {
        return model.frame_points(id).iter().all(|&p| view.contains(&model.grid, p, tol));
    }
    let (a, b) = model.frame_endpoints(id);
    view.contains(&model.grid, a, tol) && view.contains(&model.grid, b, tol)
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
    let rect = if want_solid { crate::render_glue::pixel_aligned(response.rect, ppp) } else { response.rect };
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
            if !frame_in_view(model, view, id, tol) || !filter.frame(id, a, b) {
                return None;
            }
            if in_front(a) && in_front(b) {
                return Some(FrameGeom::of(model, id, project));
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
    let design_view = crate::design::display_active(state);
    let mut contour_data = match (&results, result_view) {
        (Some(res), ResultView::AreaForces(src, comp)) => res.envelope(src).and_then(|(max, _)| contour_values(state, &areas, max, comp)),
        _ => None,
    };
    // Meshed areas show their results on the analysis mesh.
    let shown_areas: std::collections::HashSet<AreaId> = areas.iter().map(|a| a.id).collect();
    let is_shown = |id: AreaId| shown_areas.contains(&id);
    let result_mesh = results.as_ref().map(|r| &r.mesh).filter(|m| !m.is_empty() && result_view != ResultView::None);
    let mesh_contours = match (&results, result_view, result_mesh) {
        (Some(res), ResultView::AreaForces(src, comp), Some(m)) => res.envelope(src).map(|(max, _)| mesh::contour_values(m, max, comp, state.display.smooth_contours)),
        _ => None,
    };
    if let Some(mv) = &mesh_contours {
        let mesh_range = mesh::contour_range(mv, &is_shown);
        let (values, range) = contour_data.get_or_insert_with(|| (vec![None; areas.len()], (f64::INFINITY, f64::NEG_INFINITY)));
        for (a, v) in areas.iter().zip(values.iter_mut()) {
            if mv.contains_key(&a.id) {
                *v = None;
            }
        }
        let (mut lo, mut hi) = values.iter().flatten().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        if let Some((a, b)) = mesh_range {
            lo = lo.min(a);
            hi = hi.max(b);
        }
        *range = (lo, hi);
        if !lo.is_finite() {
            contour_data = None;
        }
    }
    // A diverging scale is centred on zero (−m … m).
    let palette = state.colours.contour;
    if let Some((_, range)) = contour_data.as_mut() {
        *range = palette.range(*range);
    }
    let solid_image = match gfx {
        Some(gfx) if want_solid => {
            gfx.set_contour_palette(palette);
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
            let mesh_corner_values: Option<HashMap<AreaId, Vec<[f32; 4]>>> =
                mesh_contours.as_ref().map(|mv| mv.iter().map(|(id, v)| (*id, v.iter().map(|c| c.map(|x| x as f32)).collect())).collect());
            let results_key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (state.results_rev, format!("{result_view:?} {view:?}"), palette).hash(&mut h);
                h.finish()
            };
            let tol = model.merge_tolerance();
            let lines = grid_lines(state);
            // Elevations along rotated grid lines: objects off the plane hidden.
            let plane_visibility = (view.coordinate(&model.grid).is_none() && view.plane(&model.grid).is_some()).then(|| {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (state.visibility.rev(), state.model_rev, format!("{view:?}")).hash(&mut h);
                state.visibility.hiding_outside(model, &crate::views::plane_objects(model, view), h.finish())
            });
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
                results: results.as_ref().map(|_| SceneResults { key: results_key, deform: solid.deform, contour: corner_values.as_ref(), mesh_contour: mesh_corner_values.as_ref() }),
                mesh: result_mesh.map(|m| (m, state.results_rev)),
                deform_scale: solid.scale,
                contour_range: contour_data.as_ref().map(|(_, range)| *range),
                // Design ratios: slabs and walls fade so the members stand out.
                fade: if design_view { [0.0, 0.6] } else { solid.fade },
                style: scene_style(state),
                visibility: plane_visibility.as_ref().unwrap_or(&state.visibility),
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
    crate::background::paint(&painter, state, rect);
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
            draw_contours(&painter, &areas, values, *range, palette);
            if let (Some(mv), Some(m)) = (&mesh_contours, result_mesh) {
                mesh::draw_contours(&painter, m, mv, &is_shown, &|p| in_front(p).then(|| project(p)), *range, palette);
            }
        }
        legend = Some((comp, *range));
    }

    let hovered_load_area = {
        let free = hover.filter(|_| hovered_joint.is_none() && hovered_object.is_none() && !showing_results);
        load_areas::draw(&painter, state, &mut vp.floor, rect, &pal, free)
    };
    let fills = vp.openings.fills(state);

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
            match fills.get(&a.id).filter(|_| !clip.is_active()) {
                // Polygon areas and areas with openings: their triangles.
                Some(tris) => {
                    let mut mesh = Mesh::default();
                    for t in tris {
                        if t.iter().all(|p| in_front(*p)) {
                            tri(&mut mesh, project(t[0]), project(t[1]), project(t[2]), fill);
                        }
                    }
                    painter.add(Shape::mesh(mesh));
                }
                None => fill_polygon(&painter, &shown, fill),
            }
        }
        // A curved edge: its arc (the outline through the arc's points).
        let mut outline = if area.is_curved() && !clip.is_active() {
            model.area_outline(a.id).into_iter().map(project).collect()
        } else {
            shown.clone()
        };
        outline.push(outline[0]);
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

    let hovered_opening = {
        let free = hover.filter(|_| hovered_joint.is_none() && hovered_frame.is_none() && !showing_results);
        openings::draw(&painter, state, rect, &pal, free)
    };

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
        // A curved frame is drawn along its segments.
        let line = if f.curve.is_some() { f.screen_line() } else { vec![la, lb] };
        if solid {
            // Drawn on the GPU.
        } else if selected {
            painter.add(Shape::dashed_line(&line, Stroke::new(3.0, pal.selected), 8.0, 4.0));
        } else if line.len() == 2 {
            painter.line_segment([la, lb], Stroke::new(width, color));
        } else {
            painter.add(Shape::line(line.clone(), Stroke::new(width, color)));
        }
        if frame.releases.any() && !showing_results {
            let n = line.len();
            let (dir_i, dir_j) = ((line[1] - line[0]).normalized(), (line[n - 1] - line[n - 2]).normalized());
            for (end, flags, dir) in [(line[0], frame.releases.i, dir_i), (line[n - 1], frame.releases.j, -dir_j)] {
                if flags[4] || flags[5] {
                    painter.circle_stroke(end + dir * 9.0, 3.0, Stroke::new(1.2, pal.text));
                }
            }
        }
        let mid = if f.curve.is_some() { project(f.point_at(0.5 * f.length())) } else { f.sa + (f.sb - f.sa) * 0.5 };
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
            if let Some(rot) = f.axes_at(model, 0.5 * f.length()) {
                let pm = f.point_at(0.5 * f.length());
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
        let colors = crate::design::display::OverlayColors { text: pal.text, background: pal.background, frame: pal.grid };
        crate::design::display::draw_overlay(&painter, state, &lines, rect, &colors);
    }

    if state.display.show_joints || !state.selection.joints.is_empty() {
        // Colour by group: joints in the colour of their first shown group.
        let by_group = crate::selection::group_colours(state);
        let joint_colour = |id: JointId| match by_group.as_ref().and_then(|c| c.joint(id)) {
            Some(c) => {
                let [r, g, b, _] = c.to_le_bytes();
                Color32::from_rgb(r, g, b)
            }
            None => pal.joint,
        };
        for (id, p) in &joints {
            let joint = &model.joints[*id];
            let selected = state.selection.joints.contains(id);
            let r = if Some(*id) == hovered_joint { 4.5 } else { 3.0 };
            if state.display.show_joints || selected {
                painter.circle_filled(*p, r, if selected { pal.selected } else { joint_colour(*id) });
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

    if state.display.show_supports && !showing_results {
        draw_constraints(&painter, model, &joints);
        draw_distributed_springs(&painter, model, &frames, &areas, &pal);
        area_edges::draw_area_edges(&painter, model, &areas, &pal);
    }

    if let Some(pattern) = state.display.loads.filter(|_| !showing_results) {
        draw_loads(&painter, state, pattern, &frames, &areas, rect, &pal);
    }

    // Extremes of the result shown (panel rows; a click selects the object).
    let mut extreme_rows: Vec<(Rect, Picked)> = Vec::new();
    if let Some(res) = &results {
        let mut extremes: Vec<Extreme> = Vec::new();
        let mut panel_top = rect.top() + 34.0;
        let mut title = None;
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
                    extremes = deformation_labels(&painter, state, &frames, &areas, max, scale, &cam, rect, &pal, &mut placed_labels);
                    title = Some(format!("Displacements ({})", state.units().label(Quantity::Displacement)));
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
                    extremes = draw_diagrams(&painter, state, &frames, max, min, comp, &cam, rect, &pal, &mut placed_labels);
                    title = Some(format!("{} ({})", force_name(model, comp), state.units().label(if comp < 3 { Quantity::Force } else { Quantity::Moment })));
                }
            }
            ResultView::Reactions(src) => {
                if let Some((max, _)) = res.envelope(src) {
                    extremes = draw_reactions(&painter, state, max, &cam, rect, &pal, &mut placed_labels);
                    title = Some("Support reactions".to_string());
                    if let Some(b) = state.post.balance(&state.session).iter().find(|b| b.source == src) {
                        draw_balance(&painter, state, rect, b, &pal);
                    }
                }
            }
            ResultView::AreaForces(..) => {
                if let Some((comp, (lo, hi))) = legend {
                    if let Some((values, _)) = &contour_data {
                        let objects = ContourObjects::new(&areas, values, result_mesh.zip(mesh_contours.as_ref()));
                        let project_checked = |p: [f64; 3]| in_front(p).then(|| project(p));
                        extremes = contour_labels(&painter, state, &objects, comp, &project_checked, &pal, &mut placed_labels);
                    }
                    draw_legend(&painter, state, view_cube::panel_rect(state, rect), comp, lo, hi, &pal);
                    panel_top = rect.top() + 34.0 + 262.0 + 8.0;
                }
            }
        }
        extreme_rows = draw_extremes(&painter, view_cube::panel_rect(state, rect), panel_top, title.as_deref(), &extremes, &pal);
    }

    if state.display.show_mesh && result_view == ResultView::None {
        let project_checked = |p: [f64; 3]| in_front(p).then(|| project(p));
        match results.as_ref().map(|r| &r.mesh).filter(|m| !m.is_empty()) {
            // The mesh that was analysed.
            Some(m) => mesh::draw_quality(&painter, Ok(m), &is_shown, &project_checked, rect, &pal),
            None => {
                let made = vp.mesh.get(state).unwrap_or_else(|| Err(String::new()));
                mesh::draw_quality(&painter, made.as_deref().map_err(|e| e.as_str()), &is_shown, &project_checked, rect, &pal);
            }
        }
    }

    if clip.is_active() {
        draw_clip_outlines(&painter, state, rect);
    }
    {
        let project_checked = |p: [f64; 3]| in_front(p).then(|| project(p));
        section_cuts::draw(&painter, state, &project_checked, &pal);
        result_lines::draw(&painter, state, &project_checked, &pal);
        region_select::draw_find_marker(&painter, state, &project_checked, &pal);
    }
    let legend = if result_view == ResultView::None && !design_view {
        region_select::draw_group_legend(&painter, state, rect, &pal, hover)
    } else {
        Vec::new()
    };
    // A click on a group in the colour-by-group legend selects the group.
    let legend_hit = region_select::legend_group(&legend, hover);
    if legend_hit.is_some() && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // ---- result probes: pinned values and the value under the pointer ------------------
    let probe_shown = probes::Shown { areas: &areas, contour: contour_data.as_ref().map(|(v, _)| v.as_slice()), mesh: result_mesh.zip(mesh_contours.as_ref()) };
    let probe_target = match hover {
        Some(h) if showing_results && state.tool == Tool::Select && !flying && vp.box_start.is_none() => {
            probes::target_at(state, &frames, &areas, &cam.ray(rect, h), &project, h, (hovered_joint, hovered_frame, hovered_area))
        }
        _ => None,
    };
    let probe_reading = probe_target.and_then(|t| probes::read(state, &frames, &probe_shown, t));
    if showing_results {
        let project_checked = |p: [f64; 3]| in_front(p).then(|| project(p));
        probes::draw_pinned(&painter, state, &frames, &probe_shown, rect, &project_checked, &pal);
    }

    // ---- interaction --------------------------------------------------------------------
    let drawing = is_drawing(state) && !flying;
    let snap = locate_aid(state, vp, &response, rect, hover, drawing);
    crate::dimensions::paint(&painter, state, rect, snap.filter(|_| response.hovered()));
    if let (true, Some(_), Some(prompt)) = (response.hovered(), snap, crate::dimensions::prompt(state)) {
        state.status = format!("{prompt} — {}", state.status);
    }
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
        if state.tool == Tool::DrawCurvedFrame {
            let n = state.area_draft.len();
            let prompt = state.curve.method.prompt(n);
            state.status.push_str(&format!(" — {prompt}"));
            if n >= 2 {
                if let Err(e) = crate::drawing::curve_from(state, p) {
                    state.status.push_str(&format!(" ({e})"));
                }
            }
            let pts: Vec<Pos2> = crate::drawing::curve_preview(state, p).into_iter().map(project).collect();
            if pts.len() >= 2 {
                painter.add(Shape::dashed_line(&pts, Stroke::new(1.5, pal.selected), 6.0, 4.0));
            }
            for q in &state.area_draft {
                painter.circle_filled(project(*q), 3.5, pal.selected);
            }
        }
        if matches!(state.tool, Tool::DrawArea | Tool::DrawOpening) {
            let n = state.area_draft.len();
            let what = if state.tool == Tool::DrawArea { "area" } else { "opening" };
            if (state.tool == Tool::DrawOpening && state.opening_rect) || (state.tool == Tool::DrawArea && state.area_rect) {
                state.status.push_str(&if n == 0 { format!(" — {what}: first corner of the rectangle") } else { format!(" — {what}: opposite corner") });
            } else {
                state.status.push_str(&format!(" — {what} corner {}", n + 1));
                if n >= 3 {
                    state.status.push_str(" (right-click, Enter or the first corner finishes)");
                }
            }
        }
    } else if state.tool == Tool::DrawFrame && state.draw_from.is_some() {
        if let (Some(from), Some(h)) = (state.draw_from, hover) {
            painter.add(Shape::dashed_line(&[project(from), h], Stroke::new(1.0, pal.faint), 6.0, 4.0));
        }
    }

    let floor_cell = match (state.tool, hover) {
        (Tool::DrawLoadArea, Some(h)) if state.floor.cells && !flying && response.hovered() => load_areas::hovered_cell(state, &mut vp.floor, rect, h),
        _ => None,
    };
    if state.tool == Tool::DrawLoadArea {
        load_areas::draw_tool(&painter, state, rect, &pal, floor_cell.as_ref(), snap.map(project));
        match (&floor_cell, state.floor.cells) {
            (Some(Ok(c)), true) => state.status = format!("Floor load area: click to add this cell ({} corners)", c.len()),
            (Some(Err(e)), true) => state.status = format!("Floor load area: {e}"),
            (None, true) => {}
            (_, false) => {
                let n = state.floor.draft.len();
                state.status = format!("Floor load area: pick corner joint {}", n + 1);
                if n >= 3 {
                    state.status.push_str(" (right-click, Enter or the first corner finishes)");
                }
            }
        }
    }

    let quick = match (state.tool, hover) {
        (Tool::QuickDraw, Some(h)) if !flying && response.hovered() => Some(quick_draw::target(state, rect, h)),
        _ => None,
    };
    if state.tool == Tool::QuickDraw {
        match &quick {
            Some(Ok(t)) => {
                for (a, b) in quick_draw::preview(state, t) {
                    painter.add(Shape::dashed_line(&[project(a), project(b)], Stroke::new(2.0, pal.selected), 6.0, 4.0));
                }
                state.status = format!("Quick draw {}: click to add", state.quick.kind.label());
            }
            Some(Err(e)) => state.status = format!("Quick draw {}: {e}", state.quick.kind.label()),
            None => {}
        }
    }

    if state.drafting_polygon() {
        let mut pts: Vec<Pos2> = state.area_draft.iter().map(|p| project(*p)).collect();
        if (state.tool == Tool::DrawOpening && state.opening_rect) || (state.tool == Tool::DrawArea && state.area_rect) {
            // The rectangle to the snapped point, along the drawing plane.
            if let Some(c) = snap.and_then(|p| crate::drawing::tool_rectangle(state, state.area_draft[0], p)) {
                pts = c.iter().map(|p| project(*p)).collect();
            }
        } else if let Some(h) = snap.map(project).or(hover) {
            pts.push(h);
        }
        if state.tool == Tool::DrawOpening && pts.len() >= 3 {
            openings::hatch(&painter, &pts, 7.0, Stroke::new(1.0, pal.selected.gamma_multiply(0.6)));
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
    let chain_active = picking
        || (state.tool == Tool::Select
            && (state.select_shape == SelectShape::Polygon || state.select_shape.click_shape().is_some())
            && !state.select_line
            && !state.draw_cut
            && !state.draw_result_line)
        || (state.tool == Tool::DrawFrame && state.draw_from.is_some())
        || (state.tool == Tool::DrawCurvedFrame && !state.area_draft.is_empty())
        || state.drafting_polygon()
        || (state.tool == Tool::DrawLoadArea && !state.floor.draft.is_empty());
    if response.secondary_clicked() && !chain_active && !flying {
        let picked = hovered_joint.map(Picked::Joint).or(hovered_frame.map(Picked::Frame)).or(hovered_area.map(Picked::Area));
        events.context = response.interact_pointer_pos().or(hover).map(|p| (p, picked));
    }
    // The frame the first click of a double-click selected (the view may
    // shift under the pointer between the clicks when the properties open).
    let selected_frame = (state.selection.frames.len() == 1 && hovered_joint.is_none()).then(|| state.selection.frames.iter().next().copied()).flatten();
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
            let modifiers = ui.input(|i| i.modifiers);
            if response.clicked_by(PointerButton::Primary) || response.drag_started_by(PointerButton::Primary) {
                // A click in the window ends the find marker (as RFEM's arrow).
                state.find_marker.clear();
                state.find_mesh = None;
            }
            if response.drag_started_by(PointerButton::Primary) {
                vp.box_start = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
                let lasso = modifiers.alt || state.select_shape == SelectShape::Lasso;
                vp.lasso = (lasso && !state.select_line && !state.draw_cut && !state.draw_result_line).then(|| vp.box_start.into_iter().collect());
            }
            let line = state.select_line || state.draw_cut || state.draw_result_line;
            if let (true, true, Some(start), Some(now)) = (state.draw_cut, line, vp.box_start, response.interact_pointer_pos().or(hover)) {
                // Draw > Section cut: the line through which a planar cut is made.
                painter.add(Shape::dashed_line(&[start, now], Stroke::new(2.0, Color32::from_rgb(196, 64, 170)), 8.0, 4.0));
                if response.drag_stopped_by(PointerButton::Primary) {
                    let points = (plane_point(state, rect, start), plane_point(state, rect, now));
                    match points {
                        (Some(a), Some(b)) => match section_cuts::cut_through_line(state, a, b) {
                            Some(cut) => {
                                let r = state.session.add_section_cut(cut);
                                state.apply(r);
                            }
                            None => state.status = "The line is too short for a section cut".into(),
                        },
                        _ => state.status = "Draw section cuts in a plan or elevation window".into(),
                    }
                    state.draw_cut = false;
                    vp.box_start = None;
                }
            } else if let (true, Some(start), Some(now)) = (state.draw_result_line, vp.box_start, response.interact_pointer_pos().or(hover)) {
                // Draw > Result line.
                painter.add(Shape::dashed_line(&[start, now], Stroke::new(2.0, result_lines::COLOR), 10.0, 3.0));
                if response.drag_stopped_by(PointerButton::Primary) {
                    match (plane_point(state, rect, start), plane_point(state, rect, now)) {
                        (Some(a), Some(b)) => match result_lines::line_through(state, a, b) {
                            Some(line) => {
                                let r = state.session.add_result_line(line);
                                state.apply(r);
                            }
                            None => state.status = "The line is too short for a result line".into(),
                        },
                        _ => state.status = "Draw result lines in a plan or elevation window".into(),
                    }
                    state.draw_result_line = false;
                    vp.box_start = None;
                }
            } else if let (true, Some(start), Some(now)) = (line, vp.box_start, response.interact_pointer_pos().or(hover)) {
                // Select > Intersecting line: a line instead of a box.
                painter.line_segment([start, now], Stroke::new(1.5, pal.selected));
                if response.drag_stopped_by(PointerButton::Primary) {
                    if !ui.input(|i| i.modifiers.shift || i.modifiers.command) {
                        state.selection.clear();
                    }
                    let (frames, areas) = line_select::crossing(state, |p| cam.project_checked(rect, p), start, now);
                    state.status = format!("Intersecting line: {} frame(s), {} area(s)", frames.len(), areas.len());
                    state.selection.frames.extend(frames);
                    state.selection.areas.extend(areas);
                    state.select_line = false;
                    vp.box_start = None;
                }
            } else if let (false, Some(_), Some(now), Some(lasso)) = (line, vp.box_start, response.interact_pointer_pos().or(hover), vp.lasso.as_mut()) {
                // Lasso: a freehand outline (clockwise: window, counter-clockwise: crossing).
                if lasso.last().is_none_or(|q| q.distance(now) >= 3.0) {
                    lasso.push(now);
                }
                region_select::paint_outline(&painter, lasso, &pal, Some(now));
                if response.drag_stopped_by(PointerButton::Primary) {
                    let points = vp.lasso.take().unwrap_or_default();
                    vp.box_start = None;
                    let region = region_select::outline_region(&points);
                    if region.is_usable() {
                        let crossing = region_select::outline_crossing(&points);
                        let (objects, openings) = region_select::objects_in(state, vp, rect, &joints, &region, crossing);
                        region_select::finish(state, &objects, &openings, modifiers);
                    }
                }
            } else if let (false, Some(start), Some(now)) = (line, vp.box_start, response.interact_pointer_pos().or(hover)) {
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
                    let screen = region_select::sp;
                    let region = render::screen::Region::Rect(render::screen::Rect::from_min_max(screen(r.min), screen(r.max)));
                    let (objects, openings) = region_select::objects_in(state, vp, rect, &joints, &region, crossing);
                    region_select::finish(state, &objects, &openings, modifiers);
                    vp.box_start = None;
                }
            }
            let polygon = state.select_shape == SelectShape::Polygon && !line;
            let shape = state.select_shape.click_shape().filter(|_| !line);
            if let Some(shape) = shape {
                // Select › Shapes: rhomboid, ellipse or ring from three clicks.
                if let Some(points) = region_select::shape_clicks(state, &response, key, hover) {
                    let pts: Vec<_> = points.iter().map(|p| region_select::sp(*p)).collect();
                    match shape.region(&pts) {
                        Some((region, crossing)) if region.is_usable() => {
                            let (objects, openings) = region_select::objects_in(state, vp, rect, &joints, &region, crossing);
                            region_select::finish(state, &objects, &openings, modifiers);
                        }
                        _ => state.status = "The shape has no area: click points that are apart".into(),
                    }
                }
                if state.polygon.window == key && !state.polygon.points.is_empty() {
                    if let Some(h) = hover {
                        region_select::paint_shape(&painter, shape, &state.polygon.points, h, &pal);
                    }
                }
                if response.hovered() {
                    let n = if state.polygon.window == key { state.polygon.points.len() } else { 0 };
                    state.status = format!("{} (Esc cancels)", state.select_shape.click_prompt(n));
                }
            } else if polygon {
                // Select › Polygon: clicked corners (clockwise: window, counter-clockwise: crossing).
                if let Some(points) = region_select::polygon_clicks(state, &response, key, hover) {
                    let region = region_select::outline_region(&points);
                    if region.is_usable() {
                        let crossing = region_select::outline_crossing(&points);
                        let (objects, openings) = region_select::objects_in(state, vp, rect, &joints, &region, crossing);
                        region_select::finish(state, &objects, &openings, modifiers);
                    } else {
                        state.status = "The polygon has no area: click at least three corners around the objects".into();
                    }
                }
                if state.polygon.window == key && !state.polygon.points.is_empty() {
                    let mut pts = state.polygon.points.clone();
                    if let Some(h) = hover {
                        pts.push(h);
                    }
                    region_select::paint_outline(&painter, &pts, &pal, hover);
                    if response.hovered() {
                        state.status = format!(
                            "Polygon selection: corner {} (double-click, Enter, right-click or the first corner closes it; clockwise: window, counter-clockwise: crossing; Esc cancels)",
                            state.polygon.points.len() + 1
                        );
                    }
                }
            } else if let (true, Some(g)) = (response.clicked_by(PointerButton::Primary), legend_hit) {
                region_select::legend_click(state, g, modifiers);
            } else if let (true, true, Some(t)) = (response.clicked_by(PointerButton::Primary), state.probes.pin_on_click, probe_target.filter(|_| probe_reading.is_some())) {
                let n = state.probes.pin(t);
                state.status = format!("Probe {n} pinned (Results tab of the navigator: list, remove, clear)");
            } else if response.clicked_by(PointerButton::Primary) {
                let toggle = modifiers.shift || modifiers.command;
                let picked = region_select::hovered_set(hovered_joint, hovered_frame, hovered_area, hovered_load_area);
                let opening = hovered_opening.filter(|_| hovered_joint.is_none() && hovered_frame.is_none());
                if state.group_brush.is_some() {
                    // Assign › To group by clicking: Shift removes from the group.
                    if let Some(o) = opening.map(keystone_core::groups::ObjectRef::Opening).or(picked) {
                        let mut one = keystone_core::groups::ObjectSet::default();
                        one.insert(o);
                        state.brush(&one, modifiers.shift);
                    }
                } else if let Some(o) = opening {
                    if !toggle {
                        state.selection.clear();
                    }
                    if !state.selection.openings.insert(o) {
                        state.selection.openings.remove(&o);
                    }
                } else if let Some(o) = picked {
                    state.click_select(o, toggle);
                } else if !toggle {
                    state.selection.clear();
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
        Some(Tool::DrawCurvedFrame) => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    crate::drawing::place_point(state, p);
                }
            }
            if response.secondary_clicked() {
                state.area_draft.clear();
            }
        }
        Some(Tool::DrawJoint) => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    crate::drawing::place_point(state, p);
                }
            }
        }
        Some(Tool::DrawLoadArea) => {
            if response.clicked_by(PointerButton::Primary) {
                if state.floor.cells {
                    match &floor_cell {
                        Some(Ok(c)) => state.drawing(|s| s.add_floor_areas(std::slice::from_ref(c))),
                        Some(Err(e)) => state.status = format!("Floor load area: {e}"),
                        None => {}
                    }
                } else if let Some(p) = snap {
                    crate::drawing::place_point(state, p);
                }
            }
            if response.secondary_clicked() {
                if state.floor.draft.len() >= 3 {
                    state.finish_floor_polygon();
                } else {
                    state.floor.draft.clear();
                }
            }
        }
        Some(Tool::QuickDraw) => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(Ok(t)) = &quick {
                    quick_draw::apply(state, t);
                }
            }
        }
        Some(Tool::DrawArea | Tool::DrawOpening) => {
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

    // ---- extremes panel: a click selects the object ---------------------------------
    let mut over_panel = false;
    for (k, (r, obj)) in extreme_rows.iter().enumerate() {
        let resp = ui.interact(*r, ui.scope_id().with(("extreme_row", key, k)), Sense::click());
        if resp.hovered() {
            over_panel = true;
            painter.rect_stroke(*r, 2.0, Stroke::new(1.0, pal.selected), StrokeKind::Inside);
        }
        if resp.on_hover_text("Click to select this object").clicked() {
            select_extreme(state, *obj);
        }
    }

    // ---- result probes: pin with P, member diagrams on a double-click ------------------
    if let (true, Some(t)) = (response.hovered(), probe_target.filter(|_| probe_reading.is_some())) {
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if !typing && ui.input(|i| i.key_pressed(egui::Key::P) && i.modifiers.is_none()) {
            let n = state.probes.pin(t);
            state.status = format!("Probe {n} pinned (Results tab of the navigator: list, remove, clear)");
        }
    }
    if let (true, true, Some(f)) = (response.double_clicked(), showing_results, hovered_frame.or(selected_frame)) {
        state.probes.diagram = Some(probes::DiagramWindow { frame: f, x: None, source: None });
    }
    let readout = probe_reading.as_ref().filter(|_| state.probes.hover && response.hovered() && !over_panel && state.aids.picking.is_none());
    if let (Some(r), Some(h)) = (readout, hover) {
        let colour = probes::marker_colour(&pal);
        if let Some(at) = in_front(r.point).then(|| project(r.point)) {
            painter.circle_stroke(at, 5.0, Stroke::new(1.5, colour));
        }
        let mut lines = r.lines.clone();
        lines.push(r.place.clone());
        probes::draw_label(&painter, rect, h + vec2(16.0, -40.0), &lines, &pal, colour);
    }

    // ---- hover tooltip ------------------------------------------------------------------
    // (Not while the value under the pointer is written beside it.)
    if state.tool == Tool::Select && vp.box_start.is_none() && !flying && state.aids.picking.is_none() && !over_panel && readout.is_none() {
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
    if view_cube::show(ui, &painter, state, &mut vp.cube, key, rect, &pal) {
        events.pressed = true;
    }
    events
}
