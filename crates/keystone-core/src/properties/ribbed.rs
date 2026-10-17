//! Ribbed, waffle and hollow-block slabs: a shell section whose stiffness is
//! orthotropic and comes from the geometry of one rib module.
//!
//! The slab is a topping of thickness `hf` (the shell section's `thickness`)
//! on ribs of depth `hr` below it, trapezoidal (width `bt` under the topping,
//! `bb` at the bottom; equal for rectangular ribs). Ribs run along the
//! section's direction 1, which is the area's local 1 axis turned by `angle`
//! about local 3. A waffle slab also has ribs along direction 2 with the same
//! depth and widths. A hollow-block slab is a one-way ribbed slab whose
//! blocks between the ribs add weight but no stiffness.
//!
//! Stiffness per unit width (in the rib axes 1, 2; the shell's sign
//! conventions, κ12 = 2·∂²w/∂x∂y):
//!
//! * **Bending along the ribs:** D11 = E·I_T / s, I_T the second moment of
//!   area of the T-section of one module (flange width s = rib spacing)
//!   about its own centroid (Ugural, *Stresses in Plates and Shells*, Table
//!   6.1, plate reinforced by equidistant ribs, after Timoshenko and
//!   Woinowsky-Krieger, *Theory of Plates and Shells*, § 86). Waffle:
//!   D22 = E·I_T(s2) / s2 likewise.
//! * **Bending across one-way ribs:** the topping and the rib in series,
//!   D22 = E·s·hf³ / (12·[s − b + b·(hf / (hf + hr))³]) (same table), b the
//!   mean rib width.
//! * **Poisson coupling** D12 = 0 (same table).
//! * **Torsion:** D33 = G·hf³/12 + C/(2s) per rib family, C = G·J of the
//!   rib below the topping (J of a rectangle hr × b, Roark Table 10.1).
//! * **Membrane** (stated, no published table): along the ribs E·A_T / s (the
//!   whole module area), across one-way ribs E·t_s with
//!   t_s = s / ((s − b)/hf + b/(hf + hr)) (topping and rib in series), in-plane
//!   shear G·hf, no Poisson coupling. The reference surface is the module's
//!   centroid; membrane–bending coupling from the ribs' eccentricity is not
//!   modelled (as for solid sections).
//! * **Transverse shear:** along the ribs G·b·(hf + hr)/s (the web carries the
//!   shear), not below the topping's 5/6·G·hf; across one-way ribs 5/6·G·t_s.
//!
//! Self-weight and mass come from the concrete volume per unit area (topping
//! plus ribs, minus the overlap of crossing waffle ribs) and, for hollow
//! blocks, the blocks' weight per unit area. Cracking is not included: use
//! the section's or the area's bending modifiers.

use serde::{Deserialize, Serialize};

/// The kind of a ribbed section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RibKind {
    /// One-way joists along direction 1.
    OneWay,
    /// Two-way ribs (coffers) along directions 1 and 2.
    Waffle,
    /// One-way joists along direction 1 with blocks between them (weight only).
    HollowBlock,
}

impl RibKind {
    pub const ALL: [RibKind; 3] = [Self::OneWay, Self::Waffle, Self::HollowBlock];

    pub fn label(self) -> &'static str {
        match self {
            Self::OneWay => "Ribbed (one-way joists)",
            Self::Waffle => "Waffle (two-way ribs)",
            Self::HollowBlock => "Hollow-block (joists with block infill)",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::OneWay => "Ribbed",
            Self::Waffle => "Waffle",
            Self::HollowBlock => "Hollow block",
        }
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Rib geometry of a ribbed, waffle or hollow-block shell section. The
/// topping thickness is the section's `thickness`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RibbedSlab {
    pub kind: RibKind,
    /// Depth of the ribs below the topping, m.
    pub rib_depth: f64,
    /// Rib width right under the topping, m.
    pub width_top: f64,
    /// Rib width at the bottom, m.
    pub width_bottom: f64,
    /// Centre-to-centre spacing of the ribs along direction 1 (measured
    /// along direction 2), m.
    pub spacing: f64,
    /// Waffle: spacing of the ribs along direction 2 (measured along
    /// direction 1), m. Not written when zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spacing_2: f64,
    /// Hollow block: weight of the blocks per unit area of slab, N/m². Not
    /// written when zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub block_weight: f64,
    /// Direction 1 (the ribs) from the area's local 1 axis about local 3,
    /// degrees (counter-clockwise seen from +3). Not written when zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
}

