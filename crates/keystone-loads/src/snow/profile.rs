//! Snow load across a roof: a piecewise linear function of the plan
//! coordinate `u` across the ridge (the load is constant along the ridge).
//! Pieces may jump at their ends (an unbalanced load changes at the ridge,
//! a surcharge stops at its edge).

use serde::Serialize;

/// One piece of a profile: the load varies linearly from `q[0]` at `u[0]`
/// to `q[1]` at `u[1]` (Pa per plan area).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Piece {
    pub u: [f64; 2],
    pub q: [f64; 2],
    /// The shape coefficient at the ends (μ for EN 1991-1-3, the factor on
    /// pg or ps for ASCE 7-22), for the results table.
    pub coef: [f64; 2],
    /// What the piece is, with its formula ("μ1(α1)·Ce·Ct·sk").
    pub what: String,
    /// Clause or figure.
    pub clause: String,
}

impl Piece {
    pub fn uniform(u: [f64; 2], q: f64, coef: f64, what: impl Into<String>, clause: impl Into<String>) -> Self {
        Self { u, q: [q, q], coef: [coef, coef], what: what.into(), clause: clause.into() }
    }

    pub fn width(&self) -> f64 {
        self.u[1] - self.u[0]
    }

    /// The load at `u` on the piece's line (extended beyond its ends).
    pub fn at(&self, u: f64) -> f64 {
        let w = self.width();
        if w <= 0.0 {
            return self.q[0];
        }
        self.q[0] + (self.q[1] - self.q[0]) * (u - self.u[0]) / w
    }

    /// ∫ q du over the piece.
    pub fn resultant(&self) -> f64 {
        0.5 * (self.q[0] + self.q[1]) * self.width()
    }

    pub fn is_uniform(&self) -> bool {
        (self.q[0] - self.q[1]).abs() <= 1e-9 * self.q[0].abs().max(self.q[1].abs()).max(1.0)
    }
}

/// A load on part of a roof in plan, added to the profile: a polygon in
/// roof coordinates (u across the ridge, v along it) with a load that
/// varies linearly along u or v (drifts at parapets and projections,
/// partial loads span by span, the slopes of a hipped roof).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Patch {
    /// Plan polygon in roof coordinates (u, v).
    pub poly: Vec<[f64; 2]>,
    /// The load is `q[0]` at coordinate `at[0]` and `q[1]` at `at[1]`
    /// along `axis` (0 = u, 1 = v), linear in between (Pa per plan area).
    pub q: [f64; 2],
    pub at: [f64; 2],
    pub axis: usize,
    /// Shape coefficient (or factor on pg) at the two positions, for the results table.
    pub coef: [f64; 2],
    pub what: String,
    pub clause: String,
}

impl Patch {
    /// A rectangle [u0, u1] × [v0, v1] with a uniform load.
    pub fn rect(u: [f64; 2], v: [f64; 2], q: f64, coef: f64, what: impl Into<String>, clause: impl Into<String>) -> Self {
        Self { poly: vec![[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]], q: [q, q], at: [u[0], u[1]], axis: 0, coef: [coef, coef], what: what.into(), clause: clause.into() }
    }

    /// The load at roof coordinates (u, v).
    pub fn at_point(&self, u: f64, v: f64) -> f64 {
        let x = if self.axis == 0 { u } else { v };
        let w = self.at[1] - self.at[0];
        if w.abs() <= 0.0 {
            return self.q[0];
        }
        self.q[0] + (self.q[1] - self.q[0]) * (x - self.at[0]) / w
    }

    pub fn is_uniform(&self) -> bool {
        (self.q[0] - self.q[1]).abs() <= 1e-9 * self.q[0].abs().max(self.q[1].abs()).max(1.0)
    }

    /// The plan rectangle [u0, u1], [v0, v1] when the polygon is one with sides along u and v.
    pub fn as_rect(&self) -> Option<([f64; 2], [f64; 2])> {
        if self.poly.len() != 4 {
            return None;
        }
        let (ul, uh) = self.poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[0]), h.max(p[0])));
        let (vl, vh) = self.poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        let corner = |p: &[f64; 2]| (p[0] == ul || p[0] == uh) && (p[1] == vl || p[1] == vh);
        (self.poly.iter().all(corner) && (keystone_core::polygon::signed_area(&self.poly).abs() - (uh - ul) * (vh - vl)).abs() <= 1e-9 * ((uh - ul) * (vh - vl)).max(1e-12))
            .then_some(([ul, uh], [vl, vh]))
    }

    /// ∫ q dA over the polygon.
    pub fn total(&self) -> f64 {
        let (a, c) = keystone_core::polygon::area_centroid(&self.poly);
        a.abs() * self.at_point(c[0], c[1])
    }

    /// The largest load.
    pub fn max(&self) -> f64 {
        self.q[0].max(self.q[1])
    }
}

