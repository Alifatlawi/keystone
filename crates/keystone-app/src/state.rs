//! Application state: the model, undo history, selection, view and results.

use crate::viewport::camera::Camera;
use eframe::egui;
use keystone_core::*;
use keystone_solver::{AnalysisError, AnalysisResults};
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// Default number of undo steps kept (see [`State::history_limit`]).
pub const DEFAULT_HISTORY_LIMIT: usize = 1000;

static REVISION: AtomicU64 = AtomicU64::new(1);

/// A process-wide unique revision number (for change tracking by the 3D view).
pub fn next_revision() -> u64 {
    REVISION.fetch_add(1, Ordering::Relaxed)
}

/// How frames and areas are drawn in the model view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    /// Centre lines drawn by the 2D painter (also the fallback without a GPU).
    #[default]
    Wireframe,
    /// Solid members and slabs rendered on the GPU.
    Extruded,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Selection {
    pub joints: BTreeSet<JointId>,
    pub frames: BTreeSet<FrameId>,
    pub areas: BTreeSet<AreaId>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty()
    }

    pub fn clear(&mut self) {
        self.joints.clear();
        self.frames.clear();
        self.areas.clear();
    }

    /// Drops ids that no longer exist in the model.
    pub fn prune(&mut self, model: &Model) {
        self.joints.retain(|&j| model.joints.contains(j));
        self.frames.retain(|&f| model.frames.contains(f));
        self.areas.retain(|&a| model.areas.contains(a));
    }
}

/// Which points the drawing tools snap to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapOptions {
    /// Existing joints.
    pub joints: bool,
    /// Grid line intersections.
    pub grid: bool,
    /// Frame end points and midpoints.
    pub ends_mid: bool,
    /// Crossings of frames with each other and with grid lines.
    pub intersections: bool,
    /// Foot of the perpendicular from the previous point onto a frame.
    pub perpendicular: bool,
    /// Nearest point on a frame.
    pub on_line: bool,
    /// Midpoints of area edges.
    pub area_mid: bool,
    /// Guide lines: points on them and their crossings.
    pub guides: bool,
}

impl Default for SnapOptions {
    fn default() -> Self {
        Self { joints: true, grid: true, ends_mid: true, intersections: true, perpendicular: true, on_line: false, area_mid: false, guides: true }
    }
}

/// Default background of the model windows.
pub const DEFAULT_BACKGROUND: egui::Color32 = egui::Color32::BLACK;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    DrawFrame,
    DrawJoint,
    DrawArea,
}

/// Which part of the model is shown and drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPlane {
    ThreeD,
    /// Plan at grid level z[k].
    Plan(usize),
    /// Elevation in the XZ plane at grid y[k].
    ElevationXZ(usize),
    /// Elevation in the YZ plane at grid x[k].
    ElevationYZ(usize),
}

impl ViewPlane {
    /// Axis and coordinate of the view plane (`None` in the 3D view).
    pub fn coordinate(&self, grid: &GridSystem) -> Option<(usize, f64)> {
        let at = |v: &Vec<f64>, k: usize| v.get(k).copied().unwrap_or(0.0);
        match *self {
            Self::ThreeD => None,
            Self::Plan(k) => Some((2, at(&grid.z, k))),
            Self::ElevationXZ(k) => Some((1, at(&grid.y, k))),
            Self::ElevationYZ(k) => Some((0, at(&grid.x, k))),
        }
    }

    pub fn contains(&self, grid: &GridSystem, p: [f64; 3], tol: f64) -> bool {
        match self.coordinate(grid) {
            None => true,
            Some((axis, value)) => (p[axis] - value).abs() <= tol,
        }
    }

    /// Window title, e.g. "Plan  Z = 3.5 m" or "Elevation XZ  Y = 0 m".
    pub fn title(&self, grid: &GridSystem, units: &UnitSystem) -> String {
        let fmt = |v: f64| keystone_io::tables::fmt_num(units.to_display(Quantity::Length, v));
        let len = units.length.label();
        match (self, self.coordinate(grid)) {
            (Self::Plan(_), Some((_, v))) => format!("Plan  Z = {} {len}", fmt(v)),
            (Self::ElevationXZ(_), Some((_, v))) => format!("Elevation XZ  Y = {} {len}", fmt(v)),
            (Self::ElevationYZ(_), Some((_, v))) => format!("Elevation YZ  X = {} {len}", fmt(v)),
            _ => "3D View".into(),
        }
    }

