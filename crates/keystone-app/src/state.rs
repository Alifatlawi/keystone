//! Application state: the editing [`Session`] (model, undo history,
//! selection, results, design runs; shared with the CLI and the iPad bridge)
//! plus what only the desktop UI needs (tool, camera, view, display options,
//! status line, drawing aids, design windows).
//!
//! `State` dereferences to its [`Session`], so `state.model`,
//! `state.selection` or `state.results` read the session's fields. Model
//! changes go through the session's commands; the `State` wrappers
//! ([`State::edit`], [`State::undo`], …) add the UI follow-up (status line,
//! result view, active sections).

use crate::viewport::camera::Camera;
use eframe::egui;
use keystone_core::*;
use keystone_session::{Changed, CommandResult, Session};
use std::path::PathBuf;

pub use keystone_session::{DEFAULT_HISTORY_LIMIT, HistoryInfo, Selection, next_revision};

/// How frames and areas are drawn in the model view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    /// Centre lines drawn by the 2D painter (also the fallback without a GPU).
    #[default]
    Wireframe,
    /// Solid members and slabs rendered on the GPU.
    Extruded,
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
    /// Background layers (DXF): end points, midpoints, centres and crossings.
    pub background: bool,
}

impl Default for SnapOptions {
    fn default() -> Self {
        Self { joints: true, grid: true, ends_mid: true, intersections: true, perpendicular: true, on_line: false, area_mid: false, guides: true, background: true }
    }
}

/// Default background of the model windows.
pub const DEFAULT_BACKGROUND: egui::Color32 = egui::Color32::BLACK;
/// Background of the model windows in the light interface theme.
pub const LIGHT_BACKGROUND: egui::Color32 = egui::Color32::from_rgb(250, 251, 253);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    DrawFrame,
    /// Curved frames: arcs by three points or about a centre ([`State::curve`]).
    DrawCurvedFrame,
    DrawJoint,
    DrawArea,
    /// Openings: a polygon of corners, or a rectangle from two opposite
    /// corners ([`State::opening_rect`]).
    DrawOpening,
    /// Floor load areas: pick cells bounded by frames, or corner joints.
    DrawLoadArea,
    /// Quick draw on the grid of a plan or elevation, or on the work plane in 3D (see [`QuickTool`]).
    QuickDraw,
}

/// What a click on the grid draws with [`Tool::QuickDraw`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickKind {
    /// A frame on the grid line segment under the pointer.
    #[default]
    Frames,
    /// Braces in the grid cell under the pointer.
    Braces,
    /// Secondary beams in the grid cell under the pointer.
    Beams,
    /// An area in the grid cell under the pointer.
    Areas,
}

impl QuickKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Frames => "frames",
            Self::Braces => "braces",
            Self::Beams => "secondary beams",
            Self::Areas => "areas",
        }
    }
}

/// The quick draw tool and its options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuickTool {
    pub kind: QuickKind,
    pub brace: keystone_core::edit::quick_draw::BraceKind,
    /// Number of secondary beams per cell.
    pub beams: usize,
    /// Secondary beams parallel to the first in-plane axis (X in plan and
    /// in XZ elevations, Y in YZ elevations), else to the second.
    pub along_u: bool,
    /// Braces and secondary beams get pinned ends (moment releases).
    pub pinned: bool,
}

impl Default for QuickTool {
    fn default() -> Self {
        Self { kind: QuickKind::Frames, brace: Default::default(), beams: 2, along_u: true, pinned: true }
    }
}

/// The floor load area tool: how areas are picked and what new ones get.
#[derive(Debug, Clone, PartialEq)]
pub struct FloorTool {
    /// Pick the cell of frames around the pointer (else corner joints one by one).
    pub cells: bool,
    /// Corner joints picked so far (corner mode).
    pub draft: Vec<JointId>,
    /// Distribution and loads of new load areas.
    pub distribution: Distribution,
    pub loads: Vec<LoadAreaLoad>,
}

impl Default for FloorTool {
    fn default() -> Self {
        Self { cells: true, draft: Vec::new(), distribution: Distribution::TwoWay, loads: Vec::new() }
    }
}

/// Name of the floor level at elevation `z`: a storey's name, or "Base" at
/// the bottom of the lowest storey (`None` without storeys or off the levels).
pub fn level_name(model: &Model, z: f64) -> Option<String> {
    let tol = model.merge_tolerance().max(1e-6);
    if let Some(k) = model.storey_with_floor_at(z, tol) {
        return Some(model.storeys_bottom_up()[k].1.name.clone());
    }
    model.storey_base().filter(|b| (b - z).abs() <= tol).map(|_| "Base".to_string())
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
    /// Plan or elevation at line `line` of direction `axis` (0 X/radius,
    /// 1 Y/angle, 2 Z) of grid system `system` (1 = the first of
    /// [`GridSystem::systems`]): a plan for Z lines, a vertical plane along
    /// X and Y lines (rotated with the system) and along radial lines.
    SystemLine { system: u16, axis: u8, line: u16 },
}

