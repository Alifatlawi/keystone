//! Tapered (non-prismatic) frame elements: the exact flexibility method.
//!
//! The properties of a tapered element vary along it ([`VaryingSection`]).
//! Its stiffness is the inverse of the flexibility of the cantilever fixed
//! at end i, integrated numerically along the flexible part:
//!
//! - axial: 1 / ∫ ds/EA; torsion: 1 / ∫ ds/GJ;
//! - each bending plane: F = [[∫(l−s)²/EI + ∫1/GAs, ∫(l−s)/EI], [∫(l−s)/EI,
//!   ∫1/EI]] relates the tip translation and rotation to the tip force and
//!   moment; K_jj = F⁻¹ and the rest of the 4×4 block follows from
//!   equilibrium (V_i = −V_j, M_i = −M_j − V_j·l). This is exact for any
//!   variation of EI and GAs (Timoshenko beam), so a tapered member needs no
//!   subdivision; for a constant section it reproduces the prismatic matrix
//!   to round-off.
//!
//! Fixed-end forces use the same cantilever: the tip translation and
//! rotation under the span loads are ∫ M_c·(l−s)/EI + ∫ V_c/GAs and
//! ∫ M_c/EI, where M_c(s), V_c(s) are the moment and shear of the loads
//! beyond s (and ∫κ(s)·(l−s), ∫κ(s) for a free thermal curvature κ, which
//! grows where the section is shallower), and the tip forces that cancel
//! them are F⁻¹ times their negative.
//!
//! The geometric stiffness for P-Delta is P·∫ θ_a θ_b ds with the exact
//! slopes θ(s) of the unloaded tapered beam under unit end displacements
//! (bending only, like the prismatic element's Hermite cubics, which they
//! become for a constant EI).
//!
//! Integration: the flexible part is split at the segment ends (where the
//! variation changes or the section steps) and further until EA, EI33 and
//! EI22 change by at most a factor of 2 inside a piece; each piece gets an
//! 8-point Gauss–Legendre rule (exact to degree 15). Fixed-end forces also
//! split at every load discontinuity (load ends, point loads, moments), so
//! every integrand is smooth on every piece: the integrals are exact to
//! round-off for practical tapers (1/EI of a rectangle whose depth halves,
//! within a factor-2 piece, is integrated to about 1e-20).
//!
//! The section, mass and weight per length at a point come from the core's
//! [`TaperLayout`] (exact properties of the interpolated shape, or SAP2000's
//! interpolation rules) with the material and the property modifiers.

use super::*;
use keystone_core::{PropertyModifiers, SectionProperties, TaperLayout};
use nalgebra::Matrix2;
use std::sync::OnceLock;

/// Gauss–Legendre, 8 points on [−1, 1] (abscissa, weight).
const GAUSS8: [(f64, f64); 8] = [
    (-0.960_289_856_497_536_3, 0.101_228_536_290_376_26),
    (-0.796_666_477_413_626_7, 0.222_381_034_453_374_47),
    (-0.525_532_409_916_329, 0.313_706_645_877_887_3),
    (-0.183_434_642_495_649_8, 0.362_683_783_378_362),
    (0.183_434_642_495_649_8, 0.362_683_783_378_362),
    (0.525_532_409_916_329, 0.313_706_645_877_887_3),
    (0.796_666_477_413_626_7, 0.222_381_034_453_374_47),
    (0.960_289_856_497_536_3, 0.101_228_536_290_376_26),
];

/// Largest change (ratio) of EA, EI33 or EI22 inside one integration piece.
const PIECE_RATIO: f64 = 2.0;
/// Most integration pieces per segment.
const MAX_PIECES: usize = 64;

/// Material constants an element's properties are made from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SectionMaterial {
    pub e: f64,
    pub g: f64,
    pub unit_mass: f64,
    pub unit_weight: f64,
    pub alpha: f64,
}

/// Element properties of a section with a material and modifiers (the one
/// formula for prismatic and tapered elements).
pub fn element_props(p: &SectionProperties, mat: &SectionMaterial, m: &PropertyModifiers) -> ElementProps {
    let area = p.area * m.area;
    ElementProps {
        ea: mat.e * area,
        gj: mat.g * p.torsion * m.torsion,
        ei33: mat.e * p.i33 * m.i33,
        ei22: mat.e * p.i22 * m.i22,
        gas2: mat.g * p.as2 * m.as2,
        gas3: mat.g * p.as3 * m.as3,
        mass_per_length: mat.unit_mass * p.area * m.mass,
        weight_per_length: mat.unit_weight * p.area * m.weight,
        thermal_per_degree: mat.e * area * mat.alpha,
        ea_restrained: mat.e * area,
        principal_angle: 0.0,
    }
}

