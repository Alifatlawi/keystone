//! Rule-based selections ("object selections"): a saved rule picks objects by
//! their properties instead of listing them, so it follows the model as it
//! changes. The same rule serves as a selection, as a visibility ("show
//! only") and as a filter of tables.
//!
//! # The rule language
//!
//! A [`SelectionRule`] names the object kinds it looks at (joints, frames,
//! areas, floor load areas) and a list of conditions. Each condition after
//! the first is joined to the one before by **and** or **or**; *and* binds
//! tighter than *or*, so
//!
//! ```text
//! section = BEAM  and  length >= 6 m  or  label like "C*"
//! ```
//!
//! reads "(section = BEAM and length >= 6 m) or (label like C*)". A condition
//! can be negated ("not in group G1"). A rule without conditions takes every
//! object of its kinds ("select all of type").
//!
//! A condition that does not apply to an object kind (a section for a joint,
//! a support for a frame) is false for objects of that kind, negated or not:
//! "frames and joints where not section = BEAM" gives the frames with another
//! section, no joints.
//!
//! Conditions ([`Condition`]):
//! * properties: frame section, shell section, material (frames through
//!   their section, areas through their shell section);
//! * geometry: orientation (vertical, horizontal or inclined within
//!   [`ORIENTATION_TOLERANCE_DEG`]; frames by their axis, areas by their
//!   normal), length range (frames), elevation range and storey range (by
//!   the grid's Z levels), inside a 3D box (all points, or any point with
//!   "touching"), in a plane (all points within a tolerance);
//! * names: label patterns with `*` (any text) and `?` (one character),
//!   several separated by commas or spaces, case-insensitive;
//! * organisation: membership of a group (frames also through the group's
//!   member sets);
//! * loads: has a load in a pattern (or in any pattern);
//! * supports (joints): any, fixed, pinned, roller, spring, none;
//! * design (frames, when design results exist): status (passed,
//!   overstressed, not checked) and ratio range, from a [`RuleContext`] the
//!   caller fills (the session does, from its valid design runs).
//!
//! Lengths and coordinates are SI (metres), like the rest of the model.

use crate::groups::group::{ObjectRef, ObjectSet};
use crate::ids::*;
use crate::model::{Model, distance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Angle within which a frame counts as vertical or horizontal (and an area
/// as a floor or a wall), degrees.
pub const ORIENTATION_TOLERANCE_DEG: f64 = 1.0;

/// A kind of object a rule looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    Joint,
    Frame,
    Area,
    LoadArea,
}

impl ObjectKind {
    pub const ALL: [ObjectKind; 4] = [ObjectKind::Joint, ObjectKind::Frame, ObjectKind::Area, ObjectKind::LoadArea];

    /// Plural label: "Joints", "Frames", "Areas", "Floor load areas".
    pub fn label(self) -> &'static str {
        match self {
            ObjectKind::Joint => "Joints",
            ObjectKind::Frame => "Frames",
            ObjectKind::Area => "Areas",
            ObjectKind::LoadArea => "Floor load areas",
        }
    }
}

/// How a condition joins the conditions before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Join {
    #[default]
    And,
    Or,
}

impl Join {
    pub fn label(self) -> &'static str {
        match self {
            Join::And => "and",
            Join::Or => "or",
        }
    }
}

/// Orientation of a frame (its axis) or an area (its plane).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    /// Frames: columns. Areas: walls.
    Vertical,
    /// Frames: beams. Areas: floors.
    Horizontal,
    Inclined,
}

impl Orientation {
    pub const ALL: [Orientation; 3] = [Orientation::Vertical, Orientation::Horizontal, Orientation::Inclined];

    pub fn label(self) -> &'static str {
        match self {
            Orientation::Vertical => "vertical",
            Orientation::Horizontal => "horizontal",
            Orientation::Inclined => "inclined",
        }
    }

    /// Orientation of a line along `d` (`None` for zero length).
    pub fn of_line(d: [f64; 3]) -> Option<Self> {
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len <= 0.0 {
            return None;
        }
        Some(Self::classify(d[2].abs() / len))
    }

    /// Orientation of a plane with normal `n` (`None` for a degenerate polygon).
    pub fn of_plane(n: [f64; 3]) -> Option<Self> {
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len <= 0.0 {
            return None;
        }
        // A floor's normal is vertical: swap the roles.
        Some(match Self::classify(n[2].abs() / len) {
            Orientation::Vertical => Orientation::Horizontal,
            Orientation::Horizontal => Orientation::Vertical,
            o => o,
        })
    }

    /// From the sine of the angle to the horizontal.
    fn classify(rise: f64) -> Self {
        let tol = ORIENTATION_TOLERANCE_DEG.to_radians();
        if rise >= tol.cos() {
            Orientation::Vertical
        } else if rise <= tol.sin() {
            Orientation::Horizontal
        } else {
            Orientation::Inclined
        }
    }
}

