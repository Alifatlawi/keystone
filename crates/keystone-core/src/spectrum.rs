//! Response spectrum functions: spectral acceleration (in g) versus period (s).

use crate::ids::Named;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoilClass {
    A,
    B,
    C,
    D,
    E,
}

impl SoilClass {
    pub const ALL: [SoilClass; 5] = [Self::A, Self::B, Self::C, Self::D, Self::E];

    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SpectrumKind {
    /// Piecewise-linear (period, Sa/g) points; constant beyond the ends.
    UserDefined { points: Vec<[f64; 2]> },
    /// ASCE 7 design response spectrum.
    Asce7 { sds: f64, sd1: f64, tl: f64 },
    /// EN 1998-1 horizontal spectrum. `q = None` gives the elastic spectrum,
    /// `Some(q)` the design spectrum with behaviour factor q.
    Eurocode8 {
        ag: f64,
        soil: SoilClass,
        /// Spectrum type 1 (high seismicity) or 2.
        spectrum_type: u8,
        /// Viscous damping ratio for the elastic spectrum (0.05 = 5%).
        damping: f64,
        q: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpectrumFunction {
    pub name: String,
    pub kind: SpectrumKind,
}

impl Named for SpectrumFunction {
    fn name(&self) -> &str {
        &self.name
    }
}

impl SpectrumKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::UserDefined { .. } => "User defined",
            Self::Asce7 { .. } => "ASCE 7",
            Self::Eurocode8 { .. } => "Eurocode 8",
        }
    }

    /// EC8 soil factor S and corner periods TB, TC, TD.
    pub fn ec8_parameters(soil: SoilClass, spectrum_type: u8) -> (f64, f64, f64, f64) {
        match (spectrum_type, soil) {
            (2, SoilClass::A) => (1.0, 0.05, 0.25, 1.2),
            (2, SoilClass::B) => (1.35, 0.05, 0.25, 1.2),
            (2, SoilClass::C) => (1.5, 0.10, 0.25, 1.2),
            (2, SoilClass::D) => (1.8, 0.10, 0.30, 1.2),
            (2, SoilClass::E) => (1.6, 0.05, 0.25, 1.2),
            (_, SoilClass::A) => (1.0, 0.15, 0.4, 2.0),
            (_, SoilClass::B) => (1.2, 0.15, 0.5, 2.0),
            (_, SoilClass::C) => (1.15, 0.20, 0.6, 2.0),
            (_, SoilClass::D) => (1.35, 0.20, 0.8, 2.0),
            (_, SoilClass::E) => (1.4, 0.15, 0.5, 2.0),
        }
    }

    /// Spectral acceleration in units of g at period `t` (seconds).
    pub fn sa(&self, t: f64) -> f64 {
        let t = t.max(0.0);
        match self {
            Self::UserDefined { points } => interpolate(points, t),
            &Self::Asce7 { sds, sd1, tl } => {
                if sds <= 0.0 {
                    return 0.0;
                }
                let ts = sd1 / sds;
                let t0 = 0.2 * ts;
                if t < t0 {
                    sds * (0.4 + 0.6 * t / t0)
                } else if t <= ts {
                    sds
                } else if t <= tl {
                    sd1 / t
                } else {
                    sd1 * tl / (t * t)
                }
            }
            &Self::Eurocode8 { ag, soil, spectrum_type, damping, q } => {
                let (s, tb, tc, td) = Self::ec8_parameters(soil, spectrum_type);
                match q {
                    None => {
                        let eta = (10.0 / (5.0 + 100.0 * damping)).sqrt().max(0.55);
                        if t <= tb {
                            ag * s * (1.0 + t / tb * (eta * 2.5 - 1.0))
                        } else if t <= tc {
                            ag * s * eta * 2.5
                        } else if t <= td {
                            ag * s * eta * 2.5 * tc / t
                        } else {
                            ag * s * eta * 2.5 * tc * td / (t * t)
                        }
                    }
                    Some(q) => {
                        let beta = 0.2;
                        if t <= tb {
                            ag * s * (2.0 / 3.0 + t / tb * (2.5 / q - 2.0 / 3.0))
                        } else if t <= tc {
                            ag * s * 2.5 / q
                        } else if t <= td {
                            (ag * s * 2.5 / q * tc / t).max(beta * ag)
                        } else {
                            (ag * s * 2.5 / q * tc * td / (t * t)).max(beta * ag)
                        }
                    }
                }
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::UserDefined { points } => {
                if points.is_empty() {
                    return Err("a user-defined spectrum needs at least one point".into());
                }
                if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
                    return Err("periods must be strictly increasing".into());
                }
                if points.iter().any(|p| p[0] < 0.0 || p[1] < 0.0) {
                    return Err("periods and accelerations must not be negative".into());
                }
                Ok(())
            }
            &Self::Asce7 { sds, sd1, tl } => {
                if sds > 0.0 && sd1 > 0.0 && tl > 0.0 { Ok(()) } else { Err("SDS, SD1 and TL must be positive".into()) }
            }
            &Self::Eurocode8 { ag, spectrum_type, damping, q, .. } => {
                if !(ag > 0.0) {
                    return Err("ag must be positive".into());
                }
                if !matches!(spectrum_type, 1 | 2) {
                    return Err("spectrum type must be 1 or 2".into());
                }
                if !(damping > 0.0 && damping < 1.0) {
                    return Err("damping must be between 0 and 1".into());
                }
                if q.is_some_and(|q| !(q >= 1.0)) {
                    return Err("behaviour factor q must be at least 1".into());
                }
                Ok(())
            }
        }
    }
}