    pub fn label(&self, grid: &GridSystem, units: &UnitSystem) -> String {
        let fmt = |v: f64| keystone_io::tables::fmt_num(units.to_display(Quantity::Length, v));
        match self.coordinate(grid) {
            None => "3D view".into(),
            Some((axis, v)) => {
                let kind = match self {
                    Self::Plan(_) => "Plan",
                    _ => "Elevation",
                };
                format!("{kind} {}={} {}", ["X", "Y", "Z"][axis], fmt(v), units.length.label())
            }
        }
    }

    /// Moves to the next/previous grid line.
    pub fn step(&mut self, grid: &GridSystem, delta: i32) {
        let bump = |k: &mut usize, n: usize| {
            if n > 0 {
                *k = (*k as i64 + delta as i64).clamp(0, n as i64 - 1) as usize;
            }
        };
        match self {
            Self::ThreeD => {}
            Self::Plan(k) => bump(k, grid.z.len()),
            Self::ElevationXZ(k) => bump(k, grid.y.len()),
            Self::ElevationYZ(k) => bump(k, grid.x.len()),
        }
    }

    /// Camera (yaw, pitch) in degrees for this view.
    pub fn camera_angles(&self) -> Option<(f64, f64)> {
        match self {
            Self::ThreeD => None,
            Self::Plan(_) => Some((-90.0, 90.0)),
            Self::ElevationXZ(_) => Some((-90.0, 0.0)),
            Self::ElevationYZ(_) => Some((0.0, 0.0)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ResultView {
    None,
    Deformed(ResultSource),
    Forces(ResultSource, usize),
    Reactions(ResultSource),
    Mode(CaseId, usize),
    /// Contours of a shell resultant (index into `RESULTANT_LABELS`).
    AreaForces(ResultSource, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayOptions {
    pub joint_labels: bool,
    pub frame_labels: bool,
    pub section_labels: bool,
    pub show_joints: bool,
    pub local_axes: bool,
    pub loads: Option<PatternId>,
    /// User multiplier on the automatic deformation/diagram scale.
    pub scale: f32,
    pub animate: bool,
    pub fill_diagrams: bool,
    pub show_values: bool,
    /// Frames are drawn.
    pub show_frames: bool,
    /// Areas are drawn.
    pub show_areas: bool,
    /// Support symbols are drawn.
    pub show_supports: bool,
    /// How frames and areas are coloured.
    pub color_mode: ColorMode,
}

/// How frames and areas are coloured in the model windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorMode {
    /// One colour per frame section and per shell section.
    #[default]
    Section,
    /// One colour per material.
    Material,
    /// Columns, beams, braces, slabs and walls.
    ObjectType,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            joint_labels: false,
            frame_labels: false,
            section_labels: false,
            show_joints: true,
            local_axes: false,
            loads: None,
            scale: 1.0,
            animate: true,
            fill_diagrams: true,
            show_values: true,
            show_frames: true,
            show_areas: true,
            show_supports: true,
            color_mode: ColorMode::Section,
        }
    }
}

/// One state of the model in the undo history.
struct Snapshot {
    /// The change that led to this state.
    description: String,
    /// The model after the change. Arenas and load lists are persistent, so
    /// snapshots share all unchanged parts with each other and the live model.
    model: Model,
}

/// The undo history as the History window shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryInfo<'a> {
    /// Every reachable state, oldest first; `descriptions[0]` is the oldest
    /// state still kept (the opened or new model until the limit drops it).
    pub descriptions: Vec<&'a str>,
    /// Index of the state the model is in now.
    pub current: usize,
}

pub struct AnalysisJob {
    rx: Receiver<Result<AnalysisResults, AnalysisError>>,
    pub started: Instant,
}

pub struct State {
    pub model: Model,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    /// Undo history: states before `position` can be undone to, states after
    /// it redone. Never empty.
    history: VecDeque<Snapshot>,
    position: usize,
    /// Maximum number of undo steps kept; older ones are dropped
    /// (`usize::MAX` keeps everything).
    pub history_limit: usize,
    pub selection: Selection,
    pub tool: Tool,
    pub camera: Camera,
    pub view: ViewPlane,
    pub display: DisplayOptions,
    pub results: Option<Arc<AnalysisResults>>,
    pub result_view: ResultView,
    pub job: Option<AnalysisJob>,
    pub status: String,
    pub messages: Vec<String>,
    pub show_messages: bool,
    pub draw_from: Option<[f64; 3]>,
    pub active_section: Option<SectionId>,
    pub active_shell_section: Option<ShellSectionId>,
    /// Corner points picked so far with the area tool.
    pub area_draft: Vec<[f64; 3]>,
    pub fit_requested: bool,
    /// Screen rectangle of the model view in the last frame.
    pub viewport_rect: egui::Rect,
    pub display_mode: DisplayMode,
    /// Changes whenever the model is replaced or edited.
    pub model_rev: u64,
    /// Changes whenever new analysis results arrive.
    pub results_rev: u64,
    /// Changes whenever the whole model is replaced (new / open).
    pub generation: u64,
    /// True when the hardware 3D view is available (set by the application).
    pub gpu: bool,
    pub snap: SnapOptions,
    /// Background colour of the model windows (Options > Colours).
    pub background: egui::Color32,
    /// World position under the pointer in the hovered model window.
    pub cursor: Option<[f64; 3]>,
    /// Fly-through navigation in the active window.
    pub flying: bool,
    /// Fly-through speed in m/s.
    pub fly_speed: f64,
    /// The selection before the last change (Select > Previous selection).
    pub previous_selection: Selection,
    /// Objects hidden in the active window (partial view; see `views`).
    pub visibility: crate::views::Visibility,
    /// Clip planes and section box of the active window.
    pub clip: crate::views::ClipState,
    /// Named views of this model (View > Save view). Kept for the session of
    /// the model: cleared on New/Open and not written to the model file.
    pub saved_views: Vec<crate::views::SavedView>,
    /// Work plane, guide lines and drawing input (not saved in the model file).
    pub aids: crate::drawing::DrawingAids,
    /// Design settings (saved with the model), design runs and design windows.
    pub design: crate::design::DesignState,
}

impl State {
    pub fn new(model: Model) -> Self {
        let active_section = model.sections.first_id();
        let active_shell_section = model.shell_sections.first_id();
        Self {
            model: model.clone(),
            path: None,
            dirty: false,
            history: VecDeque::from([Snapshot { description: "Initial model".into(), model }]),
            position: 0,
            history_limit: DEFAULT_HISTORY_LIMIT,
            selection: Selection::default(),
            tool: Tool::Select,
            camera: Camera::default(),
            view: ViewPlane::ThreeD,
            display: DisplayOptions::default(),
            results: None,
            result_view: ResultView::None,
            job: None,
            status: "Ready".into(),
            messages: Vec::new(),
            show_messages: false,
            draw_from: None,
            active_section,
            active_shell_section,
            area_draft: Vec::new(),
            fit_requested: true,
            viewport_rect: egui::Rect::NOTHING,
            display_mode: DisplayMode::Extruded,
            model_rev: next_revision(),
            results_rev: next_revision(),
            generation: next_revision(),
            gpu: false,
            snap: SnapOptions::default(),
            background: DEFAULT_BACKGROUND,
            cursor: None,
            flying: false,
            fly_speed: 0.0,
            previous_selection: Selection::default(),
            visibility: Default::default(),
            clip: Default::default(),
            saved_views: Vec::new(),
            aids: Default::default(),
            design: Default::default(),
        }
    }

    /// The selection as the core editing operations take it.
    pub fn edit_selection(&self) -> keystone_core::edit_ops::Selection {
        keystone_core::edit_ops::Selection {
            joints: self.selection.joints.clone(),
            frames: self.selection.frames.clone(),
            areas: self.selection.areas.clone(),
        }
    }

    pub fn units(&self) -> UnitSystem {
        self.model.display_units
    }

    /// Replaces the whole model (new / open), resetting history and results.
    pub fn replace_model(&mut self, model: Model, path: Option<PathBuf>) {
        let units = self.model.display_units;
        let keep = (self.display_mode, self.gpu, self.snap, self.background, self.history_limit);
        *self = Self::new(model);
        (self.display_mode, self.gpu, self.snap, self.background, self.history_limit) = keep;
        if self.path.is_none() && path.is_none() {
            self.model.display_units = units;
        }
        self.history[0].description = match path.as_ref().and_then(|p| p.file_name()) {
            Some(name) => format!("Opened {}", name.to_string_lossy()),
            None => "New model".into(),
        };
        self.path = path;
    }

    /// Applies an undoable edit. Any edit invalidates analysis results.
    ///
    /// Snapshots are cheap: the model's arenas and load lists are persistent,
    /// so cloning shares them and an edit copies only what it touches. An edit
    /// that changes nothing adds no undo step; the comparison skips every part
    /// still shared with the snapshot, so it costs about as much as the edit.
    pub fn edit(&mut self, description: &str, f: impl FnOnce(&mut Model)) {
        let before = self.model.clone();
        f(&mut self.model);
        if self.model == before {
            return;
        }
        // `before` also holds changes made outside `edit` (display units), so
        // undoing returns to exactly what was on screen.
        self.history[self.position].model = before;
        self.history.truncate(self.position + 1);
        self.history.push_back(Snapshot { description: description.to_string(), model: self.model.clone() });
        self.position += 1;
        while self.history.len() - 1 > self.history_limit.max(1) {
            self.history.pop_front();
            self.position -= 1;
        }
        self.after_change(description);
    }

    fn after_change(&mut self, description: &str) {
        self.dirty = true;
        self.model_rev = next_revision();
        self.selection.prune(&self.model);
        if self.active_section.is_none_or(|s| !self.model.sections.contains(s)) {
            self.active_section = self.model.sections.first_id();
        }
        if self.active_shell_section.is_none_or(|s| !self.model.shell_sections.contains(s)) {
            self.active_shell_section = self.model.shell_sections.first_id();
        }
        if self.results.take().is_some() {
            self.result_view = ResultView::None;
            self.status = format!("{description} — analysis results cleared");
        } else {
            self.status = description.to_string();
        }
    }

    pub fn can_undo(&self) -> bool {
        self.position > 0
    }

    pub fn can_redo(&self) -> bool {
        self.position + 1 < self.history.len()
    }

    pub fn undo(&mut self) {
        if self.can_undo() {
            self.jump_to(self.position - 1);
        }
    }

    pub fn redo(&mut self) {
        if self.can_redo() {
            self.jump_to(self.position + 1);
        }
    }

    /// The undo history: one description per state and the current position.
    pub fn history(&self) -> HistoryInfo<'_> {
        HistoryInfo {
            descriptions: self.history.iter().map(|s| s.description.as_str()).collect(),
            current: self.position,
        }
    }

    /// Undoes or redoes as many steps as needed to reach history state `index`
    /// (an index into [`HistoryInfo::descriptions`]). Display units stay as
    /// they are, as with a single undo.
    pub fn jump_to(&mut self, index: usize) {
        if index == self.position || index >= self.history.len() {
            return;
        }
        let units = self.model.display_units;
        let target = self.history[index].model.clone();
        self.history[self.position].model = std::mem::replace(&mut self.model, target);
        self.model.display_units = units;
        let from = std::mem::replace(&mut self.position, index);
        let status = if index < from {
            let what = &self.history[from].description;
            match from - index {
                1 => format!("Undo: {what}"),
                n => format!("Undid {n} steps"),
            }
        } else {
            let what = &self.history[index].description;
            match index - from {
                1 => format!("Redo: {what}"),
                n => format!("Redid {n} steps"),
            }
        };
        self.after_change(&status);
    }

    /// Changes display units without touching undo history or results.
    pub fn set_units(&mut self, units: UnitSystem) {
        if self.model.display_units != units {
            self.model.display_units = units;
            self.dirty = true;
        }
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let sel = self.selection.clone();
        let n = sel.joints.len() + sel.frames.len() + sel.areas.len();
        self.edit(&format!("Deleted {n} object(s)"), |m| {
            m.delete_areas(&sel.areas);
            m.delete_frames(&sel.frames);
            m.delete_joints(&sel.joints);
        });
        self.selection.clear();
    }

    pub fn select_all(&mut self) {
        let tol = self.model.merge_tolerance();
        let grid = &self.model.grid;
        let view = self.view;
        self.selection.joints =
            self.model.joints.iter().filter(|(_, j)| view.contains(grid, j.position, tol)).map(|(id, _)| id).collect();
        self.selection.frames = self
            .model
            .frames
            .iter()
            .filter(|(id, _)| {
                let (a, b) = self.model.frame_endpoints(*id);
                view.contains(grid, a, tol) && view.contains(grid, b, tol)
            })
            .map(|(id, _)| id)
            .collect();
        self.selection.areas = self
            .model
            .areas
            .iter()
            .filter(|(_, a)| a.joints.iter().all(|&j| view.contains(grid, self.model.joints[j].position, tol)))
            .map(|(id, _)| id)
            .collect();
    }

    /// Creates an area from the corner points picked with the area tool.
    pub fn finish_area(&mut self) {
        let points = std::mem::take(&mut self.area_draft);
        if points.len() < 3 {
            return;
        }
        let Some(section) = self.active_shell_section else {
            self.status = "Define a shell section before drawing areas".into();
            return;
        };
        let tol = self.model.merge_tolerance();
        if polygon_area(&points) <= tol * tol {
            self.status = "The picked points do not enclose an area".into();
            return;
        }
        self.edit("Drew area", |m| {
            let joints = points.iter().map(|&p| m.joint_at_or_add(p, tol)).collect();
            m.add_area(joints, section);
        });
    }

    pub fn run_analysis(&mut self, ctx: &egui::Context) {
        if self.job.is_some() {
            return;
        }
        let model = self.model.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = keystone_solver::analyze(&model);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.job = Some(AnalysisJob { rx, started: Instant::now() });
        self.status = "Analysing…".into();
    }

    pub fn poll_analysis(&mut self) {
        let Some(job) = &self.job else { return };
        let Ok(result) = job.rx.try_recv() else { return };
        self.job = None;
        self.messages.clear();
        match result {
            Ok(results) => {
                let s = &results.stats;
                let areas = if s.areas > 0 { format!(", {} areas", s.areas) } else { String::new() };
                self.messages.push(format!(
                    "Analysis complete: {} joints, {} frames{areas}, {} equations, {:.1} ms",
                    s.joints, s.frames, s.equations, s.elapsed_ms
                ));
                if let Some(n) = s.pdelta_iterations {
                    self.messages.push(format!("P-Delta converged in {n} iterations"));
                }
                self.messages.extend(results.warnings.iter().map(|w| format!("Warning: {w}")));
                self.status = self.messages[0].clone();
                self.show_messages = !results.warnings.is_empty();
                self.result_view = self
                    .model
                    .cases
                    .iter()
                    .find(|(_, c)| c.is_static())
                    .map(|(id, _)| ResultView::Deformed(ResultSource::Case(id)))
                    .or_else(|| self.model.cases.first_id().map(|id| ResultView::Mode(id, 0)))
                    .unwrap_or(ResultView::None);
                self.results = Some(Arc::new(results));
                self.results_rev = next_revision();
            }
            Err(e) => {
                self.messages.push(format!("Analysis failed: {e}"));
                self.status = self.messages[0].clone();
                self.show_messages = true;
            }
        }
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.model.title.clone());
        format!("Keystone — {name}{}", if self.dirty { " •" } else { "" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    fn moved(s: &mut State, dx: f64) {
        let j = s.model.joints.first_id().unwrap();
        s.edit(&format!("Moved by {dx}"), |m| m.joints[j].position[0] += dx);
    }

    fn x(s: &State) -> f64 {
        s.model.joints.values().next().unwrap().position[0]
    }

    #[test]
    fn edits_that_change_nothing_add_no_step() {
        let mut s = State::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
        s.edit("Nothing", |_| {});
        s.edit("Same value", |m| {
            let j = m.joints.first_id().unwrap();
            let name = m.joints[j].name.clone();
            m.joints[j].name = name;
        });
        s.edit("Kept every load", |m| m.frame_loads.retain(|_| true));
        assert!(!s.can_undo());
        assert_eq!(s.history().descriptions, ["Initial model"]);
        moved(&mut s, 1.0);
        assert!(s.can_undo());
    }

    #[test]
    fn undo_redo_and_jumps() {
        let mut s = State::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
        let x0 = x(&s);
        for k in 1..=5 {
            moved(&mut s, k as f64);
        }
        let h = s.history();
        assert_eq!(h.descriptions.len(), 6);
        assert_eq!((h.current, h.descriptions[5]), (5, "Moved by 5"));
        s.undo();
        assert_eq!(x(&s), x0 + 10.0);
        s.jump_to(1);
        assert_eq!((s.history().current, x(&s)), (1, x0 + 1.0));
        assert!(s.status.contains("Undid 3 steps"));
        s.jump_to(5);
        assert_eq!(x(&s), x0 + 15.0);
        assert!(!s.can_redo());
        s.jump_to(0);
        assert_eq!(x(&s), x0);
        s.redo();
        assert_eq!(x(&s), x0 + 1.0);
        // A new edit drops the steps that could be redone.
        moved(&mut s, 100.0);
        let h = s.history();
        assert_eq!(h.descriptions, ["Initial model", "Moved by 1", "Moved by 100"]);
        assert_eq!(h.current, 2);
        assert!(!s.can_redo());
    }

    #[test]
    fn history_is_capped_and_keeps_display_units() {
        let mut s = State::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
        s.history_limit = 3;
        for k in 1..=10 {
            moved(&mut s, k as f64);
        }
        let h = s.history();
        assert_eq!(h.descriptions, ["Moved by 7", "Moved by 8", "Moved by 9", "Moved by 10"]);
        assert_eq!(h.current, 3);
        s.set_units(UnitSystem::N_MM_C);
        s.jump_to(0);
        assert_eq!(s.units(), UnitSystem::N_MM_C);
        assert!(!s.can_undo());
    }
}