/// A T-section: one rib with its share of the topping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TSection {
    /// Area, m².
    pub area: f64,
    /// Depth of the centroid below the top of the topping, m.
    pub centroid: f64,
    /// Second moment of area about the horizontal centroidal axis, m⁴.
    pub inertia: f64,
}

/// T-section of flange width `b`, flange thickness `hf` and a trapezoidal
/// web of depth `hr` (width `bt` at the flange, `bb` at the bottom).
pub fn t_section(b: f64, hf: f64, hr: f64, bt: f64, bb: f64) -> TSection {
    let af = b * hf;
    let yf = 0.5 * hf;
    let i_f = b * hf.powi(3) / 12.0;
    let aw = 0.5 * (bt + bb) * hr;
    let (yw, i_w) = if bt + bb > 0.0 {
        (hf + hr * (bt + 2.0 * bb) / (3.0 * (bt + bb)), hr.powi(3) * (bt * bt + 4.0 * bt * bb + bb * bb) / (36.0 * (bt + bb)))
    } else {
        (hf, 0.0)
    };
    let area = af + aw;
    let centroid = (af * yf + aw * yw) / area;
    let inertia = i_f + af * (yf - centroid).powi(2) + i_w + aw * (yw - centroid).powi(2);
    TSection { area, centroid, inertia }
}

/// Torsion constant of a solid rectangle a × b (Roark, Table 10.1, case 4:
/// J = a·b³·[1/3 − 0.21·(b/a)·(1 − b⁴/(12·a⁴))], a ≥ b).
pub fn rectangle_torsion(a: f64, b: f64) -> f64 {
    let (a, b) = if a >= b { (a, b) } else { (b, a) };
    if a <= 0.0 || b <= 0.0 {
        return 0.0;
    }
    let r = b / a;
    a * b.powi(3) * (1.0 / 3.0 - 0.21 * r * (1.0 - r.powi(4) / 12.0))
}

/// Orthotropic plate stiffness per unit width in the rib axes (1 along the
/// ribs): membrane [F11, F22, F12] from [ε11, ε22, γ12], bending [M11, M22,
/// M12] from [κ11, κ22, κ12], transverse shear [V13, V23] from [γ13, γ23].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrthoStiffness {
    pub membrane: [[f64; 3]; 3],
    pub bending: [[f64; 3]; 3],
    pub shear: [[f64; 2]; 2],
}

impl OrthoStiffness {
    /// The matrices in axes turned by `angle` (radians) from the rib axes
    /// back: the stiffness in element axes when direction 1 of the ribs is at
    /// `angle` from the element's local 1 axis (D' = Tᵀ·D·T, T the strain
    /// transformation from element to rib axes).
    pub fn rotated(&self, angle: f64) -> Self {
        if angle == 0.0 {
            return *self;
        }
        let (s, c) = angle.sin_cos();
        // Engineering strains [e11, e22, g12] from element axes to rib axes.
        let t = [[c * c, s * s, c * s], [s * s, c * c, -c * s], [-2.0 * c * s, 2.0 * c * s, c * c - s * s]];
        let turn3 = |d: &[[f64; 3]; 3]| -> [[f64; 3]; 3] {
            std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|a| (0..3).map(|b| t[a][i] * d[a][b] * t[b][j]).sum::<f64>()).sum()))
        };
        // Transverse shear strains [g13, g23] from element to rib axes.
        let r = [[c, s], [-s, c]];
        let shear = std::array::from_fn(|i| std::array::from_fn(|j| (0..2).map(|a| (0..2).map(|b| r[a][i] * self.shear[a][b] * r[b][j]).sum::<f64>()).sum()));
        Self { membrane: turn3(&self.membrane), bending: turn3(&self.bending), shear }
    }
}

