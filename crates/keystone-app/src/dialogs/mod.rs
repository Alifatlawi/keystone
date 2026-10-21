//! "Define" windows. Each edits a working copy and commits it with one
//! undoable edit: OK applies and closes, Apply applies, Cancel discards;
//! closing with unapplied edits or switching items asks first (see
//! `widgets::footer`).

use crate::state::State;
use crate::widgets;
use eframe::egui::{self, Context, RichText, Ui};
use keystone_core::*;
use keystone_io::import::sections_csv;
use crate::util::fmt_num;

mod about;
mod analysis_options;
mod area_edges;
mod area_mesh;
pub(crate) mod background;
mod combinations;
pub(crate) mod constraints;
pub(crate) mod coord_systems;
pub(crate) mod combo_wizard;
mod diaphragms;
pub(crate) mod dimensions;
pub(crate) mod edit_dialogs;
pub(crate) mod find;
pub(crate) mod disconnect;
pub(crate) mod floor_loads;
pub(crate) mod joint_patterns;
pub(crate) mod live_reduction;
pub(crate) mod free_loads;
pub(crate) mod floor_stack;
mod frame_sections;
mod grid;
pub(crate) mod groups;
pub(crate) mod history;
mod load_cases;
mod load_patterns;
pub(crate) mod loads;
pub(crate) mod material_library;
mod materials;
pub(crate) mod member_diagram;
pub(crate) mod run_panel;
mod messages;
pub(crate) mod model_check;
pub(crate) mod modelling;
pub(crate) mod model_review;
mod new_model;
pub(crate) mod new_from_existing;
pub(crate) mod named_sets;
mod notional_loads;
pub(crate) mod openings;
pub(crate) mod curved_areas;
pub(crate) mod pattern_live;
pub(crate) mod performance;
mod plots;
pub(crate) mod project_info;
pub(crate) mod project_standards;
pub(crate) mod picture;
pub(crate) mod report;
mod report_preview;
pub(crate) mod recovery;
pub(crate) mod result_lines;
pub(crate) mod section_cuts;
pub(crate) mod section_designer;
pub(crate) mod section_drawing;
mod taper_editor;
pub(crate) mod section_library;
pub(crate) mod section_lists;
pub(crate) mod select_by;
pub(crate) mod selection_rules;
mod seismic_loads;
mod shell_ribs;
mod shell_sections;
mod snow_loads;
mod earth_pressure;
pub(crate) mod storey_plot;
pub(crate) mod storeys;
mod spectra;
pub(crate) mod releases;
pub(crate) mod supports;
mod time_functions;
mod time_history_plot;
pub(crate) mod units;
mod wind_loads;
pub(crate) use about::*;
pub use analysis_options::*;
pub use area_mesh::*;
pub use combinations::*;
pub use diaphragms::*;
pub use floor_loads::*;
pub use frame_sections::*;
pub use grid::*;
pub use load_cases::*;
pub use load_patterns::*;
pub use materials::*;
pub(crate) use messages::*;
pub use new_model::*;
pub use notional_loads::*;
pub(crate) use plots::*;
pub use seismic_loads::*;
pub use snow_loads::*;
pub use earth_pressure::*;
pub use wind_loads::*;
pub use shell_sections::*;
pub use spectra::*;
pub use time_functions::*;
pub use time_history_plot::*;

