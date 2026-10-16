//! Design settings stored with the model: the steel and concrete design codes,
//! their default parameters, per-member overwrites and the load combinations
//! each design uses.
//!
//! The model file keeps them in an optional `design` section (see
//! `keystone_io`); every field has a serde default so settings written by an
//! older or newer program still load.

use crate::concrete::aci318::{ConcreteDesignParams, ConcreteDesignSettings};
use crate::steel::en1993::Ec3Params;
use crate::steel::aisc360::params::{DesignMethod, SteelDesignParams};
use crate::common::serviceability::settings::ServiceSettings;
use keystone_core::{FrameId, Model, ResultSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Steel design code used by [`crate::check_steel_model`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DesignCode {
    /// ANSI/AISC 360-16 (the original and default code).
    #[default]
    Aisc360_16,
    /// EN 1993-1-1 (Eurocode 3) with the NDPs of [`crate::steel::en1993::Ec3Params`].
    En1993_1_1,
}

impl DesignCode {
    pub const ALL: [DesignCode; 2] = [Self::Aisc360_16, Self::En1993_1_1];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aisc360_16 => "AISC 360-16",
            Self::En1993_1_1 => "EN 1993-1-1",
        }
    }
}

/// Model-wide defaults plus per-frame overrides. `defaults` / `overrides` are
/// the AISC 360-16 parameters; `code` selects the design code and `ec3` holds
/// the EN 1993-1-1 parameters. The later fields default when absent, so
/// settings saved before they existed still load (as AISC 360-16).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SteelDesignSettings {
    pub defaults: SteelDesignParams,
    pub overrides: BTreeMap<FrameId, SteelDesignParams>,
    pub code: DesignCode,
    pub ec3: crate::steel::en1993::Ec3DesignSettings,
}

impl SteelDesignSettings {
    pub fn params_for(&self, frame: FrameId) -> &SteelDesignParams {
        self.overrides.get(&frame).unwrap_or(&self.defaults)
    }
}

/// Concrete frame design code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConcreteCode {
    #[default]
    Aci318_19,
    En1992_1_1,
}

impl ConcreteCode {
    pub const ALL: [ConcreteCode; 2] = [Self::Aci318_19, Self::En1992_1_1];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aci318_19 => "ACI 318-19",
            Self::En1992_1_1 => "EN 1992-1-1",
        }
    }
}

/// Steel design code and design basis as one choice (AISC LRFD / ASD, EN 1993-1-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteelCodeChoice {
    AiscLrfd,
    AiscAsd,
    En1993,
}

impl SteelCodeChoice {
    pub const ALL: [SteelCodeChoice; 3] = [Self::AiscLrfd, Self::AiscAsd, Self::En1993];

    pub fn label(self) -> &'static str {
        match self {
            Self::AiscLrfd => "AISC 360-16 LRFD",
            Self::AiscAsd => "AISC 360-16 ASD",
            Self::En1993 => "EN 1993-1-1",
        }
    }
}

/// Everything the design of a model needs besides the model and the results.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignSettings {
    /// Steel code, AISC 360-16 defaults / overwrites and the EN 1993-1-1 ones.
    pub steel: SteelDesignSettings,
    pub concrete_code: ConcreteCode,
    /// ACI 318-19 defaults and per-member overwrites.
    pub concrete: ConcreteDesignSettings,
    /// Result sources of the steel design; `None` chooses automatically
    /// (see [`DesignSettings::automatic_sources`]).
    pub steel_combos: Option<Vec<ResultSource>>,
    /// Result sources of the concrete design; `None` chooses automatically.
    pub concrete_combos: Option<Vec<ResultSource>>,
    /// Deflection-check and storey-drift inputs (not set until used).
    pub service: ServiceSettings,
}

impl DesignSettings {
    /// True when nothing differs from the defaults (the model file then needs no design section).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The steel code and basis currently selected.
    pub fn steel_choice(&self) -> SteelCodeChoice {
        match (self.steel.code, self.steel.defaults.method) {
            (DesignCode::En1993_1_1, _) => SteelCodeChoice::En1993,
            (DesignCode::Aisc360_16, DesignMethod::Lrfd) => SteelCodeChoice::AiscLrfd,
            (DesignCode::Aisc360_16, DesignMethod::Asd) => SteelCodeChoice::AiscAsd,
        }
    }

    /// Selects the steel code; the AISC design basis applies to the defaults
    /// and to every member overwrite.
    pub fn set_steel_choice(&mut self, choice: SteelCodeChoice) {
        let method = match choice {
            SteelCodeChoice::En1993 => {
                self.steel.code = DesignCode::En1993_1_1;
                return;
            }
            SteelCodeChoice::AiscLrfd => DesignMethod::Lrfd,
            SteelCodeChoice::AiscAsd => DesignMethod::Asd,
        };
        self.steel.code = DesignCode::Aisc360_16;
        self.steel.defaults.method = method;
        for p in self.steel.overrides.values_mut() {
            p.method = method;
        }
    }

    /// Every load combination; without combinations every linear static case.
    pub fn automatic_sources(model: &Model) -> Vec<ResultSource> {
        let combos: Vec<ResultSource> = model.combos.ids().map(ResultSource::Combo).collect();
        if !combos.is_empty() {
            return combos;
        }
        model.cases.iter().filter(|(_, c)| c.is_static()).map(|(id, _)| ResultSource::Case(id)).collect()
    }

