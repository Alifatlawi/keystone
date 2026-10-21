//! The command table: every menu item, toolbar button and keyboard shortcut of
//! the workbench is one [`Command`] (label, tooltip, optional shortcut, optional
//! icon, enabled test, execute function). Commands without an execute function
//! are planned features: they are listed, disabled and explained as "Planned".

use super::icons::Icon;
use super::windows::WindowArrangement;
use crate::app::{KeystoneApp, Pending};
use crate::design::{self, DesignKind};
use crate::dimensions::{DimTool, MeasureKind};
use crate::drawing::Picking;
use crate::state::{DisplayMode, QuickKind, ResultView, SelectShape, State, Tool, ViewPlane};
use eframe::egui::{Context, Key, KeyboardShortcut, Modifiers};
use crate::dialogs::select_by::SelectBy;
use keystone_core::groups::ObjectKind;
use keystone_core::edit::FloorScope;
use keystone_core::{ResultSource, SupportPreset};

/// Identifies a command; the discriminant indexes [`COMMANDS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cmd {
    // File
    New,
    Open,
    Save,
    SaveAs,
    ImportSections,
    ExportCsv,
    ExportTables,
    ImportTables,
    ExportPicture,
    ProjectInfo,
    Report,
    Quit,
    // Edit
    Undo,
    Redo,
    Delete,
    Move,
    Replicate,
    Mirror,
    DivideFrames,
    JoinFrames,
    MergeJoints,
    Extrude,
    RemoveUnusedJoints,
    Disconnect,
    Connect,
    AlignJoints,
    AddPointToAreaEdge,
    AddOpening,
    DeleteOpenings,
    CurvedAreaEdges,
    TrimExtend,
    ChangeLabels,
    CopyStorey,
    // View
    View3D,
    ViewPlan,
    ViewXZ,
    ViewYZ,
    GridUp,
    GridDown,
    Fit,
    FitAll,
    ZoomIn,
    ZoomOut,
    Perspective,
    SetViewAngles,
    Solid,
    Wire,
    FlyThrough,
    OneWindow,
    TwoSideBySide,
    TwoStacked,
    FourWindows,
    ToggleExplorer,
    ToggleInspector,
    ToggleTableEditor,
    History,
    SaveView,
    ManageViews,
    Clipping,
    ShowOnlySelection,
    HideSelection,
    ShowAll,
    ShowOnlyPlane,
    GuideLines,
    BackgroundLayers,
    // Define
    ProjectStandards,
    Grid,
    CoordSystems,
    Materials,
    FrameSections,
    SectionDesigner,
    SectionLists,
    MemberSets,
    ShellSections,
    Diaphragms,
    JointConstraints,
    Storeys,
    LoadPatterns,
    LoadCases,
    Combinations,
    ComboWizard,
    NotionalLoads,
    SeismicLoads,
    WindLoads,
    SnowLoads,
    PatternLiveLoads,
    EarthPressure,
    FloorLoadAreas,
    DisconnectGenerated,
    JointPatterns,
    Spectra,
    TimeFunctions,
    NamedSets,
    Groups,
    SectionCuts,
    ResultLines,
    Parameters,
    // Draw
    ToolSelect,
    ToolJoint,
    ToolFrame,
    ToolCurvedFrame,
    ToolArea,
    ToolAreaRect,
    ToolOpening,
    ToolOpeningRect,
    CircularArea,
    ToolLoadArea,
    DrawSectionCut,
    DrawResultLine,
    SnapJoints,
    SnapGrid,
    SnapEndsMid,
    SnapIntersections,
    SnapPerpendicular,
    SnapOnLine,
    SnapAreaMid,
    SnapGuides,
    SnapBackground,
    WorkPlane,
    QuickDraw,
    QuickFrames,
    QuickBraces,
    QuickBeams,
    QuickAreas,
    DrawOnOne,
    DrawOnSimilar,
    DrawOnAll,
    DimAligned,
    DimHorizontal,
    DimVertical,
    DimAngular,
    DimRadius,
    DimLevel,
    EditDimensions,
    ShowDimensions,
    // Select
    SelectAll,
    ClearSelection,
    PreviousSelection,
    InvertSelection,
    SelectBySection,
    SelectByShellSection,
    SelectSupports,
    SelectGroup,
    SelectRule,
    SelectCoordinates,
    SelectPlane,
    SelectLabel,
    SelectProperty,
    SelectIntersecting,
    SelectLasso,
    SelectPolygon,
    SelectRhomboid,
    SelectEllipse,
    SelectRing,
    SelectPlanePoints,
    SelectPlanePolygon,
    FindObject,
    SelectAllJoints,
    SelectAllFrames,
    SelectAllAreas,
    SelectAllLoadAreas,
    // Assign
    SupportFixed,
    SupportPinned,
    SupportRoller,
    SupportFree,
    SupportRollerX,
    SupportRollerY,
    Supports,
    Releases,
    AssignSection,
    AssignShellSection,
    AreaMesh,
    AutoSelectList,
    PropertyModifiers,
    InsertionPoint,
    FrameLocalAxes,
    JointLocalAxes,
    AssignConstraints,
    LineSprings,
    AreaSprings,
    AreaEdges,
    JointLoads,
    FrameLoads,
    AreaLoads,
    FreeLoads,
    OpeningLoads,
    AssignJointPatterns,
    FloorAreasFromSelection,
    GroupBrush,
    // Analyze
    AnalysisOptions,
    Run,
    RunPanel,
    CheckModel,
    ModelReview,
    Messages,
    Buckling,
    // Display
    ShowModel,
    ShowDeformed,
    ShowForces,
    ShowReactions,
    ShowModes,
    ShowShellForces,
    MemberDiagrams,
    Tables,
    TimeHistoryPlot,
    StoreyPlot,
    SectionCutTable,
    ResultLineTable,
    StoreyTable,
    ShowJoints,
    JointLabels,
    FrameLabels,
    SectionLabels,
    LocalAxes,
    ShowLoadAreas,
    TributaryMap,
    ShowMesh,
    ShowSectionCuts,
    ShowResultLines,
    // Design
    SteelPreferences,
    SteelCombos,
    SteelStart,
    SteelDisplay,
    SteelClear,
    ConcretePreferences,
    ConcreteCombos,
    ConcreteStart,
    ConcreteDisplay,
    ConcreteClear,
    DesignTable,
    DesignOverview,
    DesignByStatus,
    LiveLoadReduction,
    DesignLabels,
    CheckSheet,
    OptimiseSteel,
    VerifySections,
    MemberSetFromSelection,
    DissolveMemberSets,
    GenerateMemberSets,
    DeflectionCheck,
    DriftCheck,
    // Options
    Colours,
    UnitsDecimals,
    // Tools
    ModelStatistics,
    PerformanceReport,
    MeasureDistance,
    MeasureAngle,
    MeasureArea,
    ScriptConsole,
    // Help
    Shortcuts,
    Documentation,
    About,
    // Home, recent models and the command search (P9-2)
    Home,
    NewFromExisting,
    CommandPalette,
}

pub type Exec = fn(&mut KeystoneApp, &Context);

pub struct Command {
    pub id: Cmd,
    /// Menu text.
    pub label: &'static str,
    /// Accessible label of the toolbar button (empty: the menu text).
    pub short: &'static str,
    pub tooltip: &'static str,
    pub shortcut: Option<KeyboardShortcut>,
    pub icon: Option<Icon>,
    pub enabled: fn(&State) -> bool,
    /// Shown as a toggle when present.
    pub checked: Option<fn(&KeystoneApp) -> bool>,
    /// `None` for planned features.
    pub execute: Option<Exec>,
    /// Bare-key shortcut that is disabled while flying through the model.
    pub tool_key: bool,
}

impl Command {
    /// Accessible label for toolbar buttons.
    pub fn button_label(&self) -> &'static str {
        if self.short.is_empty() { self.label } else { self.short }
    }

    pub fn is_planned(&self) -> bool {
        self.execute.is_none()
    }

    pub fn is_enabled(&self, state: &State) -> bool {
        !self.is_planned() && (self.enabled)(state)
    }

    pub fn is_checked(&self, app: &KeystoneApp) -> bool {
        self.checked.is_some_and(|f| f(app))
    }

    /// Tooltip including the shortcut, or "Planned".
    pub fn hover_text(&self, ctx: &Context) -> String {
        if self.is_planned() {
            return format!("{}: Planned", self.label.trim_end_matches('…'));
        }
        match &self.shortcut {
            Some(s) => format!("{} ({})", self.tooltip, ctx.format_shortcut(s)),
            None => self.tooltip.to_string(),
        }
    }

    const fn short(mut self, s: &'static str) -> Self {
        self.short = s;
        self
    }

    const fn key(mut self, m: Modifiers, k: Key) -> Self {
        self.shortcut = Some(KeyboardShortcut::new(m, k));
        self
    }

    const fn tool_key(mut self, k: Key) -> Self {
        self.shortcut = Some(KeyboardShortcut::new(Modifiers::NONE, k));
        self.tool_key = true;
        self
    }

    const fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }

    const fn when(mut self, f: fn(&State) -> bool) -> Self {
        self.enabled = f;
        self
    }

    const fn check(mut self, f: fn(&KeystoneApp) -> bool) -> Self {
        self.checked = Some(f);
        self
    }

    const fn run(mut self, f: Exec) -> Self {
        self.execute = Some(f);
        self
    }
}

fn always(_: &State) -> bool {
    true
}

const fn c(id: Cmd, label: &'static str, tooltip: &'static str) -> Command {
    Command { id, label, short: "", tooltip, shortcut: None, icon: None, enabled: always, checked: None, execute: None, tool_key: false }
}

/// A planned feature (listed, disabled).
const fn planned(id: Cmd, label: &'static str) -> Command {
    c(id, label, "Planned")
}