impl ViewPlane {
    /// The plane of the view as a point, normal and in-plane horizontal
    /// direction (`None` in the 3D view or when the grid line is gone).
    pub fn plane(&self, grid: &GridSystem) -> Option<keystone_core::GridPlane> {
        let at = |v: &Vec<f64>, k: usize| v.get(k).copied().unwrap_or(0.0);
        match *self {
            Self::ThreeD => None,
            Self::Plan(k) => Some(keystone_core::GridPlane { point: [0.0, 0.0, at(&grid.z, k)], normal: [0.0, 0.0, 1.0], u: [1.0, 0.0, 0.0] }),
            Self::ElevationXZ(k) => Some(keystone_core::GridPlane { point: [0.0, at(&grid.y, k), 0.0], normal: [0.0, 1.0, 0.0], u: [1.0, 0.0, 0.0] }),
            Self::ElevationYZ(k) => Some(keystone_core::GridPlane { point: [at(&grid.x, k), 0.0, 0.0], normal: [1.0, 0.0, 0.0], u: [0.0, 1.0, 0.0] }),
            Self::SystemLine { system, axis, line } => {
                let def = grid.systems.get((system as usize).checked_sub(1)?)?;
                def.line_plane(axis as usize, line as usize)
            }
        }
    }

    /// Axis and coordinate of the view plane (`None` in the 3D view and in
    /// elevations along rotated grid lines: see [`ViewPlane::plane`]).
    pub fn coordinate(&self, grid: &GridSystem) -> Option<(usize, f64)> {
        let at = |v: &Vec<f64>, k: usize| v.get(k).copied().unwrap_or(0.0);
        match *self {
            Self::ThreeD => None,
            Self::Plan(k) => Some((2, at(&grid.z, k))),
            Self::ElevationXZ(k) => Some((1, at(&grid.y, k))),
            Self::ElevationYZ(k) => Some((0, at(&grid.x, k))),
            Self::SystemLine { .. } => self.plane(grid)?.axis_aligned(),
        }
    }

    pub fn contains(&self, grid: &GridSystem, p: [f64; 3], tol: f64) -> bool {
        if let Some((axis, value)) = self.coordinate(grid) {
            return (p[axis] - value).abs() <= tol;
        }
        match self.plane(grid) {
            Some(pl) => pl.distance(p).abs() <= tol,
            None => true,
        }
    }

    /// Grid system, direction and line of a [`ViewPlane::SystemLine`] view, resolved.
    pub fn system_line(&self, grid: &GridSystem) -> Option<(GridDef, usize, usize)> {
        match *self {
            Self::SystemLine { system, axis, line } => {
                let def = grid.systems.get((system as usize).checked_sub(1)?)?.clone();
                (def.lines.get(axis as usize)?.len() > line as usize).then_some((def, axis as usize, line as usize))
            }
            _ => None,
        }
    }

    /// Window title, e.g. "Plan  Z = 3.5 m", "Plan  Level 2  Z = 7 m" (a
    /// storey's floor), "Elevation XZ  Y = 0 m" or "Elevation  Wing  X B".
    pub fn title(&self, model: &Model, units: &UnitSystem) -> String {
        let grid = &model.grid;
        let fmt = |v: f64| crate::util::fmt_num(units.to_display(Quantity::Length, v));
        let len = units.length.label();
        if let Some((def, axis, line)) = self.system_line(grid) {
            let l = &def.lines[axis][line];
            return match axis {
                2 if def.is_inclined() => format!("Inclined plane  {} {}  z = {} {len}", def.name, l.label, fmt(l.ordinate)),
                2 => format!("Plan  {} {}  Z = {} {len}", def.name, l.label, fmt(def.origin[2] + l.ordinate)),
                _ => format!("Elevation  {}  {} {}", def.name, def.kind.axis_names()[axis], l.label),
            };
        }
        match (self, self.coordinate(grid)) {
            (Self::Plan(_), Some((_, v))) => match level_name(model, v) {
                Some(name) => format!("Plan  {name}  Z = {} {len}", fmt(v)),
                None => format!("Plan  Z = {} {len}", fmt(v)),
            },
            (Self::ElevationXZ(_), Some((_, v))) => format!("Elevation XZ  Y = {} {len}", fmt(v)),
            (Self::ElevationYZ(_), Some((_, v))) => format!("Elevation YZ  X = {} {len}", fmt(v)),
            _ => "3D View".into(),
        }
    }

