//! Free loads on the analysis mesh.
//!
//! A free load (`keystone_core::FreeLoad`) is projected onto its target
//! areas and integrated over each area's shell elements with the elements'
//! own shape functions (bilinear on quadrilaterals, linear on triangles):
//! the part of the load over an element is found by clipping the load
//! against the element (two triangles for a quadrilateral) and integrated
//! with a degree-5 rule; line loads are cut at the element edges and
//! integrated with a three-point Gauss rule; a concentrated load goes to
//! the nodes of the element containing it by the shape functions at its
//! point. The results are consistent nodal forces per element
//! (`ShellLoads::forces`), so section forces, reactions and cuts treat them
//! like any element load. Since the shape functions sum to one and
//! reproduce the coordinates, the applied force and its moment are exact
//! whatever the mesh.

use super::loads::CaseLoads;
use super::prepared::Prepared;
use keystone_core::polygon::{self, P2, P3};
use keystone_core::message::ObjectRef;
use keystone_core::{EDGE_ON, FreeFrame, FreeLoad, FreeShape, FreeTarget, Message, ccw};

/// One shell element projected on a free load's plane.
struct ElementView {
    shell: usize,
    /// Corner coordinates in the load plane (3 or 4).
    uv: Vec<P2>,
    /// Corner positions in space.
    xyz: Vec<P3>,
    /// The element's unit normal (local 3).
    normal: P3,
    /// |n·w| with the projection axis.
    cos: f64,
}

/// The element's shape functions at plane point `q` (triangles: the
/// barycentric coordinates, which are the folded shape functions of the
/// collapsed quadrilateral; quadrilaterals: the bilinear functions at the
/// natural coordinates found by Newton's method).
fn shape_at(uv: &[P2], q: P2) -> [f64; 4] {
    if uv.len() == 3 {
        let d = (uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1]) - (uv[2][0] - uv[0][0]) * (uv[1][1] - uv[0][1]);
        let l1 = ((q[0] - uv[0][0]) * (uv[2][1] - uv[0][1]) - (uv[2][0] - uv[0][0]) * (q[1] - uv[0][1])) / d;
        let l2 = ((uv[1][0] - uv[0][0]) * (q[1] - uv[0][1]) - (q[0] - uv[0][0]) * (uv[1][1] - uv[0][1])) / d;
        return [1.0 - l1 - l2, l1, l2, 0.0];
    }
    let n = |xi: f64, eta: f64| {
        [(1.0 - xi) * (1.0 - eta) / 4.0, (1.0 + xi) * (1.0 - eta) / 4.0, (1.0 + xi) * (1.0 + eta) / 4.0, (1.0 - xi) * (1.0 + eta) / 4.0]
    };
    let (mut xi, mut eta) = (0.0, 0.0);
    let size = (uv[2][0] - uv[0][0]).hypot(uv[2][1] - uv[0][1]).max((uv[3][0] - uv[1][0]).hypot(uv[3][1] - uv[1][1]));
    for _ in 0..30 {
        let s = n(xi, eta);
        let x: [f64; 2] = std::array::from_fn(|k| (0..4).map(|c| s[c] * uv[c][k]).sum());
        let r = [x[0] - q[0], x[1] - q[1]];
        if r[0].hypot(r[1]) <= 1e-13 * size {
            break;
        }
        let dxi = [-(1.0 - eta) / 4.0, (1.0 - eta) / 4.0, (1.0 + eta) / 4.0, -(1.0 + eta) / 4.0];
        let deta = [-(1.0 - xi) / 4.0, -(1.0 + xi) / 4.0, (1.0 + xi) / 4.0, (1.0 - xi) / 4.0];
        let j: [[f64; 2]; 2] = std::array::from_fn(|k| [(0..4).map(|c| dxi[c] * uv[c][k]).sum(), (0..4).map(|c| deta[c] * uv[c][k]).sum()]);
        let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
        if det.abs() <= f64::MIN_POSITIVE {
            break;
        }
        xi -= (j[1][1] * r[0] - j[0][1] * r[1]) / det;
        eta -= (-j[1][0] * r[0] + j[0][0] * r[1]) / det;
    }
    n(xi, eta)
}

