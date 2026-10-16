//! Notional load patterns for the AISC 360-16 direct analysis method (C2.2b).
//!
//! A notional pattern is an ordinary load pattern of type
//! [`PatternType::Notional`] with a [`NotionalLoad`] definition: at analysis
//! time every joint gets a horizontal force `Ni = ratio · Yi` in X or Y, with
//! `Yi` the gravity load the base pattern puts on that joint. Applying the
//! force at every joint that carries gravity is the per-joint form of "at each
//! level": the forces of one storey add up to `ratio` times its gravity load.
//!
//! [`add_notional_patterns`] creates one pattern and one linear static case per
//! gravity pattern and direction; the ASCE 7 combination generator then adds
//! each notional case with the factor of its gravity case (see
//! [`crate::combinations::ActionCategory::Notional`] and [`notional_category`]).
//!
//! The ratio is 0.002 (C2.2b(1) with α = 1). For ASD, α = 1.6 is applied by
//! the analysis (the P-Delta axial forces are scaled, see
//! [`keystone_core::DirectAnalysis`]), so combinations at ASD level keep 0.002·Yi.
//! With the τb = 1 option of C2.3(c) the ratio is 0.003 (0.002 + 0.001).

use crate::combinations::ActionCategory;
use keystone_core::{CaseId, PatternId};
use keystone_core::{LoadCase, LoadCaseKind, LoadPattern, NotionalDirection, NotionalLoad, PatternFactor, PatternType, ResultSource};
use keystone_core::Model;

/// What [`add_notional_patterns`] creates.
#[derive(Debug, Clone, PartialEq)]
pub struct NotionalSpec {
    /// Gravity patterns the notional loads are derived from.
    pub gravity: Vec<PatternId>,
    pub directions: Vec<NotionalDirection>,
    /// Ni / Yi.
    pub ratio: f64,
}

/// Result of [`add_notional_patterns`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NotionalOutcome {
    /// Notional patterns created or updated, in the order of the spec.
    pub patterns: Vec<PatternId>,
    /// Linear static cases created for new patterns.
    pub cases: Vec<CaseId>,
    /// Existing notional patterns (same gravity pattern and direction) whose
    /// ratio was updated instead of creating a new pattern.
    pub updated: usize,
}

/// Patterns that normally carry gravity: dead, superimposed dead, live, roof
/// live and snow (never notional patterns).
pub fn default_gravity_patterns(model: &Model) -> Vec<PatternId> {
    model
        .patterns
        .iter()
        .filter(|(_, p)| {
            p.notional.is_none()
                && matches!(p.kind, PatternType::Dead | PatternType::SuperDead | PatternType::Live | PatternType::RoofLive | PatternType::Snow)
        })
        .map(|(id, _)| id)
        .collect()
}

/// The linear static case that applies `pattern` alone with factor 1.
pub fn case_of_pattern(model: &Model, pattern: PatternId) -> Option<CaseId> {
    model.cases.iter().find_map(|(id, c)| match &c.kind {
        LoadCaseKind::LinearStatic { loads, .. } if loads.len() == 1 && loads[0].pattern == pattern && loads[0].factor == 1.0 => {
            Some(id)
        }
        _ => None,
    })
}

/// Creates (or updates) one notional pattern per gravity pattern and
/// direction, each with a linear static case of the same name. The cases use
/// the P-Delta stiffness when P-Delta is defined. Gravity patterns that are
/// themselves notional are skipped.
pub fn add_notional_patterns(model: &mut Model, spec: &NotionalSpec) -> NotionalOutcome {
    add_notional_patterns_named(model, spec, "N")
}

