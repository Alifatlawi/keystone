//! ASCE 7-22 coefficients used by the equivalent lateral force procedure.
//!
//! Source: ASCE/SEI 7-22, Minimum Design Loads and Associated Criteria for
//! Buildings and Other Structures (Tables 1.5-2, 11.6-1, 11.6-2, 12.8-1 and
//! 12.8-2). The values are the standard's numbers; the comments paraphrase
//! what each table covers. Table 12.8-2 values are cross-checked with the
//! worked examples of FEMA P-2192-V1 (2020 NEHRP design examples), which
//! quote Ct = 0.02, x = 0.75 and Ct = 0.028, x = 0.8.

use keystone_core::seismic::{Asce7PeriodSystem, RiskCategory};

/// Seismic importance factor Ie by risk category (Table 1.5-2).
pub fn importance_factor(risk: RiskCategory) -> f64 {
    match risk {
        RiskCategory::I | RiskCategory::II => 1.0,
        RiskCategory::III => 1.25,
        RiskCategory::IV => 1.5,
    }
}

/// Period coefficients of Table 12.8-2: (Ct for hn in feet, x, Ct for hn in
/// metres). User coefficients are given for metres; their feet value is
/// converted.
pub fn period_coefficients(system: Asce7PeriodSystem) -> (f64, f64, f64) {
    // Ct (ft), x, Ct (m) as printed in the table.
    let (ct_ft, x, ct_m) = match system {
        Asce7PeriodSystem::SteelMomentFrame => (0.028, 0.8, 0.0724),
        Asce7PeriodSystem::ConcreteMomentFrame => (0.016, 0.9, 0.0466),
        Asce7PeriodSystem::SteelEbfBrbf => (0.03, 0.75, 0.0731),
        Asce7PeriodSystem::Other => (0.02, 0.75, 0.0488),
        Asce7PeriodSystem::User { ct, x } => (ct * FOOT.powf(x), x, ct),
        // Ta of 12.8-9 and 12.8-10 is not of the form Ct·hn^x; Table 12.8-2
        // "all other structural systems" is the fallback shown alongside.
        Asce7PeriodSystem::StoreyCount | Asce7PeriodSystem::ShearWalls => (0.02, 0.75, 0.0488),
    };
    (ct_ft, x, ct_m)
}

/// One foot in metres.
pub const FOOT: f64 = 0.3048;

/// Label of a structure type of Table 12.8-2.
pub fn system_label(system: Asce7PeriodSystem) -> &'static str {
    match system {
        Asce7PeriodSystem::SteelMomentFrame => "Steel moment-resisting frames",
        Asce7PeriodSystem::ConcreteMomentFrame => "Concrete moment-resisting frames",
        Asce7PeriodSystem::SteelEbfBrbf => "Steel eccentrically braced / buckling-restrained braced frames",
        Asce7PeriodSystem::Other => "All other structural systems",
        Asce7PeriodSystem::User { .. } => "User coefficients",
        Asce7PeriodSystem::StoreyCount => "Concrete or steel moment frames, ≤ 12 storeys: Ta = 0.1N",
        Asce7PeriodSystem::ShearWalls => "Masonry or concrete shear walls: Ta = 0.0019·hn/√Cw",
    }
}

/// Cw of ASCE 7-22 12.8-11: (100/AB)·Σ Ai/[1 + 0.83·(hn/Di)²] for walls
/// (Ai, Di) and the base area AB (consistent units; the ratios are
/// dimensionless). ASCE 7-16 had (hn/hi)²·Ai/[1 + 0.83·(hi/Di)²]; 7-22
/// drops the wall height hi.
pub fn shear_wall_coefficient(hn: f64, base_area: f64, walls: &[(f64, f64)]) -> f64 {
    100.0 / base_area * walls.iter().map(|&(a, d)| a / (1.0 + 0.83 * (hn / d).powi(2))).sum::<f64>()
}

