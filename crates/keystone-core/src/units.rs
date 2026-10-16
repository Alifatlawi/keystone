//! Display units. The model and solver always work in SI (N, m, s, kg, °C);
//! conversion happens only at the UI / file-export boundary.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForceUnit {
    N,
    KN,
    Kgf,
    Tonf,
    Lb,
    Kip,
}

impl ForceUnit {
    pub const ALL: [ForceUnit; 6] = [Self::N, Self::KN, Self::Kgf, Self::Tonf, Self::Lb, Self::Kip];

    pub fn to_si(self) -> f64 {
        match self {
            Self::N => 1.0,
            Self::KN => 1.0e3,
            Self::Kgf => 9.806_65,
            Self::Tonf => 9_806.65,
            Self::Lb => 4.448_221_615_260_5,
            Self::Kip => 4_448.221_615_260_5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::N => "N",
            Self::KN => "kN",
            Self::Kgf => "kgf",
            Self::Tonf => "tonf",
            Self::Lb => "lb",
            Self::Kip => "kip",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LengthUnit {
    Mm,
    Cm,
    M,
    In,
    Ft,
}

impl LengthUnit {
    pub const ALL: [LengthUnit; 5] = [Self::Mm, Self::Cm, Self::M, Self::In, Self::Ft];

    pub fn to_si(self) -> f64 {
        match self {
            Self::Mm => 1.0e-3,
            Self::Cm => 1.0e-2,
            Self::M => 1.0,
            Self::In => 0.0254,
            Self::Ft => 0.3048,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::In => "in",
            Self::Ft => "ft",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemperatureUnit {
    C,
    F,
}

impl TemperatureUnit {
    /// SI (°C) per unit of temperature *difference*.
    pub fn delta_to_si(self) -> f64 {
        match self {
            Self::C => 1.0,
            Self::F => 5.0 / 9.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::F => "F",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSystem {
    pub force: ForceUnit,
    pub length: LengthUnit,
    pub temperature: TemperatureUnit,
}

impl Default for UnitSystem {
    fn default() -> Self {
        Self::KN_M_C
    }
}

impl UnitSystem {
    pub const KN_M_C: Self = Self::new(ForceUnit::KN, LengthUnit::M, TemperatureUnit::C);
    pub const KN_MM_C: Self = Self::new(ForceUnit::KN, LengthUnit::Mm, TemperatureUnit::C);
    pub const N_MM_C: Self = Self::new(ForceUnit::N, LengthUnit::Mm, TemperatureUnit::C);
    pub const N_M_C: Self = Self::new(ForceUnit::N, LengthUnit::M, TemperatureUnit::C);
    pub const KGF_M_C: Self = Self::new(ForceUnit::Kgf, LengthUnit::M, TemperatureUnit::C);
    pub const TONF_M_C: Self = Self::new(ForceUnit::Tonf, LengthUnit::M, TemperatureUnit::C);
    pub const KIP_IN_F: Self = Self::new(ForceUnit::Kip, LengthUnit::In, TemperatureUnit::F);
    pub const KIP_FT_F: Self = Self::new(ForceUnit::Kip, LengthUnit::Ft, TemperatureUnit::F);
    pub const LB_IN_F: Self = Self::new(ForceUnit::Lb, LengthUnit::In, TemperatureUnit::F);
    pub const LB_FT_F: Self = Self::new(ForceUnit::Lb, LengthUnit::Ft, TemperatureUnit::F);

    pub const PRESETS: [Self; 10] = [
        Self::KN_M_C,
        Self::KN_MM_C,
        Self::N_MM_C,
        Self::N_M_C,
        Self::KGF_M_C,
        Self::TONF_M_C,
        Self::KIP_IN_F,
        Self::KIP_FT_F,
        Self::LB_IN_F,
        Self::LB_FT_F,
    ];

    pub const fn new(force: ForceUnit, length: LengthUnit, temperature: TemperatureUnit) -> Self {
        Self { force, length, temperature }
    }

    /// Parses strings like `"kN,m,C"` or `"kip, in, F"`.
    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<String> = s.split(',').map(|p| p.trim().to_ascii_lowercase()).collect();
        if parts.len() != 3 {
            return None;
        }
        let force = ForceUnit::ALL.into_iter().find(|u| u.label().to_ascii_lowercase() == parts[0])?;
        let length = LengthUnit::ALL.into_iter().find(|u| u.label() == parts[1])?;
        let temperature = match parts[2].as_str() {
            "c" => TemperatureUnit::C,
            "f" => TemperatureUnit::F,
            _ => return None,
        };
        Some(Self { force, length, temperature })
    }

    pub fn to_display(&self, q: Quantity, si: f64) -> f64 {
        si / q.si_per_unit(self)
    }

    pub fn from_display(&self, q: Quantity, value: f64) -> f64 {
        value * q.si_per_unit(self)
    }

    pub fn label(&self, q: Quantity) -> String {
        q.label(self)
    }

    /// Display unit of stresses and moduli as (SI per unit, label) when it
    /// differs from force/length², following engineering convention: SI
    /// systems with metre lengths show MPa instead of N/m² or kN/m²; US
    /// systems show ksi (kip) or psi (lb) for inch and foot lengths; the
    /// metre-based kgf and tonf systems show kgf/cm² and tonf/cm². `None`
    /// keeps force/length² (N/mm², kN/cm², ...). Storage stays SI (Pa).
    pub fn stress_unit(&self) -> Option<(f64, &'static str)> {
        use ForceUnit as F;
        use LengthUnit as L;
        const PSI: f64 = 6_894.757_293_168_361;
        match (self.force, self.length) {
            (F::N | F::KN, L::M) => Some((1.0e6, "MPa")),
            (F::Kip, L::In | L::Ft) => Some((1.0e3 * PSI, "ksi")),
            (F::Lb, L::In | L::Ft) => Some((PSI, "psi")),
            (F::Kgf, L::M) => Some((9.806_65e4, "kgf/cm²")),
            (F::Tonf, L::M) => Some((9.806_65e7, "tonf/cm²")),
            _ => None,
        }
    }
}

impl fmt::Display for UnitSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}, {}", self.force.label(), self.length.label(), self.temperature.label())
    }
}

/// Physical dimension of a value, used to convert between SI and display units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    Length,
    Force,
    Moment,
    /// Material stresses and moduli (E, G, fy, f'c, design stresses). Shown in
    /// the engineering stress unit of the force family (see
    /// [`UnitSystem::stress_unit`]), e.g. MPa rather than kN/m².
    Stress,
    /// Surface loads and other force per area quantities that stay in the
    /// system's force/length² (kN/m², kip/ft²).
    Pressure,
    ForcePerLength,
    Area,
    SectionModulus,
    Inertia,
    UnitWeight,
    MassDensity,
    Mass,
    MassMomentOfInertia,
    TranslationalStiffness,
    RotationalStiffness,
    TemperatureChange,
    ThermalCoefficient,
    Angle,
    Time,
    Frequency,
    Dimensionless,
}

impl Quantity {
    pub fn si_per_unit(self, u: &UnitSystem) -> f64 {
        let f = u.force.to_si();
        let l = u.length.to_si();
        let t = u.temperature.delta_to_si();
        match self {
            Self::Length => l,
            Self::Force => f,
            Self::Moment | Self::RotationalStiffness => f * l,
            Self::Stress => u.stress_unit().map_or(f / (l * l), |s| s.0),
            Self::Pressure => f / (l * l),
            Self::ForcePerLength | Self::TranslationalStiffness | Self::Mass => f / l,
            Self::Area => l * l,
            Self::SectionModulus => l * l * l,
            Self::Inertia => l * l * l * l,
            Self::UnitWeight => f / (l * l * l),
            Self::MassDensity => f / (l * l * l * l),
            Self::MassMomentOfInertia => f * l,
            Self::TemperatureChange => t,
            Self::ThermalCoefficient => 1.0 / t,
            Self::Angle | Self::Time | Self::Frequency | Self::Dimensionless => 1.0,
        }
    }

    pub fn label(self, u: &UnitSystem) -> String {
        let f = u.force.label();
        let l = u.length.label();
        let t = u.temperature.label();
        match self {
            Self::Length => l.to_string(),
            Self::Force => f.to_string(),
            Self::Moment => format!("{f}-{l}"),
            Self::RotationalStiffness => format!("{f}-{l}/rad"),
            Self::Stress => u
                .stress_unit()
                .map_or_else(|| format!("{f}/{l}²"), |s| s.1.to_string()),
            Self::Pressure => format!("{f}/{l}²"),
            Self::ForcePerLength | Self::TranslationalStiffness => format!("{f}/{l}"),
            Self::Area => format!("{l}²"),
            Self::SectionModulus => format!("{l}³"),
            Self::Inertia => format!("{l}^4"),
            Self::UnitWeight => format!("{f}/{l}³"),
            Self::Mass => format!("{f}-s²/{l}"),
            Self::MassDensity => format!("{f}-s²/{l}^4"),
            Self::MassMomentOfInertia => format!("{f}-{l}-s²"),
            Self::TemperatureChange => t.to_string(),
            Self::ThermalCoefficient => format!("1/{t}"),
            Self::Angle => "deg".to_string(),
            Self::Time => "s".to_string(),
            Self::Frequency => "Hz".to_string(),
            Self::Dimensionless => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let u = UnitSystem::KIP_IN_F;
        let si = 12_345.0;
        let d = u.to_display(Quantity::Moment, si);
        assert!((u.from_display(Quantity::Moment, d) - si).abs() < 1e-9);
        // 1 kip-in = 112.98 N-m
        assert!((u.from_display(Quantity::Moment, 1.0) - 112.984_829).abs() < 1e-5);
    }

    #[test]
    fn stresses_use_engineering_units() {
        let si = 355.0e6;
        let u = UnitSystem::KN_M_C;
        assert_eq!(u.label(Quantity::Stress), "MPa");
        assert!((u.to_display(Quantity::Stress, si) - 355.0).abs() < 1e-9);
        assert!((u.from_display(Quantity::Stress, 355.0) - si).abs() < 1e-6);
        // Surface loads stay in force/length².
        assert_eq!(u.label(Quantity::Pressure), "kN/m²");
        assert!((u.to_display(Quantity::Pressure, 5.0e3) - 5.0).abs() < 1e-12);
        assert_eq!(UnitSystem::N_M_C.label(Quantity::Stress), "MPa");
        assert_eq!(UnitSystem::N_MM_C.label(Quantity::Stress), "N/mm²");
        assert!((UnitSystem::N_MM_C.to_display(Quantity::Stress, si) - 355.0).abs() < 1e-9);
        for u in [UnitSystem::KIP_IN_F, UnitSystem::KIP_FT_F] {
            assert_eq!(u.label(Quantity::Stress), "ksi");
            assert!((u.to_display(Quantity::Stress, 344.737_865e6) - 50.0).abs() < 1e-6);
        }
        assert_eq!(UnitSystem::KIP_FT_F.label(Quantity::Pressure), "kip/ft²");
        assert_eq!(UnitSystem::LB_FT_F.label(Quantity::Stress), "psi");
        assert_eq!(UnitSystem::KGF_M_C.label(Quantity::Stress), "kgf/cm²");
        assert!((UnitSystem::TONF_M_C.to_display(Quantity::Stress, 235.36e6) - 2.4).abs() < 1e-4);
        assert_eq!(UnitSystem::KN_MM_C.label(Quantity::Stress), "kN/mm²");
    }

    #[test]
    fn parse() {
        assert_eq!(UnitSystem::parse("kN, m, C"), Some(UnitSystem::KN_M_C));
        assert_eq!(UnitSystem::parse("kip,in,F"), Some(UnitSystem::KIP_IN_F));
        assert_eq!(UnitSystem::parse("bogus"), None);
    }
}
