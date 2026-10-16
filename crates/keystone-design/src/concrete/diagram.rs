//! Data for drawing the axial-force / moment interaction diagram of a
//! designed column (ACI 318-19 and EN 1992-1-1): the final section, the
//! design actions of every design combination with their capacity ratios,
//! and curves cut from the same strain-compatibility surface the check uses.
//!
//! * The P–M curve is the meridian of the factored surface in the plane
//!   through the P axis and a moment direction α (angle of the moment vector
//!   in the (M3, M2) plane: M3 = |M|·cos α, M2 = |M|·sin α), with both signs
//!   of the moment. Each point is where a ray from the origin in that plane
//!   leaves the surface, found with [`InteractionSurface::ratio`], so a
//!   demand lying in the plane (the governing one, when α is its direction)
//!   has the ratio |D|/|C| read off the curve. The curve passes through the
//!   pure axial capacities (φPn,max or NRd,0 in compression, φPnt or NRd,t in
//!   tension).
//! * The moment contour is the section of the surface at a constant factored
//!   axial force: for every neutral-axis direction θ the depth giving that
//!   force (bisection), and its factored moments (M2, M3).
//!
//! The capacity ratio of the check is radial in (P, M2, M3), so demands of
//! other combinations, whose moment directions differ from α, are shown
//! projected onto the plane: their marked position is indicative and their
//! ratio is that of the full biaxial check.

use super::section::{ColumnSection, InteractionSurface, SectionLaw};
use crate::common::status::EnvelopeSide;
use keystone_core::ResultSource;
use serde::Serialize;
use std::f64::consts::{FRAC_PI_2, TAU};

/// One design action of a column with its capacity ratio.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DemandPoint {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    /// Distance from joint i, m.
    pub station: f64,
    /// Design actions as checked (compression positive, M2, M3), after moment
    /// magnification or second-order moments.
    pub design: [f64; 3],
    pub ratio: f64,
}

/// The section and demands of a column check, kept with the design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColumnInteraction {
    /// Section with the bars as checked or designed.
    pub section: ColumnSection,
    pub demands: Vec<DemandPoint>,
    /// Index of the governing demand (largest ratio).
    pub governing: Option<usize>,
}

/// A P–M curve in the plane of the moment direction `alpha`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PmCurve {
    pub alpha: f64,
    /// Closed outline as (M, P): M is the moment component along α (negative
    /// on the opposite side), P compression positive. Starts and ends at the
    /// pure compression capacity.
    pub points: Vec<[f64; 2]>,
    /// Axial capacities in pure compression (positive) and pure tension (negative).
    pub p_max: f64,
    pub p_min: f64,
}

impl ColumnInteraction {
    /// Moment direction of the governing demand, atan2(M2, M3) (0 without moment).
    pub fn alpha(&self) -> f64 {
        self.governing.map_or(0.0, |k| moment_angle(&self.demands[k].design))
    }

    /// The governing demand.
    pub fn governing_demand(&self) -> Option<&DemandPoint> {
        self.demands.get(self.governing?)
    }

    /// Short label of the design law.
    pub fn code_label(&self) -> &'static str {
        match self.section.law {
            SectionLaw::Aci => "ACI 318-19",
            SectionLaw::Ec2(_) => "EN 1992-1-1",
        }
    }

    /// The P–M curve at moment direction `alpha` with `n` rays per side.
    pub fn pm_curve(&self, alpha: f64, n: usize) -> PmCurve {
        pm_curve(&self.section, &self.section.surface(), alpha, n)
    }

    /// The factored moment contour (M2, M3) at the factored axial force `p`,
    /// with `n` neutral-axis directions; empty when `p` is outside the axial
    /// capacities.
    pub fn m_contour(&self, p: f64, n: usize) -> Vec<[f64; 2]> {
        m_contour(&self.section, p, n)
    }
}

/// Moment direction atan2(M2, M3) of a design action (0 without moment).
pub fn moment_angle(design: &[f64; 3]) -> f64 {
    if design[1] == 0.0 && design[2] == 0.0 { 0.0 } else { design[1].atan2(design[2]) }
}

/// (M, P) of a design action projected onto the plane of direction `alpha`.
pub fn project(design: &[f64; 3], alpha: f64) -> [f64; 2] {
    [design[1] * alpha.sin() + design[2] * alpha.cos(), design[0]]
}

/// See [`ColumnInteraction::pm_curve`]; `surface` must be `section.surface()`.
pub fn pm_curve(section: &ColumnSection, surface: &InteractionSurface, alpha: f64, n: usize) -> PmCurve {
    let n = n.max(4);
    // Rays are spread evenly in the normalised space the surface uses.
    let scale_p = section.mat.fc * section.gross_area();
    let scale_m = scale_p * section.size();
    let (sa, ca) = alpha.sin_cos();
    let mut points = Vec::with_capacity(2 * n + 2);
    let mut push = |sign: f64, beta: f64| {
        let (pu, m) = (beta.sin() * scale_p, sign * beta.cos() * scale_m);
        // Exact poles: cos(±π/2) is not exactly 0 in floating point.
        let m = if (beta.abs() - FRAC_PI_2).abs() < 1e-12 { 0.0 } else { m };
        let r = surface.ratio(pu, m * sa, m * ca);
        let c = r.capacity;
        points.push([c[1] * sa + c[2] * ca, c[0]]);
    };
    // +α side from pure compression down to pure tension, then back up on the −α side.
    for k in 0..=n {
        push(1.0, FRAC_PI_2 - std::f64::consts::PI * k as f64 / n as f64);
    }
    for k in 1..=n {
        push(-1.0, -FRAC_PI_2 + std::f64::consts::PI * k as f64 / n as f64);
    }
    PmCurve { alpha, points, p_max: section.phi_pn_max(), p_min: -section.phi_pnt() }
}

