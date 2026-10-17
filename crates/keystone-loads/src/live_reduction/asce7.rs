//! ASCE 7-22 live load reduction: floors (4.7) and ordinary roofs (4.8.2).
//!
//! Every function records its steps in a [`TraceSection`] and returns the
//! factor L/L0 (or Lr/L0) the member's live load forces are multiplied by.
//! Values are SI: areas in m², pressures in Pa.

use crate::trace::{TraceSection, TraceUnit};

/// KLL·AT below which no reduction is allowed: 400 ft² (4.7.2) = 37.16 m².
pub const MIN_INFLUENCE_AREA: f64 = 400.0 * FT2;
/// Live loads above 100 psf (4.79 kN/m²) are not reduced (4.7.3).
pub const HEAVY_LIVE_LOAD: f64 = 100.0 * PSF;
/// One square foot in m².
pub const FT2: f64 = 0.3048 * 0.3048;
/// One pound per square foot in Pa.
pub const PSF: f64 = 4.448_221_615_260_5 / FT2;

/// The live load element factor KLL of Table 4.7-1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    /// Interior columns and exterior columns without cantilever slabs: 4.
    Column,
    /// Edge columns with cantilever slabs: 3.
    EdgeColumnCantilever,
    /// Corner columns with cantilever slabs: 2.
    CornerColumnCantilever,
    /// Interior beams and edge beams without cantilever slabs: 2.
    Beam,
    /// Edge beams with cantilever slabs, cantilever beams, one-way and
    /// two-way slabs and all other members: 1.
    Other,
}

impl ElementKind {
    /// KLL of Table 4.7-1.
    pub fn kll(self) -> f64 {
        match self {
            Self::Column => 4.0,
            Self::EdgeColumnCantilever => 3.0,
            Self::CornerColumnCantilever => 2.0,
            Self::Beam => 2.0,
            Self::Other => 1.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Column => "interior column or exterior column without cantilever slabs",
            Self::EdgeColumnCantilever => "edge column with cantilever slabs",
            Self::CornerColumnCantilever => "corner column with cantilever slabs",
            Self::Beam => "interior beam or edge beam without cantilever slabs",
            Self::Other => "edge beam with cantilever slabs, cantilever beam or other member",
        }
    }
}

/// What 4.7.3–4.7.5 allow for the live load a member carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloorUse {
    /// Ordinary floor live load (4.7.2).
    Ordinary,
    /// Live load above 100 psf, or a passenger vehicle garage (4.7.3,
    /// 4.7.4): not reduced, except up to 20 % for members supporting two
    /// or more floors.
    HeavyOrGarage,
    /// Assembly uses (4.7.5): not reduced.
    Assembly,
}