/// Flexibility integrals of a span (positions relative to its start, `l`
/// its length).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpanFlexibility {
    pub l: f64,
    /// ∫ ds/EA, ∫ ds/GJ (infinite when the stiffness vanishes somewhere).
    pub axial: f64,
    pub torsion: f64,
    /// Per bending plane (0: EI33/GAs2, 1: EI22/GAs3): [∫1/EI, ∫(l−s)/EI,
    /// ∫(l−s)²/EI, ∫1/GAs]; `None` without bending stiffness.
    pub bending: [Option<[f64; 4]>; 2],
    /// Per plane: geometric stiffness per unit axial force (plane DOFs v_i,
    /// θ_i, v_j, θ_j).
    pub geometric: [[[f64; 4]; 4]; 2],
}

/// Section properties along a tapered element.
#[derive(Debug, Clone)]
pub struct VaryingSection {
    layout: TaperLayout,
    material: SectionMaterial,
    modifiers: PropertyModifiers,
    /// Position along the object (as the layout measures it) of the
    /// element's joint i end, and d(object position)/d(element position).
    x0: f64,
    dxds: f64,
    /// Element length.
    length: f64,
    /// Depth and width the thermal-gradient curvature is given for (those of
    /// the section's own shape, at joint i of the object).
    reference_outline: (f64, f64),
    /// Element positions where the properties stop being smooth.
    breaks: Vec<f64>,
    /// The element's flexible part (from, to) and its integrals for the
    /// properties here (no stiffness factors).
    flexible: (f64, f64),
    flex: SpanFlexibility,
    /// Mean properties over the flexible part (the element's `props`; with
    /// the restrained thermal force α·l/∫ds/EA).
    pub nominal: ElementProps,
}

impl VaryingSection {
    /// The section of an element covering object positions `x0` to `x1` of a
    /// laid-out taper, `length` long, flexible from `flexible.0` to
    /// `flexible.1` (element positions).
    pub fn new(
        layout: TaperLayout,
        material: SectionMaterial,
        modifiers: PropertyModifiers,
        reference_outline: (f64, f64),
        (x0, x1): (f64, f64),
        length: f64,
        flexible: (f64, f64),
    ) -> Self {
        let dxds = if length > 0.0 { (x1 - x0) / length } else { 0.0 };
        let mut breaks: Vec<f64> = layout
            .breaks()
            .into_iter()
            .filter(|_| dxds > 0.0)
            .map(|x| (x - x0) / dxds)
            .filter(|&s| s > 1e-12 * length && s < length * (1.0 - 1e-12))
            .collect();
        breaks.sort_by(f64::total_cmp);
        let mut v = Self {
            layout,
            material,
            modifiers,
            x0,
            dxds,
            length,
            reference_outline,
            breaks,
            flexible,
            flex: SpanFlexibility::default(),
            nominal: ElementProps::default(),
        };
        v.flex = v.flexibility(flexible.0, flexible.1);
        v.nominal = v.mean_props(flexible.0, flexible.1);
        v
    }

    /// Element properties at element position `s` (modifiers applied, no
    /// stiffness factors).
    pub fn at(&self, s: f64) -> ElementProps {
        let p = self.layout.properties_at(self.x0 + s * self.dxds);
        element_props(&p, &self.material, &self.modifiers)
    }

    /// Overall depth and width at element position `s`.
    pub fn outline_at(&self, s: f64) -> (f64, f64) {
        self.layout.outline_at(self.x0 + s * self.dxds)
    }

    /// Factor on the given (reference) thermal curvature at `s`: the
    /// reference depth (plane 0) or width (plane 1) over the one at `s`.
    pub fn curvature_factor(&self, s: f64, plane: usize) -> f64 {
        let (d, w) = self.outline_at(s);
        let (h, h0) = if plane == 0 { (d, self.reference_outline.0) } else { (w, self.reference_outline.1) };
        if h > 0.0 && h0 > 0.0 { h0 / h } else { 1.0 }
    }