/// Support condition of a joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportKind {
    /// Any restraint or spring.
    Any,
    /// All six degrees of freedom restrained.
    Fixed,
    /// The three translations restrained, no rotation.
    Pinned,
    /// One or two translations restrained, no rotation.
    Roller,
    /// A grounded spring in any direction.
    Spring,
    /// No restraint and no spring.
    None,
}

impl SupportKind {
    pub const ALL: [SupportKind; 6] =
        [SupportKind::Any, SupportKind::Fixed, SupportKind::Pinned, SupportKind::Roller, SupportKind::Spring, SupportKind::None];

    pub fn label(self) -> &'static str {
        match self {
            SupportKind::Any => "any support",
            SupportKind::Fixed => "fixed",
            SupportKind::Pinned => "pinned",
            SupportKind::Roller => "roller",
            SupportKind::Spring => "spring",
            SupportKind::None => "no support",
        }
    }

    fn matches(self, j: &crate::model::Joint) -> bool {
        let r = j.restraint;
        let translations = r[..3].iter().filter(|&&x| x).count();
        let rotations = r[3..].iter().filter(|&&x| x).count();
        match self {
            SupportKind::Any => j.is_supported(),
            SupportKind::Fixed => translations == 3 && rotations == 3,
            SupportKind::Pinned => translations == 3 && rotations == 0,
            SupportKind::Roller => (1..=2).contains(&translations) && rotations == 0,
            SupportKind::Spring => j.spring.iter().any(|&k| k > 0.0),
            SupportKind::None => !j.is_supported(),
        }
    }
}

/// Outcome of the design check of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignStatus {
    Passed,
    Overstressed,
    /// Designed by a run but outside the code's scope or without results.
    NotChecked,
}

impl DesignStatus {
    pub const ALL: [DesignStatus; 3] = [DesignStatus::Passed, DesignStatus::Overstressed, DesignStatus::NotChecked];

    pub fn label(self) -> &'static str {
        match self {
            DesignStatus::Passed => "passed",
            DesignStatus::Overstressed => "overstressed",
            DesignStatus::NotChecked => "not checked",
        }
    }
}

/// Design result of one frame, as rules see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignInfo {
    pub status: DesignStatus,
    /// Governing ratio (the one the members are coloured by), if any.
    pub ratio: Option<f64>,
}

/// Data from outside the model that conditions may use.
#[derive(Debug, Clone, Copy, Default)]
pub struct RuleContext<'a> {
    /// Design results per frame (`None` without valid design results: the
    /// design conditions then match nothing).
    pub design: Option<&'a BTreeMap<FrameId, DesignInfo>>,
}

/// A test on one object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Frames with this frame section.
    Section(SectionId),
    /// Areas with this shell section.
    ShellSection(ShellSectionId),
    /// Frames and areas whose (shell) section has this material.
    Material(MaterialId),
    /// Frames by their axis, areas and floor load areas by their plane.
    Orientation(Orientation),
    /// Frame length within [min, max] (m; open ends when `None`).
    Length { min: Option<f64>, max: Option<f64> },
    /// Every point's Z within [min, max] (m).
    Elevation { min: Option<f64>, max: Option<f64> },
    /// In storeys `from..=to` of the grid's Z levels: storey k is the floor at
    /// level z[k] with the columns and walls below it down to z[k-1]
    /// (storey 0 is the base level).
    Storeys { from: usize, to: usize },
    /// Inside the box [min, max] (m): every point, or any point with `touching`.
    InBox {
        min: [f64; 3],
        max: [f64; 3],
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        touching: bool,
    },
    /// Every point within `tolerance` (m, at least the model's merge
    /// tolerance) of the plane through `point` with normal `normal`.
    InPlane { point: [f64; 3], normal: [f64; 3], tolerance: f64 },
    /// Name matches one of the patterns (`*`, `?`; separated by commas or spaces).
    Label(String),
    /// Listed in the group (frames also through the group's member sets).
    InGroup(GroupId),
    /// Carries a load in the pattern (`None`: in any pattern).
    HasLoad(Option<PatternId>),
    /// Joints with this support condition.
    Support(SupportKind),
    /// Frames with this design outcome.
    DesignStatus(DesignStatus),
    /// Frames whose design ratio is within [min, max].
    DesignRatio { min: Option<f64>, max: Option<f64> },
}

