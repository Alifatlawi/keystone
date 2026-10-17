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

/// Unit of rotations (joint rotations, member end rotations, drift angles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotationUnit {
    Rad,
    Mrad,
    Deg,
}

impl RotationUnit {
    pub const ALL: [RotationUnit; 3] = [Self::Rad, Self::Mrad, Self::Deg];

    /// Radians per unit.
    pub fn to_si(self) -> f64 {
        match self {
            Self::Rad => 1.0,
            Self::Mrad => 1.0e-3,
            Self::Deg => std::f64::consts::PI / 180.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rad => "rad",
            Self::Mrad => "mrad",
            Self::Deg => "deg",
        }
    }
}

/// Groups of displayed values that have their own unit and number of
/// decimal places (Options › Units and decimals…, after RFEM's "Units and
/// Decimal Places"). Quantities outside these groups are shown with four
/// significant digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UnitCategory {
    /// Coordinates, spans, storey heights, member lengths.
    Length,
    /// Cross-section dimensions (depth, widths, thicknesses, covers).
    SectionDimension,
    /// Cross-section properties: areas, moduli, second moments, warping constants.
    SectionProperty,
    /// Translations of joints and members (deflections, drifts).
    Displacement,
    /// Rotations of joints and members.
    Rotation,
    Force,
    Moment,
    /// Line loads and forces per length.
    ForcePerLength,
    /// Stresses and moduli of materials.
    Stress,
    /// Surface loads.
    Pressure,
    /// Ratios and factors without unit (utilisation, factors).
    Ratio,
}

impl UnitCategory {
    pub const COUNT: usize = 11;
    pub const ALL: [UnitCategory; Self::COUNT] = [
        Self::Length,
        Self::SectionDimension,
        Self::SectionProperty,
        Self::Displacement,
        Self::Rotation,
        Self::Force,
        Self::Moment,
        Self::ForcePerLength,
        Self::Stress,
        Self::Pressure,
        Self::Ratio,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Length => "Lengths (geometry)",
            Self::SectionDimension => "Section dimensions",
            Self::SectionProperty => "Section properties",
            Self::Displacement => "Displacements",
            Self::Rotation => "Rotations",
            Self::Force => "Forces",
            Self::Moment => "Moments",
            Self::ForcePerLength => "Line loads, forces per length",
            Self::Stress => "Stresses, material strengths and moduli",
            Self::Pressure => "Surface loads",
            Self::Ratio => "Ratios and factors",
        }
    }

    /// Stable name in the model file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::SectionDimension => "section_dimension",
            Self::SectionProperty => "section_property",
            Self::Displacement => "displacement",
            Self::Rotation => "rotation",
            Self::Force => "force",
            Self::Moment => "moment",
            Self::ForcePerLength => "force_per_length",
            Self::Stress => "stress",
            Self::Pressure => "pressure",
            Self::Ratio => "ratio",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }
}

/// The largest number of decimal places a category can be given.
pub const MAX_DECIMALS: u8 = 9;

/// Decimal places chosen per [`UnitCategory`]; `None` uses the default of
/// the category's display unit ([`UnitSystem::auto_decimals`]). Written to
/// the file as a map from the category key to the number, only for the
/// categories that were chosen, so unknown keys from newer versions are
/// ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Decimals(pub [Option<u8>; UnitCategory::COUNT]);

