//! Model preparation, assembly, solution and result recovery.
//!
//! Every joint DOF maps to a linear combination of equations ([`DofMap`]): a
//! free DOF is one equation, a restrained or inactive DOF none, and a DOF tied
//! to a rigid diaphragm three (the diaphragm master's UX, UY and RZ).

use crate::combos::evaluate_combinations;
use crate::element::{DistLoad, ElemLoads, ElementProps, FrameElement, Mat12, PointLoad, Vec12, local_axes};
use crate::error::AnalysisError;
use crate::modal::subspace_iteration;
use crate::ordering::reverse_cuthill_mckee;
use crate::results::*;
use crate::shell::{ShellElement, ShellLoads, ShellProps};
use crate::skyline::{PivotProblem, Skyline};
use keystone_core::*;
use nalgebra::{DMatrix, DVector, Vector3};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

mod frame_mesh;
mod time_history;

use frame_mesh::{ObjectStations, Piece};

/// Smallest τb used in the analysis: a member whose αPr reaches Pns would
/// otherwise lose all flexural stiffness.
const TAU_B_MIN: f64 = 0.05;

/// Runs every load case and combination in the model.
pub fn analyze(model: &Model) -> Result<AnalysisResults, AnalysisError> {
    let start = Instant::now();
    let prepared = Prepared::new(model)?;
    let mut warnings = prepared.warnings.clone();
    let mut stats = AnalysisStats {
        joints: prepared.joint_ids.len(),
        frames: prepared.frame_ids.len(),
        frame_elements: prepared.elements.len(),
        areas: prepared.shells.len(),
        equations: prepared.neq,
        profile: 0,
        pdelta_iterations: None,
        elapsed_ms: 0.0,
    };

    let zero_axial = vec![0.0; prepared.elements.len()];
    // Response spectrum and time history cases are evaluated after the others.
    let solved = |c: &&LoadCase| !matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. });
    let needs_pdelta = model.cases.values().filter(solved).any(|c| c.uses_pdelta());
    let needs_base = model.cases.values().filter(solved).any(|c| !c.uses_pdelta());

    let base = if needs_base { Some(prepared.factorize(&zero_axial, None, &mut warnings, false)?) } else { None };
    if let Some(b) = &base {
        stats.profile = b.matrix.profile();
    }
    // With the direct analysis method the static P-Delta state carries the
    // reduced stiffness; modal cases keep the unreduced one (`pdelta_modal`).
    let (pdelta, pdelta_modal) = if needs_pdelta {
        let opts = model.options.p_delta.as_ref().ok_or_else(|| {
            AnalysisError::InvalidModel("a load case uses P-Delta stiffness but no P-Delta loads are defined".into())
        })?;
        let (axial, iterations, scales) = prepared.pdelta_axial_forces(opts, &mut warnings)?;
        stats.pdelta_iterations = Some(iterations);
        let modal_pdelta = model.cases.values().any(|c| matches!(c.kind, LoadCaseKind::Modal { use_pdelta: true, .. }));
        let unreduced = if scales.is_some() && modal_pdelta {
            Some(prepared.factorize(&axial, None, &mut warnings, true)?)
        } else {
            None
        };
        let f = prepared.factorize(&axial, scales, &mut warnings, true)?;
        stats.profile = stats.profile.max(f.matrix.profile());
        (Some(f), unreduced)
    } else {
        (None, None)
    };
    let pdelta_for_modal = pdelta_modal.as_ref().or(pdelta.as_ref());

    let mut cases = BTreeMap::new();
    for (id, case) in model.cases.iter() {
        let pick = |use_pdelta: bool| if use_pdelta { pdelta.as_ref().unwrap() } else { base.as_ref().unwrap() };
        let result = match &case.kind {
            LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                let state = pick(*use_pdelta);
                let case_loads = prepared.case_loads(loads, &mut warnings, &case.name);
                CaseResult::Static(prepared.solve_static(state, &case_loads))
            }
            LoadCaseKind::Modal { modes, use_pdelta } => {
                let state = if *use_pdelta { pdelta_for_modal.unwrap() } else { base.as_ref().unwrap() };
                CaseResult::Modal(prepared.modal(state, *modes, &mut warnings, &case.name)?)
            }
            LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. } => continue,
        };
        cases.insert(id, result);
    }

    // Response spectrum cases use the modal results computed above.
    for (id, case) in model.cases.iter() {
        if let LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping } = &case.kind {
            let Some(CaseResult::Modal(modal)) = cases.get(modal_case) else {
                return Err(AnalysisError::Spectrum(format!("case '{}': its modal case has no results", case.name)));
            };
            let r = crate::spectrum::response_spectrum(
                model,
                &case.name,
                modal,
                loads,
                *modal_combination,
                *directional_combination,
                *damping,
            )?;
            cases.insert(id, CaseResult::Spectrum(r));
        }
    }

    // Time history cases (modal superposition uses the modal results above).
    for (id, case) in model.cases.iter() {
        let LoadCaseKind::LinearTimeHistory { method, loads, steps, dt } = &case.kind else { continue };
        let r = match *method {
            TimeHistoryMethod::ModalSuperposition { modal_case, damping } => {
                let Some(CaseResult::Modal(modal)) = cases.get(&modal_case) else {
                    return Err(AnalysisError::TimeHistory(format!("case '{}': its modal case has no results", case.name)));
                };
                let modal_pdelta = model.cases.get(modal_case).is_some_and(|c| c.uses_pdelta());
                let state = if modal_pdelta { pdelta_for_modal } else { base.as_ref() };
                let axial = state.map_or(zero_axial.as_slice(), |s| s.axial.as_slice());
                prepared.time_history_modal(&case.name, modal, axial, loads, damping, *steps, *dt, &mut warnings)?
            }
            TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } => {
                let params = time_history::Newmark { gamma, beta, alpha, damping };
                prepared.time_history_direct(&case.name, loads, params, *steps, *dt, &mut warnings)?
            }
        };
        cases.insert(id, CaseResult::TimeHistory(r));
    }

    let combos = evaluate_combinations(model, &cases)?;
    stats.elapsed_ms = start.elapsed().as_secs_f64() * 1e3;
    warnings.dedup();
    Ok(AnalysisResults { cases, combos, warnings, stats })
}

/// Gravity load (positive downward) that `pattern` puts on every joint: its
/// joint loads plus the equivalent joint loads (fixed-end forces) of its frame
/// and area loads and self weight. These are the `Yi` from which notional
/// loads are computed (AISC 360-16 C2.2b). Joints without load are left out.
pub fn gravity_joint_loads(model: &Model, pattern: PatternId) -> Result<Vec<(JointId, f64)>, AnalysisError> {
    let prepared = Prepared::new(model)?;
    let mut scratch = Vec::new();
    let y = prepared.gravity_joint_loads(pattern, &mut scratch, "gravity");
    Ok(prepared.joint_ids.iter().copied().zip(y).filter(|(_, v)| *v != 0.0).collect())
}