fn has_selection(s: &State) -> bool {
    !s.selection.is_empty()
}
fn has_results(s: &State) -> bool {
    s.results.is_some()
}
fn idle(s: &State) -> bool {
    s.job.is_none()
}
fn has_joints_selected(s: &State) -> bool {
    !s.selection.joints.is_empty()
}
fn has_frames_selected(s: &State) -> bool {
    !s.selection.frames.is_empty()
}
fn has_areas_selected(s: &State) -> bool {
    !s.selection.areas.is_empty()
}
fn is_2d_view(s: &State) -> bool {
    s.view != ViewPlane::ThreeD
}
fn has_time_history(s: &State) -> bool {
    s.results.as_ref().is_some_and(|r| r.cases.values().any(|c| matches!(c, keystone_solver::CaseResult::TimeHistory(_))))
}
fn has_static_results(s: &State) -> bool {
    first_source(s).is_some()
}
fn has_modal_results(s: &State) -> bool {
    first_modal(s).is_some()
}
fn design_idle(s: &State) -> bool {
    s.design.busy_with().is_none()
}
fn has_design(s: &State, kind: DesignKind) -> bool {
    design::valid_run(s, kind).is_some()
}
/// Select › Lasso / Polygon: toggles the shape of the select tool (back to a box).
fn select_shape(app: &mut KeystoneApp, shape: SelectShape) {
    let on = app.state.select_shape != shape;
    app.set_tool(Tool::Select);
    app.state.select_shape = if on { shape } else { SelectShape::Box };
    app.state.status = match app.state.select_shape {
        SelectShape::Box => "Box selection: left to right selects what lies wholly inside, right to left also what it touches".into(),
        SelectShape::Lasso => "Lasso: drag around the objects (clockwise: wholly inside, counter-clockwise: touching too)".into(),
        SelectShape::Polygon => "Polygon: click the corners (clockwise: wholly inside, counter-clockwise: touching too)".into(),
        s @ (SelectShape::Rhomboid | SelectShape::Ellipse | SelectShape::Ring) => format!("{} (Esc cancels)", s.click_prompt(0)),
    };
}

fn one_designed_frame(s: &State) -> bool {
    s.selection.frames.len() == 1 && s.selection.frames.iter().all(|&f| design::row_of(s, f).is_some())
}
fn has_storey_results(s: &State) -> bool {
    s.results.is_some() && !s.model.storeys.is_empty()
}
fn has_cut_results(s: &State) -> bool {
    s.results.is_some() && !s.model.section_cuts.is_empty()
}
fn has_line_results(s: &State) -> bool {
    s.results.is_some() && !s.model.result_lines.is_empty()
}
fn has_shell_results(s: &State) -> bool {
    has_static_results(s) && !s.model.areas.is_empty()
}

/// The result source currently shown, or the first static one.
pub(crate) fn first_source(s: &State) -> Option<ResultSource> {
    let res = s.results.as_ref()?;
    match s.result_view {
        ResultView::Deformed(src) | ResultView::Forces(src, _) | ResultView::Reactions(src) | ResultView::AreaForces(src, _) => Some(src),
        _ => keystone_io::tables::results::static_sources(&s.model, res).first().map(|x| x.0),
    }
}

fn first_modal(s: &State) -> Option<keystone_core::CaseId> {
    let res = s.results.as_ref()?;
    s.model.cases.ids().find(|&id| res.modal(id).is_some())
}

fn show_result(app: &mut KeystoneApp, f: impl Fn(ResultSource) -> ResultView) {
    if let Some(src) = first_source(&app.state) {
        app.state.result_view = f(src);
    }
}

fn plan_level(s: &State) -> usize {
    match s.view {
        ViewPlane::Plan(k) => k,
        _ => s.model.grid.z.len().saturating_sub(1),
    }
}

fn level(view: ViewPlane) -> usize {
    match view {
        ViewPlane::Plan(k) | ViewPlane::ElevationXZ(k) | ViewPlane::ElevationYZ(k) => k,
        ViewPlane::ThreeD | ViewPlane::SystemLine { .. } => 0,
    }
}

/// Shows only the objects of the active plan or elevation and turns the window to 3D.
fn show_only_plane(app: &mut KeystoneApp) {
    let s = &mut app.state;
    let title = s.view.title(&s.model, &s.units());
    let set = crate::views::plane_objects(&s.model, s.view);
    s.visibility.show_only(&s.session.model, &set);
    s.view = ViewPlane::ThreeD;
    let default = crate::viewport::camera::Camera::default();
    s.camera.yaw = default.yaw;
    s.camera.pitch = default.pitch;
    s.fit_requested = true;
    s.status = format!("3D view of {title}");
}

/// The active window shows the plan at elevation `z` (a Z grid line; one is
/// added when the floor has none).
pub(crate) fn plan_at(app: &mut KeystoneApp, z: f64) {
    let tol = app.state.model.merge_tolerance().max(1e-6);
    if !app.state.model.grid.z.iter().any(|&g| (g - z).abs() <= tol) {
        app.state.edit("Added a Z grid line at the floor", keystone_core::edit::ensure_level_lines);
    }
    if let Some(k) = app.state.model.grid.z.iter().position(|&g| (g - z).abs() <= tol) {
        app.set_view(ViewPlane::Plan(k));
        app.state.fit_requested = true;
    }
}

/// Shows only storey `k` of the grid in the active window.
pub(crate) fn show_only_storey(app: &mut KeystoneApp, k: usize) {
    let s = &mut app.state;
    let set = crate::views::storey_objects(&s.model, k);
    s.visibility.show_only(&s.session.model, &set);
    s.status = format!("Showing {}", crate::views::storey_label(&s.model, k));
}

/// Gives the selected joints the support type of `preset` (one undo step).
fn support_preset(app: &mut KeystoneApp, preset: SupportPreset) {
    let joints = app.state.assign_targets().joints;
    let r = app.state.session.assign_support_preset(&joints, preset);
    app.state.apply(r);
}

/// Joins chains of collinear frames (the selected frames, or every frame when
/// none is selected) back into single members, as one undoable edit.
fn join_frames(app: &mut KeystoneApp, _: &Context) {
    let frames = app.state.selected_frames_or_all();
    let r = app.state.session.join_frames(&frames);
    app.state.apply(r);
}

/// Design > Member sets > Member set from selection: the selected frames
/// become one set (one undoable edit).
fn member_set_from_selection(app: &mut KeystoneApp, _: &Context) {
    let frames = app.state.selection.frames.clone();
    let r = app.state.session.create_member_set(&frames);
    app.state.apply(r);
}

/// Design > Member sets > Dissolve: removes the sets of the selected frames.
fn dissolve_member_sets(app: &mut KeystoneApp, _: &Context) {
    let frames = app.state.selection.frames.clone();
    let r = app.state.session.dissolve_member_sets(&frames);
    app.state.apply(r);
}

/// Design > Member sets > Generate: a set for every chain of collinear frames
/// (the selected frames, or all frames) that are not in a set yet.
fn generate_member_sets(app: &mut KeystoneApp, _: &Context) {
    let frames = app.state.selected_frames_or_all();
    let r = app.state.session.generate_member_sets(&frames);
    app.state.apply(r);
}

/// Select › All of type: every object of `kind` (replacing the selection).
fn select_all_of(app: &mut KeystoneApp, kind: ObjectKind) {
    let rule = keystone_core::groups::SelectionRule::all_of(&[kind]);
    let objects = app.state.session.evaluate_rule(&rule);
    crate::dialogs::groups::select(&mut app.state, &objects, keystone_session::SelectMode::Replace, &kind.label().to_lowercase());
}

fn open_table(app: &mut KeystoneApp, table: crate::tables::schema::TableId) {
    app.table_editor.open = true;
    app.table_editor.set_table(table);
}

/// Draw › Quick draw …: the quick draw tool with what it draws.
fn dimension(app: &mut KeystoneApp, tool: DimTool) {
    app.state.draw_from = None;
    crate::dimensions::start_dimension(&mut app.state, tool);
}

fn dimensioning(app: &KeystoneApp, tool: DimTool) -> bool {
    matches!(app.state.aids.picking, Some(Picking::Dimension(t, _)) if t == tool)
}

fn measuring(app: &KeystoneApp, kind: MeasureKind) -> bool {
    matches!(app.state.aids.picking, Some(Picking::Measure(k, _)) if k == kind)
}

fn quick(app: &mut KeystoneApp, kind: QuickKind) {
    app.set_tool(Tool::QuickDraw);
    app.state.quick.kind = kind;
}

fn zoom(app: &mut KeystoneApp, factor: f64) {
    let r = app.state.viewport_rect;
    if r.is_positive() {
        app.state.camera.zoom_at(r, r.center(), factor);
    }
}

use Cmd::*;

