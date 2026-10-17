//! Line loads at the edges of a roof and at snow guards, EN 1991-1-3
//! Section 6 (local effects), added to the undrifted arrangement:
//!
//! * snow overhanging the edge of a roof (6.3): se = k·s²/γ per metre of
//!   the edge (Eq. 6.4), acting at the edge, with s the undrifted load at
//!   the edge, γ = 3 kN/m³ (6.3(2)) and k by the National Annex, recommended
//!   k = 3/d ≤ d·γ with d = s/γ the depth of the snow layer (d in m, γ in
//!   kN/m³). The NOTE to 6.3(1) leaves the conditions of use to the
//!   National Annex (recommended for sites above 800 m);
//! * snow guards and other obstacles (6.4): Fs = s·b·sin α per metre of the
//!   guard (Eq. 6.5), in the direction of the slide, friction neglected,
//!   with s the undrifted load of the slope above the guard, b the plan
//!   distance from the guard to the next guard above it or to the ridge and
//!   α the pitch. It is applied along the slope towards the eave (a
//!   horizontal part Fs·cos α and a vertical part Fs·sin α), in addition to
//!   the roof's snow load. A slope with a guard keeps its shape coefficient
//!   at 0.8 at least (5.3.2(2), 5.3.3(2): snow fences or other obstructions).
//!
//! Edges are the sides of the roof's plan rectangle; a guard runs parallel
//! to an eave at a plan distance from it. Both lie on the roof's plane
//! faces ([`RoofGeometry::faces`]) that fall towards that edge (eaves; any
//! edge of a flat roof). Curved roofs take overhanging snow but no guards
//! (s and α change above a guard on them).

use super::profile::{EdgeLoad, Profile};
use super::roof::{Face, RoofGeometry, Shape};
use super::{TraceSection, TraceUnit};
use keystone_core::snow::{RoofEdge, SnowGuard, SnowRoof};

/// Weight density of snow for overhanging snow (6.3(2)): 3 kN/m³ (N/m³).
pub const GAMMA_OVERHANG: f64 = 3.0e3;

/// An edge of the roof's plan in roof coordinates: the roof axis normal to
/// it (0 = u, 1 = v), its coordinate, and the direction into the roof (±1).
pub fn edge_line(g: &RoofGeometry, edge: RoofEdge) -> (usize, f64, f64) {
    let (gk, high) = edge.axis_and_end();
    let axis = if gk == g.axis.across() { 0 } else { 1 };
    let r = if axis == 0 { g.u } else { g.along };
    if high { (axis, r[1], -1.0) } else { (axis, r[0], 1.0) }
}

/// The plan direction (u, v) a face falls in, `None` for a level face.
fn downhill(g: &RoofGeometry, f: &Face) -> Option<[f64; 2]> {
    let (a, b) = (f.normal[g.axis.across()], f.normal[g.axis.along()]);
    let l = a.hypot(b);
    (l > 1e-9).then(|| [a / l, b / l])
}

/// True when the face falls towards the edge normal to `axis` on the side
/// opposite to `inward` (a level face counts on a flat roof).
fn falls_towards(g: &RoofGeometry, f: &Face, axis: usize, inward: f64) -> bool {
    match downhill(g, f) {
        Some(d) => (d[axis] + inward).abs() <= 1e-6 && d[1 - axis].abs() <= 1e-6,
        None => g.shape == Shape::Flat,
    }
}

/// The part of the line `x[axis] = c` inside a convex plan polygon, as a
/// range of the other coordinate.
fn chord(poly: &[[f64; 2]], axis: usize, c: f64, tol: f64) -> Option<[f64; 2]> {
    let o = 1 - axis;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let n = poly.len();
    for k in 0..n {
        let (p, q) = (poly[k], poly[(k + 1) % n]);
        if (p[axis] - c).abs() <= tol {
            lo = lo.min(p[o]);
            hi = hi.max(p[o]);
        }
        let (dp, dq) = (p[axis] - c, q[axis] - c);
        if dp.abs() > tol && dq.abs() > tol && dp * dq < 0.0 {
            let x = p[o] + dp / (dp - dq) * (q[o] - p[o]);
            lo = lo.min(x);
            hi = hi.max(x);
        }
    }
    (hi - lo > tol).then_some([lo, hi])
}

/// The far coordinate of a face along `axis` in the direction `inward` (its top).
fn top(f: &Face, axis: usize, inward: f64) -> f64 {
    let it = f.poly.iter().map(|p| p[axis]);
    if inward > 0.0 { it.fold(f64::NEG_INFINITY, f64::max) } else { it.fold(f64::INFINITY, f64::min) }
}

/// The line `x[axis] = c` over `range` of the other coordinate, in roof coordinates.
fn line_ends(axis: usize, c: f64, range: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    if axis == 0 { ([c, range[0]], [c, range[1]]) } else { ([range[0], c], [range[1], c]) }
}

