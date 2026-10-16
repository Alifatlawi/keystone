//! Storeys and section cuts in the session: their commands (each one undo
//! step that keeps the analysis results, which do not depend on them) and
//! their results (section cut forces and storey results of the current
//! analysis results).

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::model::storeys::{self, GeneratedStoreys, StoreySource};
use keystone_core::{Named, SectionCut, SectionCutId, Storey};
use keystone_solver::post::{CutResult, StoreyResults};

impl Session {
    // ---- storeys -----------------------------------------------------------------------

    /// Storeys of the model from `source` above `base` (the lowest supported
    /// joint when `None`), without changing the model (a preview).
    pub fn preview_storeys(&self, source: &StoreySource, base: Option<f64>) -> Result<GeneratedStoreys, CommandError> {
        storeys::generate(&self.model, source, base).map_err(CommandError)
    }

    /// Replaces the model's storeys by `list` (sorted by elevation). Names
    /// must be unique and heights positive.
    pub fn set_storeys(&mut self, mut list: Vec<Storey>) -> CommandResult {
        list.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
        let mut names = std::collections::BTreeSet::new();
        for s in &list {
            let name = s.name.trim();
            if name.is_empty() {
                return Err(CommandError("Every storey needs a name".into()));
            }
            if !names.insert(name.to_string()) {
                return Err(CommandError(format!("Two storeys are named {name}")));
            }
            if !(s.height > 0.0) || !s.elevation.is_finite() {
                return Err(CommandError(format!("Storey {name}: the height must be positive")));
            }
        }
        let description = match list.len() {
            0 => "Deleted the storeys".to_string(),
            n => format!("Set {n} storey(s)"),
        };
        Ok(self.edit_keeping_results(&description, |m| {
            if m.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect::<Vec<_>>() != list {
                m.set_storeys(list);
            }
        }))
    }

    /// Generates the storeys from `source` (replacing the old ones).
    pub fn generate_storeys(&mut self, source: &StoreySource, base: Option<f64>) -> Result<(Option<crate::Changed>, GeneratedStoreys), CommandError> {
        let g = self.preview_storeys(source, base)?;
        let changed = self.set_storeys(g.storeys.clone())?;
        Ok((changed, g))
    }

    // ---- section cuts ------------------------------------------------------------------

    /// First unused section cut name "SC1", "SC2", ….
    pub fn next_section_cut_name(&self) -> String {
        (1..).map(|n| format!("SC{n}")).find(|c| self.model.section_cuts.find(c).is_none()).unwrap()
    }

    fn check_cut(&self, cut: &SectionCut, own: Option<SectionCutId>) -> Result<(), CommandError> {
        let name = cut.name.trim();
        if name.is_empty() {
            return Err(CommandError("The section cut needs a name".into()));
        }
        if self.model.section_cuts.iter().any(|(id, c)| c.name() == name && Some(id) != own) {
            return Err(CommandError(format!("A section cut named {name} exists already")));
        }
        if let keystone_core::CutDefinition::Plane { normal, .. } = &cut.definition {
            if !normal.iter().any(|v| *v != 0.0) || normal.iter().any(|v| !v.is_finite()) {
                return Err(CommandError("The cut plane needs a normal direction".into()));
            }
        }
        Ok(())
    }

    /// Adds a section cut.
    pub fn add_section_cut(&mut self, cut: SectionCut) -> CommandResult {
        self.check_cut(&cut, None)?;
        let name = cut.name.trim().to_string();
        Ok(self.edit_keeping_results(&format!("Added section cut {name}"), |m| {
            let mut cut = cut;
            cut.name = name.clone();
            m.section_cuts.insert(cut);
        }))
    }

    /// Changes section cut `id`.
    pub fn change_section_cut(&mut self, id: SectionCutId, cut: SectionCut) -> CommandResult {
        if !self.model.section_cuts.contains(id) {
            return Err(CommandError("The section cut no longer exists".into()));
        }
        self.check_cut(&cut, Some(id))?;
        let name = cut.name.trim().to_string();
        Ok(self.edit_keeping_results(&format!("Changed section cut {name}"), |m| {
            let mut cut = cut;
            cut.name = name.clone();
            m.section_cuts[id] = cut;
        }))
    }

    /// Deletes section cuts.
    pub fn delete_section_cuts(&mut self, ids: &[SectionCutId]) -> CommandResult {
        let names: Vec<String> = ids.iter().filter_map(|&id| self.model.section_cuts.get(id)).map(|c| c.name.clone()).collect();
        if names.is_empty() {
            return Ok(None);
        }
        Ok(self.edit_keeping_results(&format!("Deleted section cut(s) {}", names.join(", ")), |m| {
            for &id in ids {
                m.section_cuts.remove(id);
            }
        }))
    }

    // ---- results -----------------------------------------------------------------------

    /// Forces of every section cut for every static case and combination of
    /// the current results (`None` without results).
    pub fn section_cut_results(&self) -> Option<Vec<CutResult>> {
        let results = self.results.as_ref()?;
        Some(keystone_solver::post::section_cut_results(&self.model, results))
    }

    /// Storey results of the current results (`None` without results or
    /// storeys). Centres of rigidity come from unit loads on the analysed
    /// model's stiffness (one more factorisation).
    pub fn storey_results(&self) -> Option<StoreyResults> {
        let results = self.results.as_ref()?;
        if self.model.storeys.is_empty() {
            return None;
        }
        let mut out = match keystone_solver::centres_of_rigidity(&self.model) {
            Ok(r) => keystone_solver::post::storey_results(&self.model, results, Some(&r)),
            Err(e) => {
                let mut s = keystone_solver::post::storey_results(&self.model, results, None);
                s.notes.push(format!("Centres of rigidity: {e}"));
                s
            }
        };
        if out.storeys.iter().all(|s| s.diaphragm.is_none()) {
            out.notes.push("Centres of rigidity are found for storeys with a rigid diaphragm only.".into());
        }
        Some(out)
    }
}
