//! Pattern (skip) live load commands: generate (or regenerate) and remove
//! the arrangements of [`keystone_loads::pattern_live`], each one undoable step.

use crate::{Changed, CommandError, Session};
use keystone_core::{LivePatternSet, PatternId};
use keystone_loads::pattern_live::{self, Applied, Plan};

/// What [`Session::generate_pattern_live_loads`] did.
#[derive(Debug, Clone)]
pub struct PatternLiveGenerated {
    pub changed: Option<Changed>,
    pub plan: Plan,
    pub applied: Applied,
}

impl Session {
    /// The arrangements `set` would make, without changing the model (the
    /// preview: computed as the generator will, without its earlier output).
    pub fn preview_pattern_live_loads(&self, set: &LivePatternSet) -> Result<Plan, CommandError> {
        let mut m = self.model.clone();
        pattern_live::apply(&mut m, set).map(|(plan, _)| plan).map_err(|e| CommandError(format!("Pattern live loads: {e}")))
    }

    /// Generates the arrangements of `set` as one undoable step: a live
    /// pattern and case per arrangement, their envelope with the full case,
    /// and the envelope in place of the source case in the combinations.
    pub fn generate_pattern_live_loads(&mut self, set: &LivePatternSet) -> Result<PatternLiveGenerated, CommandError> {
        let plan = self.preview_pattern_live_loads(set)?;
        let mut applied = Applied::default();
        let description = format!("Generated pattern live loads of {} ({} arrangement(s))", plan.source_name, plan.arrangements.len());
        let changed = self.edit(&description, |m| {
            if let Ok((_, a)) = pattern_live::apply(m, set) {
                applied = a;
            }
        });
        Ok(PatternLiveGenerated { changed, plan, applied })
    }

    /// Removes the pattern live loads of `source` (patterns, cases, envelope)
    /// and gives the combinations the source case back.
    pub fn remove_pattern_live_loads(&mut self, source: PatternId) -> Option<Changed> {
        self.model.live_patterns.iter().find(|s| s.source == source)?;
        let mut n = (0, 0);
        let changed = self.edit("Removed pattern live loads", |m| n = pattern_live::remove(m, source));
        changed.map(|c| Changed { description: format!("{} ({} pattern(s), {} case(s))", c.description, n.0, n.1), ..c })
    }
}
