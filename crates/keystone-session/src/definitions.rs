//! A new model from the definitions of an existing one (File › New from an
//! existing model…): the project standards, units, materials, sections,
//! load patterns, cases, combinations and the other named definitions an
//! office reuses from project to project, without any geometry (joints,
//! frames, areas, loads on objects, groups, storeys or the grid unless
//! asked for).
//!
//! [`definitions_of`] builds the model, [`copied_items`] lists what it
//! takes (for the window that shows it before creating), and
//! [`Session::start_from_definitions`] makes it the session's model (a
//! fresh history, as any new model).

use crate::Session;
use keystone_core::Model;
use keystone_design::DesignSettings;

/// What to take besides the definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyOptions {
    /// The grid systems and storeys (levels), without any objects.
    pub grid_and_storeys: bool,
    /// The report's chapters and page settings (not the project information).
    pub report_layout: bool,
}

impl Default for CopyOptions {
    fn default() -> Self {
        Self { grid_and_storeys: false, report_layout: true }
    }
}

/// One line of the list of what is copied: a kind of definition and how many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedItem {
    pub what: &'static str,
    pub count: usize,
}

/// The definitions of `source` that [`definitions_of`] copies, with their
/// counts (kinds with none are left out; settings count as 1).
pub fn copied_items(source: &Model, options: CopyOptions) -> Vec<CopiedItem> {
    let m = source;
    let flag = |b: bool| usize::from(b);
    let mut list = vec![
        ("Project standards", flag(m.standards.is_some())),
        ("Display units", 1),
        ("Materials", m.materials.len()),
        ("Frame sections", m.sections.len()),
        ("Shell sections", m.shell_sections.len()),
        ("Auto-select section lists", m.section_lists.len()),
        ("Load patterns", m.patterns.len()),
        ("Load cases", m.cases.len()),
        ("Load combinations", m.combos.len()),
        ("Combination wizard settings", flag(m.combination_settings.is_some())),
        ("Response spectra", m.spectra.len()),
        ("Time functions", m.time_functions.len()),
        ("Support types", m.support_types.len()),
        ("Release types", m.release_types.len()),
        ("Named property sets", m.frame_modifier_sets.len() + m.area_modifier_sets.len()),
        ("Diaphragms", m.diaphragms.len()),
        ("Joint constraints", m.constraints.len()),
        ("Joint patterns (formulas)", m.joint_patterns.len()),
        ("Parameters", m.parameters.len()),
        ("Analysis options and mass source", 1),
        ("Design codes and preferences", 1),
    ];
    if options.grid_and_storeys {
        list.push(("Grid systems", 1 + m.grid.systems.len()));
        list.push(("Storeys", m.storeys.len()));
    }
    if options.report_layout {
        list.push(("Report layout", flag(m.report.is_some())));
    }
    list.into_iter().filter(|&(_, n)| n > 0).map(|(what, count)| CopiedItem { what, count }).collect()
}

/// A new model titled `title` with the definitions of `source` and no
/// geometry. Joint patterns keep their formula but drop the values of
/// single joints; the automatic seismic, wind, snow and earth pressure
/// definitions are left out (they belong to a building), the load patterns
/// and cases they made stay.
pub fn definitions_of(source: &Model, title: &str, options: CopyOptions) -> Model {
    let s = source;
    let mut m = Model::new(title);
    m.display_units = s.display_units;
    m.standards = s.standards.clone();
    m.materials = s.materials.clone();
    m.sections = s.sections.clone();
    m.shell_sections = s.shell_sections.clone();
    m.section_lists = s.section_lists.clone();
    m.diaphragms = s.diaphragms.clone();
    m.constraints = s.constraints.clone();
    m.patterns = s.patterns.clone();
    m.cases = s.cases.clone();
    m.combos = s.combos.clone();
    m.combination_settings = s.combination_settings.clone();
    m.spectra = s.spectra.clone();
    m.time_functions = s.time_functions.clone();
    m.options = s.options.clone();
    m.parameters = s.parameters.clone();
    m.support_types = s.support_types.clone();
    m.release_types = s.release_types.clone();
    m.frame_modifier_sets = s.frame_modifier_sets.clone();
    m.area_modifier_sets = s.area_modifier_sets.clone();
    m.joint_patterns = s.joint_patterns.clone();
    for (_, p) in m.joint_patterns.iter_mut() {
        p.values.clear();
    }
    if options.grid_and_storeys {
        m.grid = s.grid.clone();
        m.storeys = s.storeys.clone();
        m.storey_stiffness = s.storey_stiffness;
    }
    if options.report_layout {
        m.report = s.report.clone();
    }
    m
}

