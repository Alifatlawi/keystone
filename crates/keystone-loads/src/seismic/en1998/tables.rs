//! EN 1998-1:2004 coefficients for the lateral force method.
//!
//! Source: EN 1998-1:2004, 4.3.3.2.2 (Ct of expression 4.6) and
//! 4.3.3.2.2(1) (correction factor λ). The spectrum shape (S, TB, TC, TD of
//! Tables 3.2 and 3.3) is the one of the existing EN 1998 design spectrum
//! function, [`keystone_core::SpectrumKind::ec8_parameters`].

use keystone_core::seismic::En1998PeriodSystem;

/// Ct of T1 = Ct·H^(3/4) for H in metres (4.3.3.2.2(3)).
pub fn period_coefficient(system: En1998PeriodSystem) -> f64 {
    match system {
        En1998PeriodSystem::SteelMomentFrame => 0.085,
        En1998PeriodSystem::ConcreteFrameOrSteelEbf => 0.075,
        En1998PeriodSystem::Other => 0.050,
        En1998PeriodSystem::User { ct } => ct,
        // Direction dependent: see `wall_coefficient`.
        En1998PeriodSystem::ShearWalls => f64::NAN,
        // T1 = 2·√d (4.9) has no Ct.
        En1998PeriodSystem::TopDisplacement { .. } => f64::NAN,
    }
}

/// Ac = Σ Ai·(0.2 + (lwi/H)²) (4.8 as corrected by AC:2009; the 2004
/// print squared the whole bracket) with lwi/H ≤ 0.9, of the walls in one
/// direction, for building height H (m); and Ct = 0.075/√Ac (4.7).
pub fn wall_coefficient(walls: &[(f64, f64)], h: f64) -> (f64, f64) {
    let ac: f64 = walls.iter().map(|&(a, lw)| a * (0.2 + (lw / h).min(0.9).powi(2))).sum();
    (ac, 0.075 / ac.sqrt())
}

pub fn system_label(system: En1998PeriodSystem) -> &'static str {
    match system {
        En1998PeriodSystem::SteelMomentFrame => "Moment-resisting space steel frames",
        En1998PeriodSystem::ConcreteFrameOrSteelEbf => "Moment-resisting space concrete frames, eccentrically braced steel frames",
        En1998PeriodSystem::Other => "All other structures",
        En1998PeriodSystem::User { .. } => "User coefficient",
        En1998PeriodSystem::ShearWalls => "Concrete or masonry shear walls (Ct = 0.075/√Ac)",
        En1998PeriodSystem::TopDisplacement { .. } => "From the top displacement, T1 = 2·√d (4.9)",
    }
}

/// Correction factor λ (4.3.3.2.2(1)): 0.85 when T1 ≤ 2·TC and the building
/// has more than two storeys, 1.0 otherwise.
pub fn correction_factor(t1: f64, tc: f64, storeys: usize) -> f64 {
    if t1 <= 2.0 * tc && storeys > 2 { 0.85 } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lambda_factor() {
        assert_eq!(correction_factor(0.92, 0.5, 6), 0.85);
        assert_eq!(correction_factor(1.0, 0.5, 6), 0.85);
        assert_eq!(correction_factor(1.01, 0.5, 6), 1.0);
        assert_eq!(correction_factor(0.4, 0.5, 2), 1.0);
        assert_eq!(correction_factor(0.4, 0.5, 3), 0.85);
    }

    #[test]
    fn ct_values() {
        assert_eq!(period_coefficient(En1998PeriodSystem::SteelMomentFrame), 0.085);
        assert_eq!(period_coefficient(En1998PeriodSystem::ConcreteFrameOrSteelEbf), 0.075);
        assert_eq!(period_coefficient(En1998PeriodSystem::Other), 0.05);
    }
}