fn interpolate(points: &[[f64; 2]], t: f64) -> f64 {
    match points {
        [] => 0.0,
        [p] => p[1],
        _ => {
            if t <= points[0][0] {
                return points[0][1];
            }
            for w in points.windows(2) {
                let ([t0, a0], [t1, a1]) = (w[0], w[1]);
                if t <= t1 {
                    return a0 + (a1 - a0) * (t - t0) / (t1 - t0);
                }
            }
            points.last().unwrap()[1]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn asce7_branches() {
        let s = SpectrumKind::Asce7 { sds: 1.0, sd1: 0.6, tl: 8.0 };
        // T0 = 0.12, TS = 0.6
        assert!(close(s.sa(0.0), 0.4));
        assert!(close(s.sa(0.06), 0.7));
        assert!(close(s.sa(0.3), 1.0));
        assert!(close(s.sa(1.2), 0.5));
        assert!(close(s.sa(10.0), 0.6 * 8.0 / 100.0));
    }

    #[test]
    fn eurocode8_elastic_and_design() {
        let e = SpectrumKind::Eurocode8 { ag: 0.25, soil: SoilClass::B, spectrum_type: 1, damping: 0.05, q: None };
        // Plateau = ag·S·η·2.5 with η = 1 at 5% damping.
        assert!(close(e.sa(0.3), 0.25 * 1.2 * 2.5));
        assert!(close(e.sa(0.0), 0.25 * 1.2));
        assert!(close(e.sa(1.0), 0.25 * 1.2 * 2.5 * 0.5 / 1.0));
        assert!(close(e.sa(3.0), 0.25 * 1.2 * 2.5 * 0.5 * 2.0 / 9.0));
        let d = SpectrumKind::Eurocode8 { ag: 0.25, soil: SoilClass::B, spectrum_type: 1, damping: 0.05, q: Some(4.0) };
        assert!(close(d.sa(0.3), 0.25 * 1.2 * 2.5 / 4.0));
        assert!(close(d.sa(0.0), 0.25 * 1.2 * 2.0 / 3.0));
        // Lower bound β·ag at long periods.
        assert!(close(d.sa(4.0), 0.2 * 0.25));
    }

    #[test]
    fn user_defined_interpolation() {
        let u = SpectrumKind::UserDefined { points: vec![[0.0, 0.2], [0.5, 1.0], [2.0, 0.25]] };
        assert!(close(u.sa(0.25), 0.6));
        assert!(close(u.sa(1.25), 0.625));
        assert!(close(u.sa(5.0), 0.25));
        assert!(u.validate().is_ok());
        assert!(SpectrumKind::UserDefined { points: vec![[1.0, 0.1], [0.5, 0.2]] }.validate().is_err());
    }
}
