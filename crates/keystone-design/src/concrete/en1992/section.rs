//! Column section resultants to EN 1992-1-1 6.1 (strain compatibility).
//!
//! Plane sections remain plane (6.1(2)); the concrete follows the
//! parabola-rectangle diagram with fcd (3.1.7(1)) and carries no tension;
//! the reinforcement is elastic–perfectly plastic at ±fyd (3.2.7(2) b, no
//! strain limit on the horizontal branch). The strain plane pivots as in
//! Figure 6.1: εcu2 at the most compressed fibre while the neutral axis lies
//! within the section (depth c ≤ H, H being the section extent normal to the
//! neutral axis), and εc2 at the depth (1 − εc2/εcu2)·H once the whole
//! section is compressed (c > H); c → ∞ is the uniform strain εc2.
//!
//! The compressed concrete is integrated with Gauss–Legendre quadrature in
//! the direction normal to the neutral axis, split where the stress law or
//! the section width changes slope (exact for the n = 2 parabola of concrete
//! up to C50/60 on rectangles; circles are integrated over the polar angle,
//! where the integrand is smooth). Bars inside the compression zone displace
//! the concrete stress at their strain.
//!
//! Coordinates and signs follow [`crate::concrete::section`].

use super::params::Ec2Material;
use crate::concrete::section::{ColumnSection, ColumnShape, InteractionPoint};

/// Six-point Gauss–Legendre rule on [−1, 1]: (node, weight).
const GAUSS: [(f64, f64); 6] = [
    (-0.932_469_514_203_152, 0.171_324_492_379_170),
    (-0.661_209_386_466_265, 0.360_761_573_048_139),
    (-0.238_619_186_083_197, 0.467_913_934_572_691),
    (0.238_619_186_083_197, 0.467_913_934_572_691),
    (0.661_209_386_466_265, 0.360_761_573_048_139),
    (0.932_469_514_203_152, 0.171_324_492_379_170),
];

/// Linear strain field ε(u) = k·(u − u0) along the compression direction
/// (u measured from the centroid), or a uniform strain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrainPlane {
    pub k: f64,
    pub u0: f64,
    pub uniform: Option<f64>,
}

impl StrainPlane {
    /// Strain plane of Figure 6.1 for a neutral axis at depth `c` below the
    /// extreme compression fibre `u_max` (section extent 2·u_max).
    pub fn new(m: &Ec2Material, u_max: f64, c: f64) -> Self {
        if !c.is_finite() {
            return Self { k: 0.0, u0: f64::NEG_INFINITY, uniform: Some(m.eps_c2) };
        }
        let extent = 2.0 * u_max;
        let k = if c <= extent {
            // Pivot B: εcu2 at the extreme fibre.
            m.eps_cu2 / c
        } else {
            // Pivot C: εc2 at the depth (1 − εc2/εcu2)·H.
            let dc = (1.0 - m.eps_c2 / m.eps_cu2) * extent;
            m.eps_c2 / (c - dc)
        };
        Self { k, u0: u_max - c, uniform: None }
    }

    pub fn at(&self, u: f64) -> f64 {
        self.uniform.unwrap_or(self.k * (u - self.u0))
    }

    /// Coordinate where the strain reaches `eps` (`None` for a uniform field).
    fn where_strain(&self, eps: f64) -> Option<f64> {
        (self.uniform.is_none() && self.k > 0.0).then(|| self.u0 + eps / self.k)
    }
}