/// Every command, in [`Cmd`] order.
pub static COMMANDS: &[Command] = &[
    // ---- File ----
    c(New, "New model…", "Start a new model from a template").short("New").key(Modifiers::COMMAND, Key::N).icon(Icon::New).run(|a, _| a.dialogs.new_model.open = true),
    c(Open, "Open…", "Open a model file").short("Open").key(Modifiers::COMMAND, Key::O).icon(Icon::Open).run(|a, _| a.request(Pending::Open)),
    c(Save, "Save", "Save the model").short("Save").key(Modifiers::COMMAND, Key::S).icon(Icon::Save).run(|a, _| {
        a.save(false);
    }),
    c(SaveAs, "Save as…", "Save the model under a new name").key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S).run(|a, _| {
        a.save(true);
    }),
    c(ImportSections, "Import frame sections from CSV…", "Read section shapes from a CSV table (opens the frame sections window)").run(|a, _| {
        a.dialogs.sections.open = true;
        a.dialogs.sections.start_import(&mut a.state);
    }),
    c(ExportCsv, "Export results to CSV…", "Open the results tables to export them as CSV").when(has_results).run(|a, _| a.tables.open = true),
    c(ExportTables, "Export tables to Excel…", "Choose input and result tables (or a saved table set) and a filter, and export them to an Excel workbook or CSV files in the units of the screen").run(|a, _| a.table_editor.exchange.open_sets(&a.state)),
    c(ImportTables, "Import tables from Excel…", "Read an edited Excel workbook or CSV file into the model: every change is listed first, then applied as one undoable step").run(|a, _| a.table_editor.exchange.pick_and_import(&mut a.state, None)),
    c(ExportPicture, "Export picture…", "Save the model view as it is on screen (with labels, loads, diagrams and legend) as a PNG picture").run(|a, _| a.dialogs.picture.start(&mut a.state)),
    c(ProjectInfo, "Project information…", "Project name and number, client, engineer, checker, date and revision: printed on the report cover and page headers").run(|a, _| a.dialogs.project_info.open(&a.state)),
    c(Report, "Report…", "The structural analysis report: chapters, options per chapter, page preview, export to PDF or Word").run(|a, _| a.dialogs.report.open(&a.state)),
    c(Quit, "Quit", "Close Keystone").run(|a, _| a.request(Pending::Quit)),
    // ---- Edit ----
    c(Undo, "Undo", "Undo the last change").short("Undo").key(Modifiers::COMMAND, Key::Z).icon(Icon::Undo).when(|s| s.can_undo()).run(|a, _| a.state.undo()),
    c(Redo, "Redo", "Redo the change undone last").short("Redo").key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z).icon(Icon::Redo).when(|s| s.can_redo()).run(|a, _| a.state.redo()),
    c(Delete, "Delete selection", "Delete the selected objects").key(Modifiers::NONE, Key::Delete).when(has_selection).run(|a, _| a.state.delete_selection()),
    c(Move, "Move…", "Move the selected objects by an offset").short("Move objects").icon(Icon::Move).when(has_selection).run(|a, _| a.edit.open_move()),
    c(Replicate, "Replicate…", "Copy the selection along a line, around an axis or through a mirror plane").short("Replicate objects").icon(Icon::Replicate).when(has_selection).run(|a, _| a.edit.open_replicate(0)),
    c(Mirror, "Mirror…", "Mirror a copy of the selection through a plane").short("Mirror objects").icon(Icon::Mirror).when(has_selection).run(|a, _| a.edit.open_replicate(2)),
    c(DivideFrames, "Divide frames…", "Split the selected frames into equal parts or where they cross").short("Divide frames into parts").icon(Icon::Divide).when(has_frames_selected).run(|a, _| a.edit.open_divide()),
    c(JoinFrames, "Join frames", "Join consecutive collinear frames with the same section back into one member (the selected frames, or all frames when nothing is selected)").run(join_frames),
    c(MergeJoints, "Merge joints…", "Merge joints that are closer than a tolerance").run(|a, _| a.edit.open_merge(&a.state)),
    c(Extrude, "Extrude…", "Sweep selected joints into frames or selected frames into areas").short("Extrude objects").icon(Icon::Extrude).when(has_selection).run(|a, _| a.edit.open_extrude()),
    c(RemoveUnusedJoints, "Remove unused joints", "Delete joints that no frame or area uses and that carry nothing").run(|a, _| {
        let change = a.state.session.remove_unused_joints();
        a.state.apply(Ok(change));
    }),
    c(Disconnect, "Disconnect joints", "Give every frame and area at the selected joints its own joint (the objects no longer share it)").when(has_joints_selected).run(|a, _| {
        let joints = a.state.selection.joints.clone();
        let r = a.state.session.disconnect_joints(&joints);
        a.state.apply(r);
    }),
    c(Connect, "Connect joints", "Merge the selected joints that are at the same place (undoes Disconnect)").when(has_joints_selected).run(|a, _| {
        let joints = a.state.selection.joints.clone();
        let r = a.state.session.connect_joints(&joints);
        a.state.apply(r);
    }),
    c(AlignJoints, "Align joints…", "Move the selected joints onto a coordinate, a line or a plane").when(has_joints_selected).run(|a, _| a.dialogs.modelling.open_align(&a.state)),
    c(AddPointToAreaEdge, "Add point to area edge", "Make the selected joints that lie on edges of the selected areas corners of those areas, so the areas connect to them").when(|s| has_joints_selected(s) && has_areas_selected(s)).run(|a, _| {
        let (areas, joints) = (a.state.selection.areas.clone(), a.state.selection.joints.clone());
        let r = a.state.session.add_points_to_area_edges(&areas, &joints);
        a.state.apply(r);
    }),
    c(AddOpening, "Add opening to selected areas…", "A rectangular or circular opening centred in each selected area (cut out of every area it overlaps)").when(has_areas_selected).run(|a, _| a.dialogs.add_opening.open()),
    c(DeleteOpenings, "Delete selected openings", "Delete the selected openings (their corner joints stay)").when(|s| !s.selection.openings.is_empty()).run(|a, _| {
        let ids = a.state.selection.openings.clone();
        let r = a.state.session.delete_openings(&ids);
        a.state.apply(r);
    }),
    c(CurvedAreaEdges, "Curved edges…", "Give edges of the selected area the shape of circular arcs (radius, bulging out or in); the mesh follows the arcs").when(has_areas_selected).run(|a, _| a.dialogs.curved_edges.open()),
    c(TrimExtend, "Trim/extend frames…", "Move the near end of the selected frames to where they meet a target frame").when(|s| s.selection.frames.len() >= 2).run(|a, _| a.dialogs.modelling.open_trim(&a.state)),
    c(ChangeLabels, "Change labels…", "Rename the selected joints, frames or areas: prefix and numbers, in creation order or by position").when(has_selection).run(|a, _| a.dialogs.modelling.open_labels(&a.state)),
    c(CopyStorey, "Copy storey to storeys…", "Copy the frames and areas of one storey (its floor and the columns below) to other storeys, stretched to their heights").when(|s| !s.model.storeys.is_empty()).run(|a, _| a.dialogs.storeys.open_copy()),
    // ---- View ----
    c(View3D, "3D view", "Three-dimensional view").short("3D").icon(Icon::View3D).check(|a| a.state.view == ViewPlane::ThreeD).run(|a, _| a.set_view(ViewPlane::ThreeD)),
    c(ViewPlan, "Plan (XY)", "Plan view at a grid level").short("XY").icon(Icon::ViewXY).check(|a| matches!(a.state.view, ViewPlane::Plan(_))).run(|a, _| {
        let k = plan_level(&a.state);
        a.set_view(ViewPlane::Plan(k));
    }),
    c(ViewXZ, "Elevation (XZ)", "Elevation along X at a grid line").short("XZ").icon(Icon::ViewXZ).check(|a| matches!(a.state.view, ViewPlane::ElevationXZ(_))).run(|a, _| {
        let k = level(a.state.view).min(a.state.model.grid.y.len().saturating_sub(1));
        a.set_view(ViewPlane::ElevationXZ(k));
    }),
    c(ViewYZ, "Elevation (YZ)", "Elevation along Y at a grid line").short("YZ").icon(Icon::ViewYZ).check(|a| matches!(a.state.view, ViewPlane::ElevationYZ(_))).run(|a, _| {
        let k = level(a.state.view).min(a.state.model.grid.x.len().saturating_sub(1));
        a.set_view(ViewPlane::ElevationYZ(k));
    }),
    c(GridUp, "Next grid line", "Move the plan or elevation to the next grid line").short("Grid up").key(Modifiers::NONE, Key::PageUp).icon(Icon::GridUp).when(is_2d_view).run(|a, _| {
        let grid = a.state.model.grid.clone();
        a.state.view.step(&grid, 1);
    }),
    c(GridDown, "Previous grid line", "Move the plan or elevation to the previous grid line").short("Grid down").key(Modifiers::NONE, Key::PageDown).icon(Icon::GridDown).when(is_2d_view).run(|a, _| {
        let grid = a.state.model.grid.clone();
        a.state.view.step(&grid, -1);
    }),
    c(Fit, "Zoom to fit", "Zoom the active window to the model extents").short("Fit").icon(Icon::Fit).run(|a, _| a.state.fit_requested = true),
    c(FitAll, "Zoom all windows to fit", "Zoom every window to the model extents").run(|a, _| a.windows.fit_all(&mut a.state)),
    c(ZoomIn, "Zoom in", "Zoom in one step").short("Zoom in").icon(Icon::ZoomIn).run(|a, _| zoom(a, 1.25)),
    c(ZoomOut, "Zoom out", "Zoom out one step").short("Zoom out").icon(Icon::ZoomOut).run(|a, _| zoom(a, 0.8)),
    c(Perspective, "Perspective", "Perspective projection in the active window").short("Perspective view").icon(Icon::Perspective).check(|a| a.state.camera.perspective).run(|a, _| a.state.camera.perspective = !a.state.camera.perspective),
    c(SetViewAngles, "Set view angles…", "Plan angle, elevation and projection of the active window, with presets for the sides and three-quarter views").icon(Icon::SetViewAngles).run(|a, _| a.view_tools.angles.open(&a.state)),
    c(Solid, "Solid members", "Solid members and slabs (hardware 3D view)").short("Solid").icon(Icon::Solid).when(|s| s.gpu).check(|a| a.state.gpu && a.state.display_mode == DisplayMode::Extruded).run(|a, _| a.state.display_mode = DisplayMode::Extruded),
    c(Wire, "Wireframe", "Centre-line wireframe").short("Wire").icon(Icon::Wireframe).check(|a| !(a.state.gpu && a.state.display_mode == DisplayMode::Extruded)).run(|a, _| a.state.display_mode = DisplayMode::Wireframe),
    c(FlyThrough, "Fly-through", "Walk through the model: W/A/S/D/Q/E move, right-drag looks, Esc leaves").short("Fly through").icon(Icon::FlyThrough).check(|a| a.state.flying).run(|a, _| a.toggle_fly()),
    c(OneWindow, "One window", "Show a single model window").short("One window").icon(Icon::Layout1).check(|a| a.windows.arrangement == WindowArrangement::Single).run(|a, _| a.windows.set_arrangement(&mut a.state, WindowArrangement::Single)),
    c(TwoSideBySide, "Two windows side by side", "3D view and plan side by side").short("Two windows").icon(Icon::Layout2).check(|a| a.windows.arrangement == WindowArrangement::TwoVertical).run(|a, _| a.windows.set_arrangement(&mut a.state, WindowArrangement::TwoVertical)),
    c(TwoStacked, "Two windows stacked", "Two model windows one above the other").check(|a| a.windows.arrangement == WindowArrangement::TwoHorizontal).run(|a, _| a.windows.set_arrangement(&mut a.state, WindowArrangement::TwoHorizontal)),
    c(FourWindows, "Four windows", "3D view, plan and both elevations").short("Four windows").icon(Icon::Layout4).check(|a| a.windows.arrangement == WindowArrangement::FourGrid).run(|a, _| a.windows.set_arrangement(&mut a.state, WindowArrangement::FourGrid)),
    c(ToggleExplorer, "Navigator", "Show or hide the navigator on the left: data tree, display options, windows and results").check(|a| a.show_explorer).run(|a, _| a.show_explorer = !a.show_explorer),
    c(ToggleInspector, "Inspector panel", "Show or hide the inspector on the right").check(|a| a.show_inspector).run(|a, _| a.show_inspector = !a.show_inspector),
    c(ToggleTableEditor, "Table editor", "Show or hide the docked tables of model data and results under the model windows").check(|a| a.table_editor.open).run(|a, _| a.table_editor.open = !a.table_editor.open),
    c(History, "History…", "Every change so far; click one to undo or redo up to it").check(|a| a.history.open).run(|a, _| a.history.open = !a.history.open),
    c(SaveView, "Save view…", "Save the active window's view under a name").run(|a, _| a.view_tools.open_save(&a.state)),
    c(ManageViews, "Manage saved views…", "Restore, rename or delete saved views").run(|a, _| a.view_tools.manager_open = true),
    c(Clipping, "Clipping…", "Clip planes and section box of the active window").check(|a| a.state.clip.is_active()).run(|a, _| a.view_tools.clipping_open = true),
    c(ShowOnlySelection, "Show only selection", "Hide everything but the selected objects in the active window").when(has_selection).run(|a, _| {
        let s = &mut a.state;
        s.visibility.show_only_selection(&s.session.model, &s.session.selection);
        s.status = "Showing only the selection".into();
    }),
    c(HideSelection, "Hide selection", "Hide the selected objects in the active window").when(has_selection).run(|a, _| {
        let s = &mut a.state;
        s.visibility.hide_selection(&s.session.model, &s.session.selection);
        s.selection.clear();
        s.status = "Hid the selection".into();
    }),
    c(ShowAll, "Show all", "Show every object in the active window again").when(|s| !s.visibility.is_empty()).run(|a, _| {
        a.state.visibility.show_all();
        a.state.status = "Showing all objects".into();
    }),
    c(ShowOnlyPlane, "Show only this plane in 3D", "Show only the objects of the active plan or elevation, in a 3D view").when(is_2d_view).run(|a, _| show_only_plane(a)),
    c(GuideLines, "Guide lines…", "Construction lines for drawing: add, edit and delete").check(|a| a.aids.guides).run(|a, _| a.aids.guides = !a.aids.guides),
    c(BackgroundLayers, "Background layers…", "DXF drawings (architectural plans) shown faintly behind the model to trace over: import, units, placement, DXF layers, snapping").run(|a, _| a.dialogs.background.open(&a.state)),
    // ---- Define ----
    c(ProjectStandards, "Project standards…", "Standards of the project (Eurocode with National Annex, US, Saudi, Egyptian): combination standard, design codes and editions, seismic mass, spectra, axis naming").run(|a, _| a.dialogs.project_standards.open(&a.state)),
    c(Grid, "Grid systems…", "The grid lines (labels, spacings, bubbles, dimensions) and further grid systems: rotated, offset or cylindrical, also used as coordinate systems").run(|a, _| a.dialogs.grid.open()),
    c(CoordSystems, "Coordinate systems…", "Named coordinate systems (origin and three angles) that joint, frame, area and free loads can be entered in; grid systems are coordinate systems too").run(|a, _| a.dialogs.coord_systems.open()),
    c(Materials, "Materials…", "Define materials").short("Materials").icon(Icon::Materials).run(|a, _| a.dialogs.materials.open = true),
    c(FrameSections, "Frame sections…", "Define frame sections").short("Frame sections").icon(Icon::FrameSections).run(|a, _| a.dialogs.sections.open = true),
    c(SectionDesigner, "Section Designer…", "Draw a frame section from polygons and standard shapes (built-up, composite, odd shapes) with openings and bars: properties, principal axes, J, shear centre and Cw").run(|a, _| a.dialogs.section_designer.open_new(&a.state)),
    c(SectionLists, "Section lists…", "Auto-select lists of frame sections for steel optimisation").run(|a, _| a.section_lists.lists_open = true),
    c(MemberSets, "Member sets…", "Frames designed together as one continuous member, in the table editor").run(|a, _| open_table(a, crate::tables::schema::TableId::MemberSets)),
    c(ShellSections, "Shell sections…", "Define shell sections").short("Shell sections").icon(Icon::ShellSections).run(|a, _| a.dialogs.shell_sections.open = true),
    c(Diaphragms, "Diaphragms…", "Define rigid floor diaphragms").short("Diaphragms").icon(Icon::Diaphragm).run(|a, _| a.dialogs.diaphragms.open()),
    c(JointConstraints, "Joint constraints…", "Define body, diaphragm, plate, rod, beam, equal, local and weld constraints that tie joints together").run(|a, _| a.dialogs.constraints.open_define(&a.state)),
    c(Storeys, "Storeys (floors)…", "The floors of the building: names, heights and elevations (the model moves with them), insert, delete and copy storeys, similar storeys; generated from a typical floor stack, the grid, the diaphragms or elevations").run(|a, _| a.dialogs.storeys.open()),
    c(LoadPatterns, "Load patterns…", "Define load patterns").short("Load patterns").icon(Icon::LoadPatterns).run(|a, _| a.dialogs.patterns.open()),
    c(LoadCases, "Load cases…", "Define load cases").short("Load cases").icon(Icon::LoadCases).run(|a, _| a.dialogs.cases.open = true),
    c(Combinations, "Load combinations…", "Define load combinations").short("Combinations").icon(Icon::Combinations).run(|a, _| a.dialogs.combos.open = true),
    c(ComboWizard, "Combination wizard…", "Generate EN 1990 or ASCE 7 load combinations from action categories").run(|a, _| a.dialogs.combo_wizard.open()),
    c(NotionalLoads, "Notional loads…", "Generate AISC 360-16 notional load patterns (0.002·Yi) from the gravity patterns").run(|a, _| a.dialogs.notional.open()),
    c(SeismicLoads, "Seismic loads…", "Generate equivalent lateral force patterns by ASCE 7-22 (12.8) or EN 1998-1 (4.3.3.2) from the mass source").run(|a, _| a.dialogs.seismic.open()),
    c(WindLoads, "Wind loads…", "Generate wind storey force patterns for buildings by ASCE 7-22 (Chapters 26-27) or EN 1991-1-4 (7.2.2)").run(|a, _| a.dialogs.wind.open()),
    c(SnowLoads, "Snow loads…", "Generate snow load patterns on roofs (areas, floor load areas, rafters) by EN 1991-1-3 or ASCE 7-22 Chapter 7").run(|a, _| a.dialogs.snow.open()),
    c(PatternLiveLoads, "Pattern live loads…", "Arrange a live load pattern span by span (alternate and adjacent spans, checkerboard of panels; EN 1992-1-1 5.1.3, ACI 318-19 6.4) as generated cases enveloped in the combinations").run(|a, _| a.dialogs.pattern_live.open(&a.state)),
    c(EarthPressure, "Earth and water pressure…", "Generate soil, surcharge, groundwater and tank fluid pressure on walls (at rest by EN 1997-1, active by Rankine or Coulomb, or a given coefficient)").run(|a, _| a.dialogs.earth.open()),
    c(FloorLoadAreas, "Floor load areas…", "Floor loads carried to the beams around each area (one-way, two-way or tributary), for floors modelled without shells").run(|a, _| a.dialogs.floor_loads.open()),
    c(DisconnectGenerated, "Disconnect generated loads…", "Turn loads made by floor load areas or the snow, wind, seismic and earth pressure generators into ordinary loads you can edit").run(|a, _| a.dialogs.disconnect.open = true),
    c(JointPatterns, "Joint patterns…", "Named values per joint (A·x + B·y + C·z + D, or given per joint) that pressures, temperatures and strains can vary by: water pressure on a tank wall, a temperature field").run(|a, _| a.dialogs.joint_patterns.open()),
    c(Spectra, "Response spectrum functions…", "Define response spectrum functions").short("Response spectra").icon(Icon::Spectrum).run(|a, _| a.dialogs.spectra.open = true),
    c(TimeFunctions, "Time functions…", "Define time functions and ground motion records").run(|a, _| a.dialogs.time_functions.open()),
    c(NamedSets, "Named property sets…", "Named sets of frame and area property modifiers, assigned to the selection; objects that carry a set follow its edits").run(|a, _| a.dialogs.named_sets.open()),
    c(Groups, "Groups…", "Named groups of objects: create from the selection, rename, colour, select, show or hide").run(|a, _| a.dialogs.groups.open_at(None)),
    c(SectionCuts, "Section cuts…", "Resultant forces through a cut by group or by plane, for every load case and combination").run(|a, _| a.dialogs.section_cuts.open_at(&a.state, None)),
    c(ResultLines, "Result lines…", "Lines across areas showing a shell result (moments, shears, membrane forces, displacements) as a diagram with its integral").run(|a, _| a.dialogs.result_lines.open_at(&a.state, None)),
    c(Parameters, "Parameters…", "Named numbers usable in numeric fields, e.g. span/2 + 0.3").run(|a, _| a.aids.parameters = true),
    // ---- Draw ----
    c(ToolSelect, "Select objects", "Select objects by clicking or dragging a window").short("Select").tool_key(Key::S).icon(Icon::Select).check(|a| a.state.tool == Tool::Select).run(|a, _| a.set_tool(Tool::Select)),
    c(ToolJoint, "Add joint", "Add joints at snap points").short("Joint").tool_key(Key::J).icon(Icon::DrawJoint).check(|a| a.state.tool == Tool::DrawJoint).run(|a, _| a.set_tool(Tool::DrawJoint)),
    c(ToolFrame, "Draw frame", "Draw frames between snap points; right-click ends a chain").short("Frame").tool_key(Key::F).icon(Icon::DrawFrame).check(|a| a.state.tool == Tool::DrawFrame).run(|a, _| a.set_tool(Tool::DrawFrame)),
    c(ToolCurvedFrame, "Draw curved frame", "Draw a frame along a circular arc in any plane: start, end and a point on the arc, or centre, start and end. It stays one object; the analysis divides it into straight segments (number or largest angle in the tool options)").check(|a| a.state.tool == Tool::DrawCurvedFrame).run(|a, _| a.set_tool(Tool::DrawCurvedFrame)),
    c(ToolArea, "Draw area", "Draw shell areas by picking their corners (any number; concave shapes too); Enter, right-click or the first corner finishes. Areas with more than 4 corners get the automatic mesh").short("Area").tool_key(Key::A).icon(Icon::DrawArea).check(|a| a.state.tool == Tool::DrawArea && !a.state.area_rect).run(|a, _| {
        a.set_tool(Tool::DrawArea);
        a.state.area_rect = false;
    }),
    c(ToolAreaRect, "Draw area (rectangle)", "Draw a rectangular area by two opposite corners, its sides along the plan, elevation or work plane (a rotated grid's elevation or a sloping work plane too)").check(|a| a.state.tool == Tool::DrawArea && a.state.area_rect).run(|a, _| {
        a.set_tool(Tool::DrawArea);
        a.state.area_rect = true;
    }),
    c(ToolOpening, "Draw opening (polygon)", "Draw an opening by picking its corners; it is cut out of every area it overlaps (Enter, right-click or the first corner finishes)").tool_key(Key::O).check(|a| a.state.tool == Tool::DrawOpening && !a.state.opening_rect).run(|a, _| {
        a.set_tool(Tool::DrawOpening);
        a.state.opening_rect = false;
    }),
    c(ToolOpeningRect, "Draw opening (rectangle)", "Draw a rectangular opening by two opposite corners; it is cut out of every area it overlaps").check(|a| a.state.tool == Tool::DrawOpening && a.state.opening_rect).run(|a, _| {
        a.set_tool(Tool::DrawOpening);
        a.state.opening_rect = true;
    }),
    c(CircularArea, "Circular area…", "A circular area by its centre and radius: four corners joined by quarter-circle edges, meshed").run(|a, _| a.dialogs.circular_area.open()),
    c(ToolLoadArea, "Draw floor load area", "Floor load areas: click inside a cell of beams (or pick the corner joints); its load goes to the beams around it").short("Floor load area").tool_key(Key::L).icon(Icon::DrawLoadArea).check(|a| a.state.tool == Tool::DrawLoadArea).run(|a, _| {
        a.set_tool(Tool::DrawLoadArea);
        if a.state.floor.loads.is_empty() {
            a.dialogs.floor_loads.open();
        }
    }),
    c(DrawSectionCut, "Draw section cut", "Drag a line in a plan or elevation window: a section cut through the objects it crosses (over the window's depth)").when(is_2d_view).check(|a| a.state.draw_cut).run(|a, _| {
        let on = !a.state.draw_cut;
        a.set_tool(Tool::Select);
        a.state.draw_cut = on;
        if on {
            a.state.status = "Drag a line across the objects to cut; the side summed is to the left of the line's direction".into();
        }
    }),
    c(DrawResultLine, "Draw result line", "Drag a line across areas in a plan or elevation window: a result line showing a shell result along it (on the areas in the window's plane: a plan's slabs, an elevation's walls)").when(is_2d_view).check(|a| a.state.draw_result_line).run(|a, _| {
        let on = !a.state.draw_result_line;
        a.set_tool(Tool::Select);
        a.state.draw_result_line = on;
        if on {
            a.state.status = "Drag a line across the areas: the result is shown along it (edit it in Define › Result lines…)".into();
        }
    }),
    c(SnapJoints, "Snap to joints", "Drawing tools snap to existing joints").short("Snap to joints").icon(Icon::SnapJoints).check(|a| a.state.snap.joints).run(|a, _| a.state.snap.joints = !a.state.snap.joints),
    c(SnapGrid, "Snap to grid points", "Drawing tools snap to grid line intersections").short("Snap to grid").icon(Icon::SnapGrid).check(|a| a.state.snap.grid).run(|a, _| a.state.snap.grid = !a.state.snap.grid),
    c(SnapEndsMid, "Snap to frame ends and midpoints", "Drawing tools snap to frame end points and midpoints").short("Snap to ends and midpoints").icon(Icon::SnapEndsMid).check(|a| a.state.snap.ends_mid).run(|a, _| a.state.snap.ends_mid = !a.state.snap.ends_mid),
    c(SnapIntersections, "Snap to frame and grid crossings", "Drawing tools snap to points where frames cross each other or grid lines").short("Snap to intersections").icon(Icon::SnapIntersections).check(|a| a.state.snap.intersections).run(|a, _| a.state.snap.intersections = !a.state.snap.intersections),
    c(SnapPerpendicular, "Snap perpendicular to frames", "Drawing tools snap to the foot of the perpendicular from the previous point onto a frame").short("Snap perpendicular").icon(Icon::SnapPerpendicular).check(|a| a.state.snap.perpendicular).run(|a, _| a.state.snap.perpendicular = !a.state.snap.perpendicular),
    c(SnapOnLine, "Snap to nearest point on frames", "Drawing tools snap to the nearest point on a frame").short("Snap on frames").icon(Icon::SnapOnLine).check(|a| a.state.snap.on_line).run(|a, _| a.state.snap.on_line = !a.state.snap.on_line),
    c(SnapAreaMid, "Snap to area edge midpoints", "Drawing tools snap to the midpoints of area edges").short("Snap to edge midpoints").icon(Icon::SnapAreaMid).check(|a| a.state.snap.area_mid).run(|a, _| a.state.snap.area_mid = !a.state.snap.area_mid),
    c(SnapGuides, "Snap to guide lines", "Drawing tools snap to guide lines and their crossings").short("Snap to guides").icon(Icon::SnapGuides).check(|a| a.state.snap.guides).run(|a, _| a.state.snap.guides = !a.state.snap.guides),
    c(SnapBackground, "Snap to background layers", "Drawing tools snap to end points, midpoints, centres and crossings of the DXF background layers").check(|a| a.state.snap.background).run(|a, _| a.state.snap.background = !a.state.snap.background),
    c(WorkPlane, "Work plane…", "Plane for free points in 3D windows; rounding of free points").check(|a| a.aids.work_plane).run(|a, _| a.aids.work_plane = !a.aids.work_plane),
    c(QuickDraw, "Quick draw", "Quick draw on the grid of a plan or elevation (also of a rotated grid system), or in 3D on the work plane: frames on grid lines, braces, secondary beams or areas in grid cells").short("Quick draw").tool_key(Key::Q).icon(Icon::QuickDraw).check(|a| a.state.tool == Tool::QuickDraw).run(|a, _| a.set_tool(Tool::QuickDraw)),
    c(QuickFrames, "Quick draw frames", "Click a grid line in a plan or elevation (or on the work plane in 3D): a frame between the two grid intersections").check(|a| a.state.tool == Tool::QuickDraw && a.state.quick.kind == QuickKind::Frames).run(|a, _| quick(a, QuickKind::Frames)),
    c(QuickBraces, "Quick draw braces", "Click a grid cell in an elevation: X, V, inverted V or single diagonal braces").check(|a| a.state.tool == Tool::QuickDraw && a.state.quick.kind == QuickKind::Braces).run(|a, _| quick(a, QuickKind::Braces)),
    c(QuickBeams, "Quick draw secondary beams", "Click a grid cell in a plan: beams framing into its edges (the girders are not split; the analysis connects them)").check(|a| a.state.tool == Tool::QuickDraw && a.state.quick.kind == QuickKind::Beams).run(|a, _| quick(a, QuickKind::Beams)),
    c(QuickAreas, "Quick draw areas", "Click a grid cell: an area on its four corners").check(|a| a.state.tool == Tool::QuickDraw && a.state.quick.kind == QuickKind::Areas).run(|a, _| quick(a, QuickKind::Areas)),
    c(DrawOnOne, "This floor only", "Drawing, selecting and assigning act only on the objects you draw, click or assign").check(|a| a.state.floor_scope == FloorScope::One).run(|a, _| a.state.floor_scope = FloorScope::One),
    c(DrawOnSimilar, "Similar floors", "Drawing, selecting and assigning also act on the master storey and the storeys similar to it (the Similar to column of the storey table): on the objects of the same kind at the same plan position").when(|s| !s.model.storeys.is_empty()).check(|a| a.state.floor_scope == FloorScope::Similar).run(|a, _| a.state.floor_scope = FloorScope::Similar),
    c(DrawOnAll, "All floors", "Drawing, selecting and assigning also act on every other storey: on the objects of the same kind at the same plan position").when(|s| !s.model.storeys.is_empty()).check(|a| a.state.floor_scope == FloorScope::All).run(|a, _| a.state.floor_scope = FloorScope::All),
    c(DimAligned, "Linear dimension", "Dimension of the true length between two points (joints or snap points), then click where the line goes").check(|a| dimensioning(a, DimTool::Aligned)).run(|a, _| dimension(a, DimTool::Aligned)),
    c(DimHorizontal, "Horizontal dimension", "Dimension along the window's horizontal axis (X in plans and XZ elevations, Y in YZ elevations)").check(|a| dimensioning(a, DimTool::Horizontal)).run(|a, _| dimension(a, DimTool::Horizontal)),
    c(DimVertical, "Vertical dimension", "Dimension along the window's vertical axis (Y in plans, Z in elevations)").check(|a| dimensioning(a, DimTool::Vertical)).run(|a, _| dimension(a, DimTool::Vertical)),
    c(DimAngular, "Angular dimension", "Angle at a vertex: a point on the first arm, the vertex, a point on the second arm").check(|a| dimensioning(a, DimTool::Angular)).run(|a, _| dimension(a, DimTool::Angular)),
    c(DimRadius, "Radius dimension", "Radius from a centre to a point on the circle").check(|a| dimensioning(a, DimTool::Radius)).run(|a, _| dimension(a, DimTool::Radius)),
    c(DimLevel, "Level mark", "Elevation of a point").check(|a| dimensioning(a, DimTool::Level)).run(|a, _| dimension(a, DimTool::Level)),
    c(EditDimensions, "Edit dimensions…", "Every dimension with its points and value: change the measuring direction and offset, delete").run(|a, _| a.dialogs.dimensions.open(&a.state)),
    c(ShowDimensions, "Show dimensions", "Draw the dimensions in the model windows").check(|a| a.state.dimensions.show).run(|a, _| a.state.dimensions.show = !a.state.dimensions.show),
    // ---- Select ----
    c(SelectAll, "Select all in view", "Select every object shown in the active window").short("Select all").key(Modifiers::COMMAND, Key::A).icon(Icon::SelectAll).run(|a, _| {
        a.state.select_all();
        a.state.retain_shown_selection();
    }),
    c(ClearSelection, "Clear selection", "Deselect everything").short("Clear selection").icon(Icon::ClearSelection).when(has_selection).run(|a, _| a.state.selection.clear()),
    c(PreviousSelection, "Previous selection", "Restore the selection before the last change").short("Previous selection").icon(Icon::PreviousSelection).when(|s| !s.previous_selection.is_empty()).run(|a, _| {
        let mut prev = a.state.previous_selection.clone();
        prev.prune(&a.state.model);
        a.state.selection = prev;
    }),
    c(InvertSelection, "Invert selection", "Select what is not selected (all objects)").run(|a, _| {
        let s = &mut a.state;
        let m = &s.session.model;
        s.session.selection.joints = m.joints.ids().filter(|j| !s.session.selection.joints.contains(j)).collect();
        s.session.selection.frames = m.frames.ids().filter(|f| !s.session.selection.frames.contains(f)).collect();
        s.session.selection.areas = m.areas.ids().filter(|x| !s.session.selection.areas.contains(x)).collect();
    }),
    c(SelectBySection, "Frames with the drawing section", "Select every frame that uses the current drawing section").when(|s| s.active_section.is_some()).run(|a, _| {
        let s = &mut a.state;
        let sec = s.active_section;
        s.selection.clear();
        s.selection.frames = s.model.frames.iter().filter(|(_, f)| Some(f.section) == sec).map(|(id, _)| id).collect();
    }),
    c(SelectByShellSection, "Areas with the drawing shell section", "Select every area that uses the current shell section").when(|s| s.active_shell_section.is_some()).run(|a, _| {
        let s = &mut a.state;
        let sec = s.active_shell_section;
        s.selection.clear();
        s.selection.areas = s.model.areas.iter().filter(|(_, x)| Some(x.section) == sec).map(|(id, _)| id).collect();
    }),
    c(SelectSupports, "Supported joints", "Select every joint with a restraint or spring").run(|a, _| {
        let s = &mut a.state;
        s.selection.clear();
        s.selection.joints = s.model.joints.iter().filter(|(_, j)| j.is_supported()).map(|(id, _)| id).collect();
    }),
    c(SelectGroup, "By group…", "Select the objects of one or more groups").run(|a, _| a.dialogs.select_by.open_at(&a.state, SelectBy::Group)),
    c(SelectRule, "Rule-based selection…", "Select, show or filter by a rule: object kinds and conditions on properties, geometry, groups, loads and design, joined by and/or; save it with the model").run(|a, _| a.dialogs.rules.open_new(&a.state)),
    c(SelectCoordinates, "By coordinate range / 3D box…", "Select the objects inside a box of X, Y and Z ranges").run(|a, _| a.dialogs.select_by.open_at(&a.state, SelectBy::Coordinates)),
    c(SelectPlane, "In plane…", "Select the objects lying in a plane: through three selected joints, the work plane or the view plane").run(|a, _| a.dialogs.select_by.open_at(&a.state, SelectBy::Plane)),
    c(SelectLabel, "By label…", "Select objects by name, with wildcards (* and ?)").run(|a, _| a.dialogs.select_by.open_at(&a.state, SelectBy::Label)),
    c(SelectProperty, "By property…", "Select frames by frame section, areas by shell section, or both by material").run(|a, _| a.dialogs.select_by.open_at(&a.state, SelectBy::Property)),
    c(SelectIntersecting, "Intersecting line", "Drag a line in a model window: the frames and areas it crosses are selected").check(|a| a.state.select_line).run(|a, _| {
        let on = !a.state.select_line;
        a.set_tool(Tool::Select);
        a.state.select_line = on;
        if on {
            a.state.status = "Drag a line across the frames and areas to select (Shift or Ctrl adds)".into();
        }
    }),
    c(SelectLasso, "Lasso", "Drag a freehand outline around objects: clockwise selects what lies wholly inside, counter-clockwise also what it touches (Alt+drag draws a lasso at any time)").check(|a| a.state.select_shape == SelectShape::Lasso).run(|a, _| select_shape(a, SelectShape::Lasso)),
    c(SelectPolygon, "Polygon", "Click the corners of a polygon around objects; double-click, Enter, right-click or the first corner closes it. Clockwise selects what lies wholly inside, counter-clockwise also what it touches").check(|a| a.state.select_shape == SelectShape::Polygon).run(|a, _| select_shape(a, SelectShape::Polygon)),
    c(SelectRhomboid, "Rhomboid", "Click three corners of a parallelogram around objects (handy in 3D views where a box does not fit): first side drawn to the right selects what lies wholly inside, to the left also what it touches").check(|a| a.state.select_shape == SelectShape::Rhomboid).run(|a, _| select_shape(a, SelectShape::Rhomboid)),
    c(SelectEllipse, "Ellipse", "Click the centre, the end of one semi-axis and the width of the other: first semi-axis to the right selects what lies wholly inside, to the left also what it touches").check(|a| a.state.select_shape == SelectShape::Ellipse).run(|a, _| select_shape(a, SelectShape::Ellipse)),
    c(SelectRing, "Circular ring", "Click the centre and the two radii: the objects in the ring between the circles (first radius to the right: wholly inside, to the left: touching too)").check(|a| a.state.select_shape == SelectShape::Ring).run(|a, _| select_shape(a, SelectShape::Ring)),
    c(SelectPlanePoints, "In plane by three points", "Pick three points in a model window (snapped like drawing): the objects lying in their plane are selected").run(|a, _| {
        a.set_tool(Tool::Select);
        a.state.aids.picking = Some(crate::drawing::Picking::SelectPlane(Vec::new()));
        a.state.status = "Select in plane: pick point 1 of 3 (Esc cancels)".into();
    }),
    c(SelectPlanePolygon, "In plane by a polygon boundary", "Pick the corners of a plane polygon in a model window (snapped like drawing; the first corner again, Enter or right-click closes it): the objects lying in its plane and wholly within it are selected").run(|a, _| {
        a.set_tool(Tool::Select);
        a.state.aids.picking = Some(crate::drawing::Picking::SelectPlanePolygon(Vec::new()));
        a.state.status = crate::drawing::points::plane_polygon_prompt(0);
    }),
    c(FindObject, "Find by label…", "Find a joint, frame, area or floor load area by its label or number: it is selected, zoomed to and marked with an arrow").key(Modifiers::COMMAND, Key::F).run(|a, _| a.dialogs.find.open = true),
    c(SelectAllJoints, "All joints", "Select every joint").run(|a, _| select_all_of(a, ObjectKind::Joint)),
    c(SelectAllFrames, "All frames", "Select every frame").run(|a, _| select_all_of(a, ObjectKind::Frame)),
    c(SelectAllAreas, "All areas", "Select every area").run(|a, _| select_all_of(a, ObjectKind::Area)),
    c(SelectAllLoadAreas, "All floor load areas", "Select every floor load area").run(|a, _| select_all_of(a, ObjectKind::LoadArea)),
    // ---- Assign ----
    // Supports and releases (T-G): quick support types and the type windows.
    c(SupportFixed, "Fixed", "Support type Fixed on the selected joints: all six degrees of freedom held").short("Fixed support").icon(Icon::SupportFixed).when(has_joints_selected).run(|a, _| support_preset(a, SupportPreset::Fixed)),
    c(SupportPinned, "Pinned", "Support type Pinned on the selected joints: translations held, rotations free").short("Pinned support").icon(Icon::SupportPinned).when(has_joints_selected).run(|a, _| support_preset(a, SupportPreset::Pinned)),
    c(SupportRoller, "Roller (UZ only)", "Support type Roller on the selected joints: only UZ held, free to slide in X and Y").short("Roller support").icon(Icon::SupportRoller).when(has_joints_selected).run(|a, _| support_preset(a, SupportPreset::Roller)),
    c(SupportFree, "Remove supports", "Remove every restraint and spring of the selected joints").short("Free joint").icon(Icon::SupportFree).when(has_joints_selected).run(|a, _| {
        let joints = a.state.assign_targets().joints;
        let r = a.state.session.remove_supports(&joints);
        a.state.apply(r);
    }),
    c(SupportRollerX, "Roller in X", "Support type Roller in X on the selected joints: UY and UZ held, free to slide along X").when(has_joints_selected).run(|a, _| support_preset(a, SupportPreset::RollerX)),
    c(SupportRollerY, "Roller in Y", "Support type Roller in Y on the selected joints: UX and UZ held, free to slide along Y").when(has_joints_selected).run(|a, _| support_preset(a, SupportPreset::RollerY)),
    c(Supports, "Supports…", "Support types (fixed, pinned, rollers, springs, inclined axes) and their assignment to the selected joints").run(|a, _| a.dialogs.supports.open(&a.state)),
    c(Releases, "Releases…", "Release types (member hinges) with partial fixity springs, and their assignment to the selected frames").run(|a, _| a.dialogs.releases.open(&a.state)),
    c(AssignSection, "Drawing section to frames", "Give the selected frames the current drawing section").when(|s| has_frames_selected(s) && s.active_section.is_some()).run(|a, _| {
        let (frames, sec) = (a.state.assign_targets().frames, a.state.active_section);
        if let Some(sec) = sec {
            let change = a.state.session.assign_frame_section(&frames, sec);
            a.state.apply(Ok(change));
        }
    }),
    c(AssignShellSection, "Drawing shell section to areas", "Give the selected areas the current shell section").when(|s| has_areas_selected(s) && s.active_shell_section.is_some()).run(|a, _| {
        let (areas, sec) = (a.state.assign_targets().areas, a.state.active_shell_section);
        if let Some(sec) = sec {
            let change = a.state.session.assign_shell_section(&areas, sec);
            a.state.apply(Ok(change));
        }
    }),
    c(AreaMesh, "Area mesh…", "How the selected areas (or all areas by default) are divided into shell elements at analysis time").run(|a, _| a.dialogs.area_mesh.open(&a.state)),
    c(AutoSelectList, "Auto-select list…", "Give the selected frames an auto-select section list for steel optimisation").when(has_frames_selected).run(|a, _| a.section_lists.open_assign(&a.state)),
    c(PropertyModifiers, "Property modifiers…", "Stiffness, mass and weight modifiers of the selected frames and areas (multiplied with their sections' own)").when(|s| has_frames_selected(s) || has_areas_selected(s)).run(|a, _| a.dialogs.modelling.open_modifiers(&a.state)),
    c(InsertionPoint, "Insertion point…", "Cardinal point and joint offsets of the selected frames: where the section sits relative to its joints").when(has_frames_selected).run(|a, _| a.dialogs.modelling.open_insertion(&a.state)),
    c(FrameLocalAxes, "Frame local axes…", "Rotation angle or advanced orientation (a reference vector or point) of the selected frames").when(has_frames_selected).run(|a, _| a.dialogs.modelling.open_frame_axes(&a.state)),
    c(JointLocalAxes, "Joint local axes…", "Local axes of the selected joints: their supports and springs act along them (inclined supports)").when(has_joints_selected).run(|a, _| a.dialogs.modelling.open_joint_axes(&a.state)),
    c(AssignConstraints, "Constraints…", "Add the selected joints to a joint constraint, or remove them from one").when(has_joints_selected).run(|a, _| a.dialogs.constraints.open_assign(&a.state)),
    c(LineSprings, "Line springs…", "Elastic foundation along the selected frames (stiffness per unit length, local or global directions)").when(has_frames_selected).run(|a, _| a.dialogs.constraints.open_line_springs(&a.state)),
    c(AreaSprings, "Area springs…", "Elastic foundation under the selected areas (stiffness per unit area, normal and in plane)").when(has_areas_selected).run(|a, _| a.dialogs.constraints.open_area_springs(&a.state)),
    c(AreaEdges, "Area edges…", "Line supports and line hinges along edges of the selected areas (select the end joints of the edges too, or all edges are taken)").when(has_areas_selected).run(|a, _| a.dialogs.area_edges.open(&a.state)),
    c(JointLoads, "Joint loads…", "Forces and moments on the selected joints (global or joint local axes), or imposed displacements (support settlement)").when(has_joints_selected).run(|a, _| a.dialogs.loads.open_joint(&a.state)),
    c(FrameLoads, "Frame loads…", "Distributed, point, moment and temperature loads on the selected frames, with relative or absolute distances and loads per projected length").when(has_frames_selected).run(|a, _| a.dialogs.loads.open_frame(&a.state)),
    c(AreaLoads, "Area loads…", "Uniform, linear, hydrostatic and temperature loads on the selected areas, per true or projected area").when(has_areas_selected).run(|a, _| a.dialogs.loads.open_area(&a.state)),
    c(FreeLoads, "Free loads…", "Concentrated, line, rectangular, circular and polygon loads at any position, projected onto the selected areas or every area they hit").run(|a, _| a.dialogs.loads.open_free(&a.state)),
    c(OpeningLoads, "Opening loads…", "A pressure over the selected openings (a hatch or grating) carried to the opening edges as line loads").when(|s| !s.selection.openings.is_empty()).run(|a, _| a.dialogs.opening_loads.open()),
    c(AssignJointPatterns, "Joint pattern values…", "Give the selected joints values of a joint pattern from its formula (replace, add or clear their own values)").when(has_joints_selected).run(|a, _| a.dialogs.joint_patterns.open()),
    c(FloorAreasFromSelection, "Floor load areas in cells of selected frames", "Create a floor load area in every closed cell the selected frames bound (with the floor load tool's distribution and loads)").when(has_frames_selected).run(|a, _| {
        let frames = a.state.selection.frames.clone();
        let (cells, msgs) = keystone_loads::area_to_frame::cells_of_frames(&a.state.model, &frames);
        if cells.is_empty() {
            a.state.status = msgs.first().map_or("The selected frames bound no closed cell".into(), |m| format!("No floor load area: {m}"));
            return;
        }
        a.state.drawing(|s| s.add_floor_areas(&cells));
        if !msgs.is_empty() {
            a.state.messages.extend(msgs.into_iter().map(|m| keystone_core::Message::warning(format!("Cell skipped: {m}")).linked(&a.state.session.model)));
            a.state.show_messages = true;
        }
    }),
    c(GroupBrush, "To group by clicking", "Click objects (or drag around them) to add them to a group, Shift-click removes them; with similar or all floors, their counterparts too. Esc ends").check(|a| a.state.group_brush.is_some()).run(|a, _| {
        if a.state.group_brush.is_some() {
            a.state.set_group_brush(None);
        } else if a.state.model.groups.is_empty() {
            a.state.status = "Define a group first (Define › Groups…)".into();
            a.dialogs.groups.open_at(None);
        } else {
            let g = a.dialogs.groups.selected.filter(|&g| a.state.model.groups.contains(g)).or(a.state.model.groups.first_id());
            a.set_tool(Tool::Select);
            a.state.set_group_brush(g);
            a.dialogs.groups.open_at(g);
        }
    }),
    // ---- Analyze ----
    c(AnalysisOptions, "Analysis options…", "Degrees of freedom, P-Delta and solver settings").run(|a, _| a.dialogs.options.open()),
    c(Run, "Run analysis", "Run the analysis").short("Run").key(Modifiers::NONE, Key::F5).icon(Icon::Run).when(idle).run(|a, ctx| {
        a.state.run_analysis(ctx);
        if a.state.job.is_some() {
            crate::dialogs::model_check::status_summary(&mut a.state);
        }
    }),
    c(RunPanel, "Run panel…", "Check the model before the analysis (errors and warnings with Show), run it and see the summary of the last run: equations, time, applied loads against reactions, largest displacement, first periods, messages")
        .key(Modifiers::CTRL, Key::F5)
        .run(|_, ctx| crate::dialogs::run_panel::open(ctx)),
    c(CheckModel, "Check model…", "List problems in the model (duplicates, unconnected objects, supports, mesh quality) and select them").run(|_, ctx| crate::dialogs::model_check::open(ctx)),
    c(ModelReview, "Model review…", "Review the model as a checking engineer would: applied loads against reactions, load intensities, mass and modes, stability, hand checks, hygiene; with the design criteria and assumptions").run(|_, ctx| crate::dialogs::model_review::open(ctx)),
    c(Messages, "Show messages", "Show the messages of the last analysis or check").when(|s| !s.messages.is_empty()).run(|a, _| a.state.show_messages = true),
    planned(Buckling, "Buckling analysis"),
    // ---- Display ----
    c(ShowModel, "Undeformed model", "Show the model without results").short("Show model").icon(Icon::Undeformed).when(has_results).check(|a| a.state.results.is_some() && a.state.result_view == ResultView::None).run(|a, _| a.state.result_view = ResultView::None),
    c(ShowDeformed, "Deformed shape", "Show the deformed shape").short("Show deformed shape").icon(Icon::Deformed).when(has_static_results).check(|a| matches!(a.state.result_view, ResultView::Deformed(_))).run(|a, _| show_result(a, ResultView::Deformed)),
    c(ShowForces, "Frame force diagrams", "Show internal force diagrams (M3 first)").short("Show force diagram").icon(Icon::ForceDiagram).when(has_static_results).check(|a| matches!(a.state.result_view, ResultView::Forces(..))).run(|a, _| show_result(a, |s| ResultView::Forces(s, 5))),
    c(ShowReactions, "Support reactions", "Show support reactions").short("Show reactions").icon(Icon::Reactions).when(has_static_results).check(|a| matches!(a.state.result_view, ResultView::Reactions(_))).run(|a, _| show_result(a, ResultView::Reactions)),
    c(ShowModes, "Mode shapes", "Show the vibration mode shapes").short("Show mode shape").icon(Icon::ModeShape).when(has_modal_results).check(|a| matches!(a.state.result_view, ResultView::Mode(..))).run(|a, _| {
        if let Some(case) = first_modal(&a.state) {
            a.state.result_view = ResultView::Mode(case, 0);
        }
    }),
    c(ShowShellForces, "Shell force contours", "Contours of shell forces and moments").when(has_shell_results).check(|a| matches!(a.state.result_view, ResultView::AreaForces(..))).run(|a, _| show_result(a, |s| ResultView::AreaForces(s, 3))),
    c(MemberDiagrams, "Member diagrams…", "Force and deflection diagrams of the selected frame with the values at any position (also: double-click a frame in a result view)")
        .when(|s| has_static_results(s) && s.selection.frames.len() == 1)
        .run(|a, _| {
            if let Some(&frame) = a.state.selection.frames.iter().next() {
                a.state.probes.diagram = Some(crate::viewport::probes::DiagramWindow { frame, x: None, source: None });
            }
        }),
    c(Tables, "Results tables…", "Results tables with filtering and CSV export").short("Tables").icon(Icon::Tables).when(has_results).run(|a, _| a.tables.open = true),
    c(TimeHistoryPlot, "Time history plot…", "Plot responses of a time history case").when(has_time_history).run(|a, _| a.dialogs.time_history_plot.open = true),
    c(StoreyPlot, "Storey response plot…", "Storey shear and drift ratio against height for a load case or combination").when(has_storey_results).run(|a, _| a.dialogs.storey_plot.open = true),
    c(SectionCutTable, "Section cut forces", "Forces of every section cut for every load case and combination, in the table editor").when(has_cut_results).run(|a, _| open_table(a, crate::tables::schema::TableId::Result(crate::tables::schema::ResultTable::SectionCuts))),
    c(ResultLineTable, "Result line values", "Integral, mean, largest and smallest value of every result line for every load case and combination, in the table editor").when(has_line_results).run(|a, _| open_table(a, crate::tables::schema::TableId::Result(crate::tables::schema::ResultTable::ResultLines))),
    c(StoreyTable, "Storey results", "Storey shears, overturning moments, drifts and stiffness, and storey masses with centres of mass and rigidity, in the table editor").when(has_storey_results).run(|a, _| open_table(a, crate::tables::schema::TableId::Result(crate::tables::schema::ResultTable::StoreyResults))),
    c(ShowJoints, "Joints", "Draw joints as dots").check(|a| a.state.display.show_joints).run(|a, _| a.state.display.show_joints = !a.state.display.show_joints),
    c(JointLabels, "Joint labels", "Show joint names").check(|a| a.state.display.joint_labels).run(|a, _| a.state.display.joint_labels = !a.state.display.joint_labels),
    c(FrameLabels, "Frame and area labels", "Show frame and area names").check(|a| a.state.display.frame_labels).run(|a, _| a.state.display.frame_labels = !a.state.display.frame_labels),
    c(SectionLabels, "Section names", "Show the section of each frame and area").check(|a| a.state.display.section_labels).run(|a, _| a.state.display.section_labels = !a.state.display.section_labels),
    c(LocalAxes, "Frame local axes", "Show local axis arrows on frames").check(|a| a.state.display.local_axes).run(|a, _| a.state.display.local_axes = !a.state.display.local_axes),
    c(ShowLoadAreas, "Floor load areas", "Draw floor load areas (outline and light fill)").check(|a| a.state.display.show_load_areas).run(|a, _| a.state.display.show_load_areas = !a.state.display.show_load_areas),
    c(TributaryMap, "Floor load tributary map", "Colour each floor load area by the beam that carries each part").check(|a| a.state.display.tributary_map).run(|a, _| {
        a.state.display.tributary_map = !a.state.display.tributary_map;
        if a.state.display.tributary_map {
            a.state.display.show_load_areas = true;
        }
    }),
    c(ShowMesh, "Analysis mesh", "Draw the analysis mesh of meshed areas, coloured by element quality").check(|a| a.state.display.show_mesh).run(|a, _| {
        a.state.display.show_mesh = !a.state.display.show_mesh;
        if a.state.display.show_mesh {
            a.state.result_view = ResultView::None;
        }
    }),
    c(ShowSectionCuts, "Section cuts", "Draw the section cuts, labelled with their forces while a result is shown").check(|a| a.state.display.show_section_cuts).run(|a, _| a.state.display.show_section_cuts = !a.state.display.show_section_cuts),
    c(ShowResultLines, "Result lines", "Draw the result lines, with their diagrams and integrals while a result is shown").check(|a| a.state.display.show_result_lines).run(|a, _| a.state.display.show_result_lines = !a.state.display.show_result_lines),
    // ---- Design ----
    c(SteelPreferences, "Steel design preferences…", "Steel design code (AISC 360-16 LRFD/ASD, EN 1993-1-1 with NDPs) and default member parameters").run(|a, _| design::windows::open_preferences(&mut a.state, DesignKind::Steel)),
    c(SteelCombos, "Select steel design combinations…", "Load combinations the steel design checks").run(|a, _| design::windows::open_combinations(&mut a.state, DesignKind::Steel)),
    c(SteelStart, "Start steel design/check", "Check every steel frame (runs the analysis first when needed)").when(design_idle).run(|a, ctx| design::start(&mut a.state, DesignKind::Steel, ctx)),
    c(SteelDisplay, "Display steel design ratios", "Colour steel frames by demand/capacity ratio").when(|s| has_design(s, DesignKind::Steel)).check(|a| design::display_active(&a.state) && a.state.design_ui.display.steel).run(|a, _| design::show_ratios(&mut a.state, DesignKind::Steel)),
    c(SteelClear, "Clear steel design results", "Remove the steel design results").when(|s| s.design.steel.is_some()).run(|a, _| design::clear(&mut a.state, DesignKind::Steel)),
    c(ConcretePreferences, "Concrete design preferences…", "Concrete design code (ACI 318-19 or EN 1992-1-1 with its NDPs), covers, bar strengths, beam check bars, column layout and default member parameters").run(|a, _| design::windows::open_preferences(&mut a.state, DesignKind::Concrete)),
    c(ConcreteCombos, "Select concrete design combinations…", "Load combinations the concrete design uses").run(|a, _| design::windows::open_combinations(&mut a.state, DesignKind::Concrete)),
    c(ConcreteStart, "Start concrete design", "Design every concrete frame: required steel of beams, capacity of columns (runs the analysis first when needed)").when(design_idle).run(|a, ctx| design::start(&mut a.state, DesignKind::Concrete, ctx)),
    c(ConcreteDisplay, "Display concrete design results", "Colour concrete frames by ratio; label beams with the required steel").when(|s| has_design(s, DesignKind::Concrete)).check(|a| design::display_active(&a.state) && a.state.design_ui.display.concrete).run(|a, _| design::show_ratios(&mut a.state, DesignKind::Concrete)),
    c(ConcreteClear, "Clear concrete design results", "Remove the concrete design results").when(|s| s.design.concrete.is_some()).run(|a, _| design::clear(&mut a.state, DesignKind::Concrete)),
    c(DesignTable, "Design results table", "Ratios, governing combinations and required steel of the designed members in the table editor").when(design::table::available).run(|a, _| {
        a.table_editor.open = true;
        a.table_editor.set_table(crate::tables::schema::TableId::Result(crate::tables::schema::ResultTable::Design));
    }),
    c(DesignOverview, "Design overview…", "Is the structure OK? Members by status (fail, near the limit, pass, not designed, not supported), ratio bands and the members with the highest ratios; a click selects a member")
        .run(|a, _| a.state.design_ui.overview = true),
    c(DesignByStatus, "Colour members by design status", "Colour the designed members by status (fail, near the limit, pass, not designed) instead of by ratio band")
        .check(|a| a.state.design_ui.display.by_status)
        .run(|a, _| a.state.design_ui.display.by_status = !a.state.design_ui.display.by_status),
    c(LiveLoadReduction, "Live load reduction…", "Reduce the live load design forces per member by the tributary area or the floors supported (ASCE 7-22 4.7/4.8, EN 1991-1-1 6.3.1.2)").run(|a, _| a.dialogs.live_reduction.open(&a.state)),
    c(DesignLabels, "Design labels", "Show ratios and required steel on the members while design results are displayed").check(|a| a.state.design_ui.display.labels).run(|a, _| a.state.design_ui.display.labels = !a.state.design_ui.display.labels),
    c(CheckSheet, "Check sheet…", "Calculation record of the selected member's design check").when(one_designed_frame).run(|a, _| {
        if let Some(&f) = a.state.selection.frames.iter().next() {
            design::sheet::open(&mut a.state, f);
        }
    }),
    c(OptimiseSteel, "Optimise steel sections…", "Pick the lightest passing section of each frame's auto-select list, re-analysing until the sections settle").when(idle).run(|a, _| a.section_lists.optimise.open()),
    c(VerifySections, "Verify analysis vs design sections…", "List the auto-select members whose design section differs from the section analysed").run(|a, _| a.section_lists.verify.open()),
    c(MemberSetFromSelection, "Member set from selection", "Design the selected frames together as one continuous member").when(|s| s.selection.frames.len() >= 2).run(member_set_from_selection),
    c(DissolveMemberSets, "Dissolve member sets", "Remove the member sets of the selected frames (they are then designed one by one)").when(has_frames_selected).run(dissolve_member_sets),
    c(GenerateMemberSets, "Generate member sets from collinear frames", "A member set for every chain of frames that continue each other in line with the same section (the selected frames, or all frames)").run(generate_member_sets),
    c(DeflectionCheck, "Deflection check…", "Member deflections against L/n limits for live and total load, with a results table and ratio colours").run(|a, _| design::service::open_deflection(&mut a.state)),
    c(DriftCheck, "Storey drift check…", "Storey drifts against wind (H/n) or seismic (amplified drift Cd x d / Ie) limits, with a results table").run(|a, _| design::service::open_drift(&mut a.state)),
    // ---- Options ----
    c(Colours, "Colours…", "Interface theme (light or dark), model window background, the view cube and the result colours (classic or colour-blind safe)").short("Colour options").icon(Icon::Options).run(|a, _| a.edit.colours = true),
    c(UnitsDecimals, "Units and decimals…", "Display unit and decimal places of each group of values: lengths, section dimensions and properties, displacements, rotations, forces, moments, stresses").run(|a, _| a.dialogs.units.open(&a.state)),
    // ---- Tools ----
    c(ModelStatistics, "Model statistics", "Counts of objects, loads and cases").run(|a, _| a.model_statistics()),
    c(PerformanceReport, "Performance report…", "Anonymised counts and timings of the last analysis and design (no names or coordinates) to copy or save and send").run(|a, _| a.dialogs.performance.open(&a.state)),
    c(MeasureDistance, "Measure distance", "Distance between two points with its X, Y and Z components (not saved)").check(|a| measuring(a, MeasureKind::Distance)).run(|a, _| crate::dimensions::start_measure(&mut a.state, MeasureKind::Distance)),
    c(MeasureAngle, "Measure angle", "Angle between three points: a point on the first arm, the vertex, a point on the second arm (not saved)").check(|a| measuring(a, MeasureKind::Angle)).run(|a, _| crate::dimensions::start_measure(&mut a.state, MeasureKind::Angle)),
    c(MeasureArea, "Measure area", "Area and perimeter of a polygon picked corner by corner; Enter, right-click or the first corner finishes (not saved)").check(|a| measuring(a, MeasureKind::Area)).run(|a, _| crate::dimensions::start_measure(&mut a.state, MeasureKind::Area)),
    planned(ScriptConsole, "Script console"),
    // ---- Help ----
    c(Shortcuts, "Keyboard shortcuts", "List of keyboard shortcuts and mouse controls").run(|a, _| a.edit.shortcuts = true),
    planned(Documentation, "User guide"),
    c(About, "About Keystone", "Version and licence").icon(Icon::Help).run(|a, _| a.dialogs.about = true),
    // ---- Home, recent models and the command search (P9-2) ----
    c(Home, "Home", "The start page: recent models, new model, examples, recovered work").key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::H).check(|a| a.home.open).run(|a, _| a.home.open = !a.home.open || !a.home_can_close()),
    c(NewFromExisting, "New from an existing model…", "A new model with the standards, units, materials, sections, load patterns, cases and combinations of a model you choose, without its geometry").run(|a, _| a.new_from_existing.open(None)),
    c(CommandPalette, "Search commands…", "Find any command, open window or recent model by typing part of its name, and run it").key(Modifiers::COMMAND, Key::K).run(|a, _| a.palette.show_palette()),
];

