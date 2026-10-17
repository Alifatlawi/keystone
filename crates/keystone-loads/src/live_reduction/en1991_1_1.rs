//! EN 1991-1-1 reduction of imposed loads: αA for floors, beams and roofs
//! by the loaded area (6.3.1.2(10), Eq. 6.1) and αn for columns and walls by
//! the number of storeys loaded (6.3.1.2(11), Eq. 6.2), recommended values.
//!
//! Every function records its steps in a [`TraceSection`] and returns the
//! factor the member's imposed load forces are multiplied by.

use crate::trace::{TraceSection, TraceUnit};
use keystone_core::ImposedCategory;

/// A0 = 10.0 m² of Eq. 6.1.
pub const A0: f64 = 10.0;

/// Whether αA and αn apply to an imposed load category: categories A–D of
/// Table 6.1 only (6.3.1.2(10), (11)); E (storage), F/G (traffic) and H
/// (roofs) are not reduced by these factors.
pub fn reducible(cat: ImposedCategory) -> bool {
    matches!(cat, ImposedCategory::A | ImposedCategory::B | ImposedCategory::C | ImposedCategory::D)
}

/// αA = 5/7·ψ0 + A0/A ≤ 1.0 (Eq. 6.1), at least 0.6 for categories C and D.
pub fn alpha_a(psi0: f64, area: f64, c_or_d: bool, t: &mut TraceSection) -> f64 {
    if area <= 0.0 {
        return t.input("6.3.1.2(10)", "Reduction factor (no loaded area)", "αA", 1.0, TraceUnit::Dimensionless);
    }
    let raw = t.value(
        "6.3.1.2(10) Eq. 6.1",
        "Reduction factor for the loaded area",
        "αA",
        "5/7·{ψ0} + {A0}/{A}",
        &[("ψ0", psi0, TraceUnit::Dimensionless), ("A0", A0, TraceUnit::Area), ("A", area, TraceUnit::Area)],
        5.0 / 7.0 * psi0 + A0 / area,
        TraceUnit::Dimensionless,
    );
    let mut a = raw.min(1.0);
    if c_or_d && a < 0.6 {
        t.note("6.3.1.2(10): αA is not less than 0.6 for categories C and D");
        a = 0.6;
    }
    t.input("6.3.1.2(10)", "Imposed load factor", "αA", a, TraceUnit::Dimensionless)
}

/// αn = (2 + (n − 2)·ψ0)/n (Eq. 6.2) for n > 2 storeys of the same
/// category above the element; 1.0 for n ≤ 2.
pub fn alpha_n(psi0: f64, storeys: u32, t: &mut TraceSection) -> f64 {
    let n = storeys as f64;
    if storeys <= 2 {
        t.note("6.3.1.2(11): αn applies to more than two storeys");
        return t.input("6.3.1.2(11)", "Imposed load factor", "αn", 1.0, TraceUnit::Dimensionless);
    }
    let a = t.value(
        "6.3.1.2(11) Eq. 6.2",
        "Reduction factor for the storeys",
        "αn",
        "(2 + ({n} − 2)·{ψ0})/{n}",
        &[("n", n, TraceUnit::Dimensionless), ("ψ0", psi0, TraceUnit::Dimensionless)],
        (2.0 + (n - 2.0) * psi0) / n,
        TraceUnit::Dimensionless,
    );
    a.min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> TraceSection {
        TraceSection::new("test")
    }

    #[test]
    fn alpha_n_five_storeys() {
        // n = 5, ψ0 = 0.7: (2 + 3·0.7)/5 = 0.82.
        assert!((alpha_n(0.7, 5, &mut t()) - 0.82).abs() < 1e-12);
        assert_eq!(alpha_n(0.7, 2, &mut t()), 1.0);
        // Many storeys tend to ψ0.
        assert!((alpha_n(0.7, 1000, &mut t()) - 0.7006).abs() < 1e-4);
    }

    #[test]
    fn alpha_a_areas() {
        // ψ0 = 0.7: 5/7·0.7 = 0.5; A = 20 m² → 1.0, A = 40 m² → 0.75.
        assert!((alpha_a(0.7, 20.0, false, &mut t()) - 1.0).abs() < 1e-12);
        assert!((alpha_a(0.7, 40.0, false, &mut t()) - 0.75).abs() < 1e-12);
        // Category C/D floor 0.6: A = 1000 m² → 0.51 → 0.6.
        assert!((alpha_a(0.7, 1000.0, true, &mut t()) - 0.6).abs() < 1e-12);
        assert!((alpha_a(0.7, 1000.0, false, &mut t()) - 0.51).abs() < 1e-12);
        assert!(reducible(ImposedCategory::B) && !reducible(ImposedCategory::E) && !reducible(ImposedCategory::H));
    }
}