impl Decimals {
    pub fn is_auto(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    pub fn get(&self, c: UnitCategory) -> Option<u8> {
        self.0[c.index()]
    }

    pub fn set(&mut self, c: UnitCategory, d: Option<u8>) {
        self.0[c.index()] = d.map(|d| d.min(MAX_DECIMALS));
    }
}

impl Serialize for Decimals {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let map: std::collections::BTreeMap<&str, u8> =
            UnitCategory::ALL.into_iter().filter_map(|c| self.get(c).map(|d| (c.key(), d))).collect();
        map.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Decimals {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let map = std::collections::BTreeMap::<String, u8>::deserialize(d)?;
        let mut out = Decimals::default();
        for (k, v) in map {
            if let Some(c) = UnitCategory::from_key(&k) {
                out.set(c, Some(v));
            }
        }
        Ok(out)
    }
}

/// Display units: the base force, length and temperature units, plus the
/// units of section dimensions, section properties, displacements and
/// rotations and the decimal places of each [`UnitCategory`]. The optional
/// parts follow the base system when unset ([`UnitSystem::section_unit`] …):
/// metric systems show sections in mm, section properties in cm², cm³, cm^4,
/// displacements in mm and rotations in mrad; US systems use in and rad.
/// Only the parts that were set are written to the model file, so files
/// that never set them stay as they were.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSystem {
    pub force: ForceUnit,
    pub length: LengthUnit,
    pub temperature: TemperatureUnit,
    /// Unit of section dimensions; `None` follows the base system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<LengthUnit>,
    /// Length unit of section properties (cm gives cm², cm³, cm^4, cm^6);
    /// `None` follows the base system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_property: Option<LengthUnit>,
    /// Unit of displacements; `None` follows the base system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub displacement: Option<LengthUnit>,
    /// Unit of rotations; `None` follows the base system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<RotationUnit>,
    /// Decimal places per category (unset: the default of the unit).
    #[serde(default, skip_serializing_if = "Decimals::is_auto")]
    pub decimals: Decimals,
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
        Self {
            force,
            length,
            temperature,
            section: None,
            section_property: None,
            displacement: None,
            rotation: None,
            decimals: Decimals([None; UnitCategory::COUNT]),
        }
    }

    /// The base system only (force, length, temperature), every other
    /// choice back to its default.
    pub const fn base(&self) -> Self {
        Self::new(self.force, self.length, self.temperature)
    }

    /// True when the base length unit is metric (mm, cm, m).
    pub fn is_metric(&self) -> bool {
        matches!(self.length, LengthUnit::Mm | LengthUnit::Cm | LengthUnit::M)
    }

    /// Unit of section dimensions: the chosen one, else mm (metric) or in.
    pub fn section_unit(&self) -> LengthUnit {
        self.section.unwrap_or(if self.is_metric() { LengthUnit::Mm } else { LengthUnit::In })
    }

    /// Length unit of section properties: the chosen one, else cm (metric) or in.
    pub fn section_property_unit(&self) -> LengthUnit {
        self.section_property.unwrap_or(if self.is_metric() { LengthUnit::Cm } else { LengthUnit::In })
    }

    /// Unit of displacements: the chosen one, else mm (metric) or in.
    pub fn displacement_unit(&self) -> LengthUnit {
        self.displacement.unwrap_or(if self.is_metric() { LengthUnit::Mm } else { LengthUnit::In })
    }

    /// Unit of rotations: the chosen one, else mrad (metric) or rad.
    pub fn rotation_unit(&self) -> RotationUnit {
        self.rotation.unwrap_or(if self.is_metric() { RotationUnit::Mrad } else { RotationUnit::Rad })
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
        Some(Self::new(force, length, temperature))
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

    // ---- decimals and formatting ----------------------------------------------------------

    /// Decimal places of a category: the chosen number or the default of its unit.
    pub fn decimals_of(&self, c: UnitCategory) -> u8 {
        self.decimals.get(c).unwrap_or_else(|| self.auto_decimals(c))
    }

    /// Default decimal places of a category for its display unit, chosen
    /// so that everyday values show three to five significant digits
    /// (12.35 kN, 355.0 MPa, 8356.11 cm^4, 12.35 mm, 0.250 in).
    pub fn auto_decimals(&self, c: UnitCategory) -> u8 {
        use ForceUnit as F;
        use LengthUnit as L;
        let force = |f: ForceUnit| -> i32 { match f {
            F::N | F::Kgf | F::Lb => 0,
            F::KN | F::Kip => 2,
            F::Tonf => 3,
        } };
        // Decimal places gained (+) or lost (-) by "per length unit" against per metre or foot.
        let per_length = |l: LengthUnit| match l {
            L::M | L::Ft => 0i32,
            L::Cm => 1,
            L::In => 2,
            L::Mm => 3,
        };
        match c {
            UnitCategory::Length => match self.length {
                L::Mm => 1,
                L::Cm | L::In => 2,
                L::M | L::Ft => 3,
            },
            UnitCategory::SectionDimension => match self.section_unit() {
                L::Mm => 1,
                L::Cm => 2,
                L::In => 3,
                L::M | L::Ft => 4,
            },
            UnitCategory::SectionProperty => match self.section_property_unit() {
                L::Mm => 0,
                L::Cm | L::In => 2,
                L::M | L::Ft => 8,
            },
            UnitCategory::Displacement => match self.displacement_unit() {
                L::Mm => 2,
                L::Cm | L::In => 3,
                L::Ft => 4,
                L::M => 5,
            },
            UnitCategory::Rotation => match self.rotation_unit() {
                RotationUnit::Mrad => 2,
                RotationUnit::Deg => 3,
                RotationUnit::Rad => 5,
            },
            UnitCategory::Force => force(self.force) as u8,
            UnitCategory::Moment => (force(self.force) - per_length(self.length)).max(0) as u8,
            UnitCategory::ForcePerLength => (force(self.force) + per_length(self.length)).clamp(0, 6) as u8,
            UnitCategory::Stress => match self.stress_unit().map(|s| s.1) {
                Some("MPa") => 1,
                Some("ksi") => 2,
                Some("psi") => 0,
                Some(_) => 2,
                // force/length² without an engineering stress unit: N/mm² and kN/cm², kN/mm².
                None => match (self.force, self.length) {
                    (F::N, L::Mm) => 1,
                    (F::KN, L::Cm) => 2,
                    _ => 3,
                },
            },
            UnitCategory::Pressure => match (self.force, self.length) {
                (F::KN, L::M) | (F::Kgf, L::M) => 2,
                (F::Kip, L::Ft) | (F::Tonf, L::M) => 3,
                (F::Lb, L::Ft) => 1,
                (F::N, L::M) => 0,
                _ => (force(self.force) + 2 * per_length(self.length)).clamp(0, MAX_DECIMALS as i32) as u8,
            },
            UnitCategory::Ratio => 3,
        }
    }

    /// The display text of an SI value: in the display unit of `q`, with
    /// the decimal places of its category (four significant digits for
    /// quantities without a category); never in exponent notation and
    /// never "-0". The unit is not included (see [`Self::format_with_unit`]).
    pub fn format(&self, q: Quantity, si: f64) -> String {
        self.format_display(q, self.to_display(q, si))
    }

    /// [`Self::format`] of a value already in display units.
    pub fn format_display(&self, q: Quantity, value: f64) -> String {
        match q.category() {
            Some(c) => fmt_fixed(value, self.decimals_of(c) as usize),
            None => fmt_sig(value, 4),
        }
    }

    /// [`Self::format`] followed by the unit label: "12.50 kN", "355.0 MPa".
    pub fn format_with_unit(&self, q: Quantity, si: f64) -> String {
        let n = self.format(q, si);
        let l = q.label(self);
        if l.is_empty() { n } else { format!("{n} {l}") }
    }
}

