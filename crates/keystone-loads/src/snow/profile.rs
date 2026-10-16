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

/// The load across one roof, pieces in increasing `u`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Profile {
    pub pieces: Vec<Piece>,
}

impl Profile {
    pub fn new(mut pieces: Vec<Piece>) -> Self {
        pieces.retain(|p| p.width() > 0.0);
        pieces.sort_by(|a, b| a.u[0].total_cmp(&b.u[0]));
        Self { pieces }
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
