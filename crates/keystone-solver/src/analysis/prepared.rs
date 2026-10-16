//! The prepared model: joints, analysis elements, shells and equation numbering.

use crate::elements::frame::{ElementProps, FrameElement, Mat12, local_axes};
use crate::elements::shell::{ShellElement, ShellProps};
use crate::error::AnalysisError;
use crate::linalg::skyline::Skyline;
use crate::linalg::sparse::{SparsePattern, SparseSymbolic, SparseSymmetric};
use crate::linalg::{SolverKind, SymmetricMatrix};
use crate::assembly::{assemble_all, DofMap, Master, Owner};
use super::frame_mesh::{self, ObjectStations, Piece};
use keystone_core::*;
use nalgebra::{DMatrix, Matrix3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Sparse pattern of the stiffness matrix and its symbolic factorisation.
pub(crate) type SparseStructure = (Arc<SparsePattern>, Arc<SparseSymbolic>);

pub(crate) struct Prepared<'a> {
    pub(crate) model: &'a Model,
    pub(crate) joint_ids: Vec<JointId>,
    pub(crate) joint_index: HashMap<JointId, usize>,
    pub(crate) positions: Vec<[f64; 3]>,
    /// Joint local axes (rows in global coordinates) of joints that have
    /// them: their restraints and springs act in these axes.
    pub(crate) joint_rot: Vec<Option<Matrix3<f64>>>,
    /// Frame objects of the model (results are reported per object).
    pub(crate) frame_ids: Vec<FrameId>,
    /// Analysis elements: every frame object is one or more of them (see
    /// [`frame_mesh`]).
    pub(crate) elements: Vec<FrameElement>,
    pub(crate) element_joints: Vec<[usize; 2]>,
    /// Object index → its pieces (analysis elements), ordered from joint i to joint j.
    pub(crate) frame_pieces: Vec<Vec<Piece>>,
    /// Object index (by id).
    pub(crate) frame_index: HashMap<FrameId, usize>,
    pub(crate) area_ids: Vec<AreaId>,
    pub(crate) shells: Vec<ShellElement>,
    pub(crate) shell_joints: Vec<Vec<usize>>,
    pub(crate) area_index: HashMap<AreaId, usize>,
    pub(crate) dof: Vec<[DofMap; 6]>,
    /// DOFs that report reactions.
    pub(crate) reaction_dof: Vec<[bool; 6]>,
    pub(crate) owners: Vec<Owner>,
    pub(crate) masters: Vec<Master>,
    /// Skyline column starts (smallest row per column) of the equation numbering.
    pub(crate) first: Vec<usize>,
    pub(crate) neq: usize,
    /// The equation solver for this model (option and size).
    pub(crate) solver: SolverKind,
    /// Sparse pattern and its symbolic factorisation, made on first use and
    /// shared by every stiffness matrix of the model.
    sparse: OnceLock<Result<SparseStructure, String>>,
    /// Output stations per frame object.
    pub(crate) stations: Vec<ObjectStations>,
    /// Per analysis element: its frame object (index into `frame_ids`) and,
    /// for steel members, the axial yield strength Pns = Fy·Ag used for τb
    /// of the direct analysis method.
    pub(crate) element_frame: Vec<usize>,
    pub(crate) element_steel: Vec<Option<f64>>,
    pub(crate) warnings: Vec<String>,
}