impl RibbedSlab {
    /// A one-way ribbed slab with rectangular ribs.
    pub fn one_way(rib_depth: f64, width: f64, spacing: f64) -> Self {
        Self { kind: RibKind::OneWay, rib_depth, width_top: width, width_bottom: width, spacing, spacing_2: 0.0, block_weight: 0.0, angle: 0.0 }
    }

    /// A waffle slab with rectangular ribs at `spacing` both ways.
    pub fn waffle(rib_depth: f64, width: f64, spacing: f64) -> Self {
        Self { kind: RibKind::Waffle, spacing_2: spacing, ..Self::one_way(rib_depth, width, spacing) }
    }

    /// A hollow-block slab: rectangular joists with blocks of `block_weight`
    /// (N/m² of slab) between them.
    pub fn hollow_block(rib_depth: f64, width: f64, spacing: f64, block_weight: f64) -> Self {
        Self { kind: RibKind::HollowBlock, block_weight, ..Self::one_way(rib_depth, width, spacing) }
    }

    pub fn is_waffle(&self) -> bool {
        self.kind == RibKind::Waffle
    }

    /// Mean rib width.
    pub fn width(&self) -> f64 {
        0.5 * (self.width_top + self.width_bottom)
    }

    /// Spacing of the ribs along direction 2 (waffle), or of the one-way ribs.
    pub fn spacing_2(&self) -> f64 {
        if self.is_waffle() && self.spacing_2 > 0.0 { self.spacing_2 } else { self.spacing }
    }

    /// Overall depth (topping `hf` plus ribs).
    pub fn depth(&self, hf: f64) -> f64 {
        hf + self.rib_depth
    }

    /// Area of one rib below the topping.
    pub fn rib_area(&self) -> f64 {
        self.width() * self.rib_depth
    }

    /// The T-section of one module of ribs along direction 1 (`second`:
    /// along direction 2, waffle).
    pub fn t_section(&self, hf: f64, second: bool) -> TSection {
        let s = if second { self.spacing_2() } else { self.spacing };
        t_section(s, hf, self.rib_depth, self.width_top, self.width_bottom)
    }

    /// Concrete volume per unit area of slab (m³/m², an equivalent solid
    /// thickness for weight): topping plus ribs, minus the volume where
    /// waffle ribs cross (counted once: ∫w(z)²dz = hr·(bt² + bt·bb + bb²)/3
    /// per crossing).
    pub fn concrete_per_area(&self, hf: f64) -> f64 {
        let mut t = hf + self.rib_area() / self.spacing;
        if self.is_waffle() {
            let s2 = self.spacing_2();
            let (bt, bb) = (self.width_top, self.width_bottom);
            let crossing = self.rib_depth * (bt * bt + bt * bb + bb * bb) / 3.0;
            t += self.rib_area() / s2 - crossing / (self.spacing * s2);
        }
        t
    }

    /// Weight per unit area (N/m²) for a concrete of unit weight `gamma`.
    pub fn weight_per_area(&self, hf: f64, gamma: f64) -> f64 {
        gamma * self.concrete_per_area(hf) + self.blocks()
    }

    /// Mass per unit area (kg/m²) for a concrete of density `rho`; the
    /// blocks' mass is their weight / g.
    pub fn mass_per_area(&self, hf: f64, rho: f64) -> f64 {
        rho * self.concrete_per_area(hf) + self.blocks() / crate::GRAVITY
    }