/// `v` with exactly `decimals` decimal places, without exponent notation;
/// a value that rounds to zero prints without a minus sign. Infinite and
/// undefined values print as "∞", "-∞" and "n/a".
pub fn fmt_fixed(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "n/a".into() } else if v > 0.0 { "∞".into() } else { "-∞".into() };
    }
    let s = format!("{v:.decimals$}");
    if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
        s[1..].to_string()
    } else {
        s
    }
}

/// `v` with `digits` significant digits (trailing zeros dropped), without
/// exponent notation however small or large it is: 1.2e-5 prints as
/// "0.000012", 2.5e9 as "2500000000".
pub fn fmt_sig(v: f64, digits: usize) -> String {
    if !v.is_finite() {
        return fmt_fixed(v, 0);
    }
    if v == 0.0 {
        return "0".into();
    }
    let digits = digits.max(1) as i32;
    let magnitude = v.abs().log10().floor() as i32;
    let decimals = (digits - 1 - magnitude).clamp(0, 300) as usize;
    let s = fmt_fixed(v, decimals);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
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
    /// Areas of the geometry (floor areas, surfaces) in the base length unit².
    Area,
    /// Cross-section dimensions (depth, widths, thicknesses), in
    /// [`UnitSystem::section_unit`].
    SectionDimension,
    /// Cross-section areas (A, shear areas), in the section property unit².
    SectionArea,
    /// Section moduli (S, Z, W), in the section property unit³.
    SectionModulus,
    /// Second moments of area and the torsion constant, in the section
    /// property unit⁴.
    Inertia,
    /// Warping constant, in the section property unit⁶.
    WarpingConstant,
    /// Translations of joints and members, in [`UnitSystem::displacement_unit`].
    Displacement,
    /// Rotations of joints and members, in [`UnitSystem::rotation_unit`]
    /// (input angles of the geometry are [`Quantity::Angle`], in degrees).
    Rotation,
    UnitWeight,
    MassDensity,
    Mass,
    MassMomentOfInertia,
    TranslationalStiffness,
    RotationalStiffness,
    /// Rotational stiffness per unit length (rotational line springs),
    /// force·length/rad per length.
    RotationalStiffnessPerLength,
    TemperatureChange,
    ThermalCoefficient,
    /// Curvature (imposed curvature strains), 1/length.
    Curvature,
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
        let sp = u.section_property_unit().to_si();
        match self {
            Self::Length => l,
            Self::Force | Self::RotationalStiffnessPerLength => f,
            Self::Moment | Self::RotationalStiffness => f * l,
            Self::Stress => u.stress_unit().map_or(f / (l * l), |s| s.0),
            Self::Pressure => f / (l * l),
            Self::ForcePerLength | Self::TranslationalStiffness | Self::Mass => f / l,
            Self::Area => l * l,
            Self::SectionDimension => u.section_unit().to_si(),
            Self::SectionArea => sp * sp,
            Self::SectionModulus => sp * sp * sp,
            Self::Inertia => sp.powi(4),
            Self::WarpingConstant => sp.powi(6),
            Self::Displacement => u.displacement_unit().to_si(),
            Self::Rotation => u.rotation_unit().to_si(),
            Self::UnitWeight => f / (l * l * l),
            Self::MassDensity => f / (l * l * l * l),
            Self::MassMomentOfInertia => f * l,
            Self::TemperatureChange => t,
            Self::ThermalCoefficient => 1.0 / t,
            Self::Curvature => 1.0 / l,
            Self::Angle | Self::Time | Self::Frequency | Self::Dimensionless => 1.0,
        }
    }

    pub fn label(self, u: &UnitSystem) -> String {
        let f = u.force.label();
        let l = u.length.label();
        let t = u.temperature.label();
        let sp = u.section_property_unit().label();
        match self {
            Self::Length => l.to_string(),
            Self::Force => f.to_string(),
            Self::Moment => format!("{f}-{l}"),
            Self::RotationalStiffness => format!("{f}-{l}/rad"),
            Self::RotationalStiffnessPerLength => format!("{f}-{l}/rad/{l}"),
            Self::Stress => u
                .stress_unit()
                .map_or_else(|| format!("{f}/{l}²"), |s| s.1.to_string()),
            Self::Pressure => format!("{f}/{l}²"),
            Self::ForcePerLength | Self::TranslationalStiffness => format!("{f}/{l}"),
            Self::Area => format!("{l}²"),
            Self::SectionDimension => u.section_unit().label().to_string(),
            Self::SectionArea => format!("{sp}²"),
            Self::SectionModulus => format!("{sp}³"),
            Self::Inertia => format!("{sp}^4"),
            Self::WarpingConstant => format!("{sp}^6"),
            Self::Displacement => u.displacement_unit().label().to_string(),
            Self::Rotation => u.rotation_unit().label().to_string(),
            Self::UnitWeight => format!("{f}/{l}³"),
            Self::Mass => format!("{f}-s²/{l}"),
            Self::MassDensity => format!("{f}-s²/{l}^4"),
            Self::MassMomentOfInertia => format!("{f}-{l}-s²"),
            Self::TemperatureChange => t.to_string(),
            Self::ThermalCoefficient => format!("1/{t}"),
            Self::Curvature => format!("1/{l}"),
            Self::Angle => "deg".to_string(),
            Self::Time => "s".to_string(),
            Self::Frequency => "Hz".to_string(),
            Self::Dimensionless => String::new(),
        }
    }

    /// The category whose unit and decimals the quantity is shown with;
    /// `None` for quantities shown with four significant digits.
    pub fn category(self) -> Option<UnitCategory> {
        Some(match self {
            Self::Length => UnitCategory::Length,
            Self::SectionDimension => UnitCategory::SectionDimension,
            Self::SectionArea | Self::SectionModulus | Self::Inertia | Self::WarpingConstant => UnitCategory::SectionProperty,
            Self::Displacement => UnitCategory::Displacement,
            Self::Rotation => UnitCategory::Rotation,
            Self::Force => UnitCategory::Force,
            Self::Moment => UnitCategory::Moment,
            Self::ForcePerLength => UnitCategory::ForcePerLength,
            Self::Stress => UnitCategory::Stress,
            Self::Pressure => UnitCategory::Pressure,
            Self::Dimensionless => UnitCategory::Ratio,
            _ => return None,
        })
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

    #[test]
    fn new_quantities_convert_in_their_own_units() {
        let u = UnitSystem::KN_M_C;
        // Section dimensions in mm, properties in cm, displacements in mm, rotations in mrad.
        assert_eq!(u.label(Quantity::SectionDimension), "mm");
        assert!((u.to_display(Quantity::SectionDimension, 0.019) - 19.0).abs() < 1e-9);
        assert_eq!(u.label(Quantity::SectionArea), "cm²");
        assert!((u.to_display(Quantity::SectionArea, 53.8e-4) - 53.8).abs() < 1e-9);
        assert_eq!(u.label(Quantity::SectionModulus), "cm³");
        assert!((u.to_display(Quantity::SectionModulus, 904e-6) - 904.0).abs() < 1e-9);
        assert_eq!(u.label(Quantity::Inertia), "cm^4");
        assert!((u.to_display(Quantity::Inertia, 2.41868e-4) - 24_186.8).abs() < 1e-6);
        assert_eq!(u.label(Quantity::WarpingConstant), "cm^6");
        assert!((u.to_display(Quantity::WarpingConstant, 1.26e-6) - 1.26e6).abs() < 1e-3);
        assert_eq!(u.label(Quantity::Displacement), "mm");
        assert!((u.to_display(Quantity::Displacement, -1.94533e-5) + 0.019_453_3).abs() < 1e-12);
        assert_eq!(u.label(Quantity::Rotation), "mrad");
        assert!((u.to_display(Quantity::Rotation, 0.0025) - 2.5).abs() < 1e-12);
        // Geometry areas keep the base length unit.
        assert_eq!(u.label(Quantity::Area), "m²");

        let us = UnitSystem::KIP_FT_F;
        assert_eq!(us.label(Quantity::SectionDimension), "in");
        assert!((us.to_display(Quantity::SectionDimension, 0.0254) - 1.0).abs() < 1e-12);
        assert_eq!(us.label(Quantity::Inertia), "in^4");
        assert!((us.to_display(Quantity::Inertia, 0.0254f64.powi(4) * 1830.0) - 1830.0).abs() < 1e-6);
        assert_eq!(us.label(Quantity::Displacement), "in");
        assert_eq!(us.label(Quantity::Rotation), "rad");
        assert_eq!(us.label(Quantity::Stress), "ksi");

        // Chosen units win over the defaults and convert back.
        let mut c = UnitSystem::KN_M_C;
        c.section_property = Some(LengthUnit::Mm);
        c.rotation = Some(RotationUnit::Deg);
        assert_eq!(c.label(Quantity::Inertia), "mm^4");
        assert!((c.to_display(Quantity::Inertia, 1.0e-6) - 1.0e6).abs() < 1e-3);
        assert!((c.from_display(Quantity::Rotation, 180.0) - std::f64::consts::PI).abs() < 1e-12);
    }

    #[test]
    fn formatter_has_fixed_decimals_and_no_exponent() {
        let u = UnitSystem::KN_M_C;
        assert_eq!(u.format(Quantity::Force, 4_828.94), "4.83");
        assert_eq!(u.format(Quantity::Moment, -25_293.1), "-25.29");
        assert_eq!(u.format(Quantity::Length, 3.5), "3.500");
        assert_eq!(u.format(Quantity::SectionDimension, 0.019), "19.0");
        assert_eq!(u.format(Quantity::Inertia, 2.41868e-4), "24186.80");
        assert_eq!(u.format(Quantity::Displacement, -1.94533e-5), "-0.02");
        assert_eq!(u.format(Quantity::Displacement, -0.00100401), "-1.00");
        assert_eq!(u.format(Quantity::Rotation, 3.2e-4), "0.32");
        assert_eq!(u.format(Quantity::Stress, 355.0e6), "355.0");
        assert_eq!(u.format(Quantity::Dimensionless, 0.8766), "0.877");
        assert_eq!(u.format_with_unit(Quantity::Moment, 12_500.0), "12.50 kN-m");
        assert_eq!(u.format_with_unit(Quantity::Dimensionless, 0.5), "0.500");
        // Never "-0.00".
        assert_eq!(u.format(Quantity::Force, -1.0e-3), "0.00");
        // Quantities without a category: four significant digits, no exponent.
        assert_eq!(u.format(Quantity::ThermalCoefficient, 1.2e-5), "0.000012");
        assert_eq!(u.format(Quantity::Time, 0.51234), "0.5123");
        for v in [1.5e-7, -3.3e-12, 2.5e9, 1.0e15, 123.456] {
            for q in [Quantity::Force, Quantity::Inertia, Quantity::Displacement, Quantity::Frequency, Quantity::Dimensionless] {
                let s = u.format(q, v);
                assert!(!s.contains('e') && !s.contains('E'), "{q:?} {v} -> {s}");
            }
        }
        // US units.
        let us = UnitSystem::KIP_FT_F;
        assert_eq!(us.format_with_unit(Quantity::SectionDimension, 0.0254 * 0.56), "0.560 in");
        assert_eq!(us.format_with_unit(Quantity::Force, 4_448.221_615_260_5 * 12.345), "12.35 kip");
        assert_eq!(us.format_with_unit(Quantity::Moment, 4_448.221_615_260_5 * 0.3048 * 100.0), "100.00 kip-ft");
        assert_eq!(us.format_with_unit(Quantity::Stress, 344.737_865e6), "50.00 ksi");
        // Chosen decimals.
        let mut d = UnitSystem::KN_M_C;
        d.decimals.set(UnitCategory::Force, Some(1));
        assert_eq!(d.format(Quantity::Force, 4_828.94), "4.8");
        assert_eq!(d.decimals_of(UnitCategory::Moment), 2);
    }

    #[test]
    fn fixed_and_significant_helpers() {
        assert_eq!(fmt_fixed(-0.0, 2), "0.00");
        assert_eq!(fmt_fixed(-0.004, 2), "0.00");
        assert_eq!(fmt_fixed(-0.005, 1), "0.0");
        assert_eq!(fmt_fixed(1.0 / 3.0, 3), "0.333");
        assert_eq!(fmt_fixed(f64::NAN, 2), "n/a");
        assert_eq!(fmt_sig(0.0, 4), "0");
        assert_eq!(fmt_sig(-1234.5678, 4), "-1235");
        assert_eq!(fmt_sig(2.5e9, 4), "2500000000");
        assert_eq!(fmt_sig(7.85e-6, 3), "0.00000785");
    }

    #[test]
    fn unit_choices_round_trip_and_old_files_are_unchanged() {
        // A file without the new parts reads as the base system with defaults.
        let old: UnitSystem = serde_json::from_str(r#"{"force":"KN","length":"M","temperature":"C"}"#).unwrap();
        assert_eq!(old, UnitSystem::KN_M_C);
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"force":"KN","length":"M","temperature":"C"}"#);
        let mut u = UnitSystem::KIP_IN_F;
        u.section = Some(LengthUnit::Mm);
        u.displacement = Some(LengthUnit::Mm);
        u.rotation = Some(RotationUnit::Mrad);
        u.decimals.set(UnitCategory::Displacement, Some(1));
        let text = serde_json::to_string(&u).unwrap();
        assert!(text.contains(r#""decimals":{"displacement":1}"#), "{text}");
        let back: UnitSystem = serde_json::from_str(&text).unwrap();
        assert_eq!(back, u);
        // Unknown decimal categories (from a newer version) are ignored.
        let newer: UnitSystem =
            serde_json::from_str(r#"{"force":"KN","length":"M","temperature":"C","decimals":{"force":1,"future":3}}"#).unwrap();
        assert_eq!(newer.decimals.get(UnitCategory::Force), Some(1));
        assert_eq!(newer.base(), UnitSystem::KN_M_C);
    }
}
