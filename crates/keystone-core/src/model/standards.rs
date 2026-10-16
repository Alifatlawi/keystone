//! Project standards: which standards a model is designed to, chosen once
//! when the model is created (File › New model, "Standards" step) and
//! editable later (Define › Project standards…). RFEM keeps the same choice
//! in its Base Data ("Standards I": one standard group plus National Annex
//! for load case classification and combinations, load wizards and each
//! design add-on); SAP2000 spreads it over the region of the material
//! library and the design preferences.
//!
//! The choice drives the defaults of a new model: the material grades, the
//! combination standard and the action categories of its patterns, the
//! steel and concrete design codes and editions with their NDP set, the
//! seismic mass, the type of response spectrum, the axis naming and the
//! display units. Only data lives here; the material library
//! (`keystone_library`), the combination rules (`keystone_loads`) and the
//! design codes (`keystone_design`) read it.
//!
//! The model keeps it in [`crate::Model::standards`], left out of the file
//! when unset, so models saved before it existed load (and save) unchanged.

use crate::loads::combination_settings::{CombinationCode, En1990Params};
use crate::loads::{ActionCategory, ImposedCategory, PatternFactor, PatternType};
use crate::model::Model;
use crate::units::{ForceUnit, LengthUnit, TemperatureUnit, UnitSystem};
use serde::{Deserialize, Serialize};

/// The family of standards a project follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Region {
    /// Eurocodes: EN 1990 combinations, EN 1993-1-1 steel, EN 1992-1-1
    /// concrete, EN 1998-1 spectra, with a National Annex.
    Eurocode,
    /// United States: ASCE 7-22 loads and combinations, AISC 360 steel,
    /// ACI 318 concrete.
    Us,
    /// Saudi Building Code: SBC 301 loads (ASCE 7 based), SBC 306 steel
    /// (AISC 360 based), SBC 304 concrete (ACI 318 based). Framework only:
    /// the base US standards are applied; SBC-specific provisions are not
    /// implemented.
    Saudi,
    /// Egyptian Code of Practice: ECP 201 loads, ECP 205 steel, ECP 203
    /// concrete. Framework only: no combination or design rules of ECP are
    /// implemented, so the model gets none by default.
    Egypt,
}

impl Region {
    pub const ALL: [Region; 4] = [Self::Eurocode, Self::Us, Self::Saudi, Self::Egypt];

    pub fn label(self) -> &'static str {
        match self {
            Self::Eurocode => "Eurocode (EN)",
            Self::Us => "United States (ASCE 7 / AISC / ACI)",
            Self::Saudi => "Saudi Arabia (SBC)",
            Self::Egypt => "Egypt (ECP)",
        }
    }

    /// One line about what the choice means.
    pub fn description(self) -> &'static str {
        match self {
            Self::Eurocode => "EN 1990 combinations, EN 1993-1-1 steel, EN 1992-1-1 concrete, EN 1998-1 spectra; NDPs from the chosen National Annex.",
            Self::Us => "ASCE 7-22 combinations and seismic mass, AISC 360 steel, ACI 318 concrete, ASCE 7 spectra.",
            Self::Saudi => "Framework only: SBC 301/306/304 follow ASCE 7, AISC 360 and ACI 318, which are applied; SBC-specific provisions are not implemented yet.",
            Self::Egypt => "Framework only: ECP 201/205/203 rules are not implemented yet; no code combinations or design code are set. Choose them yourself.",
        }
    }

    /// True for regions whose own provisions are not implemented yet.
    pub fn is_framework_only(self) -> bool {
        matches!(self, Self::Saudi | Self::Egypt)
    }

    /// Short designations of the region's own standards (loads, steel, concrete).
    pub fn local_codes(self) -> Option<[&'static str; 3]> {
        match self {
            Self::Saudi => Some(["SBC 301", "SBC 306", "SBC 304"]),
            Self::Egypt => Some(["ECP 201", "ECP 205", "ECP 203"]),
            _ => None,
        }
    }

    /// True for the Eurocodes, which leave parameters to a National Annex.
    pub fn has_national_annex(self) -> bool {
        self == Self::Eurocode
    }
}

