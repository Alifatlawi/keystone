//! Openings in floor load areas: only the area outside the openings is
//! distributed.
//!
//! The part of a load area under openings ([`keystone_core::Opening`] in
//! its plane) is cut into triangles. Each method then takes away exactly
//! what those triangles would have sent to each side:
//! * *two-way*: a point loads the side whose bisector region holds it at the
//!   foot of its perpendicular, so side `k` loses, at `s`, the length of the
//!   opening's chord across its region along the normal (piecewise linear,
//!   exact);
//! * *one-way*: a strip loses the opening's chord, shared between its two
//!   ends by the lever rule (the strip spans between them), sampled at four
//!   points between breakpoints (the sum of both ends is exact);
//! * *tributary*: the opening's pieces in each sampling cell are deposited
//!   with a negative sign (totals exact, shape within a cell).
//!
//! The pieces of each side are then summed into one piecewise linear load.
//! The total of a load area is its area less the openings (tested).

use super::geometry::*;
use super::layout::Layout;
use super::methods::{Field, Piece, SideLoads};
use keystone_core::Model;

/// The part of a load area under openings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Excluded {
    /// Triangles in the layout's plane coordinates.
    pub triangles: Vec<[V2; 3]>,
    /// Their area, m².
    pub area: f64,
    /// Names of the openings involved.
    pub names: Vec<String>,
}

/// The openings over `layout` (corners in its plane, overlapping it).
pub fn excluded(model: &Model, layout: &Layout) -> Excluded {
    if model.openings.is_empty() {
        return Excluded::default();
    }
    let ptol = layout.tol.max(1e-6 * layout.size);
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &layout.poly {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let mut polys: Vec<Vec<V2>> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (id, o) in model.openings.iter() {
        let Some(pts) = model.opening_points(id) else { continue };
        if pts.len() < 3 || pts.iter().any(|p| layout.plane.offset(*p).abs() > ptol) {
            continue;
        }
        let q: Vec<V2> = pts.iter().map(|p| layout.plane.to_2d(*p)).collect();
        let outside = (0..2).any(|k| q.iter().all(|p| p[k] >= hi[k] - layout.tol) || q.iter().all(|p| p[k] <= lo[k] + layout.tol));
        if !outside {
            polys.push(q);
            names.push(o.name.clone());
        }
    }
    if polys.is_empty() {
        return Excluded::default();
    }
    let mut out = Excluded::default();
    let mut used = vec![false; polys.len()];
    for (region, covered) in keystone_solver::polygons::split(&layout.poly, &polys, layout.tol) {
        if covered.is_empty() {
            continue;
        }
        let a = region.area();
        if a <= layout.tol * layout.tol {
            continue;
        }
        for &c in &covered {
            used[c] = true;
        }
        out.area += a;
        out.triangles.extend(keystone_solver::polygons::triangulate(&region));
    }
    out.names = names.into_iter().zip(used).filter(|(_, u)| *u).map(|(n, _)| n).collect();
    out
}

/// Clips `poly` to the convex polygon `clipper` (either orientation).
pub fn clip_convex(poly: &[V2], clipper: &[V2]) -> Vec<V2> {
    let s = if signed_area(clipper) >= 0.0 { 1.0 } else { -1.0 };
    let n = clipper.len();
    let mut out = poly.to_vec();
    for k in 0..n {
        let (a, b) = (clipper[k], clipper[(k + 1) % n]);
        out = clip(&out, |p| -s * cross2(sub2(b, a), sub2(p, a)));
        if out.len() < 3 {
            return Vec::new();
        }
    }
    out
}

/// Breakpoints of a convex polygon along `axis` (sorted, deduplicated) and,
/// at each, the range of `across` on the polygon's cut there.
fn cuts(poly: &[V2], axis: impl Fn(V2) -> f64, across: impl Fn(V2) -> f64, eps: f64) -> Vec<(f64, f64, f64)> {
    let mut xs: Vec<f64> = poly.iter().map(|p| axis(*p)).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= eps);
    let n = poly.len();
    xs.into_iter()
        .map(|x| {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for k in 0..n {
                let (p, q) = (poly[k], poly[(k + 1) % n]);
                let (ap, aq) = (axis(p), axis(q));
                if (ap - x).abs() <= eps {
                    lo = lo.min(across(p));
                    hi = hi.max(across(p));
                }
                if (ap < x - eps && aq > x + eps) || (ap > x + eps && aq < x - eps) {
                    let c = across(lerp2(p, q, (x - ap) / (aq - ap)));
                    lo = lo.min(c);
                    hi = hi.max(c);
                }
            }
            if lo > hi { (x, 0.0, 0.0) } else { (x, lo, hi) }
        })
        .collect()
}