/// Reduced floor live load factor L/L0 of 4.7.2 (Eq. 4.7-1, SI form
/// L = L0·(0.25 + 4.57/√(KLL·AT))) with the limits of 4.7.2, 4.7.3–4.7.5.
///
/// `area` is AT (m², the sum over the floors supported), `floors` the number
/// of floors supported, `l0` the largest unreduced design live load on the
/// tributary area (Pa; above 4.79 kPa 4.7.3 applies whatever `use_` says).
pub fn floor_factor(kll: f64, area: f64, floors: u32, l0: f64, use_: FloorUse, t: &mut TraceSection) -> f64 {
    let ka = t.value("4.7.2", "Influence area", "KLL·AT", "{KLL}·{AT}", &[("KLL", kll, TraceUnit::Dimensionless), ("AT", area, TraceUnit::Area)], kll * area, TraceUnit::Area);
    let heavy = l0 > HEAVY_LIVE_LOAD * (1.0 + 1e-9);
    if use_ == FloorUse::Assembly {
        t.note("4.7.5: live loads of assembly uses are not reduced");
        return t.input("4.7.5", "Live load factor", "L/L0", 1.0, TraceUnit::Dimensionless);
    }
    if ka < MIN_INFLUENCE_AREA * (1.0 - 1e-9) {
        t.note(format!("4.7.2: KLL·AT is less than 400 ft² ({:.2} m²): no reduction", MIN_INFLUENCE_AREA));
        return t.input("4.7.2", "Live load factor", "L/L0", 1.0, TraceUnit::Dimensionless);
    }
    let raw = t.value(
        "4.7.2 Eq. 4.7-1",
        "Reduced live load factor",
        "L/L0",
        "0.25 + 4.57/√({KLL·AT})",
        &[("KLL·AT", ka, TraceUnit::Dimensionless)],
        0.25 + 4.57 / ka.sqrt(),
        TraceUnit::Dimensionless,
    );
    let raw = raw.min(1.0);
    let limit = if floors >= 2 { 0.40 } else { 0.50 };
    let limited = if raw < limit {
        t.note(format!(
            "4.7.2: L is not less than {:.2}·L0 for members supporting {} floor{}",
            limit,
            if floors >= 2 { "two or more" } else { "one" },
            if floors >= 2 { "s" } else { "" }
        ));
        limit
    } else {
        raw
    };
    if heavy || use_ == FloorUse::HeavyOrGarage {
        let why = if heavy { "4.7.3: live loads exceeding 100 psf (4.79 kN/m²)" } else { "4.7.4: passenger vehicle garages" };
        if floors >= 2 {
            t.note(format!("{why}: members supporting two or more floors may be reduced by 20 % at most"));
            return t.input("4.7.3", "Live load factor", "L/L0", limited.max(0.80), TraceUnit::Dimensionless);
        }
        t.note(format!("{why}: not reduced for members supporting one floor"));
        return t.input("4.7.3", "Live load factor", "L/L0", 1.0, TraceUnit::Dimensionless);
    }
    t.input("4.7.2", "Live load factor", "L/L0", limited, TraceUnit::Dimensionless)
}

/// AT of a one-way slab limited by 4.7.6 to 1.5·ℓ² (ℓ the span, m).
pub fn one_way_slab_area(area: f64, span: f64) -> f64 {
    area.min(1.5 * span * span)
}