/// Derivatives (∂N/∂x, ∂N/∂y) of the element's shape functions at point
/// `q`, corners `xy` in the element's plane (3 or 4).
fn shape_gradient(xy: &[P2], q: P2) -> ([f64; 4], [f64; 4]) {
    if xy.len() == 3 {
        let d = (xy[1][0] - xy[0][0]) * (xy[2][1] - xy[0][1]) - (xy[2][0] - xy[0][0]) * (xy[1][1] - xy[0][1]);
        let dx = [(xy[1][1] - xy[2][1]) / d, (xy[2][1] - xy[0][1]) / d, (xy[0][1] - xy[1][1]) / d, 0.0];
        let dy = [(xy[2][0] - xy[1][0]) / d, (xy[0][0] - xy[2][0]) / d, (xy[1][0] - xy[0][0]) / d, 0.0];
        return (dx, dy);
    }
    // Natural coordinates of q (the bilinear functions there), then J⁻¹.
    let n = shape_at(xy, q);
    let xi = n[1] + n[2] - n[0] - n[3];
    let eta = n[2] + n[3] - n[0] - n[1];
    let dxi = [-(1.0 - eta) / 4.0, (1.0 - eta) / 4.0, (1.0 + eta) / 4.0, -(1.0 + eta) / 4.0];
    let deta = [-(1.0 - xi) / 4.0, -(1.0 + xi) / 4.0, (1.0 + xi) / 4.0, (1.0 - xi) / 4.0];
    let j: [[f64; 2]; 2] = std::array::from_fn(|k| [(0..4).map(|c| dxi[c] * xy[c][k]).sum(), (0..4).map(|c| deta[c] * xy[c][k]).sum()]);
    let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
    let mut dx = [0.0; 4];
    let mut dy = [0.0; 4];
    for c in 0..4 {
        dx[c] = (j[1][1] * dxi[c] - j[1][0] * deta[c]) / det;
        dy[c] = (-j[1][0] * dxi[c] + j[0][0] * deta[c]) / det;
    }
    (dx, dy)
}

fn contains(uv: &[P2], q: P2, tol: f64) -> bool {
    polygon::inside(q, uv) || polygon::boundary_distance(q, uv) <= tol
}

fn lift(view: &ElementView, n: &[f64; 4]) -> P3 {
    std::array::from_fn(|k| (0..view.xyz.len()).map(|c| n[c] * view.xyz[c][k]).sum())
}

impl<'a> Prepared<'a> {
    /// The shell elements of the target area, projected on the load's plane
    /// (elements edge-on to the projection are left out).
    fn element_views(&self, load: &FreeLoad, target: &FreeTarget) -> Vec<ElementView> {
        let Some(&o) = self.area_index.get(&target.area) else { return Vec::new() };
        let w = load.plane.axes()[2];
        let frame = &target.frame;
        self.area_shells[o]
            .clone()
            .filter_map(|s| {
                let rot = &self.shells[s].rot;
                let normal = [rot[(2, 0)], rot[(2, 1)], rot[(2, 2)]];
                let cos = frame.local_vector(normal)[w].abs();
                if cos < EDGE_ON {
                    return None;
                }
                let xyz: Vec<P3> = self.shell_joints[s].iter().map(|&j| self.positions[j]).collect();
                let uv = xyz.iter().map(|&p| frame.to2(p)).collect();
                Some(ElementView { shell: s, uv, xyz, normal, cos })
            })
            .collect()
    }

