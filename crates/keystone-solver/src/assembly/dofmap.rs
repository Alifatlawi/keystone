//! Degrees of freedom: joint DOF maps, joint constraints (rigid diaphragms,
//! body, plate, rod, beam, equal, local and weld constraints) and equation
//! numbering.
//!
//! Every constraint is a master–slave elimination: the constraint gets its
//! own *master* equations (after all joint equations, in the order floor
//! diaphragms, then joint constraints), at the centre of mass of its joints,
//! and each constrained DOF of a joint becomes a combination of them (for
//! rigid kinds u = u₀ + θ₀ × r restricted to the kind's DOFs). Stiffness,
//! loads and masses reach the masters through the same DOF maps, so their
//! transfer is consistent with the constraint (masses lumped per equation,
//! Σ c²·m: exact for the translations and the rotational inertia about the
//! master's axes; products of inertia are not kept).

use crate::elements::frame::Mat12;
use crate::linalg::ordering::reverse_cuthill_mckee;
use crate::analysis::Prepared;
use keystone_core::*;
use keystone_core::message::ObjectRef;
use nalgebra::{DMatrix, Matrix3};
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
    /// Constraint master (index into `masters`) and its DOF (0..6: UX … RZ,
    /// or U1 … R3 of a Local constraint); a floor diaphragm has 0, 1 and 5.
    Master(usize, usize),
}

/// What made a master.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MasterSource {
    /// A floor diaphragm ([`Joint::diaphragm`]).
    Diaphragm(DiaphragmId),
    /// A joint constraint (a weld: one per group of joints welded together).
    Constraint(ConstraintId),
}

pub(crate) struct Master {
    pub(crate) source: MasterSource,
    pub(crate) name: String,
    pub(crate) position: [f64; 3],
    /// A Local constraint's master: its DOFs are local (the axes of its first
    /// joint with local axes, for the rigid-body influence).
    pub(crate) local: Option<Option<Matrix3<f64>>>,
}

/// A constraint as the analysis applies it: a kind, a name and its nodes.
struct ConstraintSet {
    source: MasterSource,
    name: String,
    kind: ConstraintKind,
    joints: Vec<usize>,
}

impl ConstraintSet {
    fn is_floor(&self) -> bool {
        matches!(self.source, MasterSource::Diaphragm(_))
    }

    /// The kind's master DOFs and coefficients for constrained DOF `d` of a
    /// joint at `r` from the master: (master DOF, coefficient) pairs.
    fn terms(&self, d: usize, r: [f64; 3]) -> Vec<(usize, f64)> {
        self.kind.terms(d, r)
    }

    fn describe(&self) -> String {
        match self.source {
            MasterSource::Diaphragm(_) => format!("diaphragm '{}'", self.name),
            MasterSource::Constraint(_) => format!("constraint '{}'", self.name),
        }
    }
}