/// Roof live load reduction of 4.8.2 for ordinary flat, pitched and curved
/// roofs: Lr = L0·R1·R2 with 0.60 ≤ R1·R2 ≤ 1 (Eq. 4.8-1 SI form:
/// R1 = 1.2 − 0.011·At between 18.58 and 55.74 m²; R2 = 1.2 − 0.05·F
/// between F = 4 and 12, F the rise in inches per foot). Lr is also kept
/// at 12 psf (0.58 kN/m²) at least when L0 is larger than that.
pub fn roof_factor(area: f64, rise_per_foot: f64, l0: f64, t: &mut TraceSection) -> f64 {
    let at = t.input("4.8.2", "Tributary roof area", "At", area, TraceUnit::Area);
    let r1 = if at <= 18.58 {
        t.input("4.8.2 Eq. 4.8-2", "Reduction factor (At ≤ 18.58 m²)", "R1", 1.0, TraceUnit::Dimensionless)
    } else if at < 55.74 {
        t.value("4.8.2 Eq. 4.8-2", "Reduction factor", "R1", "1.2 − 0.011·{At}", &[("At", at, TraceUnit::Dimensionless)], 1.2 - 0.011 * at, TraceUnit::Dimensionless)
    } else {
        t.input("4.8.2 Eq. 4.8-2", "Reduction factor (At ≥ 55.74 m²)", "R1", 0.6, TraceUnit::Dimensionless)
    };
    let f = rise_per_foot;
    let r2 = if f <= 4.0 {
        t.input("4.8.2 Eq. 4.8-3", "Reduction factor (F ≤ 4)", "R2", 1.0, TraceUnit::Dimensionless)
    } else if f < 12.0 {
        t.value("4.8.2 Eq. 4.8-3", "Reduction factor", "R2", "1.2 − 0.05·{F}", &[("F", f, TraceUnit::Dimensionless)], 1.2 - 0.05 * f, TraceUnit::Dimensionless)
    } else {
        t.input("4.8.2 Eq. 4.8-3", "Reduction factor (F ≥ 12)", "R2", 0.6, TraceUnit::Dimensionless)
    };
    let mut r = (r1 * r2).clamp(0.6, 1.0);
    if l0 > 0.0 {
        let floor = (12.0 * PSF / l0).min(1.0);
        if r < floor {
            t.note("4.8.2: Lr is not less than 12 psf (0.58 kN/m²)");
            r = floor;
        }
    }
    t.input("4.8.2 Eq. 4.8-1", "Roof live load factor", "Lr/L0", r, TraceUnit::Dimensionless)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> TraceSection {
        TraceSection::new("test")
    }

    #[test]
    fn units() {
        // 400 ft² = 37.16 m², 100 psf = 4.79 kN/m² (ASCE 7-22 4.7.2, 4.7.3).
        assert!((MIN_INFLUENCE_AREA - 37.161).abs() < 1e-3);
        assert!((HEAVY_LIVE_LOAD - 4788.0).abs() < 1.0);
    }

    #[test]
    fn interior_column_one_floor() {
        // KLL = 4, AT = 37.2 m² (400 ft²): 0.25 + 4.57/√148.8 = 0.6247
        // (US form 0.25 + 15/√1600 = 0.625).
        let r = floor_factor(4.0, 37.2, 1, 2400.0, FloorUse::Ordinary, &mut t());
        assert!((r - 0.6247).abs() < 1e-4, "{r}");
    }

    #[test]
    fn enercalc_examples() {
        // ENERCALC "Live Load Reduction Verification Example" (ASCE 7-22, 2026):
        // (a) interior column, one floor, KLL = 4, AT = 570 ft², L0 = 80 psf:
        // L = 80·(0.25 + 15/√2280) = 45.131 psf (0.5641 L0; SI form 0.5640).
        let at = 570.0 * FT2;
        let r = floor_factor(4.0, at, 1, 80.0 * PSF, FloorUse::Ordinary, &mut t());
        assert!((r * 80.0 - 45.131).abs() < 0.02, "{}", r * 80.0);
        // (b) roof beam, AT = 570 ft², pitch 5:12, L0 = 20 psf: R1·R2 = 0.63·0.95
        // gives 11.97 psf < 12 psf, so Lr = 12 psf (0.6 L0).
        let r = roof_factor(at, 5.0, 20.0 * PSF, &mut t());
        assert!((r * 20.0 - 12.0).abs() < 1e-9, "{}", r * 20.0);
    }

    #[test]
    fn limits() {
        // Very large area: 0.25 + small → 0.50 for one floor, 0.40 for several.
        assert_eq!(floor_factor(4.0, 5000.0, 1, 2400.0, FloorUse::Ordinary, &mut t()), 0.5);
        assert_eq!(floor_factor(4.0, 5000.0, 3, 2400.0, FloorUse::Ordinary, &mut t()), 0.4);
        // Below 400 ft²: no reduction (KLL = 2, AT = 15 m² → 30 m²).
        assert_eq!(floor_factor(2.0, 15.0, 1, 2400.0, FloorUse::Ordinary, &mut t()), 1.0);
        // Heavy loads: one floor not reduced, several at most 20 %.
        assert_eq!(floor_factor(4.0, 5000.0, 1, 6000.0, FloorUse::Ordinary, &mut t()), 1.0);
        assert_eq!(floor_factor(4.0, 5000.0, 3, 6000.0, FloorUse::Ordinary, &mut t()), 0.8);
        assert_eq!(floor_factor(4.0, 5000.0, 3, 2400.0, FloorUse::Assembly, &mut t()), 1.0);
        assert_eq!(floor_factor(4.0, 5000.0, 2, 2400.0, FloorUse::HeavyOrGarage, &mut t()), 0.8);
    }

    #[test]
    fn roof() {
        // At = 37.16 m² (400 ft²), flat: R1 = 1.2 − 0.011·37.16 = 0.791, R2 = 1
        // (US form 1.2 − 0.001·400 = 0.8).
        let r = roof_factor(37.16, 0.0, 20.0 * PSF, &mut t());
        assert!((r - 0.7912).abs() < 1e-3, "{r}");
        assert_eq!(roof_factor(10.0, 0.0, 20.0 * PSF, &mut t()), 1.0);
        // Large area and steep roof: 0.6 · 0.6 → 0.6, and Lr ≥ 12 psf: 12/20 = 0.6.
        assert!((roof_factor(100.0, 12.0, 20.0 * PSF, &mut t()) - 0.6).abs() < 1e-12);
        assert_eq!(one_way_slab_area(40.0, 4.0), 24.0);
    }
}