    /// Integration pieces covering [a, b]: split at the segment ends and
    /// until EA, EI33 and EI22 change by at most [`PIECE_RATIO`] in each.
    pub fn pieces(&self, a: f64, b: f64) -> Vec<(f64, f64)> {
        let mut cuts = vec![a];
        cuts.extend(self.breaks.iter().copied().filter(|&s| s > a && s < b));
        cuts.push(b);
        let mut out = Vec::new();
        for w in cuts.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            if hi <= lo {
                continue;
            }
            let probe = [self.at(lo + 1e-9 * (hi - lo)), self.at(0.5 * (lo + hi)), self.at(hi - 1e-9 * (hi - lo))];
            let ratio = |f: fn(&ElementProps) -> f64| {
                let (mn, mx) = probe.iter().map(f).fold((f64::INFINITY, 0.0f64), |(mn, mx), v| (mn.min(v), mx.max(v)));
                if mn > 0.0 { mx / mn } else { 1.0 }
            };
            let r = ratio(|p| p.ea).max(ratio(|p| p.ei33)).max(ratio(|p| p.ei22));
            let n = ((r.ln() / PIECE_RATIO.ln()).ceil() as usize).clamp(1, MAX_PIECES);
            let h = (hi - lo) / n as f64;
            for k in 0..n {
                let end = if k + 1 == n { hi } else { lo + (k + 1) as f64 * h };
                out.push((lo + k as f64 * h, end));
            }
        }
        out
    }

    /// Gauss points (position, weight) over [a, b] with extra cuts at `cuts`.
    pub fn points(&self, a: f64, b: f64, cuts: &[f64]) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for (lo, hi) in self.pieces(a, b) {
            let mut c: Vec<f64> = cuts.iter().copied().filter(|&x| x > lo && x < hi).collect();
            c.sort_by(f64::total_cmp);
            c.dedup();
            let mut start = lo;
            for end in c.into_iter().chain(std::iter::once(hi)) {
                let (h, m) = (0.5 * (end - start), 0.5 * (end + start));
                out.extend(GAUSS8.iter().map(|&(x, w)| (m + h * x, w * h)));
                start = end;
            }
        }
        out
    }

    /// Mean properties over [a, b]; the thermal force is α·l/∫ds/EA.
    fn mean_props(&self, a: f64, b: f64) -> ElementProps {
        let l = b - a;
        if l <= 0.0 {
            return self.at(a);
        }
        let mut sum = ElementProps::default();
        let mut inv_ea = 0.0;
        for (s, w) in self.points(a, b, &[]) {
            let p = self.at(s);
            sum.ea += w * p.ea;
            sum.gj += w * p.gj;
            sum.ei33 += w * p.ei33;
            sum.ei22 += w * p.ei22;
            sum.gas2 += w * p.gas2;
            sum.gas3 += w * p.gas3;
            sum.mass_per_length += w * p.mass_per_length;
            sum.weight_per_length += w * p.weight_per_length;
            inv_ea += if p.ea > 0.0 { w / p.ea } else { f64::INFINITY };
        }
        ElementProps {
            ea: sum.ea / l,
            gj: sum.gj / l,
            ei33: sum.ei33 / l,
            ei22: sum.ei22 / l,
            gas2: sum.gas2 / l,
            gas3: sum.gas3 / l,
            mass_per_length: sum.mass_per_length / l,
            weight_per_length: sum.weight_per_length / l,
            thermal_per_degree: if inv_ea.is_finite() && inv_ea > 0.0 { self.material.alpha * l / inv_ea } else { 0.0 },
            ea_restrained: if inv_ea.is_finite() && inv_ea > 0.0 { l / inv_ea } else { 0.0 },
            principal_angle: 0.0,
        }
    }

    /// Flexibility integrals of the span [a, b] (element positions).
    pub fn flexibility(&self, a: f64, b: f64) -> SpanFlexibility {
        let l = b - a;
        let mut out = SpanFlexibility { l, ..Default::default() };
        if l <= 0.0 {
            return out;
        }
        let pieces = self.pieces(a, b);
        // Values at the Gauss points of each piece.
        let mut pts: Vec<(f64, f64, ElementProps)> = Vec::with_capacity(8 * pieces.len());
        for &(lo, hi) in &pieces {
            let (h, m) = (0.5 * (hi - lo), 0.5 * (hi + lo));
            for &(x, w) in &GAUSS8 {
                let s = m + h * x;
                pts.push((s - a, w * h, self.at(s)));
            }
        }
        let inv = |v: f64| if v > 0.0 { 1.0 / v } else { f64::INFINITY };
        out.axial = pts.iter().map(|(_, w, p)| w * inv(p.ea)).sum();
        out.torsion = pts.iter().map(|(_, w, p)| w * inv(p.gj)).sum();
        for plane in 0..2 {
            let ei = |p: &ElementProps| if plane == 0 { p.ei33 } else { p.ei22 };
            let gas = |p: &ElementProps| if plane == 0 { p.gas2 } else { p.gas3 };
            if pts.iter().any(|(_, _, p)| !(ei(p) > 0.0)) {
                continue;
            }
            let shear = if pts.iter().all(|(_, _, p)| gas(p) > 0.0) { pts.iter().map(|(_, w, p)| w / gas(p)).sum() } else { 0.0 };
            let (mut c0, mut c1, mut c2) = (0.0, 0.0, 0.0);
            for (r, w, p) in &pts {
                let f = w / ei(p);
                c0 += f;
                c1 += f * (l - r);
                c2 += f * (l - r) * (l - r);
            }
            out.bending[plane] = Some([c0, c1, c2, shear]);
            out.geometric[plane] = geometric_per_unit_axial(&pieces, l, &pts, ei, [c0, c1, c2]);
        }
        out
    }

    /// The flexibility of span [a, b] with stiffness factors `f` (EA, GJ,
    /// EI33, EI22, GAs2, GAs3 over the properties here).
    fn scaled_flexibility(&self, a: f64, b: f64, f: &[f64; 6]) -> SpanFlexibility {
        let mut x = if (a, b) == self.flexible { self.flex } else { self.flexibility(a, b) };
        x.axial /= f[0];
        x.torsion /= f[1];
        for (plane, (fe, fs)) in [(f[2], f[4]), (f[3], f[5])].into_iter().enumerate() {
            if let Some(c) = &mut x.bending[plane] {
                for v in &mut c[..3] {
                    *v /= fe;
                }
                c[3] /= fs;
            }
        }
        x
    }

    /// Total mass of the element at each end ([joint i, joint j]): ∫ m(s)
    /// shared by the lever rule, so the total and its first moment are kept.
    pub fn end_masses(&self) -> [f64; 2] {
        let l = self.length;
        let mut m = [0.0; 2];
        for (s, w) in self.points(0.0, l, &[]) {
            let q = w * self.at(s).mass_per_length;
            m[0] += q * (1.0 - s / l);
            m[1] += q * s / l;
        }
        m
    }

    /// Self weight per length as piecewise linear stretches (from, to,
    /// value at from, value at to) along the element.
    pub fn weight_pieces(&self) -> Vec<(f64, f64, f64, f64)> {
        let mut out = Vec::new();
        for (lo, hi) in self.pieces(0.0, self.length) {
            let mid = 0.5 * (lo + hi);
            let w = |s: f64| self.at(s).weight_per_length;
            let (a, m, b) = (w(lo + 1e-12 * (hi - lo)), w(mid), w(hi - 1e-12 * (hi - lo)));
            out.push((lo, mid, a, m));
            out.push((mid, hi, m, b));
        }
        out
    }
}