/// Two-way: what the excluded triangles take from each side.
pub fn two_way_minus(layout: &Layout, faces: &[Vec<V2>], ex: &Excluded, field: Option<&Field>) -> SideLoads {
    let mut out = SideLoads { pieces: vec![Vec::new(); layout.sides.len()], regions: Vec::new() };
    let eps = 1e-12 * layout.size.max(1.0);
    for (k, side) in layout.sides.iter().enumerate() {
        if faces[k].len() < 3 {
            continue;
        }
        for t in &ex.triangles {
            let c = clip_convex(t, &faces[k]);
            if c.len() < 3 || signed_area(&c).abs() <= eps * eps {
                continue;
            }
            let cs = cuts(&c, |p| side.s(p), |p| side.t(p), eps);
            for w in cs.windows(2) {
                let ((s0, a0, b0), (s1, a1, b1)) = (w[0], w[1]);
                match field {
                    None => out.pieces[k].push(Piece::new(s0, -(b0 - a0), s1, -(b1 - a1))),
                    Some(f) => {
                        // The chord [a, b] along the normal, weighted by the pressure at its middle.
                        let q = |s: f64, a: f64, b: f64| {
                            let foot = side.point(s);
                            let t = 0.5 * (a + b);
                            -(b - a) * f.at([foot[0] + side.inward[0] * t, foot[1] + side.inward[1] * t])
                        };
                        let (sm, am, bm) = (0.5 * (s0 + s1), 0.5 * (a0 + a1), 0.5 * (b0 + b1));
                        out.pieces[k].push(Piece::quad(s0, q(s0, a0, b0), q(sm, am, bm), s1, q(s1, a1, b1)));
                    }
                }
            }
        }
    }
    out
}