/// Joint forces [Fx, Fy, Fz] of one pattern as the analysis applies them,
/// including the notional loads derived from a gravity pattern (joints with
/// joint loads only; member and area loads are not included).
pub fn pattern_joint_forces(model: &Model, pattern: PatternId) -> Result<Vec<(JointId, [f64; 3])>, AnalysisError> {
    let prepared = Prepared::new(model)?;
    let mut scratch = Vec::new();
    let loads = prepared.case_loads(&[PatternFactor { pattern, factor: 1.0 }], &mut scratch, "pattern");
    Ok(prepared
        .joint_ids
        .iter()
        .copied()
        .zip(loads.joint)
        .map(|(j, f)| (j, [f[0], f[1], f[2]]))
        .filter(|(_, f)| f.iter().any(|v| *v != 0.0))
        .collect())
}

/// A factorised stiffness state (unstressed or P-Delta).
struct StiffnessState {
    matrix: Skyline,
    diag: Vec<f64>,
    axial: Vec<f64>,
    /// Direct analysis method stiffness factors per element, [EA, EI].
    scales: Option<Vec<[f64; 2]>>,
}

struct CaseLoads {
    elements: Vec<ElemLoads>,
    shells: Vec<ShellLoads>,
    joint: Vec<[f64; 6]>,
    prescribed: Vec<[f64; 6]>,
}

/// A joint DOF as a combination of up to three equations.
#[derive(Debug, Clone, Copy, Default)]
struct DofMap {
    n: u8,
    eq: [usize; 3],
    c: [f64; 3],
}

impl DofMap {
    fn single(eq: usize) -> Self {
        Self { n: 1, eq: [eq, 0, 0], c: [1.0, 0.0, 0.0] }
    }

    fn terms(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        (0..self.n as usize).map(|k| (self.eq[k], self.c[k]))
    }

    fn value(&self, x: &[f64]) -> f64 {
        self.terms().map(|(p, c)| c * x[p]).sum()
    }
}

#[derive(Debug, Clone, Copy)]
enum Owner {
    Joint(usize, usize),
    /// Diaphragm master (index into `masters`) and its DOF (0 = UX, 1 = UY, 5 = RZ).
    Master(usize, usize),
}

struct Master {
    name: String,
    position: [f64; 3],
}

struct Prepared<'a> {
    model: &'a Model,
    joint_ids: Vec<JointId>,
    joint_index: HashMap<JointId, usize>,
    positions: Vec<[f64; 3]>,
    /// Frame objects of the model (results are reported per object).
    frame_ids: Vec<FrameId>,
    /// Analysis elements: every frame object is one or more of them (see
    /// [`frame_mesh`]).
    elements: Vec<FrameElement>,
    element_joints: Vec<[usize; 2]>,
    /// Object index → its pieces (analysis elements), ordered from joint i to joint j.
    frame_pieces: Vec<Vec<Piece>>,
    /// Object index (by id).
    frame_index: HashMap<FrameId, usize>,
    area_ids: Vec<AreaId>,
    shells: Vec<ShellElement>,
    shell_joints: Vec<Vec<usize>>,
    area_index: HashMap<AreaId, usize>,
    dof: Vec<[DofMap; 6]>,
    /// DOFs that report reactions.
    reaction_dof: Vec<[bool; 6]>,
    owners: Vec<Owner>,
    masters: Vec<Master>,
    first: Vec<usize>,
    neq: usize,
    /// Output stations per frame object.
    stations: Vec<ObjectStations>,
    /// Per analysis element: its frame object (index into `frame_ids`) and,
    /// for steel members, the axial yield strength Pns = Fy·Ag used for τb
    /// of the direct analysis method.
    element_frame: Vec<usize>,
    element_steel: Vec<Option<f64>>,
    warnings: Vec<String>,
}

/// Adds T_aᵀ k T_b over all DOF combinations into the upper triangle of `k`.
fn assemble(target: &mut Skyline, maps: &[DofMap], value: impl Fn(usize, usize) -> f64) {
    for (a, ma) in maps.iter().enumerate() {
        if ma.n == 0 {
            continue;
        }
        for (b, mb) in maps.iter().enumerate() {
            if mb.n == 0 {
                continue;
            }
            let v = value(a, b);
            if v == 0.0 {
                continue;
            }
            for (p, ca) in ma.terms() {
                for (q, cb) in mb.terms() {
                    if p <= q {
                        target.add(p, q, ca * cb * v);
                    }
                }
            }
        }
    }
}