impl<'a> Prepared<'a> {
    pub(crate) fn new(model: &'a Model) -> Result<Self, AnalysisError> {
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
        let joint_rot: Vec<Option<Matrix3<f64>>> = joint_ids
            .iter()
            .map(|&id| model.joints[id].rotation().map(|r| Matrix3::from_fn(|i, k| r[i][k])))
            .collect();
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
            local_axes(positions[ji], positions[jj], frame.local_angle(positions[ji], positions[jj])).ok_or_else(zero_length)?;
            let section = &model.sections[frame.section];
            let material = &model.materials[section.material];
            let p = section.properties();
            // Section modifiers times the frame's assigned modifiers.
            let m = frame.effective_modifiers(&section.modifiers);
            // Rigid links from the joints to the centroid line (insertion
            // point and joint offsets), unless the frame asks for the joint
            // line to be analysed.
            let ecc = if frame.insertion.transform_stiffness { model.frame_eccentricity(fid) } else { None };
            let link = |t: f64| -> [f64; 3] {
                let e = ecc.as_ref().expect("eccentric frame");
                std::array::from_fn(|k| e.offset_i[k] + (e.offset_j[k] - e.offset_i[k]) * t)
            };
            let at = |j: usize, t: f64| -> [f64; 3] {
                if ecc.is_some() {
                    let r = link(t);
                    std::array::from_fn(|k| positions[j][k] + r[k])
                } else {
                    positions[j]
                }
            };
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
                let (pa, pb) = (at(a, t0), at(b, t1));
                let rot = local_axes(pa, pb, frame.local_angle(pa, pb)).ok_or_else(zero_length)?;
                let length = distance(pa, pb);
                let eccentricity = ecc.is_some().then(|| [link(t0), link(t1)]);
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
                elements.push(FrameElement { length, rigid_i, rigid_j, rot, props, releases, eccentricity });
                element_frame.push(frame_ids.len());
                element_steel.push((material.kind == MaterialKind::Steel).then_some(material.fy.max(0.0) * p.area));
                element_joints.push([a, b]);
            }
            frame_ids.push(fid);
            frame_pieces.push(pieces);
            frame_lengths.push(distance(at(ji, 0.0), at(jj, 1.0)));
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
            let mut shell = ShellElement::new(&points, &props)
                .ok_or_else(|| AnalysisError::InvalidModel(format!("area '{}' is degenerate", area.name)))?;
            if let Some(m) = &area.modifiers {
                shell.apply_modifiers([m.f11, m.f22, m.f12], [m.m11, m.m22, m.m12], [m.v13, m.v23], m.mass, m.weight);
            }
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
            joint_rot,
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
            solver: SolverKind::Skyline,
            sparse: OnceLock::new(),
            stations,
            element_frame,
            element_steel,
            warnings,
        };
        prepared.number_equations();
        prepared.solver = SolverKind::choose(model.options.equation_solver, prepared.neq);
        Ok(prepared)
    }

    /// Output stations per frame object: evenly spaced, plus load discontinuities,
    /// rigid-zone ends and the joints where the object is split for analysis.
    pub(crate) fn stations(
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

    pub(crate) fn maps(&self, joints: &[usize]) -> Vec<DofMap> {
        joints.iter().flat_map(|&j| self.dof[j]).collect()
    }

    pub(crate) fn describe_equation(&self, equation: usize) -> (String, &'static str) {
        match self.owners[equation] {
            Owner::Joint(j, d) => {
                let labels = if self.joint_rot[j].is_some() { &LOCAL_DOF_LABELS } else { &DOF_LABELS };
                (self.model.joints[self.joint_ids[j]].name.clone(), labels[d])
            }
            Owner::Master(m, d) => (format!("diaphragm {} master", self.masters[m].name), DOF_LABELS[d]),
        }
    }

    /// Analysis element `e`, with the direct analysis method stiffness
    /// factors applied when `scales` is given.
    pub(crate) fn element(&self, e: usize, scales: Option<&[[f64; 2]]>) -> std::borrow::Cow<'_, FrameElement> {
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

    /// Entries a skyline of this equation numbering stores.
    pub(crate) fn skyline_profile(&self) -> usize {
        self.first.iter().enumerate().map(|(j, &f)| j - f + 1).sum()
    }

    /// Sparse pattern of the stiffness matrix (every equation pair of joints
    /// that share an element, diaphragm master equations included) and its
    /// fill-reducing ordering and symbolic factorisation.
    pub(crate) fn sparse_structure(&self) -> Result<SparseStructure, AnalysisError> {
        self.sparse
            .get_or_init(|| {
                let nj = self.joint_ids.len();
                let joint_eqs: Vec<Vec<usize>> = self
                    .dof
                    .iter()
                    .map(|maps| {
                        let mut eqs: Vec<usize> = maps.iter().flat_map(|m| m.terms().map(|(p, _)| p)).collect();
                        eqs.sort_unstable();
                        eqs.dedup();
                        eqs
                    })
                    .collect();
                let mut neighbours: Vec<Vec<usize>> = (0..nj).map(|j| vec![j]).collect();
                let mut connect = |joints: &[usize]| {
                    for &a in joints {
                        for &b in joints {
                            if a != b {
                                neighbours[a].push(b);
                            }
                        }
                    }
                };
                for joints in &self.element_joints {
                    connect(joints);
                }
                for joints in &self.shell_joints {
                    connect(joints);
                }
                neighbours.par_iter_mut().for_each(|n| {
                    n.sort_unstable();
                    n.dedup();
                });
                let pattern = SparsePattern::from_groups(self.neq, &joint_eqs, &neighbours);
                let symbolic = SparseSymbolic::analyse(&pattern)?;
                Ok((Arc::new(pattern), Arc::new(symbolic)))
            })
            .clone()
            .map_err(AnalysisError::Solver)
    }

    /// An empty (zero) matrix in the storage of `solver`.
    pub(crate) fn empty_matrix(&self, solver: SolverKind) -> Result<SymmetricMatrix, AnalysisError> {
        Ok(match solver {
            SolverKind::Skyline => SymmetricMatrix::Skyline(Skyline::new(self.first.clone())),
            SolverKind::Sparse => {
                let (pattern, symbolic) = self.sparse_structure()?;
                SymmetricMatrix::Sparse(SparseSymmetric::new(pattern), symbolic)
            }
        })
    }

    /// Assembled (unfactorised) stiffness matrix, stored for the model's solver.
    pub(crate) fn assemble_stiffness(&self, axial: &[f64], scales: Option<&[[f64; 2]]>) -> Result<SymmetricMatrix, AnalysisError> {
        self.assemble_stiffness_with(axial, scales, true)
    }

    /// [`Prepared::assemble_stiffness`], with the sparse scatter on several
    /// threads (when the model is large enough) or on one.
    fn assemble_stiffness_with(&self, axial: &[f64], scales: Option<&[[f64; 2]]>, parallel: bool) -> Result<SymmetricMatrix, AnalysisError> {
        let frame_k: Vec<Mat12> =
            (0..self.elements.len()).into_par_iter().map(|e| self.element(e, scales).global_stiffness(axial[e])).collect();
        let shell_k: Vec<DMatrix<f64>> = self.shells.par_iter().map(|s| s.global_stiffness()).collect();
        let springs: Vec<[f64; 6]> = self.joint_ids.iter().map(|&jid| self.model.joints[jid].spring).collect();
        // Springs of joints with local axes, in global axes: Rᵀ·diag(k)·R.
        let rotated_springs: Vec<Option<[[f64; 6]; 6]>> = self
            .joint_rot
            .iter()
            .zip(&springs)
            .map(|(r, k)| r.filter(|_| k.iter().any(|&v| v != 0.0)).map(|r| local_to_global_6(&r, k)))
            .collect();
        let mut k = self.empty_matrix(self.solver)?;
        // Frames, then shells, then joint springs.
        let (nf, ns) = (frame_k.len(), shell_k.len());
        assemble_all(
            &mut k,
            parallel,
            nf + ns + springs.len(),
            |e| match e {
                e if e < nf => self.maps(&self.element_joints[e]),
                e if e < nf + ns => self.maps(&self.shell_joints[e - nf]),
                e => self.dof[e - nf - ns].to_vec(),
            },
            |e, a, b| match e {
                e if e < nf => frame_k[e][(a, b)],
                e if e < nf + ns => shell_k[e - nf][(a, b)],
                e => match &rotated_springs[e - nf - ns] {
                    Some(k) => k[a][b],
                    None if a == b => springs[e - nf - ns][a],
                    None => 0.0,
                },
            },
        );
        Ok(k)
    }
}

