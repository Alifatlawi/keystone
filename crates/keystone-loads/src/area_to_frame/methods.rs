//! The three distribution methods. Each takes the layout of a load area and
//! returns, per side, the line load for a unit pressure as linear pieces
//! along the side (force per length per unit pressure = metres), plus the
//! tributary regions for display. The integral of every side's load is the
//! area that goes to it; together they add up to the area of the polygon.
//!
//! **Non-uniform pressures** ([`Field`]: linear over the plane, RFEM's
//! linear surface load). Every method is linear in the pressure, so the
//! side loads of a field are found by weighting what each point of the area
//! sends to a side with the pressure there:
//! * one-way: a strip from end A to end B under a pressure linear along it
//!   sends `c·(2pA + pB)/6` to A and `c·(pA + 2pB)/6` to B (simple span);
//! * two-way: the perpendicular of height `h` over a side point carries
//!   `h·p(mid-height)` (exact for a linear `p`);
//! * tributary: each sampling cell deposits `area × p(centroid)` (the exact
//!   integral of a linear `p` over the cell).
//!
//! The side loads are then quadratic along a side (a linear height times a
//! linear pressure): a [`Piece`] carries the quadratic as its end values
//! plus the "bubble" `b` (the value at mid-length less the mean of the end
//! values). A uniform pressure uses exactly the previous linear arithmetic
//! (`b = 0`), so its results are unchanged.

use super::geometry::*;
use super::layout::{Layout, Side};

/// A pressure linear in the plane of a load area: `p = c + g·x` for plane
/// coordinates `x`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub c: f64,
    pub g: V2,
}

impl Field {
    pub fn at(&self, p: V2) -> f64 {
        self.c + self.g[0] * p[0] + self.g[1] * p[1]
    }
}

/// A piece of line load on a side, from `s0` to `s1` (s0 < s1): linear from
/// `q0` to `q1` plus a parabola `b·4r(1 − r)` (`r` the relative position;
/// `b = 0` for linear pieces), per unit pressure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub s0: f64,
    pub s1: f64,
    pub q0: f64,
    pub q1: f64,
    /// Value at mid-length less the mean of `q0` and `q1` (0: linear).
    pub b: f64,
}

impl Piece {
    pub fn new(s0: f64, q0: f64, s1: f64, q1: f64) -> Self {
        if s0 <= s1 { Self { s0, s1, q0, q1, b: 0.0 } } else { Self { s0: s1, s1: s0, q0: q1, q1: q0, b: 0.0 } }
    }

    /// A quadratic piece through `q0` at `s0`, `qm` at mid-length and `q1`
    /// at `s1`.
    pub fn quad(s0: f64, q0: f64, qm: f64, s1: f64, q1: f64) -> Self {
        let b = qm - 0.5 * (q0 + q1);
        if s0 <= s1 { Self { s0, s1, q0, q1, b } } else { Self { s0: s1, s1: s0, q0: q1, q1: q0, b } }
    }

    pub fn at(&self, s: f64) -> f64 {
        let lin = if self.s1 > self.s0 { self.q0 + (self.q1 - self.q0) * (s - self.s0) / (self.s1 - self.s0) } else { self.q0 };
        if self.b == 0.0 || self.s1 <= self.s0 {
            return lin;
        }
        let r = (s - self.s0) / (self.s1 - self.s0);
        lin + self.b * 4.0 * r * (1.0 - r)
    }

    /// The part between `a` and `b`.
    pub fn clipped(&self, a: f64, b: f64) -> Option<Self> {
        let (s0, s1) = (self.s0.max(a), self.s1.min(b));
        if s1 <= s0 {
            return None;
        }
        if self.b == 0.0 {
            return Some(Self { s0, s1, q0: self.at(s0), q1: self.at(s1), b: 0.0 });
        }
        Some(Self::quad(s0, self.at(s0), self.at(0.5 * (s0 + s1)), s1, self.at(s1)))
    }

    pub fn integral(&self) -> f64 {
        let lin = 0.5 * (self.q0 + self.q1) * (self.s1 - self.s0);
        if self.b == 0.0 { lin } else { lin + 2.0 / 3.0 * self.b * (self.s1 - self.s0) }
    }

    /// First moment `∫ (s − s0)·q ds` (Simpson's rule, exact for the cubic integrand).
    pub fn moment(&self) -> f64 {
        let l = self.s1 - self.s0;
        let qm = 0.5 * (self.q0 + self.q1) + self.b;
        l * l / 6.0 * (2.0 * qm + self.q1)
    }

