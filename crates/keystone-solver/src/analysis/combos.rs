//! Load combinations: linear add, envelope, absolute add and SRSS (nestable).

use crate::error::AnalysisError;
use crate::results::{CaseResult, ComboResult, StaticResult};
use keystone_core::{CaseId, ComboId, ComboType, Model, ResultSource};
use std::collections::{BTreeMap, BTreeSet};

/// Evaluates every combination of `model` from the case results (nested
/// combinations once each). Also used on reduced copies of the case results
/// (live load reduction in design).
pub fn evaluate_combinations(
    model: &Model,
    cases: &BTreeMap<CaseId, CaseResult>,
) -> Result<BTreeMap<ComboId, ComboResult>, AnalysisError> {
    let Some(template) = cases.values().find_map(|c| match c {
        CaseResult::Static(s) => Some(s),
        CaseResult::Spectrum(s) => Some(&s.max),
        CaseResult::TimeHistory(t) => Some(&t.max),
        CaseResult::Modal(_) => None,
    }) else {
        return Ok(BTreeMap::new());
    };
    let mut ctx = Context { model, cases, template, done: BTreeMap::new(), visiting: BTreeSet::new() };
    for id in model.combos.ids() {
        ctx.evaluate(id)?;
    }
    Ok(ctx
        .done
        .into_iter()
        .map(|(id, (max, min))| {
            (id, ComboResult { max: template.with_values(&max), min: template.with_values(&min) })
        })
        .collect())
}

type Envelope = (Vec<f64>, Vec<f64>);

struct Context<'a> {
    model: &'a Model,
    cases: &'a BTreeMap<CaseId, CaseResult>,
    template: &'a StaticResult,
    done: BTreeMap<ComboId, Envelope>,
    visiting: BTreeSet<ComboId>,
}

impl Context<'_> {
    fn evaluate(&mut self, id: ComboId) -> Result<Envelope, AnalysisError> {
        if let Some(e) = self.done.get(&id) {
            return Ok(e.clone());
        }
        let combo = &self.model.combos[id];
        if !self.visiting.insert(id) {
            return Err(AnalysisError::Combination(format!("combination '{}' refers to itself, directly or through other combinations", combo.name)));
        }
        let n = self.template.flatten().len();
        let (mut max, mut min) = match combo.kind {
            ComboType::Envelope => (vec![f64::NEG_INFINITY; n], vec![f64::INFINITY; n]),
            _ => (vec![0.0; n], vec![0.0; n]),
        };
        for item in &combo.items {
            let (imax, imin) = match item.source {
                ResultSource::Case(cid) => match self.cases.get(&cid) {
                    Some(CaseResult::Static(s)) => {
                        let v = s.flatten();
                        (v.clone(), v)
                    }
                    Some(CaseResult::Spectrum(s)) => (s.max.flatten(), s.min.flatten()),
                    Some(CaseResult::TimeHistory(t)) => (t.max.flatten(), t.min.flatten()),
                    _ => {
                        return Err(AnalysisError::Combination(format!(
                            "combination '{}' includes a modal case; modal results (mode shapes) cannot be combined: use the response spectrum or time history case built on it",
                            combo.name
                        )));
                    }
                },
                ResultSource::Combo(cid) => self.evaluate(cid)?,
            };
            let f = item.factor;
            for k in 0..n {
                let (hi, lo) = if f >= 0.0 { (f * imax[k], f * imin[k]) } else { (f * imin[k], f * imax[k]) };
                match combo.kind {
                    ComboType::LinearAdd => {
                        max[k] += hi;
                        min[k] += lo;
                    }
                    ComboType::Envelope => {
                        max[k] = max[k].max(hi);
                        min[k] = min[k].min(lo);
                    }
                    ComboType::AbsAdd => {
                        let a = hi.abs().max(lo.abs());
                        max[k] += a;
                        min[k] -= a;
                    }
                    ComboType::Srss => {
                        let a = hi.abs().max(lo.abs());
                        max[k] += a * a;
                    }
                }
            }
        }
        match combo.kind {
            ComboType::Srss => {
                for k in 0..n {
                    max[k] = max[k].sqrt();
                    min[k] = -max[k];
                }
            }
            ComboType::Envelope if combo.items.is_empty() => {
                max.fill(0.0);
                min.fill(0.0);
            }
            _ => {}
        }
        self.visiting.remove(&id);
        self.done.insert(id, (max.clone(), min.clone()));
        Ok((max, min))
    }
}
