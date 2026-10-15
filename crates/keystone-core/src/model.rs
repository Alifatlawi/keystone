//! The structural model: geometry, properties, loads and analysis settings.

use crate::ids::*;
use crate::loads::*;
use crate::material::Material;
use crate::pvec::PVec;
use crate::section::FrameSection;
use crate::shell::{Area, AreaLoad, Diaphragm, ShellSection};
use crate::spectrum::SpectrumFunction;
use crate::time_function::TimeFunction;
use crate::units::UnitSystem;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Upper limit on the number of steps of a time history case.
pub const MAX_TIME_STEPS: usize = 1_000_000;

pub const DOF_LABELS: [&str; 6] = ["UX", "UY", "UZ", "RX", "RY", "RZ"];

pub mod restraint {
    pub const FREE: [bool; 6] = [false; 6];
    pub const FIXED: [bool; 6] = [true; 6];
    pub const PINNED: [bool; 6] = [true, true, true, false, false, false];
    pub const ROLLER_Z: [bool; 6] = [false, false, true, false, false, false];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub position: [f64; 3],
    #[serde(default)]
    pub restraint: [bool; 6],
    /// Grounded spring stiffness per global DOF (N/m, N·m/rad).
    #[serde(default)]
    pub spring: [f64; 6],
    /// Additional lumped mass per global DOF (kg, kg·m²).
    #[serde(default)]
    pub mass: [f64; 6],
    /// Rigid floor diaphragm this joint belongs to.
    #[serde(default)]
    pub diaphragm: Option<DiaphragmId>,
}

impl Named for Joint {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Joint {
    pub fn new(name: impl Into<String>, position: [f64; 3]) -> Self {
        Self { name: name.into(), position, restraint: [false; 6], spring: [0.0; 6], mass: [0.0; 6], diaphragm: None }
    }

    pub fn is_supported(&self) -> bool {
        self.restraint.iter().any(|&r| r) || self.spring.iter().any(|&k| k > 0.0)
    }
}

/// End releases in local member axes: [P, V2, V3, T, M2, M3] at each end.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Releases {
    pub i: [bool; 6],
    pub j: [bool; 6],
}

impl Releases {
    pub const NONE: Self = Self { i: [false; 6], j: [false; 6] };
    /// Moment releases about both bending axes at both ends (a pin-ended member).
    pub const PINNED: Self = Self {
        i: [false, false, false, false, true, true],
        j: [false, false, false, false, true, true],
    };

    pub fn any(&self) -> bool {
        self.i.iter().chain(self.j.iter()).any(|&r| r)
    }
}

/// Rigid end zones measured along the member from each joint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndOffsets {
    pub i: f64,
    pub j: f64,
    /// Fraction (0..=1) of each offset that is treated as rigid.
    pub rigid_factor: f64,
}

impl Default for EndOffsets {
    fn default() -> Self {
        Self { i: 0.0, j: 0.0, rigid_factor: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub name: String,
    pub joint_i: JointId,
    pub joint_j: JointId,
    pub section: SectionId,
    /// Rotation of local axes 2 and 3 about local 1, degrees.
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub releases: Releases,
    #[serde(default)]
    pub offsets: EndOffsets,
    /// Auto-select section list: design optimisation picks this frame's
    /// section from the list (the current section stays the analysis section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_select: Option<SectionListId>,
}

impl Named for Frame {
    fn name(&self) -> &str {
        &self.name
    }
}

/// A named list of frame sections that design optimisation chooses from
/// (an "auto-select list"). Order is the user's; optimisation sorts by weight.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SectionList {
    pub name: String,
    pub sections: Vec<SectionId>,
}

impl Named for SectionList {
    fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GridSystem {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
}

impl GridSystem {
    pub fn uniform(nx: usize, dx: f64, ny: usize, dy: f64, nz: usize, dz: f64) -> Self {
        let line = |n: usize, d: f64| (0..=n).map(|k| k as f64 * d).collect();
        Self { x: line(nx, dx), y: line(ny, dy), z: line(nz, dz) }
    }

