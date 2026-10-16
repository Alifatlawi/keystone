//! Snow load commands: generate (or regenerate) and remove the automatic
//! snow loads on roofs of [`keystone_loads::snow`], each one undoable step.

use crate::{Changed, CommandError, Session};
use keystone_loads::snow::{self, Applied, SnowLoads, SnowOutcome};

/// What [`Session::generate_snow_loads`] did.
#[derive(Debug, Clone)]
pub struct SnowGenerated {
    pub changed: Option<Changed>,
    pub outcome: SnowOutcome,
    pub applied: Applied,
}

impl Session {
    /// Evaluates `def` without changing the model (the preview).
    pub fn preview_snow_loads(&self, def: &SnowLoads) -> Result<SnowOutcome, CommandError> {
        snow::compute(&self.model, def).map_err(|e| CommandError(format!("Snow loads: {e}")))
    }

    /// Generates the snow loads of `def` as one undoable step: one Snow
    /// pattern per load arrangement with the roof loads and, when asked,
    /// linear static cases. Earlier generated patterns and cases are updated
    /// in place; floor load areas that carry snow are distributed at once.
    pub fn generate_snow_loads(&mut self, def: &SnowLoads) -> Result<SnowGenerated, CommandError> {
        let outcome = self.preview_snow_loads(def)?;
        let mut applied = Applied::default();
        let description = format!("Generated snow loads ({}, {} pattern(s))", outcome.code, outcome.patterns.len());
        let changed = self.edit(&description, |m| applied = snow::apply(m, def, &outcome));
        Ok(SnowGenerated { changed, outcome, applied })
    }

    /// Removes the generated snow patterns, cases, their loads and the definition.
    pub fn remove_snow_loads(&mut self) -> Option<Changed> {
        self.model.snow.as_ref()?;
        let mut n = (0, 0);
        let changed = self.edit("Removed generated snow loads", |m| n = snow::remove(m));
        changed.map(|c| Changed { description: format!("{} ({} pattern(s), {} case(s))", c.description, n.0, n.1), ..c })
    }
}
