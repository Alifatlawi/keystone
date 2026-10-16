//! Model check: finds problems in a [`Model`] before analysis and describes each
//! one with the objects involved and, where it is safe, a one-click fix.
//!
//! Everything [`Model::validate`] reports is included. On top of that the check
//! looks at geometry (coincident joints, duplicate and overlapping members,
//! members crossing without a shared joint), connectivity (loose joints,
//! missing or unreachable supports), mesh quality of areas and the load
//! definitions. All spatial searches use hashing, so the cost grows roughly
//! linearly with the model size.

use crate::edit;
use crate::ids::*;
use crate::loads::{LoadCaseKind, TimeHistorySource};
use crate::model::{ConstraintKind, Model, distance};
use crate::Area;
use std::collections::{BTreeSet, HashMap, HashSet};

mod connectivity;
mod definitions;
mod geometry;
mod mesh_quality;

use connectivity::*;
use definitions::*;
use geometry::*;
use mesh_quality::*;

type V3 = [f64; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub const ALL: [Severity; 3] = [Self::Error, Self::Warning, Self::Info];

    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Info => "Info",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IssueKind {
    /// Reported by [`Model::validate`] (missing references, bad parameters, ...).
    Definition,
    CoincidentJoints,
    DuplicateFrames,
    DuplicateAreas,
    OverlappingFrames,
    CrossingFrames,
    UnconnectedJoints,
    NoSupports,
    UnsupportedPart,
    WarpedArea,
    ShortFrame,
    PoorAspectRatio,
    DistortedArea,
    UnusedPattern,
    EmptyCase,
    /// A member set whose frames do not form one continuous member.
    MemberSet,
    /// A joint constraint that ties nothing or leaves joints out.
    JointConstraint,
}

impl IssueKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Definition => "Definition",
            Self::CoincidentJoints => "Coincident joints",
            Self::DuplicateFrames => "Duplicate frames",
            Self::DuplicateAreas => "Duplicate areas",
            Self::OverlappingFrames => "Overlapping frames",
            Self::CrossingFrames => "Crossing frames",
            Self::UnconnectedJoints => "Unconnected joints",
            Self::NoSupports => "No supports",
            Self::UnsupportedPart => "Unsupported part",
            Self::WarpedArea => "Warped area",
            Self::ShortFrame => "Short frame",
            Self::PoorAspectRatio => "Aspect ratio",
            Self::DistortedArea => "Distorted area",
            Self::UnusedPattern => "Unused load pattern",
            Self::EmptyCase => "Empty load case",
            Self::MemberSet => "Member set",
            Self::JointConstraint => "Joint constraint",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectRef {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
}

/// A suggested repair that [`QuickFix::apply`] performs on the model.
#[derive(Debug, Clone, PartialEq)]
pub enum QuickFix {
    /// Merge joints closer than `tolerance` (see [`edit::merge_joints`]).
    MergeJoints { tolerance: f64 },
    DeleteJoints(Vec<JointId>),
    DeleteFrames(Vec<FrameId>),
    DeleteAreas(Vec<AreaId>),
    /// Split the frames where they cross each other or pass through joints.
    DivideFrames(Vec<FrameId>),
    /// Remove a member set (its frames are then designed one by one).
    DissolveMemberSet(MemberSetId),
}

impl QuickFix {
    pub fn label(&self) -> &'static str {
        match self {
            Self::MergeJoints { .. } => "Merge joints",
            Self::DeleteJoints(_) => "Delete joints",
            Self::DeleteFrames(_) => "Delete duplicates",
            Self::DeleteAreas(_) => "Delete duplicates",
            Self::DivideFrames(_) => "Divide at crossings",
            Self::DissolveMemberSet(_) => "Dissolve set",
        }
    }

    pub fn apply(&self, model: &mut Model) {
        match self {
            Self::MergeJoints { tolerance } => {
                edit::merge_joints(model, *tolerance);
            }
            Self::DeleteJoints(v) => model.delete_joints(&v.iter().copied().collect()),
            Self::DeleteFrames(v) => model.delete_frames(&v.iter().copied().collect()),
            Self::DeleteAreas(v) => model.delete_areas(&v.iter().copied().collect()),
            Self::DivideFrames(v) => {
                edit::divide_frames_at_intersections(model, &v.iter().copied().collect());
            }
            Self::DissolveMemberSet(id) => model.delete_member_set(*id),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelIssue {
    pub severity: Severity,
    pub kind: IssueKind,
    pub message: String,
    pub objects: Vec<ObjectRef>,
    pub fix: Option<QuickFix>,
}

impl IssueKind {
    /// The likely cause of an issue of this kind and what to do about it
    /// (roadmap U2), with the window that fixes it when there is one.
    pub fn advice(self) -> (Option<&'static str>, &'static str, Option<crate::message::Topic>) {
        use crate::message::Topic;
        match self {
            Self::Definition => (None, "Correct the named definition; the analysis cannot run while there are definition errors.", None),
            Self::CoincidentJoints => (
                Some("joints drawn twice, or members ending at copies of a joint instead of the joint itself"),
                "Merge the joints (Fix: Merge joints) so the members connect.",
                None,
            ),
            Self::DuplicateFrames => (
                Some("a frame drawn twice or replicated onto itself"),
                "Delete the duplicates (Fix); they double the stiffness, the self weight and the loads.",
                None,
            ),
            Self::DuplicateAreas => (
                Some("an area drawn twice or replicated onto itself"),
                "Delete the duplicates (Fix); they double the stiffness, the self weight and the loads.",
                None,
            ),
            Self::OverlappingFrames => (
                Some("frames along the same line that share part of their length"),
                "Divide or delete one of them so the overlapping part is modelled once.",
                None,
            ),
            Self::CrossingFrames => (
                Some("members that cross without a joint are not connected to each other"),
                "Divide them at the crossing (Fix) if they should be connected; leave them if they pass each other.",
                None,
            ),
            Self::UnconnectedJoints => (
                Some("joints left over after deleting members, or points drawn by mistake"),
                "Delete them (Fix: Delete joints) or connect them to the structure.",
                None,
            ),
            Self::NoSupports => (
                Some("no joint is restrained or supported by a spring"),
                "Assign supports (Assign › Joint restraints); without them the analysis finds a mechanism.",
                None,
            ),
            Self::UnsupportedPart => (
                Some("a part of the structure that is not connected to any support"),
                "Connect it to the rest of the structure or support it; otherwise the analysis finds a mechanism there.",
                None,
            ),
            Self::WarpedArea => (
                Some("the corners of the area do not lie in one plane"),
                "Move the corners into one plane, or divide or mesh the area (Assign › Area mesh…).",
                Some(Topic::AreaMesh),
            ),
            Self::ShortFrame => (
                Some("a drawing slip, or two joints that should be one"),
                "Merge its joints or delete it; very short members cause ill-conditioning.",
                None,
            ),
            Self::PoorAspectRatio => (
                Some("a long, narrow area"),
                "Divide it or mesh it (Assign › Area mesh…) into better-shaped elements.",
                Some(Topic::AreaMesh),
            ),
            Self::DistortedArea => (
                Some("very sharp or very obtuse corners"),
                "Move the corners or mesh the area (Assign › Area mesh…).",
                Some(Topic::AreaMesh),
            ),
            Self::UnusedPattern => (
                Some("the pattern is in no load case, so its loads are never analysed"),
                "Add it to a load case or delete it.",
                Some(Topic::LoadCases),
            ),
            Self::EmptyCase => (
                Some("the case has no load patterns or loads"),
                "Add load patterns to it or delete it.",
                Some(Topic::LoadCases),
            ),
            Self::MemberSet => (
                Some("the frames of the set do not form one straight, continuous member"),
                "Dissolve the set (Fix) or correct its frames.",
                Some(Topic::MemberSets),
            ),
            Self::JointConstraint => (
                Some("the constraint has fewer than two joints, or its joints have local axes or supports that leave them out"),
                "Assign the constraint to at least two joints, or delete it.",
                None,
            ),
        }
    }
}

impl ModelIssue {
    /// The issue as a message with its objects, likely cause and what to do.
    pub fn to_message(&self) -> crate::message::Message {
        let (cause, help, topic) = self.kind.advice();
        let mut m = crate::message::Message::new(self.severity, self.message.clone()).help(help).objects(self.objects.iter().copied());
        m.cause = cause.map(str::to_string);
        m.open = topic;
        m
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CheckOptions {
    /// Distance below which joints coincide; `None` uses [`Model::merge_tolerance`].
    pub tolerance: Option<f64>,
    /// Look for frames that cross or overlap without sharing a joint.
    pub crossings: bool,
    /// The crossing search is skipped for models with more frames than this.
    pub max_crossing_frames: usize,
    /// Frames shorter than this fraction of the model size are reported.
    pub short_frame_ratio: f64,
    /// Out-of-plane offset of a quad's corners relative to its diagonal.
    pub warp_ratio: f64,
    /// Longest over shortest side (quads) or the equilateral-normalised ratio (triangles).
    pub max_aspect: f64,
    /// Interior angle limits of quads in degrees.
    pub min_quad_angle: f64,
    pub max_quad_angle: f64,
    /// Smallest interior angle of a triangle in degrees.
    pub min_tri_angle: f64,
    /// At most this many issues of one kind are listed individually.
    pub max_per_kind: usize,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            tolerance: None,
            crossings: true,
            max_crossing_frames: 200_000,
            short_frame_ratio: 1e-3,
            warp_ratio: 0.02,
            max_aspect: 10.0,
            min_quad_angle: 20.0,
            max_quad_angle: 160.0,
            min_tri_angle: 15.0,
            max_per_kind: 200,
        }
    }
}

/// Counts of (errors, warnings, infos), for status messages.
pub fn summary(issues: &[ModelIssue]) -> (usize, usize, usize) {
    let n = |s| issues.iter().filter(|i| i.severity == s).count();
    (n(Severity::Error), n(Severity::Warning), n(Severity::Info))
}

/// Runs every check. Errors come first, then warnings, then information.
pub fn check(model: &Model, opts: &CheckOptions) -> Vec<ModelIssue> {
    let tol = opts.tolerance.unwrap_or_else(|| model.merge_tolerance());
    let mut out = Vec::new();
    wrap_validate(model, &mut out);
    coincident_joints(model, tol, &mut out);
    duplicate_frames(model, &mut out);
    duplicate_areas(model, &mut out);
    if opts.crossings && model.frames.len() <= opts.max_crossing_frames {
        frame_pairs(model, tol, &mut out);
    }
    connectivity(model, &mut out);
    short_frames(model, tol, opts, &mut out);
    area_quality(model, tol, opts, &mut out);
    load_definitions(model, &mut out);
    member_sets(model, &mut out);
    joint_constraints(model, &mut out);
    let mut out = cap_per_kind(out, opts.max_per_kind);
    out.sort_by_key(|i| i.severity);
    out
}

fn push(out: &mut Vec<ModelIssue>, severity: Severity, kind: IssueKind, message: String, objects: Vec<ObjectRef>, fix: Option<QuickFix>) {
    out.push(ModelIssue { severity, kind, message, objects, fix });
}

fn jname(m: &Model, id: JointId) -> &str {
    m.joints.name_of(id)
}

fn fname(m: &Model, id: FrameId) -> &str {
    m.frames.name_of(id)
}

fn aname(m: &Model, id: AreaId) -> &str {
    m.areas.name_of(id)
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Keeps `cap` issues of each kind and folds the rest into one summary issue.
fn cap_per_kind(issues: Vec<ModelIssue>, cap: usize) -> Vec<ModelIssue> {
    let mut count: HashMap<IssueKind, usize> = HashMap::new();
    let mut rest: HashMap<IssueKind, ModelIssue> = HashMap::new();
    let mut out = Vec::with_capacity(issues.len());
    for i in issues {
        let n = count.entry(i.kind).or_insert(0);
        *n += 1;
        if *n <= cap {
            out.push(i);
        } else {
            let r = rest.entry(i.kind).or_insert_with(|| ModelIssue {
                severity: i.severity,
                kind: i.kind,
                message: String::new(),
                objects: Vec::new(),
                fix: None,
            });
            r.objects.extend(i.objects);
            r.severity = r.severity.min(i.severity);
        }
    }
    for (kind, mut r) in rest {
        let more = count[&kind] - cap;
        r.message = format!("{more} more issues of type '{}' not listed individually", kind.label());
        out.push(r);
    }
    out
}

#[cfg(test)]
mod tests;