    /// The piece as `n` linear pieces, each with the same force and first
    /// moment as the quadratic over its length (so the reactions and the
    /// bending moments at the piece ends of a member carrying it are exact).
    pub fn linear_parts(&self, n: usize) -> Vec<Piece> {
        if self.b == 0.0 {
            return vec![*self];
        }
        let n = n.max(1);
        let h = (self.s1 - self.s0) / n as f64;
        (0..n)
            .map(|k| {
                let (a, c) = (self.s0 + k as f64 * h, self.s0 + (k + 1) as f64 * h);
                let part = Self::quad(a, self.at(a), self.at(0.5 * (a + c)), c, self.at(c));
                let (f, m) = (part.integral(), part.moment());
                // ∫q = h(w0 + w1)/2, ∫(s − a)q = h²(w0 + 2w1)/6.
                let w1 = 6.0 * m / (h * h) - 2.0 * f / h;
                let w0 = 2.0 * f / h - w1;
                Piece::new(a, w0, c, w1)
            })
            .collect()
    }

    /// How many linear parts keep the statically equivalent shape within
    /// about 1 % of the piece's largest value (at most 16).
    pub fn parts_needed(&self) -> usize {
        if self.b == 0.0 {
            return 1;
        }
        let peak = self.q0.abs().max(self.q1.abs()).max((0.5 * (self.q0 + self.q1) + self.b).abs()).max(1e-300);
        // A parabola of bubble b over a part 1/n long deviates from its
        // statically equivalent line by at most (2/3)·b/n².
        ((2.0 / 3.0 * self.b.abs() / (0.01 * peak)).sqrt().ceil() as usize).clamp(1, 16)
    }
}

/// A region of the area whose load goes to side `side` near `s` (for
/// display; its receiver is the stretch of the side that contains `s`).
#[derive(Debug, Clone, PartialEq)]
pub struct RawRegion {
    pub polygon: Vec<V2>,
    pub side: usize,
    pub s: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SideLoads {
    /// Per side, sorted by `s0`.
    pub pieces: Vec<Vec<Piece>>,
    pub regions: Vec<RawRegion>,
}

impl SideLoads {
    fn new(n: usize) -> Self {
        Self { pieces: vec![Vec::new(); n], regions: Vec::new() }
    }

    fn finish(mut self) -> Self {
        for p in &mut self.pieces {
            p.sort_by(|a, b| a.s0.total_cmp(&b.s0));
        }
        self
    }