/// The kinds of condition, in the order a rule editor offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConditionKind {
    Section,
    ShellSection,
    Material,
    Orientation,
    Length,
    Elevation,
    Storeys,
    InBox,
    InPlane,
    Label,
    InGroup,
    HasLoad,
    Support,
    DesignStatus,
    DesignRatio,
}

impl ConditionKind {
    pub const ALL: [ConditionKind; 15] = [
        ConditionKind::Section,
        ConditionKind::ShellSection,
        ConditionKind::Material,
        ConditionKind::Orientation,
        ConditionKind::Length,
        ConditionKind::Elevation,
        ConditionKind::Storeys,
        ConditionKind::InBox,
        ConditionKind::InPlane,
        ConditionKind::Label,
        ConditionKind::InGroup,
        ConditionKind::HasLoad,
        ConditionKind::Support,
        ConditionKind::DesignStatus,
        ConditionKind::DesignRatio,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ConditionKind::Section => "Frame section",
            ConditionKind::ShellSection => "Shell section",
            ConditionKind::Material => "Material",
            ConditionKind::Orientation => "Orientation",
            ConditionKind::Length => "Length",
            ConditionKind::Elevation => "Elevation (Z)",
            ConditionKind::Storeys => "Storeys",
            ConditionKind::InBox => "Inside box",
            ConditionKind::InPlane => "In plane",
            ConditionKind::Label => "Label",
            ConditionKind::InGroup => "Group",
            ConditionKind::HasLoad => "Has load",
            ConditionKind::Support => "Support",
            ConditionKind::DesignStatus => "Design status",
            ConditionKind::DesignRatio => "Design ratio",
        }
    }

    /// Object kinds the condition can be true for.
    pub fn applies_to(self, kind: ObjectKind) -> bool {
        use ObjectKind::*;
        match self {
            ConditionKind::Section | ConditionKind::Length | ConditionKind::DesignStatus | ConditionKind::DesignRatio => kind == Frame,
            ConditionKind::ShellSection => kind == Area,
            ConditionKind::Material => matches!(kind, Frame | Area),
            ConditionKind::Orientation => kind != Joint,
            ConditionKind::Support => kind == Joint,
            ConditionKind::Elevation
            | ConditionKind::Storeys
            | ConditionKind::InBox
            | ConditionKind::InPlane
            | ConditionKind::Label
            | ConditionKind::InGroup
            | ConditionKind::HasLoad => true,
        }
    }

    /// A condition of this kind with starting values taken from `model`.
    pub fn default_condition(self, model: &Model) -> Condition {
        let (lo, hi) = model.bounds();
        match self {
            ConditionKind::Section => Condition::Section(model.sections.first_id().unwrap_or(SectionId(0))),
            ConditionKind::ShellSection => Condition::ShellSection(model.shell_sections.first_id().unwrap_or(ShellSectionId(0))),
            ConditionKind::Material => Condition::Material(model.materials.first_id().unwrap_or(MaterialId(0))),
            ConditionKind::Orientation => Condition::Orientation(Orientation::Vertical),
            ConditionKind::Length => Condition::Length { min: Some(0.0), max: None },
            ConditionKind::Elevation => Condition::Elevation { min: Some(lo[2]), max: Some(hi[2]) },
            ConditionKind::Storeys => {
                let top = model.grid.z.len().saturating_sub(1);
                Condition::Storeys { from: top.min(1), to: top.min(1) }
            }
            ConditionKind::InBox => Condition::InBox { min: lo, max: hi, touching: false },
            ConditionKind::InPlane => Condition::InPlane { point: [0.0, 0.0, lo[2]], normal: [0.0, 0.0, 1.0], tolerance: 0.0 },
            ConditionKind::Label => Condition::Label("*".into()),
            ConditionKind::InGroup => Condition::InGroup(model.groups.first_id().unwrap_or(GroupId(0))),
            ConditionKind::HasLoad => Condition::HasLoad(None),
            ConditionKind::Support => Condition::Support(SupportKind::Any),
            ConditionKind::DesignStatus => Condition::DesignStatus(DesignStatus::Overstressed),
            ConditionKind::DesignRatio => Condition::DesignRatio { min: Some(0.9), max: None },
        }
    }
}

