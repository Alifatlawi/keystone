//! The structural model: geometry, properties, loads and analysis settings.

use crate::ids::*;
use crate::loads::*;
use crate::properties::Material;
use crate::pvec::PVec;
use crate::properties::FrameSection;
use crate::properties::ShellSection;
use crate::loads::spectrum::SpectrumFunction;
use crate::loads::time_function::TimeFunction;
use crate::units::UnitSystem;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod area;
pub mod area_edges;
pub mod axes;
mod area_mesh;
pub mod constraints;
pub mod coord_system;
pub mod curve;
mod frame;
mod grid;
mod joint;
mod joint_patterns;
mod options;
mod openings;
pub mod project;
pub mod result_lines;
pub mod section_cuts;
pub mod standards;
pub mod storeys;
pub mod table_sets;
pub mod terms;

pub use area::*;
pub use area_edges::{AreaEdge, EdgeAxes, EdgeChange, LineHinge, LineHingePreset, LineSupport, LineSupportPreset};
pub use axes::{AxesPlane, AxesReference, AxesTarget, CardinalPoint, InsertionPoint, LOCAL_DOF_LABELS};
pub use area_mesh::*;
pub use constraints::{AreaSpring, AutoAxis, ConstraintAxis, ConstraintKind, JointConstraint, LineSpring};
pub use coord_system::{Axes3, CoordSystem, IDENTITY_AXES, UserAxes, system_label, system_rotation};
pub use curve::{Arc, CurveSegments, FrameCurve};
pub use frame::*;
pub use grid::*;
pub use joint::*;
pub use options::*;
pub use openings::{NetArea, Opening, auto_mesh};
pub use project::{ChapterKind, ChapterSettings, PageSize, ProjectInfo, ReportPart, ReportSettings};
pub use table_sets::{TableFilter, TableSet};
pub use result_lines::{LineQuantity, LineQuantityKind, ProjectionAxis, ResultLine};
pub use section_cuts::{CutAxes, CutDefinition, CutOrigin, SectionCut};
pub use standards::{AxisNaming, ProjectStandards, Region, SpectrumStandard, UnitTemplate};
pub use storeys::{Storey, StoreySource, StoreyStiffnessBasis};
pub use terms::{TermKind, sap_name};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub title: String,
    #[serde(default)]
    pub display_units: UnitSystem,
    #[serde(default)]
    pub grid: GridSystem,
    pub materials: Arena<MaterialId, Material>,
    pub sections: Arena<SectionId, FrameSection>,
    pub joints: Arena<JointId, Joint>,
    pub frames: Arena<FrameId, Frame>,
    #[serde(default)]
    pub shell_sections: Arena<ShellSectionId, ShellSection>,
    #[serde(default)]
    pub areas: Arena<AreaId, Area>,
    #[serde(default)]
    pub diaphragms: Arena<DiaphragmId, Diaphragm>,
    pub patterns: Arena<PatternId, LoadPattern>,
    #[serde(default)]
    pub spectra: Arena<SpectrumId, SpectrumFunction>,
    #[serde(default)]
    pub time_functions: Arena<TimeFunctionId, TimeFunction>,
    #[serde(default)]
    pub joint_loads: PVec<JointLoad>,
    #[serde(default)]
    pub joint_displacements: PVec<JointDisplacement>,
    #[serde(default)]
    pub frame_loads: PVec<FrameLoad>,
    #[serde(default)]
    pub area_loads: PVec<AreaLoad>,
    /// Free loads: loads drawn in a plane and projected onto the areas they
    /// hit (see [`crate::loads::FreeLoad`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "PVec::is_empty")]
    pub free_loads: PVec<FreeLoad>,
    /// Opening loads: pressures over openings carried to their edges (see
    /// [`crate::loads::OpeningLoad`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "PVec::is_empty")]
    pub opening_loads: PVec<crate::loads::OpeningLoad>,
    pub cases: Arena<CaseId, LoadCase>,
    pub combos: Arena<ComboId, Combination>,
    #[serde(default)]
    pub options: AnalysisOptions,
    /// Named parameters usable in numeric input fields (`span/2 + 0.3`), SI values.
    #[serde(default)]
    pub parameters: std::collections::BTreeMap<String, f64>,
    /// Auto-select section lists for design optimisation.
    #[serde(default)]
    pub section_lists: Arena<SectionListId, SectionList>,
    /// Member sets: frames designed together as one continuous member
    /// (see [`crate::groups::member_set`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub member_sets: Arena<MemberSetId, crate::groups::member_set::MemberSet>,
    /// Automatic seismic loads: the definition and the patterns and cases it
    /// generated (see [`crate::loads::seismic`]). Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seismic: Option<crate::loads::seismic::SeismicLoads>,
    /// Automatic wind loads: the definition and the patterns and cases it
    /// generated (see [`crate::loads::wind`]). Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind: Option<crate::loads::wind::WindLoads>,
    /// Automatic snow loads on roofs: the definition and the patterns and
    /// cases it generated (see [`crate::loads::snow`]). Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snow: Option<crate::loads::snow::SnowLoads>,
    /// Earth and water pressure on walls: the definition and the patterns
    /// and cases it generated (see [`crate::loads::earth`]). Left out of
    /// the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earth: Option<crate::loads::earth::EarthPressureLoads>,
    /// Floor load areas: surface loads distributed to the frames on their
    /// edges (see [`crate::loads::LoadArea`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub load_areas: Arena<LoadAreaId, LoadArea>,
    /// Groups: named sets of objects with a colour (see
    /// [`crate::groups::group`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub groups: Arena<GroupId, crate::groups::group::Group>,
    /// Saved rule-based selections (see [`crate::groups::rules`]). Left out
    /// of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub selection_rules: Arena<SelectionRuleId, crate::groups::rules::SelectionRule>,
    /// Storeys of the building (see [`storeys`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub storeys: Arena<StoreyId, Storey>,
    /// Section cuts (see [`section_cuts`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub section_cuts: Arena<SectionCutId, SectionCut>,
    /// What the storey results' storey stiffness divides the shear by (see
    /// [`storeys::StoreyStiffnessBasis`]). Left out of the file at its default.
    #[serde(default, skip_serializing_if = "storeys::StoreyStiffnessBasis::is_default")]
    pub storey_stiffness: storeys::StoreyStiffnessBasis,
    /// Result lines: shell results along a line across areas (see
    /// [`result_lines`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub result_lines: Arena<ResultLineId, ResultLine>,
    /// Openings: polygons of joints cut out of every area they overlap (see
    /// [`Opening`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub openings: Arena<OpeningId, Opening>,
    /// Joint constraints (body, plate, rod, beam, equal, local, weld and
    /// diaphragms of any axis; see [`constraints`]); joints list theirs in
    /// [`Joint::constraints`]. Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub constraints: Arena<ConstraintId, JointConstraint>,
    /// Saved settings of the combination wizard (see
    /// [`crate::loads::combination_settings`]). Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combination_settings: Option<crate::loads::combination_settings::CombinationSettings>,
    /// Project standards chosen in File › New model or Define › Project
    /// standards… (see [`standards`]). Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standards: Option<ProjectStandards>,
    /// Named nodal support types (see [`crate::properties::supports`]).
    /// Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub support_types: Arena<SupportTypeId, crate::properties::SupportType>,
    /// Named release (member hinge) types (see
    /// [`crate::properties::hinges`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub release_types: Arena<ReleaseTypeId, crate::properties::ReleaseType>,
    /// Named frame modifier sets (see [`crate::properties::named_sets`]).
    /// Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub frame_modifier_sets: Arena<FrameModifierSetId, crate::properties::FrameModifierSet>,
    /// Named area modifier sets. Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub area_modifier_sets: Arena<AreaModifierSetId, crate::properties::AreaModifierSet>,
    /// Joint patterns: named values per joint (a formula `A·x + B·y + C·z
    /// + D` and joints' own values) that loads "by joint pattern" scale
    /// with (see [`crate::loads::JointPattern`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub joint_patterns: Arena<JointPatternId, JointPattern>,
    /// Pattern (skip) live loads: per source live pattern the arrangement
    /// options and what the generator made (see
    /// [`crate::loads::pattern_live`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_patterns: Vec<crate::loads::LivePatternSet>,
    /// Project information for reports (see [`project`]). Left out of the
    /// file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectInfo>,
    /// The report's chapters and page settings (see [`project`]). Left out
    /// of the file when unset (the default report).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportSettings>,
    /// Named table sets (tables with a row filter) for showing, exporting
    /// and printing tables (see [`table_sets`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table_sets: Vec<TableSet>,
}

