//! Seismic load commands: generate (or regenerate) and remove the automatic
//! equivalent lateral forces of [`keystone_loads::seismic`], each one
//! undoable step.

use crate::{Changed, CommandError, Session};
use keystone_loads::seismic::{self, Applied, SeismicLoads, SeismicOutcome};

/// What [`Session::generate_seismic_loads`] did.
#[derive(Debug, Clone)]
pub struct SeismicGenerated {
    pub changed: Option<Changed>,
    pub outcome: SeismicOutcome,
    pub applied: Applied,
}

impl Session {
    /// Evaluates `def` without changing the model (the preview), using the
    /// current analysis results for modal periods and mode shapes.
    pub fn preview_seismic_loads(&self, def: &SeismicLoads) -> Result<SeismicOutcome, CommandError> {
        seismic::compute(&self.model, def, self.results.as_deref()).map_err(|e| CommandError(format!("Seismic loads: {e}")))
    }

    /// Generates the seismic loads of `def` as one undoable step: Quake
    /// patterns with the storey forces and, when asked, linear static cases.
    /// Earlier generated patterns and cases are updated in place. Modal
    /// periods come from the current results (computed before the edit
    /// discards them).
    pub fn generate_seismic_loads(&mut self, def: &SeismicLoads) -> Result<SeismicGenerated, CommandError> {
        let outcome = self.preview_seismic_loads(def)?;
        let mut applied = Applied::default();
        let description = format!(
            "Generated seismic loads ({}, V = {})",
            outcome.code,
            outcome.directions.iter().map(|d| format!("{:.1} kN in {}", d.base_shear / 1e3, d.direction.label())).collect::<Vec<_>>().join(", ")
        );
        let changed = self.edit(&description, |m| applied = seismic::apply(m, def, &outcome));
        Ok(SeismicGenerated { changed, outcome, applied })
    }

    /// Removes the generated seismic patterns, cases and the definition.
    pub fn remove_seismic_loads(&mut self) -> Option<Changed> {
        self.model.seismic.as_ref()?;
        let mut n = (0, 0);
        let changed = self.edit("Removed generated seismic loads", |m| n = seismic::remove(m));
        changed.map(|c| Changed { description: format!("{} ({} pattern(s), {} case(s))", c.description, n.0, n.1), ..c })
    }
}
