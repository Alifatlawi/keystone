//! Opening loads on the analysis mesh: the line loads along an opening's
//! edges ([`keystone_core::loads::OpeningLoad::edge_loads`]) become forces on
//! the mesh nodes along those edges (consistent with linear interpolation
//! between neighbouring nodes, exact for the piecewise linear line loads),
//! so they add up to q·A of the opening.

use super::loads::CaseLoads;
use super::prepared::Prepared;
use keystone_core::loads::OpeningLoad;
use keystone_core::message::ObjectRef as MsgRef;
use keystone_core::*;
use std::collections::BTreeSet;

impl Prepared<'_> {
    pub(crate) fn add_opening_load(&self, l: &OpeningLoad, factor: f64, out: &mut CaseLoads, warnings: &mut Vec<Message>, case: &str) {
        let m = self.model;
        let name = m.openings.get(l.opening).map_or("?", |o| o.name.as_str());
        if let Some(p) = l.problem(m) {
            warnings.push(Message::warning(format!("Case '{case}': a load on opening '{name}' is ignored: {p}")));
            return;
        }
        let areas = m.opening_areas(l.opening);
        if areas.is_empty() {
            warnings.push(
                Message::warning(format!("Case '{case}': the load on opening '{name}' is ignored because the opening cuts no area"))
                    .help("An opening load goes to the edges of the opening in the areas around it: place the opening in an area."),
            );
            return;
        }
        let e = l.edge_loads(m);
        if e.fell_back {
            warnings.push(Message::info(format!(
                "Case '{case}': opening '{name}' is not convex, so its load goes to the edges as the same load per length on every edge (q·A/P)"
            )));
        }
        // The analysis nodes of the areas the opening cuts.
        let nodes: BTreeSet<usize> = areas
            .iter()
            .filter_map(|a| self.area_index.get(a))
            .flat_map(|&k| self.area_shells[k].clone())
            .flat_map(|s| self.shell_joints[s].iter().copied())
            .collect();
        let corners = m.opening_points(l.opening).expect("checked by problem()");
        let n = corners.len();
        let tol = m.merge_tolerance().max(1e-9);
        let mut lost = 0.0;
        let mut total = 0.0;
        for k in 0..n {
            let (a, b) = (corners[k], corners[(k + 1) % n]);
            let len = distance(a, b);
            let d = [(b[0] - a[0]) / len, (b[1] - a[1]) / len, (b[2] - a[2]) / len];
            // Nodes on this edge with their distance from corner a.
            let mut on: Vec<(f64, usize)> = nodes
                .iter()
                .filter_map(|&j| {
                    let p = self.positions[j];
                    let v = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
                    let t = v[0] * d[0] + v[1] * d[1] + v[2] * d[2];
                    let off = [v[0] - t * d[0], v[1] - t * d[1], v[2] - t * d[2]];
                    let off = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
                    (off <= tol && t >= -tol && t <= len + tol).then_some((t.clamp(0.0, len), j))
                })
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            on.dedup_by(|x, y| (x.0 - y.0).abs() <= tol);
            // The line load along the edge, piecewise linear in t.
            let pieces: Vec<(f64, f64, f64, f64, [f64; 3])> = e
                .pieces
                .iter()
                .filter(|p| p.edge == k)
                .map(|p| {
                    let ta = distance(a, p.a);
                    (ta, ta + p.length(), p.wa * factor, p.wb * factor, p.dir)
                })
                .collect();
            let w_at = |t: f64| -> (f64, [f64; 3]) {
                for &(t0, t1, w0, w1, dir) in &pieces {
                    if t >= t0 - 1e-12 && t <= t1 + 1e-12 {
                        let r = if t1 > t0 { ((t - t0) / (t1 - t0)).clamp(0.0, 1.0) } else { 0.0 };
                        return (w0 + (w1 - w0) * r, dir);
                    }
                }
                (0.0, [0.0; 3])
            };
            let edge_total: f64 = pieces.iter().map(|p| 0.5 * (p.2 + p.3) * (p.1 - p.0)).sum();
            total += edge_total;
            if on.len() < 2 || on[0].0 > tol || on[on.len() - 1].0 < len - tol {
                lost += edge_total;
                continue;
            }
            // Between neighbouring nodes: ∫ w·N with N linear, by Simpson's
            // rule on each part where w is linear (exact for the quadratic).
            for w in on.windows(2) {
                let ((t0, j0), (t1, j1)) = (w[0], w[1]);
                let mut cuts = vec![t0, t1];
                cuts.extend(pieces.iter().flat_map(|p| [p.0, p.1]).filter(|&t| t > t0 && t < t1));
                cuts.sort_by(f64::total_cmp);
                let (mut f0, mut f1) = (0.0, 0.0);
                let mut dir = [0.0; 3];
                for c in cuts.windows(2) {
                    let (s0, s1) = (c[0], c[1]);
                    let h = s1 - s0;
                    if h <= 0.0 {
                        continue;
                    }
                    let mid = 0.5 * (s0 + s1);
                    // Inside each part: evaluate w just inside its ends.
                    let (wa, da) = w_at(s0 + 1e-12 * h);
                    let (wm, dm) = w_at(mid);
                    let (wb, _) = w_at(s1 - 1e-12 * h);
                    if da != [0.0; 3] {
                        dir = da;
                    } else if dm != [0.0; 3] {
                        dir = dm;
                    }
                    let n1 = |t: f64| (t - t0) / (t1 - t0);
                    f1 += h / 6.0 * (wa * n1(s0) + 4.0 * wm * n1(mid) + wb * n1(s1));
                    f0 += h / 6.0 * (wa * (1.0 - n1(s0)) + 4.0 * wm * (1.0 - n1(mid)) + wb * (1.0 - n1(s1)));
                }
                for c in 0..3 {
                    out.joint[j0][c] += f0 * dir[c];
                    out.joint[j1][c] += f1 * dir[c];
                }
            }
        }
        if lost.abs() > 1e-9 * total.abs().max(1e-12) {
            warnings.push(
                Message::warning(format!(
                    "Case '{case}': part of the load on opening '{name}' ({:.3} of {:.3} kN) is not applied: some of its edges have no mesh nodes",
                    lost / 1e3,
                    total / 1e3
                ))
                .object(MsgRef::Area(areas[0]))
                .help("Mesh the areas around the opening (Assign › Area mesh)."),
            );
        }
    }
}