    pub fn label(&self, model: &Model, units: &UnitSystem) -> String {
        let fmt = |v: f64| crate::util::fmt_num(units.to_display(Quantity::Length, v));
        if let Some((def, axis, line)) = self.system_line(&model.grid) {
            let l = &def.lines[axis][line];
            return match axis {
                2 if def.is_inclined() => format!("Inclined plane {} {} z={} {}", def.name, l.label, fmt(l.ordinate), units.length.label()),
                2 => format!("Plan {} {} Z={} {}", def.name, l.label, fmt(def.origin[2] + l.ordinate), units.length.label()),
                _ => format!("Elevation {} {} {}", def.name, def.kind.axis_names()[axis], l.label),
            };
        }
        match self.coordinate(&model.grid) {
            None => "3D view".into(),
            Some((axis, v)) => {
                let kind = match self {
                    Self::Plan(_) => "Plan",
                    _ => "Elevation",
                };
                let name = if axis == 2 { level_name(model, v).map(|n| format!(" {n}")).unwrap_or_default() } else { String::new() };
                format!("{kind}{name} {}={} {}", ["X", "Y", "Z"][axis], fmt(v), units.length.label())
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
            Self::SystemLine { system, axis, line } => {
                let n = (*system as usize).checked_sub(1).and_then(|s| grid.systems.get(s)).map_or(0, |d| d.lines[(*axis as usize).min(2)].len());
                let mut k = *line as usize;
                bump(&mut k, n);
                *line = k as u16;
            }
        }
    }

    /// Camera (yaw, pitch) in degrees for this view: the view plane's
    /// horizontal direction points right (plans of a rotated grid system
    /// turn with it).
    pub fn camera_angles(&self, grid: &GridSystem) -> Option<(f64, f64)> {
        match self {
            Self::ThreeD => None,
            Self::Plan(_) => Some((-90.0, 90.0)),
            Self::ElevationXZ(_) => Some((-90.0, 0.0)),
            Self::ElevationYZ(_) => Some((0.0, 0.0)),
            Self::SystemLine { system, axis, .. } => {
                let def = grid.systems.get((*system as usize).checked_sub(1)?)?;
                if def.is_inclined() {
                    // Looking at the inclined plane along its normal (the
                    // camera on the normal's side; straight down: by its u).
                    let pl = self.plane(grid)?;
                    let n = pl.normal;
                    let pitch = n[2].clamp(-1.0, 1.0).asin().to_degrees();
                    let yaw = if n[0].hypot(n[1]) > 1e-6 { n[1].atan2(n[0]).to_degrees() } else { pl.u[1].atan2(pl.u[0]).to_degrees() - 90.0 };
                    return Some((yaw, pitch));
                }
                if *axis == 2 {
                    return Some((def.rotation - 90.0, 90.0));
                }
                let pl = self.plane(grid)?;
                Some((pl.u[1].atan2(pl.u[0]).to_degrees() - 90.0, 0.0))
            }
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
    /// Result values are written on diagrams, contours, deformed shapes and reactions.
    pub show_values: bool,
    /// Support reactions (display and table) in each joint's local axes
    /// 1, 2, 3 instead of global X, Y, Z (joints without local axes are
    /// the same either way).
    pub reactions_local: bool,
    /// Which result values are written (with `show_values`).
    pub value_labels: ValueLabels,
    /// Shell contours averaged at shared joints (off: each element's own values).
    pub smooth_contours: bool,
    /// The displacement component labelled on the deformed shape.
    pub deform_component: DeformComponent,
    /// Frames are drawn.
    pub show_frames: bool,
    /// Areas are drawn.
    pub show_areas: bool,
    /// Support symbols are drawn.
    pub show_supports: bool,
    /// How frames and areas are coloured.
    pub color_mode: ColorMode,
    /// Groups left out when colouring by group (their objects take the
    /// colour of their next group, or grey).
    pub uncoloured_groups: std::collections::BTreeSet<GroupId>,
    /// Floor load areas are drawn (outline and light fill).
    pub show_load_areas: bool,
    /// Floor load areas are coloured by the frame (or joints) that carry each part.
    pub tributary_map: bool,
    /// The analysis mesh of meshed areas is drawn, coloured by element quality.
    pub show_mesh: bool,
    /// Section cuts are drawn, with their forces while results are shown.
    pub show_section_cuts: bool,
    /// Result lines are drawn, with their diagrams while results are shown.
    pub show_result_lines: bool,
}

/// How frames and areas are coloured in the model windows.
pub use keystone_render::ColorMode;

/// Which result values are written on the model (RFEM "extreme values only",
/// SAP2000 "show values on diagram" at the controlling stations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValueLabels {
    /// Extremes of each object in plan and elevation windows, extremes of the
    /// model only in 3D windows (where per-object labels crowd the view).
    #[default]
    Auto,
    /// The largest positive and negative value of each member, area or support.
    ObjectExtremes,
    /// Only the largest positive and negative value of everything shown.
    GlobalExtremes,
    /// Every output station, mesh point or support (overlapping labels are left out).
    All,
}

impl ValueLabels {
    pub const ALL: [ValueLabels; 4] = [Self::Auto, Self::ObjectExtremes, Self::GlobalExtremes, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automatic (each object in plans, model in 3D)",
            Self::ObjectExtremes => "Extremes of each object",
            Self::GlobalExtremes => "Extremes of the model only",
            Self::All => "All values",
        }
    }

    /// Name used in saved views.
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ObjectExtremes => "object_extremes",
            Self::GlobalExtremes => "global_extremes",
            Self::All => "all",
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|v| v.key() == key).unwrap_or_default()
    }

    /// The mode used in a window showing `view` ([`ValueLabels::Auto`] resolved).
    pub fn resolve(self, view: ViewPlane) -> Self {
        match self {
            Self::Auto if view == ViewPlane::ThreeD => Self::GlobalExtremes,
            Self::Auto => Self::ObjectExtremes,
            m => m,
        }
    }
}