/// The 6×6 joint matrix `Rᵀ·diag(k)·R` of diagonal local values `k` at a
/// joint with local axes `r` (translations and rotations rotate alike).
pub(crate) fn local_to_global_6(r: &Matrix3<f64>, k: &[f64; 6]) -> [[f64; 6]; 6] {
    let mut out = [[0.0; 6]; 6];
    for base in [0, 3] {
        for a in 0..3 {
            for b in 0..3 {
                out[base + a][base + b] = (0..3).map(|l| r[(l, a)] * k[base + l] * r[(l, b)]).sum();
            }
        }
    }
    out
}

/// Joint 6-vector from global to the joint's local axes (`to_local`) or back.
pub(crate) fn rotate_6(r: &Matrix3<f64>, v: &[f64; 6], to_local: bool) -> [f64; 6] {
    let mut out = [0.0; 6];
    for base in [0, 3] {
        for a in 0..3 {
            out[base + a] =
                (0..3).map(|b| if to_local { r[(a, b)] * v[base + b] } else { r[(b, a)] * v[base + b] }).sum();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parallel sparse scatter gives the matrix of the one-thread
    /// scatter to the last bit: frames, shells, diaphragm slaves (three-term
    /// DOF maps) and joint springs.
    #[test]
    fn parallel_scatter_is_bit_identical() {
        let mut slab = templates::slab_building(3, 6.0, 3, 6.0, 3, 3.5, 6);
        let ids: Vec<JointId> = slab.joints.ids().step_by(7).collect();
        for (k, j) in ids.into_iter().enumerate() {
            slab.joints[j].spring = [1.0e6 + k as f64, 0.0, 2.5e5, 0.0, 3.0e4, 0.0];
        }
        let frame = templates::space_frame(8, 6.0, 6, 5.0, 12, 3.5);
        for mut m in [slab, frame] {
            m.options.equation_solver = EquationSolver::Sparse;
            let p = Prepared::new(&m).unwrap();
            let axial: Vec<f64> = (0..p.elements.len()).map(|e| -1.0e3 * (e % 5) as f64).collect();
            assert!(p.elements.len() + p.shells.len() + p.joint_ids.len() >= 2_000);
            let one = p.assemble_stiffness_with(&axial, None, false).unwrap();
            let many = p.assemble_stiffness_with(&axial, None, true).unwrap();
            let (SymmetricMatrix::Sparse(one, _), SymmetricMatrix::Sparse(many, _)) = (one, many) else { panic!("sparse storage") };
            let bits = |k: &SparseSymmetric| k.values().iter().map(|v| v.to_bits()).collect::<Vec<u64>>();
            assert_eq!(bits(&one), bits(&many));
            assert!(one.values().iter().filter(|v| **v != 0.0).count() > 10_000);
        }
    }
}