    /// A concentrated moment at plane point `q` of an element: the part
    /// about the element's normal as a couple of in-plane nodal forces
    /// F_c = ½·M·(−∂N_c/∂y, ∂N_c/∂x) (the virtual work of M on the in-plane
    /// rotation ½(∂v/∂x − ∂u/∂y) of the membrane field: Σ F = 0 and the
    /// moment is exactly M), the part about axes in the plane on the nodal
    /// rotations by the shape functions (the plate's rotation field). The
    /// drilling rotation, which has only a small fictitious stiffness, takes
    /// nothing.
    fn add_free_moment(&self, view: &ElementView, q: P2, load: &FreeLoad, frame: &FreeFrame, factor: f64, out: &mut CaseLoads) {
        let shell = &self.shells[view.shell];
        let rot = &shell.rot;
        let e = |r: usize| [rot[(r, 0)], rot[(r, 1)], rot[(r, 2)]];
        let (e1, e2, n) = (e(0), e(1), e(2));
        let m = load.moment_vector(frame, n).map(|c| c * factor);
        let mn = m[0] * n[0] + m[1] * n[1] + m[2] * n[2];
        let shape = shape_at(&view.uv, q);
        let point = lift(view, &shape);
        // Element corners in local axes, relative to the point.
        let local: Vec<P2> = view
            .xyz
            .iter()
            .map(|p| {
                let d = [p[0] - point[0], p[1] - point[1], p[2] - point[2]];
                [d[0] * e1[0] + d[1] * e1[1] + d[2] * e1[2], d[0] * e2[0] + d[1] * e2[1] + d[2] * e2[2]]
            })
            .collect();
        let (dx, dy) = shape_gradient(&local, [0.0, 0.0]);
        let loads = &mut out.shells[view.shell];
        for c in 0..view.uv.len() {
            let (fx, fy) = (-0.5 * mn * dy[c], 0.5 * mn * dx[c]);
            for k in 0..3 {
                loads.forces[c][k] += fx * e1[k] + fy * e2[k];
                loads.moments[c][k] += shape[c] * (m[k] - mn * n[k]);
            }
        }
    }