    fn blocks(&self) -> f64 {
        if self.kind == RibKind::HollowBlock { self.block_weight } else { 0.0 }
    }

    /// Thickness of topping and rib in series across one-way ribs:
    /// s / ((s − b)/hf + b/(hf + hr)).
    fn series_thickness(&self, hf: f64) -> f64 {
        let (s, b) = (self.spacing, self.width().min(self.spacing));
        s / ((s - b) / hf + b / (hf + self.rib_depth))
    }

    /// Stiffness per unit width in the rib axes (see the module notes) for a
    /// material of modulus `e` and Poisson's ratio `nu`.
    pub fn stiffness(&self, hf: f64, e: f64, nu: f64) -> OrthoStiffness {
        let g = e / (2.0 * (1.0 + nu));
        let s1 = self.spacing;
        let b = self.width();
        let h = hf + self.rib_depth;
        let c = g * rectangle_torsion(self.rib_depth, b);
        let t1 = self.t_section(hf, false);
        let shear_rib = |s: f64| (g * b * h / s).max(5.0 / 6.0 * g * hf);
        let (d11, d22, d33, m11, m22, v1, v2);
        if self.is_waffle() {
            let s2 = self.spacing_2();
            let t2 = self.t_section(hf, true);
            d11 = e * t1.inertia / s1;
            d22 = e * t2.inertia / s2;
            d33 = g * hf.powi(3) / 12.0 + 0.5 * (c / s1 + c / s2);
            m11 = e * (hf + self.rib_area() / s1);
            m22 = e * (hf + self.rib_area() / s2);
            v1 = shear_rib(s1);
            v2 = shear_rib(s2);
        } else {
            let bs = b.min(s1);
            d11 = e * t1.inertia / s1;
            d22 = e * s1 * hf.powi(3) / (12.0 * (s1 - bs + bs * (hf / h).powi(3)));
            d33 = g * hf.powi(3) / 12.0 + 0.5 * c / s1;
            let ts = self.series_thickness(hf);
            m11 = e * t1.area / s1;
            m22 = e * ts;
            v1 = shear_rib(s1);
            v2 = 5.0 / 6.0 * g * ts;
        }
        OrthoStiffness {
            membrane: [[m11, 0.0, 0.0], [0.0, m22, 0.0], [0.0, 0.0, g * hf]],
            bending: [[d11, 0.0, 0.0], [0.0, d22, 0.0], [0.0, 0.0, d33]],
            shear: [[v1, 0.0], [0.0, v2]],
        }
    }

    /// The thickness of a solid slab with the same bending stiffness along
    /// the ribs (12·I_T/s)^(1/3), for comparison.
    pub fn equivalent_bending_thickness(&self, hf: f64) -> f64 {
        (12.0 * self.t_section(hf, false).inertia / self.spacing).cbrt()
    }

    /// Problems that make the geometry unusable (topping `hf`).
    pub fn validate(&self, hf: f64) -> Result<(), String> {
        let pos = |v: f64| v.is_finite() && v > 0.0;
        if !pos(self.rib_depth) {
            return Err("the rib depth must be positive".into());
        }
        if !pos(self.width_top) || !pos(self.width_bottom) {
            return Err("the rib widths must be positive".into());
        }
        if !pos(self.spacing) || (self.is_waffle() && !pos(self.spacing_2())) {
            return Err("the rib spacing must be positive".into());
        }
        let widest = self.width_top.max(self.width_bottom);
        if widest >= self.spacing || (self.is_waffle() && widest >= self.spacing_2()) {
            return Err("the ribs must be narrower than their spacing".into());
        }
        if !(self.block_weight.is_finite() && self.block_weight >= 0.0) {
            return Err("the block weight must be zero or positive".into());
        }
        if !self.angle.is_finite() {
            return Err("the rib direction must be a number".into());
        }
        if !pos(hf) {
            return Err("the topping thickness must be positive".into());
        }
        Ok(())
    }

