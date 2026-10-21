//! Steel and concrete frame design in the workbench.
//!
//! * The design settings saved with the model, the last design run of each
//!   kind, the design job and the serviceability results are in the session
//!   (`state.design`, [`keystone_session::DesignSession`]); [`DesignUi`] (in
//!   `State::design_ui`) holds what the model windows show and the open
//!   design windows.
//! * Runs start after the analysis and execute on a background thread like
//!   the analysis; a run is valid while the analysis results it used are.
//! * [`display`] colours frames by demand/capacity ratio (solid and wireframe
//!   views), draws the legend and the ratio / required steel labels.
//! * [`windows`] has the preferences and design-combination windows,
//!   [`sheet`] the member check sheet, [`props`] the design overwrites of the
//!   properties panel and [`table`] the design results table.

pub mod display;
pub mod interaction;
pub mod overview;
pub mod props;
pub mod service;
pub mod sheet;
mod summary;
pub mod table;
pub mod windows;

use crate::state::{ResultView, State};
use eframe::egui;
use keystone_core::*;
use keystone_design::common::trace::CheckTrace;
use keystone_session::design::{DesignError, DesignPoll, DesignStart};
use std::sync::Arc;

pub use keystone_design::common::member_rows::{MemberRow, RowKind, concrete_rows, steel_code_label, steel_rows};
pub use keystone_session::design::{DesignKind, DesignRun, RunOutput, member_count, run_design};

/// What the model windows show of the design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignDisplay {
    pub steel: bool,
    pub concrete: bool,
    /// Ratio / required steel labels on the members.
    pub labels: bool,
    /// Members coloured by status (fail, near the limit, pass, not
    /// designed) instead of by ratio band.
    pub by_status: bool,
}

impl Default for DesignDisplay {
    fn default() -> Self {
        Self { steel: false, concrete: false, labels: true, by_status: false }
    }
}

/// Key (frame, source (`None`: the governing one), results revision, design
/// revision), record (with "detailed" flag) and header of a traced member.
pub(crate) type SheetCache = ((FrameId, Option<ResultSource>, u64, u64), Option<(CheckTrace, bool)>, sheet::Header);

/// The check sheet window.
#[derive(Default)]
pub struct SheetWindow {
    pub frame: Option<FrameId>,
    /// Result source picked for re-tracing (`None`: the governing one).
    pub source: Option<ResultSource>,
    /// Envelope side and output station traced on demand (`None`: the governing point).
    pub station: Option<(keystone_design::EnvelopeSide, usize)>,
    /// Re-traced member check for (frame, source, results_rev, design rev).
    pub(crate) cache: Option<SheetCache>,
}

/// Design display and windows (the settings, runs and job are in the session).
#[derive(Default)]
pub struct DesignUi {
    pub display: DesignDisplay,
    /// Frame colours of the current display (shared with the 3D view).
    pub(crate) colors: Option<Arc<keystone_render::mesh_builder::ColorOverride>>,
    colors_key: Option<(u64, u64, bool, bool, bool)>,
    /// Open preferences / design-combination windows.
    pub prefs: Option<DesignKind>,
    pub combos: Option<DesignKind>,
    pub(crate) combo_draft: Option<(DesignKind, Vec<ResultSource>, bool)>,
    pub sheet: SheetWindow,
    /// Interaction diagram of a concrete column.
    pub interaction: interaction::InteractionWindow,
    /// Deflection and storey drift windows.
    pub service: service::ServiceState,
    /// Design › Design overview… is open.
    pub overview: bool,
}

impl DesignUi {
    pub fn shown(&self, kind: DesignKind) -> bool {
        match kind {
            DesignKind::Steel => self.display.steel,
            DesignKind::Concrete => self.display.concrete,
        }
    }

    pub fn set_shown(&mut self, kind: DesignKind, on: bool) {
        match kind {
            DesignKind::Steel => self.display.steel = on,
            DesignKind::Concrete => self.display.concrete = on,
        }
    }
}

/// The run of `kind` if it belongs to the current analysis results.
pub fn valid_run(state: &State, kind: DesignKind) -> Option<&DesignRun> {
    state.session.valid_run(kind)
}