    /// Label of the x grid line `k` (A, B, ..., Z, AA, ...).
    pub fn x_label(k: usize) -> String {
        let mut n = k + 1;
        let mut s = Vec::new();
        while n > 0 {
            let r = (n - 1) % 26;
            s.push(b'A' + r as u8);
            n = (n - 1) / 26;
        }
        s.reverse();
        String::from_utf8(s).unwrap()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PDeltaOptions {
    pub loads: Vec<PatternFactor>,
    pub max_iterations: usize,
    /// Relative displacement change used as the convergence test.
    pub tolerance: f64,
    /// AISC 360-16 direct analysis method: reduced stiffness of the steel
    /// members in the P-Delta stiffness (static P-Delta cases only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_analysis: Option<DirectAnalysis>,
}

impl Default for PDeltaOptions {
    fn default() -> Self {
        Self { loads: Vec::new(), max_iterations: 20, tolerance: 1.0e-4, direct_analysis: None }
    }
}

/// How the flexural stiffness reduction τb of AISC 360-16 C2.3(b) is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TauB {
    /// τb from αPr/Pns of every steel member (C2-2a/b), iterated with the
    /// P-Delta axial forces.
    #[default]
    Iterate,
    /// τb = 1 for every member; the notional loads must then include the
    /// additional 0.001·α·Yi of C2.3(c) (the notional load generator uses a
    /// ratio of 0.003 instead of 0.002).
    One,
}

impl TauB {
    pub const ALL: [TauB; 2] = [Self::Iterate, Self::One];

    pub fn label(self) -> &'static str {
        match self {
            Self::Iterate => "τb from αPr/Pns (iterated)",
            Self::One => "τb = 1 with additional notional load 0.001·Yi",
        }
    }
}

/// Direct analysis method settings (AISC 360-16 Chapter C).
///
/// In the P-Delta stiffness used by static P-Delta cases, every frame whose
/// material is steel gets 0.8·EA and 0.8·τb·EI (C2.3); concrete and other
/// members keep their stiffness. Modal cases keep the unreduced stiffness.
/// With `asd` the P-Delta loads are taken as ASD-level loads: their axial
/// forces are multiplied by α = 1.6 for the geometric stiffness and for τb
/// (C2.1(4): second-order analysis under 1.6 × ASD loads, results / 1.6).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectAnalysis {
    pub tau_b: TauB,
    /// ASD basis (α = 1.6) instead of LRFD (α = 1.0).
    pub asd: bool,
}

impl DirectAnalysis {
    /// α of C2.2b and C2.3.
    pub fn alpha(&self) -> f64 {
        if self.asd { 1.6 } else { 1.0 }
    }

    /// Notional load ratio Ni/Yi: 0.002 (C2.2b), plus 0.001 when τb = 1 (C2.3(c)).
    pub fn notional_ratio(&self) -> f64 {
        match self.tau_b {
            TauB::Iterate => 0.002,
            TauB::One => 0.003,
        }
    }