/// A line load on a roof, per unit length of a straight line in plan
/// along u or v: snow overhanging an edge (EN 1991-1-3 6.3) or the force
/// of sliding snow on a snow guard (6.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EdgeLoad {
    /// The line in roof coordinates (u, v), along u or along v.
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Vertical load per unit length (N/m, downward).
    pub q: f64,
    /// Horizontal load per unit length (N/m) in roof coordinates (u, v).
    pub h: [f64; 2],
    /// The value of the code's formula (se or Fs, N/m) for the results table.
    pub value: f64,
    pub what: String,
    pub clause: String,
}

impl EdgeLoad {
    /// Plan length of the line (m).
    pub fn length(&self) -> f64 {
        (self.to[0] - self.from[0]).hypot(self.to[1] - self.from[1])
    }

    /// Index of the roof coordinate the line runs along (0 = u, 1 = v).
    pub fn axis(&self) -> usize {
        if (self.to[1] - self.from[1]).abs() > (self.to[0] - self.from[0]).abs() { 1 } else { 0 }
    }
}

/// A load that turns about a vertical axis (a dome): the profile's pieces
/// give the load at plan radius `r` as their value at `u = u0 + r`, times
/// an angular factor for an unbalanced load.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Radial {
    /// Plan centre (global X, Y).
    pub centre: [f64; 2],
    /// `u` of the centre.
    pub u0: f64,
    /// Downwind direction (degrees from +X) of an unbalanced load: the
    /// full load within ±45° of it, falling linearly to zero over the next
    /// 22.5° on each side, none on the 225° upwind (ASCE 7-22 7.6.4).
    /// `None`: the same all round.
    pub downwind: Option<f64>,
    /// The total on the plan of the roof's objects (N), set when the loads
    /// are placed (the faceted dome's plan is a polygon inside the circle).
    pub on_plan: f64,
}

/// Half-angle of the downwind sector with the full unbalanced load on a
/// dome, and the width of the tapers beside it (degrees, ASCE 7-22 7.6.4).
pub const DOME_SECTOR: f64 = 45.0;
pub const DOME_TAPER: f64 = 22.5;

impl Radial {
    /// The angular factor at a plan point (global X, Y).
    pub fn factor(&self, x: f64, y: f64) -> f64 {
        let Some(az) = self.downwind else { return 1.0 };
        let phi = (y - self.centre[1]).atan2(x - self.centre[0]).to_degrees();
        let d = (phi - az).rem_euclid(360.0);
        let d = d.min(360.0 - d);
        if d <= DOME_SECTOR {
            1.0
        } else if d < DOME_SECTOR + DOME_TAPER {
            1.0 - (d - DOME_SECTOR) / DOME_TAPER
        } else {
            0.0
        }
    }

    /// ∫ factor dφ round the axis (radians).
    pub fn angle(&self) -> f64 {
        match self.downwind {
            None => std::f64::consts::TAU,
            Some(_) => (2.0 * DOME_SECTOR + DOME_TAPER).to_radians(),
        }
    }
}

/// The load across one roof, pieces in increasing `u`, and loads on
/// parts of it in plan.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Profile {
    pub pieces: Vec<Piece>,
    /// Loads on parts of the roof, added to the pieces.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<Patch>,
    /// Line loads on the roof (overhanging snow, snow guards), added to the rest.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<EdgeLoad>,
    /// The pieces turn about a vertical axis (domes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radial: Option<Radial>,
}

impl Profile {
    pub fn new(mut pieces: Vec<Piece>) -> Self {
        pieces.retain(|p| p.width() > 0.0);
        pieces.sort_by(|a, b| a.u[0].total_cmp(&b.u[0]));
        Self { pieces, patches: Vec::new(), lines: Vec::new(), radial: None }
    }

    /// The profile with loads on parts of the roof added.
    pub fn with_patches(mut self, patches: Vec<Patch>) -> Self {
        self.patches.extend(patches.into_iter().filter(|p| keystone_core::polygon::signed_area(&p.poly).abs() > 0.0));
        self
    }

    /// The load at plan radius `r` of a radial profile (before the angular factor).
    pub fn radial_at(&self, r: f64) -> f64 {
        let Some(rad) = &self.radial else { return 0.0 };
        let u = rad.u0 + r;
        self.pieces.iter().rev().find(|p| p.u[0] >= rad.u0 - 1e-9 && p.u[0] <= u && u <= p.u[1]).map_or(0.0, |p| p.at(u))
    }

    /// A radial profile's total over the full circle of plan radius `rb`:
    /// ∫ q(r)·r dr · ∫ factor dφ (exact for the linear pieces).
    pub fn radial_circle_total(&self, rb: f64) -> f64 {
        let Some(rad) = &self.radial else { return 0.0 };
        let mut s = 0.0;
        for p in self.pieces.iter().filter(|p| p.u[0] >= rad.u0 - 1e-9) {
            let (r0, r1) = (p.u[0] - rad.u0, (p.u[1] - rad.u0).min(rb));
            if r1 > r0 {
                let (q0, q1) = (p.at(rad.u0 + r0), p.at(rad.u0 + r1));
                s += (r1 - r0) * (q0 * (2.0 * r0 + r1) + q1 * (r0 + 2.0 * r1)) / 6.0;
            }
        }
        s * rad.angle()
    }

