//! Serviceability inputs saved with the model: the deflection-check and
//! storey-drift settings, their default case choices and the functions that
//! run both checks from the saved inputs (used by the app and the command line).

use crate::common::serviceability::{
    DeflectionKind, DeflectionParams, DeflectionSource, DriftCheck, DriftCriterion, DriftParams,
    MemberDeflection, check_deflections, check_storey_drift,
};
use keystone_core::{
    CaseId, ComboType, LoadCaseKind, Model, PatternId, PatternType, ResultSource, distance,
};
use keystone_solver::AnalysisResults;
use serde::{Deserialize, Serialize};

/// Inputs of the member deflection check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeflectionInputs {
    pub live_divisor: f64,
    pub total_divisor: f64,
    pub cantilever_factor: f64,
    pub detect_cantilevers: bool,
    /// Horizontal frames only (beams).
    pub beams_only: bool,
    /// Load kind per result source (`None`: not checked).
    pub sources: Vec<(ResultSource, Option<DeflectionKind>)>,
}

impl Default for DeflectionInputs {
    fn default() -> Self {
        let p = DeflectionParams::default();
        Self {
            live_divisor: p.live_divisor,
            total_divisor: p.total_divisor,
            cantilever_factor: p.cantilever_factor,
            detect_cantilevers: p.detect_cantilevers,
            beams_only: true,
            sources: Vec::new(),
        }
    }
}

impl DeflectionInputs {
    /// Defaults with the sources chosen from the model.
    pub fn for_model(model: &Model) -> Self {
        Self {
            sources: default_deflection_sources(model),
            ..Self::default()
        }
    }

    pub fn params(&self) -> DeflectionParams {
        DeflectionParams {
            live_divisor: self.live_divisor,
            total_divisor: self.total_divisor,
            cantilever_factor: self.cantilever_factor,
            detect_cantilevers: self.detect_cantilevers,
            ..DeflectionParams::default()
        }
    }

    /// True when every source still exists in the model.
    pub fn sources_exist(&self, model: &Model) -> bool {
        self.sources.iter().all(|(s, _)| source_exists(model, *s))
    }
}

/// Inputs of the storey drift check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DriftInputs {
    pub seismic: bool,
    pub wind_divisor: f64,
    pub cd: f64,
    pub ie: f64,
    pub allowable: f64,
    /// Result sources and whether each is checked.
    pub sources: Vec<(ResultSource, bool)>,
}

impl Default for DriftInputs {
    fn default() -> Self {
        Self {
            seismic: false,
            wind_divisor: 400.0,
            cd: 5.5,
            ie: 1.0,
            allowable: 0.020,
            sources: Vec::new(),
        }
    }
}

impl DriftInputs {
    pub fn for_model(model: &Model) -> Self {
        let (sources, seismic) = default_drift_sources(model);
        Self {
            sources,
            seismic,
            ..Self::default()
        }
    }

    pub fn params(&self) -> DriftParams {
        if self.seismic {
            DriftParams::seismic(self.cd, self.ie, self.allowable)
        } else {
            DriftParams {
                criterion: DriftCriterion::Wind {
                    limit_divisor: self.wind_divisor,
                },
                ..DriftParams::wind()
            }
        }
    }

    pub fn sources_exist(&self, model: &Model) -> bool {
        self.sources.iter().all(|(s, _)| source_exists(model, *s))
    }

    pub fn selected(&self) -> Vec<ResultSource> {
        self.sources.iter().filter(|s| s.1).map(|s| s.0).collect()
    }
}

/// Serviceability inputs of a model; `None` means "never set, use the model's defaults".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServiceSettings {
    pub deflection: Option<DeflectionInputs>,
    pub drift: Option<DriftInputs>,
}

impl ServiceSettings {
    /// Saved deflection inputs, or the defaults of the model.
    pub fn deflection_or_default(&self, model: &Model) -> DeflectionInputs {
        match &self.deflection {
            Some(d) if d.sources_exist(model) => d.clone(),
            _ => DeflectionInputs::for_model(model),
        }
    }

    /// Saved drift inputs, or the defaults of the model.
    pub fn drift_or_default(&self, model: &Model) -> DriftInputs {
        match &self.drift {
            Some(d) if d.sources_exist(model) => d.clone(),
            _ => DriftInputs::for_model(model),
        }
    }
}

fn source_exists(model: &Model, s: ResultSource) -> bool {
    match s {
        ResultSource::Case(c) => model.cases.contains(c),
        ResultSource::Combo(c) => model.combos.contains(c),
    }
}