    /// Flexural stiffness reduction factor τb for a member with required
    /// axial compression `pr` (≥ 0) and axial yield strength `pns` (C2-2a/b).
    pub fn tau_b_factor(&self, pr: f64, pns: f64) -> f64 {
        if self.tau_b == TauB::One || !(pns > 0.0) {
            return 1.0;
        }
        let r = self.alpha() * pr.max(0.0) / pns;
        if r <= 0.5 { 1.0 } else { (4.0 * r * (1.0 - r)).max(0.0) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MassSource {
    pub element_self_mass: bool,
    pub joint_mass: bool,
    /// Gravity-direction loads from these patterns are converted to mass.
    pub patterns: Vec<PatternFactor>,
}

impl Default for MassSource {
    fn default() -> Self {
        Self { element_self_mass: true, joint_mass: true, patterns: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisOptions {
    /// Global DOFs active in the analysis [UX, UY, UZ, RX, RY, RZ].
    pub active_dofs: [bool; 6],
    #[serde(default)]
    pub p_delta: Option<PDeltaOptions>,
    #[serde(default)]
    pub mass_source: MassSource,
    /// Minimum number of output stations per frame (including both ends).
    pub output_stations: usize,
    /// Split frame objects internally, at analysis time only, at joints that lie
    /// on them and are used by other elements, supports or loads (for example
    /// slab mesh joints along an edge beam), so the member is connected there.
    /// The model keeps one object per member and results are reported per object.
    #[serde(default = "default_true")]
    pub auto_mesh_frames: bool,
}

fn default_true() -> bool {
    true
}

impl AnalysisOptions {
    /// Direct analysis method settings, when P-Delta is defined and the method is on.
    pub fn direct_analysis(&self) -> Option<&DirectAnalysis> {
        self.p_delta.as_ref().and_then(|p| p.direct_analysis.as_ref())
    }
}

impl Default for AnalysisOptions {
    fn default() -> Self {
        Self {
            active_dofs: [true; 6],
            p_delta: None,
            mass_source: MassSource::default(),
            output_stations: 11,
            auto_mesh_frames: true,
        }
    }
}

impl AnalysisOptions {
    pub const SPACE_FRAME: [bool; 6] = [true; 6];
    pub const PLANE_FRAME_XZ: [bool; 6] = [true, false, true, false, true, false];
    pub const PLANE_GRID_XY: [bool; 6] = [false, false, true, true, true, false];
    pub const SPACE_TRUSS: [bool; 6] = [true, true, true, false, false, false];
}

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
    /// (see [`crate::member_set`]). Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Arena::is_empty")]
    pub member_sets: Arena<MemberSetId, crate::member_set::MemberSet>,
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
            cases: Arena::new(),
            combos: Arena::new(),
            options: AnalysisOptions::default(),
            parameters: std::collections::BTreeMap::new(),
            section_lists: Arena::new(),
            member_sets: Arena::new(),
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
        self.frames.insert(Frame {
            name,
            joint_i,
            joint_j,
            section,
            angle: 0.0,
            releases: Releases::NONE,
            offsets: EndOffsets::default(),
            auto_select: None,
        })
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

    pub fn frame_length(&self, id: FrameId) -> f64 {
        let f = &self.frames[id];
        distance(self.joints[f.joint_i].position, self.joints[f.joint_j].position)
    }

    pub fn frame_endpoints(&self, id: FrameId) -> ([f64; 3], [f64; 3]) {
        let f = &self.frames[id];
        (self.joints[f.joint_i].position, self.joints[f.joint_j].position)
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
        self.prune_member_sets(ids);
    }

    pub fn delete_areas(&mut self, ids: &BTreeSet<AreaId>) {
        for id in ids {
            self.areas.remove(*id);
        }
        self.area_loads.retain(|l| !ids.contains(&l.area));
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
        for id in ids {
            self.joints.remove(*id);
        }
        self.joint_loads.retain(|l| !ids.contains(&l.joint));
        self.joint_displacements.retain(|l| !ids.contains(&l.joint));
    }

    /// Removes joints that are not connected to any frame and carry no restraint or load.
    pub fn delete_orphan_joints(&mut self) {
        let used: BTreeSet<JointId> = self
            .frames
            .values()
            .flat_map(|f| [f.joint_i, f.joint_j])
            .chain(self.areas.values().flat_map(|a| a.joints.iter().copied()))
            .collect();
        let loaded: BTreeSet<JointId> = self.joint_loads.iter().map(|l| l.joint).collect();
        let orphans: BTreeSet<JointId> = self
            .joints
            .iter()
            .filter(|(id, j)| !used.contains(id) && !loaded.contains(id) && !j.is_supported())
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
    }

    pub fn delete_combo(&mut self, id: ComboId) {
        self.combos.remove(id);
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

    pub fn add_area(&mut self, joints: Vec<JointId>, section: ShellSectionId) -> AreaId {
        let name = self.areas.next_numeric_name();
        self.areas.insert(Area { name, joints, section })
    }

    pub fn add_area_load(&mut self, pattern: PatternId, area: AreaId, kind: crate::shell::AreaLoadKind) {
        self.area_loads.push(AreaLoad { pattern, area, kind });
    }

    pub fn area_points(&self, id: AreaId) -> Vec<[f64; 3]> {
        self.areas[id].joints.iter().map(|&j| self.joints[j].position).collect()
    }

    pub fn source_name(&self, src: ResultSource) -> &str {
        match src {
            ResultSource::Case(id) => self.cases.name_of(id),
            ResultSource::Combo(id) => self.combos.name_of(id),
        }
    }

    // ---- convenience for building models in code ---------------------------------

    pub fn add_pattern(&mut self, name: &str, kind: PatternType, self_weight: f64) -> PatternId {
        self.patterns.insert(LoadPattern { name: name.to_string(), kind, self_weight, notional: None })
    }

    /// Adds a pattern and a linear static case of the same name using it.
    pub fn add_pattern_with_case(&mut self, name: &str, kind: PatternType, self_weight: f64) -> (PatternId, CaseId) {
        let p = self.add_pattern(name, kind, self_weight);
        let c = self.cases.insert(LoadCase {
            name: name.to_string(),
            kind: LoadCaseKind::LinearStatic {
                loads: vec![PatternFactor { pattern: p, factor: 1.0 }],
                use_pdelta: false,
            },
        });
        (p, c)
    }

    pub fn add_joint_load(&mut self, pattern: PatternId, joint: JointId, values: [f64; 6]) {
        self.joint_loads.push(JointLoad { pattern, joint, values });
    }

    pub fn add_frame_load(&mut self, pattern: PatternId, frame: FrameId, kind: FrameLoadKind) {
        self.frame_loads.push(FrameLoad { pattern, frame, kind });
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
            if let Err(e) = s.shape.validate() {
                err(format!("section '{}': {e}", s.name));
            }
        }
        for (_, l) in self.section_lists.iter() {
            if l.sections.iter().any(|&s| !self.sections.contains(s)) {
                err(format!("section list '{}' references a missing section", l.name));
            }
        }
        let tol = self.merge_tolerance();
        for (_, f) in self.frames.iter() {
            let (Some(ji), Some(jj)) = (self.joints.get(f.joint_i), self.joints.get(f.joint_j)) else {
                err(format!("frame '{}' references a missing joint", f.name));
                continue;
            };
            if !self.sections.contains(f.section) {
                err(format!("frame '{}' references a missing section", f.name));
            }
            if f.auto_select.is_some_and(|l| !self.section_lists.contains(l)) {
                err(format!("frame '{}' references a missing section list", f.name));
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
        }
        for (_, a) in self.areas.iter() {
            if !(3..=4).contains(&a.joints.len()) {
                err(format!("area '{}' must have 3 or 4 joints", a.name));
                continue;
            }
            if a.joints.iter().any(|&j| !self.joints.contains(j)) {
                err(format!("area '{}' references a missing joint", a.name));
                continue;
            }
            if !self.shell_sections.contains(a.section) {
                err(format!("area '{}' references a missing shell section", a.name));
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
        for (_, j) in self.joints.iter() {
            if j.diaphragm.is_some_and(|d| !self.diaphragms.contains(d)) {
                err(format!("joint '{}' references a missing diaphragm", j.name));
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
                LoadCaseKind::Modal { modes, use_pdelta } => {
                    if *modes == 0 {
                        err(format!("modal case '{}' requests zero modes", c.name));
                    }
                    if *use_pdelta && self.options.p_delta.is_none() {
                        err(format!("modal case '{}' uses P-Delta stiffness but P-Delta is not defined", c.name));
                    }
                }
                LoadCaseKind::ResponseSpectrum { modal_case, loads, damping, .. } => {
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
        if !self.joints.values().any(Joint::is_supported) {
            issues.push(Issue { severity: Severity::Warning, message: "no joint is restrained or supported by a spring".into() });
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
