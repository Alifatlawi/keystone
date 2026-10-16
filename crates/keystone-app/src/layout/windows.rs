//! Tiled model windows.
//!
//! Up to four [`ModelWindow`]s share the central area. Exactly one is active;
//! its view, camera, fit request, display mode and rectangle are *checked out*
//! into [`State`] (`state.view`, `state.camera`, ...), so every command, panel
//! and test that works on the state works on the active window. The slot of the
//! active window in the list is stale while it is checked out. Other windows
//! are drawn by temporarily loading their fields into the state. The partial
//! view and clipping (`state.visibility`, `state.clip`) are swapped in and out
//! the same way, without copying.

use super::icons::{Icon, icon_button_sized};
use crate::viewport::camera::Camera;
use crate::render_glue::Gfx;
use crate::state::{DisplayMode, State, ViewPlane};
use crate::views::{ClipState, Visibility};
use crate::viewport::{self, Picked, Viewport};
use eframe::egui::{self, Align2, CursorIcon, FontId, Pos2, Rect, Sense, Ui, pos2, vec2};
use keystone_core::GridSystem;

/// Height of a window title bar.
pub const TITLE_HEIGHT: f32 = 20.0;
/// Width of the gap (and splitter handle) between windows.
const GAP: f32 = 4.0;

/// One model window.
pub struct ModelWindow {
    /// Stable id; also the GPU render target key.
    pub id: u32,
    pub view: ViewPlane,
    pub camera: Camera,
    pub fit_requested: bool,
    pub mode: DisplayMode,
    /// Model view rectangle in the last frame.
    pub rect: Rect,
    pub(crate) viewport: Viewport,
    /// Objects hidden in this window (stale while the window is active).
    pub visibility: Visibility,
    /// Clipping of this window (stale while the window is active).
    pub clip: ClipState,
}

impl ModelWindow {
    fn new(id: u32, view: ViewPlane, mode: DisplayMode) -> Self {
        Self {
            id,
            view,
            camera: Camera::default(),
            fit_requested: true,
            mode,
            rect: Rect::NOTHING,
            viewport: Viewport::default(),
            visibility: Visibility::default(),
            clip: ClipState::default(),
        }
    }
}

/// Exchanges the partial view and clipping of the state and window `w`.
fn swap_view_masks(state: &mut State, w: &mut ModelWindow) {
    std::mem::swap(&mut state.visibility, &mut w.visibility);
    std::mem::swap(&mut state.clip, &mut w.clip);
}

/// " (partial view, clipped)" style suffix of a window title.
fn view_tags(vis: &Visibility, clip: &ClipState) -> String {
    let tags: Vec<&str> = [(!vis.is_empty(), "partial view"), (clip.is_active(), "clipped")].into_iter().filter(|t| t.0).map(|t| t.1).collect();
    if tags.is_empty() { String::new() } else { format!("  ({})", tags.join(", ")) }
}

/// How the model windows are tiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowArrangement {
    Single,
    /// Two windows side by side (3D left, plan right).
    #[default]
    TwoVertical,
    /// Two windows one above the other.
    TwoHorizontal,
    /// Two by two.
    FourGrid,
}

impl WindowArrangement {
    pub fn count(self) -> usize {
        match self {
            Self::Single => 1,
            Self::TwoVertical | Self::TwoHorizontal => 2,
            Self::FourGrid => 4,
        }
    }
}

/// The fields checked out into the state.
#[derive(Clone, Copy)]
struct Fields {
    view: ViewPlane,
    camera: Camera,
    fit_requested: bool,
    mode: DisplayMode,
    rect: Rect,
}

fn take(state: &State) -> Fields {
    Fields { view: state.view, camera: state.camera, fit_requested: state.fit_requested, mode: state.display_mode, rect: state.viewport_rect }
}

fn put(state: &mut State, f: Fields) {
    state.view = f.view;
    state.camera = f.camera;
    state.fit_requested = f.fit_requested;
    state.display_mode = f.mode;
    state.viewport_rect = f.rect;
}