/// One guard on one face: the face index, the guard's coordinate and the
/// part of the guard on the face.
struct GuardOnFace {
    face: usize,
    axis: usize,
    inward: f64,
    c: f64,
    range: [f64; 2],
}

/// The faces each guard lies on (the faces falling towards its edge that
/// have roof above the guard).
fn locate(g: &RoofGeometry, guards: &[SnowGuard]) -> Result<Vec<Vec<GuardOnFace>>, String> {
    let faces = g.faces();
    let tol = g.tol;
    let mut out = Vec::new();
    for (k, gd) in guards.iter().enumerate() {
        if !(gd.offset >= 0.0 && gd.offset.is_finite()) {
            return Err(format!("snow guard {} needs a distance from the edge of 0 or more", k + 1));
        }
        let (axis, at, inward) = edge_line(g, gd.edge);
        let c = at + inward * gd.offset;
        let mut on = Vec::new();
        for (i, f) in faces.iter().enumerate() {
            if !falls_towards(g, f, axis, inward) || (top(f, axis, inward) - c) * inward <= tol {
                continue;
            }
            if let Some(range) = chord(&f.poly, axis, c, tol) {
                on.push(GuardOnFace { face: i, axis, inward, c, range });
            }
        }
        if on.is_empty() {
            return Err(format!(
                "snow guard {} ({} m from the {}) is not on a slope that falls towards that edge (6.4 is for snow sliding down to the guard)",
                k + 1,
                crate::trace::fmt_sig(gd.offset),
                gd.edge.label()
            ));
        }
        out.push(on);
    }
    Ok(out)
}

/// For each face of the roof, whether a snow guard holds the snow on it.
pub fn guarded_faces(g: &RoofGeometry, guards: &[SnowGuard]) -> Result<Vec<bool>, String> {
    let mut out = vec![false; g.faces().len()];
    for on in locate(g, guards)? {
        for o in on {
            out[o.face] = true;
        }
    }
    Ok(out)
}