    /// Adds free load number `index` (times `factor`) to the case loads.
    pub(crate) fn add_free_load(&self, index: usize, load: &FreeLoad, factor: f64, out: &mut CaseLoads, warnings: &mut Vec<Message>, case: &str) {
        // A load only on floor load areas is carried to the beams by the
        // floor load generator, not here.
        if !load.acts_on_areas() {
            return;
        }
        let name = format!("free load {} ({})", index + 1, load.type_label().to_lowercase());
        if let Some(p) = load.problem() {
            warnings.push(Message::warning(format!("Case '{case}': {name} is ignored: {p}")).help("Correct it in Assign › Free loads…"));
            return;
        }
        let tol = self.model.merge_tolerance();
        let targets = load.targets(self.model);
        let objects: Vec<ObjectRef> = targets.iter().map(|t| ObjectRef::Area(t.area)).collect();
        let frame = load.frame(self.model);
        let mut add = |view: &ElementView, n: &[f64; 4], magnitude: f64| {
            let g = load.force_direction(&frame, view.normal);
            let forces = &mut out.shells[view.shell].forces;
            for c in 0..view.uv.len() {
                for d in 0..3 {
                    forces[c][d] += n[c] * magnitude * factor * g[d];
                }
            }
        };
        // `none`: the load reaches no area; `lost`: a part found no element.
        let (mut none, mut lost) = (false, false);
        match &load.shape {
            FreeShape::Point { at } if load.is_moment() => {
                let hits = load.point_hits(&targets, tol);
                for &k in &hits {
                    let views = self.element_views(load, &targets[k]);
                    match views.iter().find(|v| contains(&v.uv, *at, tol)) {
                        Some(v) => self.add_free_moment(v, *at, load, &frame, factor, out),
                        None => lost = true,
                    }
                }
                none = hits.is_empty();
            }
            FreeShape::Point { at } => {
                let hits = load.point_hits(&targets, tol);
                for &k in &hits {
                    let views = self.element_views(load, &targets[k]);
                    match views.iter().find(|v| contains(&v.uv, *at, tol)) {
                        Some(v) => add(v, &shape_at(&v.uv, *at), load.values[0]),
                        None => lost = true,
                    }
                }
                none = hits.is_empty();
            }
            FreeShape::Line { from, to } => {
                let (from, to) = (*from, *to);
                let dir = [to[0] - from[0], to[1] - from[1]];
                let len = dir[0].hypot(dir[1]);
                let pieces = load.line_pieces(&targets, tol);
                let mut on = 0.0;
                for &(k, t0, t1) in &pieces {
                    let views = self.element_views(load, &targets[k]);
                    // Cut the piece at every element edge it crosses.
                    let mut ts = vec![t0, t1];
                    for v in &views {
                        let m = v.uv.len();
                        for e in 0..m {
                            if let Some((t, _)) = polygon::segment_intersection(from, to, v.uv[e], v.uv[(e + 1) % m]) {
                                if t > t0 && t < t1 {
                                    ts.push(t);
                                }
                            }
                        }
                    }
                    ts.sort_by(f64::total_cmp);
                    for w in ts.windows(2) {
                        let (a, b) = (w[0], w[1]);
                        if (b - a) * len <= 1e-9 * len.max(1.0) {
                            continue;
                        }
                        let mid = [from[0] + dir[0] * 0.5 * (a + b), from[1] + dir[1] * 0.5 * (a + b)];
                        let Some(v) = views.iter().find(|v| contains(&v.uv, mid, tol)) else {
                            lost = true;
                            continue;
                        };
                        on += (b - a) * len;
                        // Per true length: the piece's length on the element over its projection.
                        let scale = if load.projected {
                            1.0
                        } else {
                            let pa = [from[0] + dir[0] * a, from[1] + dir[1] * a];
                            let pb = [from[0] + dir[0] * b, from[1] + dir[1] * b];
                            let (xa, xb) = (lift(v, &shape_at(&v.uv, pa)), lift(v, &shape_at(&v.uv, pb)));
                            let l3 = ((xb[0] - xa[0]).powi(2) + (xb[1] - xa[1]).powi(2) + (xb[2] - xa[2]).powi(2)).sqrt();
                            l3 / ((b - a) * len)
                        };
                        for (q, w) in load.line_samples(a, b) {
                            add(v, &shape_at(&v.uv, q), w * scale);
                        }
                    }
                }
                if on < len * (1.0 - 1e-9) && !pieces.is_empty() {
                    warnings.push(
                        Message::info(format!("Case '{case}': {:.1} % of the length of {name} lies off the loaded areas and is not applied", 100.0 * (1.0 - on / len)))
                            .objects(objects.clone()),
                    );
                }
                none = pieces.is_empty();
            }
            _ => {
                let mut covered = 0.0;
                for t in &targets {
                    for v in self.element_views(load, t) {
                        let scale = if load.projected { 1.0 } else { 1.0 / v.cos };
                        let tris: Vec<Vec<P2>> = if v.uv.len() == 3 {
                            vec![ccw(&v.uv)]
                        } else {
                            vec![ccw(&[v.uv[0], v.uv[1], v.uv[2]]), ccw(&[v.uv[0], v.uv[2], v.uv[3]])]
                        };
                        for tri in tris {
                            let (samples, area) = load.surface_samples(&tri);
                            covered += area;
                            for (q, w) in samples {
                                add(&v, &shape_at(&v.uv, q), w * scale);
                            }
                        }
                    }
                }
                let whole = load.plane_area();
                if covered <= 1e-12 * whole.max(1e-12) {
                    none = true;
                } else if covered > whole * (1.0 + 1e-6) {
                    warnings.push(
                        Message::warning(format!(
                            "Case '{case}': {name} lands on areas that overlap in its projection ({:.0} % of its area is loaded more than once)",
                            100.0 * (covered / whole - 1.0)
                        ))
                        .objects(objects.clone())
                        .help("List the areas it acts on, or limit its range along the projection axis (Assign › Free loads…)."),
                    );
                } else if covered < whole * (1.0 - 1e-6) {
                    warnings.push(
                        Message::info(format!("Case '{case}': {:.1} % of the area of {name} lies off the loaded areas and is not applied", 100.0 * (1.0 - covered / whole)))
                            .objects(objects.clone()),
                    );
                }
            }
        }
        if none {
            warnings.push(
                Message::warning(format!("Case '{case}': {name} acts on no area (its projection misses the areas it may load)"))
                    .help("Check its position, plane and listed areas (Assign › Free loads…)."),
            );
        } else if lost {
            warnings.push(Message::warning(format!("Case '{case}': part of {name} found no element and is not applied")).objects(objects));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_functions_reproduce_the_point() {
        let quad = [[0.0, 0.0], [3.0, 0.2], [2.5, 2.0], [-0.3, 1.5]];
        let q = [1.1, 0.9];
        let n = shape_at(&quad, q);
        assert!((n.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        for k in 0..2 {
            assert!(((0..4).map(|c| n[c] * quad[c][k]).sum::<f64>() - q[k]).abs() < 1e-12);
        }
        let tri = [[0.0, 0.0], [2.0, 0.0], [0.0, 1.0]];
        let n = shape_at(&tri, [0.5, 0.25]);
        assert!((n[0] - 0.5).abs() < 1e-12 && (n[1] - 0.25).abs() < 1e-12 && (n[2] - 0.25).abs() < 1e-12);
    }
}