/// One-way along unit `w`: what the excluded triangles take from the two
/// ends of each strip (lever rule).
pub fn one_way_minus(layout: &Layout, w: V2, ex: &Excluded, field: Option<&Field>) -> SideLoads {
    let nw = [-w[1], w[0]];
    let sides = &layout.sides;
    let mut out = SideLoads { pieces: vec![Vec::new(); sides.len()], regions: Vec::new() };
    let eps = 1e-12 * layout.size.max(1.0);
    let t_of = |p: V2| dot2(p, nw);
    let u_of = |p: V2| dot2(p, w);
    let at = |k: usize, t: f64| {
        let s = &sides[k];
        let (ta, tb) = (t_of(s.a), t_of(s.b));
        lerp2(s.a, s.b, (t - ta) / (tb - ta))
    };
    let mut cut_ts: Vec<f64> = layout.poly.iter().map(|p| t_of(*p)).collect();
    for t in &ex.triangles {
        cut_ts.extend(t.iter().map(|p| t_of(*p)));
    }
    cut_ts.sort_by(f64::total_cmp);
    cut_ts.dedup_by(|a, b| (*a - *b).abs() <= eps);
    for w2 in cut_ts.windows(2) {
        let (t0, t1) = (w2[0], w2[1]);
        if t1 - t0 <= eps {
            continue;
        }
        let tm = 0.5 * (t0 + t1);
        let mut hits: Vec<(f64, usize)> = sides
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let (ta, tb) = (t_of(s.a), t_of(s.b));
                ta.min(tb) < tm && tm < ta.max(tb)
            })
            .map(|(k, _)| (u_of(at(k, tm)), k))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in hits.chunks_exact(2) {
            let (k1, k2) = (pair[0].1, pair[1].1);
            let quad = [at(k1, t0), at(k1, t1), at(k2, t1), at(k2, t0)];
            let (f1, f2) = (dot2(sides[k1].dir, nw).abs(), dot2(sides[k2].dir, nw).abs());
            for tri in &ex.triangles {
                let c = clip_convex(tri, &quad);
                if c.len() < 3 || signed_area(&c).abs() <= eps * eps {
                    continue;
                }
                // Within the strip the chord [u0, u1] is linear in t between
                // the corners of `c`; the shares are sampled between them.
                let cs = cuts(&c, t_of, u_of, eps);
                let chord = |t: f64| -> (f64, f64) {
                    let i = cs.partition_point(|x| x.0 < t).clamp(1, cs.len() - 1);
                    let (a, b) = (cs[i - 1], cs[i]);
                    let r = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
                    (a.1 + (b.1 - a.1) * r, a.2 + (b.2 - a.2) * r)
                };
                let shares = |t: f64| -> (f64, f64) {
                    let (u0, u1) = chord(t);
                    let (e1, e2) = (u_of(at(k1, t)), u_of(at(k2, t)));
                    let c = (e2 - e1).max(1e-300);
                    let Some(f) = field else {
                        let to2 = (((u1 - e1).powi(2) - (u0 - e1).powi(2)) / (2.0 * c)).clamp(0.0, (u1 - u0).max(0.0));
                        return ((u1 - u0).max(0.0) - to2, to2);
                    };
                    // ∫ p(u)·(u − e1)/c du and ∫ p(u) du over the chord by
                    // Simpson's rule (exact: p is linear along the strip).
                    if u1 <= u0 {
                        return (0.0, 0.0);
                    }
                    let base = at(k1, t);
                    let p = |u: f64| f.at([base[0] + w[0] * (u - e1), base[1] + w[1] * (u - e1)]);
                    let um = 0.5 * (u0 + u1);
                    let h = (u1 - u0) / 6.0;
                    let total = h * (p(u0) + 4.0 * p(um) + p(u1));
                    let lever = |u: f64| ((u - e1) / c).clamp(0.0, 1.0);
                    let to2 = h * (p(u0) * lever(u0) + 4.0 * p(um) * lever(um) + p(u1) * lever(u1));
                    (total - to2, to2)
                };
                for wc in cs.windows(2) {
                    let (a, b) = (wc[0].0, wc[1].0);
                    const SUB: usize = 4;
                    for i in 0..SUB {
                        let (ta, tb) = (a + (b - a) * i as f64 / SUB as f64, a + (b - a) * (i + 1) as f64 / SUB as f64);
                        let (sa, sb) = (shares(ta), shares(tb));
                        let s1 = &sides[k1];
                        let s2 = &sides[k2];
                        if field.is_none() {
                            out.pieces[k1].push(Piece::new(s1.s(at(k1, ta)), -sa.0 * f1, s1.s(at(k1, tb)), -sb.0 * f1));
                            out.pieces[k2].push(Piece::new(s2.s(at(k2, ta)), -sa.1 * f2, s2.s(at(k2, tb)), -sb.1 * f2));
                        } else {
                            let sm = shares(0.5 * (ta + tb));
                            out.pieces[k1].push(Piece::quad(s1.s(at(k1, ta)), -sa.0 * f1, -sm.0 * f1, s1.s(at(k1, tb)), -sb.0 * f1));
                            out.pieces[k2].push(Piece::quad(s2.s(at(k2, ta)), -sa.1 * f2, -sm.1 * f2, s2.s(at(k2, tb)), -sb.1 * f2));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Sums overlapping pieces into one piecewise linear load (sorted, no
/// overlaps, zero stretches dropped).
pub fn normalize(pieces: &[Piece], length: f64) -> Vec<Piece> {
    if pieces.is_empty() {
        return Vec::new();
    }
    let eps = 1e-12 * length.max(1.0);
    let mut xs: Vec<f64> = pieces.iter().flat_map(|p| [p.s0, p.s1]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= eps);
    let scale = pieces.iter().map(|p| p.q0.abs().max(p.q1.abs())).fold(0.0, f64::max);
    let small = |q: f64| if q.abs() <= 1e-9 * scale { 0.0 } else { q };
    let mut out = Vec::new();
    for w in xs.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b - a <= eps {
            continue;
        }
        let m = 0.5 * (a + b);
        let (mut q0, mut q1, mut qm, mut curved) = (0.0, 0.0, 0.0, false);
        for p in pieces.iter().filter(|p| p.s0 <= m && m <= p.s1 && p.s1 > p.s0) {
            q0 += p.at(a);
            q1 += p.at(b);
            qm += p.at(m);
            curved |= p.b != 0.0;
        }
        let (q0, q1) = (small(q0), small(q1));
        if curved {
            let qm = small(qm);
            if q0 != 0.0 || q1 != 0.0 || qm != 0.0 {
                out.push(Piece::quad(a, q0, qm, b, q1));
            }
        } else if q0 != 0.0 || q1 != 0.0 {
            out.push(Piece { s0: a, s1: b, q0, q1, b: 0.0 });
        }
    }
    out
}