#[derive(Default)]
pub struct Dialogs {
    pub new_model: NewModelDialog,
    pub grid: GridDialog,
    /// Define › Coordinate systems… window.
    pub coord_systems: coord_systems::CoordSystemsDialog,
    pub materials: MaterialsDialog,
    pub sections: SectionsDialog,
    /// Define › Section Designer… window.
    pub section_designer: section_designer::SectionDesigner,
    pub shell_sections: ShellSectionsDialog,
    pub diaphragms: DiaphragmsDialog,
    pub patterns: PatternsDialog,
    pub cases: CasesDialog,
    pub combos: CombosDialog,
    pub combo_wizard: crate::dialogs::combo_wizard::ComboWizard,
    pub notional: NotionalDialog,
    pub seismic: SeismicDialog,
    pub wind: WindDialog,
    pub snow: SnowDialog,
    /// Define › Pattern live loads….
    pub pattern_live: pattern_live::PatternLiveDialog,
    /// Design › Live load reduction….
    pub live_reduction: live_reduction::LiveReductionDialog,
    pub earth: EarthDialog,
    pub floor_loads: FloorLoadsDialog,
    /// Define › Disconnect generated loads….
    pub disconnect: disconnect::DisconnectDialog,
    /// Define › Joint patterns… and Assign › Joint › Joint patterns….
    pub joint_patterns: joint_patterns::JointPatternsDialog,
    pub options: OptionsDialog,
    pub area_mesh: AreaMeshDialog,
    /// Edit › Edit areas › Add opening to selected areas….
    pub add_opening: openings::AddOpeningDialog,
    pub opening_loads: openings::OpeningLoadsDialog,
    pub curved_edges: curved_areas::CurvedEdgesDialog,
    pub circular_area: curved_areas::CircularAreaDialog,
    /// Assign › Insertion point, Property modifiers, local axes; Edit › Align,
    /// Trim/extend, Change labels.
    pub modelling: modelling::ModellingDialogs,
    /// Define › Joint constraints, Assign › Joint › Constraints, line and
    /// area springs.
    pub constraints: constraints::ConstraintDialogs,
    /// Assign › Area › Area edges… (line supports and hinges).
    pub area_edges: area_edges::AreaEdgesDialog,
    pub spectra: SpectraDialog,
    pub time_functions: TimeFunctionsDialog,
    pub time_history_plot: TimeHistoryPlot,
    /// Tools > Performance report… window.
    pub performance: performance::PerformanceReport,
    /// Define › Groups… window.
    pub groups: groups::GroupsDialog,
    /// Define › Named property sets… window.
    pub named_sets: named_sets::NamedSetsDialog,
    /// Select › By group / coordinates / plane / label / property window.
    pub select_by: select_by::SelectByDialog,
    /// Select › Find by label… window.
    pub find: find::FindDialog,
    /// Select › Rule-based selection… window.
    pub rules: selection_rules::RulesDialog,
    /// Define › Storeys… window.
    pub storeys: storeys::StoreysDialog,
    /// Define › Section cuts… window.
    pub section_cuts: section_cuts::SectionCutsDialog,
    /// Define › Result lines… window.
    pub result_lines: result_lines::ResultLinesDialog,
    /// Display › Storey response plot window.
    pub storey_plot: storey_plot::StoreyPlot,
    /// Define › Project standards… window.
    pub project_standards: project_standards::ProjectStandardsDialog,
    /// File › Project information… window.
    pub project_info: project_info::ProjectInfoDialog,
    /// File › Report… window.
    pub report: report::ReportDialog,
    /// File › Export picture… (a screenshot of the model view in progress).
    pub picture: picture::PictureExport,
    /// Options › Units and decimals… window.
    pub units: units::UnitsDialog,
    /// Assign › Joint / Frame / Area loads… windows.
    pub loads: loads::LoadDialogs,
    /// Assign › Supports… window (support types).
    pub supports: supports::SupportsDialog,
    /// Assign › Releases… window (release types).
    pub releases: releases::ReleasesDialog,
    /// View › Background layers… window.
    pub background: background::BackgroundDialog,
    /// Draw › Dimension › Edit dimensions… window.
    pub dimensions: dimensions::DimensionsDialog,
    pub about: bool,
}