/// See [`ColumnInteraction::m_contour`].
pub fn m_contour(section: &ColumnSection, p: f64, n: usize) -> Vec<[f64; 2]> {
    let n = n.max(8);
    if !(p < section.phi_pn_max() && p > -section.phi_pnt()) {
        return Vec::new();
    }
    let factored_p = |theta: f64, s: f64| section.point_s(theta, s).factored()[0];
    let mut out = Vec::with_capacity(n + 1);
    for k in 0..=n {
        let theta = TAU * k as f64 / n as f64;
        let (mut lo, mut hi) = (0.0, 1.0);
        if factored_p(theta, hi) < p || factored_p(theta, lo) > p {
            continue;
        }
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if factored_p(theta, mid) < p {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let f = section.point_s(theta, 0.5 * (lo + hi)).factored();
        out.push([f[1], f[2]]);
    }
    out
}

/// Ratio |D|/|C| of a demand (M, P) against a closed curve, C being where the
/// ray from the origin through D crosses the curve (largest crossing).
pub fn ratio_on_curve(points: &[[f64; 2]], d: [f64; 2], scale: [f64; 2]) -> Option<f64> {
    let dn = [d[0] / scale[0], d[1] / scale[1]];
    let len = (dn[0] * dn[0] + dn[1] * dn[1]).sqrt();
    if len == 0.0 {
        return Some(0.0);
    }
    let dir = [dn[0] / len, dn[1] / len];
    let mut best: Option<f64> = None;
    for w in points.windows(2) {
        let a = [w[0][0] / scale[0], w[0][1] / scale[1]];
        let b = [w[1][0] / scale[0], w[1][1] / scale[1]];
        // Solve t·dir = a + u·(b − a), t > 0, u ∈ [0, 1].
        let e = [b[0] - a[0], b[1] - a[1]];
        let det = dir[0] * (-e[1]) - dir[1] * (-e[0]);
        if det.abs() < 1e-15 {
            continue;
        }
        let t = (a[0] * (-e[1]) - a[1] * (-e[0])) / det;
        let u = (dir[0] * a[1] - dir[1] * a[0]) / det;
        if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
            best = Some(best.map_or(t, |x: f64| x.max(t)));
        }
    }
    best.map(|t| len / t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concrete::aci318::params::{ConcreteMaterial, Confinement};
    use std::f64::consts::PI;

    fn section() -> ColumnSection {
        let mat = ConcreteMaterial::new(28.0e6, 25.0e9, 420.0e6, 420.0e6, 1.0);
        ColumnSection::rectangular(0.5, 0.4, 0.06, 3, 4, PI * 0.025f64.powi(2) / 4.0, mat, Confinement::Tied)
    }

    #[test]
    fn curve_passes_through_the_axial_capacities() {
        let s = section();
        let surface = s.surface();
        for alpha in [0.0, 0.7, FRAC_PI_2] {
            let c = pm_curve(&s, &surface, alpha, 24);
            assert_eq!(c.points.len(), 49);
            let first = c.points[0];
            let last = *c.points.last().unwrap();
            assert!(first[0].abs() < 1e-6 && (first[1] - s.phi_pn_max()).abs() < 1e-6 * s.phi_pn_max(), "{first:?}");
            assert_eq!(first, last);
            let bottom = c.points[24];
            assert!(bottom[0].abs() < 1e-6 && (bottom[1] + s.phi_pnt()).abs() < 1e-6 * s.phi_pnt(), "{bottom:?}");
            // A rectangle with a symmetric layout gives a symmetric curve.
            for k in 1..24 {
                let (a, b) = (c.points[k], c.points[48 - k]);
                assert!((a[0] + b[0]).abs() < 1e-4 * s.po() * 0.5 && (a[1] - b[1]).abs() < 1e-4 * s.po(), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn contour_lies_on_the_surface() {
        let s = section();
        let surface = s.surface();
        let p = 0.3 * s.phi_pn_max();
        let contour = m_contour(&s, p, 36);
        assert!(contour.len() >= 36);
        for m in contour.iter().step_by(5) {
            let r = surface.ratio(p, m[0], m[1]);
            assert!((r.ratio - 1.0).abs() < 2e-3, "ratio {} at {m:?}", r.ratio);
        }
        assert!(m_contour(&s, 1.01 * s.phi_pn_max(), 36).is_empty());
    }
}