    /// Total vertical load on a roof whose plan extends `length` along the
    /// ridge (N); a radial profile gives its total on the roof's objects.
    pub fn total(&self, length: f64) -> f64 {
        if let Some(rad) = &self.radial {
            return rad.on_plan;
        }
        self.resultant() * length + self.patches.iter().map(Patch::total).sum::<f64>() + self.lines.iter().map(|l| l.q * l.length()).sum::<f64>()
    }

    /// The load per plan area at roof coordinates (u, v): the piece that
    /// holds `u` (the later one at a joint) plus the patches that hold the point.
    pub fn at_point(&self, u: f64, v: f64) -> f64 {
        let piece = self.pieces.iter().rev().find(|p| p.u[0] <= u && u <= p.u[1]).map_or(0.0, |p| p.at(u));
        let patches: f64 = self.patches.iter().filter(|p| keystone_core::polygon::inside([u, v], &p.poly)).map(|p| p.at_point(u, v)).sum();
        piece + patches
    }

    /// ∫ q du between `a` and `b` (a ≤ b), exact for the linear pieces.
    pub fn integral(&self, a: f64, b: f64) -> f64 {
        let mut s = 0.0;
        for p in &self.pieces {
            let lo = p.u[0].max(a);
            let hi = p.u[1].min(b);
            if hi > lo {
                s += 0.5 * (p.at(lo) + p.at(hi)) * (hi - lo);
            }
        }
        s
    }

    /// Total load per unit length of ridge, ∫ q du over the whole roof.
    pub fn resultant(&self) -> f64 {
        self.pieces.iter().map(Piece::resultant).sum()
    }

    /// The largest load anywhere.
    pub fn max(&self) -> f64 {
        self.pieces.iter().flat_map(|p| p.q).fold(0.0, f64::max)
    }

    /// The pieces that overlap the open interval (a, b) by more than `tol`.
    pub fn pieces_in(&self, a: f64, b: f64, tol: f64) -> Vec<&Piece> {
        self.pieces.iter().filter(|p| p.u[1].min(b) - p.u[0].max(a) > tol).collect()
    }

    /// The linear function the profile follows over [a, b], as (q at a,
    /// q at b), when it is one line there (adjacent pieces on the same
    /// line count as one); `Err` with the first position inside (a, b)
    /// where the load changes otherwise.
    pub fn linear_over(&self, a: f64, b: f64, tol: f64) -> Result<(f64, f64), f64> {
        let ps = self.pieces_in(a, b, tol);
        let Some(first) = ps.first() else { return Ok((0.0, 0.0)) };
        let scale = self.max().max(1.0);
        for w in ps.windows(2) {
            let (p, n) = (w[0], w[1]);
            let joint = n.u[0];
            let same_value = (p.at(joint) - n.at(joint)).abs() <= 1e-9 * scale;
            let same_slope = (p.at(b) - n.at(b)).abs() <= 1e-9 * scale && (p.at(a) - n.at(a)).abs() <= 1e-9 * scale;
            if !(same_value && same_slope) {
                return Err(joint);
            }
        }
        // Parts of (a, b) outside every piece carry nothing.
        if first.u[0] > a + tol {
            return Err(first.u[0]);
        }
        let last = ps[ps.len() - 1];
        if last.u[1] < b - tol {
            return Err(last.u[1]);
        }
        Ok((first.at(a), first.at(b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrals_and_linear_ranges() {
        let p = Profile::new(vec![
            Piece::uniform([0.0, 4.0], 300.0, 0.3, "windward", "7.6.1"),
            Piece::uniform([4.0, 6.0], 1500.0, 1.5, "leeward + surcharge", "7.6.1"),
            Piece::uniform([6.0, 8.0], 1000.0, 1.0, "leeward", "7.6.1"),
        ]);
        assert!((p.resultant() - (1200.0 + 3000.0 + 2000.0)).abs() < 1e-9);
        assert!((p.integral(3.0, 5.0) - (300.0 + 1500.0)).abs() < 1e-9);
        assert_eq!(p.linear_over(0.0, 4.0, 1e-6), Ok((300.0, 300.0)));
        assert_eq!(p.linear_over(4.0, 8.0, 1e-6), Err(6.0));
        assert_eq!(p.linear_over(6.0, 8.0, 1e-6), Ok((1000.0, 1000.0)));
        // A triangle split into two pieces on one line counts as one line.
        let t = Profile::new(vec![
            Piece { u: [0.0, 1.0], q: [4.0, 3.0], coef: [0.0; 2], what: String::new(), clause: String::new() },
            Piece { u: [1.0, 4.0], q: [3.0, 0.0], coef: [0.0; 2], what: String::new(), clause: String::new() },
        ]);
        assert_eq!(t.linear_over(0.0, 4.0, 1e-6), Ok((4.0, 0.0)));
        assert!((t.integral(0.0, 4.0) - 8.0).abs() < 1e-12);
    }
}