/// Geometric stiffness per unit axial force of a bending plane: ∫ θ_a θ_b
/// with θ the exact bending slopes under unit end displacements (v_i, θ_i,
/// v_j, θ_j). `pts` are the Gauss points of `pieces` (8 per piece, positions
/// relative to the span start), `c` the bending flexibility integrals.
fn geometric_per_unit_axial(
    pieces: &[(f64, f64)],
    l: f64,
    pts: &[(f64, f64, ElementProps)],
    ei: impl Fn(&ElementProps) -> f64,
    c: [f64; 3],
) -> [[f64; 4]; 4] {
    let k = bending_block_4(c, 0.0, l);
    // C0(r) = ∫₀ʳ 1/EI, C1(r) = ∫₀ʳ s/EI at every Gauss point.
    let q = spectral_integration();
    let mut cum = Vec::with_capacity(pts.len());
    let (mut base0, mut base1) = (0.0, 0.0);
    for (m, &(lo, hi)) in pieces.iter().enumerate() {
        let h = 0.5 * (hi - lo);
        let f0: Vec<f64> = (0..8).map(|j| 1.0 / ei(&pts[8 * m + j].2)).collect();
        let f1: Vec<f64> = (0..8).map(|j| pts[8 * m + j].0 / ei(&pts[8 * m + j].2)).collect();
        for j in 0..8 {
            let i0: f64 = (0..8).map(|t| q[j][t] * f0[t]).sum::<f64>() * h;
            let i1: f64 = (0..8).map(|t| q[j][t] * f1[t]).sum::<f64>() * h;
            cum.push((base0 + i0, base1 + i1));
        }
        base0 += h * (0..8).map(|t| GAUSS8[t].1 * f0[t]).sum::<f64>();
        base1 += h * (0..8).map(|t| GAUSS8[t].1 * f1[t]).sum::<f64>();
    }
    // Slope under unit DOF d: θ(r) = θ_i − M_i·C0(r) + V_i·C1(r) with the end
    // forces at i of the bending-only stiffness.
    let slope = |d: usize, n: usize| -> f64 {
        let theta_i = if d == 1 { 1.0 } else { 0.0 };
        theta_i - k[1][d] * cum[n].0 + k[0][d] * cum[n].1
    };
    let mut g = [[0.0; 4]; 4];
    for (n, (_, w, _)) in pts.iter().enumerate() {
        let th: [f64; 4] = std::array::from_fn(|d| slope(d, n));
        for x in 0..4 {
            for y in 0..4 {
                g[x][y] += w * th[x] * th[y];
            }
        }
    }
    g
}

