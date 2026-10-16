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

/// ASCE 7-22 11.4.6 design response spectrum (two-period form) from SDS,
/// SD1 and TL, optionally multiplied by Ie/R for a modal response spectrum
/// analysis (12.9.1.2), so that the load case scale stays 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Asce7Spectrum {
    pub sds: f64,
    pub sd1: f64,
    pub tl: f64,
    /// R, Ie and Cd of the seismic force-resisting system. With them Sa is
    /// multiplied by Ie/R (12.9.1.2, force results); displacements of the
    /// case must then be multiplied by Cd/Ie (shown, not applied). `None`
    /// gives the 11.4.6 spectrum itself (left out of the file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduction: Option<Asce7Reduction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Asce7Reduction {
    /// Response modification coefficient R (Table 12.2-1).
    pub r: f64,
    /// Importance factor Ie (Table 1.5-2).
    pub ie: f64,
    /// Deflection amplification factor Cd (Table 12.2-1).
    pub cd: f64,
}

impl Default for Asce7Reduction {
    fn default() -> Self {
        Self { r: 8.0, ie: 1.0, cd: 5.5 }
    }
}

impl Asce7Spectrum {
    pub fn new(sds: f64, sd1: f64, tl: f64) -> Self {
        Self { sds, sd1, tl, reduction: None }
    }

    /// T0 = 0.2·TS and TS = SD1/SDS.
    pub fn corner_periods(&self) -> (f64, f64) {
        let ts = if self.sds > 0.0 { self.sd1 / self.sds } else { 0.0 };
        (0.2 * ts, ts)
    }

    /// Ie/R, or 1 without a reduction.
    pub fn force_factor(&self) -> f64 {
        self.reduction.map_or(1.0, |r| r.ie / r.r)
    }

    /// Cd/Ie for the displacements of a case using the reduced spectrum.
    pub fn displacement_factor(&self) -> Option<f64> {
        self.reduction.map(|r| r.cd / r.ie)
    }

    /// The 11.4.6 spectrum (in g) before any R/Ie reduction.
    pub fn sa_design(&self, t: f64) -> f64 {
        let Self { sds, sd1, tl, .. } = *self;
        if sds <= 0.0 {
            return 0.0;
        }
        let (t0, ts) = self.corner_periods();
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

    pub fn sa(&self, t: f64) -> f64 {
        match self.reduction {
            None => self.sa_design(t),
            Some(_) => self.sa_design(t) * self.force_factor(),
        }
    }
}

/// Horizontal or vertical component of the EN 1998-1 spectrum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Ec8Component {
    /// 3.2.2.2 (elastic) and 3.2.2.5(4) (design).
    #[default]
    Horizontal,
    /// 3.2.2.3 (elastic) and 3.2.2.5(5) (design): avg = 0.90·ag (type 1) or
    /// 0.45·ag (type 2), TB 0.05 s, TC 0.15 s, TD 1.0 s (Table 3.4,
    /// recommended values), no soil factor (S = 1), plateau factor 3.0.
    Vertical,
}

impl Ec8Component {
    pub const ALL: [Ec8Component; 2] = [Self::Horizontal, Self::Vertical];

    pub fn is_horizontal(&self) -> bool {
        *self == Self::Horizontal
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }
}

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn beta_default() -> f64 {
    0.2
}

fn is_beta_default(v: &f64) -> bool {
    *v == 0.2
}

/// EN 1998-1 response spectrum (recommended values of the NDPs).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ec8Spectrum {
    /// Reference peak ground acceleration on type A ground agR, in g. The
    /// design ground acceleration is ag = γI·agR (3.2.1(3)). Files written
    /// before γI existed hold ag here with γI = 1: the same spectrum.
    pub ag: f64,
    pub soil: SoilClass,
    /// Spectrum type 1 (high seismicity, Ms > 5.5) or 2.
    pub spectrum_type: u8,
    /// Viscous damping ratio of the elastic spectrum (0.05 = 5 %), through
    /// η = √(10/(5 + ξ)) ≥ 0.55 (3.2.2.2(3)).
    pub damping: f64,
    /// `None`: elastic spectrum; `Some(q)`: design spectrum with behaviour
    /// factor q (3.2.2.5).
    pub q: Option<f64>,
    /// Importance factor γI (4.2.5, Table 4.3: 0.8, 1.0, 1.2, 1.4 for
    /// importance classes I–IV).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gamma_i: f64,
    /// Lower bound factor β of the design spectrum (3.2.2.5(4), recommended 0.2).
    #[serde(default = "beta_default", skip_serializing_if = "is_beta_default")]
    pub beta: f64,
    #[serde(default, skip_serializing_if = "Ec8Component::is_horizontal")]
    pub component: Ec8Component,
}