impl Condition {
    pub fn kind(&self) -> ConditionKind {
        match self {
            Condition::Section(_) => ConditionKind::Section,
            Condition::ShellSection(_) => ConditionKind::ShellSection,
            Condition::Material(_) => ConditionKind::Material,
            Condition::Orientation(_) => ConditionKind::Orientation,
            Condition::Length { .. } => ConditionKind::Length,
            Condition::Elevation { .. } => ConditionKind::Elevation,
            Condition::Storeys { .. } => ConditionKind::Storeys,
            Condition::InBox { .. } => ConditionKind::InBox,
            Condition::InPlane { .. } => ConditionKind::InPlane,
            Condition::Label(_) => ConditionKind::Label,
            Condition::InGroup(_) => ConditionKind::InGroup,
            Condition::HasLoad(_) => ConditionKind::HasLoad,
            Condition::Support(_) => ConditionKind::Support,
            Condition::DesignStatus(_) => ConditionKind::DesignStatus,
            Condition::DesignRatio { .. } => ConditionKind::DesignRatio,
        }
    }

    /// The condition as text, e.g. `section = BEAM`, `length 3 .. 6 m`
    /// (lengths in the model's display units).
    pub fn describe(&self, model: &Model) -> String {
        let u = model.display_units;
        let len = |v: f64| num(u.to_display(crate::Quantity::Length, v));
        let unit = u.length.label();
        let range = |min: &Option<f64>, max: &Option<f64>, f: &dyn Fn(f64) -> String, unit: &str| match (min, max) {
            (Some(a), Some(b)) => format!("{} .. {}{unit}", f(*a), f(*b)),
            (Some(a), None) => format!(">= {}{unit}", f(*a)),
            (None, Some(b)) => format!("<= {}{unit}", f(*b)),
            (None, None) => "any".into(),
        };
        let lu = format!(" {unit}");
        let point = |p: &[f64; 3]| format!("({}, {}, {})", len(p[0]), len(p[1]), len(p[2]));
        match self {
            Condition::Section(id) => format!("section = {}", model.sections.name_of(*id)),
            Condition::ShellSection(id) => format!("shell section = {}", model.shell_sections.name_of(*id)),
            Condition::Material(id) => format!("material = {}", model.materials.name_of(*id)),
            Condition::Orientation(o) => o.label().to_string(),
            Condition::Length { min, max } => format!("length {}", range(min, max, &len, &lu)),
            Condition::Elevation { min, max } => format!("Z {}", range(min, max, &len, &lu)),
            Condition::Storeys { from, to } if from == to => format!("storey {from}"),
            Condition::Storeys { from, to } => format!("storeys {from} .. {to}"),
            Condition::InBox { min, max, touching } => {
                format!("{} box {} .. {} {unit}", if *touching { "touching" } else { "inside" }, point(min), point(max))
            }
            Condition::InPlane { point: p, normal: n, .. } => {
                format!("in plane through {} {unit}, normal ({}, {}, {})", point(p), num(n[0]), num(n[1]), num(n[2]))
            }
            Condition::Label(p) => format!("label like \"{p}\""),
            Condition::InGroup(g) => format!("in group {}", model.groups.name_of(*g)),
            Condition::HasLoad(None) => "has a load".into(),
            Condition::HasLoad(Some(p)) => format!("has a load in {}", model.patterns.name_of(*p)),
            Condition::Support(s) => format!("support: {}", s.label()),
            Condition::DesignStatus(s) => format!("design {}", s.label()),
            Condition::DesignRatio { min, max } => format!("design ratio {}", range(min, max, &|v| num(v), "")),
        }
    }
}

/// A short number for descriptions (up to 6 significant digits, no trailing zeros).
fn num(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v.is_finite() { "0".into() } else { v.to_string() };
    }
    let decimals = (5 - v.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// A condition of a rule with its link to the conditions before it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleCondition {
    /// Ignored for the first condition.
    #[serde(default, skip_serializing_if = "is_and")]
    pub join: Join,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub negate: bool,
    pub test: Condition,
}