/// A National Annex of the Eurocodes. Only the values recommended by CEN
/// are available: the values of a country's annex must be entered clause
/// by clause from the published annex before it can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NationalAnnex {
    /// Identifier stored in the model ("recommended", "gb", "de", …).
    pub id: &'static str,
    pub label: &'static str,
    pub available: bool,
}

/// The annexes shown in the standards step.
pub const NATIONAL_ANNEXES: [NationalAnnex; 7] = [
    NationalAnnex { id: "recommended", label: "CEN (recommended values)", available: true },
    NationalAnnex { id: "gb", label: "United Kingdom (BS EN, UK NA)", available: false },
    NationalAnnex { id: "de", label: "Germany (DIN EN, NA)", available: false },
    NationalAnnex { id: "fr", label: "France (NF EN, AN)", available: false },
    NationalAnnex { id: "nl", label: "Netherlands (NEN-EN, NB)", available: false },
    NationalAnnex { id: "it", label: "Italy (UNI EN, NA)", available: false },
    NationalAnnex { id: "ie", label: "Ireland (I.S. EN, NA)", available: false },
];

/// The annex of an identifier (unknown identifiers are listed as unavailable).
pub fn national_annex(id: &str) -> Option<&'static NationalAnnex> {
    NATIONAL_ANNEXES.iter().find(|a| a.id == id)
}

/// How member and section axes and internal forces are named in dialogs,
/// tables and labels (the full switch of the texts is a later step; the
/// preference and the mapping are stored now).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AxisNaming {
    /// RFEM / Eurocode: y-y major and z-z minor axis; N, Vy, Vz, MT, My, Mz.
    Eurocode,
    /// SAP2000: local 2 and 3 axes; P, V2, V3, T, M2, M3.
    Sap,
}

impl AxisNaming {
    pub const ALL: [AxisNaming; 2] = [Self::Eurocode, Self::Sap];

    pub fn label(self) -> &'static str {
        match self {
            Self::Eurocode => "EN: y / z (N, Vy, Vz, MT, My, Mz)",
            Self::Sap => "SAP: 2 / 3 (P, V2, V3, T, M2, M3)",
        }
    }

    /// The name of a quantity in this naming, given its SAP2000 name
    /// (see [`AXIS_NAMES`]); names without an entry are returned unchanged.
    pub fn name(self, sap: &'static str) -> &'static str {
        match self {
            Self::Sap => sap,
            Self::Eurocode => AXIS_NAMES.iter().find(|(s, _)| *s == sap).map_or(sap, |(_, en)| en),
        }
    }
}

/// SAP2000 names and their Eurocode / RFEM equivalents. The local 3 axis of
/// SAP2000 (major-axis bending, M3 about it) is the y axis of EN 1993; the
/// local 2 axis (minor-axis bending) is z.
pub const AXIS_NAMES: [(&str, &str); 24] = [
    ("P", "N"),
    ("V2", "Vz"),
    ("V3", "Vy"),
    ("T", "MT"),
    ("M2", "Mz"),
    ("M3", "My"),
    ("I33", "Iy"),
    ("I22", "Iz"),
    ("S33", "Wel,y"),
    ("S22", "Wel,z"),
    ("Z33", "Wpl,y"),
    ("Z22", "Wpl,z"),
    ("As2", "Az"),
    ("As3", "Ay"),
    ("J", "It"),
    ("r33", "iy"),
    ("U1", "ux"),
    ("U2", "uy"),
    ("U3", "uz"),
    ("R1", "φx"),
    ("R2", "φy"),
    ("R3", "φz"),
    ("2-2", "z-z"),
    ("3-3", "y-y"),
];

/// Display units a standard starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitTemplate {
    /// kN, m, °C; section dimensions in mm, properties in cm², cm^4…,
    /// displacements in mm, rotations in mrad, stresses in MPa.
    Metric,
    /// kip, ft, °F; section dimensions, properties and displacements in
    /// in, rotations in rad, stresses in ksi.
    UsCustomary,
}