/// Chord of the rectangle |y| ≤ h/2, |z| ≤ b/2 along the line n·p = u:
/// (length, midpoint).
fn rect_chord(h: f64, b: f64, n: [f64; 2], u: f64) -> (f64, [f64; 2]) {
    // p = u·n + t·(−n1, n0): y = u·n0 − t·n1, z = u·n1 + t·n0.
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut slab = |coef: f64, base: f64, half: f64| {
        // half-width constraint |base + coef·t| ≤ half
        if coef.abs() < 1e-14 {
            if base.abs() > half + 1e-15 {
                lo = 1.0;
                hi = 0.0;
            }
        } else {
            let a = (-half - base) / coef;
            let c = (half - base) / coef;
            lo = lo.max(a.min(c));
            hi = hi.min(a.max(c));
        }
    };
    slab(-n[1], u * n[0], h / 2.0);
    slab(n[0], u * n[1], b / 2.0);
    if hi <= lo {
        return (0.0, [0.0, 0.0]);
    }
    let tm = 0.5 * (lo + hi);
    (hi - lo, [u * n[0] - tm * n[1], u * n[1] + tm * n[0]])
}

/// Concrete resultants (N, Σy·dN, Σz·dN) of the compressed zone.
fn concrete(sec: &ColumnSection, m: &Ec2Material, n: [f64; 2], strain: &StrainPlane, u_max: f64) -> (f64, f64, f64) {
    let lo = strain.u0.max(-u_max);
    let hi = u_max;
    if hi <= lo {
        return (0.0, 0.0, 0.0);
    }
    let mut breaks = vec![lo, hi];
    if let Some(u2) = strain.where_strain(m.eps_c2) {
        breaks.push(u2);
    }
    let (mut pn, mut sy, mut sz) = (0.0, 0.0, 0.0);
    match sec.shape {
        ColumnShape::Rectangle { h, b } => {
            for sy_ in [-1.0, 1.0] {
                for sz_ in [-1.0, 1.0] {
                    breaks.push(n[0] * sy_ * h / 2.0 + n[1] * sz_ * b / 2.0);
                }
            }
            breaks.retain(|&u| u >= lo && u <= hi);
            breaks.sort_by(f64::total_cmp);
            for w in breaks.windows(2) {
                let (a, c) = (w[0], w[1]);
                if c - a <= 1e-15 * (1.0 + u_max) {
                    continue;
                }
                let (mid, half) = (0.5 * (a + c), 0.5 * (c - a));
                for (x, wt) in GAUSS {
                    let u = mid + half * x;
                    let (len, centre) = rect_chord(h, b, n, u);
                    let f = m.sigma_c(strain.at(u)) * len * wt * half;
                    pn += f;
                    sy += f * centre[0];
                    sz += f * centre[1];
                }
            }
        }
        ColumnShape::Circle { d } => {
            let r = d / 2.0;
            let angle = |u: f64| (u / r).clamp(-1.0, 1.0).asin();
            let mut phis: Vec<f64> = breaks.iter().filter(|&&u| u >= lo && u <= hi).map(|&u| angle(u)).collect();
            phis.sort_by(f64::total_cmp);
            for w in phis.windows(2) {
                let (a, c) = (w[0], w[1]);
                if c - a <= 1e-15 {
                    continue;
                }
                let (mid, half) = (0.5 * (a + c), 0.5 * (c - a));
                for (x, wt) in GAUSS {
                    let phi = mid + half * x;
                    let u = r * phi.sin();
                    // dA = chord length · du = 2r·cos φ · r·cos φ dφ; chord centre at u·n.
                    let f = m.sigma_c(strain.at(u)) * 2.0 * r * r * phi.cos().powi(2) * wt * half;
                    pn += f;
                    sy += f * u * n[0];
                    sz += f * u * n[1];
                }
            }
        }
    }
    (pn, sy, sz)
}