/// The 4×4 bending stiffness (plane DOFs v_i, θ_i, v_j, θ_j) from the
/// cantilever flexibility integrals [∫1/EI, ∫(l−s)/EI, ∫(l−s)²/EI] and
/// ∫1/GAs.
fn bending_block_4(c: [f64; 3], shear: f64, l: f64) -> [[f64; 4]; 4] {
    let f = Matrix2::new(c[2] + shear, c[1], c[1], c[0]);
    let Some(kjj) = f.try_inverse() else { return [[0.0; 4]; 4] };
    // Forces at i from those at j: [V_i, M_i] = E·[V_j, M_j].
    let e = Matrix2::new(-1.0, 0.0, -l, -1.0);
    let kij = e * kjj;
    let kii = kij * e.transpose();
    let kji = kjj * e.transpose();
    let mut k = [[0.0; 4]; 4];
    for r in 0..2 {
        for c in 0..2 {
            k[r][c] = kii[(r, c)];
            k[r][c + 2] = kij[(r, c)];
            k[r + 2][c] = kji[(r, c)];
            k[r + 2][c + 2] = kjj[(r, c)];
        }
    }
    k
}

/// Q[j][k] = ∫ from −1 to ξ_j of the Lagrange polynomial ℓ_k through the
/// 8 Gauss points (so ∫ from −1 to ξ_j of f ≈ Σ_k Q[j][k]·f(ξ_k)).
fn spectral_integration() -> &'static [[f64; 8]; 8] {
    static Q: OnceLock<[[f64; 8]; 8]> = OnceLock::new();
    Q.get_or_init(|| {
        let lagrange = |k: usize, x: f64| -> f64 {
            (0..8).filter(|&i| i != k).map(|i| (x - GAUSS8[i].0) / (GAUSS8[k].0 - GAUSS8[i].0)).product()
        };
        std::array::from_fn(|j| {
            let top = GAUSS8[j].0;
            let h = 0.5 * (top + 1.0);
            std::array::from_fn(|k| GAUSS8.iter().map(|&(x, w)| w * h * lagrange(k, -1.0 + h * (x + 1.0))).sum())
        })
    })
}

impl FrameElement {
    /// Stiffness factors of this element over its varying section's own
    /// properties (the direct analysis method scales `props`).
    fn stiffness_factors(&self, v: &VaryingSection) -> [f64; 6] {
        let r = |x: f64, y: f64| if y > 0.0 { x / y } else { 1.0 };
        let (p, n) = (&self.props, &v.nominal);
        [r(p.ea, n.ea), r(p.gj, n.gj), r(p.ei33, n.ei33), r(p.ei22, n.ei22), r(p.gas2, n.gas2), r(p.gas3, n.gas3)]
    }

    /// Properties at element position `s` (the constant ones of a prismatic
    /// element).
    pub fn props_at(&self, s: f64) -> ElementProps {
        match &self.varying {
            None => self.props,
            Some(v) => {
                let f = self.stiffness_factors(v);
                let mut p = v.at(s);
                p.ea *= f[0];
                p.gj *= f[1];
                p.ei33 *= f[2];
                p.ei22 *= f[3];
                p.gas2 *= f[4];
                p.gas3 *= f[5];
                p
            }
        }
    }

    /// The free thermal curvature at `s` for plane 0 (u2) or 1 (u3), given
    /// its value `kappa` for the section's reference depth.
    pub(super) fn curvature_at(&self, kappa: f64, s: f64, plane: usize) -> f64 {
        match &self.varying {
            Some(v) if kappa != 0.0 => kappa * v.curvature_factor(s, plane),
            _ => kappa,
        }
    }

    /// Mass at each end of the element (lumped; tapered: by the lever rule).
    pub fn end_masses(&self) -> [f64; 2] {
        match &self.varying {
            None => {
                let half = 0.5 * self.props.mass_per_length * self.length;
                [half, half]
            }
            Some(v) => {
                let f = if v.nominal.mass_per_length > 0.0 { self.props.mass_per_length / v.nominal.mass_per_length } else { 1.0 };
                v.end_masses().map(|m| m * f)
            }
        }
    }

