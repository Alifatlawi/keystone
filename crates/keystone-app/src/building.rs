//! Building tools in the desktop app: the section cut and storey results of
//! the current analysis, computed on demand and kept until the model or the
//! results change (storey results need one more factorisation for the
//! centres of rigidity, so they are not recomputed every frame), and the
//! Σ loads = Σ reactions check of each case and combination.

use keystone_core::{Model, SectionCutId};
use keystone_session::Session;
use keystone_session::review::balance::LoadBalance;
use keystone_solver::post::section_cuts::{self, CutGeometry};
use keystone_solver::post::{CutResult, StoreyResults};
use std::cell::RefCell;
use std::sync::Arc;

type Keyed<T> = RefCell<Option<((u64, u64), Arc<T>)>>;

/// Resolved cuts of the model, for drawing.
pub type CutGeometries = Vec<(SectionCutId, Result<CutGeometry, String>)>;

#[derive(Default)]
pub struct PostCache {
    cuts: Keyed<Vec<CutResult>>,
    storeys: Keyed<Option<StoreyResults>>,
    geometry: Keyed<CutGeometries>,
    balance: Keyed<Vec<LoadBalance>>,
}

impl PostCache {
    fn get<T>(slot: &Keyed<T>, key: (u64, u64), make: impl FnOnce() -> T) -> Arc<T> {
        if let Some((k, v)) = slot.borrow().as_ref() {
            if *k == key {
                return v.clone();
            }
        }
        let v = Arc::new(make());
        *slot.borrow_mut() = Some((key, v.clone()));
        v
    }

    /// Forces of every section cut (empty without results).
    pub fn cuts(&self, s: &Session) -> Arc<Vec<CutResult>> {
        Self::get(&self.cuts, (s.model_rev, s.results_rev), || s.section_cut_results().unwrap_or_default())
    }

    /// Storey results (`None` without results or storeys).
    pub fn storeys(&self, s: &Session) -> Arc<Option<StoreyResults>> {
        Self::get(&self.storeys, (s.model_rev, s.results_rev), || s.storey_results())
    }

    /// Σ loads = Σ reactions of every static case and combination (empty without results).
    pub fn balance(&self, s: &Session) -> Arc<Vec<LoadBalance>> {
        Self::get(&self.balance, (s.model_rev, s.results_rev), || match &s.results {
            Some(r) => keystone_session::review::balance::load_balance(&s.model, r),
            None => Vec::new(),
        })
    }

    /// Every cut resolved against the model (for drawing; no results needed).
    pub fn geometry(&self, s: &Session) -> Arc<CutGeometries> {
        Self::get(&self.geometry, (s.model_rev, 0), || geometries(&s.model))
    }
}

fn geometries(m: &Model) -> CutGeometries {
    if m.section_cuts.is_empty() {
        return Vec::new();
    }
    let mesh = keystone_solver::analysis_mesh(m).unwrap_or_default();
    m.section_cuts.iter().map(|(id, c)| (id, section_cuts::prepare(m, &mesh, c))).collect()
}