    /// Total of all sides (equals the polygon area).
    pub fn total(&self) -> f64 {
        self.pieces.iter().flatten().map(Piece::integral).sum()
    }
}

/// Splits a region over the stretches of its side by lines perpendicular to
/// the side, so each part has one receiver.
fn split_by_stretches(side: &Side, k: usize, poly: Vec<V2>, out: &mut Vec<RawRegion>) {
    for st in &side.stretches {
        let part = clip(&clip(&poly, |p| side.s(p) - st.s1), |p| st.s0 - side.s(p));
        if area_centroid(&part).0.abs() > 0.0 {
            out.push(RawRegion { polygon: part, side: k, s: 0.5 * (st.s0 + st.s1) });
        }
    }
}

/// One-way: strips parallel to the span direction `w` (unit, in the plane's
/// 2D axes); each strip's load goes half to each of its ends.
///
/// The strips are cut at every corner (and stretch end) across the span,
/// so between two cuts each strip runs between the same two sides and its
/// length varies linearly: the line load on a side, `q = p·c/2·|d·n|` (`c`
/// the strip length, `d` the side direction, `n` the unit normal of the
/// span), is linear on each piece and the pieces integrate to the area
/// exactly. Concave cells are handled the same way (a line across the span
/// can cut the cell into several strips).
pub fn one_way(layout: &Layout, w: V2, field: Option<&Field>) -> SideLoads {
    let nw = [-w[1], w[0]];
    let sides = &layout.sides;
    let mut out = SideLoads::new(sides.len());
    // Cuts across the span.
    let mut cuts: Vec<f64> = layout.poly.iter().map(|p| dot2(*p, nw)).collect();
    for side in sides {
        for st in &side.stretches {
            cuts.push(dot2(side.point(st.s0), nw));
        }
    }
    cuts.sort_by(f64::total_cmp);
    let eps = 1e-12 * layout.size.max(1.0);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= eps);
    // Side k as functions of t: the point (and side coordinate) where the
    // line t = const crosses it.
    let t_of = |p: V2| dot2(p, nw);
    let at = |k: usize, t: f64| {
        let s = &sides[k];
        let (ta, tb) = (t_of(s.a), t_of(s.b));
        lerp2(s.a, s.b, (t - ta) / (tb - ta))
    };
    for w2 in cuts.windows(2) {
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
            .map(|(k, _)| (dot2(at(k, tm), w), k))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in hits.chunks_exact(2) {
            let (k1, k2) = (pair[0].1, pair[1].1);
            let (p0, p1) = (at(k1, t0), at(k1, t1));
            let (r0, r1) = (at(k2, t0), at(k2, t1));
            let (c0, c1) = (dist2(p0, r0), dist2(p1, r1));
            let (m0, m1) = (lerp2(p0, r0, 0.5), lerp2(p1, r1, 0.5));
            // With a field: the simple span's end shares at t0, the middle and t1.
            let shares = field.map(|fl| {
                let at_t = |t: f64| {
                    let (a, b) = (at(k1, t), at(k2, t));
                    let (c, pa, pb) = (dist2(a, b), fl.at(a), fl.at(b));
                    (c * (2.0 * pa + pb) / 6.0, c * (pa + 2.0 * pb) / 6.0)
                };
                [at_t(t0), at_t(tm), at_t(t1)]
            });
            for (end, (k, e0, e1)) in [(k1, p0, p1), (k2, r0, r1)].into_iter().enumerate() {
                let side = &sides[k];
                let f = dot2(side.dir, nw).abs();
                match &shares {
                    None => out.pieces[k].push(Piece::new(side.s(e0), 0.5 * c0 * f, side.s(e1), 0.5 * c1 * f)),
                    Some(sh) => {
                        let v = |i: usize| f * if end == 0 { sh[i].0 } else { sh[i].1 };
                        out.pieces[k].push(Piece::quad(side.s(e0), v(0), v(1), side.s(e1), v(2)));
                    }
                }
                let poly = vec![e0, m0, m1, e1];
                out.regions.push(RawRegion { s: 0.5 * (side.s(e0) + side.s(e1)), polygon: poly, side: k });
            }
        }
    }
    out.finish()
}

/// The region of side `k` of a convex polygon: the points nearer to its
/// line than to any other side's line (bounded by the angle bisectors).
pub(super) fn bisector_face(layout: &Layout, k: usize) -> Vec<V2> {
    let mut face = layout.poly.clone();
    let side = &layout.sides[k];
    for (f, other) in layout.sides.iter().enumerate() {
        if f != k {
            face = clip(&face, |p| side.t(p) - other.t(p));
        }
    }
    face
}

/// Two-way for a convex polygon: the region of each side is bounded by the
/// angle bisectors (45° lines on a rectangle) and every point of it loads
/// the side at the foot of its perpendicular. The line load is `q(s) =
/// p·h(s)`, `h` the height of the region over the side, linear between the
/// region's corners: a trapezoid with peak `p·Lmin/2` on the long sides of a
/// rectangle and a triangle on the short ones.
pub fn two_way(layout: &Layout, field: Option<&Field>) -> SideLoads {
    let mut out = SideLoads::new(layout.sides.len());
    for (k, side) in layout.sides.iter().enumerate() {
        let face = bisector_face(layout, k);
        if face.len() < 3 {
            continue;
        }
        // Breakpoints along the side, and the height of the face over each.
        let mut ss: Vec<f64> = face.iter().map(|p| side.s(*p).clamp(0.0, side.length)).collect();
        ss.sort_by(f64::total_cmp);
        ss.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * side.length);
        let height = |s: f64| {
            let n = face.len();
            let mut h: f64 = 0.0;
            for i in 0..n {
                let (p, q) = (face[i], face[(i + 1) % n]);
                let (sp, sq) = (side.s(p), side.s(q));
                let (tp, tq) = (side.t(p), side.t(q));
                if (sp - sq).abs() <= 1e-12 * side.length {
                    if (sp - s).abs() <= 1e-9 * side.length {
                        h = h.max(tp).max(tq);
                    }
                } else if sp.min(sq) <= s && s <= sp.max(sq) {
                    h = h.max(tp + (tq - tp) * (s - sp) / (sq - sp));
                }
            }
            h.max(0.0)
        };
        let hs: Vec<f64> = ss.iter().map(|&s| height(s)).collect();
        for i in 0..ss.len().saturating_sub(1) {
            match field {
                None => out.pieces[k].push(Piece::new(ss[i], hs[i], ss[i + 1], hs[i + 1])),
                Some(f) => {
                    // h(s)·p at mid-height of the perpendicular (h linear on the piece).
                    let q = |s: f64, h: f64| {
                        let foot = side.point(s);
                        h * f.at([foot[0] + side.inward[0] * 0.5 * h, foot[1] + side.inward[1] * 0.5 * h])
                    };
                    let (sm, hm) = (0.5 * (ss[i] + ss[i + 1]), 0.5 * (hs[i] + hs[i + 1]));
                    out.pieces[k].push(Piece::quad(ss[i], q(ss[i], hs[i]), q(sm, hm), ss[i + 1], q(ss[i + 1], hs[i + 1])));
                }
            }
        }
        split_by_stretches(side, k, face, &mut out.regions);
    }
    out.finish()
}