/// Displacement component of the deformed shape's labels and extremes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum DeformComponent {
    /// Total translation |u|.
    #[default]
    Total,
    X,
    Y,
    Z,
}

impl DeformComponent {
    pub const ALL: [DeformComponent; 4] = [Self::Total, Self::X, Self::Y, Self::Z];

    /// Name in the axis naming of the project (EN: |u|, uX; SAP: |U|, UX…),
    /// from the name table (global degrees of freedom).
    pub fn label(self, naming: keystone_core::AxisNaming) -> &'static str {
        let dofs = naming.global_dofs();
        match self {
            Self::Total if naming == keystone_core::AxisNaming::Sap => "|U|",
            Self::Total => "|u|",
            Self::X => dofs[0],
            Self::Y => dofs[1],
            Self::Z => dofs[2],
        }
    }

    /// The component of a global translation (the length for `Total`).
    pub fn of(self, d: &[f64]) -> f64 {
        match self {
            Self::Total => (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(),
            Self::X => d[0],
            Self::Y => d[1],
            Self::Z => d[2],
        }
    }
}

/// The project's axis and force naming (SAP names when no standards are set).
pub fn axis_naming(model: &keystone_core::Model) -> keystone_core::AxisNaming {
    crate::terms::naming(model)
}

/// Name of frame force component `comp` (0..6: P, V2, V3, T, M2, M3) in the
/// project's naming (EN: N, Vz, Vy, MT, Mz, My).
pub fn force_name(model: &keystone_core::Model, comp: usize) -> &'static str {
    axis_naming(model).name(keystone_solver::FORCE_LABELS[comp])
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
            reactions_local: false,
            value_labels: ValueLabels::default(),
            smooth_contours: true,
            deform_component: DeformComponent::default(),
            show_frames: true,
            show_areas: true,
            show_supports: true,
            color_mode: ColorMode::Section,
            uncoloured_groups: Default::default(),
            show_load_areas: true,
            tributary_map: false,
            show_mesh: false,
            show_section_cuts: true,
            show_result_lines: true,
        }
    }
}

