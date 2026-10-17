//! Line supports and line hinges on area edges
//! ([`keystone_core::AreaEdge`]) as the analysis applies them.
//!
//! **Nodes of an edge.** Every element edge of the area whose two nodes lie
//! on the segment between the edge's joints belongs to it; each of its nodes
//! gets half its length (∫Nᵢ ds of a linear edge), so a uniform line spring
//! k (per unit length) becomes joint springs k·(L₁ + L₂)/2 and carries the
//! exact resultant.
//!
//! **Supports.** Springs (per unit length, in global or edge axes) become a
//! 6×6 global stiffness per node. Restraints are exact: each node collects
//! the restrained directions of every edge through it and of its own
//! restraint, and the analysis looks for node axes in which those
//! directions are coordinate axes (its own local axes if it has them,
//! otherwise global axes or the axes of one of its edges). A node whose
//! restraints fit no such axes (two skew edges restrained in single
//! in-plane directions at a corner, or a joint with springs or imposed
//! displacements of its own) is restrained in every axis the directions
//! touch, with a warning.
//!
//! **Hinges.** The area gets its own node at every node of a hinged edge
//! (one per area and node), and its elements use it. The node moves with the
//! line's node plus relative displacements along the released directions:
//! u_d = u_o + Σ ψₗ·bₗ (bₗ an orthonormal basis of the released
//! translations, likewise for rotations), ψₗ being equations of their own
//! (none where nothing resists them). A spring per unit length on a
//! released direction adds k·L·(a·b)² terms on the ψ equations; the line's
//! node carries the forces of both sides, so reactions at supported lines
//! include the hinged area.

use super::area_mesh::{GeneratedJoint, NodeOwner};
use crate::assembly::DofMap;
use crate::elements::shell::ShellElement;
use keystone_core::message::ObjectRef;
use keystone_core::*;
use nalgebra::{Matrix3, Vector3};
use std::collections::BTreeMap;

/// A node an area got along a hinged edge.
#[derive(Debug, Clone)]
pub(crate) struct HingeNode {
    /// The area's own node and the line's node it is tied to.
    pub node: usize,
    pub original: usize,
    /// Released directions: (rotation?, unit vector), orthonormal per kind,
    /// translations first.
    pub dirs: Vec<(bool, [f64; 3])>,
    /// Spring stiffness between the released directions (row-major,
    /// `dirs.len()` square; zero without springs).
    pub k: Vec<f64>,
    /// The equation of each released direction (set when the equations are numbered).
    pub eqs: Vec<Option<usize>>,
}

impl HingeNode {
    pub(crate) fn spring(&self, a: usize, b: usize) -> f64 {
        self.k[a * self.dirs.len() + b]
    }
}

/// The equations of the hinge nodes' released directions, and warnings.
#[derive(Debug, Default)]
pub(crate) struct HingeTies {
    eqs: Vec<Vec<Option<usize>>>,
    warnings: Vec<Message>,
}

/// What the area edges add to the analysis.
#[derive(Debug, Clone, Default)]
pub(crate) struct EdgeAnalysis {
    /// Restraints that replace a node's own (in the node's axes).
    pub restraint: BTreeMap<usize, [bool; 6]>,
    /// Axes given to nodes by their supports.
    pub axes: Vec<(usize, Matrix3<f64>)>,
    /// Line springs per node, 6×6 in global axes, by node.
    pub springs: Vec<(usize, [[f64; 6]; 6])>,
    pub hinges: Vec<HingeNode>,
    pub warnings: Vec<Message>,
}

/// The mesh data the edges need, borrowed from the model being prepared.
pub(crate) struct EdgeInputs<'p> {
    pub model: &'p Model,
    pub joint_ids: &'p [JointId],
    pub area_ids: &'p [AreaId],
    pub area_shells: &'p [std::ops::Range<usize>],
    pub shells: &'p [ShellElement],
}