fn store(state: &State, w: &mut ModelWindow) {
    let f = take(state);
    (w.view, w.camera, w.fit_requested, w.mode, w.rect) = (f.view, f.camera, f.fit_requested, f.mode, f.rect);
}

fn load(state: &mut State, w: &ModelWindow) {
    put(state, Fields { view: w.view, camera: w.camera, fit_requested: w.fit_requested, mode: w.mode, rect: w.rect });
}

/// Default view of the window in tiling slot `k`: 3D, the top plan (an XZ
/// elevation for planar frames with a single Y grid line), the elevations.
fn default_view(k: usize, grid: &GridSystem) -> ViewPlane {
    match k {
        0 => ViewPlane::ThreeD,
        1 if grid.y.len() <= 1 && grid.z.len() > 1 => ViewPlane::ElevationXZ(0),
        1 => ViewPlane::Plan(grid.z.len().saturating_sub(1)),
        2 => ViewPlane::ElevationXZ(0),
        _ => ViewPlane::ElevationYZ(0),
    }
}

/// A request from a window that the workbench acts on.
#[derive(Debug, Clone, Copy)]
pub struct ContextRequest {
    pub pos: Pos2,
    pub picked: Option<Picked>,
}

/// Title bar actions.
enum TitleAction {
    Mode(DisplayMode),
    ToggleMaximise,
    Close,
}

pub struct Windows {
    pub windows: Vec<ModelWindow>,
    pub active: usize,
    pub arrangement: WindowArrangement,
    /// Splitter positions as fractions of the central area (x, y).
    pub split: [f32; 2],
    /// Only the active window is shown, filling the area.
    pub maximised: bool,
    next_id: u32,
    generation: u64,
    /// Ids of closed windows whose GPU targets are still to be freed.
    closed: Vec<u32>,
}

impl Windows {
    /// The default layout: the state's (3D) view on the left, a plan of the top level on the right.
    pub fn new(state: &mut State) -> Self {
        let mut w = Self {
            windows: Vec::new(),
            active: 0,
            arrangement: WindowArrangement::Single,
            split: [0.5, 0.5],
            maximised: false,
            next_id: 0,
            generation: state.generation,
            closed: Vec::new(),
        };
        w.push(state, ViewPlane::ThreeD);
        w.set_arrangement(state, WindowArrangement::default());
        w
    }

    fn push(&mut self, state: &State, view: ViewPlane) {
        let id = self.next_id;
        self.next_id += 1;
        self.windows.push(ModelWindow::new(id, view, state.display_mode));
    }

