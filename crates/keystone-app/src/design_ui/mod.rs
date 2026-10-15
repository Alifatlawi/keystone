//! Steel and concrete frame design in the workbench.
//!
//! * [`DesignState`] (in `State::design`) holds the design settings saved with
//!   the model, the last design run of each kind and the open design windows.
//! * Runs start after the analysis and execute on a background thread like
//!   the analysis; a run is valid while the analysis results it used are.
//! * [`display`] colours frames by demand/capacity ratio (solid and wireframe
//!   views), draws the legend and the ratio / required steel labels.
//! * [`windows`] has the preferences and design-combination windows,
//!   [`sheet`] the member check sheet, [`props`] the design overwrites of the
//!   properties panel and [`table`] the design results table.

pub mod display;
pub mod props;
pub mod service;
pub mod sheet;
mod summary;
pub mod table;
pub mod windows;

use crate::state::{ResultView, State, next_revision};
use eframe::egui;
use keystone_core::*;
use keystone_design::concrete::{ConcreteGoverning, ConcreteMemberKind, ConcreteResults};
use keystone_design::trace::CheckTrace;
use keystone_design::{CheckStatus, DesignCode, DesignSettings, SteelCheckResults};
use keystone_solver::AnalysisResults;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// Steel or concrete frame design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesignKind {
    Steel,
    Concrete,
}

impl DesignKind {
    pub const ALL: [DesignKind; 2] = [Self::Steel, Self::Concrete];

    pub fn title(self) -> &'static str {
        match self {
            Self::Steel => "Steel frame design",
            Self::Concrete => "Concrete frame design",
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Self::Steel => "steel",
            Self::Concrete => "concrete",
        }
    }

    fn material(self) -> MaterialKind {
        match self {
            Self::Steel => MaterialKind::Steel,
            Self::Concrete => MaterialKind::Concrete,
        }
    }
}

/// What a design row describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Steel,
    ConcreteBeam,
    ConcreteColumn,
    /// Concrete member whose type could not be resolved (not supported).
    Concrete,
}

impl RowKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Steel => "Steel",
            Self::ConcreteBeam => "Concrete beam",
            Self::ConcreteColumn => "Concrete column",
            Self::Concrete => "Concrete",
        }
    }
}

/// One designed member, flattened for tables, labels and colours.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberRow {
    pub kind: RowKind,
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub status: CheckStatus,
    /// Governing demand/capacity ratio (steel members and concrete columns).
    pub ratio: Option<f64>,
    /// Ratio the colour is taken from: `ratio`, or for concrete beams in
    /// design mode the larger required over maximum longitudinal steel
    /// (As,req / As,max).
    pub color_ratio: Option<f64>,
    pub source: Option<ResultSource>,
    /// Governing station, m from joint i.
    pub station: Option<f64>,
    /// Governing equation, clause or item.
    pub governing: String,
    /// Concrete beams: largest required top and bottom steel (m²) and shear steel Av/s (m²/m).
    pub as_top: Option<f64>,
    pub as_bottom: Option<f64>,
    pub av_s: Option<f64>,
    /// Concrete beams in check mode: provided top, bottom steel (m²) and stirrups Av/s (m²/m).
    pub provided: Option<[f64; 3]>,
    /// Concrete columns: longitudinal steel ratio.
    pub rho: Option<f64>,
    pub notes: Vec<String>,
}

impl MemberRow {
    fn base(kind: RowKind, frame: FrameId, frame_name: &str, section_name: &str, status: &CheckStatus, notes: &[String]) -> Self {
        Self {
            kind,
            frame,
            frame_name: frame_name.to_string(),
            section_name: section_name.to_string(),
            status: status.clone(),
            ratio: None,
            color_ratio: None,
            source: None,
            station: None,
            governing: String::new(),
            as_top: None,
            as_bottom: None,
            av_s: None,
            provided: None,
            rho: None,
            notes: notes.to_vec(),
        }
    }

    /// True when the member has a ratio or required steel (passed or overstressed).
    pub fn is_checked(&self) -> bool {
        matches!(self.status, CheckStatus::Pass | CheckStatus::Overstressed)
    }

    /// Reason for a status without a ratio.
    pub fn reason(&self) -> Option<&str> {
        match &self.status {
            CheckStatus::NotSupported(r) => Some(r),
            CheckStatus::NoResults => Some("no results for the design combinations"),
            _ => None,
        }
    }
}

