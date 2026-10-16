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

/// The load across one roof, pieces in increasing `u`, and loads on
/// parts of it in plan.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Profile {
    pub pieces: Vec<Piece>,
    /// Loads on parts of the roof, added to the pieces.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<Patch>,
}

impl Profile {
    pub fn new(mut pieces: Vec<Piece>) -> Self {
        pieces.retain(|p| p.width() > 0.0);
        pieces.sort_by(|a, b| a.u[0].total_cmp(&b.u[0]));
        Self { pieces, patches: Vec::new() }
    }

    /// The profile with loads on parts of the roof added.
    pub fn with_patches(mut self, patches: Vec<Patch>) -> Self {
        self.patches.extend(patches.into_iter().filter(|p| keystone_core::polygon::signed_area(&p.poly).abs() > 0.0));
        self
    }

    /// Total load on a roof whose plan extends `length` along the ridge (N).
    pub fn total(&self, length: f64) -> f64 {
        self.resultant() * length + self.patches.iter().map(Patch::total).sum::<f64>()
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