    pub fn len(&self) -> usize {
        self.windows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// Id of the active window.
    pub fn active_id(&self) -> u32 {
        self.windows[self.active].id
    }

    /// Makes window `k` the active one (checks its fields out into the state).
    pub fn activate(&mut self, state: &mut State, k: usize) {
        if k == self.active || k >= self.windows.len() {
            return;
        }
        store(state, &mut self.windows[self.active]);
        swap_view_masks(state, &mut self.windows[self.active]);
        self.active = k;
        load(state, &self.windows[k]);
        swap_view_masks(state, &mut self.windows[k]);
        state.flying = false;
    }

    /// Shows `arrangement`, adding windows with default views or closing the
    /// last inactive ones as needed.
    pub fn set_arrangement(&mut self, state: &mut State, arrangement: WindowArrangement) {
        let n = arrangement.count();
        while self.windows.len() < n {
            let view = default_view(self.windows.len(), &state.model.grid);
            self.push(state, view);
        }
        while self.windows.len() > n {
            let k = (0..self.windows.len()).rev().find(|&k| k != self.active).expect("an inactive window");
            self.remove(state, k);
        }
        self.arrangement = arrangement;
        self.maximised = false;
        // Every window changed size.
        self.fit_all(state);
    }

    /// Removes window `k` (never the last one).
    fn remove(&mut self, state: &mut State, k: usize) {
        if self.windows.len() <= 1 {
            return;
        }
        if k == self.active {
            let next = if k + 1 < self.windows.len() { k + 1 } else { k - 1 };
            self.activate(state, next);
        }
        let w = self.windows.remove(k);
        self.closed.push(w.id);
        if self.active > k {
            self.active -= 1;
        }
    }

    /// Closes window `k` and picks the arrangement that fits the rest.
    pub fn close(&mut self, state: &mut State, k: usize) {
        if self.windows.len() <= 1 {
            return;
        }
        self.remove(state, k);
        self.arrangement = match (self.windows.len(), self.arrangement) {
            (1, _) => WindowArrangement::Single,
            (2, WindowArrangement::TwoHorizontal) => WindowArrangement::TwoHorizontal,
            (2, _) => WindowArrangement::TwoVertical,
            _ => WindowArrangement::FourGrid,
        };
        self.maximised = false;
        self.fit_all(state);
    }

    /// Requests a zoom to extents in every window.
    pub fn fit_all(&mut self, state: &mut State) {
        state.fit_requested = true;
        for w in &mut self.windows {
            w.fit_requested = true;
        }
    }

    /// Title of window `k` ("3D View", "Plan  Z = 3.5 m", ...).
    pub fn title(&self, state: &State, k: usize) -> String {
        let view = if k == self.active { state.view } else { self.windows[k].view };
        view.title(&state.model.grid, &state.units())
    }

    /// Partial view and clipping of window `k` (the active one from the state).
    pub fn view_masks<'a>(&'a self, state: &'a State, k: usize) -> (&'a Visibility, &'a ClipState) {
        if k == self.active { (&state.visibility, &state.clip) } else { (&self.windows[k].visibility, &self.windows[k].clip) }
    }

    /// Resets views after the model was replaced (new / open).
    fn sync_generation(&mut self, state: &mut State) {
        if self.generation == state.generation {
            return;
        }
        self.generation = state.generation;
        for (k, w) in self.windows.iter_mut().enumerate() {
            if k == self.active {
                // `State::new` has reset the checked-out fields (3D, fit, no partial view or clipping).
                state.view = default_view(k, &state.model.grid);
                state.fit_requested = true;
            } else {
                *w = ModelWindow { view: default_view(k, &state.model.grid), mode: w.mode, ..ModelWindow::new(w.id, ViewPlane::ThreeD, w.mode) };
            }
        }
    }

    /// Rectangles of the visible windows (window index, rect incl. title bar).
    fn tiles(&self, area: Rect) -> Vec<(usize, Rect)> {
        let n = self.windows.len();
        if self.maximised || n == 1 {
            return vec![(self.active.min(n - 1), area)];
        }
        let x = area.left() + area.width() * self.split[0];
        let y = area.top() + area.height() * self.split[1];
        let h = GAP / 2.0;
        let left = Rect::from_min_max(area.min, pos2(x - h, area.max.y));
        let right = Rect::from_min_max(pos2(x + h, area.min.y), area.max);
        let top = Rect::from_min_max(area.min, pos2(area.max.x, y - h));
        let bottom = Rect::from_min_max(pos2(area.min.x, y + h), area.max);
        match (self.arrangement, n) {
            (WindowArrangement::TwoHorizontal, 2) => vec![(0, top), (1, bottom)],
            (_, 2) => vec![(0, left), (1, right)],
            (_, 3) => vec![(0, left.intersect(top)), (1, right.intersect(top)), (2, bottom)],
            _ => vec![(0, left.intersect(top)), (1, right.intersect(top)), (2, left.intersect(bottom)), (3, right.intersect(bottom))],
        }
    }