impl UnitTemplate {
    pub const ALL: [UnitTemplate; 2] = [Self::Metric, Self::UsCustomary];

    pub fn label(self) -> &'static str {
        match self {
            Self::Metric => "Metric: kN, m; sections mm, cm^4; displacements mm; MPa",
            Self::UsCustomary => "US customary: kip, ft; sections in, in^4; displacements in; ksi",
        }
    }

    /// The display units of the template (section, property, displacement
    /// and rotation units follow the base system: see [`UnitSystem`]).
    pub fn units(self) -> UnitSystem {
        match self {
            Self::Metric => UnitSystem::new(ForceUnit::KN, LengthUnit::M, TemperatureUnit::C),
            Self::UsCustomary => UnitSystem::new(ForceUnit::Kip, LengthUnit::Ft, TemperatureUnit::F),
        }
    }
}

/// Which loads make up the seismic mass (the mass source of the model).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SeismicMass {
    /// EN 1998-1 3.2.4(2)P and 4.2.4: Σ Gk,j "+" Σ ψE,i·Qk,i with
    /// ψE,i = φ·ψ2,i; ψ2 of each variable pattern from EN 1990 Table A1.1
    /// (the combination settings' values when saved, else the recommended
    /// ones). φ (EN 1998-1 Table 4.2: 1.0 for roofs and categories D–F,
    /// 0.8 / 0.5 for storeys of categories A–C) is one value for the model.
    En1998 { phi: f64 },
    /// ASCE 7-22 12.7.2: the dead load D, plus 25 % of the floor live load
    /// when `storage_live` is chosen (item 1: areas used for storage).
    /// Partitions, operating equipment and flat-roof snow (items 2–4) are
    /// applied loads the engineer puts into the dead patterns.
    Asce7 { storage_live: bool },
    /// The dead load only (regions whose rules are not implemented).
    DeadOnly,
}

impl SeismicMass {
    pub fn label(self) -> String {
        match self {
            Self::En1998 { phi } => format!("EN 1998-1: G + ψE·Q, ψE = φ·ψ2 with φ = {phi}"),
            Self::Asce7 { storage_live: false } => "ASCE 7-22 12.7.2: D".into(),
            Self::Asce7 { storage_live: true } => "ASCE 7-22 12.7.2: D + 0.25·L (storage)".into(),
            Self::DeadOnly => "Dead load only".into(),
        }
    }

    /// The pattern factors of the mass source of `model`: 1.0 for every
    /// permanent pattern (dead and superimposed dead) and, by the rule, a
    /// factor for the variable patterns that carry mass. Self weight comes
    /// in through the patterns' self-weight multipliers, so the element self
    /// mass must be off (else it would be counted twice).
    pub fn pattern_factors(self, model: &Model) -> Vec<PatternFactor> {
        let en_params = model
            .combination_settings
            .as_ref()
            .filter(|s| s.code == CombinationCode::En1990)
            .map_or_else(En1990Params::default, |s| s.en1990.params.clone());
        let mut out = Vec::new();
        for (id, p) in model.patterns.iter() {
            if p.notional.is_some() || matches!(p.kind, PatternType::Notional | PatternType::Quake | PatternType::Wind) {
                continue;
            }
            let cat = p.category();
            let factor = if cat == ActionCategory::Permanent {
                1.0
            } else {
                match self {
                    Self::En1998 { phi } => match cat {
                        ActionCategory::Imposed(_) | ActionCategory::Live | ActionCategory::RoofLive | ActionCategory::Snow(_) => {
                            phi * en_params.psi(cat).psi2
                        }
                        _ => 0.0,
                    },
                    Self::Asce7 { storage_live: true } if cat == ActionCategory::Live => 0.25,
                    Self::Asce7 { storage_live: true } if matches!(cat, ActionCategory::Imposed(c) if c != ImposedCategory::H) => 0.25,
                    _ => 0.0,
                }
            };
            if factor != 0.0 {
                out.push(PatternFactor { pattern: id, factor });
            }
        }
        out
    }