impl<'a> Prepared<'a> {
    fn new(model: &'a Model) -> Result<Self, AnalysisError> {
        let errors: Vec<String> = model
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .map(|i| i.message)
            .collect();
        if !errors.is_empty() {
            return Err(AnalysisError::InvalidModel(errors.join("; ")));
        }

        let joint_ids: Vec<JointId> = model.joints.ids().collect();
        let joint_index: HashMap<JointId, usize> = joint_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        let positions: Vec<[f64; 3]> = joint_ids.iter().map(|&id| model.joints[id].position).collect();
        let mut warnings = Vec::new();

        let interior = if model.options.auto_mesh_frames { frame_mesh::interior_joints(model) } else { HashMap::new() };
        let mut frame_ids = Vec::new();
        let mut elements = Vec::new();
        let mut element_joints = Vec::new();
        let mut frame_pieces = Vec::new();
        let mut frame_lengths = Vec::new();
        let mut element_frame = Vec::new();
        let mut element_steel = Vec::new();
        for (fid, frame) in model.frames.iter() {
            let ji = joint_index[&frame.joint_i];
            let jj = joint_index[&frame.joint_j];
            let zero_length = || AnalysisError::InvalidModel(format!("frame '{}' has zero length", frame.name));
            local_axes(positions[ji], positions[jj], frame.angle).ok_or_else(zero_length)?;
            let section = &model.sections[frame.section];
            let material = &model.materials[section.material];
            let p = section.properties();
            let m = section.modifiers;
            let e = material.e;
            let g = material.shear_modulus();
            let area = p.area * m.area;
            let props = ElementProps {
                ea: e * area,
                gj: g * p.torsion * m.torsion,
                ei33: e * p.i33 * m.i33,
                ei22: e * p.i22 * m.i22,
                gas2: g * p.as2 * m.as2,
                gas3: g * p.as3 * m.as3,
                mass_per_length: material.unit_mass * p.area * m.mass,
                weight_per_length: material.unit_weight * p.area * m.weight,
                thermal_per_degree: e * area * material.alpha,
            };
            let rf = frame.offsets.rigid_factor.clamp(0.0, 1.0);
            // Nodes along the object: its ends and the interior joints that split it.
            let mut nodes = vec![(ji, 0.0)];
            if let Some(split) = interior.get(&fid) {
                nodes.extend(split.iter().map(|(j, t)| (joint_index[j], *t)));
            }
            nodes.push((jj, 1.0));
            let count = nodes.len() - 1;
            let mut pieces = Vec::with_capacity(count);
            for (k, w) in nodes.windows(2).enumerate() {
                let ((a, t0), (b, t1)) = (w[0], w[1]);
                let rot = local_axes(positions[a], positions[b], frame.angle).ok_or_else(zero_length)?;
                let length = distance(positions[a], positions[b]);
                // End releases and offsets of the object apply at its ends only.
                let mut releases = [false; 12];
                let mut rigid_i = 0.0;
                let mut rigid_j = 0.0;
                if k == 0 {
                    releases[..6].copy_from_slice(&frame.releases.i);
                    rigid_i = frame.offsets.i.max(0.0) * rf;
                }
                if k + 1 == count {
                    releases[6..].copy_from_slice(&frame.releases.j);
                    rigid_j = frame.offsets.j.max(0.0) * rf;
                }
                if count > 1 && rigid_i + rigid_j > 0.9 * length {
                    let scale = 0.9 * length / (rigid_i + rigid_j);
                    let at = &model.joints[joint_ids[if k == 0 { b } else { a }]].name;
                    warnings.push(format!(
                        "frame '{}': its end offset reaches past joint '{at}', where the frame is connected; \
                         the rigid zone is shortened to {:.3} m for the analysis",
                        frame.name,
                        (rigid_i + rigid_j) * scale
                    ));
                    rigid_i *= scale;
                    rigid_j *= scale;
                }
                pieces.push(Piece { element: elements.len(), t0, t1 });
                elements.push(FrameElement { length, rigid_i, rigid_j, rot, props, releases });
                element_frame.push(frame_ids.len());
                element_steel.push((material.kind == MaterialKind::Steel).then_some(material.fy.max(0.0) * p.area));
                element_joints.push([a, b]);
            }
            frame_ids.push(fid);
            frame_pieces.push(pieces);
            frame_lengths.push(distance(positions[ji], positions[jj]));
        }
        let frame_index: HashMap<FrameId, usize> = frame_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();

        let mut area_ids = Vec::new();
        let mut shells = Vec::new();
        let mut shell_joints = Vec::new();
        for (aid, area) in model.areas.iter() {
            let section = &model.shell_sections[area.section];
            let material = &model.materials[section.material];
            let joints: Vec<usize> = area.joints.iter().map(|j| joint_index[j]).collect();
            let points: Vec<[f64; 3]> = joints.iter().map(|&j| positions[j]).collect();
            let props = ShellProps {
                membrane: section.kind.membrane(),
                plate: section.kind.plate(),
                e: material.e,
                nu: material.nu,
                thickness: section.thickness,
                membrane_modifier: section.membrane_modifier,
                bending_modifier: section.bending_modifier,
                alpha: material.alpha,
                unit_mass: material.unit_mass,
                unit_weight: material.unit_weight,
            };
            let shell = ShellElement::new(&points, &props)
                .ok_or_else(|| AnalysisError::InvalidModel(format!("area '{}' is degenerate", area.name)))?;
            if shell.warping > 0.01 {
                warnings.push(format!(
                    "area '{}' is warped ({:.1}% of its size); results use its mean plane",
                    area.name,
                    100.0 * shell.warping
                ));
            }
            area_ids.push(aid);
            shells.push(shell);
            shell_joints.push(joints);
        }
        let area_index: HashMap<AreaId, usize> = area_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();

        let stations = Self::stations(model, &frame_ids, &frame_pieces, &frame_lengths, &elements);
        let mut prepared = Self {
            model,
            joint_ids,
            joint_index,
            positions,
            frame_ids,
            elements,
            element_joints,
            frame_pieces,
            frame_index,
            area_ids,
            shells,
            shell_joints,
            area_index,
            dof: Vec::new(),
            reaction_dof: Vec::new(),
            owners: Vec::new(),
            masters: Vec::new(),
            first: Vec::new(),
            neq: 0,
            stations,
            element_frame,
            element_steel,
            warnings,
        };
        prepared.number_equations();
        Ok(prepared)
    }