    /// The chosen sources that still exist, or the automatic choice.
    pub fn sources(model: &Model, chosen: &Option<Vec<ResultSource>>) -> Vec<ResultSource> {
        match chosen {
            Some(list) => list.iter().copied().filter(|s| source_exists(model, *s)).collect(),
            None => Self::automatic_sources(model),
        }
    }

    pub fn steel_sources(&self, model: &Model) -> Vec<ResultSource> {
        Self::sources(model, &self.steel_combos)
    }

    pub fn concrete_sources(&self, model: &Model) -> Vec<ResultSource> {
        Self::sources(model, &self.concrete_combos)
    }

    /// AISC 360-16 parameters of a frame (its overwrite or the defaults).
    pub fn aisc_params(&self, frame: FrameId) -> &SteelDesignParams {
        self.steel.params_for(frame)
    }

    /// EN 1993-1-1 parameters of a frame.
    pub fn ec3_params(&self, frame: FrameId) -> &Ec3Params {
        self.steel.ec3.params_for(frame)
    }

    /// ACI 318-19 parameters of a frame.
    pub fn concrete_params(&self, frame: FrameId) -> &ConcreteDesignParams {
        self.concrete.params_for(frame)
    }

    /// True when the frame has an overwrite for the current steel code or for concrete.
    pub fn has_overwrite(&self, frame: FrameId) -> bool {
        let steel = match self.steel.code {
            DesignCode::Aisc360_16 => self.steel.overrides.contains_key(&frame),
            DesignCode::En1993_1_1 => self.steel.ec3.overrides.contains_key(&frame),
        };
        steel || self.concrete.overrides.contains_key(&frame)
    }

    /// Removes every overwrite of the frames (all codes).
    pub fn clear_overwrites(&mut self, frames: impl IntoIterator<Item = FrameId>) {
        for f in frames {
            self.steel.overrides.remove(&f);
            self.steel.ec3.overrides.remove(&f);
            self.concrete.overrides.remove(&f);
        }
    }

    /// Drops overwrites of deleted frames and combinations that no longer exist.
    /// Returns true when anything was removed.
    pub fn prune(&mut self, model: &Model) -> bool {
        let before = self.clone();
        self.steel.overrides.retain(|f, _| model.frames.contains(*f));
        self.steel.ec3.overrides.retain(|f, _| model.frames.contains(*f));
        self.concrete.overrides.retain(|f, _| model.frames.contains(*f));
        for list in [&mut self.steel_combos, &mut self.concrete_combos].into_iter().flatten() {
            list.retain(|s| source_exists(model, *s));
        }
        *self != before
    }
}

fn source_exists(model: &Model, s: ResultSource) -> bool {
    match s {
        ResultSource::Case(c) => model.cases.contains(c),
        ResultSource::Combo(c) => model.combos.contains(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn automatic_sources_prefer_combinations() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let s = DesignSettings::default();
        let auto = s.steel_sources(&m);
        assert_eq!(auto.len(), m.combos.len());
        assert!(auto.iter().all(|x| matches!(x, ResultSource::Combo(_))));
        let mut bare = m.clone();
        let ids: Vec<_> = bare.combos.ids().collect();
        for id in ids {
            bare.combos.remove(id);
        }
        let auto = s.steel_sources(&bare);
        assert!(!auto.is_empty() && auto.iter().all(|x| matches!(x, ResultSource::Case(_))));
    }

    #[test]
    fn code_choice_sets_method_everywhere_and_prune_drops_dead_ids() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let f = m.frames.first_id().unwrap();
        let mut s = DesignSettings::default();
        assert!(s.is_default());
        s.steel.overrides.insert(f, SteelDesignParams { k33: 2.0, ..Default::default() });
        s.set_steel_choice(SteelCodeChoice::AiscAsd);
        assert_eq!(s.steel_choice(), SteelCodeChoice::AiscAsd);
        assert_eq!(s.aisc_params(f).method, DesignMethod::Asd);
        s.set_steel_choice(SteelCodeChoice::En1993);
        assert_eq!(s.steel.code, DesignCode::En1993_1_1);
        assert!(!s.has_overwrite(f), "the overwrite is for AISC");
        s.steel_combos = Some(vec![ResultSource::Combo(keystone_core::ComboId(999))]);
        s.steel.overrides.insert(keystone_core::FrameId(9999), SteelDesignParams::default());
        assert!(s.prune(&m));
        assert_eq!(s.steel_combos, Some(vec![]));
        assert!(s.steel.overrides.contains_key(&f) && s.steel.overrides.len() == 1);
        assert!(!s.prune(&m));
    }

    #[test]
    fn json_round_trip_and_missing_fields() {
        let mut s = DesignSettings::default();
        s.concrete.overrides.insert(FrameId(3), ConcreteDesignParams { cover_top: 0.05, ..Default::default() });
        s.steel.ec3.defaults.gamma_m1 = 1.1;
        s.concrete_combos = Some(vec![ResultSource::Combo(keystone_core::ComboId(1))]);
        let text = serde_json::to_string(&s).unwrap();
        let back: DesignSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        let partial: DesignSettings = serde_json::from_str(r#"{"concrete_code":"Aci318_19"}"#).unwrap();
        assert!(partial.is_default());
    }
}
