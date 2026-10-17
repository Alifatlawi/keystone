//! The desktop's workspace in the model file: saved views, guide lines, the
//! work plane (with its rounding), background layers (DXF drawings, with the
//! drawing) and dimensions, stored by the session as an opaque JSON value
//! (`Session::workspace`, the file's `workspace` section).
//!
//! Every field has a default and empty parts are left out, so a model
//! without saved views, guides or a fixed work plane writes no workspace and
//! its file is unchanged. Unknown fields are ignored and missing ones take
//! their defaults, so files stay readable when views gain options.
//!
//! [`State::sync_workspace`] runs every frame: it compares a cheap signature
//! of the saved views, guides and work plane with the last one and, when
//! they changed, writes the workspace into the session (an unsaved change).
//! [`State::load_workspace`] restores it after a model is opened.

use super::{ClipPlane, ClipState, SavedView, SectionBox, Visibility};
use crate::drawing::{Guide, WorkPlaneMode};
use crate::state::{ColorMode, DeformComponent, DisplayMode, DisplayOptions, ResultView, State, ValueLabels, ViewPlane};
use crate::viewport::camera::Camera;
use keystone_core::{AreaId, CaseId, FrameId, GroupId, JointId, PatternId, ResultSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceFile {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<ViewFile>,
    /// Guide lines as two points each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<[[f64; 3]; 2]>,
    /// The work plane and rounding, when they differ from the defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_plane: Option<WorkPlaneFile>,
    /// Background layers with their drawings (`background`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub backgrounds: Vec<crate::background::BackgroundLayer>,
    /// Dimension objects (`dimensions`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<crate::dimensions::Dimension>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkPlaneFile {
    pub plane: PlaneFile,
    pub round: bool,
    pub increment: f64,
    pub show: bool,
}

impl Default for WorkPlaneFile {
    fn default() -> Self {
        let aids = crate::drawing::DrawingAids::default();
        Self { plane: PlaneFile::Auto, round: aids.round, increment: aids.increment, show: aids.show_work_plane }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaneFile {
    #[default]
    Auto,
    Xy(f64),
    Xz(f64),
    Yz(f64),
    Points([[f64; 3]; 3]),
    /// A grid system's plan or elevation plane (see `WorkPlaneMode::Grid`).
    Grid { system: u16, axis: u8, line: u16 },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewFile {
    pub name: String,
    pub plane: ViewPlaneFile,
    pub camera: CameraFile,
    /// Solid (GPU) display; wireframe otherwise.
    pub solid: bool,
    pub display: DisplayFile,
    #[serde(skip_serializing_if = "HiddenFile::is_empty")]
    pub hidden: HiddenFile,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<ClipFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub results: Option<ResultViewFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewPlaneFile {
    #[default]
    ThreeD,
    Plan(usize),
    ElevationXz(usize),
    ElevationYz(usize),
    /// A line of a further grid system: (system, direction, line).
    GridLine(u16, u8, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraFile {
    pub target: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    pub scale: f64,
    pub perspective: bool,
    pub fov_y: f64,
    pub extent: f64,
}

impl Default for CameraFile {
    fn default() -> Self {
        Self::from(&Camera::default())
    }
}

impl From<&Camera> for CameraFile {
    fn from(c: &Camera) -> Self {
        Self { target: c.target, yaw: c.yaw, pitch: c.pitch, scale: c.scale, perspective: c.perspective, fov_y: c.fov_y, extent: c.extent }
    }
}

impl From<&CameraFile> for Camera {
    fn from(c: &CameraFile) -> Self {
        Camera { target: c.target, yaw: c.yaw, pitch: c.pitch, scale: c.scale, perspective: c.perspective, fov_y: c.fov_y, extent: c.extent }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayFile {
    pub joint_labels: bool,
    pub frame_labels: bool,
    pub section_labels: bool,
    pub show_joints: bool,
    pub local_axes: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loads: Option<PatternId>,
    pub scale: f32,
    pub animate: bool,
    pub fill_diagrams: bool,
    pub show_values: bool,
    /// Reactions in joint local axes; left out while off (global).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reactions_local: bool,
    /// Which values are written ([`ValueLabels::key`]); left out when the default.
    #[serde(skip_serializing_if = "is_default_labels")]
    pub value_labels: String,
    #[serde(skip_serializing_if = "is_true")]
    pub smooth_contours: bool,
    pub show_frames: bool,
    pub show_areas: bool,
    pub show_supports: bool,
    /// "section", "material", "object_type" or "group".
    pub color: String,
    /// Groups left out when colouring by group.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub uncoloured_groups: BTreeSet<GroupId>,
    pub show_load_areas: bool,
    pub tributary_map: bool,
    pub show_mesh: bool,
    pub show_section_cuts: bool,
    #[serde(skip_serializing_if = "is_true")]
    pub show_result_lines: bool,
}

impl Default for DisplayFile {
    fn default() -> Self {
        Self::from(&DisplayOptions::default())
    }
}

fn is_default_labels(key: &str) -> bool {
    ValueLabels::from_key(key) == ValueLabels::default()
}

fn is_true(v: &bool) -> bool {
    *v
}

fn color_name(c: ColorMode) -> &'static str {
    match c {
        ColorMode::Section => "section",
        ColorMode::Material => "material",
        ColorMode::ObjectType => "object_type",
        ColorMode::Group => "group",
    }
}

fn color_of(name: &str) -> ColorMode {
    match name {
        "material" => ColorMode::Material,
        "object_type" => ColorMode::ObjectType,
        "group" => ColorMode::Group,
        _ => ColorMode::Section,
    }
}

impl From<&DisplayOptions> for DisplayFile {
    fn from(d: &DisplayOptions) -> Self {
        Self {
            joint_labels: d.joint_labels,
            frame_labels: d.frame_labels,
            section_labels: d.section_labels,
            show_joints: d.show_joints,
            local_axes: d.local_axes,
            loads: d.loads,
            scale: d.scale,
            animate: d.animate,
            fill_diagrams: d.fill_diagrams,
            show_values: d.show_values,
            reactions_local: d.reactions_local,
            value_labels: d.value_labels.key().into(),
            smooth_contours: d.smooth_contours,
            show_frames: d.show_frames,
            show_areas: d.show_areas,
            show_supports: d.show_supports,
            color: color_name(d.color_mode).into(),
            uncoloured_groups: d.uncoloured_groups.clone(),
            show_load_areas: d.show_load_areas,
            tributary_map: d.tributary_map,
            show_mesh: d.show_mesh,
            show_section_cuts: d.show_section_cuts,
            show_result_lines: d.show_result_lines,
        }
    }
}

impl From<&DisplayFile> for DisplayOptions {
    fn from(d: &DisplayFile) -> Self {
        DisplayOptions {
            joint_labels: d.joint_labels,
            frame_labels: d.frame_labels,
            section_labels: d.section_labels,
            show_joints: d.show_joints,
            local_axes: d.local_axes,
            loads: d.loads,
            scale: d.scale,
            animate: d.animate,
            fill_diagrams: d.fill_diagrams,
            show_values: d.show_values,
            reactions_local: d.reactions_local,
            value_labels: ValueLabels::from_key(&d.value_labels),
            smooth_contours: d.smooth_contours,
            deform_component: DeformComponent::default(),
            show_frames: d.show_frames,
            show_areas: d.show_areas,
            show_supports: d.show_supports,
            color_mode: color_of(&d.color),
            uncoloured_groups: d.uncoloured_groups.clone(),
            show_load_areas: d.show_load_areas,
            tributary_map: d.tributary_map,
            show_mesh: d.show_mesh,
            show_section_cuts: d.show_section_cuts,
            show_result_lines: d.show_result_lines,
        }
    }
}

/// Objects hidden in a saved view.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HiddenFile {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub joints: BTreeSet<JointId>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub frames: BTreeSet<FrameId>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub areas: BTreeSet<AreaId>,
}

impl HiddenFile {
    fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipPlaneFile {
    pub enabled: bool,
    pub axis: usize,
    pub value: f64,
    pub keep_above: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SectionBoxFile {
    pub enabled: bool,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipFile {
    pub planes: [ClipPlaneFile; 3],
    pub section_box: SectionBoxFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultViewFile {
    Deformed(ResultSource),
    Forces(ResultSource, usize),
    Reactions(ResultSource),
    Mode(CaseId, usize),
    AreaForces(ResultSource, usize),
}

impl ViewFile {
    pub fn of(v: &SavedView) -> Self {
        let plane = match v.view_plane {
            ViewPlane::ThreeD => ViewPlaneFile::ThreeD,
            ViewPlane::Plan(k) => ViewPlaneFile::Plan(k),
            ViewPlane::ElevationXZ(k) => ViewPlaneFile::ElevationXz(k),
            ViewPlane::ElevationYZ(k) => ViewPlaneFile::ElevationYz(k),
            ViewPlane::SystemLine { system, axis, line } => ViewPlaneFile::GridLine(system, axis, line),
        };
        let clip = v.clip.is_active().then(|| ClipFile {
            planes: v.clip.planes.map(|p| ClipPlaneFile { enabled: p.enabled, axis: p.axis, value: p.value, keep_above: p.keep_above }),
            section_box: SectionBoxFile { enabled: v.clip.section_box.enabled, min: v.clip.section_box.min, max: v.clip.section_box.max },
        });
        let results = match v.result_view {
            ResultView::None => None,
            ResultView::Deformed(s) => Some(ResultViewFile::Deformed(s)),
            ResultView::Forces(s, k) => Some(ResultViewFile::Forces(s, k)),
            ResultView::Reactions(s) => Some(ResultViewFile::Reactions(s)),
            ResultView::Mode(c, k) => Some(ResultViewFile::Mode(c, k)),
            ResultView::AreaForces(s, k) => Some(ResultViewFile::AreaForces(s, k)),
        };
        Self {
            name: v.name.clone(),
            plane,
            camera: CameraFile::from(&v.camera),
            solid: v.display_mode == DisplayMode::Extruded,
            display: DisplayFile::from(&v.display),
            hidden: HiddenFile { joints: v.visibility.joints.clone(), frames: v.visibility.frames.clone(), areas: v.visibility.areas.clone() },
            clip,
            results,
        }
    }

    pub fn to_view(&self) -> SavedView {
        let view_plane = match self.plane {
            ViewPlaneFile::ThreeD => ViewPlane::ThreeD,
            ViewPlaneFile::Plan(k) => ViewPlane::Plan(k),
            ViewPlaneFile::ElevationXz(k) => ViewPlane::ElevationXZ(k),
            ViewPlaneFile::ElevationYz(k) => ViewPlane::ElevationYZ(k),
            ViewPlaneFile::GridLine(system, axis, line) => ViewPlane::SystemLine { system, axis: axis.min(2), line },
        };
        let clip = self.clip.map_or_else(ClipState::default, |c| ClipState {
            planes: c.planes.map(|p| ClipPlane { enabled: p.enabled, axis: p.axis.min(2), value: p.value, keep_above: p.keep_above }),
            section_box: SectionBox { enabled: c.section_box.enabled, min: c.section_box.min, max: c.section_box.max },
        });
        let mut visibility =
            Visibility { joints: self.hidden.joints.clone(), frames: self.hidden.frames.clone(), areas: self.hidden.areas.clone(), rev: 0 };
        if !visibility.is_empty() {
            visibility.touch();
        }
        let result_view = match self.results {
            None => ResultView::None,
            Some(ResultViewFile::Deformed(s)) => ResultView::Deformed(s),
            Some(ResultViewFile::Forces(s, k)) => ResultView::Forces(s, k),
            Some(ResultViewFile::Reactions(s)) => ResultView::Reactions(s),
            Some(ResultViewFile::Mode(c, k)) => ResultView::Mode(c, k),
            Some(ResultViewFile::AreaForces(s, k)) => ResultView::AreaForces(s, k),
        };
        SavedView {
            name: self.name.clone(),
            view_plane,
            camera: Camera::from(&self.camera),
            display_mode: if self.solid { DisplayMode::Extruded } else { DisplayMode::Wireframe },
            display: DisplayOptions::from(&self.display),
            visibility,
            clip,
            result_view,
        }
    }
}

/// A saved view with its visibility mask by revision.
type ViewSignature = (String, ViewPlane, Camera, DisplayMode, DisplayOptions, u64, ClipState, ResultView);

/// What [`State::sync_workspace`] compares between frames: everything that
/// is saved, with visibility masks by their revision (cheap to compare).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorkspaceSignature {
    views: Vec<ViewSignature>,
    guides: Vec<Guide>,
    work_plane: WorkPlaneMode,
    round: bool,
    increment: f64,
    show: bool,
    /// Revisions of the background layers and dimensions.
    backgrounds: u64,
    dimensions: u64,
}

impl State {
    fn workspace_signature(&self) -> WorkspaceSignature {
        WorkspaceSignature {
            views: self
                .saved_views
                .iter()
                .map(|v| (v.name.clone(), v.view_plane, v.camera, v.display_mode, v.display.clone(), v.visibility.rev(), v.clip, v.result_view))
                .collect(),
            guides: self.aids.guides.clone(),
            work_plane: self.aids.work_plane,
            round: self.aids.round,
            increment: self.aids.increment,
            show: self.aids.show_work_plane,
            backgrounds: self.backgrounds.rev(),
            dimensions: self.dimensions.rev(),
        }
    }

    /// The workspace to save with the model (`None` when there is nothing to save).
    pub fn workspace_file(&self) -> Option<WorkspaceFile> {
        let a = &self.aids;
        let plane = match a.work_plane {
            WorkPlaneMode::Auto => PlaneFile::Auto,
            WorkPlaneMode::XY(z) => PlaneFile::Xy(z),
            WorkPlaneMode::XZ(y) => PlaneFile::Xz(y),
            WorkPlaneMode::YZ(x) => PlaneFile::Yz(x),
            WorkPlaneMode::Points(p) => PlaneFile::Points(p),
            WorkPlaneMode::Grid { system, axis, line } => PlaneFile::Grid { system, axis, line },
        };
        let work_plane = WorkPlaneFile { plane, round: a.round, increment: a.increment, show: a.show_work_plane };
        let file = WorkspaceFile {
            views: self.saved_views.iter().map(ViewFile::of).collect(),
            guides: a.guides.iter().map(|g| [g.a, g.b]).collect(),
            work_plane: (work_plane != WorkPlaneFile::default()).then_some(work_plane),
            backgrounds: self.backgrounds.layers().to_vec(),
            dimensions: self.dimensions.items().to_vec(),
        };
        (file != WorkspaceFile::default()).then_some(file)
    }

    /// Puts the saved views, guides and work plane of the session's
    /// workspace into the app (after a model was opened or recovered). An
    /// unreadable workspace is ignored with a status message.
    pub fn load_workspace(&mut self) {
        if let Some(value) = self.session.workspace.clone() {
            match serde_json::from_value::<WorkspaceFile>(value) {
                Ok(w) => {
                    self.saved_views = w.views.iter().map(ViewFile::to_view).collect();
                    self.aids.guides = w.guides.iter().map(|g| Guide { a: g[0], b: g[1] }).collect();
                    let wp = w.work_plane.unwrap_or_default();
                    self.aids.work_plane = match wp.plane {
                        PlaneFile::Auto => WorkPlaneMode::Auto,
                        PlaneFile::Xy(z) => WorkPlaneMode::XY(z),
                        PlaneFile::Xz(y) => WorkPlaneMode::XZ(y),
                        PlaneFile::Yz(x) => WorkPlaneMode::YZ(x),
                        PlaneFile::Points(p) => WorkPlaneMode::Points(p),
                        PlaneFile::Grid { system, axis, line } => WorkPlaneMode::Grid { system, axis, line },
                    };
                    self.aids.round = wp.round;
                    self.aids.increment = if wp.increment > 0.0 { wp.increment } else { WorkPlaneFile::default().increment };
                    self.aids.show_work_plane = wp.show;
                    self.backgrounds.set(w.backgrounds);
                    self.dimensions.set(w.dimensions);
                }
                Err(e) => self.status = format!("Ignored the saved views, guides, background layers and dimensions of this file: {e}"),
            }
        }
        self.workspace_signature = Some(self.workspace_signature());
    }

    /// Writes the saved views, guides and work plane into the session when
    /// they changed since the last call (an unsaved change of the model).
    pub fn sync_workspace(&mut self) {
        let sig = self.workspace_signature();
        if self.workspace_signature.as_ref() == Some(&sig) {
            return;
        }
        let value = self.workspace_file().and_then(|w| serde_json::to_value(w).ok());
        if self.workspace_signature.is_some() {
            self.session.set_workspace(value);
        } else {
            self.session.workspace = value;
        }
        self.workspace_signature = Some(sig);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::ClipPlane;
    use keystone_core::templates;

    fn building() -> keystone_core::Model {
        templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 1)
    }

    #[test]
    fn nothing_to_save_writes_nothing() {
        let mut s = State::new(building());
        s.load_workspace();
        assert!(s.workspace_file().is_none());
        s.sync_workspace();
        assert!(s.session.workspace.is_none());
        assert!(!s.dirty, "an unchanged workspace is not a change");
        let text = s.session.to_document_string().unwrap();
        assert!(!text.contains("workspace"));
    }

    #[test]
    fn a_work_plane_on_a_grid_system_survives_save_and_open() {
        let mut s = State::new(building());
        s.load_workspace();
        s.aids.work_plane = WorkPlaneMode::Grid { system: 1, axis: 0, line: 2 };
        s.sync_workspace();
        let text = s.session.to_document_string().unwrap();
        assert!(text.contains("\"grid\""), "{text}");
        let mut t = State::with_session(keystone_session::Session::from_document_str(&text).unwrap());
        t.load_workspace();
        assert_eq!(t.aids.work_plane, WorkPlaneMode::Grid { system: 1, axis: 0, line: 2 });
    }

    #[test]
    fn views_guides_and_work_plane_survive_save_and_open() {
        let mut s = State::new(building());
        s.load_workspace();
        s.view = ViewPlane::Plan(1);
        s.camera.scale = 55.0;
        s.camera.perspective = true;
        s.display.frame_labels = true;
        s.display.color_mode = ColorMode::Material;
        s.display_mode = DisplayMode::Wireframe;
        s.clip.planes[1] = ClipPlane { enabled: true, axis: 1, value: 2.5, keep_above: true };
        let sel = crate::state::Selection { frames: s.model.frames.ids().take(2).collect(), ..Default::default() };
        let mut vis = Visibility::default();
        vis.hide_selection(&s.model, &sel);
        s.visibility = vis.clone();
        s.result_view = ResultView::Deformed(ResultSource::Case(s.model.cases.first_id().unwrap()));
        s.save_view("Second floor");
        s.aids.guides.push(Guide { a: [1.5, 0.0, 0.0], b: [1.5, 1.0, 0.0] });
        s.aids.work_plane = WorkPlaneMode::XZ(5.0);
        s.aids.round = true;
        s.aids.increment = 0.25;
        s.sync_workspace();
        assert!(s.dirty, "saving a view is an unsaved change");
        let text = s.session.to_document_string().unwrap();
        assert!(text.contains("\"workspace\"") && text.contains("Second floor"));

        // Open the text again in a fresh app state.
        let session = keystone_session::Session::from_document_str(&text).unwrap();
        let mut t = State::with_session(session);
        t.load_workspace();
        assert_eq!(t.saved_views.len(), 1);
        let (a, b) = (&s.saved_views[0], &t.saved_views[0]);
        assert_eq!(a.name, b.name);
        assert_eq!(a.view_plane, b.view_plane);
        assert_eq!(a.camera, b.camera);
        assert_eq!(a.display_mode, b.display_mode);
        assert_eq!(a.display, b.display);
        assert_eq!(a.clip, b.clip);
        assert_eq!(a.result_view, b.result_view);
        assert_eq!(a.visibility.hidden_counts(), b.visibility.hidden_counts());
        assert_eq!(a.visibility.frames, b.visibility.frames);
        assert_eq!(t.aids.guides, s.aids.guides);
        assert_eq!(t.aids.work_plane, WorkPlaneMode::XZ(5.0));
        assert!(t.aids.round);
        assert_eq!(t.aids.increment, 0.25);
        // Loading is not a change, and writing again gives the same text.
        t.sync_workspace();
        assert!(!t.dirty);
        assert_eq!(t.session.to_document_string().unwrap(), text);
        // Restoring the saved view works as before.
        assert!(t.restore_view(0));
        assert_eq!(t.view, ViewPlane::Plan(1));
        assert_eq!(t.visibility.frames, vis.frames);
        // Removing everything again removes the workspace from the file.
        t.saved_views.clear();
        t.aids.guides.clear();
        t.aids.work_plane = WorkPlaneMode::Auto;
        t.aids.round = false;
        t.aids.increment = crate::drawing::DrawingAids::default().increment;
        t.sync_workspace();
        assert!(t.session.workspace.is_none());
        assert!(!t.session.to_document_string().unwrap().contains("workspace"));
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let v = serde_json::json!({ "views": [{ "name": "A", "later_option": 3, "camera": { "scale": 12.0 } }], "future": true });
        let w: WorkspaceFile = serde_json::from_value(v).unwrap();
        let view = w.views[0].to_view();
        assert_eq!(view.name, "A");
        assert_eq!(view.camera.scale, 12.0);
        assert_eq!(view.camera.yaw, Camera::default().yaw);
        assert_eq!(view.display, DisplayOptions::default());
    }
}