pub struct State {
    /// Model, history, selection, results and design runs (see the module docs).
    pub session: Session,
    pub tool: Tool,
    pub camera: Camera,
    pub view: ViewPlane,
    pub display: DisplayOptions,
    pub result_view: ResultView,
    pub status: String,
    /// Messages of the last analysis or command (see `dialogs::messages`).
    pub messages: Vec<keystone_core::Message>,
    pub show_messages: bool,
    /// A command a window asked for, run by the app after the windows.
    pub run_command: Option<crate::layout::commands::Cmd>,
    pub draw_from: Option<[f64; 3]>,
    pub active_section: Option<SectionId>,
    pub active_shell_section: Option<ShellSectionId>,
    /// Corner points picked so far with the area or opening tool.
    pub area_draft: Vec<[f64; 3]>,
    /// The opening tool draws rectangles (two opposite corners) instead of polygons.
    pub opening_rect: bool,
    /// The area tool draws rectangles (two opposite corners, sides along the
    /// drawing plane's axes) instead of polygons.
    pub area_rect: bool,
    /// Options of the curved frame tool (its picked points are in `area_draft`).
    pub curve: crate::drawing::CurveTool,
    pub fit_requested: bool,
    /// Screen rectangle of the model view in the last frame.
    pub viewport_rect: egui::Rect,
    pub display_mode: DisplayMode,
    /// True when the hardware 3D view is available (set by the application).
    pub gpu: bool,
    pub snap: SnapOptions,
    /// Background colour of the model windows (Options > Colours).
    pub background: egui::Color32,
    /// The background set to match the interface theme (black in the dark
    /// theme, near-white in the light one), while `background` still has
    /// it; `None` once a colour is chosen in Options › Colours.
    pub background_auto: Option<egui::Color32>,
    /// 3D model windows show the view cube (Options › Colours).
    pub view_cube: bool,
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
    /// Design display and windows (the settings and runs are in the session).
    pub design_ui: crate::design::DesignUi,
    /// The floor load area tool and the defaults of new load areas.
    pub floor: FloorTool,
    /// The quick draw tool's options.
    pub quick: QuickTool,
    /// Select › Intersecting line: the next drag in a model window draws a
    /// line and selects the frames and areas it crosses.
    pub select_line: bool,
    /// Draw › Section cut: the next drag in a plan or elevation window draws
    /// a line through which a planar section cut is made.
    pub draw_cut: bool,
    /// Draw › Result line: the next drag in a plan or elevation window draws
    /// a result line.
    pub draw_result_line: bool,
    /// Section cut and storey results of the current results (on demand).
    pub post: crate::building::PostCache,
    /// Signature of the saved views, guides and work plane last written into
    /// the session (see `views::file`).
    pub(crate) workspace_signature: Option<crate::views::file::WorkspaceSignature>,
    /// Drawing, selecting and assigning also act on the similar floors or
    /// all floors (ETABS "one / similar / all stories"); see
    /// [`State::drawing`] and `crate::selection`.
    pub floor_scope: keystone_core::edit::FloorScope,
    /// The shape a drag (or clicks) in the select tool selects with.
    pub select_shape: SelectShape,
    /// Assign › To group by clicking: clicks and regions add objects to this
    /// group instead of selecting them (Shift removes).
    pub group_brush: Option<GroupId>,
    /// Objects found by Select › Find by label…, marked with an arrow until
    /// the next click in a model window.
    pub find_marker: Vec<keystone_core::groups::ObjectRef>,
    /// An analysis mesh element or generated joint found by number (Select ›
    /// Find by label…: FE element / FE node), marked like `find_marker`.
    pub find_mesh: Option<crate::selection::MeshMarker>,
    /// The selection polygon being clicked ([`SelectShape::Polygon`]).
    pub polygon: crate::selection::PolygonDraft,
    /// Colours of "colour by group" (see `selection::group_colours`).
    pub(crate) group_colours: crate::selection::GroupColourCache,
    pub(crate) assign_cache: crate::selection::AssignCache,
    /// DXF background layers (saved in the workspace section; `background`).
    pub backgrounds: crate::background::Backgrounds,
    /// Dimension objects (saved in the workspace section; `dimensions`).
    pub dimensions: crate::dimensions::Dimensions,
}

/// How the select tool selects by dragging (Alt+drag always draws a lasso).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectShape {
    /// A box: left to right a window, right to left a crossing selection.
    #[default]
    Box,
    /// A freehand outline: clockwise a window, counter-clockwise crossing.
    Lasso,
    /// A polygon of clicked corners (double-click, Enter or right-click
    /// closes it): clockwise a window, counter-clockwise crossing.
    Polygon,
    /// A parallelogram of three clicked corners (RFEM's rhomboid, for
    /// isometric views): first side to the right a window, to the left crossing.
    Rhomboid,
    /// An ellipse: centre, end of one semi-axis, the other semi-axis.
    Ellipse,
    /// A circular ring: centre, then the two radii.
    Ring,
}

impl SelectShape {
    /// The three-click shape of the screen geometry, if this is one.
    pub fn click_shape(self) -> Option<keystone_render::screen::ClickShape> {
        use keystone_render::screen::ClickShape;
        match self {
            SelectShape::Rhomboid => Some(ClickShape::Rhomboid),
            SelectShape::Ellipse => Some(ClickShape::Ellipse),
            SelectShape::Ring => Some(ClickShape::Ring),
            _ => None,
        }
    }

    /// What the next click of a three-click shape picks (`n` points so far).
    pub fn click_prompt(self, n: usize) -> &'static str {
        match (self, n) {
            (SelectShape::Rhomboid, 0) => "Rhomboid: click the first corner",
            (SelectShape::Rhomboid, 1) => "Rhomboid: click the second corner of the first side (to the right: window, to the left: crossing)",
            (SelectShape::Rhomboid, _) => "Rhomboid: click a corner of the opposite side",
            (SelectShape::Ellipse, 0) => "Ellipse: click the centre",
            (SelectShape::Ellipse, 1) => "Ellipse: click the end of the first semi-axis (to the right: window, to the left: crossing)",
            (SelectShape::Ellipse, _) => "Ellipse: click the width of the second semi-axis",
            (SelectShape::Ring, 0) => "Ring: click the centre",
            (SelectShape::Ring, 1) => "Ring: click the first radius (to the right: window, to the left: crossing)",
            (SelectShape::Ring, _) => "Ring: click the second radius",
            _ => "",
        }
    }
}

impl std::ops::Deref for State {
    type Target = Session;

    fn deref(&self) -> &Session {
        &self.session
    }
}

impl std::ops::DerefMut for State {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.session
    }
}

impl State {
    pub fn new(model: Model) -> Self {
        Self::with_session(Session::new(model))
    }