/// Design resultants (NRd, MRd2, MRd3) of an EN 1992-1-1 section for the
/// neutral axis (θ, c); `phi` is 1 and `eps_t` the largest bar tension strain.
pub fn point(sec: &ColumnSection, m: &Ec2Material, theta: f64, c: f64) -> InteractionPoint {
    let n = [theta.cos(), theta.sin()];
    let ab = sec.bar_area;
    let (mut pn, mut sy, mut sz) = (0.0, 0.0, 0.0);
    if c <= 0.0 {
        for b in &sec.bars {
            let f = -m.fyd * ab;
            pn += f;
            sy += f * b[0];
            sz += f * b[1];
        }
        return InteractionPoint { theta, c: 0.0, pn, mn2: -sz, mn3: sy, eps_t: f64::INFINITY, phi: 1.0 };
    }
    let u_max = sec.u_max(n);
    let strain = StrainPlane::new(m, u_max, c);
    let (cn, cy, cz) = concrete(sec, m, n, &strain, u_max);
    pn += cn;
    sy += cy;
    sz += cz;
    let mut eps_min = f64::INFINITY;
    for b in &sec.bars {
        let eps = strain.at(n[0] * b[0] + n[1] * b[1]);
        eps_min = eps_min.min(eps);
        let f = (m.sigma_s(eps) - m.sigma_c(eps)) * ab;
        pn += f;
        sy += f * b[0];
        sz += f * b[1];
    }
    InteractionPoint {
        theta,
        c,
        pn,
        mn2: -sz,
        mn3: sy,
        eps_t: if sec.bars.is_empty() { -m.eps_c2 } else { -eps_min },
        phi: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concrete::SectionLaw;
    use crate::concrete::aci318::{ConcreteMaterial, Confinement};
    use crate::concrete::en1992::Ec2Ndp;

    fn section(shape: ColumnShape) -> ColumnSection {
        let m = Ec2Material::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, &Ec2Ndp::default());
        let aci = ConcreteMaterial::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, 1.0);
        let s = match shape {
            ColumnShape::Rectangle { h, b } => ColumnSection::rectangular(h, b, 0.05, 2, 2, 0.0, aci, Confinement::Tied),
            ColumnShape::Circle { d } => ColumnSection::circular(d, 0.05, 6, 0.0, aci, Confinement::Tied),
        };
        s.with_law(SectionLaw::Ec2(m))
    }

    #[test]
    fn plain_concrete_block_matches_closed_form() {
        // Parabola-rectangle, x ≤ h, fck ≤ 50: C = (17/21)·fcd·b·x at 99/238·x from the top.
        let s = section(ColumnShape::Rectangle { h: 0.4, b: 0.3 });
        let p = s.point(0.0, 0.2);
        let c = 17.0 / 21.0 * 20.0e6 * 0.3 * 0.2;
        assert!((p.pn - c).abs() < 1e-6 * c, "{} vs {c}", p.pn);
        let arm = 0.2 - 99.0 / 238.0 * 0.2;
        assert!((p.mn3 - c * arm).abs() < 1e-6 * c * arm);
        assert!(p.mn2.abs() < 1e-6);
        // Uniform compression: fcd·Ac. Rotated axis, same resultant.
        assert!((s.point(0.3, f64::INFINITY).pn - 20.0e6 * 0.12).abs() < 1e-3);
        // The circle: whole section compressed uniformly gives fcd·π·r².
        let c = section(ColumnShape::Circle { d: 0.5 });
        let full = c.point(1.0, f64::INFINITY).pn;
        assert!((full - 20.0e6 * std::f64::consts::PI * 0.0625).abs() < 1e-6 * full);
        // Strain continuity at c = H between pivots B and C.
        let a = s.point(0.0, 0.4 - 1e-9);
        let b = s.point(0.0, 0.4 + 1e-9);
        assert!((a.pn - b.pn).abs() < 1e-3 * a.pn);
    }

    #[test]
    fn rotated_rectangle_is_consistent() {
        // A square bent about its diagonal: |M2| = |M3| by symmetry.
        let s = section(ColumnShape::Rectangle { h: 0.4, b: 0.4 });
        let p = s.point(std::f64::consts::FRAC_PI_4, 0.25);
        assert!((p.mn2.abs() - p.mn3.abs()).abs() < 1e-6 * p.mn3.abs());
    }
}
