//! Analysis options: P-Delta, direct analysis method, mass source, active DOFs.

use crate::loads::*;
use crate::model::AreaMesh;
use serde::{Deserialize, Serialize};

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

/// Where the mass of modal and dynamic analysis comes from (SAP2000 "mass
/// source", RFEM "import masses from load cases").
///
/// Two bases are offered in the window:
/// * **from loads**: element self mass off; the gravity loads of the
///   patterns, including their self-weight multiplier, are converted to mass;
/// * **element self mass + loads**: element self mass on; only the applied
///   loads of the patterns are converted (`pattern_self_weight` off), so the
///   self weight cannot be counted twice.
///
/// Files written before the second basis existed keep their behaviour
/// (`pattern_self_weight` on): with element self mass on and a pattern that
/// carries self weight, the self weight counts twice, which the analysis
/// options window and the model review point out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MassSource {
    pub element_self_mass: bool,
    pub joint_mass: bool,
    /// Gravity-direction loads from these patterns are converted to mass
    /// (used when there is no `preset`).
    pub patterns: Vec<PatternFactor>,
    /// Convert the patterns' self-weight multiplier to mass as well. Left
    /// out of the file while on.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub pattern_self_weight: bool,
    /// Pattern factors by a standard, resolved at analysis time
    /// ([`MassPreset::pattern_factors`]); `None` takes `patterns` as entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<MassPreset>,
}

impl Default for MassSource {
    fn default() -> Self {
        Self { element_self_mass: true, joint_mass: true, patterns: Vec::new(), pattern_self_weight: true, preset: None }
    }
}

impl MassSource {
    /// The pattern factors the analysis converts to mass.
    pub fn pattern_factors(&self, model: &crate::Model) -> Vec<PatternFactor> {
        match &self.preset {
            Some(p) => p.pattern_factors(model),
            None => self.patterns.clone(),
        }
    }

    /// Patterns whose self weight is converted to mass while the element
    /// self mass is also included: the self weight is counted twice.
    pub fn self_weight_counted_twice(&self, model: &crate::Model) -> Vec<crate::PatternId> {
        if !self.element_self_mass || !self.pattern_self_weight {
            return Vec::new();
        }
        self.pattern_factors(model)
            .iter()
            .filter(|pf| pf.factor != 0.0 && model.patterns.get(pf.pattern).is_some_and(|p| p.self_weight != 0.0))
            .map(|pf| pf.pattern)
            .collect()
    }
}

fn is_true(v: &bool) -> bool {
    *v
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
    /// Equation solver for the stiffness system. Not written to files while it
    /// is `Auto`, so files saved with the default stay unchanged.
    #[serde(default, skip_serializing_if = "EquationSolver::is_auto")]
    pub equation_solver: EquationSolver,
    /// Analysis-time meshing of areas that have no setting of their own
    /// ([`crate::Area::mesh`]). Not written to files while it is "none", so
    /// files and results of models without meshing stay unchanged.
    #[serde(default, skip_serializing_if = "AreaMesh::is_none")]
    pub area_mesh: AreaMesh,
}

/// Which direct solver factorises the stiffness matrix (roadmap P2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EquationSolver {
    /// The skyline for small systems, the sparse solver above the size where
    /// it is faster (the analysis decides from the number of equations).
    #[default]
    Auto,
    /// Skyline (variable band) LDLᵀ with reverse Cuthill-McKee ordering: the
    /// reference solver; single-threaded, its memory grows with the profile.
    Skyline,
    /// Sparse supernodal LDLᵀ with an approximate minimum degree ordering;
    /// multithreaded.
    Sparse,
}

impl EquationSolver {
    pub const ALL: [EquationSolver; 3] = [Self::Auto, Self::Skyline, Self::Sparse];

    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::Skyline => "Skyline (reference)",
            Self::Sparse => "Sparse (multithreaded)",
        }
    }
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
            equation_solver: EquationSolver::Auto,
            area_mesh: AreaMesh::NONE,
        }
    }
}

impl AnalysisOptions {
    pub const SPACE_FRAME: [bool; 6] = [true; 6];
    pub const PLANE_FRAME_XZ: [bool; 6] = [true, false, true, false, true, false];
    pub const PLANE_GRID_XY: [bool; 6] = [false, false, true, true, true, false];
    pub const SPACE_TRUSS: [bool; 6] = [true, true, true, false, false, false];
}