    /// Sets the mass source of `model` by this rule (keeping joint masses).
    pub fn apply(self, model: &mut Model) {
        let patterns = self.pattern_factors(model);
        let ms = &mut model.options.mass_source;
        ms.element_self_mass = false;
        ms.patterns = patterns;
    }
}

/// Type of the response spectrum functions a standard uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpectrumStandard {
    /// EN 1998-1 3.2.2 horizontal elastic or design spectrum.
    En1998,
    /// ASCE 7-22 11.4.6 design response spectrum.
    Asce7,
}

impl SpectrumStandard {
    pub fn label(self) -> &'static str {
        match self {
            Self::En1998 => "EN 1998-1 (Eurocode 8)",
            Self::Asce7 => "ASCE 7-22",
        }
    }
}

fn recommended() -> String {
    "recommended".into()
}

fn is_recommended(s: &String) -> bool {
    s == "recommended"
}

/// The standards of a project (see the module documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectStandards {
    pub region: Region,
    /// National Annex of the Eurocodes ([`NATIONAL_ANNEXES`]); "recommended"
    /// for the CEN values. Not used outside the Eurocodes.
    #[serde(default = "recommended", skip_serializing_if = "is_recommended")]
    pub annex: String,
    /// Standard of the load combinations (and the action categories offered);
    /// `None`: no code combinations are generated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combination: Option<CombinationCode>,
    /// Steel design code and edition by designation ("AISC 360-16",
    /// "EN 1993-1-1:2005"); `None`: not chosen (the design preferences decide).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steel_design: Option<String>,
    /// Concrete design code and edition ("ACI 318-19", "EN 1992-1-1:2004").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concrete_design: Option<String>,
    /// Rule of the seismic mass.
    pub seismic_mass: SeismicMass,
    /// Type of the response spectrum functions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spectrum: Option<SpectrumStandard>,
    /// Naming of axes and internal forces.
    pub axis_naming: AxisNaming,
    /// Display units the project started with.
    pub units: UnitTemplate,
}

impl ProjectStandards {
    /// The defaults of a region (US customary units for the US).
    pub fn for_region(region: Region) -> Self {
        match region {
            Region::Eurocode => Self {
                region,
                annex: recommended(),
                combination: Some(CombinationCode::En1990),
                steel_design: Some("EN 1993-1-1:2005".into()),
                concrete_design: Some("EN 1992-1-1:2004".into()),
                seismic_mass: SeismicMass::En1998 { phi: 1.0 },
                spectrum: Some(SpectrumStandard::En1998),
                axis_naming: AxisNaming::Eurocode,
                units: UnitTemplate::Metric,
            },
            Region::Us => Self {
                region,
                annex: recommended(),
                combination: Some(CombinationCode::Asce7),
                steel_design: Some("AISC 360-16".into()),
                concrete_design: Some("ACI 318-19".into()),
                seismic_mass: SeismicMass::Asce7 { storage_live: false },
                spectrum: Some(SpectrumStandard::Asce7),
                axis_naming: AxisNaming::Sap,
                units: UnitTemplate::UsCustomary,
            },
            Region::Saudi => Self { region, units: UnitTemplate::Metric, ..Self::for_region(Region::Us) },
            Region::Egypt => Self {
                region,
                annex: recommended(),
                combination: None,
                steel_design: None,
                concrete_design: None,
                seismic_mass: SeismicMass::DeadOnly,
                spectrum: None,
                axis_naming: AxisNaming::Eurocode,
                units: UnitTemplate::Metric,
            },
        }
    }

    /// The National Annex, when the region has one.
    pub fn national_annex(&self) -> Option<&'static NationalAnnex> {
        self.region.has_national_annex().then(|| national_annex(&self.annex)).flatten()
    }

    /// One line for the status bar and reports: "EN 1990 · EN 1993-1-1:2005 ·
    /// EN 1992-1-1:2004 · CEN (recommended values)".
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(c) = self.combination {
            parts.push(c.label().to_string());
        }
        parts.extend(self.steel_design.iter().cloned());
        parts.extend(self.concrete_design.iter().cloned());
        if let Some(a) = self.national_annex() {
            parts.push(a.label.to_string());
        }
        if let Some(local) = self.region.local_codes() {
            parts.insert(0, format!("{} framework ({})", self.region.label(), local.join(", ")));
        }
        if parts.is_empty() {
            parts.push(self.region.label().to_string());
        }
        parts.join(" · ")
    }
}