/// Valid runs, steel first.
pub fn valid_runs(state: &State) -> impl Iterator<Item = &DesignRun> {
    state.session.valid_runs()
}

/// The design row of a frame (steel first, then concrete).
pub fn row_of(state: &State, frame: FrameId) -> Option<(&DesignRun, &MemberRow)> {
    state.session.row_of(frame)
}

/// True when the model windows colour frames by design ratio.
pub fn display_active(state: &State) -> bool {
    state.result_view == ResultView::None
        && (service::deflection_shown(state) || service::drift_shown(state) || DesignKind::ALL.into_iter().any(|k| state.design_ui.shown(k) && valid_run(state, k).is_some()))
}

/// Starts a design: runs the analysis first when there are no results.
pub fn start(state: &mut State, kind: DesignKind, ctx: &egui::Context) {
    let notify = {
        let ctx = ctx.clone();
        move || ctx.request_repaint()
    };
    state.status = match state.session.start_design(kind, notify) {
        DesignStart::Started { members } => format!("{}: checking {members} member(s)…", kind.title()),
        DesignStart::WaitingForAnalysis => format!("Analysing before the {} design…", kind.noun()),
        DesignStart::Refused(DesignError::Busy) => "A design is already running".into(),
        DesignStart::Refused(DesignError::NoMembers) => format!("{}: the model has no {} frames", kind.title(), kind.noun()),
        DesignStart::Refused(DesignError::NoSources | DesignError::NotAnalysed) => {
            format!("{}: no design combinations selected (Design > {} > Select … combinations)", kind.title(), kind.title())
        }
    };
}

/// Removes a design run and its display.
pub fn clear(state: &mut State, kind: DesignKind) {
    state.session.clear_design(kind);
    state.design_ui.set_shown(kind, false);
    state.status = format!("{} results cleared", kind.title());
}

/// Shows the ratios of `kind` in the model windows.
pub fn show_ratios(state: &mut State, kind: DesignKind) {
    if valid_run(state, kind).is_none() {
        state.status = format!("{}: run the design first", kind.title());
        return;
    }
    state.design_ui.set_shown(kind, true);
    state.design_ui.service.deflection.show = false;
    state.design_ui.service.drift.show = false;
    state.result_view = ResultView::None;
}

/// Per frame: picks up finished runs, starts queued ones and keeps the colours current.
pub fn update(state: &mut State, ctx: &egui::Context) {
    if let Some(kind) = state.session.design_to_start() {
        start(state, kind, ctx);
    }
    match state.session.poll_design() {
        DesignPoll::Finished { kind, elapsed } => {
            let run = state.session.design.run_of(kind).expect("the finished run");
            let (pass, over, other) = run.counts();
            let mut msg = format!("{} ({}): {pass} OK, {over} overstressed, {other} not designed, {:.0} ms", kind.title(), run.code, elapsed.as_secs_f64() * 1e3);
            if let Some((r, f)) = run.max_ratio() {
                msg.push_str(&format!(", largest ratio {r:.2} ({})", state.session.model.frames.get(f).map_or("?", |x| x.name.as_str())));
            }
            state.status = msg;
            state.design_ui.set_shown(kind, true);
            state.design_ui.service.deflection.show = false;
            state.design_ui.service.drift.show = false;
            state.result_view = ResultView::None;
        }
        DesignPoll::Running => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        DesignPoll::Stopped => state.status = "The design stopped unexpectedly".into(),
        DesignPoll::Cancelled { kind } => {
            let kept = if state.session.valid_run(kind).is_some() { "the previous results are kept" } else { "no results" };
            state.status = format!("{} cancelled: {kept}", kind.title());
        }
        DesignPoll::Idle => {}
    }
    display::update_colors(state);
}

/// Shows the design windows (preferences, combinations, check sheet).
pub fn show_windows(ctx: &egui::Context, state: &mut State) {
    windows::show(ctx, state);
    sheet::show(ctx, state);
    interaction::show(ctx, state);
    service::show(ctx, state);
    overview::show(ctx, state);
}