impl Default for Model {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    pub message: String,
}

impl Model {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            display_units: UnitSystem::default(),
            grid: GridSystem::default(),
            materials: Arena::new(),
            sections: Arena::new(),
            joints: Arena::new(),
            frames: Arena::new(),
            shell_sections: Arena::new(),
            areas: Arena::new(),
            diaphragms: Arena::new(),
            patterns: Arena::new(),
            spectra: Arena::new(),
            time_functions: Arena::new(),
            joint_loads: PVec::new(),
            joint_displacements: PVec::new(),
            frame_loads: PVec::new(),
            area_loads: PVec::new(),
            free_loads: PVec::new(),
            opening_loads: PVec::new(),
            cases: Arena::new(),
            combos: Arena::new(),
            options: AnalysisOptions::default(),
            parameters: std::collections::BTreeMap::new(),
            section_lists: Arena::new(),
            member_sets: Arena::new(),
            seismic: None,
            wind: None,
            snow: None,
            earth: None,
            load_areas: Arena::new(),
            groups: Arena::new(),
            selection_rules: Arena::new(),
            storeys: Arena::new(),
            section_cuts: Arena::new(),
            storey_stiffness: Default::default(),
            result_lines: Arena::new(),
            openings: Arena::new(),
            constraints: Arena::new(),
            combination_settings: None,
            standards: None,
            support_types: Arena::new(),
            release_types: Arena::new(),
            frame_modifier_sets: Arena::new(),
            area_modifier_sets: Arena::new(),
            joint_patterns: Arena::new(),
            live_patterns: Vec::new(),
            project: None,
            report: None,
            table_sets: Vec::new(),
        }
    }

    /// The report settings saved with the model, or the default report
    /// (A4 for metric display units, Letter otherwise), with every chapter.
    pub fn report_settings(&self) -> ReportSettings {
        match &self.report {
            Some(r) => r.normalized(),
            None => ReportSettings::defaults(self.display_units.is_metric()),
        }
    }

    // ---- joints -------------------------------------------------------------

    pub fn add_joint(&mut self, position: [f64; 3]) -> JointId {
        let name = self.joints.next_numeric_name();
        self.joints.insert(Joint::new(name, position))
    }

    pub fn joint_at(&self, position: [f64; 3], tolerance: f64) -> Option<JointId> {
        self.joints.iter().find(|(_, j)| distance(j.position, position) <= tolerance).map(|(id, _)| id)
    }

    /// Returns the joint at `position` (within `tolerance`), creating one if needed.
    pub fn joint_at_or_add(&mut self, position: [f64; 3], tolerance: f64) -> JointId {
        self.joint_at(position, tolerance).unwrap_or_else(|| self.add_joint(position))
    }

    // ---- frames -------------------------------------------------------------

    pub fn add_frame(&mut self, joint_i: JointId, joint_j: JointId, section: SectionId) -> FrameId {
        let name = self.frames.next_numeric_name();
        self.frames.insert(Frame::new(name, joint_i, joint_j, section))
    }

    /// Adds a frame between two points, reusing joints that already exist there.
    pub fn add_frame_between(&mut self, a: [f64; 3], b: [f64; 3], section: SectionId) -> FrameId {
        let tol = self.merge_tolerance();
        let i = self.joint_at_or_add(a, tol);
        let j = self.joint_at_or_add(b, tol);
        self.add_frame(i, j, section)
    }

    pub fn frame_between(&self, i: JointId, j: JointId) -> Option<FrameId> {
        self.frames
            .iter()
            .find(|(_, f)| (f.joint_i == i && f.joint_j == j) || (f.joint_i == j && f.joint_j == i))
            .map(|(id, _)| id)
    }

    /// Length of frame `id`: between its joints, or along the segments of a
    /// curved frame (see [`curve`]).
    pub fn frame_length(&self, id: FrameId) -> f64 {
        let f = &self.frames[id];
        let (a, b) = (self.joints[f.joint_i].position, self.joints[f.joint_j].position);
        match &f.curve {
            Some(c) if c.arc(a, b).is_some() => curve::chain_length(&c.points(a, b)),
            _ => distance(a, b),
        }
    }

    /// The arc of a curved frame (`None` for a straight or flat one).
    pub fn frame_arc(&self, id: FrameId) -> Option<Arc> {
        let f = self.frames.get(id)?;
        let (a, b) = (self.joints.get(f.joint_i)?.position, self.joints.get(f.joint_j)?.position);
        f.curve.as_ref()?.arc(a, b)
    }

    /// The frame is curved (has an arc that is not flat).
    pub fn frame_is_curved(&self, id: FrameId) -> bool {
        self.frame_arc(id).is_some()
    }

    /// Points along frame `id`: its joints, with the segment points of a
    /// curved frame between them.
    pub fn frame_points(&self, id: FrameId) -> Vec<[f64; 3]> {
        let f = &self.frames[id];
        let (a, b) = (self.joints[f.joint_i].position, self.joints[f.joint_j].position);
        match &f.curve {
            Some(c) => c.points(a, b),
            None => vec![a, b],
        }
    }

    /// The straight pieces of frame `id` with their rotation about local 1
    /// (degrees, advanced reference resolved): one piece for a straight
    /// frame, the segments of a curved one with local axes carried along the
    /// arc (see [`curve::segment_angles`]).
    pub fn frame_segments(&self, id: FrameId) -> Vec<([f64; 3], [f64; 3], f64)> {
        let f = &self.frames[id];
        let pts = self.frame_points(id);
        match self.frame_arc(id) {
            Some(arc) => {
                let angles = curve::segment_angles(&arc, &pts, f.angle, f.axes_reference.as_ref());
                pts.windows(2).zip(angles).map(|(w, a)| (w[0], w[1], a)).collect()
            }
            None => vec![(pts[0], pts[1], f.local_angle(pts[0], pts[1]))],
        }
    }

    /// The point at distance `x` along frame `id` (along its segments when
    /// curved) and the index of the segment it is on.
    pub fn frame_point_at(&self, id: FrameId, x: f64) -> ([f64; 3], usize) {
        let pts = self.frame_points(id);
        let mut left = x.max(0.0);
        for (k, w) in pts.windows(2).enumerate() {
            let len = distance(w[0], w[1]);
            if left <= len || k + 2 == pts.len() {
                let t = if len > 0.0 { (left / len).min(1.0) } else { 0.0 };
                return (std::array::from_fn(|c| w[0][c] + (w[1][c] - w[0][c]) * t), k);
            }
            left -= len;
        }
        (pts[0], 0)
    }

    /// Relative position (0..1 of the length) of `p` on frame `id`, when it
    /// lies on the frame's axis within `tol` strictly between its ends (on
    /// the arc of a curved frame).
    pub fn frame_param_of(&self, id: FrameId, p: [f64; 3], tol: f64) -> Option<f64> {
        let (a, b) = self.frame_endpoints(id);
        match self.frame_arc(id) {
            Some(arc) => {
                let phi = arc.angle_of(p);
                let on = distance(arc.point(phi), p) <= tol && phi * arc.radius > tol && (arc.angle - phi) * arc.radius > tol;
                on.then(|| phi / arc.angle)
            }
            None => {
                let len = distance(a, b);
                if len <= 0.0 {
                    return None;
                }
                let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let t = (0..3).map(|k| ab[k] * (p[k] - a[k])).sum::<f64>() / (len * len);
                let foot = std::array::from_fn(|k| a[k] + ab[k] * t);
                (t * len > tol && (1.0 - t) * len > tol && distance(foot, p) <= tol).then_some(t)
            }
        }
    }

    pub fn frame_endpoints(&self, id: FrameId) -> ([f64; 3], [f64; 3]) {
        let f = &self.frames[id];
        (self.joints[f.joint_i].position, self.joints[f.joint_j].position)
    }

    /// Rotation about local 1 (degrees) of frame `id` with its advanced axes
    /// reference resolved (see [`Frame::local_angle`]).
    pub fn frame_angle(&self, id: FrameId) -> f64 {
        let (pi, pj) = self.frame_endpoints(id);
        self.frames[id].local_angle(pi, pj)
    }

    /// Where the section of frame `id` sits relative to its joints, when it is
    /// not centred on the joint line (see [`InsertionPoint`]); `None` for the
    /// default insertion or a frame without length.
    pub fn frame_eccentricity(&self, id: FrameId) -> Option<axes::FrameEccentricity> {
        let f = &self.frames[id];
        if f.insertion.is_default() {
            return None;
        }
        let (pi, pj) = self.frame_endpoints(id);
        // A tapered section's centroid moves along it: the centroid line runs
        // from the centroid of the shape at joint i to that at joint j.
        let c = self.sections.get(f.section).map_or([[0.0; 2]; 2], |s| {
            [s.shape.centroid_from_cardinal(f.insertion.cardinal), s.end_shape().centroid_from_cardinal(f.insertion.cardinal)]
        });
        axes::frame_eccentricity(pi, pj, f.angle, f.axes_reference.as_ref(), &f.insertion, c)
    }

    /// The line frame `id`'s section is drawn along (its centroid line: the
    /// joints moved by the insertion point and joint offsets, whether or not
    /// the analysis transforms the stiffness) and its rotation about local 1.
    pub fn frame_drawn_line(&self, id: FrameId) -> ([f64; 3], [f64; 3], f64) {
        let (pi, pj) = self.frame_endpoints(id);
        match self.frame_eccentricity(id) {
            None => (pi, pj, self.frames[id].local_angle(pi, pj)),
            Some(e) => {
                let a = std::array::from_fn(|k| pi[k] + e.offset_i[k]);
                let b = std::array::from_fn(|k| pj[k] + e.offset_j[k]);
                (a, b, self.frames[id].local_angle(a, b))
            }
        }
    }

    /// Geometric tolerance for merging joints, scaled to the model size.
    pub fn merge_tolerance(&self) -> f64 {
        let (lo, hi) = self.bounds();
        (distance(lo, hi) * 1e-6).max(1e-6)
    }

    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let grid_points = self.grid.x.iter().map(|&x| [x, 0.0, 0.0])
            .chain(self.grid.y.iter().map(|&y| [0.0, y, 0.0]))
            .chain(self.grid.z.iter().map(|&z| [0.0, 0.0, z]));
        for p in self.joints.values().map(|j| j.position).chain(grid_points) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if lo[0] > hi[0] {
            return ([0.0; 3], [1.0; 3]);
        }
        (lo, hi)
    }

    // ---- deletion with cascading clean-up -------------------------------------

    pub fn delete_frames(&mut self, ids: &BTreeSet<FrameId>) {
        for id in ids {
            self.frames.remove(*id);
        }
        self.frame_loads.retain(|l| !ids.contains(&l.frame));
        if let Some(s) = &mut self.snow {
            s.retain_objects(|_| true, |_| true, |f| !ids.contains(&f));
        }
        if let Some(w) = &mut self.wind {
            w.retain_objects(|_| true, |_| true, |f| !ids.contains(&f));
        }
        self.prune_member_sets(ids);
        self.prune_groups();
    }

    pub fn delete_areas(&mut self, ids: &BTreeSet<AreaId>) {
        for id in ids {
            self.areas.remove(*id);
        }
        self.area_loads.retain(|l| !ids.contains(&l.area));
        self.forget_free_load_areas(ids);
        if let Some(s) = &mut self.snow {
            s.retain_objects(|a| !ids.contains(&a), |_| true, |_| true);
        }
        if let Some(e) = &mut self.earth {
            e.retain_areas(|a| !ids.contains(&a));
        }
        if let Some(w) = &mut self.wind {
            w.retain_objects(|a| !ids.contains(&a), |_| true, |_| true);
        }
        self.prune_groups();
    }

    /// Deletes joints and every frame and area connected to them.
    pub fn delete_joints(&mut self, ids: &BTreeSet<JointId>) {
        let frames: BTreeSet<FrameId> = self
            .frames
            .iter()
            .filter(|(_, f)| ids.contains(&f.joint_i) || ids.contains(&f.joint_j))
            .map(|(id, _)| id)
            .collect();
        self.delete_frames(&frames);
        let areas: BTreeSet<AreaId> =
            self.areas.iter().filter(|(_, a)| a.joints.iter().any(|j| ids.contains(j))).map(|(id, _)| id).collect();
        self.delete_areas(&areas);
        let load_areas: BTreeSet<LoadAreaId> =
            self.load_areas.iter().filter(|(_, a)| a.joints.iter().any(|j| ids.contains(j))).map(|(id, _)| id).collect();
        self.delete_load_areas(&load_areas);
        let openings: BTreeSet<OpeningId> =
            self.openings.iter().filter(|(_, o)| o.joints.iter().any(|j| ids.contains(j))).map(|(id, _)| id).collect();
        self.delete_openings(&openings);
        for id in ids {
            self.joints.remove(*id);
        }
        self.joint_loads.retain(|l| !ids.contains(&l.joint));
        self.joint_displacements.retain(|l| !ids.contains(&l.joint));
        self.forget_joint_pattern_values(ids);
        self.prune_groups();
    }

    /// Removes joints that are not connected to any frame and carry no restraint or load.
    pub fn delete_orphan_joints(&mut self) {
        let used: BTreeSet<JointId> = self
            .frames
            .values()
            .flat_map(|f| [f.joint_i, f.joint_j])
            .chain(self.areas.values().flat_map(|a| a.joints.iter().copied()))
            .chain(self.load_areas.values().flat_map(|a| a.joints.iter().copied()))
            .chain(self.openings.values().flat_map(|o| o.joints.iter().copied()))
            .collect();
        let loaded: BTreeSet<JointId> = self.joint_loads.iter().map(|l| l.joint).collect();
        let orphans: BTreeSet<JointId> = self
            .joints
            .iter()
            .filter(|(id, j)| !used.contains(id) && !loaded.contains(id) && !j.is_supported() && j.constraints.is_empty())
            .map(|(id, _)| id)
            .collect();
        self.delete_joints(&orphans);
    }

    pub fn delete_pattern(&mut self, id: PatternId) {
        self.patterns.remove(id);
        for (_, p) in self.patterns.iter_mut() {
            if p.notional.is_some_and(|n| n.gravity == id) {
                p.notional = None;
            }
        }
        self.joint_loads.retain(|l| l.pattern != id);
        self.joint_displacements.retain(|l| l.pattern != id);
        self.frame_loads.retain(|l| l.pattern != id);
        self.area_loads.retain(|l| l.pattern != id);
        self.free_loads.retain(|l| l.pattern != id);
        if self.opening_loads.iter().any(|l| l.pattern == id) {
            self.opening_loads.retain(|l| l.pattern != id);
        }
        for (_, case) in self.cases.iter_mut() {
            match &mut case.kind {
                LoadCaseKind::LinearStatic { loads, .. } => loads.retain(|pf| pf.pattern != id),
                LoadCaseKind::LinearTimeHistory { loads, .. } => {
                    loads.retain(|l| l.source != TimeHistorySource::Pattern(id));
                }
                LoadCaseKind::Modal { .. } | LoadCaseKind::ResponseSpectrum { .. } => {}
            }
        }
        if let Some(pd) = &mut self.options.p_delta {
            pd.loads.retain(|pf| pf.pattern != id);
        }
        self.options.mass_source.patterns.retain(|pf| pf.pattern != id);
        if let Some(MassPreset::Asce7 { partitions, .. }) = &mut self.options.mass_source.preset {
            if *partitions == Some(id) {
                *partitions = None;
            }
        }
        if let Some(s) = &mut self.seismic {
            s.patterns.retain(|&p| p != id);
            for g in &mut s.generated {
                if g.torsion == Some(id) {
                    g.torsion = None;
                }
            }
        }
        if let Some(w) = &mut self.wind {
            w.patterns.retain(|&p| p != id);
        }
        if let Some(s) = &mut self.snow {
            s.patterns.retain(|&p| p != id);
        }
        for s in &mut self.live_patterns {
            s.patterns.retain(|&p| p != id);
        }
        if let Some(e) = &mut self.earth {
            e.patterns.retain(|&p| p != id);
        }
        let users: Vec<LoadAreaId> =
            self.load_areas.iter().filter(|(_, a)| a.loads.iter().any(|l| l.pattern == id)).map(|(k, _)| k).collect();
        for k in users {
            self.load_areas[k].loads.retain(|l| l.pattern != id);
        }
    }

    /// The cases an analysis computes: those marked "to solve", every case a
    /// combination uses (directly or through other combinations), and the
    /// modal case of each of these that needs one.
    pub fn cases_to_analyse(&self) -> std::collections::BTreeSet<CaseId> {
        let mut out: std::collections::BTreeSet<CaseId> = self.cases.iter().filter(|(_, c)| c.solve).map(|(id, _)| id).collect();
        for combo in self.combos.values() {
            for it in &combo.items {
                if let ResultSource::Case(c) = it.source {
                    if self.cases.contains(c) {
                        out.insert(c);
                    }
                }
            }
        }
        let deps: Vec<CaseId> = out.iter().filter_map(|&c| self.cases.get(c).and_then(|c| c.modal_dependency())).collect();
        out.extend(deps.into_iter().filter(|&c| self.cases.contains(c)));
        out
    }

    pub fn delete_case(&mut self, id: CaseId) {
        self.cases.remove(id);
        // Response spectrum and modal time history cases that used this modal
        // case are removed too.
        let dependents: Vec<CaseId> =
            self.cases.iter().filter(|(_, c)| c.modal_dependency() == Some(id)).map(|(cid, _)| cid).collect();
        for d in dependents {
            self.delete_case(d);
        }
        for (_, combo) in self.combos.iter_mut() {
            combo.items.retain(|it| it.source != ResultSource::Case(id));
        }
        if let Some(s) = &mut self.seismic {
            s.cases.retain(|&c| c != id);
        }
        if let Some(w) = &mut self.wind {
            w.cases.retain(|&c| c != id);
        }
        if let Some(s) = &mut self.snow {
            s.cases.retain(|&c| c != id);
        }
        for s in &mut self.live_patterns {
            s.cases.retain(|&c| c != id);
        }
        if let Some(e) = &mut self.earth {
            e.cases.retain(|&c| c != id);
        }
        if let Some(s) = &mut self.combination_settings {
            s.remove_case(id);
        }
    }

    pub fn delete_combo(&mut self, id: ComboId) {
        self.combos.remove(id);
        for s in &mut self.live_patterns {
            if s.envelope == Some(id) {
                s.envelope = None;
            }
            s.replaced.retain(|&c| c != id);
        }
        if let Some(s) = &mut self.combination_settings {
            s.remove_combo(id);
        }
        for (_, combo) in self.combos.iter_mut() {
            combo.items.retain(|it| it.source != ResultSource::Combo(id));
        }
    }

    pub fn spectrum_in_use(&self, id: SpectrumId) -> bool {
        self.cases.values().any(|c| match &c.kind {
            LoadCaseKind::ResponseSpectrum { loads, .. } => loads.iter().any(|l| l.function == id),
            _ => false,
        })
    }

    pub fn time_function_in_use(&self, id: TimeFunctionId) -> bool {
        self.cases.values().any(|c| match &c.kind {
            LoadCaseKind::LinearTimeHistory { loads, .. } => loads.iter().any(|l| l.function == id),
            _ => false,
        })
    }

    /// Deletes a frame section and removes it from every section list. Frames
    /// that still use it are left as they are (callers check
    /// [`Model::section_in_use`] first).
    pub fn delete_section(&mut self, id: SectionId) {
        self.sections.remove(id);
        // Touch only the lists that change, so undo snapshots keep sharing the rest.
        let lists: Vec<SectionListId> =
            self.section_lists.iter().filter(|(_, l)| l.sections.contains(&id)).map(|(k, _)| k).collect();
        for k in lists {
            self.section_lists[k].sections.retain(|&s| s != id);
        }
    }

    /// Deletes a section list and clears the auto-select assignment of every
    /// frame that used it.
    pub fn delete_section_list(&mut self, id: SectionListId) {
        self.section_lists.remove(id);
        let frames: Vec<FrameId> =
            self.frames.iter().filter(|(_, f)| f.auto_select == Some(id)).map(|(k, _)| k).collect();
        for k in frames {
            self.frames[k].auto_select = None;
        }
    }

    /// True when a frame uses `id` as its auto-select list.
    pub fn section_list_in_use(&self, id: SectionListId) -> bool {
        self.frames.values().any(|f| f.auto_select == Some(id))
    }

    pub fn section_in_use(&self, id: SectionId) -> bool {
        self.frames.values().any(|f| f.section == id)
    }

    pub fn material_in_use(&self, id: MaterialId) -> bool {
        self.sections.values().any(|s| s.material == id) || self.shell_sections.values().any(|s| s.material == id)
    }

    pub fn shell_section_in_use(&self, id: ShellSectionId) -> bool {
        self.areas.values().any(|a| a.section == id)
    }

    pub fn delete_diaphragm(&mut self, id: DiaphragmId) {
        self.diaphragms.remove(id);
        for (_, j) in self.joints.iter_mut() {
            if j.diaphragm == Some(id) {
                j.diaphragm = None;
            }
        }
    }

    /// Deletes a joint constraint; its joints leave it.
    pub fn delete_constraint(&mut self, id: ConstraintId) {
        self.constraints.remove(id);
        let members: Vec<JointId> = self.joints.iter().filter(|(_, j)| j.constraints.contains(&id)).map(|(k, _)| k).collect();
        for k in members {
            self.joints[k].constraints.retain(|&c| c != id);
        }
    }

    /// Joints held by distributed springs: the joints of frames with line
    /// springs and of areas with area springs (the foundation supports them).
    pub fn spring_supported_joints(&self) -> BTreeSet<JointId> {
        let mut out = BTreeSet::new();
        for f in self.frames.values().filter(|f| f.line_spring.is_some_and(|s| !s.is_zero())) {
            out.insert(f.joint_i);
            out.insert(f.joint_j);
        }
        for a in self.areas.values().filter(|a| a.springs.is_some_and(|s| !s.is_zero())) {
            out.extend(a.joints.iter().copied());
        }
        // Line supports on area edges hold the edge's joints.
        out.extend(self.line_supported_joints());
        out
    }

    /// Whether anything supports the structure: a restraint or spring at a
    /// joint, or a line or area spring.
    pub fn has_supports(&self) -> bool {
        self.joints.values().any(Joint::is_supported)
            || self.frames.values().any(|f| f.line_spring.is_some_and(|s| !s.is_zero()))
            || self.areas.values().any(|a| a.springs.is_some_and(|s| !s.is_zero()))
            || !self.line_supported_joints().is_empty()
    }

    /// The joints of constraint `id`, in joint order.
    pub fn constraint_joints(&self, id: ConstraintId) -> Vec<JointId> {
        self.joints.iter().filter(|(_, j)| j.constraints.contains(&id)).map(|(k, _)| k).collect()
    }

    /// The kind of constraint `id` as the analysis applies it: an `Auto`
    /// axis resolved from the positions of its joints (those without local
    /// axes, which take part in it), with a note when the geometry does not
    /// give the axis exactly (see [`ConstraintKind::resolve`]).
    pub fn resolved_constraint_kind(&self, id: ConstraintId) -> (ConstraintKind, Option<String>) {
        let kind = self.constraints[id].kind;
        if !kind.is_auto() {
            return (kind, None);
        }
        let points: Vec<[f64; 3]> =
            self.joints.values().filter(|j| j.constraints.contains(&id) && j.rotation().is_none()).map(|j| j.position).collect();
        kind.resolve(&points, self.merge_tolerance())
    }

    pub fn add_area(&mut self, joints: Vec<JointId>, section: ShellSectionId) -> AreaId {
        let name = self.areas.next_numeric_name();
        self.areas.insert(Area { name, joints, section, mesh: None, modifiers: None, springs: None, modifier_set: None, curves: Vec::new(), edges: Vec::new() })
    }

    /// Adds a floor load area (no loads are generated yet).
    pub fn add_load_area(&mut self, joints: Vec<JointId>, distribution: Distribution, loads: Vec<LoadAreaLoad>) -> LoadAreaId {
        let name = self.load_areas.next_numeric_name();
        self.load_areas.insert(LoadArea::new(name, joints, distribution, loads))
    }

    /// Deletes floor load areas and the loads generated from them.
    pub fn delete_load_areas(&mut self, ids: &BTreeSet<LoadAreaId>) {
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.load_areas.remove(*id);
        }
        if self.free_loads.iter().any(|l| l.load_areas.iter().any(|a| ids.contains(a))) {
            // A free load that acted only on these load areas goes with them.
            let doomed: Vec<bool> =
                self.free_loads.iter().map(|l| !l.load_areas.is_empty() && l.load_areas.iter().all(|a| ids.contains(a)) && l.areas.is_empty()).collect();
            for l in self.free_loads.iter_mut() {
                l.load_areas.retain(|a| !ids.contains(a));
            }
            let mut k = 0;
            self.free_loads.retain(|_| {
                k += 1;
                !doomed[k - 1]
            });
        }
        if let Some(s) = &mut self.snow {
            s.retain_objects(|_| true, |a| !ids.contains(&a), |_| true);
        }
        if let Some(w) = &mut self.wind {
            w.retain_objects(|_| true, |a| !ids.contains(&a), |_| true);
        }
        self.prune_groups();
        let mine = |g: Option<GeneratedBy>| g.and_then(GeneratedBy::load_area).is_some_and(|a| ids.contains(&a));
        if self.frame_loads.iter().any(|l| mine(l.generated)) {
            self.frame_loads.retain(|l| !mine(l.generated));
        }
        if self.joint_loads.iter().any(|l| mine(l.generated)) {
            self.joint_loads.retain(|l| !mine(l.generated));
        }
    }

    pub fn add_area_load(&mut self, pattern: PatternId, area: AreaId, kind: crate::AreaLoadKind) {
        self.area_loads.push(AreaLoad::new(pattern, area, kind));
    }

    /// The meshing that applies to area `id`: its own setting, else the model default.
    /// Takes deleted areas out of the free loads' area lists; a free load
    /// whose listed areas are all gone is deleted (an empty list would load
    /// every area).
    fn forget_free_load_areas(&mut self, ids: &BTreeSet<AreaId>) {
        if !self.free_loads.iter().any(|l| l.areas.iter().any(|a| ids.contains(a))) {
            return;
        }
        // A load listing only these areas would load every area; one that
        // also lists floor load areas keeps acting on those.
        let doomed: Vec<bool> =
            self.free_loads.iter().map(|l| !l.areas.is_empty() && l.areas.iter().all(|a| ids.contains(a)) && l.load_areas.is_empty()).collect();
        for l in self.free_loads.iter_mut() {
            l.areas.retain(|a| !ids.contains(a));
        }
        let mut k = 0;
        self.free_loads.retain(|_| {
            k += 1;
            !doomed[k - 1]
        });
    }

    /// Free loads listing area `from` list `pieces` too (an area divided
    /// into pieces keeps its free loads).
    pub fn free_loads_follow(&mut self, from: AreaId, pieces: &[AreaId]) {
        for l in self.free_loads.iter_mut() {
            if l.areas.contains(&from) {
                for &p in pieces {
                    if !l.areas.contains(&p) {
                        l.areas.push(p);
                    }
                }
            }
        }
    }

    pub fn area_mesh(&self, id: AreaId) -> AreaMesh {
        self.areas[id].mesh.unwrap_or(self.options.area_mesh)
    }

    pub fn area_points(&self, id: AreaId) -> Vec<[f64; 3]> {
        self.areas[id].joints.iter().map(|&j| self.joints[j].position).collect()
    }

    /// The outline of area `id` with its curved edges divided into their
    /// segments: each point with the corner joint it is (`None` for a point
    /// on an arc). The corners alone for an area without curved edges.
    pub fn area_outline_points(&self, id: AreaId) -> Vec<([f64; 3], Option<JointId>)> {
        let a = &self.areas[id];
        let n = a.joints.len();
        let mut out = Vec::with_capacity(n);
        for k in 0..n {
            let (ja, jb) = (a.joints[k], a.joints[(k + 1) % n]);
            let (Some(pa), Some(pb)) = (self.joints.get(ja), self.joints.get(jb)) else { continue };
            out.push((pa.position, Some(ja)));
            if let Some(c) = a.curve(k) {
                if let Some(arc) = c.arc(pa.position, pb.position) {
                    let pts = arc.points(self.arc_divisions(id, c, &arc));
                    out.extend(pts[1..pts.len() - 1].iter().map(|&p| (p, None)));
                }
            }
        }
        out
    }

    /// Into how many chords the arc `arc` (with setting `c`) of an edge of
    /// area `id` is divided: its own segments, or more so that no chord is
    /// longer than the area's element size (the analysis mesh follows the
    /// arc; areas sharing the edge take the finest of their divisions).
    pub fn arc_divisions(&self, id: AreaId, c: &crate::model::curve::FrameCurve, arc: &crate::model::curve::Arc) -> usize {
        let mut count = c.segments.count_for(arc.angle);
        if let crate::model::MeshMethod::MaxSize { size } | crate::model::MeshMethod::Auto { size } = self.area_mesh(id).method {
            if size > 0.0 {
                count = count.max(((arc.length() / size) * (1.0 - 1e-9)).ceil() as usize);
            }
        }
        count.clamp(1, crate::model::curve::MAX_SEGMENTS)
    }

    /// The outline of area `id`: its corners, with the points of its arcs
    /// between them (see [`Model::area_outline_points`]).
    pub fn area_outline(&self, id: AreaId) -> Vec<[f64; 3]> {
        if !self.areas[id].is_curved() {
            return self.area_points(id);
        }
        self.area_outline_points(id).into_iter().map(|(p, _)| p).collect()
    }

    /// True when area `id` is drawn and picked by triangles of its outline:
    /// more than four corners, a curved edge, or an opening cutting it.
    pub fn area_is_polygon(&self, id: AreaId) -> bool {
        let Some(a) = self.areas.get(id) else { return false };
        a.joints.len() > 4 || a.is_curved() || (!self.openings.is_empty() && !self.area_openings(id).is_empty())
    }

    pub fn source_name(&self, src: ResultSource) -> &str {
        match src {
            ResultSource::Case(id) => self.cases.name_of(id),
            ResultSource::Combo(id) => self.combos.name_of(id),
        }
    }

    // ---- convenience for building models in code ---------------------------------

    pub fn add_pattern(&mut self, name: &str, kind: PatternType, self_weight: f64) -> PatternId {
        self.patterns.insert(LoadPattern::new(name, kind, self_weight))
    }

    /// Adds a pattern and a linear static case of the same name using it.
    pub fn add_pattern_with_case(&mut self, name: &str, kind: PatternType, self_weight: f64) -> (PatternId, CaseId) {
        let p = self.add_pattern(name, kind, self_weight);
        let c = self.cases.insert(LoadCase::new(name.to_string(), LoadCaseKind::LinearStatic {
                loads: vec![PatternFactor { pattern: p, factor: 1.0 }],
                use_pdelta: false,
            }));
        (p, c)
    }

    pub fn add_joint_load(&mut self, pattern: PatternId, joint: JointId, values: [f64; 6]) {
        self.joint_loads.push(JointLoad::new(pattern, joint, values));
    }

    pub fn add_frame_load(&mut self, pattern: PatternId, frame: FrameId, kind: FrameLoadKind) {
        self.frame_loads.push(FrameLoad::new(pattern, frame, kind));
    }

    pub fn add_combo(&mut self, name: &str, kind: ComboType, items: &[(ResultSource, f64)]) -> ComboId {
        self.combos.insert(Combination {
            name: name.to_string(),
            kind,
            items: items.iter().map(|&(source, factor)| ComboItem { source, factor }).collect(),
        })
    }

    // ---- validation ----------------------------------------------------------------

    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut err = |m: String| issues.push(Issue { severity: Severity::Error, message: m });
        for (_, m) in self.materials.iter() {
            if let Err(e) = m.validate() {
                err(e);
            }
        }
        for (_, s) in self.sections.iter() {
            if !self.materials.contains(s.material) {
                err(format!("section '{}' references a missing material", s.name));
            }
            if let Err(e) = s.validate() {
                err(format!("section '{}': {e}", s.name));
            }
        }
        for (_, l) in self.section_lists.iter() {
            if l.sections.iter().any(|&s| !self.sections.contains(s)) {
                err(format!("section list '{}' references a missing section", l.name));
            }
        }
        let tol = self.merge_tolerance();
        for (fid, f) in self.frames.iter() {
            let (Some(ji), Some(jj)) = (self.joints.get(f.joint_i), self.joints.get(f.joint_j)) else {
                err(format!("frame '{}' references a missing joint", f.name));
                continue;
            };
            if !self.sections.contains(f.section) {
                err(format!("frame '{}' references a missing section", f.name));
            }
            if let Some(Err(e)) = f.modifiers.as_ref().map(crate::properties::PropertyModifiers::validate) {
                err(format!("frame '{}': {e}", f.name));
            }
            let ins = &f.insertion;
            if ins.offset_i.iter().chain(&ins.offset_j).any(|v| !v.is_finite()) {
                err(format!("frame '{}': joint offsets must be finite", f.name));
            } else if ins.is_eccentric() && ins.transform_stiffness && self.sections.contains(f.section) {
                let line = self.frame_eccentricity(fid);
                if line.is_none_or(|e| {
                    distance(
                        [ji.position[0] + e.offset_i[0], ji.position[1] + e.offset_i[1], ji.position[2] + e.offset_i[2]],
                        [jj.position[0] + e.offset_j[0], jj.position[1] + e.offset_j[1], jj.position[2] + e.offset_j[2]],
                    ) <= tol
                }) {
                    err(format!("frame '{}': its joint offsets leave it without length", f.name));
                }
            }
            if f.auto_select.is_some_and(|l| !self.section_lists.contains(l)) {
                err(format!("frame '{}' references a missing section list", f.name));
            }
            if let Some(c) = &f.curve {
                if !c.rise.iter().all(|v| v.is_finite()) {
                    err(format!("frame '{}': its curve has no valid rise", f.name));
                } else if let Err(e) = c.segments.validate() {
                    err(format!("frame '{}': {e}", f.name));
                }
            }
            let len = distance(ji.position, jj.position);
            if len <= tol {
                err(format!("frame '{}' has zero length", f.name));
            } else if (f.offsets.i + f.offsets.j) * f.offsets.rigid_factor >= len * 0.999 {
                err(format!("frame '{}': end offsets exceed the member length", f.name));
            }
        }
        for (_, s) in self.shell_sections.iter() {
            if !self.materials.contains(s.material) {
                err(format!("shell section '{}' references a missing material", s.name));
            }
            if !(s.thickness > 0.0) {
                err(format!("shell section '{}': thickness must be positive", s.name));
            }
            if let Some(Err(e)) = s.ribs.as_ref().map(|r| r.validate(s.thickness)) {
                err(format!("shell section '{}': {e}", s.name));
            }
        }
        if let Some(p) = self.options.area_mesh.method.problem() {
            err(format!("default area mesh: {p}"));
        }
        for (_, a) in self.areas.iter() {
            let mesh = a.mesh.unwrap_or(self.options.area_mesh);
            if a.joints.len() < 3 || ((a.joints.len() > 4 || a.is_curved()) && mesh.method.is_none()) {
                err(if a.joints.len() < 3 {
                    format!("area '{}' must have at least 3 joints", a.name)
                } else if a.is_curved() {
                    format!("area '{}' has a curved edge: it must be meshed (Assign > Area mesh)", a.name)
                } else {
                    format!("area '{}' has {} joints: an area with more than 4 joints must be meshed (Assign > Area mesh)", a.name, a.joints.len())
                });
                continue;
            }
            if let Some(p) = a.mesh.and_then(|m| m.method.problem()) {
                err(format!("area '{}': {p}", a.name));
            }
            if a.joints.iter().any(|&j| !self.joints.contains(j)) {
                err(format!("area '{}' references a missing joint", a.name));
                continue;
            }
            if !self.shell_sections.contains(a.section) {
                err(format!("area '{}' references a missing shell section", a.name));
            }
            if let Some(Err(e)) = a.modifiers.as_ref().map(crate::properties::ShellModifiers::validate) {
                err(format!("area '{}': {e}", a.name));
            }
            let pts: Vec<[f64; 3]> = a.joints.iter().map(|&j| self.joints[j].position).collect();
            let distinct: BTreeSet<JointId> = a.joints.iter().copied().collect();
            if distinct.len() != a.joints.len() || polygon_area(&pts) <= tol * tol {
                err(format!("area '{}' is degenerate (repeated joints or zero area)", a.name));
            }
        }
        for l in &self.area_loads {
            if !self.areas.contains(l.area) || !self.patterns.contains(l.pattern) {
                err("an area load references a missing area or pattern".into());
            }
        }
        for (k, l) in self.free_loads.iter().enumerate() {
            if !self.patterns.contains(l.pattern) || l.areas.iter().any(|&a| !self.areas.contains(a)) {
                err(format!("free load {} references a missing area or pattern", k + 1));
            }
            if let Some(p) = l.problem() {
                err(format!("free load {}: {p}", k + 1));
            }
        }
        for (_, a) in self.load_areas.iter() {
            for p in a.problems(self) {
                err(p);
            }
        }
        if !self.openings.is_empty() {
            for p in self.opening_problems() {
                err(p);
            }
        }
        for (_, j) in self.joints.iter() {
            if j.diaphragm.is_some_and(|d| !self.diaphragms.contains(d)) {
                err(format!("joint '{}' references a missing diaphragm", j.name));
            }
            if j.constraints.iter().any(|&c| !self.constraints.contains(c)) {
                err(format!("joint '{}' references a missing joint constraint", j.name));
            }
        }
        for (_, c) in self.constraints.iter() {
            if let Some(p) = c.kind.problem() {
                err(format!("joint constraint '{}': {p}", c.name));
            }
        }
        for (_, f) in self.frames.iter() {
            if let Some(p) = f.line_spring.as_ref().and_then(LineSpring::problem) {
                err(format!("frame '{}': {p}", f.name));
            }
        }
        for (_, a) in self.areas.iter() {
            if let Some(p) = a.springs.as_ref().and_then(AreaSpring::problem) {
                err(format!("area '{}': {p}", a.name));
            }
        }
        for l in &self.joint_loads {
            if !self.joints.contains(l.joint) || !self.patterns.contains(l.pattern) {
                err("a joint load references a missing joint or pattern".into());
            }
        }
        for l in &self.frame_loads {
            if !self.frames.contains(l.frame) || !self.patterns.contains(l.pattern) {
                err("a frame load references a missing frame or pattern".into());
            }
        }
        for (_, f) in self.spectra.iter() {
            if let Err(e) = f.kind.validate() {
                err(format!("spectrum function '{}': {e}", f.name));
            }
        }
        for (_, f) in self.time_functions.iter() {
            if let Err(e) = f.kind.validate() {
                err(format!("time function '{}': {e}", f.name));
            }
        }
        for (_, p) in self.patterns.iter() {
            if let Some(n) = p.notional {
                match self.patterns.get(n.gravity) {
                    None => err(format!("notional pattern '{}' references a missing gravity pattern", p.name)),
                    Some(g) if g.notional.is_some() => {
                        err(format!("notional pattern '{}' is based on another notional pattern '{}'", p.name, g.name))
                    }
                    Some(_) if !n.ratio.is_finite() => err(format!("notional pattern '{}' has an invalid ratio", p.name)),
                    Some(_) => {}
                }
            }
        }
        for (_, c) in self.cases.iter() {
            match &c.kind {
                LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                    if loads.iter().any(|pf| !self.patterns.contains(pf.pattern)) {
                        err(format!("load case '{}' references a missing pattern", c.name));
                    }
                    if *use_pdelta && self.options.p_delta.is_none() {
                        err(format!("load case '{}' uses P-Delta stiffness but P-Delta is not defined", c.name));
                    }
                }
                LoadCaseKind::Modal { modes, use_pdelta, target } => {
                    if *modes == 0 {
                        err(format!("modal case '{}' requests zero modes", c.name));
                    }
                    if let Some(t) = target {
                        if !(t.ratio > 0.0 && t.ratio <= 1.0) {
                            err(format!("modal case '{}': the mass participation target must be between 0 and 100 %", c.name));
                        }
                        if !t.directions.iter().any(|d| *d) {
                            err(format!("modal case '{}': the mass participation target checks no direction", c.name));
                        }
                    }
                    if *use_pdelta && self.options.p_delta.is_none() {
                        err(format!("modal case '{}' uses P-Delta stiffness but P-Delta is not defined", c.name));
                    }
                }
                LoadCaseKind::ResponseSpectrum { modal_case, loads, damping, rules, .. } => {
                    if let Some(s) = &rules.scaling {
                        if !(s.ratio > 0.0 && s.ratio.is_finite()) {
                            err(format!("response spectrum case '{}': the share of the static base shear must be positive", c.name));
                        }
                        if s.base_shear.iter().flatten().any(|v| !(*v > 0.0 && v.is_finite())) {
                            err(format!("response spectrum case '{}': a given static base shear must be positive", c.name));
                        }
                    }
                    if !self.cases.get(*modal_case).is_some_and(|m| matches!(m.kind, LoadCaseKind::Modal { .. })) {
                        err(format!("response spectrum case '{}' must refer to a modal case", c.name));
                    }
                    if loads.is_empty() {
                        err(format!("response spectrum case '{}' has no spectrum loads", c.name));
                    }
                    for l in loads {
                        if !self.spectra.contains(l.function) {
                            err(format!("response spectrum case '{}' references a missing spectrum function", c.name));
                        }
                        if l.direction > 2 {
                            err(format!("response spectrum case '{}': direction must be X, Y or Z", c.name));
                        }
                    }
                    if !(*damping >= 0.0 && *damping < 1.0) {
                        err(format!("response spectrum case '{}': damping must be between 0 and 1", c.name));
                    }
                }
                LoadCaseKind::LinearTimeHistory { method, loads, steps, dt } => {
                    let name = &c.name;
                    if *steps == 0 || *steps > MAX_TIME_STEPS {
                        err(format!("time history case '{name}': the number of steps must be between 1 and {MAX_TIME_STEPS}"));
                    }
                    if !(*dt > 0.0) || !dt.is_finite() {
                        err(format!("time history case '{name}': the time step must be positive"));
                    }
                    if loads.is_empty() {
                        err(format!("time history case '{name}' has no loads"));
                    }
                    for l in loads {
                        if !self.time_functions.contains(l.function) {
                            err(format!("time history case '{name}' references a missing time function"));
                        }
                        match l.source {
                            TimeHistorySource::GroundAcceleration { direction } if direction > 2 => {
                                err(format!("time history case '{name}': direction must be X, Y or Z"));
                            }
                            TimeHistorySource::Pattern(p) if !self.patterns.contains(p) => {
                                err(format!("time history case '{name}' references a missing pattern"));
                            }
                            _ => {}
                        }
                        if !l.scale.is_finite() {
                            err(format!("time history case '{name}': scale factors must be finite"));
                        }
                    }
                    match *method {
                        TimeHistoryMethod::ModalSuperposition { modal_case, damping } => {
                            if !self.cases.get(modal_case).is_some_and(|m| matches!(m.kind, LoadCaseKind::Modal { .. })) {
                                err(format!("time history case '{name}' must refer to a modal case"));
                            }
                            if !(0.0..1.0).contains(&damping) {
                                err(format!("time history case '{name}': damping must be between 0 and 1"));
                            }
                        }
                        TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } => {
                            if !(damping.mass_coeff >= 0.0 && damping.stiffness_coeff >= 0.0) {
                                err(format!("time history case '{name}': Rayleigh coefficients must not be negative"));
                            }
                            if !(gamma >= 0.5) || !(beta > 0.0) {
                                err(format!("time history case '{name}': Newmark parameters need gamma >= 0.5 and beta > 0"));
                            }
                            if !(-1.0 / 3.0 - 1e-12..=0.0).contains(&alpha) {
                                err(format!("time history case '{name}': HHT alpha must be between -1/3 and 0"));
                            }
                        }
                    }
                }
            }
        }
        for (_, c) in self.combos.iter() {
            for it in &c.items {
                let ok = match it.source {
                    ResultSource::Case(id) => self.cases.get(id).is_some_and(|c| c.is_combinable()),
                    ResultSource::Combo(id) => self.combos.contains(id),
                };
                if !ok {
                    err(format!(
                        "combination '{}' references a missing or modal case/combination",
                        c.name
                    ));
                }
            }
        }
        if self.frames.is_empty() && self.areas.is_empty() {
            issues.push(Issue { severity: Severity::Warning, message: "the model has no frame or area elements".into() });
        }
        if !self.has_supports() {
            issues.push(Issue { severity: Severity::Warning, message: "no joint is restrained or supported by a spring".into() });
        }
        if !self.openings.is_empty() {
            issues.extend(self.opening_warnings().into_iter().map(|message| Issue { severity: Severity::Warning, message }));
        }
        // Loads in a user coordinate system that no longer exists.
        for (name, n) in self.missing_load_systems() {
            let loads = if n == 1 { "1 load is".to_string() } else { format!("{n} loads are") };
            issues.push(Issue { severity: Severity::Error, message: format!("{loads} entered in coordinate system '{name}', which does not exist") });
        }
        if let Err(e) = self.grid.check_system_names() {
            issues.push(Issue { severity: Severity::Warning, message: e });
        }
        if let Some(e) = self.grid.coordinate_systems.iter().find_map(|c| c.validate().err()) {
            issues.push(Issue { severity: Severity::Error, message: e });
        }
        issues
    }
}