    /// Decides which DOFs are free, slaves DOFs to diaphragms, orders the
    /// equations (RCM) and builds the skyline profile.
    fn number_equations(&mut self) {
        let model = self.model;
        let nj = self.joint_ids.len();

        // Which DOFs carry stiffness? DOFs with none are dropped (e.g. rotations
        // at joints where every member is pinned).
        let mut diag = vec![[0.0f64; 6]; nj];
        let (mut tscale, mut rscale) = (0.0f64, 0.0f64);
        let mut note = |joints: &[usize], k: &dyn Fn(usize, usize) -> f64| {
            for (n, &j) in joints.iter().enumerate() {
                for d in 0..6 {
                    let v = k(6 * n + d, 6 * n + d);
                    diag[j][d] += v;
                    if d < 3 {
                        tscale = tscale.max(v.abs());
                    } else {
                        rscale = rscale.max(v.abs());
                    }
                }
            }
        };
        let frame_k: Vec<Mat12> = self.elements.par_iter().map(|e| e.global_stiffness(0.0)).collect();
        for (k, joints) in frame_k.iter().zip(&self.element_joints) {
            note(joints, &|a, b| k[(a, b)]);
        }
        let shell_k: Vec<DMatrix<f64>> = self.shells.par_iter().map(|s| s.global_stiffness()).collect();
        for (k, joints) in shell_k.iter().zip(&self.shell_joints) {
            note(joints, &|a, b| k[(a, b)]);
        }

        let active = model.options.active_dofs;
        let mut has_stiffness = vec![[false; 6]; nj];
        let mut reaction_dof = vec![[false; 6]; nj];
        for (j, &jid) in self.joint_ids.iter().enumerate() {
            let joint = &model.joints[jid];
            for d in 0..6 {
                let scale = if d < 3 { tscale } else { rscale };
                has_stiffness[j][d] = diag[j][d] > 1.0e-10 * scale || joint.spring[d] > 0.0;
                reaction_dof[j][d] = active[d] && (joint.restraint[d] || joint.spring[d] > 0.0);
            }
        }

        // Rigid diaphragms: UX, UY and RZ of member joints follow a master at the
        // centre of mass (so the transformed mass matrix stays diagonal).
        let mut slaved = vec![[false; 6]; nj];
        let mut members: BTreeMap<DiaphragmId, Vec<usize>> = BTreeMap::new();
        for (j, &jid) in self.joint_ids.iter().enumerate() {
            if let Some(d) = model.joints[jid].diaphragm {
                members.entry(d).or_default().push(j);
            }
        }
        let mut master_of: Vec<Option<usize>> = vec![None; nj];
        if !members.is_empty() {
            if !(active[0] && active[1] && active[5]) {
                self.warnings.push("diaphragms are ignored: UX, UY and RZ must all be active".into());
            } else {
                let joint_mass = self.joint_masses(&mut Vec::new());
                for (did, joints) in &members {
                    if joints.len() < 2 {
                        continue;
                    }
                    let total: f64 = joints.iter().map(|&j| joint_mass[j][0]).sum();
                    let weight = |j: usize| if total > 0.0 { joint_mass[j][0] } else { 1.0 };
                    let wsum: f64 = joints.iter().map(|&j| weight(j)).sum();
                    let mut c = [0.0; 3];
                    for &j in joints {
                        for k in 0..3 {
                            c[k] += weight(j) * self.positions[j][k] / wsum;
                        }
                    }
                    let index = self.masters.len();
                    self.masters.push(Master { name: model.diaphragms.name_of(*did).to_string(), position: c });
                    for &j in joints {
                        master_of[j] = Some(index);
                        for d in [0, 1, 5] {
                            if model.joints[self.joint_ids[j]].restraint[d] {
                                self.warnings.push(format!(
                                    "joint '{}' is restrained in {} and also in diaphragm '{}'; the restraint governs",
                                    model.joints[self.joint_ids[j]].name,
                                    DOF_LABELS[d],
                                    self.masters[index].name
                                ));
                            } else {
                                slaved[j][d] = true;
                            }
                        }
                    }
                }
            }
        }

        // Node ordering (RCM) over joints that have independent equations.
        let free = |j: usize, d: usize| {
            active[d] && !slaved[j][d] && !model.joints[self.joint_ids[j]].restraint[d] && has_stiffness[j][d]
        };
        let has_eq: Vec<bool> = (0..nj).map(|j| (0..6).any(|d| free(j, d))).collect();
        let mut adjacency = vec![Vec::new(); nj];
        let connect = |adjacency: &mut Vec<Vec<usize>>, joints: &[usize]| {
            for &a in joints {
                for &b in joints {
                    if a != b && has_eq[a] && has_eq[b] {
                        adjacency[a].push(b);
                    }
                }
            }
        };
        for joints in &self.element_joints {
            connect(&mut adjacency, joints);
        }
        for joints in &self.shell_joints {
            connect(&mut adjacency, joints);
        }
        let order = reverse_cuthill_mckee(&adjacency);
        let mut dof = vec![[DofMap::default(); 6]; nj];
        let mut owners = Vec::new();
        for &j in &order {
            for d in 0..6 {
                if free(j, d) {
                    dof[j][d] = DofMap::single(owners.len());
                    owners.push(Owner::Joint(j, d));
                }
            }
        }
        // Master equations go last: their columns are long, everything else stays banded.
        let mut master_eq = Vec::with_capacity(self.masters.len());
        for m in 0..self.masters.len() {
            let base = owners.len();
            for d in [0, 1, 5] {
                owners.push(Owner::Master(m, d));
            }
            master_eq.push([base, base + 1, base + 2]);
        }
        for j in 0..nj {
            let Some(m) = master_of[j] else { continue };
            let [ux, uy, rz] = master_eq[m];
            let [xm, ym, _] = self.masters[m].position;
            let [x, y, _] = self.positions[j];
            if slaved[j][0] {
                dof[j][0] = DofMap { n: 2, eq: [ux, rz, 0], c: [1.0, -(y - ym), 0.0] };
            }
            if slaved[j][1] {
                dof[j][1] = DofMap { n: 2, eq: [uy, rz, 0], c: [1.0, x - xm, 0.0] };
            }
            if slaved[j][5] {
                dof[j][5] = DofMap::single(rz);
            }
        }
        let neq = owners.len();

        let mut first: Vec<usize> = (0..neq).collect();
        let mut profile = |joints: &[usize]| {
            let eqs: Vec<usize> = joints.iter().flat_map(|&j| dof[j].iter().flat_map(|m| m.terms().map(|(p, _)| p))).collect();
            if let Some(&lo) = eqs.iter().min() {
                for &p in &eqs {
                    first[p] = first[p].min(lo);
                }
            }
        };
        for joints in &self.element_joints {
            profile(joints);
        }
        for joints in &self.shell_joints {
            profile(joints);
        }
        for j in 0..nj {
            profile(&[j]);
        }

        // Warn about loads that land on DOFs without stiffness.
        for l in &model.joint_loads {
            let j = self.joint_index[&l.joint];
            let jt = &model.joints[l.joint];
            for d in 0..6 {
                if l.values[d] != 0.0 && active[d] && !jt.restraint[d] && !slaved[j][d] && !has_stiffness[j][d] {
                    self.warnings.push(format!(
                        "load on joint '{}' {} is ignored: no element provides stiffness there",
                        jt.name, DOF_LABELS[d]
                    ));
                }
            }
        }

        self.dof = dof;
        self.reaction_dof = reaction_dof;
        self.owners = owners;
        self.first = first;
        self.neq = neq;
    }

    /// Output stations per frame object: evenly spaced, plus load discontinuities,
    /// rigid-zone ends and the joints where the object is split for analysis.
    fn stations(
        model: &Model,
        frame_ids: &[FrameId],
        frame_pieces: &[Vec<Piece>],
        frame_lengths: &[f64],
        elements: &[FrameElement],
    ) -> Vec<ObjectStations> {
        let n = model.options.output_stations.max(2);
        let mut extra: HashMap<FrameId, Vec<f64>> = HashMap::new();
        for l in &model.frame_loads {
            let rel: Vec<f64> = match l.kind {
                FrameLoadKind::Distributed { start, end, .. } => vec![start, end],
                FrameLoadKind::Point { at, .. } => vec![at],
                FrameLoadKind::Temperature { .. } => vec![],
            };
            extra.entry(l.frame).or_default().extend(rel);
        }
        frame_ids
            .iter()
            .enumerate()
            .map(|(o, fid)| {
                let l = frame_lengths[o];
                let pieces = &frame_pieces[o];
                let lengths: Vec<f64> = pieces.iter().map(|p| elements[p.element].length).collect();
                let (first, last) = (pieces[0], pieces[pieces.len() - 1]);
                let (lf, ll) = (lengths[0], lengths[pieces.len() - 1]);
                let rigid = [
                    frame_mesh::to_object(&first, lf, l, elements[first.element].rigid_i),
                    frame_mesh::to_object(&last, ll, l, ll - elements[last.element].rigid_j),
                ];
                let loads = extra.get(fid).map_or(&[][..], |v| v.as_slice());
                frame_mesh::object_stations(n, l, loads, &rigid, pieces, &lengths)
            })
            .collect()
    }

    fn maps(&self, joints: &[usize]) -> Vec<DofMap> {
        joints.iter().flat_map(|&j| self.dof[j]).collect()
    }

    fn describe_equation(&self, equation: usize) -> (String, &'static str) {
        match self.owners[equation] {
            Owner::Joint(j, d) => (self.model.joints[self.joint_ids[j]].name.clone(), DOF_LABELS[d]),
            Owner::Master(m, d) => (format!("diaphragm {} master", self.masters[m].name), DOF_LABELS[d]),
        }
    }