    /// The desktop state around an existing session (fresh UI state).
    pub fn with_session(session: Session) -> Self {
        let active_section = session.model.sections.first_id();
        let active_shell_section = session.model.shell_sections.first_id();
        let mut s = Self {
            session,
            tool: Tool::Select,
            camera: Camera::default(),
            view: ViewPlane::ThreeD,
            display: DisplayOptions::default(),
            result_view: ResultView::None,
            status: "Ready".into(),
            messages: Vec::new(),
            show_messages: false,
            run_command: None,
            draw_from: None,
            active_section,
            active_shell_section,
            area_draft: Vec::new(),
            opening_rect: false,
            area_rect: false,
            curve: Default::default(),
            fit_requested: true,
            viewport_rect: egui::Rect::NOTHING,
            display_mode: DisplayMode::Extruded,
            gpu: false,
            snap: SnapOptions::default(),
            background: DEFAULT_BACKGROUND,
            background_auto: Some(DEFAULT_BACKGROUND),
            view_cube: true,
            cursor: None,
            flying: false,
            fly_speed: 0.0,
            previous_selection: Selection::default(),
            visibility: Default::default(),
            clip: Default::default(),
            saved_views: Vec::new(),
            aids: Default::default(),
            design_ui: Default::default(),
            floor: FloorTool::default(),
            quick: QuickTool::default(),
            select_line: false,
            draw_cut: false,
            draw_result_line: false,
            post: Default::default(),
            workspace_signature: None,
            floor_scope: Default::default(),
            select_shape: SelectShape::Box,
            group_brush: None,
            find_marker: Vec::new(),
            find_mesh: None,
            polygon: Default::default(),
            group_colours: Default::default(),
            assign_cache: Default::default(),
            backgrounds: Default::default(),
            dimensions: Default::default(),
        };
        s.load_workspace();
        s
    }

    /// Replaces the whole model (new / open), resetting history, results and
    /// the view; display mode, snaps, background and history limit are kept.
    pub fn replace_model(&mut self, model: Model, path: Option<PathBuf>) {
        let keep = (self.display_mode, self.gpu, self.snap, self.background, self.background_auto, self.view_cube);
        let mut session = std::mem::replace(&mut self.session, Session::new(Model::default()));
        session.replace_model(model, path);
        *self = Self::with_session(session);
        (self.display_mode, self.gpu, self.snap, self.background, self.background_auto, self.view_cube) = keep;
    }

    /// Replaces the model by a recovered one (see
    /// [`Session::restore_recovery`]), resetting the view as
    /// [`State::replace_model`] does.
    pub fn restore_recovery(&mut self, recovery: keystone_session::Recovery) -> Result<(), keystone_io::IoError> {
        let keep = (self.display_mode, self.gpu, self.snap, self.background, self.background_auto, self.view_cube);
        let mut session = std::mem::replace(&mut self.session, Session::new(Model::default()));
        let result = session.restore_recovery(recovery);
        *self = Self::with_session(session);
        (self.display_mode, self.gpu, self.snap, self.background, self.background_auto, self.view_cube) = keep;
        result
    }

    /// Applies an undoable edit (see [`Session::edit`]) and reports it in
    /// the status line. Any edit invalidates analysis results.
    pub fn edit(&mut self, description: &str, f: impl FnOnce(&mut Model)) {
        if let Some(c) = self.session.edit(description, f) {
            self.after_change(c);
        }
    }

    /// An edit made in a table: tables whose rows the analysis does not use
    /// (storeys, section cuts) keep the analysis results.
    pub fn edit_table(&mut self, t: crate::tables::schema::TableId, description: &str, f: impl FnOnce(&mut Model)) {
        // Floor load area edits distribute the areas again in the same step.
        let regenerate = t == crate::tables::schema::TableId::LoadAreas;
        // Areas an edited or added opening cuts must be meshed.
        let openings = t == crate::tables::schema::TableId::Openings;
        let storeys = t == crate::tables::schema::TableId::Storeys;
        let f = |m: &mut Model| {
            let names: Vec<(keystone_core::StoreyId, String)> = if storeys { m.storeys.iter().map(|(id, s)| (id, s.name.clone())).collect() } else { Vec::new() };
            f(m);
            if regenerate {
                keystone_loads::area_to_frame::update(m);
            }
            if openings {
                m.mesh_cut_areas();
            }
            // Grid storey ranges and Z labels follow a renamed storey.
            let renames: Vec<(String, String)> =
                names.into_iter().filter_map(|(id, old)| m.storeys.get(id).filter(|s| s.name != old).map(|s| (old, s.name.clone()))).collect();
            if !renames.is_empty() {
                m.follow_storey_renames(&renames);
            }
        };
        let changed = if t.keeps_results() { self.session.edit_keeping_results(description, f) } else { self.session.edit(description, f) };
        if let Some(c) = changed {
            self.after_change(c);
        }
    }

    /// Shows the outcome of a session command: the change in the status line,
    /// or why it was refused.
    pub fn apply(&mut self, result: CommandResult) {
        match result {
            Ok(Some(c)) => self.after_change(c),
            Ok(None) => {}
            Err(e) => self.status = e.to_string(),
        }
    }