/// Groups of joints within `tol` of each other (chains included), each
/// with at least two joints, in order of their first joint.
fn weld_groups(joints: &[usize], positions: &[[f64; 3]], tol: f64) -> Vec<Vec<usize>> {
    let n = joints.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| positions[joints[a]][0].total_cmp(&positions[joints[b]][0]));
    for (k, &a) in order.iter().enumerate() {
        let pa = positions[joints[a]];
        for &b in &order[k + 1..] {
            let pb = positions[joints[b]];
            if pb[0] - pa[0] > tol {
                break;
            }
            let d2: f64 = (0..3).map(|i| (pa[i] - pb[i]).powi(2)).sum();
            if d2 <= tol * tol {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(joints[i]);
    }
    groups.into_values().filter(|g| g.len() >= 2).collect()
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
        // Nodes of hinged area edges too: their released directions.
        let mut blocks: BTreeMap<usize, [[f64; 6]; 6]> =
            (0..nj).filter(|&j| rot[j].is_some() || self.hinge_of.contains_key(&j)).map(|j| (j, [[0.0; 6]; 6])).collect();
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
        for (j, k) in &self.area_springs {
            note(&[*j], &|a, b| if a < 3 && b < 3 { k[a][b] } else { 0.0 });
        }
        for (j, k) in &self.edges.springs {
            note(&[*j], &|a, b| k[a][b]);
        }
        // A hinged edge's own node moves with the line's node: the line's
        // node has the stiffness of both (the released directions get theirs below).
        for h in &self.edges.hinges {
            let b = blocks[&h.node];
            match blocks.get_mut(&h.original) {
                Some(o) => {
                    for x in 0..6 {
                        for y in 0..6 {
                            o[x][y] += b[x][y];
                        }
                    }
                }
                None => {
                    for d in 0..6 {
                        diag[h.original][d] += b[d][d];
                    }
                }
            }
        }

        let active = model.options.active_dofs;
        let mut has_stiffness = vec![[false; 6]; nj];
        let mut reaction_dof = vec![[false; 6]; nj];
        // Whether each (local) DOF of a joint may have an equation: for joints
        // with local axes, a local DOF with a component along an inactive
        // global DOF has none.
        let mut dof_active = vec![active; nj];
        // Area springs support the translations they act along.
        let area_support: Vec<[bool; 3]> =
            (0..nj).map(|j| self.area_spring(j).map_or([false; 3], |k| [k[0][0] > 0.0, k[1][1] > 0.0, k[2][2] > 0.0])).collect();
        let line_support: Vec<[bool; 6]> = {
            let mut s = vec![[false; 6]; nj];
            for (j, k) in &self.edges.springs {
                s[*j] = std::array::from_fn(|d| k[d][d] > 0.0);
            }
            s
        };
        let area_spring = |j: usize, d: usize| (d < 3 && area_support[j][d]) || line_support[j][d];
        for j in 0..nj {
            let (restraint, spring) = (self.restraint(j), self.spring(j));
            if let Some(&h) = self.hinge_of.get(&j) {
                // The released directions of a hinged edge's node: stiffness
                // along them (or a hinge spring), on active DOFs only.
                let h = &self.edges.hinges[h];
                let block = &blocks[&j];
                for (l, (is_rot, b)) in h.dirs.iter().enumerate() {
                    let base = if *is_rot { 3 } else { 0 };
                    let scale = if *is_rot { rscale } else { tscale };
                    let along: f64 = (0..3).flat_map(|x| (0..3).map(move |y| (x, y))).map(|(x, y)| b[x] * block[base + x][base + y] * b[y]).sum();
                    has_stiffness[j][l] = along > 1.0e-10 * scale || h.spring(l, l) > 0.0;
                    dof_active[j][l] = (0..3).all(|g| active[base + g] || b[g].abs() <= 1.0e-9);
                }
                for l in h.dirs.len()..6 {
                    has_stiffness[j][l] = false;
                }
                continue;
            }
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
                        && ((0..3).any(|l| (restraint[base + l] || spring[base + l] > 0.0) && r[(l, g)].abs() > 1.0e-12)
                            || area_spring(j, d));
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
                reaction_dof[j][d] = active[d] && (restraint[d] || spring[d] > 0.0 || area_spring(j, d));
            }
        }

        // Constraints: floor diaphragms (UX, UY and RZ of member joints
        // follow a master at the centre of mass, so the transformed mass
        // matrix stays diagonal), then the joint constraints.
        let mut sets: Vec<ConstraintSet> = Vec::new();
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
        if !members.is_empty() {
            if !(active[0] && active[1] && active[5]) {
                self.warnings.push(
                    Message::warning("Diaphragms are ignored because UX, UY and RZ are not all active")
                        .cause("the active degrees of freedom are set for a planar model")
                        .help("Make UX, UY and RZ active, or remove the diaphragm assignments.")
                        .open(Topic::AnalysisOptions),
                );
            } else {
                for (did, joints) in members {
                    if joints.len() >= 2 {
                        let name = model.diaphragms.name_of(did).to_string();
                        sets.push(ConstraintSet { source: MasterSource::Diaphragm(did), name, kind: ConstraintKind::Diaphragm { axis: ConstraintAxis::Z }, joints });
                    }
                }
            }
        }
        if !model.constraints.is_empty() {
            let mut of: BTreeMap<ConstraintId, Vec<usize>> = BTreeMap::new();
            for (j, id) in self.joint_ids.iter().enumerate() {
                for &c in &model.joints[*id].constraints {
                    of.entry(c).or_default().push(j);
                }
            }
            // Generated joints of meshed areas whose corners are all in a
            // constraint join it too (after the model joints).
            let nm = self.joint_ids.len();
            for (k, g) in self.generated.iter().enumerate() {
                for &c in &g.constraints {
                    of.entry(c).or_default().push(nm + k);
                }
            }
            for (cid, c) in model.constraints.iter() {
                let mut joints = of.remove(&cid).unwrap_or_default();
                joints.dedup();
                if !matches!(c.kind, ConstraintKind::Local { .. }) {
                    for &j in joints.iter().filter(|&&j| rot[j].is_some()) {
                        let name = self.node_name(j);
                        self.warnings.push(
                            Message::warning(format!("Joint '{name}' has local axes and is left out of constraint '{}'", c.name))
                                .objects(self.node_object(j))
                                .cause("only Local constraints follow joint local axes")
                                .help("Remove the joint's local axes or use a Local constraint for it."),
                        );
                    }
                    joints.retain(|&j| rot[j].is_none());
                }
                let source = MasterSource::Constraint(cid);
                if let ConstraintKind::Weld { dofs, tolerance } = c.kind {
                    let groups = weld_groups(&joints, &self.positions, tolerance);
                    if groups.is_empty() && joints.len() >= 2 {
                        self.warnings.push(
                            Message::warning(format!("Weld '{}': no two of its joints lie within its tolerance, so nothing is welded", c.name))
                                .help("Increase the weld tolerance or assign the weld to joints that coincide."),
                        );
                    }
                    let many = groups.len() > 1;
                    for (k, g) in groups.into_iter().enumerate() {
                        let name = if many { format!("{} #{}", c.name, k + 1) } else { c.name.clone() };
                        sets.push(ConstraintSet { source, name, kind: ConstraintKind::Body { dofs }, joints: g });
                    }
                    continue;
                }
                if joints.len() < 2 {
                    if !joints.is_empty() {
                        self.warnings.push(
                            Message::warning(format!("Constraint '{}' has fewer than two joints and is ignored", c.name))
                                .help("Assign the constraint to at least two joints, or delete it."),
                        );
                    }
                    continue;
                }
                // An automatic axis from the positions of the joints.
                let (kind, note) = model.resolved_constraint_kind(cid);
                if let Some(note) = note {
                    self.warnings.push(
                        Message::warning(format!("Constraint '{}' (axis Auto): {note}", c.name))
                            .cause("the axis of a diaphragm or plate is normal to the plane of its joints, that of a rod or beam along their line")
                            .help("Choose the axis yourself (Define › Joint constraints…) if this is not the one intended."),
                    );
                }
                sets.push(ConstraintSet { source, name: c.name.clone(), kind, joints });
            }
        }

        // Which DOF of which joint each constraint takes over (local DOFs at
        // joints with local axes in a Local constraint).
        let mut slaved = vec![[false; 6]; nj];
        let mut slaved_by: Vec<[u32; 6]> = vec![[u32::MAX; 6]; nj];
        let restraints: Vec<[bool; 6]> = (0..nj).map(|j| self.restraint(j)).collect();
        let joint_mass = if sets.is_empty() { Vec::new() } else { self.joint_masses(&mut Vec::new()) };
        let mut positions = Vec::with_capacity(sets.len());
        for (si, set) in sets.iter().enumerate() {
            let total: f64 = set.joints.iter().map(|&j| joint_mass[j][0]).sum();
            let weight = |j: usize| if total > 0.0 { joint_mass[j][0] } else { 1.0 };
            let wsum: f64 = set.joints.iter().map(|&j| weight(j)).sum();
            let mut c = [0.0; 3];
            for &j in &set.joints {
                for k in 0..3 {
                    c[k] += weight(j) * self.positions[j][k] / wsum;
                }
            }
            positions.push(c);
            let constrained = set.kind.constrained();
            for &j in &set.joints {
                for d in (0..6).filter(|&d| constrained[d]) {
                    if !dof_active[j][d] {
                        continue;
                    }
                    if restraints[j][d] {
                        let labels = if rot[j].is_some() { &LOCAL_DOF_LABELS } else { &DOF_LABELS };
                        self.warnings.push(
                            Message::warning(format!(
                                "Joint '{}' is restrained in {} and also in {}; the restraint governs",
                                self.node_name(j),
                                labels[d],
                                set.describe()
                            ))
                            .objects(self.node_object(j))
                            .cause("a support inside a rigid floor or constraint holds the whole set in that direction")
                            .help("Usually intended at a base; otherwise remove the restraint or the joint's constraint."),
                        );
                    } else if slaved[j][d] {
                        self.warnings.push(
                            Message::warning(format!(
                                "Joint '{}' {} is already constrained by {}, so {} leaves it out",
                                self.node_name(j),
                                DOF_LABELS[d],
                                sets[slaved_by[j][d] as usize].describe(),
                                set.describe()
                            ))
                            .objects(self.node_object(j))
                            .help("Assign each joint to one constraint per direction."),
                        );
                    } else {
                        slaved[j][d] = true;
                        slaved_by[j][d] = si as u32;
                    }
                }
            }
        }
        // The master DOFs each constraint needs: those its joints' constrained
        // DOFs (with stiffness) depend on, with a lever arm above the merge
        // tolerance. A floor diaphragm always has UX, UY and RZ.
        let tol = model.merge_tolerance();
        let mut uses: Vec<[bool; 6]> =
            sets.iter().map(|set| if set.is_floor() { [true, true, false, false, false, true] } else { [false; 6] }).collect();
        for j in 0..nj {
            for d in 0..6 {
                if !slaved[j][d] {
                    continue;
                }
                let si = slaved_by[j][d] as usize;
                if sets[si].is_floor() || !has_stiffness[j][d] {
                    continue;
                }
                let r: [f64; 3] = std::array::from_fn(|k| self.positions[j][k] - positions[si][k]);
                for (k, c) in sets[si].terms(d, r) {
                    if c.abs() > tol || c == 1.0 {
                        uses[si][k] = true;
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
        for h in &self.edges.hinges {
            connect(&mut adjacency, &[h.node, h.original]);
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
        let mut master_eq = vec![[usize::MAX; 6]; sets.len()];
        for (si, set) in sets.iter().enumerate() {
            let m = self.masters.len();
            for k in (0..6).filter(|&k| uses[si][k]) {
                master_eq[si][k] = owners.len();
                owners.push(Owner::Master(m, k));
            }
            let local = matches!(set.kind, ConstraintKind::Local { .. }).then(|| set.joints.iter().find_map(|&j| rot[j]));
            self.masters.push(Master { source: set.source, name: set.name.clone(), position: positions[si], local });
        }
        // A constrained DOF as a combination of its constraint's master equations.
        let slave_map = |j: usize, d: usize| -> DofMap {
            let si = slaved_by[j][d] as usize;
            let [xm, ym, zm] = positions[si];
            let [x, y, z] = self.positions[j];
            let r = [x - xm, y - ym, z - zm];
            let mut map = DofMap::default();
            for (k, c) in sets[si].terms(d, r) {
                let eq = master_eq[si][k];
                if eq == usize::MAX || (c == 0.0 && !sets[si].is_floor()) {
                    continue;
                }
                map.eq[map.n as usize] = eq;
                map.c[map.n as usize] = c;
                map.n += 1;
            }
            map
        };
        // Local DOFs of joints with local axes in a Local constraint.
        for j in 0..nj {
            if rot[j].is_none() {
                continue;
            }
            for d in 0..6 {
                if slaved[j][d] {
                    dof[j][d] = slave_map(j, d);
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
        // Constrained DOFs of the other joints (global).
        for j in 0..nj {
            if rot[j].is_some() {
                continue;
            }
            for d in 0..6 {
                if slaved[j][d] {
                    dof[j][d] = slave_map(j, d);
                }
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
        let ties = self.tie_hinge_nodes(&mut dof);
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

        self.constrained = (0..nj)
            .map(|j| std::array::from_fn(|d| slaved[j][d] && !sets[slaved_by[j][d] as usize].is_floor()))
            .collect();
        self.dof = dof;
        self.slaved = slaved;
        self.reaction_dof = reaction_dof;
        self.owners = owners;
        self.first = first;
        self.neq = neq;
        self.keep_hinge_ties(ties);
    }
}