/// The "Design" tab of the object information window.
pub fn info_tab(ui: &mut egui::Ui, state: &mut State, picked: crate::viewport::Picked) {
    use egui::RichText;
    let crate::viewport::Picked::Frame(frame) = picked else {
        ui.label(RichText::new("Design results are given for frames.").weak());
        return;
    };
    let Some((code, row)) = row_of(state, frame).map(|(r, row)| (r.code.clone(), row.clone())) else {
        let msg = if state.results.is_none() {
            "Run the analysis and the design (Design menu) to see the design of this member."
        } else {
            "No design results for this member: start the steel or concrete design (Design menu)."
        };
        ui.label(RichText::new(msg).weak());
        return;
    };
    let run = valid_runs(state).find(|r| r.row(frame).is_some());
    let header = run.map(|r| sheet::header(state, r, &row)).unwrap_or_default();
    egui::Grid::new("info_design").num_columns(2).striped(true).spacing([16.0, 3.0]).show(ui, |ui| {
        for (k, v) in &header.rows {
            ui.label(RichText::new(k).weak());
            if k == "Status" || k == "Demand/capacity" {
                ui.label(RichText::new(v).strong().color(display::rgb(display::row_rgb(&row))));
            } else {
                ui.label(v);
            }
            ui.end_row();
        }
    });
    for n in &row.notes {
        ui.label(RichText::new(n).italics().weak());
    }
    ui.horizontal(|ui| {
        if ui.button("Check sheet…").on_hover_text(format!("Calculation record of the {code} check")).clicked() {
            sheet::open(state, frame);
        }
    });
}

/// Turns the design display on (every valid run) or off.
pub fn set_display(state: &mut State, on: bool) {
    for kind in DesignKind::ALL {
        let valid = valid_run(state, kind).is_some();
        state.design_ui.set_shown(kind, on && valid);
    }
    if on {
        state.result_view = ResultView::None;
        state.design_ui.service.deflection.show = false;
        state.design_ui.service.drift.show = false;
    }
}

/// Design options in the navigator's Results tab; returns true when the
/// design results table should open.
pub fn navigator_section(ui: &mut egui::Ui, state: &mut State) -> bool {
    use egui::RichText;
    ui.add_space(6.0);
    ui.label(RichText::new("Design").strong());
    for kind in DesignKind::ALL {
        let Some(run) = valid_run(state, kind) else { continue };
        let (pass, over, other) = run.counts();
        let label = format!("{} ({})", match kind {
            DesignKind::Steel => "Steel",
            DesignKind::Concrete => "Concrete",
        }, run.code);
        let detail = format!("{pass} OK, {over} overstressed{}", if other > 0 { format!(", {other} not designed") } else { String::new() });
        let mut on = state.design_ui.shown(kind);
        if ui.checkbox(&mut on, label).on_hover_text(detail.clone()).changed() {
            state.design_ui.set_shown(kind, on);
        }
        ui.label(RichText::new(detail).weak().size(11.0));
    }
    ui.checkbox(&mut state.design_ui.display.labels, "Ratio and steel labels");
    ui.checkbox(&mut state.design_ui.display.by_status, "Colour by status").on_hover_text("Fail, near the limit, pass, not designed (off: by ratio band)");
    if ui.button("Design overview…").on_hover_text("Members by status, ratio bands and the highest ratios").clicked() {
        state.design_ui.overview = true;
    }
    let mut open_table = false;
    ui.horizontal(|ui| {
        open_table = ui.button("Design table").on_hover_text("The design results in the table editor").clicked();
        let one = (state.selection.frames.len() == 1).then(|| *state.selection.frames.iter().next().expect("one frame"));
        let enabled = one.is_some_and(|f| row_of(state, f).is_some());
        if ui.add_enabled(enabled, egui::Button::new("Check sheet…")).on_hover_text("Calculation record of the selected member").on_disabled_hover_text("Select one designed frame").clicked() {
            if let Some(f) = one {
                sheet::open(state, f);
            }
        }
    });
    open_table
}