/// The member checks of one run.
#[derive(Debug, Clone)]
pub enum RunOutput {
    Steel(SteelCheckResults),
    Concrete(ConcreteResults),
}

/// A finished design run.
#[derive(Debug, Clone)]
pub struct DesignRun {
    pub kind: DesignKind,
    /// `State::results_rev` of the analysis results the run used.
    pub results_rev: u64,
    /// Settings the run used (the check sheet re-traces with them).
    pub settings: DesignSettings,
    pub sources: Vec<ResultSource>,
    /// Code and basis, e.g. "AISC 360-16 LRFD".
    pub code: String,
    pub output: RunOutput,
    pub rows: Vec<MemberRow>,
    index: HashMap<FrameId, usize>,
    pub elapsed_ms: f64,
}

impl DesignRun {
    pub fn row(&self, frame: FrameId) -> Option<&MemberRow> {
        self.index.get(&frame).map(|&k| &self.rows[k])
    }

    /// The calculation record of a member, as the engine returned it.
    pub fn trace(&self, frame: FrameId) -> Option<&CheckTrace> {
        let k = *self.index.get(&frame)?;
        match &self.output {
            RunOutput::Steel(SteelCheckResults::Aisc360_16(v)) => v.get(k)?.trace.as_ref(),
            RunOutput::Steel(SteelCheckResults::En1993_1_1(v)) => v.get(k)?.trace.as_ref(),
            RunOutput::Concrete(v) => v.trace(k),
        }
    }

    /// Counts of (passed, overstressed, not supported or without results).
    pub fn counts(&self) -> (usize, usize, usize) {
        let pass = self.rows.iter().filter(|r| r.status == CheckStatus::Pass).count();
        let over = self.rows.iter().filter(|r| r.status == CheckStatus::Overstressed).count();
        (pass, over, self.rows.len() - pass - over)
    }

    /// Largest governing ratio of the checked members.
    pub fn max_ratio(&self) -> Option<(f64, FrameId)> {
        self.rows.iter().filter_map(|r| Some((r.color_ratio?, r.frame))).max_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// Code label of the steel settings.
pub fn steel_code_label(s: &DesignSettings) -> String {
    match s.steel.code {
        DesignCode::Aisc360_16 => format!("AISC 360-16 {}", s.steel.defaults.method.label()),
        DesignCode::En1993_1_1 => "EN 1993-1-1".into(),
    }
}

fn steel_rows(checks: &SteelCheckResults) -> Vec<MemberRow> {
    match checks {
        SteelCheckResults::Aisc360_16(v) => v
            .iter()
            .map(|c| {
                let mut r = MemberRow::base(RowKind::Steel, c.frame, &c.frame_name, &c.section_name, &c.status, &c.notes);
                if c.governing.is_some() && matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed) {
                    r.ratio = Some(c.ratio);
                    r.color_ratio = Some(c.ratio);
                }
                if let Some(g) = &c.governing {
                    r.source = Some(g.source);
                    r.station = Some(g.station);
                    r.governing = g.equation.clone();
                }
                r
            })
            .collect(),
        SteelCheckResults::En1993_1_1(v) => v
            .iter()
            .map(|c| {
                let mut r = MemberRow::base(RowKind::Steel, c.frame, &c.frame_name, &c.section_name, &c.status, &c.notes);
                if c.governing.is_some() && matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed) {
                    r.ratio = Some(c.ratio);
                    r.color_ratio = Some(c.ratio);
                }
                if let Some(g) = &c.governing {
                    r.source = Some(g.source);
                    r.station = Some(g.station);
                    r.governing = g.check.clone();
                }
                r
            })
            .collect(),
    }
}

/// Beam values of a concrete row.
struct BeamSummary {
    as_top: f64,
    as_bottom: f64,
    av_s: f64,
    /// Larger As,req / As,max (design mode colour).
    steel_use: f64,
    /// Check mode: provided steel and the utilisation.
    provided: Option<[f64; 3]>,
    ratio: Option<f64>,
}

/// Code-independent parts of a concrete design.
struct ConcreteSummary<'a> {
    frame: FrameId,
    frame_name: &'a str,
    section_name: &'a str,
    status: &'a CheckStatus,
    notes: &'a [String],
    kind: Option<ConcreteMemberKind>,
    governing: Option<&'a ConcreteGoverning>,
    ratio: Option<f64>,
    beam: Option<BeamSummary>,
    column_rho: Option<f64>,
}