/// The command with id `id`.
pub fn command(id: Cmd) -> &'static Command {
    &COMMANDS[id as usize]
}

/// Commands with a keyboard shortcut, the ones with more modifiers first (so
/// Ctrl+Shift+Z is seen before Ctrl+Z).
pub fn shortcut_commands() -> Vec<&'static Command> {
    let mut v: Vec<&Command> = COMMANDS.iter().filter(|c| c.shortcut.is_some()).collect();
    let weight = |c: &Command| {
        let m = c.shortcut.unwrap().modifiers;
        m.shift as u8 + m.alt as u8 + m.command as u8 + m.ctrl as u8 + m.mac_cmd as u8
    };
    v.sort_by_key(|c| std::cmp::Reverse(weight(c)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn table_is_in_enum_order() {
        for (k, c) in COMMANDS.iter().enumerate() {
            assert_eq!(c.id as usize, k, "{:?} is out of place", c.id);
        }
    }

    #[test]
    fn labels_are_latin1_and_unique() {
        let mut seen = HashSet::new();
        for c in COMMANDS {
            for s in [c.label, c.short, c.tooltip] {
                assert!(s.chars().all(|ch| (ch as u32) < 256 || ch == '…'), "{s:?} is not Latin-1");
            }
            assert!(seen.insert(c.label), "duplicate menu label {}", c.label);
        }
    }

    #[test]
    fn toolbar_labels_are_unique() {
        let mut seen = HashSet::new();
        for c in COMMANDS.iter().filter(|c| c.icon.is_some()) {
            assert!(seen.insert(c.button_label()), "duplicate button label {}", c.button_label());
        }
    }

    #[test]
    fn shortcuts_are_unique() {
        let mut seen = HashSet::new();
        for c in shortcut_commands() {
            assert!(seen.insert(c.shortcut.unwrap()), "{:?} reuses a shortcut", c.id);
        }
        let order: Vec<Cmd> = shortcut_commands().iter().map(|c| c.id).collect();
        let redo = order.iter().position(|&c| c == Redo).unwrap();
        let undo = order.iter().position(|&c| c == Undo).unwrap();
        assert!(redo < undo);
    }
}