/// The design settings of `source` for the model [`definitions_of`] made
/// (references to members that do not exist there are dropped).
pub fn design_of(settings: &DesignSettings, model: &Model) -> DesignSettings {
    let mut d = settings.clone();
    d.prune(model);
    d
}

impl Session {
    /// Makes a model with the definitions of `source` (and its design
    /// settings) the session's model: a new, unsaved model with a fresh
    /// history, as File › New model gives.
    pub fn start_from_definitions(&mut self, source: &Model, design: &DesignSettings, title: &str, options: CopyOptions) {
        let model = definitions_of(source, title, options);
        let design = design_of(design, &model);
        self.replace_model(model, None);
        self.design.settings = design;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    fn source() -> Model {
        let mut m = keystone_loads::combinations::with_code_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5));
        m.parameters.insert("span".into(), 6.0);
        m
    }

    #[test]
    fn copies_definitions_but_no_geometry() {
        let s = source();
        assert!(!s.joints.is_empty() && !s.frames.is_empty());
        let m = definitions_of(&s, "Next project", CopyOptions::default());
        assert_eq!(m.title, "Next project");
        assert!(m.joints.is_empty() && m.frames.is_empty() && m.areas.is_empty());
        assert!(m.joint_loads.is_empty() && m.frame_loads.is_empty() && m.area_loads.is_empty());
        assert!(m.groups.is_empty() && m.storeys.is_empty());
        assert_eq!(m.materials, s.materials);
        assert_eq!(m.sections, s.sections);
        assert_eq!(m.patterns, s.patterns);
        assert_eq!(m.cases, s.cases);
        assert_eq!(m.combos, s.combos);
        assert_eq!(m.options, s.options);
        assert_eq!(m.display_units, s.display_units);
        assert_eq!(m.parameters.get("span"), Some(&6.0));
        // The grid stays the default one unless asked for.
        assert_eq!(m.grid, Model::new("x").grid);
        let with_grid = definitions_of(&s, "x", CopyOptions { grid_and_storeys: true, report_layout: false });
        assert_eq!(with_grid.grid, s.grid);
        assert!(with_grid.joints.is_empty());
    }

    #[test]
    fn the_list_names_what_is_copied() {
        let s = source();
        let items = copied_items(&s, CopyOptions::default());
        let count = |what: &str| items.iter().find(|i| i.what == what).map(|i| i.count);
        assert_eq!(count("Materials"), Some(s.materials.len()));
        assert_eq!(count("Load combinations"), Some(s.combos.len()));
        assert_eq!(count("Parameters"), Some(1));
        // Kinds the source has none of are not listed.
        assert_eq!(count("Response spectra").unwrap_or(0) > 0, !s.spectra.is_empty());
        assert!(count("Grid systems").is_none());
        assert!(copied_items(&s, CopyOptions { grid_and_storeys: true, report_layout: false }).iter().any(|i| i.what == "Grid systems"));
    }

    #[test]
    fn the_session_starts_a_new_unsaved_model() {
        let s = source();
        let mut session = Session::new(templates::continuous_beam(&[5.0, 5.0]));
        session.edit("Rename", |m| m.title = "Old".into()).unwrap();
        session.start_from_definitions(&s, &DesignSettings::default(), "Untitled", CopyOptions::default());
        assert!(session.model.frames.is_empty());
        assert_eq!(session.model.materials, s.materials);
        assert!(session.path.is_none());
        assert!(!session.dirty);
        // A fresh history: nothing to undo back into the old model.
        assert!(session.undo().is_none());
        assert_eq!(session.model.title, "Untitled");
    }
}
