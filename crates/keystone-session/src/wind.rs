//! Wind load commands: generate (or regenerate) and remove the automatic
//! wind storey forces of [`keystone_loads::wind`], each one undoable step.

use crate::{Changed, CommandError, Session};
use keystone_loads::wind::{self, Applied, WindLoads, WindOutcome};

/// What [`Session::generate_wind_loads`] did.
#[derive(Debug, Clone)]
pub struct WindGenerated {
    pub changed: Option<Changed>,
    pub outcome: WindOutcome,
    pub applied: Applied,
}

impl Session {
    /// Evaluates `def` without changing the model (the preview).
    pub fn preview_wind_loads(&self, def: &WindLoads) -> Result<WindOutcome, CommandError> {
        wind::compute(&self.model, def).map_err(|e| CommandError(format!("Wind loads: {e}")))
    }

    /// Generates the wind loads of `def` as one undoable step: Wind patterns
    /// with the storey forces and, when asked, linear static cases. Earlier
    /// generated patterns and cases are updated in place.
    pub fn generate_wind_loads(&mut self, def: &WindLoads) -> Result<WindGenerated, CommandError> {
        let outcome = self.preview_wind_loads(def)?;
        let mut applied = Applied::default();
        let description = format!(
            "Generated wind loads ({}, {})",
            outcome.code,
            outcome.directions.iter().map(|d| format!("{:.1} kN along {}", d.base_shear / 1e3, d.direction.label())).collect::<Vec<_>>().join(", ")
        );
        let changed = self.edit(&description, |m| applied = wind::apply(m, def, &outcome));
        Ok(WindGenerated { changed, outcome, applied })
    }

    /// Removes the generated wind patterns, cases and the definition.
    pub fn remove_wind_loads(&mut self) -> Option<Changed> {
        self.model.wind.as_ref()?;
        let mut n = (0, 0);
        let changed = self.edit("Removed generated wind loads", |m| n = wind::remove(m));
        changed.map(|c| Changed { description: format!("{} ({} pattern(s), {} case(s))", c.description, n.0, n.1), ..c })
    }
}
