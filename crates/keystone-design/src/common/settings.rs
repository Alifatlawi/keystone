//! Design settings stored with the model: the steel and concrete design codes
//! and their editions, the nationally determined parameters, default
//! parameters, per-member overwrites and the load combinations each design
//! uses.
//!
//! The model file keeps them in an optional `design` section (see
//! `keystone_io`); every field has a serde default so settings written by an
//! older or newer program still load. The edition of each design is optional
//! in the file: absent means the family's legacy edition
//! ([`CodeFamily::legacy_edition`]) with recommended NDPs, so files written
//! before editions were selectable load with the results they had.

use crate::common::edition::{AnnexId, CodeEdition, CodeFamily, DesignStandard};
use crate::common::envelope::DesignMode;
use crate::common::ndp::{self, NdpError, NdpSet};
use crate::common::profile::{CodeProfile, ProfileEntry};
use crate::common::registry::{self, SteelEngine};
use crate::common::serviceability::settings::ServiceSettings;
use crate::concrete::aci318::{ConcreteDesignParams, ConcreteDesignSettings};
use crate::concrete::en1992::Ec2Ndp;
use crate::steel::aisc360::params::{DesignMethod, SteelDesignParams};
use crate::steel::en1993::{Ec3Ndp, Ec3Params};
use keystone_core::{FrameId, Model, ResultSource};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// Steel design code family used by [`crate::check_steel_model`]; the
/// edition is [`SteelDesignSettings::standard`]. (The variant names are the
/// file-format names of the codes and stay as they are.)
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

    pub fn family(self) -> CodeFamily {
        match self {
            Self::Aisc360_16 => CodeFamily::Aisc360,
            Self::En1993_1_1 => CodeFamily::En1993_1_1,
        }
    }

    /// The code of a steel family.
    pub fn of_family(family: CodeFamily) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.family() == family)
    }
}

impl From<DesignCode> for CodeEdition {
    /// The legacy edition of the code.
    fn from(c: DesignCode) -> Self {
        c.family().legacy_edition()
    }
}

/// Reads an optional design standard, refusing editions this program does
/// not implement (rather than designing to a different edition).
fn registered_standard<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DesignStandard>, D::Error> {
    let s = Option::<DesignStandard>::deserialize(d)?;
    if let Some(s) = &s {
        if !registry::is_registered(s.edition) {
            return Err(serde::de::Error::custom(format!(
                "the design code edition {} is not available in this version of Keystone",
                s.edition
            )));
        }
    }
    Ok(s)
}

/// `None` for the legacy standard of the family (nothing to store).
fn stored(s: DesignStandard) -> Option<DesignStandard> {
    (s != DesignStandard::legacy(s.edition.family)).then_some(s)
}

/// Model-wide defaults plus per-frame overrides. `defaults` / `overrides` are
/// the AISC 360-16 parameters; `code` selects the design code, `standard` its
/// edition and NDP set, and `ec3` holds the EN 1993-1-1 parameters. The later
/// fields default when absent, so settings saved before they existed still
/// load (as AISC 360-16).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SteelDesignSettings {
    pub defaults: SteelDesignParams,
    pub overrides: BTreeMap<FrameId, SteelDesignParams>,
    pub code: DesignCode,
    pub ec3: crate::steel::en1993::Ec3DesignSettings,
    /// Edition (and NDP set) of `code`; `None`, or a standard of another
    /// family, means the legacy edition of `code` with recommended NDPs.
    /// Not written when it is the legacy standard.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "registered_standard")]
    pub standard: Option<DesignStandard>,
}

impl SteelDesignSettings {
    pub fn params_for(&self, frame: FrameId) -> &SteelDesignParams {
        self.overrides.get(&frame).unwrap_or(&self.defaults)
    }

    /// The standard the steel design runs to.
    pub fn standard(&self) -> DesignStandard {
        let family = self.code.family();
        match &self.standard {
            Some(s) if s.edition.family == family && registry::steel_engine(s.edition).is_some() => s.clone(),
            _ => DesignStandard::legacy(family),
        }
    }

    pub fn edition(&self) -> CodeEdition {
        self.standard().edition
    }

    /// The registered implementation of the selected edition.
    pub fn engine(&self) -> &'static SteelEngine {
        registry::steel_engine(self.edition())
            .or_else(|| registry::steel_engine(CodeEdition::AISC_360_16))
            .expect("the legacy edition of every steel code is registered")
    }

    /// What the analysis needs from the steel design code: with AISC 360
    /// (either edition) and the direct analysis method with an iterated τb,
    /// Pns = Fy·Ae of slender-element sections (C2.3,
    /// [`crate::steel::aisc360::check::direct_analysis_pns`]); nothing for
    /// other codes. Front ends pass it to `keystone_solver::analyze_with`.
    pub fn analysis_inputs(&self, model: &Model) -> keystone_solver::AnalysisInputs {
        match self.code {
            DesignCode::Aisc360_16 => keystone_solver::AnalysisInputs { pns: crate::steel::aisc360::check::direct_analysis_pns(model) },
            DesignCode::En1993_1_1 => keystone_solver::AnalysisInputs::default(),
        }
    }
}