fn concrete_row(s: ConcreteSummary) -> MemberRow {
    let kind = match s.kind {
        Some(ConcreteMemberKind::Beam) => RowKind::ConcreteBeam,
        Some(ConcreteMemberKind::Column) => RowKind::ConcreteColumn,
        None => RowKind::Concrete,
    };
    let mut r = MemberRow::base(kind, s.frame, s.frame_name, s.section_name, s.status, s.notes);
    let checked = matches!(s.status, CheckStatus::Pass | CheckStatus::Overstressed);
    if let Some(g) = s.governing {
        r.source = Some(g.source);
        r.station = Some(g.station);
        r.governing = g.item.clone();
    }
    if let Some(b) = s.beam.filter(|_| checked) {
        r.as_top = Some(b.as_top);
        r.as_bottom = Some(b.as_bottom);
        r.av_s = Some(b.av_s);
        r.provided = b.provided;
        if let Some(ratio) = b.ratio {
            // Check mode: colour by the utilisation of the provided bars.
            r.ratio = Some(ratio);
            r.color_ratio = Some(ratio);
        } else {
            let use_ = if *s.status == CheckStatus::Overstressed { b.steel_use.max(1.0 + 1e-6) } else { b.steel_use };
            r.color_ratio = Some(use_);
        }
    }
    if let Some(rho) = s.column_rho.filter(|_| checked) {
        r.rho = Some(rho);
        r.ratio = s.ratio;
        r.color_ratio = s.ratio;
    }
    r
}

fn concrete_rows(results: &ConcreteResults, settings: &DesignSettings) -> Vec<MemberRow> {
    match results {
        ConcreteResults::Aci318_19(v) => v
            .iter()
            .map(|d| {
                let rho_max = settings.concrete_params(d.frame).beam_rho_max;
                let beam = d.beam.as_ref().map(|b| {
                    let cap = |dd: f64| rho_max * b.width * dd;
                    let use_of = |a: f64, dd: f64| if cap(dd) > 0.0 { a / cap(dd) } else { 0.0 };
                    BeamSummary {
                        as_top: b.max_as_top,
                        as_bottom: b.max_as_bottom,
                        av_s: b.max_av_s,
                        steel_use: use_of(b.max_as_top, b.d_top).max(use_of(b.max_as_bottom, b.d_bottom)),
                        provided: b.provided,
                        ratio: b.ratio,
                    }
                });
                concrete_row(ConcreteSummary {
                    frame: d.frame,
                    frame_name: &d.frame_name,
                    section_name: &d.section_name,
                    status: &d.status,
                    notes: &d.notes,
                    kind: d.kind,
                    governing: d.governing.as_ref(),
                    ratio: d.ratio,
                    beam,
                    column_rho: d.column.as_ref().map(|c| c.rho),
                })
            })
            .collect(),
        ConcreteResults::En1992_1_1(v) => v
            .iter()
            .map(|d| {
                let beam = d.beam.as_ref().map(|b| BeamSummary {
                    as_top: b.max_as_top,
                    as_bottom: b.max_as_bottom,
                    av_s: b.max_asw_s,
                    steel_use: if b.as_max > 0.0 { b.max_as_top.max(b.max_as_bottom) / b.as_max } else { 0.0 },
                    provided: b.provided,
                    ratio: b.ratio,
                });
                concrete_row(ConcreteSummary {
                    frame: d.frame,
                    frame_name: &d.frame_name,
                    section_name: &d.section_name,
                    status: &d.status,
                    notes: &d.notes,
                    kind: d.kind,
                    governing: d.governing.as_ref(),
                    ratio: d.ratio,
                    beam,
                    column_rho: d.column.as_ref().map(|c| c.rho),
                })
            })
            .collect(),
    }
}