impl Dialogs {
    /// Shows every open window. Returns a model created by the "New model" window.
    pub fn show(&mut self, ctx: &Context, state: &mut State) -> Option<Model> {
        let created = self.new_model.show(ctx, state);
        self.grid.show(ctx, state);
        self.coord_systems.show(ctx, state);
        self.materials.show(ctx, state);
        self.sections.show(ctx, state);
        if let Some(target) = self.sections.open_designer.take() {
            match target {
                Some(id) => self.section_designer.open_section(id, state),
                None => self.section_designer.open_new(state),
            }
        }
        if self.section_designer.open {
            let library = self.sections.library.loaded();
            self.section_designer.show(ctx, state, library);
        }
        if let Some(id) = self.section_designer.created.take() {
            if self.sections.open {
                self.sections.request(widgets::Pending::Select(Some(id)), state);
            }
        }
        self.shell_sections.show(ctx, state);
        self.diaphragms.show(ctx, state);
        self.joint_patterns.show(ctx, state);
        self.patterns.show(ctx, state);
        self.cases.show(ctx, state);
        self.combos.show(ctx, state);
        if std::mem::take(&mut self.combos.open_wizard) {
            self.combo_wizard.open();
        }
        self.combo_wizard.show(ctx, state);
        self.notional.show(ctx, state);
        self.seismic.show(ctx, state);
        self.wind.show(ctx, state);
        self.snow.show(ctx, state);
        self.pattern_live.show(ctx, state);
        self.live_reduction.show(ctx, state);
        self.earth.show(ctx, state);
        self.floor_loads.show(ctx, state);
        self.disconnect.show(ctx, state);
        self.options.show(ctx, state);
        self.area_mesh.show(ctx, state);
        self.add_opening.show(ctx, state);
        self.opening_loads.show(ctx, state);
        self.curved_edges.show(ctx, state);
        self.circular_area.show(ctx, state);
        self.modelling.show(ctx, state);
        self.constraints.show(ctx, state);
        self.area_edges.show(ctx, state);
        self.loads.show(ctx, state);
        self.supports.show(ctx, state);
        self.releases.show(ctx, state);
        self.named_sets.show(ctx, state);
        self.spectra.show(ctx, state);
        self.time_functions.show(ctx, state);
        self.time_history_plot.show(ctx, state);
        self.performance.show(ctx, state);
        self.groups.show(ctx, state);
        self.select_by.show(ctx, state);
        self.find.show(ctx, state);
        self.rules.show(ctx, state);
        self.storeys.show(ctx, state);
        self.section_cuts.show(ctx, state);
        self.result_lines.show(ctx, state);
        self.storey_plot.show(ctx, state);
        self.project_standards.show(ctx, state);
        self.project_info.show(ctx, state);
        self.report.show(ctx, state);
        self.picture.show(ctx, state);
        self.units.show(ctx, state);
        self.background.show(ctx, state);
        self.dimensions.show(ctx, state);
        dimensions::measure_window(ctx, state);
        messages_window(ctx, state);
        if self.about {
            about_window(ctx, &mut self.about);
        }
        created
    }
}

// ---- Opening a define window at an item (navigator "Edit…") ------------------------------------

/// A named item edited in one of the define windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefineItem {
    Material(MaterialId),
    Section(SectionId),
    ShellSection(ShellSectionId),
    Diaphragm(DiaphragmId),
    Pattern(PatternId),
    Case(CaseId),
    Combo(ComboId),
    Spectrum(SpectrumId),
    TimeFunction(TimeFunctionId),
}

impl Dialogs {
    /// Opens the define window of `item` with the item selected (the list
    /// windows of diaphragms and patterns show every item at once).
    pub fn edit_item(&mut self, state: &State, item: DefineItem) {
        let m = &state.model;
        // Each window asks before dropping unapplied edits of another item.
        match item {
            DefineItem::Material(id) => {
                self.materials.open = true;
                self.materials.request(widgets::Pending::Select(Some(id)), state);
            }
            DefineItem::Section(id) => {
                self.sections.open = true;
                self.sections.request(widgets::Pending::Select(Some(id)), state);
            }
            DefineItem::ShellSection(id) => {
                self.shell_sections.open = true;
                self.shell_sections.request(widgets::Pending::Select(Some(id)), state);
            }
            DefineItem::Diaphragm(_) => self.diaphragms.open(),
            DefineItem::Pattern(_) => self.patterns.open(),
            DefineItem::Case(id) => {
                self.cases.open = true;
                self.cases.request(widgets::Pending::Select(Some(id)), state);
            }
            DefineItem::Combo(id) => {
                self.combos.open = true;
                self.combos.request(widgets::Pending::Select(Some(id)), state);
            }
            DefineItem::Spectrum(id) => {
                self.spectra.open = true;
                self.spectra.request(widgets::Pending::Select(Some(id).filter(|&i| m.spectra.contains(i))), state);
            }
            DefineItem::TimeFunction(id) => {
                self.time_functions.open = true;
                self.time_functions.request(widgets::Pending::Select(Some(id).filter(|&i| m.time_functions.contains(i))), state);
            }
        }
    }
}