fn pattern_kind(model: &Model, case: CaseId) -> Option<DeflectionKind> {
    let c = model.cases.get(case)?;
    let LoadCaseKind::LinearStatic { loads, .. } = &c.kind else {
        return None;
    };
    let live = |p: PatternId| {
        model
            .patterns
            .get(p)
            .is_some_and(|p| matches!(p.kind, PatternType::Live | PatternType::RoofLive))
    };
    (!loads.is_empty() && loads.iter().all(|l| live(l.pattern))).then_some(DeflectionKind::Live)
}

/// Default deflection sources: live-only static cases as live load,
/// unfactored (all factors 1) linear combinations as total load.
pub fn default_deflection_sources(model: &Model) -> Vec<(ResultSource, Option<DeflectionKind>)> {
    let mut out: Vec<(ResultSource, Option<DeflectionKind>)> = model
        .cases
        .iter()
        .filter(|(_, c)| c.is_static())
        .map(|(id, _)| (ResultSource::Case(id), pattern_kind(model, id)))
        .collect();
    for (id, c) in model.combos.iter() {
        let service = c.kind == ComboType::LinearAdd
            && !c.items.is_empty()
            && c.items.iter().all(|i| (i.factor - 1.0).abs() < 1e-9);
        out.push((
            ResultSource::Combo(id),
            service.then_some(DeflectionKind::Total),
        ));
    }
    out
}

/// Default drift sources: response spectrum cases, else lateral static cases,
/// else every combination. The flag is true when response spectrum cases exist.
pub fn default_drift_sources(model: &Model) -> (Vec<(ResultSource, bool)>, bool) {
    let rs: Vec<CaseId> = model
        .cases
        .iter()
        .filter(|(_, c)| matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. }))
        .map(|(id, _)| id)
        .collect();
    let lateral = |id: CaseId| {
        matches!(&model.cases[id].kind, LoadCaseKind::LinearStatic { loads, .. }
            if loads.iter().any(|l| model.patterns.get(l.pattern).is_some_and(|p| matches!(p.kind, PatternType::Wind | PatternType::Quake))))
    };
    let mut out = Vec::new();
    for (id, _) in model.cases.iter().filter(|(_, c)| c.is_combinable()) {
        out.push((
            ResultSource::Case(id),
            if rs.is_empty() {
                lateral(id)
            } else {
                rs.contains(&id)
            },
        ));
    }
    let none = !out.iter().any(|s| s.1);
    for id in model.combos.ids() {
        out.push((ResultSource::Combo(id), none));
    }
    (out, !rs.is_empty())
}

/// Runs the deflection check; `Err` explains why nothing was checked.
pub fn run_deflection_check(
    model: &Model,
    results: &AnalysisResults,
    inputs: &DeflectionInputs,
) -> Result<Vec<MemberDeflection>, String> {
    let sources: Vec<DeflectionSource> = inputs
        .sources
        .iter()
        .filter_map(|&(source, k)| Some(DeflectionSource { source, kind: k? }))
        .collect();
    if sources.is_empty() {
        return Err("give at least one case or combination a load kind".into());
    }
    let frames: Vec<_> = model
        .frames
        .ids()
        .filter(|&f| {
            if !inputs.beams_only {
                return true;
            }
            let (a, b) = model.frame_endpoints(f);
            let l = distance(a, b);
            l > 0.0 && (b[2] - a[2]).abs() / l <= 0.174
        })
        .collect();
    Ok(check_deflections(
        model,
        results,
        &sources,
        &inputs.params(),
        Some(&frames),
    ))
}

/// Runs the storey drift check; `Err` explains why nothing was checked.
pub fn run_drift_check(
    model: &Model,
    results: &AnalysisResults,
    inputs: &DriftInputs,
) -> Result<DriftCheck, String> {
    let sources = inputs.selected();
    if sources.is_empty() {
        return Err("select at least one case or combination".into());
    }
    Ok(check_storey_drift(
        model,
        results,
        &sources,
        &inputs.params(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DesignSettings;
    use keystone_core::templates;

    #[test]
    fn inputs_round_trip_and_old_files_load() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let mut s = DesignSettings::default();
        assert!(s.is_default());
        s.service.deflection = Some(DeflectionInputs {
            live_divisor: 480.0,
            ..DeflectionInputs::for_model(&m)
        });
        s.service.drift = Some(DriftInputs {
            seismic: true,
            ..DriftInputs::for_model(&m)
        });
        assert!(!s.is_default());
        let text = serde_json::to_string(&s).unwrap();
        let back: DesignSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        let old: DesignSettings = serde_json::from_str(r#"{"concrete_code":"Aci318_19"}"#).unwrap();
        assert!(old.service.deflection.is_none() && old.service.drift.is_none());
        let partial: ServiceSettings =
            serde_json::from_str(r#"{"drift":{"seismic":true}}"#).unwrap();
        assert_eq!(partial.drift.unwrap().cd, 5.5);
    }
}