/// The line loads of overhanging snow and snow guards on one roof (EN
/// 1991-1-3 6.3, 6.4), from the roof's undrifted load `undrifted`.
pub fn en_edge_loads(roof: &SnowRoof, g: &RoofGeometry, undrifted: &Profile, overhang_k: Option<f64>, altitude: f64, tr: &mut TraceSection) -> Result<Vec<EdgeLoad>, String> {
    let mut out = Vec::new();
    if roof.overhang.is_empty() && roof.guards.is_empty() {
        return Ok(out);
    }
    let d = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let pr = TraceUnit::Pressure;
    let ll = TraceUnit::LineLoad;
    let faces = g.faces();
    let tol = g.tol;
    // The undrifted load on a face near a point of it (nudged into the face).
    let load_near = |axis: usize, c: f64, inward: f64, range: [f64; 2], into: f64| {
        let mid = 0.5 * (range[0] + range[1]);
        let x = c + inward * into;
        let (u, v) = if axis == 0 { (x, mid) } else { (mid, x) };
        undrifted.at_point(u, v)
    };
    let mut edges = roof.overhang.clone();
    edges.dedup();
    if !edges.is_empty() {
        tr.note(if altitude > 800.0 {
            format!("Snow overhanging the edge of the roof (6.3): the site is above 800 m ({altitude:.0} m), where the NOTE to 6.3(1) recommends the rule; the National Annex may set other conditions.")
        } else {
            format!("Snow overhanging the edge of the roof (6.3): the NOTE to 6.3(1) recommends the rule for sites above 800 m (this site: {altitude:.0} m); applied as asked — check the National Annex.")
        });
    }
    for edge in edges {
        let (axis, at, inward) = edge_line(g, edge);
        let mut found = false;
        for f in &faces {
            if !falls_towards(g, f, axis, inward) {
                continue;
            }
            let Some(range) = chord(&f.poly, axis, at, tol) else { continue };
            found = true;
            let name = format!("{}, {}", edge.label(), f.name);
            let s = tr.value("6.3(2)", &format!("Undrifted snow load at the edge ({name})"), "s", "", &[], load_near(axis, at, inward, range, 10.0 * tol), pr);
            if s <= 0.0 {
                tr.note(format!("No snow at the {}: no overhanging snow.", edge.label()));
                continue;
            }
            let depth = tr.value("6.3(2), Fig. 6.3", "Depth of the snow layer on the roof", "d", "{s}/{γ}", &[("s", s, pr), ("γ", GAMMA_OVERHANG, pr)], s / GAMMA_OVERHANG, l);
            let k = match overhang_k {
                Some(k) => tr.input("6.3(2) NOTE, National Annex", "Coefficient for the irregular shape of the ice", "k", k, d),
                None => tr.value(
                    "6.3(2) NOTE (recommended)",
                    "Coefficient for the irregular shape of the ice (d in m, γ in kN/m³)",
                    "k",
                    "min(3/{d}, {d}·{γ})",
                    &[("d", depth, d), ("γ", GAMMA_OVERHANG / 1e3, d)],
                    (3.0 / depth).min(depth * GAMMA_OVERHANG / 1e3),
                    d,
                ),
            };
            if !(k >= 0.0) {
                return Err("the coefficient k of overhanging snow (6.3(2)) must be 0 or more".into());
            }
            // se = k·s²/γ with s in kN/m² and γ in kN/m³ gives kN/m.
            let se = tr.value("6.3(2), Eq. 6.4", &format!("Snow overhanging the edge, per metre ({name})"), "se", "{k}·{s}²/{γ}", &[("k", k, d), ("s", s, pr), ("γ", GAMMA_OVERHANG, pr)], k * s * s / GAMMA_OVERHANG, ll);
            let (from, to) = line_ends(axis, at, range);
            out.push(EdgeLoad { from, to, q: se, h: [0.0, 0.0], value: se, what: "se = k·s²/γ, snow overhanging the edge".into(), clause: "6.3, Eq. 6.4".into() });
        }
        if !found {
            return Err(format!(
                "roof '{}': the roof does not fall towards the {} (not an eave); snow overhanging the edge (6.3) is placed at the eaves",
                roof.name,
                edge.label()
            ));
        }
    }
    if !roof.guards.is_empty() {
        if g.shape == Shape::Curved {
            return Err(format!(
                "roof '{}': snow guards on a curved roof: 6.4 gives Fs = s·b·sin α for a slope of one pitch, and the pitch changes above the guard; not generated",
                roof.name
            ));
        }
        let placed = locate(g, &roof.guards).map_err(|e| format!("roof '{}': {e}", roof.name))?;
        for (k, on) in placed.iter().enumerate() {
            for o in on {
                let f = &faces[o.face];
                // b: to the next guard above on this face, else to the top of the face.
                let mut b = (top(f, o.axis, o.inward) - o.c).abs();
                for other in placed.iter().flatten() {
                    let ahead = (other.c - o.c) * o.inward;
                    if other.face == o.face && other.axis == o.axis && other.inward == o.inward && ahead > tol {
                        b = b.min(ahead);
                    }
                }
                let name = format!("guard {} on the {}", k + 1, f.name);
                let alpha = tr.input("6.4(2)", &format!("Pitch of the roof ({name})"), "α", f.pitch, d);
                if alpha <= 0.0 {
                    tr.note(format!("Snow guard {}: the roof is level there, nothing slides (Fs = 0).", k + 1));
                    continue;
                }
                let s = tr.value("6.4(2)", &format!("Undrifted snow load of the slope above ({name})"), "s", "", &[], load_near(o.axis, o.c, o.inward, o.range, 0.5 * b), pr);
                let bb = tr.value("6.4(2)", "Plan width from the guard to the next guard or the ridge", "b", "", &[], b, l);
                let fs = tr.value("6.4(2), Eq. 6.5", &format!("Force on the snow guard, per metre ({name})"), "Fs", "{s}·{b}·sin {α}", &[("s", s, pr), ("b", bb, l), ("α", alpha, d)], s * bb * alpha.to_radians().sin(), ll);
                if fs <= 0.0 {
                    continue;
                }
                let (sn, cs) = alpha.to_radians().sin_cos();
                let mut h = [0.0; 2];
                h[o.axis] = -o.inward * fs * cs;
                let (from, to) = line_ends(o.axis, o.c, o.range);
                out.push(EdgeLoad { from, to, q: fs * sn, h, value: fs, what: "Fs = s·b·sin α along the slope, snow guard".into(), clause: "6.4, Eq. 6.5".into() });
            }
        }
        tr.note("Snow guards (6.4): Fs acts in the direction of the slide (friction neglected), applied along the slope towards the eave as Fs·cos α horizontally and Fs·sin α vertically, in addition to the roof's snow load; the slopes with guards keep μ ≥ 0.8 (5.3.2(2), 5.3.3(2)).");
    }
    if !out.is_empty() {
        tr.note("Overhanging snow and forces on snow guards are added to the undrifted arrangement (s of the undrifted load case, 6.3(2), 6.4(2)).");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_of_a_trapezoid() {
        let poly = [[0.0, 0.0], [4.0, 2.0], [4.0, 8.0], [0.0, 10.0]];
        assert_eq!(chord(&poly, 0, 0.0, 1e-9), Some([0.0, 10.0]));
        assert_eq!(chord(&poly, 0, 2.0, 1e-9), Some([1.0, 9.0]));
        assert_eq!(chord(&poly, 0, 5.0, 1e-9), None);
        assert_eq!(chord(&poly, 1, 1.0, 1e-9), Some([0.0, 2.0]));
    }
}