fn sub(a: [f64; 3], b: [f64; 3]) -> Vector3<f64> {
    Vector3::new(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}

/// Distance from `p` to segment `a`–`b`.
fn segment_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(b, a);
    let l2 = d.norm_squared();
    let t = if l2 > 0.0 { (sub(p, a).dot(&d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (sub(p, a) - d * t).norm()
}

/// Edge axes (rows): 1 along a→b, 3 the area normal made square to it, 2 = 3 × 1.
fn edge_axes(a: [f64; 3], b: [f64; 3], normal: Vector3<f64>) -> Option<Matrix3<f64>> {
    let e1 = sub(b, a).try_normalize(0.0)?;
    let e3 = (normal - e1 * normal.dot(&e1)).try_normalize(1e-9)?;
    let e2 = e3.cross(&e1);
    Some(Matrix3::from_rows(&[e1.transpose(), e2.transpose(), e3.transpose()]))
}

/// Orthonormal basis of the span of `dirs` (Gram–Schmidt, dependent vectors dropped).
fn basis(dirs: &[Vector3<f64>]) -> Vec<Vector3<f64>> {
    let mut out: Vec<Vector3<f64>> = Vec::new();
    for v in dirs {
        let mut w = *v;
        for b in &out {
            w -= b * b.dot(&w);
        }
        if let Some(w) = w.try_normalize(1e-6) {
            out.push(w);
        }
    }
    out
}

/// Which rows of `r` the span of `basis` consists of (None if the span is
/// not a set of its coordinate axes).
fn aligned(r: &Matrix3<f64>, basis: &[Vector3<f64>]) -> Option<[bool; 3]> {
    let mut inside = [false; 3];
    for (l, row) in r.row_iter().enumerate() {
        let p: f64 = basis.iter().map(|b| row.transpose().dot(b).powi(2)).sum();
        if p > 1.0 - 1e-9 {
            inside[l] = true;
        } else if p > 1e-9 {
            return None;
        }
    }
    Some(inside)
}

impl EdgeInputs<'_> {
    /// Nodes of area `o` on the segment `a`–`b` with their tributary lengths.
    fn edge_nodes(&self, o: usize, a: [f64; 3], b: [f64; 3], shell_joints: &[Vec<usize>], positions: &[[f64; 3]]) -> BTreeMap<usize, f64> {
        let tol = self.model.merge_tolerance();
        let mut out = BTreeMap::new();
        for s in self.area_shells[o].clone() {
            let js = &shell_joints[s];
            let n = js.len();
            for k in 0..n {
                let (p, q) = (js[k], js[(k + 1) % n]);
                if p == q || segment_distance(positions[p], a, b) > tol || segment_distance(positions[q], a, b) > tol {
                    continue;
                }
                let l = sub(positions[q], positions[p]).norm();
                *out.entry(p).or_insert(0.0) += 0.5 * l;
                *out.entry(q).or_insert(0.0) += 0.5 * l;
            }
        }
        out
    }

    /// The normal (local 3) of area `o`.
    fn normal(&self, o: usize) -> Option<Vector3<f64>> {
        let s = self.area_shells[o].start;
        (s < self.area_shells[o].end).then(|| self.shells[s].rot.row(2).transpose())
    }
}

/// What the line supports hold at a node: restrained translations and
/// rotations (directions) and the axes of the edges through it.
type Held = (Vec<Vector3<f64>>, Vec<Vector3<f64>>, Vec<Matrix3<f64>>);
/// A released direction at a hinge node: (rotation?, direction, spring k·L).
type Released = (bool, Vector3<f64>, f64);

/// Builds the supports and hinges of every area edge. Adds the hinge nodes
/// to `positions`, `generated` and `joint_rot`, points the hinged areas'
/// elements (`shell_joints`) at them, and gives supported nodes axes in
/// `joint_rot` where their restraints need them.
pub(crate) fn build(
    inp: &EdgeInputs,
    shell_joints: &mut [Vec<usize>],
    positions: &mut Vec<[f64; 3]>,
    generated: &mut Vec<GeneratedJoint>,
    joint_rot: &mut Vec<Option<Matrix3<f64>>>,
) -> EdgeAnalysis {
    let mut out = EdgeAnalysis::default();
    let model = inp.model;
    let nm = inp.joint_ids.len();
    let mut supported: BTreeMap<usize, Held> = BTreeMap::new();
    let mut springs: BTreeMap<usize, [[f64; 6]; 6]> = BTreeMap::new();
    // Hinges: (area index, line node) → released directions with springs (k·L, direction, rotation?).
    let mut hinged: BTreeMap<(usize, usize), Vec<Released>> = BTreeMap::new();
    for (o, &aid) in inp.area_ids.iter().enumerate() {
        let area = &model.areas[aid];
        if area.edges.is_empty() {
            continue;
        }
        let Some(normal) = inp.normal(o) else { continue };
        for e in &area.edges {
            let (Some(ja), Some(jb)) = (model.joints.get(e.joints[0]), model.joints.get(e.joints[1])) else { continue };
            let (pa, pb) = (ja.position, jb.position);
            let Some(r) = edge_axes(pa, pb, normal) else { continue };
            let nodes = inp.edge_nodes(o, pa, pb, shell_joints, positions);
            if nodes.is_empty() {
                out.warnings.push(
                    Message::warning(format!(
                        "Area '{}': the edge {}–{} is not on its boundary; its line support or hinge is ignored",
                        area.name, ja.name, jb.name
                    ))
                    .object(ObjectRef::Area(aid))
                    .help("Assign line supports and hinges to edges of the area (Assign › Area edge…)."),
                );
                continue;
            }
            if let Some(s) = e.support.filter(|s| !s.is_empty()) {
                let axes = match s.axes {
                    EdgeAxes::Global => Matrix3::identity(),
                    EdgeAxes::Edge => r,
                };
                for (&node, &w) in &nodes {
                    let entry = supported.entry(node).or_default();
                    entry.2.push(r);
                    for (d, dof) in s.dofs.iter().enumerate() {
                        let a = axes.row(d % 3).transpose();
                        match *dof {
                            DofSupport::Fixed if d < 3 => entry.0.push(a),
                            DofSupport::Fixed => entry.1.push(a),
                            DofSupport::Spring(k) if k > 0.0 => {
                                let base = d - d % 3;
                                let kk = springs.entry(node).or_insert([[0.0; 6]; 6]);
                                for x in 0..3 {
                                    for y in 0..3 {
                                        kk[base + x][base + y] += k * w * a[x] * a[y];
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if let Some(h) = e.hinge.filter(|h| !h.is_rigid()) {
                for (&node, &w) in &nodes {
                    let dirs = hinged.entry((o, node)).or_default();
                    for (l, dof) in h.dofs.iter().enumerate() {
                        let (rot, a) = if l < 3 { (false, r.row(l).transpose()) } else { (true, r.row(0).transpose()) };
                        match *dof {
                            DofSupport::Free => dirs.push((rot, a, 0.0)),
                            DofSupport::Spring(k) => dirs.push((rot, a, k * w)),
                            DofSupport::Fixed => {}
                        }
                    }
                }
            }
        }
    }

    // Restraints in node axes.
    for (node, (trans, rots, frames)) in supported {
        let own_restraint = match node.checked_sub(nm) {
            Some(g) => generated[g].restraint,
            None => model.joints[inp.joint_ids[node]].restraint,
        };
        let own_axes = joint_rot[node];
        let frame0 = own_axes.unwrap_or_else(Matrix3::identity);
        let (mut t, mut q) = (trans, rots);
        for d in (0..6).filter(|&d| own_restraint[d]) {
            let a = frame0.row(d % 3).transpose();
            if d < 3 { t.push(a) } else { q.push(a) }
        }
        if t.is_empty() && q.is_empty() {
            continue;
        }
        let (bt, bq) = (basis(&t), basis(&q));
        // A model joint keeps its own axes; one with springs or imposed
        // displacements of its own keeps global axes too (they are given in them).
        let fixed_axes = own_axes.is_some()
            || node < nm && {
                let id = inp.joint_ids[node];
                model.joints[id].spring.iter().any(|&k| k != 0.0) || model.joint_displacements.iter().any(|l| l.joint == id)
            };
        let mut candidates = vec![frame0];
        if !fixed_axes {
            candidates.extend(frames);
        }
        let found = candidates.iter().find_map(|r| Some((*r, aligned(r, &bt)?, aligned(r, &bq)?)));
        let (r, it, iq) = match found {
            Some(x) => x,
            None => {
                let touches = |b: &[Vector3<f64>]| -> [bool; 3] {
                    std::array::from_fn(|l| b.iter().map(|v| frame0.row(l).transpose().dot(v).powi(2)).sum::<f64>() > 1e-9)
                };
                let name = match node.checked_sub(nm) {
                    Some(g) => format!("~{} (mesh of an area)", g + 1),
                    None => model.joints[inp.joint_ids[node]].name.clone(),
                };
                out.warnings.push(
                    Message::warning(format!("Joint '{name}': the restraints of the line supports meeting here do not fit one set of axes; every direction they touch is held"))
                        .cause("two edges with supports in single directions of their own axes meet at an angle, or the joint's own axes, springs or settlements fix its axes")
                        .help("Use global axes for one of the line supports, or hold both directions at the corner."),
                );
                (frame0, touches(&bt), touches(&bq))
            }
        };
        out.restraint.insert(node, [it[0], it[1], it[2], iq[0], iq[1], iq[2]]);
        if own_axes.is_none() && r != Matrix3::identity() {
            joint_rot[node] = Some(r);
            out.axes.push((node, r));
        }
    }
    out.springs = springs.into_iter().collect();

    // Hinge nodes.
    for ((o, node), dirs) in hinged {
        if dirs.is_empty() {
            continue;
        }
        let mut released: Vec<(bool, [f64; 3])> = Vec::new();
        for rot in [false, true] {
            let vs: Vec<Vector3<f64>> = dirs.iter().filter(|d| d.0 == rot).map(|d| d.1).collect();
            released.extend(basis(&vs).into_iter().map(|b| (rot, [b.x, b.y, b.z])));
        }
        let n = released.len();
        let mut k = vec![0.0; n * n];
        for &(rot, a, ks) in dirs.iter().filter(|d| d.2 > 0.0) {
            for (i, bi) in released.iter().enumerate().filter(|x| x.1.0 == rot) {
                for (j, bj) in released.iter().enumerate().filter(|x| x.1.0 == rot) {
                    k[i * n + j] += ks * a.dot(&Vector3::from(bi.1)) * a.dot(&Vector3::from(bj.1));
                }
            }
        }
        let d = positions.len();
        positions.push(positions[node]);
        generated.push(GeneratedJoint { position: positions[node], owner: NodeOwner::Hinge(inp.area_ids[o], node), constraints: Vec::new(), restraint: [false; 6], diaphragm: None });
        joint_rot.push(None);
        for s in inp.area_shells[o].clone() {
            for j in shell_joints[s].iter_mut().filter(|j| **j == node) {
                *j = d;
            }
        }
        out.hinges.push(HingeNode { node: d, original: node, dirs: released, k, eqs: vec![None; n] });
    }
    out
}

impl super::Prepared<'_> {
    /// Ties every hinged edge's node to its line node: its released
    /// directions got equations of their own in the numbering (slot l of the
    /// node is direction l); each of its global DOFs becomes the line node's
    /// map plus the released directions' components, u_d = u_o + Σ ψₗ·bₗ.
    pub(crate) fn tie_hinge_nodes(&self, dof: &mut [[DofMap; 6]]) -> HingeTies {
        let mut ties = HingeTies::default();
        for k in 0..self.edges.hinges.len() {
            let (node, original) = (self.edges.hinges[k].node, self.edges.hinges[k].original);
            let dirs = self.edges.hinges[k].dirs.clone();
            let eqs: Vec<Option<usize>> = (0..dirs.len()).map(|l| (dof[node][l].n > 0).then(|| dof[node][l].eq[0])).collect();
            let mut dropped = false;
            for g in 0..6 {
                let (is_rot, c) = (g >= 3, g % 3);
                let mut map = dof[original][g];
                for (l, (r, b)) in dirs.iter().enumerate() {
                    let (Some(eq), true) = (eqs[l], *r == is_rot) else { continue };
                    if b[c].abs() <= 1.0e-12 {
                        continue;
                    }
                    if map.n as usize >= 3 {
                        dropped = true;
                        continue;
                    }
                    map.eq[map.n as usize] = eq;
                    map.c[map.n as usize] = b[c];
                    map.n += 1;
                }
                dof[node][g] = map;
            }
            if dropped {
                ties.warnings.push(
                    Message::warning(format!("Joint '{}': a released direction of the hinged edge could not be applied in every axis and is held there", self.node_name(node)))
                        .objects(self.node_object(original))
                        .cause("the line's joint is tied to a diaphragm or constraint, or has local axes, and the hinge releases a direction oblique to them")
                        .help("Release directions along the joint's axes, or leave the joint out of the diaphragm."),
                );
            }
            ties.eqs.push(eqs);
        }
        ties
    }

    /// Keeps the equations of the released directions and the warnings of [`Self::tie_hinge_nodes`].
    pub(crate) fn keep_hinge_ties(&mut self, ties: HingeTies) {
        for (h, eqs) in self.edges.hinges.iter_mut().zip(ties.eqs) {
            h.eqs = eqs;
        }
        self.warnings.extend(ties.warnings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_and_alignment() {
        let r = edge_axes([0.0, 0.0, 0.0], [3.0, 4.0, 0.0], Vector3::z()).unwrap();
        assert!((r.row(0).transpose() - Vector3::new(0.6, 0.8, 0.0)).norm() < 1e-12);
        assert!((r.row(2).transpose() - Vector3::z()).norm() < 1e-12);
        assert!((r.row(1).transpose() - Vector3::new(-0.8, 0.6, 0.0)).norm() < 1e-12);
        // All translations: aligned with any axes.
        let all = basis(&[Vector3::x(), Vector3::y(), Vector3::z(), Vector3::new(0.6, 0.8, 0.0)]);
        assert_eq!(all.len(), 3);
        assert_eq!(aligned(&r, &all), Some([true; 3]));
        // The normal of a skew edge in the plane: aligned with its axes, not with global ones.
        let n = basis(&[r.row(1).transpose()]);
        assert_eq!(aligned(&Matrix3::identity(), &n), None);
        assert_eq!(aligned(&r, &n), Some([false, true, false]));
        assert_eq!(aligned(&Matrix3::identity(), &basis(&[Vector3::z()])), Some([false, false, true]));
    }
}
