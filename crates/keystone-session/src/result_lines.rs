//! Result lines in the session: add, change and delete (each one undo step
//! that keeps the analysis results, which do not depend on them) and their
//! diagrams for the current results.

use crate::Session;
use crate::commands::{CommandError, CommandResult};
use keystone_core::{Named, ResultLine, ResultLineId};
use keystone_solver::post::LineResult;

impl Session {
    /// First unused result line name "RL1", "RL2", ….
    pub fn next_result_line_name(&self) -> String {
        (1..).map(|n| format!("RL{n}")).find(|c| self.model.result_lines.find(c).is_none()).unwrap()
    }

    fn check_result_line(&self, line: &ResultLine, own: Option<ResultLineId>) -> Result<(), CommandError> {
        let name = line.name.trim();
        if name.is_empty() {
            return Err(CommandError("The result line needs a name".into()));
        }
        if self.model.result_lines.iter().any(|(id, l)| l.name() == name && Some(id) != own) {
            return Err(CommandError(format!("A result line named {name} exists already")));
        }
        if line.start.iter().chain(&line.end).any(|v| !v.is_finite()) {
            return Err(CommandError("The end points need numbers".into()));
        }
        if line.length() <= self.model.merge_tolerance() {
            return Err(CommandError(format!("The line has no length across the projection direction {}", line.projection.label())));
        }
        Ok(())
    }

    /// Adds a result line.
    pub fn add_result_line(&mut self, line: ResultLine) -> CommandResult {
        self.check_result_line(&line, None)?;
        let name = line.name.trim().to_string();
        Ok(self.edit_keeping_results(&format!("Added result line {name}"), |m| {
            let mut line = line;
            line.name = name.clone();
            m.result_lines.insert(line);
        }))
    }

    /// Changes result line `id`.
    pub fn change_result_line(&mut self, id: ResultLineId, line: ResultLine) -> CommandResult {
        if !self.model.result_lines.contains(id) {
            return Err(CommandError("The result line no longer exists".into()));
        }
        self.check_result_line(&line, Some(id))?;
        let name = line.name.trim().to_string();
        Ok(self.edit_keeping_results(&format!("Changed result line {name}"), |m| {
            let mut line = line;
            line.name = name.clone();
            m.result_lines[id] = line;
        }))
    }

    /// Deletes result lines.
    pub fn delete_result_lines(&mut self, ids: &[ResultLineId]) -> CommandResult {
        let names: Vec<String> = ids.iter().filter_map(|&id| self.model.result_lines.get(id)).map(|l| l.name.clone()).collect();
        if names.is_empty() {
            return Ok(None);
        }
        Ok(self.edit_keeping_results(&format!("Deleted result line(s) {}", names.join(", ")), |m| {
            for &id in ids {
                m.result_lines.remove(id);
            }
        }))
    }

    /// Diagrams of every result line for every static case and combination
    /// of the current results (`None` without results).
    pub fn result_line_results(&self) -> Option<Vec<LineResult>> {
        let results = self.results.as_ref()?;
        Some(keystone_solver::post::result_line_results(&self.model, results))
    }
}