    /// Code conditions for analysing the slab as a plate instead of as
    /// separate ribs, with the ones not met (topping `hf`):
    /// EN 1992-1-1 5.3.1(6) (spacing ≤ 1500 mm, rib depth below the flange
    /// ≤ 4 × width, flange ≥ max(clear distance / 10, 50 mm), 40 mm with
    /// permanent blocks) and ACI 318-19 9.8.1 / 8.8.1 joist limits (width ≥
    /// 100 mm, overall rib depth ≤ 3.5 × the smallest width, clear spacing ≤
    /// 750 mm) with the topping of 9.8.2.1 / 9.8.3.1 (≥ max(clear / 12,
    /// 40 mm) over structural blocks, 50 mm otherwise). Transverse ribs of
    /// one-way slabs (EN: clear spacing ≤ 10 × overall depth) are not part of
    /// the section and are named as a reminder.
    pub fn code_notes(&self, hf: f64) -> Vec<String> {
        let mut out = Vec::new();
        let mm = |v: f64| format!("{:.0} mm", v * 1e3);
        let min_w = self.width_top.min(self.width_bottom);
        let spacings: Vec<f64> = if self.is_waffle() { vec![self.spacing, self.spacing_2()] } else { vec![self.spacing] };
        let clear = spacings.iter().map(|s| s - self.width_top).fold(0.0, f64::max);
        let blocks = self.kind == RibKind::HollowBlock;
        // EN 1992-1-1 5.3.1(6).
        if spacings.iter().any(|&s| s > 1.5 + 1e-9) {
            out.push("EN 1992-1-1 5.3.1(6): rib spacing above 1500 mm".to_string());
        }
        if self.rib_depth > 4.0 * self.width() + 1e-9 {
            out.push(format!("EN 1992-1-1 5.3.1(6): rib depth below the flange {} exceeds 4 × the rib width ({})", mm(self.rib_depth), mm(4.0 * self.width())));
        }
        let en_min = (clear / 10.0).max(if blocks { 0.04 } else { 0.05 });
        if hf + 1e-9 < en_min {
            out.push(format!("EN 1992-1-1 5.3.1(6): flange {} is thinner than {}", mm(hf), mm(en_min)));
        }
        // ACI 318-19 joist construction.
        if min_w + 1e-9 < 0.1 {
            out.push(format!("ACI 318-19 9.8.1.1: rib width {} is below 100 mm (4 in.)", mm(min_w)));
        }
        if hf + self.rib_depth > 3.5 * min_w + 1e-9 {
            out.push(format!("ACI 318-19 9.8.1.2: overall rib depth {} exceeds 3.5 × the smallest width ({})", mm(hf + self.rib_depth), mm(3.5 * min_w)));
        }
        if clear > 0.75 + 1e-9 {
            out.push(format!("ACI 318-19 9.8.1.3: clear spacing {} exceeds 750 mm (30 in.)", mm(clear)));
        }
        let aci_min = (clear / 12.0).max(if blocks { 0.04 } else { 0.05 });
        if hf + 1e-9 < aci_min {
            out.push(format!("ACI 318-19 9.8.2.1 / 9.8.3.1: topping {} is thinner than {}", mm(hf), mm(aci_min)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-30)
    }

    /// Hand calculation of a T-section: flange 500 × 70, web 120 × 250.
    /// A = 0.035 + 0.03 = 0.065 m²; ȳ = (0.035·0.035 + 0.03·0.195)/0.065 =
    /// 0.108846 m; I = 0.5·0.07³/12 + 0.035·(0.073846)² + 0.12·0.25³/12 +
    /// 0.03·(0.086154)² = 1.42917e-5 + 1.90864e-4 + 1.5625e-4 + 2.22675e-4 =
    /// 5.84081e-4 m⁴.
    #[test]
    fn t_section_by_hand() {
        let t = t_section(0.5, 0.07, 0.25, 0.12, 0.12);
        assert!(close(t.area, 0.065, 1e-12));
        assert!(close(t.centroid, 0.007075 / 0.065, 1e-12));
        let yb: f64 = 0.007075 / 0.065;
        let i = 0.5 * 0.07f64.powi(3) / 12.0 + 0.035 * (yb - 0.035).powi(2) + 0.12 * 0.25f64.powi(3) / 12.0 + 0.03 * (0.195 - yb).powi(2);
        assert!(close(t.inertia, i, 1e-12));
        assert!(close(t.inertia, 5.84081e-4, 1e-5), "{}", t.inertia);
        // A trapezoid web of equal widths is the rectangle.
        let r = RibbedSlab::one_way(0.25, 0.12, 0.5);
        assert!(close(r.t_section(0.07, false).inertia, t.inertia, 1e-12));
    }

    /// A tapered web: bt = 150, bb = 100, hr = 300, no flange width beyond
    /// the web (b = bt, hf → small) checks the trapezoid formulas against
    /// strips: I of a trapezoid about its centroid h³(a² + 4ab + b²)/(36(a + b)).
    #[test]
    fn trapezoid_web() {
        let t = t_section(0.15, 1e-9, 0.3, 0.15, 0.10);
        // Numerical integration over 10 000 strips.
        let n = 10_000;
        let (mut a, mut s, mut q) = (0.0, 0.0, 0.0);
        for k in 0..n {
            let z = (k as f64 + 0.5) / n as f64 * 0.3;
            let w = 0.15 + (0.10 - 0.15) * z / 0.3;
            let da = w * 0.3 / n as f64;
            a += da;
            s += da * z;
            q += da * z * z;
        }
        let zc = s / a;
        let i = q - a * zc * zc;
        assert!(close(t.area, a, 1e-6));
        assert!(close(t.centroid, zc, 1e-5));
        assert!(close(t.inertia, i, 1e-5), "{} vs {i}", t.inertia);
    }

    /// Equivalent bending stiffness along one-way ribs is E·I_T/s; across,
    /// Ugural's series formula; torsion G·hf³/12 + C/(2s).
    #[test]
    fn one_way_stiffness_by_hand() {
        let (e, nu) = (30.0e9, 0.2);
        let g = e / 2.4;
        let r = RibbedSlab::one_way(0.25, 0.12, 0.5);
        let k = r.stiffness(0.07, e, nu);
        assert!(close(k.bending[0][0], e * 5.84081e-4 / 0.5, 1e-5));
        let d22 = e * 0.5 * 0.07f64.powi(3) / (12.0 * (0.5 - 0.12 + 0.12 * (0.07f64 / 0.32).powi(3)));
        assert!(close(k.bending[1][1], d22, 1e-12));
        // J of 250 × 120: 0.25·0.12³·(1/3 − 0.21·0.48·(1 − 0.48⁴/12)) = 0.25·0.001728·0.232976 = 1.00646e-4.
        let j = 0.25 * 0.12f64.powi(3) * (1.0 / 3.0 - 0.21 * 0.48 * (1.0 - 0.48f64.powi(4) / 12.0));
        assert!(close(j, 1.00646e-4, 1e-4), "{j}");
        assert!(close(k.bending[2][2], g * 0.07f64.powi(3) / 12.0 + 0.5 * g * j / 0.5, 1e-12));
        assert_eq!(k.bending[0][1], 0.0);
        assert!(close(k.membrane[0][0], e * 0.065 / 0.5, 1e-12));
        // About 4.6 times the topping's stiffness... the solid slab of equal stiffness is 241 mm thick.
        assert!(close(r.equivalent_bending_thickness(0.07), (12.0 * 5.84081e-4 / 0.5f64).cbrt(), 1e-5));
    }

    /// Self-weight by hand: one-way 70 mm topping + 120 × 250 ribs at 500 mm:
    /// t = 0.07 + 0.03/0.5 = 0.13 m → 25 kN/m³ · 0.13 = 3.25 kN/m². Waffle at
    /// 800 × 800 with 150 × 300 ribs: 0.07 + 2·0.045/0.8 − 0.15²·0.3/0.64 =
    /// 0.07 + 0.1125 − 0.010547 = 0.171953 m. Hollow block: one-way plus
    /// 1.2 kN/m² of blocks.
    #[test]
    fn self_weight_by_hand() {
        let r = RibbedSlab::one_way(0.25, 0.12, 0.5);
        assert!(close(r.concrete_per_area(0.07), 0.13, 1e-12));
        assert!(close(r.weight_per_area(0.07, 25.0e3), 3250.0, 1e-12));
        let w = RibbedSlab::waffle(0.3, 0.15, 0.8);
        assert!(close(w.concrete_per_area(0.07), 0.07 + 0.1125 - 0.0225 * 0.3 / 0.64, 1e-12));
        let h = RibbedSlab::hollow_block(0.25, 0.12, 0.5, 1200.0);
        assert!(close(h.weight_per_area(0.07, 25.0e3), 4450.0, 1e-12));
        assert!(close(h.mass_per_area(0.07, 2548.4), 2548.4 * 0.13 + 1200.0 / crate::GRAVITY, 1e-12));
        // A one-way slab ignores a block weight left from another kind.
        let o = RibbedSlab { block_weight: 999.0, ..r };
        assert!(close(o.weight_per_area(0.07, 25.0e3), 3250.0, 1e-12));
    }

    /// Turning by 90° swaps directions 1 and 2; any angle keeps the
    /// invariants (trace of the normal terms and the determinant).
    #[test]
    fn rotation_of_the_stiffness() {
        let k = RibbedSlab::one_way(0.25, 0.12, 0.5).stiffness(0.07, 30.0e9, 0.2);
        let q = k.rotated(std::f64::consts::FRAC_PI_2);
        assert!(close(q.bending[0][0], k.bending[1][1], 1e-12));
        assert!(close(q.bending[1][1], k.bending[0][0], 1e-12));
        assert!(close(q.shear[0][0], k.shear[1][1], 1e-12));
        let r = k.rotated(0.4);
        // Energy is invariant: a curvature state turned with the axes gives the same energy.
        let (s, c) = 0.4f64.sin_cos();
        let kap_e = [1.0e-3, -0.4e-3, 0.7e-3];
        let kap_r = [
            c * c * kap_e[0] + s * s * kap_e[1] + c * s * kap_e[2],
            s * s * kap_e[0] + c * c * kap_e[1] - c * s * kap_e[2],
            -2.0 * c * s * kap_e[0] + 2.0 * c * s * kap_e[1] + (c * c - s * s) * kap_e[2],
        ];
        let energy = |d: &[[f64; 3]; 3], v: &[f64; 3]| (0..3).map(|i| (0..3).map(|j| v[i] * d[i][j] * v[j]).sum::<f64>()).sum::<f64>();
        assert!(close(energy(&r.bending, &kap_e), energy(&k.bending, &kap_r), 1e-12));
    }

    #[test]
    fn code_notes_flag_the_limits() {
        // A typical hollow-block slab meets the limits.
        assert!(RibbedSlab::hollow_block(0.25, 0.12, 0.52, 1200.0).code_notes(0.07).is_empty());
        let deep = RibbedSlab::one_way(0.6, 0.1, 0.9);
        let notes = deep.code_notes(0.05);
        assert!(notes.iter().any(|n| n.contains("5.3.1(6): rib depth")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("9.8.1.2")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("9.8.1.3")), "{notes:?}");
        assert!(RibbedSlab::one_way(0.25, 0.12, 0.12).validate(0.07).is_err());
    }
}