/// Importance factor γI of an EN 1998-1 importance class I–IV (Table 4.3,
/// recommended values).
pub const EC8_IMPORTANCE: [(&str, f64); 4] = [("I", 0.8), ("II", 1.0), ("III", 1.2), ("IV", 1.4)];

impl Ec8Spectrum {
    /// A horizontal spectrum with 5 % damping, γI = 1 and β = 0.2.
    pub fn new(ag: f64, soil: SoilClass, spectrum_type: u8, q: Option<f64>) -> Self {
        Self { ag, soil, spectrum_type, damping: 0.05, q, gamma_i: 1.0, beta: 0.2, component: Ec8Component::Horizontal }
    }

    /// Design ground acceleration ag = γI·agR (g).
    pub fn design_ag(&self) -> f64 {
        if self.gamma_i == 1.0 { self.ag } else { self.ag * self.gamma_i }
    }

    /// avg/ag of the vertical component (Table 3.4): 0.90 for type 1, 0.45 for type 2.
    pub fn vertical_ratio(&self) -> f64 {
        if self.spectrum_type == 2 { 0.45 } else { 0.90 }
    }

    /// The ground acceleration the spectrum is scaled to: ag (horizontal) or
    /// avg (vertical).
    pub fn reference_acceleration(&self) -> f64 {
        match self.component {
            Ec8Component::Horizontal => self.design_ag(),
            Ec8Component::Vertical => self.design_ag() * self.vertical_ratio(),
        }
    }

    /// Soil factor S (1 for the vertical component) and corner periods TB, TC, TD.
    pub fn parameters(&self) -> (f64, f64, f64, f64) {
        match self.component {
            Ec8Component::Horizontal => SpectrumKind::ec8_parameters(self.soil, self.spectrum_type),
            Ec8Component::Vertical => (1.0, 0.05, 0.15, 1.0),
        }
    }

    /// Damping correction factor η (3.2.2.2(3)).
    pub fn eta(&self) -> f64 {
        (10.0 / (5.0 + 100.0 * self.damping)).sqrt().max(0.55)
    }

    /// Spectral amplification of the elastic plateau: 2.5 horizontal (3.2),
    /// 3.0 vertical (3.10). The design spectrum uses 2.5 in both cases
    /// (3.13–3.16; 3.2.2.5(5) only replaces ag by avg and sets S = 1).
    pub fn plateau_factor(&self) -> f64 {
        if self.component.is_horizontal() { 2.5 } else { 3.0 }
    }