/// Ta = Cq·hn/√Cw (12.8-10), Cq = 0.0019 for hn in ft; hn in metres here.
pub fn shear_wall_period(hn: f64, cw: f64) -> f64 {
    0.0019 * (hn / FOOT) / cw.sqrt()
}

/// Height limit of 12.8-10: 120 ft (36.6 m).
pub const SHEAR_WALL_HEIGHT_LIMIT: f64 = 120.0 * FOOT;

/// Coefficient for the upper limit on the calculated period Cu (Table
/// 12.8-1), interpolated linearly in SD1 between the tabulated points.
pub fn upper_limit_coefficient(sd1: f64) -> f64 {
    const TABLE: [(f64, f64); 5] = [(0.1, 1.7), (0.15, 1.6), (0.2, 1.5), (0.3, 1.4), (0.4, 1.4)];
    if sd1 <= TABLE[0].0 {
        return TABLE[0].1;
    }
    for w in TABLE.windows(2) {
        let ((s0, c0), (s1, c1)) = (w[0], w[1]);
        if sd1 <= s1 {
            return c0 + (c1 - c0) * (sd1 - s0) / (s1 - s0);
        }
    }
    TABLE[4].1
}

/// Seismic design category from SDS (Table 11.6-1), SD1 (Table 11.6-2) and,
/// where S1 is at least 0.75 g, E (risk categories I–III) or F (IV); the more
/// severe category governs.
pub fn design_category(sds: f64, sd1: f64, s1: f64, risk: RiskCategory) -> char {
    let iv = risk == RiskCategory::IV;
    if s1 >= 0.75 {
        return if iv { 'F' } else { 'E' };
    }
    let by_sds = if sds < 0.167 {
        'A'
    } else if sds < 0.33 {
        if iv { 'C' } else { 'B' }
    } else if sds < 0.5 {
        if iv { 'D' } else { 'C' }
    } else {
        'D'
    };
    let by_sd1 = if sd1 < 0.067 {
        'A'
    } else if sd1 < 0.133 {
        if iv { 'C' } else { 'B' }
    } else if sd1 < 0.2 {
        if iv { 'D' } else { 'C' }
    } else {
        'D'
    };
    by_sds.max(by_sd1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cu_interpolates_table_12_8_1() {
        assert_eq!(upper_limit_coefficient(0.65), 1.4);
        assert_eq!(upper_limit_coefficient(0.4), 1.4);
        assert!((upper_limit_coefficient(0.25) - 1.45).abs() < 1e-12);
        assert!((upper_limit_coefficient(0.175) - 1.55).abs() < 1e-12);
        assert_eq!(upper_limit_coefficient(0.05), 1.7);
    }

    #[test]
    fn importance_and_category() {
        assert_eq!(importance_factor(RiskCategory::II), 1.0);
        assert_eq!(importance_factor(RiskCategory::III), 1.25);
        assert_eq!(importance_factor(RiskCategory::IV), 1.5);
        // FEMA P-2192-V1 4.5: SDS = 1.10, SD1 = 0.65, S1 = 0.65, risk category II: SDC D.
        assert_eq!(design_category(1.10, 0.65, 0.65, RiskCategory::II), 'D');
        assert_eq!(design_category(0.2, 0.05, 0.05, RiskCategory::II), 'B');
        assert_eq!(design_category(0.2, 0.05, 0.05, RiskCategory::IV), 'C');
        assert_eq!(design_category(1.5, 0.9, 0.8, RiskCategory::IV), 'F');
        assert_eq!(design_category(0.1, 0.15, 0.1, RiskCategory::I), 'C');
    }

    #[test]
    fn user_ct_in_metres_matches_the_table_conversion() {
        // Table 12.8-2 prints Ct = 0.0488 (m) for Ct = 0.02 (ft) with x = 0.75.
        let (ct_ft, _, _) = period_coefficients(Asce7PeriodSystem::User { ct: 0.0488, x: 0.75 });
        assert!((ct_ft - 0.02).abs() < 2e-4);
    }
}