/// [`add_notional_patterns`] with new patterns named
/// "<prefix>-<gravity pattern>-<direction>" (the EN 1993-1-1 sway
/// imperfections of [`crate::imperfection`] use "IMP").
pub fn add_notional_patterns_named(model: &mut Model, spec: &NotionalSpec, prefix: &str) -> NotionalOutcome {
    let mut out = NotionalOutcome::default();
    let use_pdelta = model.options.p_delta.is_some();
    for &gravity in &spec.gravity {
        let Some(base) = model.patterns.get(gravity) else { continue };
        if base.notional.is_some() {
            continue;
        }
        let base_name = base.name.clone();
        for &direction in &spec.directions {
            let existing = model
                .patterns
                .iter()
                .find(|(_, p)| p.notional.is_some_and(|n| n.gravity == gravity && n.direction == direction))
                .map(|(id, _)| id);
            let definition = NotionalLoad { gravity, direction, ratio: spec.ratio };
            let id = match existing {
                Some(id) => {
                    model.patterns[id].notional = Some(definition);
                    out.updated += 1;
                    id
                }
                None => {
                    let name = model.patterns.unique_name(&format!("{prefix}-{base_name}-{}", direction.label()));
                    model.patterns.insert(LoadPattern {
                        name,
                        kind: PatternType::Notional,
                        self_weight: 0.0,
                        notional: Some(definition),
                        action: None,
                    })
                }
            };
            if case_of_pattern(model, id).is_none() {
                let name = model.cases.unique_name(&model.patterns[id].name.clone());
                out.cases.push(model.cases.insert(LoadCase {
                    name,
                    kind: LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: id, factor: 1.0 }], use_pdelta },
                }));
            }
            out.patterns.push(id);
        }
    }
    out
}

/// The combination category of a case that applies one notional pattern
/// alone: linked to the case that applies its gravity pattern alone. `None`
/// for other cases, or when the gravity pattern has no case of its own.
pub fn notional_category(model: &Model, case: CaseId) -> Option<ActionCategory> {
    let LoadCaseKind::LinearStatic { loads, .. } = &model.cases.get(case)?.kind else { return None };
    let [pf] = loads.as_slice() else { return None };
    let n = model.patterns.get(pf.pattern)?.notional?;
    let gravity = case_of_pattern(model, n.gravity)?;
    Some(ActionCategory::Notional { gravity: ResultSource::Case(gravity), direction: n.direction })
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn creates_patterns_and_cases_once() {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
        let gravity = default_gravity_patterns(&m);
        assert!(!gravity.is_empty());
        let spec = NotionalSpec { gravity: gravity.clone(), directions: NotionalDirection::ALL.to_vec(), ratio: 0.002 };
        let first = add_notional_patterns(&mut m, &spec);
        assert_eq!(first.patterns.len(), 2 * gravity.len());
        assert_eq!(first.cases.len(), 2 * gravity.len());
        assert_eq!(first.updated, 0);
        let p = &m.patterns[first.patterns[0]];
        assert_eq!(p.kind, PatternType::Notional);
        assert_eq!(p.notional.unwrap().gravity, gravity[0]);
        // Running again only updates the ratio.
        let again = add_notional_patterns(&mut m, &NotionalSpec { ratio: 0.003, ..spec });
        assert_eq!(again.patterns, first.patterns);
        assert!(again.cases.is_empty());
        assert_eq!(again.updated, 2 * gravity.len());
        assert_eq!(m.patterns[first.patterns[1]].notional.unwrap().ratio, 0.003);
        // The notional case is linked to its gravity case for the combinations.
        let cat = notional_category(&m, first.cases[1]).unwrap();
        let ActionCategory::Notional { gravity: ResultSource::Case(g), direction } = cat else { panic!("{cat:?}") };
        assert_eq!(direction, NotionalDirection::Y);
        assert_eq!(case_of_pattern(&m, gravity[0]), Some(g));
        assert!(m.validate().iter().all(|i| i.severity != keystone_core::Severity::Error));
        // Deleting the gravity pattern unlinks the notional patterns.
        m.delete_pattern(gravity[0]);
        assert!(m.patterns[first.patterns[0]].notional.is_none());
    }
}