    /// Spectral acceleration (g): elastic Se (3.2.2.2 / 3.2.2.3) or design Sd
    /// (3.2.2.5(4) / (5)) with the lower bound β·ag (β·avg vertically).
    pub fn sa(&self, t: f64) -> f64 {
        let ag = self.reference_acceleration();
        let (s, tb, tc, td) = self.parameters();
        match self.q {
            None => {
                let k = self.plateau_factor();
                let eta = self.eta();
                if t <= tb {
                    ag * s * (1.0 + t / tb * (eta * k - 1.0))
                } else if t <= tc {
                    ag * s * eta * k
                } else if t <= td {
                    ag * s * eta * k * tc / t
                } else {
                    ag * s * eta * k * tc * td / (t * t)
                }
            }
            Some(q) => {
                // Expressions 3.13–3.16 for both components.
                let k = 2.5;
                let beta = self.beta;
                if t <= tb {
                    ag * s * (2.0 / 3.0 + t / tb * (k / q - 2.0 / 3.0))
                } else if t <= tc {
                    ag * s * k / q
                } else if t <= td {
                    (ag * s * k / q * tc / t).max(beta * ag)
                } else {
                    (ag * s * k / q * tc * td / (t * t)).max(beta * ag)
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SpectrumKind {
    /// Piecewise-linear (period, Sa/g) points; constant beyond the ends.
    UserDefined { points: Vec<[f64; 2]> },
    /// ASCE 7-22 design response spectrum, optionally reduced by Ie/R.
    Asce7(Asce7Spectrum),
    /// EN 1998-1 spectrum: horizontal or vertical, elastic or design.
    Eurocode8(Ec8Spectrum),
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
            Self::Asce7(_) => "ASCE 7",
            Self::Eurocode8(_) => "Eurocode 8",
        }
    }

    /// EC8 soil factor S and corner periods TB, TC, TD of the horizontal
    /// spectrum (EN 1998-1 Tables 3.2 and 3.3, recommended values).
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
            Self::Asce7(a) => a.sa(t),
            Self::Eurocode8(e) => e.sa(t),
        }
    }

    /// The periods at which the spectrum changes branch.
    pub fn corner_periods(&self) -> Vec<f64> {
        match self {
            Self::UserDefined { points } => points.iter().map(|p| p[0]).collect(),
            Self::Asce7(a) => {
                let (t0, ts) = a.corner_periods();
                vec![t0, ts, a.tl]
            }
            Self::Eurocode8(e) => {
                let (_, tb, tc, td) = e.parameters();
                vec![tb, tc, td]
            }
        }
    }

    /// (T, Sa) rows for a values table: every 0.05 s from 0 to `t_max` plus
    /// the corner periods in that range, sorted.
    pub fn table(&self, t_max: f64) -> Vec<[f64; 2]> {
        let steps = (t_max / 0.05).round().max(1.0) as usize;
        let mut ts: Vec<f64> = (0..=steps).map(|k| (k as f64 * 0.05 * 1e6).round() / 1e6).collect();
        ts.extend(self.corner_periods().into_iter().filter(|t| *t >= 0.0 && *t <= t_max));
        ts.sort_by(|a, b| a.total_cmp(b));
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        ts.into_iter().map(|t| [t, self.sa(t)]).collect()
    }

    /// The values table as tab-separated text with a header (for the clipboard).
    pub fn table_text(&self, t_max: f64) -> String {
        let mut s = String::from("T (s)\tSa (g)\n");
        for [t, a] in self.table(t_max) {
            s.push_str(&format!("{t}\t{a:.6}\n"));
        }
        s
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
            Self::Asce7(a) => {
                if !(a.sds > 0.0 && a.sd1 > 0.0 && a.tl > 0.0) {
                    return Err("SDS, SD1 and TL must be positive".into());
                }
                if a.reduction.is_some_and(|r| !(r.r >= 1.0 && r.ie > 0.0 && r.cd > 0.0)) {
                    return Err("R must be at least 1, Ie and Cd positive".into());
                }
                Ok(())
            }
            Self::Eurocode8(e) => {
                if !(e.ag > 0.0) {
                    return Err("agR must be positive".into());
                }
                if !(e.gamma_i > 0.0) {
                    return Err("importance factor γI must be positive".into());
                }
                if !matches!(e.spectrum_type, 1 | 2) {
                    return Err("spectrum type must be 1 or 2".into());
                }
                if !(e.damping > 0.0 && e.damping < 1.0) {
                    return Err("damping must be between 0 and 1".into());
                }
                if e.q.is_some_and(|q| !(q >= 1.0)) {
                    return Err("behaviour factor q must be at least 1".into());
                }
                if !(0.0..=1.0).contains(&e.beta) {
                    return Err("lower bound factor β must be between 0 and 1".into());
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
        let s = SpectrumKind::Asce7(Asce7Spectrum::new(1.0, 0.6, 8.0));
        // T0 = 0.12, TS = 0.6
        assert!(close(s.sa(0.0), 0.4));
        assert!(close(s.sa(0.06), 0.7));
        assert!(close(s.sa(0.3), 1.0));
        assert!(close(s.sa(1.2), 0.5));
        assert!(close(s.sa(10.0), 0.6 * 8.0 / 100.0));
    }

    /// ASCE 7-22 11.4.6 with SDS = 1.0, SD1 = 0.6, TL = 8 s divided by
    /// R/Ie = 8/1.25 (12.9.1.2): Ie/R = 0.15625. Hand values:
    /// T = 0: 0.4·1.0·0.15625 = 0.0625; plateau 0.15625; T = 1.2 s:
    /// 0.6/1.2·0.15625 = 0.078125; T = 10 s: 0.6·8/100·0.15625 = 0.0075.
    /// Displacements: Cd/Ie = 5.5/1.25 = 4.4.
    #[test]
    fn asce7_reduced_design_spectrum() {
        let mut a = Asce7Spectrum::new(1.0, 0.6, 8.0);
        a.reduction = Some(Asce7Reduction { r: 8.0, ie: 1.25, cd: 5.5 });
        let s = SpectrumKind::Asce7(a);
        assert!(close(s.sa(0.0), 0.0625));
        assert!(close(s.sa(0.3), 0.15625));
        assert!(close(s.sa(1.2), 0.078125));
        assert!(close(s.sa(10.0), 0.0075));
        assert!(close(a.displacement_factor().unwrap(), 4.4));
        assert!(s.validate().is_ok());
    }

    #[test]
    fn eurocode8_elastic_and_design() {
        let e = SpectrumKind::Eurocode8(Ec8Spectrum::new(0.25, SoilClass::B, 1, None));
        // Plateau = ag·S·η·2.5 with η = 1 at 5% damping.
        assert!(close(e.sa(0.3), 0.25 * 1.2 * 2.5));
        assert!(close(e.sa(0.0), 0.25 * 1.2));
        assert!(close(e.sa(1.0), 0.25 * 1.2 * 2.5 * 0.5 / 1.0));
        assert!(close(e.sa(3.0), 0.25 * 1.2 * 2.5 * 0.5 * 2.0 / 9.0));
        let d = SpectrumKind::Eurocode8(Ec8Spectrum::new(0.25, SoilClass::B, 1, Some(4.0)));
        assert!(close(d.sa(0.3), 0.25 * 1.2 * 2.5 / 4.0));
        assert!(close(d.sa(0.0), 0.25 * 1.2 * 2.0 / 3.0));
        // Lower bound β·ag at long periods.
        assert!(close(d.sa(4.0), 0.2 * 0.25));
    }

    /// EN 1998-1 design spectrum, agR = 0.25 g, γI = 1.2 (ag = 0.30 g),
    /// ground B, type 1 (S = 1.2, TB 0.15, TC 0.5, TD 2.0 s), q = 3.9,
    /// β = 0.2. Hand values (3.13–3.16):
    /// T = 0: 0.30·1.2·2/3 = 0.24; T = 0.3: 0.30·1.2·2.5/3.9 = 0.230769;
    /// T = 1.0: 0.230769·0.5/1.0 = 0.115385; T = 1.5: 0.230769/3 = 0.076923;
    /// T = 2.0: 0.057692 < β·ag = 0.06 → 0.06; T = 3.0: 0.06.
    #[test]
    fn eurocode8_importance_factor_and_lower_bound() {
        let mut e = Ec8Spectrum::new(0.25, SoilClass::B, 1, Some(3.9));
        e.gamma_i = 1.2;
        let s = SpectrumKind::Eurocode8(e);
        let near = |a: f64, b: f64| (a - b).abs() < 5e-7;
        assert!(near(s.sa(0.0), 0.24));
        assert!(near(s.sa(0.3), 0.230769));
        assert!(near(s.sa(1.0), 0.115385));
        assert!(near(s.sa(1.5), 0.076923));
        assert!(near(s.sa(2.0), 0.06));
        assert!(near(s.sa(3.0), 0.06));
        // β = 0.1 lowers the floor: 0.230769·0.5·2/9 = 0.025641 at T = 3 s, floor 0.03.
        e.beta = 0.1;
        assert!(near(e.sa(3.0), 0.03));
        // γI = 1 with ag = 0.30 is the same spectrum as γI = 1.2 with agR = 0.25.
        let same = Ec8Spectrum::new(0.30, SoilClass::B, 1, Some(3.9));
        for t in [0.0, 0.1, 0.4, 0.9, 1.7, 2.5, 4.0] {
            assert!(near(same.sa(t), s.sa(t)));
        }
    }

    /// EN 1998-1 3.2.2.3 vertical elastic spectrum, agR = 0.25 g, γI = 1.2
    /// (ag = 0.30 g), type 1: avg = 0.9·0.30 = 0.27 g, TB 0.05, TC 0.15,
    /// TD 1.0 s, no S. Hand values: T = 0: 0.27; plateau 0.27·3.0 = 0.81;
    /// T = 0.5: 0.81·0.15/0.5 = 0.243; T = 2.0: 0.81·0.15·1.0/4 = 0.030375.
    /// Design (3.2.2.5(5): expressions 3.13–3.16 with avg for ag and S = 1,
    /// so the factor is 2.5, not 3.0; q = 1.5): T = 0: 0.27·2/3 = 0.18;
    /// T = 0.025 (TB/2): 0.27·(2/3 + 0.5·(2.5/1.5 − 2/3)) = 0.315; plateau
    /// 0.27·2.5/1.5 = 0.45; T = 0.3: 0.45·0.15/0.3 = 0.225 (above the floor);
    /// T = 2.0: 0.45·0.15·1.0/4 = 0.016875 < β·avg = 0.054 → 0.054.
    /// Type 2: avg = 0.45·0.30 = 0.135, plateau 0.405.
    #[test]
    fn eurocode8_vertical_spectrum() {
        let mut v = Ec8Spectrum::new(0.25, SoilClass::C, 1, None);
        v.gamma_i = 1.2;
        v.component = Ec8Component::Vertical;
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(v.sa(0.0), 0.27));
        assert!(near(v.sa(0.10), 0.81));
        assert!(near(v.sa(0.5), 0.243));
        assert!(near(v.sa(2.0), 0.030375));
        v.q = Some(1.5);
        assert!(near(v.sa(0.0), 0.18));
        assert!(near(v.sa(0.025), 0.315));
        assert!(near(v.sa(0.10), 0.45));
        assert!(near(v.sa(0.3), 0.225));
        assert!(near(v.sa(2.0), 0.054));
        v.q = None;
        v.spectrum_type = 2;
        assert!(near(v.sa(0.10), 0.405));
    }

    #[test]
    fn values_table_includes_corner_periods() {
        let s = SpectrumKind::Eurocode8(Ec8Spectrum::new(0.25, SoilClass::B, 2, Some(3.0)));
        let t = s.table(4.0);
        assert_eq!(t.first().unwrap()[0], 0.0);
        assert_eq!(t.last().unwrap()[0], 4.0);
        assert!(t.windows(2).all(|w| w[1][0] > w[0][0]));
        // Type 2 ground B: TB 0.05, TC 0.25, TD 1.2 are on the 0.05 grid; 81 rows.
        assert_eq!(t.len(), 81);
        let text = s.table_text(4.0);
        assert!(text.starts_with("T (s)\tSa (g)\n0\t"));
    }

    #[test]
    fn old_files_read_with_defaults() {
        let old = r#"{"Eurocode8":{"ag":0.3,"soil":"B","spectrum_type":1,"damping":0.05,"q":3.9}}"#;
        let k: SpectrumKind = serde_json::from_str(old).unwrap();
        let SpectrumKind::Eurocode8(e) = k else { panic!() };
        assert_eq!((e.gamma_i, e.beta, e.component), (1.0, 0.2, Ec8Component::Horizontal));
        assert_eq!(serde_json::to_string(&SpectrumKind::Eurocode8(e)).unwrap(), old, "defaults are not written");
        let old = r#"{"Asce7":{"sds":1.0,"sd1":0.6,"tl":8.0}}"#;
        let k: SpectrumKind = serde_json::from_str(old).unwrap();
        assert_eq!(k, SpectrumKind::Asce7(Asce7Spectrum::new(1.0, 0.6, 8.0)));
        assert_eq!(serde_json::to_string(&k).unwrap(), old);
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