    /// UI follow-up of a model change: drawing sections that still exist,
    /// result display and status line.
    pub(crate) fn after_change(&mut self, c: Changed) {
        if self.active_section.is_none_or(|s| !self.session.model.sections.contains(s)) {
            self.active_section = self.session.model.sections.first_id();
        }
        if self.active_shell_section.is_none_or(|s| !self.session.model.shell_sections.contains(s)) {
            self.active_shell_section = self.session.model.shell_sections.first_id();
        }
        if c.results_cleared {
            self.result_view = ResultView::None;
            self.status = format!("{} — analysis results cleared", c.description);
        } else {
            self.status = c.description;
        }
    }

    pub fn undo(&mut self) {
        if let Some(c) = self.session.undo() {
            self.after_change(c);
        }
    }

    pub fn redo(&mut self) {
        if let Some(c) = self.session.redo() {
            self.after_change(c);
        }
    }

    /// Undoes or redoes as many steps as needed to reach history state `index`
    /// (see [`Session::jump_to`]).
    pub fn jump_to(&mut self, index: usize) {
        if let Some(c) = self.session.jump_to(index) {
            self.after_change(c);
        }
    }

    pub fn delete_selection(&mut self) {
        if let Some(c) = self.session.delete_selection() {
            self.after_change(c);
        }
    }

    pub fn select_all(&mut self) {
        let view = self.view;
        let s = &mut self.session;
        let tol = s.model.merge_tolerance();
        let grid = &s.model.grid;
        s.selection.joints = s.model.joints.iter().filter(|(_, j)| view.contains(grid, j.position, tol)).map(|(id, _)| id).collect();
        s.selection.frames = s
            .model
            .frames
            .iter()
            .filter(|(id, _)| crate::viewport::frame_in_view(&s.model, view, *id, tol))
            .map(|(id, _)| id)
            .collect();
        s.selection.areas = s
            .model
            .areas
            .iter()
            .filter(|(_, a)| a.joints.iter().all(|&j| view.contains(grid, s.model.joints[j].position, tol)))
            .map(|(id, _)| id)
            .collect();
    }

    /// Runs a drawing command and copies what it drew to the floors of
    /// [`State::floor_scope`], in the same undo step; the new objects join
    /// the current group (if any) in that step too.
    pub fn drawing(&mut self, f: impl FnOnce(&mut State)) {
        let mark = self.session.object_mark();
        let rev = self.session.model_rev;
        f(self);
        if self.session.model_rev != rev {
            if let Some(c) = self.session.copy_drawn_to_floors(&mark, self.floor_scope) {
                self.after_change(c);
            }
            if let Some(c) = self.session.join_current_group(&mark) {
                self.after_change(c);
            }
        }
    }

    /// Shows why the last edit was refused (an object of a locked group)
    /// in the status line. Called once per frame, after every window.
    pub fn report_lock_refusal(&mut self) {
        if let Some(v) = self.session.take_lock_refusal() {
            self.status = v.message;
        }
    }

    /// The storey whose floor the active plan view shows, as (index from
    /// the bottom, name).
    pub fn plan_storey(&self) -> Option<(usize, String)> {
        let (axis, z) = self.view.coordinate(&self.model.grid)?;
        if axis != 2 {
            return None;
        }
        let tol = self.model.merge_tolerance().max(1e-6);
        let k = self.model.storey_with_floor_at(z, tol)?;
        Some((k, self.model.storeys_bottom_up()[k].1.name.clone()))
    }

    /// Creates an area from the corner points picked with the area tool.
    pub fn finish_area(&mut self) {
        self.drawing(|s| s.finish_area_now());
    }

    fn finish_area_now(&mut self) {
        let points = std::mem::take(&mut self.area_draft);
        if points.len() < 3 {
            return;
        }
        if self.tool == Tool::DrawOpening {
            self.add_opening(&points);
            return;
        }
        let Some(section) = self.active_shell_section else {
            self.status = "Define a shell section before drawing areas".into();
            return;
        };
        let r = self.session.add_area(&points, section);
        self.apply(r);
    }

