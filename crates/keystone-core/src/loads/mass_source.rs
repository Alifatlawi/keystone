//! Mass source presets per standard: which load patterns become mass for
//! modal analysis, and with which factor, by EN 1998-1 or ASCE 7-22.
//!
//! A preset stored on the mass source ([`crate::MassSource::preset`]) is
//! resolved at analysis time from the pattern action categories
//! ([`crate::LoadPattern::category`]) and the EN 1990 ψ2 factors of the
//! combination settings (or the recommended values), so changing a pattern's
//! category or a ψ factor changes the mass too. Without a preset the pattern
//! factors are taken as entered (the behaviour before presets existed).
//!
//! * **EN 1998-1** 3.2.4(2)P: the inertial effects of the design seismic
//!   action are evaluated from the masses of Σ Gk,j + Σ ψE,i·Qk,i, with
//!   ψE,i = φ·ψ2,i (4.2.4(2)P). φ is taken from Table 4.2 (recommended
//!   values): 1.0 for the roof, 0.8 for storeys with correlated occupancies
//!   and 0.5 for independently occupied storeys for imposed load categories
//!   A–C; 1.0 for categories D–F and archives. Patterns apply to the whole
//!   model, so one φ is chosen for categories A–C; a building with roof and
//!   other storeys in one imposed pattern takes the storey value (enter
//!   separate patterns for a per-storey φ). Snow takes φ = 1 (ψ2 = 0 below
//!   1000 m). Roof imposed load (category H) has ψ2 = 0.
//! * **ASCE 7-22** 12.7.2: the effective seismic weight W is the dead load
//!   plus (1) at least 25 % of the floor live load in areas used for storage
//!   (patterns of category "Imposed E storage"), (2) the partition weight
//!   where partitions are provided for (the chosen pattern, at least
//!   0.48 kN/m² of floor area), (3) the operating weight of permanent
//!   equipment (model it as dead load) and (4) 20 % of the uniform design
//!   snow load where the flat roof snow load exceeds 1.44 kN/m² (option).
//!   Other floor live load and roof live load are not part of W.

use crate::ids::PatternId;
use crate::loads::combination_settings::En1990Params;
use crate::loads::{ActionCategory, ImposedCategory, PatternFactor};
use crate::model::Model;
use serde::{Deserialize, Serialize};

/// Storey occupancy for φ of EN 1998-1 Table 4.2 (imposed categories A–C).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum En1998Occupancy {
    /// φ = 1.0 (roof).
    Roof,
    /// φ = 0.8: storeys with correlated occupancies.
    #[default]
    Correlated,
    /// φ = 0.5: independently occupied storeys.
    Independent,
}

impl En1998Occupancy {
    pub const ALL: [En1998Occupancy; 3] = [Self::Roof, Self::Correlated, Self::Independent];

    pub fn phi(self) -> f64 {
        match self {
            Self::Roof => 1.0,
            Self::Correlated => 0.8,
            Self::Independent => 0.5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Roof => "Roof (φ = 1.0)",
            Self::Correlated => "Storeys with correlated occupancies (φ = 0.8)",
            Self::Independent => "Independently occupied storeys (φ = 0.5)",
        }
    }
}

/// A per-standard rule that sets the mass factors of the load patterns.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum MassPreset {
    /// EN 1998-1 3.2.4: G + Σ ψE,i·Qk,i with ψE,i = φ·ψ2,i.
    En1998 { occupancy: En1998Occupancy },
    /// ASCE 7-22 12.7.2: D + 25 % storage live + partitions (+ 20 % snow).
    Asce7 {
        /// 25 % of the floor live load in storage areas (patterns of category E).
        storage_live: bool,
        /// The pattern that holds the partition load, taken at 100 %.
        partitions: Option<PatternId>,
        /// 20 % of the snow load (flat roof snow load above 1.44 kN/m²).
        roof_snow: bool,
    },
}

impl MassPreset {
    pub fn en1998() -> Self {
        Self::En1998 { occupancy: En1998Occupancy::default() }
    }