fn is_and(j: &Join) -> bool {
    *j == Join::And
}

impl RuleCondition {
    pub fn and(test: Condition) -> Self {
        Self { join: Join::And, negate: false, test }
    }

    pub fn or(test: Condition) -> Self {
        Self { join: Join::Or, negate: false, test }
    }

    pub fn negated(mut self) -> Self {
        self.negate = !self.negate;
        self
    }
}

/// A named rule that selects objects by their properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectionRule {
    pub name: String,
    /// Object kinds the rule looks at.
    pub kinds: Vec<ObjectKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<RuleCondition>,
}

impl Named for SelectionRule {
    fn name(&self) -> &str {
        &self.name
    }
}

impl SelectionRule {
    pub fn new(name: impl Into<String>, kinds: &[ObjectKind], conditions: Vec<RuleCondition>) -> Self {
        Self { name: name.into(), kinds: kinds.to_vec(), conditions }
    }

    /// Every object of `kinds` ("select all of type").
    pub fn all_of(kinds: &[ObjectKind]) -> Self {
        Self::new("", kinds, Vec::new())
    }

    /// Objects of `kinds` meeting the single condition `test`.
    pub fn one(kinds: &[ObjectKind], test: Condition) -> Self {
        Self::new("", kinds, vec![RuleCondition::and(test)])
    }

    pub fn looks_at(&self, kind: ObjectKind) -> bool {
        self.kinds.contains(&kind)
    }

    /// The rule as text: "Frames where section = BEAM and length >= 6 m or
    /// not label like "C*"".
    pub fn describe(&self, model: &Model) -> String {
        let kinds: Vec<&str> = ObjectKind::ALL.iter().filter(|k| self.looks_at(**k)).map(|k| k.label()).collect();
        let what = if kinds.is_empty() { "Nothing".to_string() } else { kinds.join(", ") };
        if self.conditions.is_empty() {
            return format!("All {}", what.to_lowercase());
        }
        let mut out = format!("{what} where");
        for (k, c) in self.conditions.iter().enumerate() {
            if k > 0 {
                out.push(' ');
                out.push_str(c.join.label());
            }
            out.push(' ');
            if c.negate {
                out.push_str("not ");
            }
            out.push_str(&c.test.describe(model));
        }
        out
    }

    /// The objects of the model that meet the rule now.
    pub fn evaluate(&self, model: &Model, ctx: &RuleContext) -> ObjectSet {
        let eval = Evaluator::new(model, ctx, &self.conditions);
        let mut out = ObjectSet::default();
        if self.looks_at(ObjectKind::Joint) {
            out.joints = model.joints.ids().filter(|&j| eval.matches(ObjectRef::Joint(j))).collect();
        }
        if self.looks_at(ObjectKind::Frame) {
            out.frames = model.frames.ids().filter(|&f| eval.matches(ObjectRef::Frame(f))).collect();
        }
        if self.looks_at(ObjectKind::Area) {
            out.areas = model.areas.ids().filter(|&a| eval.matches(ObjectRef::Area(a))).collect();
        }
        if self.looks_at(ObjectKind::LoadArea) {
            out.load_areas = model.load_areas.ids().filter(|&a| eval.matches(ObjectRef::LoadArea(a))).collect();
        }
        out
    }

    /// True when the rule refers only to objects and definitions that exist.
    pub fn missing_references(&self, model: &Model) -> Vec<String> {
        let mut out = Vec::new();
        for c in &self.conditions {
            let missing = match &c.test {
                Condition::Section(id) => !model.sections.contains(*id),
                Condition::ShellSection(id) => !model.shell_sections.contains(*id),
                Condition::Material(id) => !model.materials.contains(*id),
                Condition::InGroup(id) => !model.groups.contains(*id),
                Condition::HasLoad(Some(id)) => !model.patterns.contains(*id),
                _ => false,
            };
            if missing {
                out.push(format!("{} refers to a deleted item", c.test.kind().label()));
            }
        }
        out
    }
}

/// Matches `name` against a list of wildcard patterns (`*` any text, `?` one
/// character; separated by commas or white space; case-insensitive). An
/// empty list matches nothing.
pub fn label_matches(patterns: &str, name: &str) -> bool {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    patterns
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .any(|p| wildcard(&p.to_lowercase().chars().collect::<Vec<_>>(), &name))
}