/// Runs a design (on the calling thread; the app calls it from a worker).
pub fn run_design(kind: DesignKind, model: &Model, results: &AnalysisResults, results_rev: u64, settings: &DesignSettings) -> DesignRun {
    let t0 = Instant::now();
    let (sources, code, output, rows) = match kind {
        DesignKind::Steel => {
            let sources = settings.steel_sources(model);
            let checks = keystone_design::check_steel_model(model, results, &sources, &settings.steel);
            let rows = steel_rows(&checks);
            (sources, steel_code_label(settings), RunOutput::Steel(checks), rows)
        }
        DesignKind::Concrete => {
            let sources = settings.concrete_sources(model);
            let designs = keystone_design::concrete::design_concrete_model(model, results, &sources, settings.concrete_code, &settings.concrete);
            let rows = concrete_rows(&designs, settings);
            (sources, settings.concrete_code.label().to_string(), RunOutput::Concrete(designs), rows)
        }
    };
    let index = rows.iter().enumerate().map(|(k, r)| (r.frame, k)).collect();
    DesignRun {
        kind,
        results_rev,
        settings: settings.clone(),
        sources,
        code,
        output,
        rows,
        index,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1e3,
    }
}

struct DesignJob {
    kind: DesignKind,
    rx: Receiver<DesignRun>,
    started: Instant,
}

/// What the model windows show of the design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignDisplay {
    pub steel: bool,
    pub concrete: bool,
    /// Ratio / required steel labels on the members.
    pub labels: bool,
}

impl Default for DesignDisplay {
    fn default() -> Self {
        Self { steel: false, concrete: false, labels: true }
    }
}

/// Key (frame, source, results revision, design revision), record (with
/// "detailed" flag) and header of a re-traced member.
pub(crate) type SheetCache = ((FrameId, ResultSource, u64, u64), Option<(CheckTrace, bool)>, sheet::Header);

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

/// Design settings, runs and windows.
#[derive(Default)]
pub struct DesignState {
    pub settings: DesignSettings,
    pub steel: Option<DesignRun>,
    pub concrete: Option<DesignRun>,
    job: Option<DesignJob>,
    /// Design to start once the analysis started for it has finished.
    queued: Option<DesignKind>,
    pub display: DesignDisplay,
    /// Changes whenever a run arrives or is cleared.
    pub rev: u64,
    /// Frame colours of the current display (shared with the 3D view).
    pub(crate) colors: Option<Arc<crate::render::mesh_builder::ColorOverride>>,
    colors_key: Option<(u64, u64, bool, bool, bool)>,
    /// Open preferences / design-combination windows.
    pub prefs: Option<DesignKind>,
    pub combos: Option<DesignKind>,
    pub(crate) combo_draft: Option<(DesignKind, Vec<ResultSource>, bool)>,
    pub sheet: SheetWindow,
    /// Deflection and storey drift checks.
    pub service: service::ServiceState,
}

impl DesignState {
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// The design waiting for the analysis or running now.
    pub fn busy_with(&self) -> Option<DesignKind> {
        self.job.as_ref().map(|j| j.kind).or(self.queued)
    }

    pub fn run_of(&self, kind: DesignKind) -> Option<&DesignRun> {
        match kind {
            DesignKind::Steel => self.steel.as_ref(),
            DesignKind::Concrete => self.concrete.as_ref(),
        }
    }

    fn slot(&mut self, kind: DesignKind) -> &mut Option<DesignRun> {
        match kind {
            DesignKind::Steel => &mut self.steel,
            DesignKind::Concrete => &mut self.concrete,
        }
    }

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
    state.results.as_ref()?;
    state.design.run_of(kind).filter(|r| r.results_rev == state.results_rev)
}

/// Valid runs, steel first.
pub fn valid_runs(state: &State) -> impl Iterator<Item = &DesignRun> {
    DesignKind::ALL.into_iter().filter_map(|k| valid_run(state, k))
}

/// The design row of a frame (steel first, then concrete).
pub fn row_of(state: &State, frame: FrameId) -> Option<(&DesignRun, &MemberRow)> {
    valid_runs(state).find_map(|r| r.row(frame).map(|row| (r, row)))
}

/// True when the model windows colour frames by design ratio.
pub fn display_active(state: &State) -> bool {
    state.result_view == ResultView::None
        && (service::deflection_shown(state) || DesignKind::ALL.into_iter().any(|k| state.design.shown(k) && valid_run(state, k).is_some()))
}

/// Number of frames whose material is designed by `kind`.
pub fn member_count(model: &Model, kind: DesignKind) -> usize {
    model
        .frames
        .values()
        .filter(|f| model.sections.get(f.section).and_then(|s| model.materials.get(s.material)).is_some_and(|m| m.kind == kind.material()))
        .count()
}