    pub fn asce7() -> Self {
        Self::Asce7 { storage_live: true, partitions: None, roof_snow: false }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::En1998 { .. } => "EN 1998-1 (G + ψE·Q)",
            Self::Asce7 { .. } => "ASCE 7-22 (effective seismic weight)",
        }
    }

    /// One row per load pattern: its factor and the rule that gave it.
    pub fn rows(&self, model: &Model) -> Vec<MassRow> {
        let default_params = En1990Params::default();
        let params = model.combination_settings.as_ref().map_or(&default_params, |c| &c.en1990.params);
        model
            .patterns
            .iter()
            .map(|(id, p)| {
                let cat = p.category();
                let (factor, rule, reference) = if p.notional.is_some() {
                    (0.0, "notional load (lateral), not a weight".to_string(), "")
                } else {
                    match *self {
                        Self::En1998 { occupancy } => en1998_rule(cat, occupancy, params),
                        Self::Asce7 { storage_live, partitions, roof_snow } => {
                            if partitions == Some(id) {
                                (1.0, "partitions, 100 % (at least 0.48 kN/m² of floor area)".into(), "12.7.2(2)")
                            } else {
                                asce7_rule(cat, storage_live, roof_snow)
                            }
                        }
                    }
                };
                MassRow { pattern: id, category: cat, factor, rule, reference }
            })
            .collect()
    }

    /// The patterns with a non-zero factor, in pattern order.
    pub fn pattern_factors(&self, model: &Model) -> Vec<PatternFactor> {
        self.rows(model).into_iter().filter(|r| r.factor != 0.0).map(|r| PatternFactor { pattern: r.pattern, factor: r.factor }).collect()
    }
}

/// A load pattern's mass factor under a preset.
#[derive(Debug, Clone, PartialEq)]
pub struct MassRow {
    pub pattern: PatternId,
    pub category: ActionCategory,
    pub factor: f64,
    /// How the factor follows from the standard ("ψE = φ·ψ2 = 0.8 × 0.3").
    pub rule: String,
    /// Clause of the standard.
    pub reference: &'static str,
}