    /// Elastic + geometric stiffness of the span [a, b] of a tapered element.
    pub(super) fn varying_span_stiffness(&self, v: &VaryingSection, a: f64, b: f64, axial: f64) -> Mat12 {
        let x = v.scaled_flexibility(a, b, &self.stiffness_factors(v));
        let mut k = Mat12::zeros();
        let l = x.l;
        if x.axial.is_finite() && x.axial > 0.0 {
            let ka = 1.0 / x.axial;
            k[(0, 0)] = ka;
            k[(6, 6)] = ka;
            k[(0, 6)] = -ka;
            k[(6, 0)] = -ka;
        }
        if x.torsion.is_finite() && x.torsion > 0.0 {
            let kt = 1.0 / x.torsion;
            k[(3, 3)] = kt;
            k[(9, 9)] = kt;
            k[(3, 9)] = -kt;
            k[(9, 3)] = -kt;
        }
        for (plane, idx, sign) in [(0, [1, 5, 7, 11], 1.0), (1, [2, 4, 8, 10], -1.0)] {
            let Some(c) = x.bending[plane] else { continue };
            let kb = bending_block_4([c[0], c[1], c[2]], c[3], l);
            let s = [1.0, sign, 1.0, sign];
            for r in 0..4 {
                for q in 0..4 {
                    k[(idx[r], idx[q])] += s[r] * s[q] * kb[r][q];
                    if axial != 0.0 {
                        k[(idx[r], idx[q])] += s[r] * s[q] * axial * x.geometric[plane][r][q];
                    }
                }
            }
        }
        k
    }

