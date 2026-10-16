//! Degrees of freedom: joint DOF maps, rigid diaphragms and equation numbering.

use crate::elements::frame::Mat12;
use crate::linalg::ordering::reverse_cuthill_mckee;
use crate::analysis::Prepared;
use keystone_core::*;
use keystone_core::message::ObjectRef;
use nalgebra::DMatrix;
use rayon::prelude::*;
use std::collections::BTreeMap;

/// A joint DOF as a combination of up to three equations.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DofMap {
    pub(crate) n: u8,
    pub(crate) eq: [usize; 3],
    pub(crate) c: [f64; 3],
}

impl DofMap {
    pub(crate) fn single(eq: usize) -> Self {
        Self { n: 1, eq: [eq, 0, 0], c: [1.0, 0.0, 0.0] }
    }

    pub(crate) fn terms(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        (0..self.n as usize).map(|k| (self.eq[k], self.c[k]))
    }

    pub(crate) fn value(&self, x: &[f64]) -> f64 {
        self.terms().map(|(p, c)| c * x[p]).sum()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Owner {
    Joint(usize, usize),
    /// Diaphragm master (index into `masters`) and its DOF (0 = UX, 1 = UY, 5 = RZ).
    Master(usize, usize),
}

pub(crate) struct Master {
    pub(crate) id: DiaphragmId,
    pub(crate) name: String,
    pub(crate) position: [f64; 3],
}

impl<'a> Prepared<'a> {
    /// Decides which DOFs are free, slaves DOFs to diaphragms, orders the
    /// equations (RCM) and builds the skyline profile.
    pub(crate) fn number_equations(&mut self) {
        let model = self.model;
        let nj = self.node_count();

        // Which DOFs carry stiffness? DOFs with none are dropped (e.g. rotations
        // at joints where every member is pinned).
        let mut diag = vec![[0.0f64; 6]; nj];
        // Joints with local axes: their whole 6×6 block, to find stiffness
        // along the local axes.
        let rot = &self.joint_rot;
        let mut blocks: BTreeMap<usize, [[f64; 6]; 6]> =
            (0..nj).filter(|&j| rot[j].is_some()).map(|j| (j, [[0.0; 6]; 6])).collect();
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
                if let Some(b) = blocks.get_mut(&j) {
                    for (a, row) in b.iter_mut().enumerate() {
                        for (c, v) in row.iter_mut().enumerate() {
                            *v += k(6 * n + a, 6 * n + c);
                        }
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
        // Whether each (local) DOF of a joint may have an equation: for joints
        // with local axes, a local DOF with a component along an inactive
        // global DOF has none.
        let mut dof_active = vec![active; nj];
        for j in 0..nj {
            let (restraint, spring) = (self.restraint(j), self.spring(j));
            if let Some(r) = &rot[j] {
                let block = &blocks[&j];
                let mut leaning = Vec::new();
                for d in 0..6 {
                    let (base, l) = (d - d % 3, d % 3);
                    let scale = if d < 3 { tscale } else { rscale };
                    let local: f64 =
                        (0..3).flat_map(|a| (0..3).map(move |b| (a, b))).map(|(a, b)| r[(l, a)] * block[base + a][base + b] * r[(l, b)]).sum();
                    has_stiffness[j][d] = local > 1.0e-10 * scale || spring[d] > 0.0;
                    let on_inactive = (0..3).any(|g| !active[base + g] && r[(l, g)].abs() > 1.0e-9);
                    let on_active = (0..3).any(|g| active[base + g] && r[(l, g)].abs() > 1.0e-9);
                    dof_active[j][d] = !on_inactive;
                    if on_inactive && on_active && !restraint[d] {
                        leaning.push(LOCAL_DOF_LABELS[d]);
                    }
                }
                for d in 0..6 {
                    let (base, g) = (d - d % 3, d % 3);
                    reaction_dof[j][d] = active[d]
                        && (0..3).any(|l| (restraint[base + l] || spring[base + l] > 0.0) && r[(l, g)].abs() > 1.0e-12);
                }
                if !leaning.is_empty() {
                    self.warnings.push(
                        Message::warning(format!(
                            "Joint '{}': its local {} lean out of the active degrees of freedom and are held fixed",
                            self.node_name(j),
                            leaning.join(", ")
                        ))
                        .objects(self.node_object(j))
                        .cause("the joint's local axes are turned out of the plane of a planar model")
                        .help("Turn the local axes within the model's plane (Assign › Joint local axes…) or make all degrees of freedom active (Analyze › Analysis options…)."),
                    );
                }
                continue;
            }
            for d in 0..6 {
                let scale = if d < 3 { tscale } else { rscale };
                has_stiffness[j][d] = diag[j][d] > 1.0e-10 * scale || spring[d] > 0.0;
                reaction_dof[j][d] = active[d] && (restraint[d] || spring[d] > 0.0);
            }
        }

        // Rigid diaphragms: UX, UY and RZ of member joints follow a master at the
        // centre of mass (so the transformed mass matrix stays diagonal).
        let mut slaved = vec![[false; 6]; nj];
        let mut members: BTreeMap<DiaphragmId, Vec<usize>> = BTreeMap::new();
        for j in 0..nj {
            if let Some(d) = self.diaphragm(j) {
                if rot[j].is_some() {
                    self.warnings.push(
                        Message::warning(format!(
                            "Joint '{}' has local axes and is left out of diaphragm '{}'",
                            self.node_name(j),
                            model.diaphragms.name_of(d)
                        ))
                        .objects(self.node_object(j))
                        .cause("joints with local axes cannot be tied to a rigid diaphragm")
                        .help("Remove the local axes of the joint (Assign › Joint local axes…) if it belongs to the floor, or remove it from the diaphragm."),
                    );
                    continue;
                }
                members.entry(d).or_default().push(j);
            }
        }
        let mut master_of: Vec<Option<usize>> = vec![None; nj];
        if !members.is_empty() {
            if !(active[0] && active[1] && active[5]) {
                self.warnings.push(
                    Message::warning("Diaphragms are ignored because UX, UY and RZ are not all active")
                        .cause("the active degrees of freedom are set for a planar model")
                        .help("Make UX, UY and RZ active, or remove the diaphragm assignments.")
                        .open(Topic::AnalysisOptions),
                );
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
                    self.masters.push(Master { id: *did, name: model.diaphragms.name_of(*did).to_string(), position: c });
                    for &j in joints {
                        master_of[j] = Some(index);
                        for d in [0, 1, 5] {
                            if self.restraint(j)[d] {
                                self.warnings.push(
                                    Message::warning(format!(
                                        "Joint '{}' is restrained in {} and also belongs to diaphragm '{}'; the restraint governs",
                                        self.node_name(j),
                                        DOF_LABELS[d],
                                        self.masters[index].name
                                    ))
                                    .objects(self.node_object(j))
                                    .cause("a support inside a rigid floor holds the whole floor in that direction")
                                    .help("Usually intended at a base; otherwise remove the restraint or the joint's diaphragm."),
                                );
                            } else {
                                slaved[j][d] = true;
                            }
                        }
                    }
                }
            }
        }

        // Node ordering (RCM) over joints that have independent equations.
        // Generated joints tied to an edge of an unmeshed area have no equations
        // of their own (see below).
        let mut tied = vec![false; nj];
        for c in &self.edge_constraints {
            tied[c.node] = true;
        }
        let restraints: Vec<[bool; 6]> = (0..nj).map(|j| self.restraint(j)).collect();
        let free = |j: usize, d: usize| dof_active[j][d] && !slaved[j][d] && !tied[j] && !restraints[j][d] && has_stiffness[j][d];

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
        // Joints with local axes: the equations above are local DOFs; each
        // global DOF is the combination u_g = Σ R[l][g]·u_l of them.
        for j in 0..nj {
            let Some(r) = &rot[j] else { continue };
            let local = dof[j];
            for d in 0..6 {
                let (base, g) = (d - d % 3, d % 3);
                let mut map = DofMap::default();
                for l in 0..3 {
                    let c = r[(l, g)];
                    if local[base + l].n > 0 && c != 0.0 {
                        map.eq[map.n as usize] = local[base + l].eq[0];
                        map.c[map.n as usize] = c;
                        map.n += 1;
                    }
                }
                dof[j][d] = map;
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
        // Edge constraints: u(node) = (1 − t)·u(a) + t·u(b), DOF by DOF.
        for c in &self.edge_constraints {
            for d in 0..6 {
                if slaved[c.node][d] {
                    continue;
                }
                let mut terms: Vec<(usize, f64)> = Vec::new();
                for (m, w) in [(c.a, 1.0 - c.t), (c.b, c.t)] {
                    for (p, coef) in dof[m][d].terms() {
                        match terms.iter_mut().find(|x| x.0 == p) {
                            Some(x) => x.1 += w * coef,
                            None => terms.push((p, w * coef)),
                        }
                    }
                }
                terms.retain(|x| x.1 != 0.0);
                if terms.len() > 3 {
                    self.warnings.push(
                        Message::warning(format!(
                            "Joint '{}' {} could not be tied to the edge of the neighbouring area",
                            self.node_name(c.node),
                            DOF_LABELS[d]
                        ))
                        .objects(self.node_object(c.node))
                        .cause("too many constraints (a diaphragm and edge ties) meet at this point")
                        .help("Mesh the neighbouring area too (Assign › Area mesh…), so the edge is shared instead of tied."),
                    );
                    continue;
                }
                let mut map = DofMap::default();
                for (k, (p, coef)) in terms.into_iter().enumerate() {
                    map.eq[k] = p;
                    map.c[k] = coef;
                    map.n = k as u8 + 1;
                }
                dof[c.node][d] = map;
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
            if rot[j].is_some() {
                continue;
            }
            for d in 0..6 {
                if l.values[d] != 0.0 && active[d] && !jt.restraint[d] && !slaved[j][d] && !has_stiffness[j][d] {
                    self.warnings.push(
                        Message::warning(format!(
                            "The load on joint '{}' in {} is ignored: no frame, area or spring gives the joint stiffness in that direction",
                            jt.name, DOF_LABELS[d]
                        ))
                        .object(ObjectRef::Joint(l.joint))
                        .cause("the joint is not connected, or every frame at it is released in that direction (for example a moment on a pinned joint)")
                        .help("Apply the load where a member carries it, or connect the joint."),
                    );
                }
            }
        }

        self.dof = dof;
        self.reaction_dof = reaction_dof;
        self.owners = owners;
        self.first = first;
        self.neq = neq;
    }
}
