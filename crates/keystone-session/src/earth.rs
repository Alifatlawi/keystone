//! Earth and water pressure commands: generate (or regenerate) and remove
//! the pressures on walls of [`keystone_loads::earth`], each one undoable
//! step.

use crate::{Changed, CommandError, Session};
use keystone_core::earth::EarthPressureLoads;
use keystone_loads::earth::{self, Applied, EarthOutcome};

/// What [`Session::generate_earth_pressure`] did.
#[derive(Debug, Clone)]
pub struct EarthGenerated {
    pub changed: Option<Changed>,
    pub outcome: EarthOutcome,
    pub applied: Applied,
}

impl Session {
    /// Evaluates `def` without changing the model (the preview).
    pub fn preview_earth_pressure(&self, def: &EarthPressureLoads) -> Result<EarthOutcome, CommandError> {
        earth::compute(&self.model, def).map_err(|e| CommandError(format!("Earth and water pressure: {e}")))
    }

    /// Generates the pressures of `def` as one undoable step: one pattern
    /// per kind of pressure (soil, surcharge, groundwater, fluid) with the
    /// wall loads and, when asked, linear static cases. Earlier generated
    /// patterns and cases are updated in place.
    pub fn generate_earth_pressure(&mut self, def: &EarthPressureLoads) -> Result<EarthGenerated, CommandError> {
        let outcome = self.preview_earth_pressure(def)?;
        if outcome.patterns.is_empty() {
            return Err(CommandError(format!("Earth and water pressure: {}", outcome.notes.join(" "))));
        }
        let mut applied = Applied::default();
        let names: Vec<&str> = outcome.patterns.iter().map(|p| p.name.as_str()).collect();
        let description = format!("Generated earth and water pressure ({})", names.join(", "));
        let changed = self.edit(&description, |m| applied = earth::apply(m, def, &outcome));
        Ok(EarthGenerated { changed, outcome, applied })
    }

    /// Removes the generated patterns, cases, their loads and the definition.
    pub fn remove_earth_pressure(&mut self) -> Option<Changed> {
        self.model.earth.as_ref()?;
        let mut n = (0, 0);
        let changed = self.edit("Removed generated earth and water pressure", |m| n = earth::remove(m));
        changed.map(|c| Changed { description: format!("{} ({} pattern(s), {} case(s))", c.description, n.0, n.1), ..c })
    }
}