    /// Analysis element `e`, with the direct analysis method stiffness
    /// factors applied when `scales` is given.
    fn element(&self, e: usize, scales: Option<&[[f64; 2]]>) -> std::borrow::Cow<'_, FrameElement> {
        match scales.map(|s| s[e]) {
            Some([fa, fb]) if fa != 1.0 || fb != 1.0 => {
                let mut el = self.elements[e].clone();
                el.props.ea *= fa;
                el.props.ei33 *= fb;
                el.props.ei22 *= fb;
                std::borrow::Cow::Owned(el)
            }
            _ => std::borrow::Cow::Borrowed(&self.elements[e]),
        }
    }

    /// Assembled (unfactorised) stiffness matrix.
    fn assemble_stiffness(&self, axial: &[f64], scales: Option<&[[f64; 2]]>) -> Skyline {
        let frame_k: Vec<Mat12> =
            (0..self.elements.len()).into_par_iter().map(|e| self.element(e, scales).global_stiffness(axial[e])).collect();
        let shell_k: Vec<DMatrix<f64>> = self.shells.par_iter().map(|s| s.global_stiffness()).collect();
        let mut k = Skyline::new(self.first.clone());
        for (km, joints) in frame_k.iter().zip(&self.element_joints) {
            assemble(&mut k, &self.maps(joints), |a, b| km[(a, b)]);
        }
        for (km, joints) in shell_k.iter().zip(&self.shell_joints) {
            assemble(&mut k, &self.maps(joints), |a, b| km[(a, b)]);
        }
        for (j, &jid) in self.joint_ids.iter().enumerate() {
            let spring = self.model.joints[jid].spring;
            let maps = self.dof[j];
            assemble(&mut k, &maps, |a, b| if a == b { spring[a] } else { 0.0 });
        }
        k
    }

    fn factorize(
        &self,
        axial: &[f64],
        scales: Option<Vec<[f64; 2]>>,
        warnings: &mut Vec<String>,
        pdelta: bool,
    ) -> Result<StiffnessState, AnalysisError> {
        let mut k = self.assemble_stiffness(axial, scales.as_deref());
        let diag: Vec<f64> = (0..self.neq).map(|i| k.diag(i)).collect();
        self.factor_checked(&mut k, warnings, pdelta)?;
        Ok(StiffnessState { matrix: k, diag, axial: axial.to_vec(), scales })
    }

    /// Factorises `k` in place, reporting ill-conditioning and mechanisms by joint.
    fn factor_checked(&self, k: &mut Skyline, warnings: &mut Vec<String>, pdelta: bool) -> Result<(), AnalysisError> {
        match k.factor() {
            Ok(conditioning) => {
                for w in conditioning {
                    let (joint, dof) = self.describe_equation(w.equation);
                    warnings.push(format!(
                        "ill-conditioning at joint '{joint}' {dof}: {:.1} digits of precision lost",
                        w.digits_lost
                    ));
                }
            }
            Err(PivotProblem::NonPositive { equation, .. }) => {
                let (joint, dof) = self.describe_equation(equation);
                return Err(if pdelta {
                    AnalysisError::Buckled { joint, dof }
                } else {
                    AnalysisError::Unstable { joint, dof }
                });
            }
        }
        Ok(())
    }

    fn empty_loads(&self) -> CaseLoads {
        let nj = self.joint_ids.len();
        CaseLoads {
            elements: vec![ElemLoads::default(); self.elements.len()],
            shells: vec![ShellLoads::default(); self.shells.len()],
            joint: vec![[0.0; 6]; nj],
            prescribed: vec![[0.0; 6]; nj],
        }
    }

    /// Converts pattern loads into per-element local loads and joint load vectors.
    fn case_loads(&self, factors: &[PatternFactor], warnings: &mut Vec<String>, case: &str) -> CaseLoads {
        self.case_loads_with(factors, warnings, case, true)
    }

    /// Gravity load per joint (positive downward, −Z) of one pattern: its
    /// joint loads plus the equivalent joint loads of its frame and area loads
    /// and self weight (the fixed-end forces of each element, so the loads of
    /// a member are shared between its joints by statics). Imposed
    /// displacements are not loads and are left out.
    fn gravity_joint_loads(&self, pattern: PatternId, warnings: &mut Vec<String>, case: &str) -> Vec<f64> {
        let loads = self.case_loads_with(&[PatternFactor { pattern, factor: 1.0 }], warnings, case, false);
        let mut fz: Vec<f64> = loads.joint.iter().map(|l| l[2]).collect();
        for (e, el) in self.elements.iter().enumerate() {
            if loads.elements[e].is_empty() {
                continue;
            }
            let (_, f0) = el.local_matrices(0.0, &loads.elements[e]);
            let fg = -(el.transformation().transpose() * f0);
            for (n, &j) in self.element_joints[e].iter().enumerate() {
                fz[j] += fg[6 * n + 2];
            }
        }
        for (s, sh) in self.shells.iter().enumerate() {
            if loads.shells[s].is_empty() {
                continue;
            }
            let (_, f0) = sh.local_matrices(&loads.shells[s]);
            let fg = -(sh.transformation().transpose() * f0);
            for (n, &j) in self.shell_joints[s].iter().enumerate() {
                fz[j] += fg[6 * n + 2];
            }
        }
        fz.iter().map(|v| -v).collect()
    }

    fn case_loads_with(&self, factors: &[PatternFactor], warnings: &mut Vec<String>, case: &str, notional: bool) -> CaseLoads {
        let mut out = self.empty_loads();
        for pf in factors {
            let f = pf.factor;
            let Some(pattern) = self.model.patterns.get(pf.pattern) else { continue };
            if let Some(n) = pattern.notional.filter(|_| notional) {
                // AISC 360-16 C2.2b: Ni = ratio·Yi at every joint carrying gravity.
                let yi = self.gravity_joint_loads(n.gravity, warnings, case);
                for (j, y) in yi.iter().enumerate() {
                    out.joint[j][n.direction.index()] += n.ratio * y * f;
                }
            }
            if pattern.self_weight != 0.0 {
                for (e, el) in self.elements.iter().enumerate() {
                    let w = el.props.weight_per_length * pattern.self_weight * f;
                    push_dist(&mut out.elements[e], el, LoadDirection::Gravity, 0.0, el.length, w, w);
                }
                for (s, shell) in self.shells.iter().enumerate() {
                    out.shells[s].pressure[2] -= shell.weight_per_area * pattern.self_weight * f;
                }
            }
            for l in self.model.joint_loads.iter().filter(|l| l.pattern == pf.pattern) {
                let j = self.joint_index[&l.joint];
                for d in 0..6 {
                    out.joint[j][d] += l.values[d] * f;
                }
            }
            for l in self.model.joint_displacements.iter().filter(|l| l.pattern == pf.pattern) {
                let j = self.joint_index[&l.joint];
                let joint = &self.model.joints[l.joint];
                for d in 0..6 {
                    if l.values[d] == 0.0 {
                        continue;
                    }
                    if joint.restraint[d] {
                        out.prescribed[j][d] += l.values[d] * f;
                    } else {
                        warnings.push(format!(
                            "case '{case}': imposed displacement at joint '{}' {} ignored (DOF is not restrained)",
                            joint.name, DOF_LABELS[d]
                        ));
                    }
                }
            }
            for l in self.model.frame_loads.iter().filter(|l| l.pattern == pf.pattern) {
                // Loads are given on the object; map them onto its pieces exactly.
                let pieces = &self.frame_pieces[self.frame_index[&l.frame]];
                let lengths: Vec<f64> = pieces.iter().map(|p| self.elements[p.element].length).collect();
                match l.kind {
                    FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                        let (mut a, mut b) = (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
                        let (mut wa, mut wb) = (value_start * f, value_end * f);
                        if b < a {
                            std::mem::swap(&mut a, &mut b);
                            std::mem::swap(&mut wa, &mut wb);
                        }
                        for seg in frame_mesh::split_distributed(pieces, &lengths, a, b, wa, wb) {
                            let e = pieces[seg.piece].element;
                            push_dist(&mut out.elements[e], &self.elements[e], direction, seg.a, seg.b, seg.wa, seg.wb);
                        }
                    }
                    FrameLoadKind::Point { direction, at, value } => {
                        let (k, x) = frame_mesh::locate_point(pieces, &lengths, at.clamp(0.0, 1.0));
                        let e = pieces[k].element;
                        for (dir, c) in direction_components(direction, &self.elements[e].rot).into_iter().enumerate() {
                            if c != 0.0 {
                                out.elements[e].point.push(PointLoad { dir, x, p: c * value * f });
                            }
                        }
                    }
                    FrameLoadKind::Temperature { delta } => {
                        for p in pieces {
                            let el = &self.elements[p.element];
                            out.elements[p.element].thermal_force += el.props.thermal_per_degree * delta * f;
                        }
                    }
                }
            }
            for l in self.model.area_loads.iter().filter(|l| l.pattern == pf.pattern) {
                let s = self.area_index[&l.area];
                match l.kind {
                    AreaLoadKind::Uniform { direction, value } => {
                        let rot = &self.shells[s].rot;
                        let g = match direction {
                            LoadDirection::Local1 => rot.row(0).transpose(),
                            LoadDirection::Local2 => rot.row(1).transpose(),
                            LoadDirection::Local3 => rot.row(2).transpose(),
                            LoadDirection::GlobalX => Vector3::x(),
                            LoadDirection::GlobalY => Vector3::y(),
                            LoadDirection::GlobalZ => Vector3::z(),
                            LoadDirection::Gravity => -Vector3::z(),
                        };
                        for k in 0..3 {
                            out.shells[s].pressure[k] += g[k] * value * f;
                        }
                    }
                    AreaLoadKind::Temperature { delta } => out.shells[s].delta_t += delta * f,
                }
            }
        }
        out
    }

    /// Solves one static case and recovers all results.
    fn solve_static(&self, state: &StiffnessState, loads: &CaseLoads) -> StaticResult {
        let (displacements, end_forces, shell_forces) = self.solve_raw(state, loads);
        self.recover(&displacements, &end_forces, &shell_forces, loads)
    }

    fn joint_vector(&self, joints: &[usize], displacements: &[[f64; 6]]) -> DVector<f64> {
        DVector::from_iterator(6 * joints.len(), joints.iter().flat_map(|&j| displacements[j]))
    }

    /// Returns joint displacements (global), frame end forces and shell nodal forces (local).
    fn solve_raw(&self, state: &StiffnessState, loads: &CaseLoads) -> (Vec<[f64; 6]>, Vec<Vec12>, Vec<DVector<f64>>) {
        let frame_mats: Vec<(Mat12, Vec12)> = (0..self.elements.len())
            .into_par_iter()
            .map(|e| self.element(e, state.scales.as_deref()).local_matrices(state.axial[e], &loads.elements[e]))
            .collect();
        let shell_mats: Vec<(DMatrix<f64>, DVector<f64>)> =
            self.shells.par_iter().zip(&loads.shells).map(|(s, l)| s.local_matrices(l)).collect();

        let mut rhs = vec![0.0; self.neq];
        let scatter = |rhs: &mut Vec<f64>, maps: &[DofMap], f: &[f64]| {
            for (m, &v) in maps.iter().zip(f) {
                if v != 0.0 {
                    for (p, c) in m.terms() {
                        rhs[p] += c * v;
                    }
                }
            }
        };
        for (j, load) in loads.joint.iter().enumerate() {
            scatter(&mut rhs, &self.dof[j], load);
        }
        let has_prescribed = loads.prescribed.iter().any(|p| p.iter().any(|&v| v != 0.0));
        for (e, (k, f0)) in frame_mats.iter().enumerate() {
            let t = self.elements[e].transformation();
            let joints = &self.element_joints[e];
            let mut fg = -(t.transpose() * f0);
            if has_prescribed {
                let ug = Vec12::from_iterator(joints.iter().flat_map(|&j| loads.prescribed[j]));
                if ug.iter().any(|&v| v != 0.0) {
                    fg -= t.transpose() * k * t * ug;
                }
            }
            scatter(&mut rhs, &self.maps(joints), fg.as_slice());
        }
        for (s, (k, f0)) in shell_mats.iter().enumerate() {
            let t = self.shells[s].transformation();
            let joints = &self.shell_joints[s];
            let mut fg = -(t.transpose() * f0);
            if has_prescribed {
                let ug = self.joint_vector(joints, &loads.prescribed);
                if ug.iter().any(|&v| v != 0.0) {
                    fg -= t.transpose() * k * &t * ug;
                }
            }
            scatter(&mut rhs, &self.maps(joints), fg.as_slice());
        }
        state.matrix.solve(&mut rhs);

        let displacements: Vec<[f64; 6]> = (0..self.joint_ids.len())
            .map(|j| {
                let mut u = loads.prescribed[j];
                for d in 0..6 {
                    if self.dof[j][d].n > 0 {
                        u[d] = self.dof[j][d].value(&rhs);
                    }
                }
                u
            })
            .collect();
        let end_forces = frame_mats
            .par_iter()
            .enumerate()
            .map(|(e, (k, f0))| k * self.local_displacements(e, &displacements) + f0)
            .collect();
        let shell_forces = shell_mats
            .par_iter()
            .enumerate()
            .map(|(s, (k, f0))| k * self.shell_local_displacements(s, &displacements) + f0)
            .collect();
        (displacements, end_forces, shell_forces)
    }

    fn local_displacements(&self, e: usize, displacements: &[[f64; 6]]) -> Vec12 {
        let ug = Vec12::from_iterator(self.element_joints[e].iter().flat_map(|&j| displacements[j]));
        self.elements[e].transformation() * ug
    }

    fn shell_local_displacements(&self, s: usize, displacements: &[[f64; 6]]) -> DVector<f64> {
        self.shells[s].transformation() * self.joint_vector(&self.shell_joints[s], displacements)
    }

    fn recover(&self, displacements: &[[f64; 6]], end_forces: &[Vec12], shell_forces: &[DVector<f64>], loads: &CaseLoads) -> StaticResult {
        let mut result = self.recover_raw(displacements, end_forces, shell_forces, loads);
        result.clean_roundoff(1e-11);
        result
    }

    /// Like [`Self::recover`] without removing round-off. Every value is linear in
    /// (displacements, end forces, loads), which time history recovery relies on.
    fn recover_raw(&self, displacements: &[[f64; 6]], end_forces: &[Vec12], shell_forces: &[DVector<f64>], loads: &CaseLoads) -> StaticResult {
        let nj = self.joint_ids.len();
        // Reactions: forces the elements need from the joint, minus applied joint loads.
        let mut nodal = vec![[0.0; 6]; nj];
        for (e, f) in end_forces.iter().enumerate() {
            let fg = self.elements[e].transformation().transpose() * f;
            for (n, &j) in self.element_joints[e].iter().enumerate() {
                for d in 0..6 {
                    nodal[j][d] += fg[6 * n + d];
                }
            }
        }
        for (s, f) in shell_forces.iter().enumerate() {
            let fg = self.shells[s].transformation().transpose() * f;
            for (n, &j) in self.shell_joints[s].iter().enumerate() {
                for d in 0..6 {
                    nodal[j][d] += fg[6 * n + d];
                }
            }
        }
        let mut reactions = BTreeMap::new();
        let mut base = [0.0; 6];
        for j in 0..nj {
            if !self.reaction_dof[j].iter().any(|&r| r) {
                continue;
            }
            let mut r = [0.0; 6];
            for d in 0..6 {
                if self.reaction_dof[j][d] {
                    r[d] = nodal[j][d] - loads.joint[j][d];
                }
            }
            let p = Vector3::from(self.positions[j]);
            let force = Vector3::new(r[0], r[1], r[2]);
            let moment = Vector3::new(r[3], r[4], r[5]) + p.cross(&force);
            for d in 0..3 {
                base[d] += force[d];
                base[3 + d] += moment[d];
            }
            reactions.insert(self.joint_ids[j], r);
        }

        // One result per frame object, assembled from its pieces.
        let frames: BTreeMap<FrameId, FrameResult> = self
            .stations
            .par_iter()
            .enumerate()
            .map(|(o, st)| {
                let mut forces = Vec::with_capacity(st.xs.len());
                let mut deflections = Vec::with_capacity(st.xs.len());
                for (e, xs) in &st.runs {
                    let (e, el) = (*e, &self.elements[*e]);
                    let el_loads = &loads.elements[e];
                    forces.extend(xs.iter().map(|&x| el.section_forces(&end_forces[e], el_loads, x)));
                    let u_local = self.local_displacements(e, displacements);
                    deflections.extend(el.deflections(&end_forces[e], el_loads, &u_local, xs));
                }
                (self.frame_ids[o], FrameResult { stations: st.xs.clone(), forces, deflections })
            })
            .collect();
        let areas: BTreeMap<AreaId, AreaResult> = self
            .shells
            .par_iter()
            .enumerate()
            .map(|(s, shell)| {
                let u = self.shell_local_displacements(s, displacements);
                (self.area_ids[s], AreaResult { forces: shell.resultants(&u, &loads.shells[s]) })
            })
            .collect();

        StaticResult {
            displacements: self.joint_ids.iter().copied().zip(displacements.iter().copied()).collect(),
            reactions,
            frames,
            areas,
            base_reaction: base,
        }
    }

    /// Axial forces of the P-Delta loads, found by iteration, with the
    /// direct analysis method stiffness factors when the method is on.
    ///
    /// Direct analysis (AISC 360-16 C2.3): every steel element gets 0.8·EA and
    /// 0.8·τb·EI, with τb from αPr/Pns of the previous iteration (C2-2a/b) or
    /// τb = 1; the axial forces are multiplied by α (1.6 for ASD, C2.1(4)).
    #[allow(clippy::type_complexity)]
    fn pdelta_axial_forces(
        &self,
        opts: &PDeltaOptions,
        warnings: &mut Vec<String>,
    ) -> Result<(Vec<f64>, usize, Option<Vec<[f64; 2]>>), AnalysisError> {
        let loads = self.case_loads(&opts.loads, warnings, "P-Delta");
        if !self.shells.is_empty() {
            warnings.push("P-Delta: geometric stiffness is included for frames only, not for shells".into());
        }
        let dam = opts.direct_analysis;
        let alpha = dam.map_or(1.0, |d| d.alpha());
        let scales_for = |axial: &[f64]| -> Option<Vec<[f64; 2]>> {
            let d = dam?;
            Some(
                self.element_steel
                    .iter()
                    .zip(axial)
                    .map(|(steel, &p)| match steel {
                        // `p` already includes α; τb takes Pr without it.
                        Some(pns) => [0.8, 0.8 * d.tau_b_factor(-p / alpha, *pns).max(TAU_B_MIN)],
                        None => [1.0, 1.0],
                    })
                    .collect(),
            )
        };
        let mut axial = vec![0.0; self.elements.len()];
        let mut previous: Option<Vec<f64>> = None;
        let max_iterations = opts.max_iterations.max(2);
        for iteration in 1..=max_iterations {
            let mut scratch = Vec::new();
            let state = self.factorize(&axial, scales_for(&axial), &mut scratch, iteration > 1)?;
            let (disp, forces, _) = self.solve_raw(&state, &loads);
            let u: Vec<f64> = disp.iter().flatten().copied().collect();
            let new_axial: Vec<f64> = forces.iter().map(|f| alpha * 0.5 * (f[6] - f[0])).collect();
            if let Some(prev) = &previous {
                let norm = u.iter().map(|v| v * v).sum::<f64>().sqrt();
                let change = u.iter().zip(prev).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
                if change <= opts.tolerance * norm || norm == 0.0 {
                    let scales = scales_for(&new_axial);
                    if let Some(d) = dam {
                        self.direct_analysis_warnings(d, &new_axial, alpha, warnings);
                    }
                    return Ok((new_axial, iteration, scales));
                }
            }
            previous = Some(u);
            axial = new_axial;
        }
        Err(AnalysisError::PDeltaNotConverged(max_iterations))
    }

    /// Reports steel members whose αPr reaches Pns (τb would vanish) and steel
    /// without a yield stress (τb cannot be evaluated).
    fn direct_analysis_warnings(&self, d: DirectAnalysis, axial: &[f64], alpha: f64, warnings: &mut Vec<String>) {
        if d.tau_b != TauB::Iterate {
            return;
        }
        let mut over = Vec::new();
        let mut no_fy = Vec::new();
        for (e, steel) in self.element_steel.iter().enumerate() {
            let Some(pns) = *steel else { continue };
            let name = &self.model.frames[self.frame_ids[self.element_frame[e]]].name;
            if !(pns > 0.0) {
                no_fy.push(name.clone());
            } else if d.tau_b_factor(-axial[e] / alpha, pns) < TAU_B_MIN {
                over.push(name.clone());
            }
        }
        over.dedup();
        no_fy.dedup();
        if !over.is_empty() {
            warnings.push(format!(
                "direct analysis: αPr reaches the axial yield strength Pns in frame(s) {}; τb is limited to {TAU_B_MIN}",
                over.join(", ")
            ));
        }
        if !no_fy.is_empty() {
            warnings.push(format!(
                "direct analysis: steel frame(s) {} have no yield stress Fy; τb = 1 is used",
                no_fy.join(", ")
            ));
        }
    }

    /// Lumped mass per joint DOF (global axes).
    fn joint_masses(&self, warnings: &mut Vec<String>) -> Vec<[f64; 6]> {
        let src = &self.model.options.mass_source;
        let nj = self.joint_ids.len();
        let mut joint_mass = vec![[0.0; 6]; nj];
        if src.element_self_mass {
            for (e, el) in self.elements.iter().enumerate() {
                let half = 0.5 * el.props.mass_per_length * el.length;
                for &j in &self.element_joints[e] {
                    for d in 0..3 {
                        joint_mass[j][d] += half;
                    }
                }
            }
            for (s, shell) in self.shells.iter().enumerate() {
                let share = shell.mass_per_area * shell.area / shell.nodes as f64;
                for &j in &self.shell_joints[s] {
                    for d in 0..3 {
                        joint_mass[j][d] += share;
                    }
                }
            }
        }
        if src.joint_mass {
            for (j, &jid) in self.joint_ids.iter().enumerate() {
                for d in 0..6 {
                    joint_mass[j][d] += self.model.joints[jid].mass[d];
                }
            }
        }
        if !src.patterns.is_empty() {
            // Gravity loads → equivalent joint loads → mass = downward force / g.
            let loads = self.case_loads(&src.patterns, warnings, "mass source");
            let mut fz = vec![0.0; nj];
            for (j, l) in loads.joint.iter().enumerate() {
                fz[j] += l[2];
            }
            for (e, el) in self.elements.iter().enumerate() {
                if loads.elements[e].is_empty() {
                    continue;
                }
                let (_, f0) = el.local_matrices(0.0, &loads.elements[e]);
                let fg = -(el.transformation().transpose() * f0);
                for (n, &j) in self.element_joints[e].iter().enumerate() {
                    fz[j] += fg[6 * n + 2];
                }
            }
            for (s, shell) in self.shells.iter().enumerate() {
                if loads.shells[s].is_empty() {
                    continue;
                }
                let (_, f0) = shell.local_matrices(&loads.shells[s]);
                let fg = -(shell.transformation().transpose() * f0);
                for (n, &j) in self.shell_joints[s].iter().enumerate() {
                    fz[j] += fg[6 * n + 2];
                }
            }
            for j in 0..nj {
                if fz[j] < 0.0 {
                    for d in 0..3 {
                        joint_mass[j][d] += -fz[j] / GRAVITY;
                    }
                }
            }
        }
        joint_mass
    }

    /// Lumped mass per equation. Diaphragm masters sit at the centre of mass, so
    /// the transformed mass matrix is diagonal.
    fn mass_vector(&self, warnings: &mut Vec<String>) -> Vec<f64> {
        let joint_mass = self.joint_masses(warnings);
        let mut m = vec![0.0; self.neq];
        for (j, masses) in joint_mass.iter().enumerate() {
            for d in 0..6 {
                for (p, c) in self.dof[j][d].terms() {
                    m[p] += c * c * masses[d];
                }
            }
        }
        m
    }

    fn modal(&self, state: &StiffnessState, modes: usize, warnings: &mut Vec<String>, case: &str) -> Result<ModalResult, AnalysisError> {
        let mass = self.mass_vector(warnings);
        if mass.iter().all(|&m| m == 0.0) {
            warnings.push(format!("modal case '{case}': the model has no mass; no modes computed"));
        }
        let sol = subspace_iteration(&state.matrix, &state.diag, &mass, modes)
            .map_err(|e| AnalysisError::Modal(format!("case '{case}': {e}")))?;
        if sol.eigenvalues.len() < modes {
            warnings.push(format!(
                "modal case '{case}': only {} modes exist (number of mass DOFs)",
                sol.eigenvalues.len()
            ));
        }

        let influence = self.influence();
        let mut total_mass = [0.0; 6];
        for d in 0..6 {
            total_mass[d] = influence[d].iter().zip(&mass).map(|(r, m)| r * r * m).sum();
        }

        let empty = self.empty_loads();
        let mut cumulative = [0.0; 6];
        let mut out = Vec::with_capacity(sol.eigenvalues.len());
        for (lambda, phi) in sol.eigenvalues.iter().zip(&sol.vectors) {
            let omega = lambda.max(0.0).sqrt();
            let mut gamma = [0.0; 6];
            let mut ratio = [0.0; 6];
            for d in 0..6 {
                gamma[d] = phi.iter().zip(&mass).zip(&influence[d]).map(|((p, m), r)| p * m * r).sum();
                ratio[d] = if total_mass[d] > 0.0 { gamma[d] * gamma[d] / total_mass[d] } else { 0.0 };
                cumulative[d] += ratio[d];
            }
            let displacements: Vec<[f64; 6]> = (0..self.joint_ids.len())
                .map(|j| std::array::from_fn(|d| self.dof[j][d].value(phi)))
                .collect();
            let end_forces: Vec<Vec12> = self
                .elements
                .iter()
                .enumerate()
                .map(|(e, el)| el.local_matrices(state.axial[e], &empty.elements[e]).0 * self.local_displacements(e, &displacements))
                .collect();
            let shell_forces: Vec<DVector<f64>> = self
                .shells
                .iter()
                .enumerate()
                .map(|(s, sh)| sh.local_matrices(&empty.shells[s]).0 * self.shell_local_displacements(s, &displacements))
                .collect();
            let shape = self.recover(&displacements, &end_forces, &shell_forces, &empty);
            out.push(Mode {
                period: if omega > 0.0 { 2.0 * std::f64::consts::PI / omega } else { f64::INFINITY },
                frequency: omega / (2.0 * std::f64::consts::PI),
                circular_frequency: omega,
                eigenvalue: *lambda,
                participation_factor: gamma,
                mass_ratio: ratio,
                cumulative_ratio: cumulative,
                shape,
            });
        }
        Ok(ModalResult { modes: out, total_mass })
    }

    /// Rigid-body influence vectors per equation (unit translation / rotation
    /// about the origin) for [UX, UY, UZ, RX, RY, RZ].
    fn influence(&self) -> Vec<Vec<f64>> {
        (0..6)
            .map(|dir| {
                self.owners
                    .iter()
                    .map(|owner| {
                        let (d, [x, y, z]) = match *owner {
                            Owner::Joint(j, d) => (d, self.positions[j]),
                            Owner::Master(m, d) => (d, self.masters[m].position),
                        };
                        match (dir, d) {
                            (0..=2, _) if d == dir => 1.0,
                            (3, 1) => -z,
                            (3, 2) => y,
                            (3, 3) => 1.0,
                            (4, 0) => z,
                            (4, 2) => -x,
                            (4, 4) => 1.0,
                            (5, 0) => -y,
                            (5, 1) => x,
                            (5, 5) => 1.0,
                            _ => 0.0,
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

/// Unit-load components in local axes for a load direction.
fn direction_components(direction: LoadDirection, rot: &nalgebra::Matrix3<f64>) -> [f64; 3] {
    let global = |v: Vector3<f64>| {
        let l = rot * v;
        [l.x, l.y, l.z].map(|c| if c.abs() < 1e-12 { 0.0 } else { c })
    };
    match direction {
        LoadDirection::Local1 => [1.0, 0.0, 0.0],
        LoadDirection::Local2 => [0.0, 1.0, 0.0],
        LoadDirection::Local3 => [0.0, 0.0, 1.0],
        LoadDirection::GlobalX => global(Vector3::x()),
        LoadDirection::GlobalY => global(Vector3::y()),
        LoadDirection::GlobalZ => global(Vector3::z()),
        LoadDirection::Gravity => global(-Vector3::z()),
    }
}

fn push_dist(loads: &mut ElemLoads, el: &FrameElement, direction: LoadDirection, a: f64, b: f64, wa: f64, wb: f64) {
    if b <= a || (wa == 0.0 && wb == 0.0) {
        return;
    }
    for (dir, c) in direction_components(direction, &el.rot).into_iter().enumerate() {
        if c != 0.0 {
            loads.dist.push(DistLoad { dir, a, b, wa: c * wa, wb: c * wb });
        }
    }
}