    /// Adds an opening through `points` and reports the areas it cuts.
    pub fn add_opening(&mut self, points: &[[f64; 3]]) {
        match self.session.add_opening(points) {
            Ok((id, cut, changed)) => {
                if let Some(c) = changed {
                    self.after_change(c);
                }
                self.selection.clear();
                self.selection.openings.insert(id);
                if cut.is_empty() {
                    self.status = "Added an opening that cuts no area (it lies outside every area or not in their plane)".into();
                }
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// True while the area or opening tool has corners picked.
    pub fn drafting_polygon(&self) -> bool {
        matches!(self.tool, Tool::DrawArea | Tool::DrawOpening) && !self.area_draft.is_empty()
    }

    /// Adds floor load areas with the tool's distribution and loads, and
    /// reports the distribution's warnings in the messages.
    pub fn add_floor_areas(&mut self, corners: &[Vec<JointId>]) {
        let (distribution, loads) = (self.floor.distribution, self.floor.loads.clone());
        match self.session.add_load_areas(corners, distribution, &loads) {
            Ok((ids, up)) => {
                if let Some(c) = up.changed {
                    self.after_change(c);
                }
                self.selection.load_areas = ids.into_iter().collect();
                self.report_floor_messages(&up.generation);
                if loads.is_empty() {
                    self.status.push_str(" (no loads yet: set them in Define › Floor load areas…)");
                }
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// Creates a load area from the corner joints picked with the tool.
    pub fn finish_floor_polygon(&mut self) {
        let corners = std::mem::take(&mut self.floor.draft);
        if corners.len() >= 3 {
            self.drawing(|s| s.add_floor_areas(&[corners]));
        }
    }

    /// Puts the warnings of a floor load distribution into the messages
    /// window (opened when there are any).
    pub fn report_floor_messages(&mut self, g: &keystone_loads::area_to_frame::Generation) {
        let msgs: Vec<keystone_core::Message> = g.messages().into_iter().map(|m| m.linked(&self.session.model)).collect();
        if !msgs.is_empty() {
            self.messages = msgs;
            self.show_messages = true;
        }
    }

    /// Regenerates the floor loads (Update): one undo step when they changed.
    pub fn update_floor_loads(&mut self) {
        let up = self.session.update_floor_loads("Updated floor loads");
        match up.changed {
            Some(c) => self.after_change(c),
            None => self.status = "Floor loads are up to date".into(),
        }
        self.report_floor_messages(&up.generation);
    }

    /// Turns the generated loads of `owners` into ordinary loads (one undo
    /// step) and says what happened in the status line.
    pub fn disconnect_generated(&mut self, owners: &[keystone_core::LoadOwner]) {
        match self.session.disconnect_generated(owners) {
            Ok((changed, d)) => {
                if let Some(c) = changed {
                    self.after_change(c);
                }
                let mut parts = Vec::new();
                if d.loads > 0 {
                    parts.push(format!("{} frame/joint load(s) are ordinary loads now", d.loads));
                }
                if d.load_areas > 0 {
                    parts.push(format!("{} floor load area(s) removed (their loads stay)", d.load_areas));
                }
                if d.patterns > 0 {
                    parts.push(format!("{} pattern(s) and {} case(s) are no longer generated (generating again makes new ones)", d.patterns, d.cases));
                }
                self.status = format!("Disconnected: {}", parts.join("; "));
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    pub fn run_analysis(&mut self, ctx: &egui::Context) {
        if let Some(up) = self.session.update_floor_loads_if_stale() {
            if let Some(c) = up.changed {
                self.after_change(c);
            }
        }
        let ctx = ctx.clone();
        if self.session.start_analysis(move || ctx.request_repaint()) {
            self.status = "Analysing…".into();
        }
    }

    pub fn poll_analysis(&mut self) {
        let Some(result) = self.session.poll_analysis() else { return };
        self.messages.clear();
        match result {
            Ok(results) => {
                let s = &results.stats;
                let areas = if s.areas > 0 { format!(", {} areas", s.areas) } else { String::new() };
                use keystone_core::Message;
                self.messages.push(Message::info(format!(
                    "Analysis complete: {} joints, {} frames{areas}, {} equations, {:.1} ms",
                    s.joints, s.frames, s.equations, s.elapsed_ms
                )));
                if let Some(n) = s.pdelta_iterations {
                    self.messages.push(Message::info(format!("P-Delta converged in {n} iterations")));
                }
                if !results.mesh.is_empty() {
                    self.messages.push(Message::info(results.mesh.summary.message()));
                }
                self.messages.extend(results.warnings.iter().cloned());
                self.status = self.messages[0].text.clone();
                let warned = results.warnings.iter().any(|w| w.severity != keystone_core::message::Severity::Info);
                if warned {
                    self.status.push_str(&format!(" ({} warning(s): see Analyze › Show messages)", results.warnings.len()));
                }
                self.show_messages = warned;
                let model = &self.session.model;
                self.result_view = model
                    .cases
                    .iter()
                    .find(|(_, c)| c.is_static())
                    .map(|(id, _)| ResultView::Deformed(ResultSource::Case(id)))
                    .or_else(|| model.cases.first_id().map(|id| ResultView::Mode(id, 0)))
                    .unwrap_or(ResultView::None);
            }
            Err(e) => {
                let m = e.message(&self.session.model);
                self.status = format!("Analysis failed: {}", m.text);
                self.messages.push(m);
                self.show_messages = true;
            }
        }
    }

    pub fn title(&self) -> String {
        format!("Keystone — {}{}", self.session.display_name(), if self.session.dirty { " •" } else { "" })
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