    /// Draggable splitters between the tiles.
    fn splitters(&mut self, ui: &mut Ui, area: Rect) {
        let n = self.windows.len();
        if self.maximised || n == 1 {
            return;
        }
        let vertical = !(self.arrangement == WindowArrangement::TwoHorizontal && n == 2);
        let horizontal = self.arrangement == WindowArrangement::TwoHorizontal || n > 2;
        if vertical {
            let x = area.left() + area.width() * self.split[0];
            let r = Rect::from_min_max(pos2(x - GAP, area.top()), pos2(x + GAP, if n == 3 { area.top() + area.height() * self.split[1] } else { area.bottom() }));
            let resp = ui.interact(r, ui.scope_id().with("split_x"), Sense::drag()).on_hover_cursor(CursorIcon::ResizeHorizontal);
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                self.split[0] = ((p.x - area.left()) / area.width()).clamp(0.15, 0.85);
            }
        }
        if horizontal {
            let y = area.top() + area.height() * self.split[1];
            let r = Rect::from_min_max(pos2(area.left(), y - GAP), pos2(area.right(), y + GAP));
            let resp = ui.interact(r, ui.scope_id().with("split_y"), Sense::drag()).on_hover_cursor(CursorIcon::ResizeVertical);
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                self.split[1] = ((p.y - area.top()) / area.height()).clamp(0.15, 0.85);
            }
        }
    }

    /// Title bar of window `k`; returns a clicked action and whether it was pressed.
    fn title_bar(&self, ui: &mut Ui, state: &State, k: usize, rect: Rect) -> (Option<TitleAction>, bool) {
        let active = k == self.active;
        let id = self.windows[k].id;
        let visuals = ui.visuals().clone();
        let bg = if active { visuals.selection.bg_fill } else { visuals.widgets.noninteractive.bg_fill };
        let fg = if active { visuals.selection.stroke.color } else { visuals.text_color() };
        ui.painter().rect_filled(rect, 0.0, bg);
        let bar = ui.interact(rect, ui.scope_id().with(("title_bar", id)), Sense::click());
        let pressed = (bar.hovered() || bar.is_pointer_button_down_on()) && ui.input(|i| i.pointer.any_pressed());
        let n = k + 1;
        let title = self.title(state, k);
        let mut action = None;
        let gpu = state.gpu;
        let mode = if active { state.display_mode } else { self.windows[k].mode };
        let solid = gpu && mode == DisplayMode::Extruded;
        // Buttons from the right edge.
        let size = TITLE_HEIGHT - 2.0;
        let mut x = rect.right() - 1.0;
        let mut button = |ui: &mut Ui, icon: Icon, label: String, tip: &str, selected: bool, enabled: bool| {
            x -= size;
            let r = Rect::from_min_size(pos2(x, rect.top() + 1.0), vec2(size, size));
            x -= 2.0;
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
            icon_button_sized(&mut child, icon, &label, tip, selected, enabled, size).clicked()
        };
        if self.windows.len() > 1 {
            if button(ui, Icon::WindowClose, format!("Close window {n}"), "Close this window", false, true) {
                action = Some(TitleAction::Close);
            }
            let (icon, tip) = if self.maximised { (Icon::WindowRestore, "Restore the tiled windows") } else { (Icon::WindowMaximize, "Show only this window") };
            if button(ui, icon, format!("{tip} ({n})"), tip, false, true) {
                action = Some(TitleAction::ToggleMaximise);
            }
        }
        if button(ui, Icon::Wireframe, format!("Wireframe (window {n})"), "Centre-line wireframe in this window", !solid, true) {
            action = Some(TitleAction::Mode(DisplayMode::Wireframe));
        }
        let solid_tip = if gpu { "Solid members and slabs in this window" } else { "Hardware 3D view unavailable on this device" };
        if button(ui, Icon::Solid, format!("Solid (window {n})"), solid_tip, solid, gpu) {
            action = Some(TitleAction::Mode(DisplayMode::Extruded));
        }
        let text_rect = Rect::from_min_max(rect.min + vec2(8.0, 0.0), pos2(x - 4.0, rect.max.y));
        let painter = ui.painter().with_clip_rect(text_rect);
        let mut label = title;
        let (vis, clip) = self.view_masks(state, k);
        label.push_str(&view_tags(vis, clip));
        if state.flying && active {
            label.push_str("  (fly-through)");
        }
        painter.text(text_rect.left_center(), Align2::LEFT_CENTER, label, FontId::proportional(12.5), fg);
        (action, pressed)
    }

    /// Draws every visible window. Returns a right-click request, if any.
    pub fn show(&mut self, ui: &mut Ui, state: &mut State, mut gfx: Option<&mut Gfx>) -> Option<ContextRequest> {
        self.sync_generation(state);
        if let Some(g) = gfx.as_deref_mut() {
            for id in self.closed.drain(..) {
                g.free_window(id);
            }
        } else {
            self.closed.clear();
        }
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
        self.splitters(ui, area);
        state.cursor = None;
        let mut activate = None;
        let mut actions = Vec::new();
        let mut context = None;
        for (k, rect) in self.tiles(area) {
            let title = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + TITLE_HEIGHT));
            let content = Rect::from_min_max(pos2(rect.min.x, title.max.y), rect.max);
            let (action, pressed) = self.title_bar(ui, state, k, title);
            if let Some(a) = action {
                actions.push((k, a));
            }
            let active = k == self.active;
            let saved = (!active).then(|| take(state));
            if !active {
                load(state, &self.windows[k]);
            }
            let w = &mut self.windows[k];
            if !active {
                swap_view_masks(state, w);
            }
            let events = viewport::show(ui, state, &mut w.viewport, gfx.as_deref_mut(), w.id, content, active);
            if let Some(saved) = saved {
                store(state, w);
                put(state, saved);
                swap_view_masks(state, w);
            }
            if pressed || events.pressed {
                activate = Some(k);
            }
            if let Some((pos, picked)) = events.context {
                context = Some(ContextRequest { pos, picked });
                activate = Some(k);
            }
        }
        if let Some(k) = activate {
            self.activate(state, k);
        }
        for (k, a) in actions {
            match a {
                TitleAction::Mode(m) => {
                    if k == self.active {
                        state.display_mode = m;
                    } else {
                        self.windows[k].mode = m;
                    }
                }
                TitleAction::ToggleMaximise => {
                    self.activate(state, k);
                    self.maximised = !self.maximised;
                    self.fit_all(state);
                }
                TitleAction::Close => self.close(state, k),
            }
        }
        context
    }

    /// Short description of the active window for the status bar.
    pub fn describe_active(&self, state: &State) -> String {
        let mode = if state.gpu && state.display_mode == DisplayMode::Extruded { "solid" } else { "wireframe" };
        format!("Window {} of {}: {} ({mode})", self.active + 1, self.windows.len(), self.title(state, self.active))
    }

    /// Display mode of every window (the active one from the state).
    pub fn modes(&self, state: &State) -> Vec<DisplayMode> {
        self.windows.iter().enumerate().map(|(k, w)| if k == self.active { state.display_mode } else { w.mode }).collect()
    }

    /// View of every window (the active one from the state).
    pub fn views(&self, state: &State) -> Vec<ViewPlane> {
        self.windows.iter().enumerate().map(|(k, w)| if k == self.active { state.view } else { w.view }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    fn state() -> State {
        State::new(templates::space_frame(2, 6.0, 2, 5.0, 3, 3.5))
    }

    #[test]
    fn default_layout_is_3d_and_top_plan() {
        let mut s = state();
        let w = Windows::new(&mut s);
        assert_eq!(w.arrangement, WindowArrangement::TwoVertical);
        assert_eq!(w.views(&s), vec![ViewPlane::ThreeD, ViewPlane::Plan(3)]);
        assert_eq!(w.active, 0);
        assert_eq!(w.title(&s, 1), "Plan  Z = 10.5 m");
        assert_eq!(w.title(&s, 0), "3D View");
    }

    #[test]
    fn activation_checks_fields_in_and_out() {
        let mut s = state();
        let mut w = Windows::new(&mut s);
        s.camera.scale = 123.0;
        s.view = ViewPlane::ElevationXZ(1);
        w.activate(&mut s, 1);
        assert_eq!(s.view, ViewPlane::Plan(3));
        assert_ne!(s.camera.scale, 123.0);
        s.view = ViewPlane::Plan(2);
        w.activate(&mut s, 0);
        assert_eq!(s.view, ViewPlane::ElevationXZ(1));
        assert_eq!(s.camera.scale, 123.0);
        assert_eq!(w.views(&s), vec![ViewPlane::ElevationXZ(1), ViewPlane::Plan(2)]);
    }

    #[test]
    fn partial_views_and_clipping_are_per_window() {
        let mut s = state();
        let mut w = Windows::new(&mut s);
        let sel = crate::state::Selection { frames: s.model.frames.ids().take(2).collect(), ..Default::default() };
        let model = s.model.clone();
        s.visibility.show_only_selection(&model, &sel);
        s.clip.planes[0].enabled = true;
        let vis = s.visibility.clone();
        assert_eq!(view_tags(&s.visibility, &s.clip), "  (partial view, clipped)");
        w.activate(&mut s, 1);
        assert!(s.visibility.is_empty() && !s.clip.is_active());
        assert_eq!(w.view_masks(&s, 0).0, &vis);
        assert!(w.view_masks(&s, 0).1.is_active());
        w.activate(&mut s, 0);
        assert_eq!(s.visibility, vis);
        assert!(s.clip.is_active());
        assert!(w.view_masks(&s, 1).0.is_empty());
        assert_eq!(view_tags(&Visibility::default(), &ClipState::default()), "");
    }

    #[test]
    fn arrangements_add_and_close_windows() {
        let mut s = state();
        let mut w = Windows::new(&mut s);
        w.set_arrangement(&mut s, WindowArrangement::FourGrid);
        assert_eq!(w.len(), 4);
        assert_eq!(w.views(&s)[2..], [ViewPlane::ElevationXZ(0), ViewPlane::ElevationYZ(0)]);
        let ids: Vec<u32> = w.windows.iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![0, 1, 2, 3]);
        w.activate(&mut s, 3);
        w.set_arrangement(&mut s, WindowArrangement::TwoHorizontal);
        assert_eq!(w.len(), 2);
        // The active window survives.
        assert_eq!(w.active_id(), 3);
        assert_eq!(s.view, ViewPlane::ElevationYZ(0));
        w.close(&mut s, w.active);
        assert_eq!(w.len(), 1);
        assert_eq!(w.arrangement, WindowArrangement::Single);
        assert_eq!(w.active_id(), 0);
        assert_eq!(s.view, ViewPlane::ThreeD);
        let mut closed = w.closed.clone();
        closed.sort();
        assert_eq!(closed, vec![1, 2, 3]);
    }

    #[test]
    fn new_model_resets_views() {
        let mut s = state();
        let mut w = Windows::new(&mut s);
        w.windows[1].view = ViewPlane::ElevationXZ(0);
        s.replace_model(templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5), None);
        w.sync_generation(&mut s);
        assert_eq!(w.views(&s), vec![ViewPlane::ThreeD, ViewPlane::Plan(1)]);
    }

    #[test]
    fn planar_frames_get_an_elevation() {
        let mut s = State::new(templates::portal_frame_2d(3, 6.0, 4, 3.5));
        let w = Windows::new(&mut s);
        assert_eq!(w.views(&s), vec![ViewPlane::ThreeD, ViewPlane::ElevationXZ(0)]);
        assert_eq!(w.title(&s, 1), "Elevation XZ  Y = 0 m");
    }

    #[test]
    fn tiles_fill_the_area() {
        let mut s = state();
        let mut w = Windows::new(&mut s);
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        let t = w.tiles(area);
        assert_eq!(t.len(), 2);
        assert!(t[0].1.right() < t[1].1.left());
        w.set_arrangement(&mut s, WindowArrangement::FourGrid);
        let t = w.tiles(area);
        assert_eq!(t.len(), 4);
        for (_, r) in &t {
            assert!(area.contains_rect(*r));
        }
        w.maximised = true;
        assert_eq!(w.tiles(area), vec![(0, area)]);
    }
}