/// Concrete frame design code family; the edition is
/// [`DesignSettings::concrete_standard`]. (The variant names are the
/// file-format names of the codes and stay as they are.)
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

    pub fn family(self) -> CodeFamily {
        match self {
            Self::Aci318_19 => CodeFamily::Aci318,
            Self::En1992_1_1 => CodeFamily::En1992_1_1,
        }
    }

    /// The code of a concrete family.
    pub fn of_family(family: CodeFamily) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.family() == family)
    }
}

impl From<ConcreteCode> for CodeEdition {
    /// The legacy edition of the code.
    fn from(c: ConcreteCode) -> Self {
        c.family().legacy_edition()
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

    /// The label without edition, for the code selector beside the edition
    /// selector ("AISC 360 LRFD").
    pub fn family_label(self) -> &'static str {
        match self {
            Self::AiscLrfd => "AISC 360 LRFD",
            Self::AiscAsd => "AISC 360 ASD",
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
    /// Combinations checked one by one (default) or by their envelope
    /// ([`crate::common::envelope`]); not written while it is the default.
    #[serde(skip_serializing_if = "DesignMode::is_enumeration")]
    pub mode: DesignMode,
    /// Deflection-check and storey-drift inputs (not set until used).
    pub service: ServiceSettings,
    /// Edition (and NDP set) of `concrete_code`; `None`, or a standard of
    /// another family, means the legacy edition with recommended NDPs. Not
    /// written when it is the legacy standard.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "registered_standard")]
    pub concrete_standard: Option<DesignStandard>,
    /// Live load reduction of the design forces (ASCE 7-22 4.7/4.8, EN
    /// 1991-1-1 6.3.1.2; [`crate::common::live_reduction`]); `None` = off,
    /// not written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_reduction: Option<keystone_loads::live_reduction::LiveReduction>,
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
    /// and to every member overwrite. A standard of another code is dropped.
    pub fn set_steel_choice(&mut self, choice: SteelCodeChoice) {
        let method = match choice {
            SteelCodeChoice::En1993 => {
                self.steel.code = DesignCode::En1993_1_1;
                self.drop_foreign_standards();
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
        self.drop_foreign_standards();
    }

    /// Selects the concrete code; a standard of another code is dropped.
    pub fn set_concrete_code(&mut self, code: ConcreteCode) {
        self.concrete_code = code;
        self.drop_foreign_standards();
    }

    fn drop_foreign_standards(&mut self) {
        if self.steel.standard.as_ref().is_some_and(|s| s.edition.family != self.steel.code.family()) {
            self.steel.standard = None;
        }
        if self.concrete_standard.as_ref().is_some_and(|s| s.edition.family != self.concrete_code.family()) {
            self.concrete_standard = None;
        }
    }

    // ---- editions and NDP sets -------------------------------------------------------------

    /// The standard the steel design runs to.
    pub fn steel_standard(&self) -> DesignStandard {
        self.steel.standard()
    }

    /// The standard the concrete design runs to.
    pub fn concrete_standard(&self) -> DesignStandard {
        let family = self.concrete_code.family();
        match &self.concrete_standard {
            Some(s) if s.edition.family == family && registry::concrete_engine(s.edition).is_some() => s.clone(),
            _ => DesignStandard::legacy(family),
        }
    }

    pub fn concrete_edition(&self) -> CodeEdition {
        self.concrete_standard().edition
    }

    /// Selects a standard (edition and NDP set) and its code family for the
    /// design of its material. The NDP values are not changed: use
    /// [`Self::apply_ndp_set`] to load the values of an NDP set. Errors when
    /// the edition is not implemented.
    pub fn set_standard(&mut self, standard: DesignStandard) -> Result<(), String> {
        if !registry::is_registered(standard.edition) {
            return Err(format!("{} is not implemented in this version of Keystone", standard.edition));
        }
        let family = standard.edition.family;
        if let Some(code) = DesignCode::of_family(family) {
            if code != self.steel.code {
                self.set_steel_choice(match code {
                    DesignCode::Aisc360_16 => SteelCodeChoice::AiscLrfd,
                    DesignCode::En1993_1_1 => SteelCodeChoice::En1993,
                });
            }
            self.steel.standard = stored(standard);
        } else if let Some(code) = ConcreteCode::of_family(family) {
            self.set_concrete_code(code);
            self.concrete_standard = stored(standard);
        }
        Ok(())
    }

    /// The standard selected for a code family (its legacy standard when the
    /// family is not the selected steel or concrete code).
    pub fn standard_of(&self, family: CodeFamily) -> DesignStandard {
        [self.steel_standard(), self.concrete_standard()]
            .into_iter()
            .find(|s| s.edition.family == family)
            .unwrap_or_else(|| DesignStandard::legacy(family))
    }

    /// The NDP set named by the selected standard of a Eurocode family.
    pub fn ndp_set(&self, family: CodeFamily) -> Option<&'static NdpSet> {
        let s = self.standard_of(family);
        ndp::find(s.edition, s.ndp.as_ref()?)
    }

    /// Loads the values of an NDP set of a Eurocode family into the settings
    /// (EN 1993-1-1: the defaults and every member overwrite; EN 1992-1-1: the
    /// model-wide NDPs) and records the set in the family's standard. Other
    /// parameters are kept.
    pub fn apply_ndp_set(&mut self, family: CodeFamily, annex: &AnnexId) -> Result<(), NdpError> {
        let edition = self.standard_of(family).edition;
        match family {
            CodeFamily::En1993_1_1 => {
                let v: Ec3Ndp = ndp::load(edition, annex)?;
                v.apply_to(&mut self.steel.ec3.defaults);
                for p in self.steel.ec3.overrides.values_mut() {
                    v.apply_to(p);
                }
            }
            CodeFamily::En1992_1_1 => self.concrete.ec2 = ndp::load(edition, annex)?,
            _ => return Err(NdpError::Unknown(format!("{} has no nationally determined parameters", family.designation()))),
        }
        let standard = DesignStandard { edition, ndp: Some(annex.clone()) };
        if family == self.steel.code.family() {
            self.steel.standard = stored(standard);
        } else if family == self.concrete_code.family() {
            self.concrete_standard = stored(standard);
        }
        Ok(())
    }

    /// The NDPs of a Eurocode family whose project values differ from the
    /// selected NDP set (EN 1993-1-1: in the defaults or any member
    /// overwrite). Empty when the values are the set's or the set is unknown.
    pub fn ndp_changes(&self, family: CodeFamily) -> Vec<String> {
        let Some(set) = self.ndp_set(family) else { return Vec::new() };
        match family {
            CodeFamily::En1993_1_1 => {
                let Ok(v) = set.typed::<Ec3Ndp>() else { return Vec::new() };
                let mut out = Vec::new();
                for p in std::iter::once(&self.steel.ec3.defaults).chain(self.steel.ec3.overrides.values()) {
                    for k in ndp::differences(&Ec3Ndp::of(p), &v) {
                        if !out.contains(&k) {
                            out.push(k);
                        }
                    }
                }
                out
            }
            CodeFamily::En1992_1_1 => set.typed::<Ec2Ndp>().map(|v| ndp::differences(&self.concrete.ec2, &v)).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Label of a standard as run, with project changes to its NDP set
    /// noted: "EN 1993-1-1:2005 + NDPs: recommended (modified)".
    fn standard_label(&self, s: &DesignStandard) -> String {
        let mut label = s.label();
        if s.ndp.is_some() && !self.ndp_changes(s.edition.family).is_empty() {
            label.push_str(" (modified)");
        }
        label
    }

    /// The steel standard as stamped on check sheets and result tables:
    /// "AISC 360-16 LRFD", "EN 1993-1-1:2005 + NDPs: recommended".
    pub fn steel_label(&self) -> String {
        let s = self.steel_standard();
        match self.steel.code {
            DesignCode::Aisc360_16 => format!("{} {}", s.edition, self.steel.defaults.method.label()),
            DesignCode::En1993_1_1 => self.standard_label(&s),
        }
    }

    /// The concrete standard as stamped on check sheets and result tables:
    /// "ACI 318-19", "EN 1992-1-1:2004 + NDPs: recommended".
    pub fn concrete_label(&self) -> String {
        self.standard_label(&self.concrete_standard())
    }

    /// The selected codes and editions of the project (for reports), with
    /// the superseded-edition warnings ([`CodeProfile::warnings`]).
    pub fn code_profile(&self) -> CodeProfile {
        CodeProfile {
            entries: vec![
                ProfileEntry { design: "Steel design", standard: self.steel_standard(), label: self.steel_label() },
                ProfileEntry { design: "Concrete design", standard: self.concrete_standard(), label: self.concrete_label() },
            ],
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
        if let Some(l) = &mut self.live_reduction {
            l.prune(model);
        }
        *self != before
    }
}

impl DesignSettings {
    /// The design settings of a new model of the project `standards`
    /// ([`keystone_core::ProjectStandards`]): see [`Self::apply_standards`].
    pub fn for_standards(standards: &keystone_core::ProjectStandards) -> (Self, Vec<String>) {
        let mut s = Self::default();
        let problems = s.apply_standards(standards);
        (s, problems)
    }

    /// Selects the steel and concrete codes and editions the standards name,
    /// with the NDP set of their National Annex for a Eurocode (its values
    /// loaded into the settings). An edition that is not implemented, or an
    /// annex whose values are not available, is not applied (the
    /// recommended NDPs are used instead of an unavailable annex); each case
    /// is returned as a message. Codes the standards leave open, and codes
    /// whose selected standard is already the one named, are kept with
    /// their values.
    pub fn apply_standards(&mut self, standards: &keystone_core::ProjectStandards) -> Vec<String> {
        let mut problems = Vec::new();
        for designation in [&standards.steel_design, &standards.concrete_design].into_iter().flatten() {
            let edition: CodeEdition = match designation.parse() {
                Ok(e) => e,
                Err(e) => {
                    problems.push(e);
                    continue;
                }
            };
            let family = edition.family;
            let annex = family.has_ndps().then(|| {
                let wanted = AnnexId(standards.annex.clone());
                if ndp::find(edition, &wanted).is_some() {
                    wanted
                } else {
                    problems.push(format!(
                        "{edition}: the NDPs of the National Annex \"{wanted}\" are not available; the recommended values are used"
                    ));
                    AnnexId::recommended()
                }
            });
            // Already the selected standard: keep the project's values (NDPs edited in the preferences).
            let selected = family == self.steel.code.family() || family == self.concrete_code.family();
            if selected && self.standard_of(family) == (DesignStandard { edition, ndp: annex.clone() }) {
                continue;
            }
            if let Err(e) = self.set_standard(DesignStandard { edition, ndp: annex.clone() }) {
                problems.push(e);
                continue;
            }
            if let Some(annex) = annex {
                if let Err(e) = self.apply_ndp_set(family, &annex) {
                    problems.push(format!("{edition}: {e}"));
                }
            }
        }
        problems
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
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        // The fixed combinations of the templates before T-E (see legacy_test_combinations).
        templates::legacy_test_combinations(&mut m);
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

    #[test]
    fn settings_follow_the_project_standards() {
        use keystone_core::{ProjectStandards, Region};
        let (us, problems) = DesignSettings::for_standards(&ProjectStandards::for_region(Region::Us));
        assert!(problems.is_empty(), "{problems:?}");
        assert!(us.is_default(), "US standards are the defaults (AISC 360-16 LRFD, ACI 318-19)");
        let (en, problems) = DesignSettings::for_standards(&ProjectStandards::for_region(Region::Eurocode));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(en.steel.code, DesignCode::En1993_1_1);
        assert_eq!(en.concrete_code, ConcreteCode::En1992_1_1);
        assert_eq!(en.steel_standard().ndp, Some(AnnexId::recommended()));
        assert_eq!(en.concrete_edition(), CodeEdition::EN_1992_1_1_2004);
        // AISC 360-22 when chosen.
        let mut s = ProjectStandards::for_region(Region::Us);
        s.steel_design = Some("AISC 360-22".into());
        let (us22, problems) = DesignSettings::for_standards(&s);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(us22.steel.edition(), CodeEdition::AISC_360_22);
        // An unavailable annex falls back to the recommended values, with a message.
        let mut gb = ProjectStandards::for_region(Region::Eurocode);
        gb.annex = "gb".into();
        let (gbs, problems) = DesignSettings::for_standards(&gb);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(gbs.steel_standard().ndp, Some(AnnexId::recommended()));
        // Applying the same standards again keeps NDPs edited in the preferences.
        let mut edited = en.clone();
        edited.steel.ec3.defaults.gamma_m1 = 1.1;
        assert!(edited.apply_standards(&ProjectStandards::for_region(Region::Eurocode)).is_empty());
        assert_eq!(edited.steel.ec3.defaults.gamma_m1, 1.1);
        // Egypt (framework only) names no codes: the defaults stay.
        let (eg, problems) = DesignSettings::for_standards(&ProjectStandards::for_region(Region::Egypt));
        assert!(problems.is_empty() && eg.is_default());
        // Unknown or unimplemented editions are reported, not applied.
        let mut bad = ProjectStandards::for_region(Region::Us);
        bad.steel_design = Some("AISC 360-99".into());
        bad.concrete_design = Some("ACI 318-25".into());
        let (b, problems) = DesignSettings::for_standards(&bad);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(b.is_default());
    }
}