/// Glob match with `*` and `?` (iterative, linear backtracking).
fn wildcard(p: &[char], s: &[char]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < s.len() {
        if i < p.len() && (p[i] == '?' || p[i] == s[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// Precomputed data for evaluating conditions over many objects.
struct Evaluator<'a> {
    model: &'a Model,
    ctx: &'a RuleContext<'a>,
    conditions: &'a [RuleCondition],
    tol: f64,
    /// (object, pattern) pairs that carry a load, when a load condition asks.
    loaded: HashSet<(ObjectRef, PatternId)>,
    /// Frames of each group asked for, with the frames of its member sets.
    group_frames: BTreeMap<GroupId, BTreeSet<FrameId>>,
}

impl<'a> Evaluator<'a> {
    fn new(model: &'a Model, ctx: &'a RuleContext<'a>, conditions: &'a [RuleCondition]) -> Self {
        let mut loaded = HashSet::new();
        if conditions.iter().any(|c| matches!(c.test, Condition::HasLoad(_))) {
            for l in model.joint_loads.iter() {
                loaded.insert((ObjectRef::Joint(l.joint), l.pattern));
            }
            for l in model.joint_displacements.iter() {
                loaded.insert((ObjectRef::Joint(l.joint), l.pattern));
            }
            for l in model.frame_loads.iter() {
                loaded.insert((ObjectRef::Frame(l.frame), l.pattern));
            }
            for l in model.area_loads.iter() {
                loaded.insert((ObjectRef::Area(l.area), l.pattern));
            }
            for (id, a) in model.load_areas.iter() {
                for l in &a.loads {
                    loaded.insert((ObjectRef::LoadArea(id), l.pattern));
                }
            }
        }
        let group_frames = conditions
            .iter()
            .filter_map(|c| match c.test {
                Condition::InGroup(g) => Some((g, model.group_frames(g))),
                _ => None,
            })
            .collect();
        Self { model, ctx, conditions, tol: model.merge_tolerance(), loaded, group_frames }
    }

    /// The conditions in disjunctive form: or-groups of and-ed conditions.
    fn matches(&self, o: ObjectRef) -> bool {
        if self.conditions.is_empty() {
            return true;
        }
        let mut current = true;
        for (k, c) in self.conditions.iter().enumerate() {
            if k > 0 && c.join == Join::Or {
                if current {
                    return true;
                }
                current = true;
            }
            if current {
                current = self.test(&c.test, o).is_some_and(|v| v != c.negate);
            }
        }
        current
    }

    fn points(&self, o: ObjectRef) -> Option<Vec<[f64; 3]>> {
        let m = self.model;
        let pos = |j: JointId| m.joints.get(j).map(|x| x.position);
        match o {
            ObjectRef::Joint(j) => Some(vec![pos(j)?]),
            ObjectRef::Frame(f) => {
                let f = m.frames.get(f)?;
                Some(vec![pos(f.joint_i)?, pos(f.joint_j)?])
            }
            ObjectRef::Area(a) => m.areas.get(a)?.joints.iter().map(|&j| pos(j)).collect(),
            ObjectRef::LoadArea(a) => m.load_areas.get(a)?.joints.iter().map(|&j| pos(j)).collect(),
            ObjectRef::MemberSet(_) => None,
            ObjectRef::Opening(o) => m.openings.get(o)?.joints.iter().map(|&j| pos(j)).collect(),
        }
    }

    fn name(&self, o: ObjectRef) -> Option<&str> {
        let m = self.model;
        Some(match o {
            ObjectRef::Joint(id) => &m.joints.get(id)?.name,
            ObjectRef::Frame(id) => &m.frames.get(id)?.name,
            ObjectRef::Area(id) => &m.areas.get(id)?.name,
            ObjectRef::LoadArea(id) => &m.load_areas.get(id)?.name,
            ObjectRef::MemberSet(id) => &m.member_sets.get(id)?.name,
            ObjectRef::Opening(id) => &m.openings.get(id)?.name,
        })
    }

    fn in_range(v: f64, min: Option<f64>, max: Option<f64>, tol: f64) -> bool {
        min.is_none_or(|a| v >= a - tol) && max.is_none_or(|b| v <= b + tol)
    }

    /// `None` when the condition does not apply to the object.
    fn test(&self, c: &Condition, o: ObjectRef) -> Option<bool> {
        let m = self.model;
        let tol = self.tol;
        let frame = |o: ObjectRef| match o {
            ObjectRef::Frame(f) => m.frames.get(f),
            _ => None,
        };
        Some(match c {
            Condition::Section(s) => frame(o)?.section == *s,
            Condition::ShellSection(s) => match o {
                ObjectRef::Area(a) => m.areas.get(a)?.section == *s,
                _ => return None,
            },
            Condition::Material(mat) => match o {
                ObjectRef::Frame(_) => m.sections.get(frame(o)?.section)?.material == *mat,
                ObjectRef::Area(a) => m.shell_sections.get(m.areas.get(a)?.section)?.material == *mat,
                _ => return None,
            },
            Condition::Orientation(want) => {
                let pts = self.points(o)?;
                let got = match o {
                    ObjectRef::Frame(_) => Orientation::of_line(sub(pts[1], pts[0]))?,
                    ObjectRef::Area(_) | ObjectRef::LoadArea(_) => Orientation::of_plane(normal(&pts))?,
                    _ => return None,
                };
                got == *want
            }
            Condition::Length { min, max } => {
                let pts = self.points(frame(o).map(|_| o)?)?;
                Self::in_range(distance(pts[0], pts[1]), *min, *max, tol)
            }
            Condition::Elevation { min, max } => self.points(o)?.iter().all(|p| Self::in_range(p[2], *min, *max, tol)),
            Condition::Storeys { from, to } => {
                let pts = self.points(o)?;
                let z = &m.grid.z;
                (*from..=(*to).min(z.len().saturating_sub(1))).any(|k| in_storey(z, k, &pts, matches!(o, ObjectRef::Joint(_)), tol))
            }
            Condition::InBox { min, max, touching } => {
                let inside = |p: &[f64; 3]| (0..3).all(|k| p[k] >= min[k].min(max[k]) - tol && p[k] <= max[k].max(min[k]) + tol);
                let pts = self.points(o)?;
                if *touching { pts.iter().any(inside) } else { pts.iter().all(inside) }
            }
            Condition::InPlane { point, normal: n, tolerance } => {
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if len <= 0.0 {
                    return Some(false);
                }
                let t = tolerance.max(tol);
                self.points(o)?.iter().all(|p| (dot(sub(*p, *point), *n) / len).abs() <= t)
            }
            Condition::Label(pattern) => label_matches(pattern, self.name(o)?),
            Condition::InGroup(g) => {
                let Some(group) = m.groups.get(*g) else { return Some(false) };
                match o {
                    ObjectRef::Frame(f) => self.group_frames.get(g).is_some_and(|s| s.contains(&f)),
                    _ => group.objects.contains(o),
                }
            }
            Condition::HasLoad(pattern) => match pattern {
                Some(p) => self.loaded.contains(&(o, *p)),
                None => m.patterns.ids().any(|p| self.loaded.contains(&(o, p))),
            },
            Condition::Support(kind) => match o {
                ObjectRef::Joint(j) => kind.matches(m.joints.get(j)?),
                _ => return None,
            },
            Condition::DesignStatus(s) => {
                frame(o)?;
                let ObjectRef::Frame(f) = o else { return None };
                self.ctx.design?.get(&f)?.status == *s
            }
            Condition::DesignRatio { min, max } => {
                frame(o)?;
                let ObjectRef::Frame(f) = o else { return None };
                let ratio = self.ctx.design?.get(&f)?.ratio?;
                Self::in_range(ratio, *min, *max, 0.0)
            }
        })
    }
}

/// Storey `k` of the grid levels `z`: the floor at z[k] with the objects
/// below it down to z[k-1] (storey 0: the base level). Joints belong to the
/// storey of their level.
fn in_storey(z: &[f64], k: usize, pts: &[[f64; 3]], joint: bool, tol: f64) -> bool {
    let Some(&top) = z.get(k) else { return false };
    let bottom = if k == 0 { top } else { z[k - 1] };
    let at_top = |p: &[f64; 3]| (p[2] - top).abs() <= tol;
    if joint {
        return pts.iter().all(at_top);
    }
    pts.iter().all(|p| p[2] >= bottom - tol && p[2] <= top + tol) && pts.iter().any(at_top)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Normal of a polygon (Newell's method; not normalised).
fn normal(pts: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for k in 0..pts.len() {
        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

#[cfg(test)]
mod tests;