impl Default for ProjectStandards {
    fn default() -> Self {
        Self::for_region(Region::Eurocode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standards_round_trip_and_stay_compact() {
        for r in Region::ALL {
            let s = ProjectStandards::for_region(r);
            let text = serde_json::to_string(&s).unwrap();
            let back: ProjectStandards = serde_json::from_str(&text).unwrap();
            assert_eq!(back, s, "{text}");
            assert!(!text.contains("annex"), "the recommended annex is not written: {text}");
        }
        let mut s = ProjectStandards::for_region(Region::Eurocode);
        s.annex = "gb".into();
        let back: ProjectStandards = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.annex, "gb");
    }

    #[test]
    fn axis_names_map_sap_to_eurocode() {
        assert_eq!(AxisNaming::Eurocode.name("M3"), "My");
        assert_eq!(AxisNaming::Eurocode.name("V2"), "Vz");
        assert_eq!(AxisNaming::Eurocode.name("I33"), "Iy");
        assert_eq!(AxisNaming::Sap.name("M3"), "M3");
        assert_eq!(AxisNaming::Eurocode.name("unknown"), "unknown");
        // Every SAP name appears once.
        let mut names: Vec<&str> = AXIS_NAMES.iter().map(|p| p.0).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), AXIS_NAMES.len());
    }

    #[test]
    fn only_the_recommended_annex_is_available() {
        assert!(national_annex("recommended").unwrap().available);
        assert!(NATIONAL_ANNEXES.iter().filter(|a| a.available).count() == 1);
        assert_eq!(ProjectStandards::for_region(Region::Us).national_annex(), None);
    }

    #[test]
    fn seismic_mass_by_standard() {
        let mut m = Model::new("mass");
        let (dead, _) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
        let (sdead, _) = m.add_pattern_with_case("SDEAD", PatternType::SuperDead, 0.0);
        let (live, _) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
        let (office, _) = m.add_pattern_with_case("LIVE-E", PatternType::Live, 0.0);
        m.patterns[office].action = Some(ActionCategory::Imposed(ImposedCategory::E));
        let (roof, _) = m.add_pattern_with_case("LROOF", PatternType::RoofLive, 0.0);
        m.add_pattern_with_case("WIND", PatternType::Wind, 0.0);
        let f = |v: Vec<PatternFactor>| v.into_iter().map(|p| (p.pattern, p.factor)).collect::<Vec<_>>();
        // EN: ψ2 = 0.3 for live (category B), 0.8 for storage (E), 0 for roofs (H).
        assert_eq!(f(SeismicMass::En1998 { phi: 1.0 }.pattern_factors(&m)), vec![(dead, 1.0), (sdead, 1.0), (live, 0.3), (office, 0.8)]);
        let half = f(SeismicMass::En1998 { phi: 0.5 }.pattern_factors(&m));
        assert!((half[2].1 - 0.15).abs() < 1e-12);
        let _ = roof;
        assert_eq!(f(SeismicMass::Asce7 { storage_live: false }.pattern_factors(&m)), vec![(dead, 1.0), (sdead, 1.0)]);
        assert_eq!(
            f(SeismicMass::Asce7 { storage_live: true }.pattern_factors(&m)),
            vec![(dead, 1.0), (sdead, 1.0), (live, 0.25), (office, 0.25)]
        );
        assert_eq!(f(SeismicMass::DeadOnly.pattern_factors(&m)), vec![(dead, 1.0), (sdead, 1.0)]);
        SeismicMass::DeadOnly.apply(&mut m);
        assert!(!m.options.mass_source.element_self_mass);
        assert_eq!(m.options.mass_source.patterns.len(), 2);
    }
}