/// Area of a planar (or nearly planar) polygon in 3D.
pub fn polygon_area(points: &[[f64; 3]]) -> f64 {
    let n = points.len();
    let mut s = [0.0; 3];
    for k in 0..n {
        let a = points[k];
        let b = points[(k + 1) % n];
        s[0] += a[1] * b[2] - a[2] * b[1];
        s[1] += a[2] * b[0] - a[0] * b[2];
        s[2] += a[0] * b[1] - a[1] * b[0];
    }
    0.5 * (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt()
}

pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod section_list_tests {
    use super::*;
    use crate::templates;

    #[test]
    fn deleting_sections_and_lists_cascades() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let col = m.sections.find("COL").unwrap();
        let beam = m.sections.find("BEAM").unwrap();
        let pipe = m.sections.find("PIPE").unwrap();
        let list = m.section_lists.insert(SectionList { name: "BEAMS".into(), sections: vec![beam, pipe, col] });
        let other = m.section_lists.insert(SectionList { name: "COLS".into(), sections: vec![col] });
        let f = m.frames.first_id().unwrap();
        m.frames[f].auto_select = Some(list);
        assert!(m.section_list_in_use(list) && !m.section_list_in_use(other));
        assert!(m.validate().iter().all(|i| i.severity != Severity::Error));

        m.delete_section(pipe);
        assert_eq!(m.section_lists[list].sections, vec![beam, col]);
        assert_eq!(m.section_lists[other].sections, vec![col]);

        m.delete_section_list(list);
        assert!(m.frames[f].auto_select.is_none());
        assert_eq!(m.section_lists.len(), 1);

        // Dangling references are reported.
        m.frames[f].auto_select = Some(list);
        m.section_lists[other].sections.push(pipe);
        let errors: Vec<String> = m.validate().into_iter().map(|i| i.message).collect();
        assert!(errors.iter().any(|e| e.contains("missing section list")), "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("section list 'COLS' references a missing section")), "{errors:?}");
    }
}