/// Cells per side of the bounding box in the tributary sampling.
pub const TRIBUTARY_GRID: usize = 80;

/// Sites nearest to `c` (several on a tie).
fn nearest(segs: &[(V2, V2, f64, f64)], c: V2, span: f64) -> Vec<usize> {
    let d: Vec<f64> = segs.iter().map(|s| segment_foot(c, s.0, s.1).1).collect();
    let dmin = d.iter().copied().fold(f64::INFINITY, f64::min);
    (0..segs.len()).filter(|&k| d[k] <= dmin * (1.0 + 1e-9) + 1e-12 * span).collect()
}

/// Levels of 4 × 4 refinement of cells that straddle a border between
/// sites.
const REFINE: u32 = 2;

/// Deposits the load of a polygon piece on the nodes of its nearest site,
/// at the foot of its centroid. A piece whose corners are nearer to other
/// sites is cut into 4 × 4 smaller pieces first (`depth` more times).
#[allow(clippy::too_many_arguments)]
fn deposit_piece(segs: &[(V2, V2, f64, f64)], nodes: &[usize], deposit: &mut [Vec<f64>], piece: &[V2], span: f64, depth: u32, sign: f64, field: Option<&Field>) {
    let (a, c) = area_centroid(piece);
    if a <= 0.0 {
        return;
    }
    let near = nearest(segs, c, span);
    if depth > 0 && piece.iter().any(|p| nearest(segs, *p, span) != near) {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in piece {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let (hx, hy) = ((hi[0] - lo[0]) / 4.0, (hi[1] - lo[1]) / 4.0);
        for i in 0..4 {
            for j in 0..4 {
                let (x0, y0) = (lo[0] + i as f64 * hx, lo[1] + j as f64 * hy);
                let (x1, y1) = (x0 + hx, y0 + hy);
                let sub = clip(&clip(&clip(&clip(piece, |p| x0 - p[0]), |p| p[0] - x1), |p| y0 - p[1]), |p| p[1] - y1);
                deposit_piece(segs, nodes, deposit, &sub, span, depth - 1, sign, field);
            }
        }
        return;
    }
    let share = match field {
        None => sign * a / near.len() as f64,
        Some(f) => sign * a * f.at(c) / near.len() as f64,
    };
    for &k in &near {
        let m = nodes[k] as f64;
        let x = segment_foot(c, segs[k].0, segs[k].1).0 * m;
        let i0 = (x.floor() as usize).min(nodes[k] - 1);
        let frac = x - i0 as f64;
        deposit[k][i0] += share * (1.0 - frac);
        deposit[k][i0 + 1] += share * frac;
    }
}

/// Tributary areas (nearest beam): every point of the area goes to the
/// nearest point of the nearest supported stretch.
///
/// For a convex area with a frame along every side this is exactly the
/// two-way method (inside a convex polygon the nearest boundary point is the
/// foot on the nearest side's line), which is used. Otherwise the area is
/// cut by a regular grid of [`TRIBUTARY_GRID`] cells across its bounding
/// box; each cell is clipped to the polygon exactly (so the cell areas add
/// up to the area; cells across a border between sites are refined twice
/// into 4 × 4), its load goes to the stretch nearest to its centroid
/// (shared equally on a tie) and is spread linearly onto the two nearest of
/// evenly spaced nodes along that stretch. A node's load divided by its
/// share of the stretch length is the line load there: the nodes' linear
/// line load integrates exactly to the load deposited. The shape of the
/// result is approximate (within about a cell), the total is exact.
///
/// `sites` lists (side, stretch) pairs that may receive load. The parts of
/// the `excluded` triangles (openings) in each cell are deposited with a
/// negative sign, so only the area outside them is distributed.
pub fn tributary(layout: &Layout, sites: &[(usize, usize)], excluded: &[[V2; 3]], field: Option<&Field>) -> SideLoads {
    let mut out = SideLoads::new(layout.sides.len());
    if sites.is_empty() {
        return out;
    }
    let segs: Vec<(V2, V2, f64, f64)> = sites
        .iter()
        .map(|&(k, i)| {
            let side = &layout.sides[k];
            let st = &side.stretches[i];
            (side.point(st.s0), side.point(st.s1), st.s0, st.s1)
        })
        .collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &layout.poly {
        for c in 0..2 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let cell = span / TRIBUTARY_GRID as f64;
    let nx = (((hi[0] - lo[0]) / cell).round() as usize).max(1);
    let ny = (((hi[1] - lo[1]) / cell).round() as usize).max(1);
    let (hx, hy) = ((hi[0] - lo[0]) / nx as f64, (hi[1] - lo[1]) / ny as f64);
    // Nodes per site, at most one per cell.
    let nodes: Vec<usize> = segs.iter().map(|s| (((s.3 - s.2) / (span / 16.0)).round() as usize).clamp(2, 24)).collect();
    let mut deposit: Vec<Vec<f64>> = nodes.iter().map(|&m| vec![0.0; m + 1]).collect();
    let full = hx * hy;
    for j in 0..ny {
        // Runs of whole cells with one receiver become one display region.
        let mut run: Option<(usize, usize, usize)> = None;
        let flush = |run: &mut Option<(usize, usize, usize)>, out: &mut SideLoads| {
            if let Some((i0, i1, site)) = run.take() {
                let (x0, x1) = (lo[0] + i0 as f64 * hx, lo[0] + (i1 + 1) as f64 * hx);
                let (y0, y1) = (lo[1] + j as f64 * hy, lo[1] + (j + 1) as f64 * hy);
                let (k, st) = sites[site];
                let s = 0.5 * (layout.sides[k].stretches[st].s0 + layout.sides[k].stretches[st].s1);
                out.regions.push(RawRegion { polygon: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], side: k, s });
            }
        };
        for i in 0..nx {
            let (x0, y0) = (lo[0] + i as f64 * hx, lo[1] + j as f64 * hy);
            let (x1, y1) = (x0 + hx, y0 + hy);
            let piece = clip(&clip(&clip(&clip(&layout.poly, |p| x0 - p[0]), |p| p[0] - x1), |p| y0 - p[1]), |p| p[1] - y1);
            let (a, c) = area_centroid(&piece);
            if a <= 0.0 {
                flush(&mut run, &mut out);
                continue;
            }
            let near = nearest(&segs, c, span);
            deposit_piece(&segs, &nodes, &mut deposit, &piece, span, REFINE, 1.0, field);
            for t in excluded {
                let hole = clip(&clip(&clip(&clip(t, |p| x0 - p[0]), |p| p[0] - x1), |p| y0 - p[1]), |p| p[1] - y1);
                if hole.len() >= 3 {
                    deposit_piece(&segs, &nodes, &mut deposit, &hole, span, REFINE, -1.0, field);
                }
            }
            let single = near.len() == 1 && (a - full).abs() <= 1e-9 * full;
            let extend = single && matches!(run, Some((_, i1, site)) if site == near[0] && i1 + 1 == i);
            if extend {
                if let Some(r) = &mut run {
                    r.1 = i;
                }
            } else if single {
                flush(&mut run, &mut out);
                run = Some((i, i, near[0]));
            } else {
                flush(&mut run, &mut out);
                let (k, st) = sites[near[0]];
                let s = 0.5 * (layout.sides[k].stretches[st].s0 + layout.sides[k].stretches[st].s1);
                out.regions.push(RawRegion { polygon: piece, side: k, s });
            }
        }
        flush(&mut run, &mut out);
    }
    for (k, (seg, dep)) in segs.iter().zip(&deposit).enumerate() {
        let side = sites[k].0;
        let m = nodes[k];
        let h = (seg.3 - seg.2) / m as f64;
        let q: Vec<f64> = dep.iter().enumerate().map(|(i, f)| f / if i == 0 || i == m { 0.5 * h } else { h }).collect();
        for i in 0..m {
            out.pieces[side].push(Piece::new(seg.2 + i as f64 * h, q[i], seg.2 + (i + 1) as f64 * h, q[i + 1]));
        }
    }
    out.finish()
}