/// Starts a design: runs the analysis first when there are no results.
pub fn start(state: &mut State, kind: DesignKind, ctx: &egui::Context) {
    if state.design.job.is_some() {
        state.status = "A design is already running".into();
        return;
    }
    let n = member_count(&state.model, kind);
    if n == 0 {
        state.status = format!("{}: the model has no {} frames", kind.title(), kind.noun());
        return;
    }
    if state.results.is_none() {
        if state.job.is_none() {
            state.run_analysis(ctx);
        }
        state.design.queued = Some(kind);
        state.status = format!("Analysing before the {} design…", kind.noun());
        return;
    }
    let sources = match kind {
        DesignKind::Steel => state.design.settings.steel_sources(&state.model),
        DesignKind::Concrete => state.design.settings.concrete_sources(&state.model),
    };
    if sources.is_empty() {
        state.status = format!("{}: no design combinations selected (Design > {} > Select … combinations)", kind.title(), kind.title());
        return;
    }
    let Some(results) = state.results.clone() else { return };
    let model = state.model.clone();
    let settings = state.design.settings.clone();
    let rev = state.results_rev;
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let run = run_design(kind, &model, &results, rev, &settings);
        let _ = tx.send(run);
        ctx.request_repaint();
    });
    state.design.queued = None;
    state.design.job = Some(DesignJob { kind, rx, started: Instant::now() });
    state.status = format!("{}: checking {n} member(s)…", kind.title());
}

/// Removes a design run and its display.
pub fn clear(state: &mut State, kind: DesignKind) {
    *state.design.slot(kind) = None;
    state.design.set_shown(kind, false);
    state.design.rev = next_revision();
    state.status = format!("{} results cleared", kind.title());
}

/// Shows the ratios of `kind` in the model windows.
pub fn show_ratios(state: &mut State, kind: DesignKind) {
    if valid_run(state, kind).is_none() {
        state.status = format!("{}: run the design first", kind.title());
        return;
    }
    state.design.set_shown(kind, true);
    state.design.service.deflection.show = false;
    state.result_view = ResultView::None;
}

/// Per frame: picks up finished runs, starts queued ones and keeps the colours current.
pub fn update(state: &mut State, ctx: &egui::Context) {
    if let Some(kind) = state.design.queued {
        if state.results.is_some() && state.job.is_none() {
            start(state, kind, ctx);
        } else if state.results.is_none() && state.job.is_none() {
            // The analysis failed: nothing to design.
            state.design.queued = None;
        }
    }
    if let Some(job) = &state.design.job {
        match job.rx.try_recv() {
            Ok(run) => {
                let kind = job.kind;
                let started = job.started;
                state.design.job = None;
                let (pass, over, other) = run.counts();
                let mut msg = format!(
                    "{} ({}): {pass} OK, {over} overstressed, {other} not designed, {:.0} ms",
                    kind.title(),
                    run.code,
                    started.elapsed().as_secs_f64() * 1e3
                );
                if let Some((r, f)) = run.max_ratio() {
                    msg.push_str(&format!(", largest ratio {r:.2} ({})", state.model.frames.get(f).map_or("?", |x| x.name.as_str())));
                }
                state.status = msg;
                *state.design.slot(kind) = Some(run);
                state.design.set_shown(kind, true);
                state.design.service.deflection.show = false;
                state.design.rev = next_revision();
                state.result_view = ResultView::None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                state.design.job = None;
                state.status = "The design stopped unexpectedly".into();
            }
        }
    }
    display::update_colors(state);
}

/// Shows the design windows (preferences, combinations, check sheet).
pub fn show_windows(ctx: &egui::Context, state: &mut State) {
    windows::show(ctx, state);
    sheet::show(ctx, state);
    service::show(ctx, state);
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
        state.design.set_shown(kind, on && valid);
    }
    if on {
        state.result_view = ResultView::None;
        state.design.service.deflection.show = false;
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
        let mut on = state.design.shown(kind);
        if ui.checkbox(&mut on, label).on_hover_text(detail.clone()).changed() {
            state.design.set_shown(kind, on);
        }
        ui.label(RichText::new(detail).weak().size(11.0));
    }
    ui.checkbox(&mut state.design.display.labels, "Ratio and steel labels");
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