    /// Fixed-end forces of the span [ai, hi] of a tapered element (forces on
    /// the element at the span ends, local axes); point loads and moments at
    /// `hi` count only when `closed`.
    pub(super) fn varying_fixed_end_forces(&self, v: &VaryingSection, loads: &ElemLoads, ai: f64, hi: f64, closed: bool) -> Vec12 {
        let mut f = Vec12::zeros();
        let x = v.scaled_flexibility(ai, hi, &self.stiffness_factors(v));
        let lf = hi - ai;
        if lf <= 0.0 {
            return f;
        }
        let in_span = |m: &PointLoad| m.x >= ai && (m.x < hi || (closed && m.x <= hi));
        // Discontinuities of the load functions.
        let mut cuts: Vec<f64> = Vec::new();
        for d in &loads.dist {
            cuts.extend([d.a, d.b]);
        }
        cuts.extend(loads.point.iter().map(|p| p.x));
        cuts.extend(loads.moment.iter().map(|p| p.x));
        let pts = v.points(ai, hi, &cuts);
        let props: Vec<ElementProps> = pts.iter().map(|&(s, _)| self.props_at(s)).collect();

        // Axial: tip elongation of the cantilever ∫ N(s)/EA, N the load beyond s.
        let axial_total = loads.integrate(0, ai, hi, closed, |_| 1.0);
        if x.axial.is_finite() && x.axial > 0.0 {
            let u: f64 = pts.iter().zip(&props).map(|(&(s, w), p)| w * loads.integrate(0, s, hi, closed, |_| 1.0) / p.ea).sum();
            let fj = -u / x.axial;
            f[6] = fj;
            f[0] = -axial_total - fj;
        } else {
            f[0] = -loads.integrate(0, ai, hi, closed, |s| (hi - s) / lf);
            f[6] = -axial_total - f[0];
        }
        f[0] += loads.thermal_force;
        f[6] -= loads.thermal_force;
        // Torques: shared in proportion to the torsional flexibility on each side.
        for m in loads.moment.iter().filter(|m| m.dir == 0 && in_span(m)) {
            let share = if x.torsion.is_finite() && x.torsion > 0.0 {
                pts.iter().zip(&props).filter(|(sw, _)| sw.0 < m.x).map(|(sw, p)| sw.1 / p.gj).sum::<f64>() / x.torsion
            } else {
                (m.x - ai) / lf
            };
            f[3] -= m.p * (1.0 - share);
            f[9] -= m.p * share;
        }

        for (plane, dir) in [(0usize, 1usize), (1, 2)] {
            let Some(c) = x.bending[plane] else { continue };
            let ei = |p: &ElementProps| if plane == 0 { p.ei33 } else { p.ei22 };
            let gas = |p: &ElementProps| if plane == 0 { p.gas2 } else { p.gas3 };
            let (maxis, msign) = if dir == 1 { (2, 1.0) } else { (1, -1.0) };
            let moments: Vec<(f64, f64)> = loads.moment.iter().filter(|m| m.dir == maxis && in_span(m)).map(|m| (m.x, msign * m.p)).collect();
            let kappa = loads.curvature[plane];
            let shear_on = c[3] > 0.0;
            // Cantilever fixed at ai: tip translation and rotation.
            let (mut v_load, mut th_load) = (0.0, 0.0);
            for (&(s, w), p) in pts.iter().zip(&props) {
                let mc = loads.integrate(dir, s, hi, closed, |a| a - s) + moments.iter().filter(|m| m.0 > s).map(|m| m.1).sum::<f64>();
                let k = mc / ei(p) + self.curvature_at(kappa, s, plane) + loads.curvature_strain[plane];
                th_load += w * k;
                v_load += w * k * (hi - s);
                if shear_on {
                    v_load += w * loads.integrate(dir, s, hi, closed, |_| 1.0) / gas(p);
                }
            }
            let (f11, f12, f22) = (c[2] + c[3], c[1], c[0]);
            let det = f11 * f22 - f12 * f12;
            let vj = -(f22 * v_load - f12 * th_load) / det;
            let mj = -(-f12 * v_load + f11 * th_load) / det;
            let total = loads.integrate(dir, ai, hi, closed, |_| 1.0);
            let moment = loads.integrate(dir, ai, hi, closed, |a| a - ai) + moments.iter().map(|m| m.1).sum::<f64>();
            let (vi, mi) = (-vj - total, -mj - vj * lf - moment);
            if plane == 0 {
                f[1] = vi;
                f[5] = mi;
                f[7] = vj;
                f[11] = mj;
            } else {
                f[2] = vi;
                f[4] = -mi;
                f[8] = vj;
                f[10] = -mj;
            }
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{SectionShape, Taper};

    const MAT: SectionMaterial = SectionMaterial { e: 2.0e11, g: 8.0e10, unit_mass: 7850.0, unit_weight: 77_000.0, alpha: 1.2e-5 };

    fn general(scale: f64) -> SectionShape {
        SectionShape::General(SectionProperties {
            area: 0.01 * scale,
            torsion: 1.0e-5 * scale,
            i33: 2.0e-4 * scale,
            i22: 5.0e-5 * scale,
            as2: 0.004 * scale,
            as3: 0.005 * scale,
            ..Default::default()
        })
    }

    fn element(l: f64, shape: &SectionShape, taper: Option<Taper>, rigid: (f64, f64)) -> FrameElement {
        let props = element_props(&shape.properties(), &MAT, &PropertyModifiers::ONE);
        let mut e = FrameElement {
            length: l,
            rigid_i: rigid.0,
            rigid_j: rigid.1,
            rot: Matrix3::identity(),
            props,
            releases: [false; 12],
            release_springs: [0.0; 12],
            eccentricity: None,
            foundation: None,
            varying: None,
        };
        if let Some(t) = taper {
            let v = VaryingSection::new(t.layout(shape, l), MAT, PropertyModifiers::ONE, shape.outline(), (0.0, l), l, (rigid.0, l - rigid.1));
            e.props = v.nominal;
            e.varying = Some(std::sync::Arc::new(v));
        }
        e
    }

    fn mixed_loads() -> ElemLoads {
        ElemLoads {
            dist: vec![
                DistLoad { dir: 1, a: 0.5, b: 3.5, wa: -3.0e3, wb: -1.0e3 },
                DistLoad { dir: 2, a: 0.0, b: 5.0, wa: 2.0e3, wb: 2.0e3 },
                DistLoad { dir: 0, a: 1.0, b: 4.0, wa: 5.0e2, wb: -1.0e3 },
            ],
            point: vec![PointLoad { dir: 1, x: 2.0, p: -7.0e3 }, PointLoad { dir: 2, x: 4.5, p: 4.0e3 }, PointLoad { dir: 0, x: 0.1, p: 1.0e3 }],
            moment: vec![PointLoad { dir: 2, x: 1.3, p: 5.0e3 }, PointLoad { dir: 1, x: 2.7, p: -3.0e3 }, PointLoad { dir: 0, x: 3.1, p: 2.0e3 }],
            thermal_force: 4.0e4,
            curvature: [1.0e-4, -2.0e-4],
            curvature_strain: [0.0; 2],
        }
    }

    fn max_diff(a: &[f64], b: &[f64]) -> (f64, f64) {
        let d = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        let s = a.iter().map(|x| x.abs()).fold(0.0, f64::max);
        (d, s)
    }

    /// A "tapered" section whose ends are equal gives the prismatic element
    /// to round-off: stiffness (shear, P-Delta, releases, rigid offsets),
    /// fixed-end forces of every load type, the deflected shape and masses.
    #[test]
    fn constant_taper_is_the_prismatic_element() {
        let shape = general(1.0);
        let taper = Taper::linear(shape.clone());
        for (rigid, released) in [((0.0, 0.0), false), ((0.3, 0.2), true)] {
            let mut a = element(5.0, &shape, None, rigid);
            let mut b = element(5.0, &shape, Some(taper.clone()), rigid);
            assert!(b.varying.is_some());
            if released {
                for e in [&mut a, &mut b] {
                    e.releases[11] = true;
                    e.releases[4] = true;
                }
            }
            let loads = mixed_loads();
            let (ka, fa) = a.local_matrices(-2.0e5, &loads);
            let (kb, fb) = b.local_matrices(-2.0e5, &loads);
            let (d, s) = max_diff(ka.as_slice(), kb.as_slice());
            assert!(d <= 1e-12 * s, "stiffness: {d:e} of {s:e}");
            let (d, s) = max_diff(fa.as_slice(), fb.as_slice());
            assert!(d <= 1e-12 * s, "fixed-end forces: {d:e} of {s:e}\n{fa}\n{fb}");
            // Recovery: the deflected shape from the same end forces.
            let u = Vec12::from_fn(|i, _| 1e-3 * (i as f64 + 1.0).sin());
            let end = ka * u + fa;
            let xs: Vec<f64> = (0..=10).map(|k| 0.5 * k as f64).collect();
            let da: Vec<f64> = a.deflections(&end, &loads, &u, &xs).into_iter().flatten().collect();
            let db: Vec<f64> = b.deflections(&end, &loads, &u, &xs).into_iter().flatten().collect();
            let (d, s) = max_diff(&da, &db);
            assert!(d <= 1e-12 * s, "deflections: {d:e} of {s:e}");
            let (ma, mb) = (a.end_masses(), b.end_masses());
            assert!((ma[0] - mb[0]).abs() <= 1e-12 * ma[0] && (ma[1] - mb[1]).abs() <= 1e-12 * ma[1]);
        }
    }

    /// The exact slopes of a constant beam are Hermite cubics, so the
    /// integrated geometric stiffness is the consistent one.
    #[test]
    fn geometric_stiffness_of_a_constant_beam_is_consistent() {
        let shape = general(1.0);
        let b = element(4.0, &shape, Some(Taper::linear(shape.clone())), (0.0, 0.0));
        let p = 1.0e7;
        let kg = (b.local_matrices(p, &ElemLoads::default()).0 - b.local_matrices(0.0, &ElemLoads::default()).0) / p;
        let mut expect = Mat12::zeros();
        geometric_block(&mut expect, [1, 5, 7, 11], 1.0, 4.0, 1.0);
        geometric_block(&mut expect, [2, 4, 8, 10], 1.0, 4.0, -1.0);
        let (d, s) = max_diff(kg.as_slice(), expect.as_slice());
        assert!(d <= 1e-12 * s, "{d:e} of {s:e}");
    }

    /// Stiffness and loads of a real taper: symmetric, free of rigid-body
    /// forces, and the fixed-end forces in equilibrium with the loads.
    #[test]
    fn tapered_element_is_consistent() {
        let start = SectionShape::ISection { depth: 0.8, flange_width: 0.25, flange_thickness: 0.02, web_thickness: 0.01, root_radius: 0.0 };
        let end = SectionShape::ISection { depth: 0.4, flange_width: 0.2, flange_thickness: 0.015, web_thickness: 0.008, root_radius: 0.0 };
        let e = element(6.0, &start, Some(Taper::linear(end)), (0.0, 0.0));
        let k = e.local_matrices(-1.0e5, &ElemLoads::default()).0;
        assert!((k - k.transpose()).abs().max() <= 1e-9 * k.abs().max());
        let mut u = Vec12::zeros();
        for b in [0, 6] {
            u[b + 1] = 1.0;
            u[b + 2] = -0.5;
        }
        assert!((k * u).norm() <= 1e-9 * k.abs().max());
        let loads = ElemLoads { thermal_force: 0.0, curvature: [0.0; 2], ..mixed_loads() };
        let f = e.local_matrices(0.0, &loads).1;
        // Σ forces on the element (end forces + loads) = 0 in each direction.
        for d in 0..3 {
            let total = loads.integrate(d, 0.0, 6.0, true, |_| 1.0);
            assert!((f[d] + f[6 + d] + total).abs() <= 1e-9 * total.abs().max(1.0), "direction {d}");
        }
        // Moments about joint i, about local 3: M_i + M_j + V_j·L + Σ q·x + Σ m = 0.
        let m3 = f[5] + f[11] + 6.0 * f[7] + loads.integrate(1, 0.0, 6.0, true, |x| x) + loads.moments(2, 0.0, 6.0, true);
        assert!(m3.abs() <= 1e-8 * f[5].abs().max(1.0), "{m3}");
    }
}