fn fmt(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn en1998_rule(cat: ActionCategory, occupancy: En1998Occupancy, params: &En1990Params) -> (f64, String, &'static str) {
    let imposed = |c: ImposedCategory| -> (f64, String, &'static str) {
        let psi2 = params.imposed[c.index()].psi2;
        let (phi, why) = match c {
            ImposedCategory::A | ImposedCategory::B | ImposedCategory::C => (occupancy.phi(), "categories A–C"),
            ImposedCategory::D | ImposedCategory::E | ImposedCategory::F => (1.0, "categories D–F"),
            ImposedCategory::G | ImposedCategory::H => (1.0, "φ = 1"),
        };
        let f = phi * psi2;
        (f, format!("ψE = φ·ψ2 = {} × {} = {} (category {}, {why})", fmt(phi), fmt(psi2), fmt(f), c.letter()), "3.2.4, 4.2.4")
    };
    match cat {
        ActionCategory::Permanent => (1.0, "permanent G, 100 %".into(), "3.2.4(2)P"),
        ActionCategory::Prestress => (0.0, "prestress is not a weight".into(), ""),
        ActionCategory::Imposed(c) => imposed(c),
        ActionCategory::Live => imposed(ImposedCategory::B),
        ActionCategory::RoofLive => imposed(ImposedCategory::H),
        ActionCategory::Snow(_) => {
            let psi2 = params.psi(cat).psi2;
            (psi2, format!("ψE = ψ2 = {} (snow, φ = 1)", fmt(psi2)), "3.2.4, 4.2.4")
        }
        _ => (0.0, "not a gravity action".into(), ""),
    }
}

fn asce7_rule(cat: ActionCategory, storage_live: bool, roof_snow: bool) -> (f64, String, &'static str) {
    match cat {
        ActionCategory::Permanent => (1.0, "dead load D, 100 %".into(), "12.7.2"),
        ActionCategory::Prestress => (0.0, "prestress is not a weight".into(), ""),
        ActionCategory::Imposed(ImposedCategory::E) if storage_live => (0.25, "storage live load, 25 %".into(), "12.7.2(1)"),
        ActionCategory::Imposed(ImposedCategory::E) => (0.0, "storage live load (option off)".into(), "12.7.2(1)"),
        ActionCategory::Snow(_) if roof_snow => (0.2, "snow, 20 % (flat roof snow load > 1.44 kN/m²)".into(), "12.7.2(4)"),
        ActionCategory::Snow(_) => (0.0, "snow (flat roof snow load ≤ 1.44 kN/m²)".into(), "12.7.2(4)"),
        ActionCategory::Live | ActionCategory::Imposed(_) | ActionCategory::RoofLive => {
            (0.0, "live load other than storage is not seismic weight".into(), "12.7.2")
        }
        _ => (0.0, "not a gravity action".into(), ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LoadPattern, PatternType};

    /// EN 1998-1: a dead pattern at 1.0, an office pattern (category B,
    /// ψ2 = 0.3) at φ·ψ2 = 0.8·0.3 = 0.24 (correlated storeys) or 0.15
    /// (independent), storage (E, ψ2 = 0.8) at 0.8, roof imposed (H) and
    /// wind left out.
    #[test]
    fn en1998_factors() {
        let mut m = Model::default();
        let g = m.patterns.insert(LoadPattern::new("G", PatternType::Dead, 1.0));
        let mut b = LoadPattern::new("Q office", PatternType::Live, 0.0);
        b.action = Some(ActionCategory::Imposed(ImposedCategory::B));
        let b = m.patterns.insert(b);
        let mut e = LoadPattern::new("Q storage", PatternType::Live, 0.0);
        e.action = Some(ActionCategory::Imposed(ImposedCategory::E));
        let e = m.patterns.insert(e);
        m.patterns.insert(LoadPattern::new("Q roof", PatternType::RoofLive, 0.0));
        m.patterns.insert(LoadPattern::new("W", PatternType::Wind, 0.0));
        let f = MassPreset::En1998 { occupancy: En1998Occupancy::Correlated }.pattern_factors(&m);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert_eq!(f.len(), 3);
        assert_eq!((f[0].pattern, f[0].factor), (g, 1.0));
        assert!(f[1].pattern == b && near(f[1].factor, 0.24));
        assert!(f[2].pattern == e && near(f[2].factor, 0.8));
        let f = MassPreset::En1998 { occupancy: En1998Occupancy::Independent }.pattern_factors(&m);
        assert!(near(f[1].factor, 0.15));
        // ψ2 edited in the combination settings is used.
        let mut cs = crate::loads::combination_settings::CombinationSettings::new(Default::default());
        cs.en1990.params.imposed[ImposedCategory::B.index()].psi2 = 0.5;
        m.combination_settings = Some(cs);
        let f = MassPreset::En1998 { occupancy: En1998Occupancy::Roof }.pattern_factors(&m);
        assert!(near(f[1].factor, 0.5));
    }

    #[test]
    fn asce7_factors() {
        let mut m = Model::default();
        m.patterns.insert(LoadPattern::new("D", PatternType::Dead, 1.0));
        m.patterns.insert(LoadPattern::new("L", PatternType::Live, 0.0));
        let mut st = LoadPattern::new("L storage", PatternType::Live, 0.0);
        st.action = Some(ActionCategory::Imposed(ImposedCategory::E));
        m.patterns.insert(st);
        let part = m.patterns.insert(LoadPattern::new("PART", PatternType::Live, 0.0));
        m.patterns.insert(LoadPattern::new("S", PatternType::Snow, 0.0));
        let f = MassPreset::Asce7 { storage_live: true, partitions: Some(part), roof_snow: true }.pattern_factors(&m);
        let factors: Vec<f64> = f.iter().map(|x| x.factor).collect();
        assert_eq!(factors, vec![1.0, 0.25, 1.0, 0.2]);
        let f = MassPreset::Asce7 { storage_live: false, partitions: None, roof_snow: false }.pattern_factors(&m);
        assert_eq!(f.len(), 1);
    }
}
