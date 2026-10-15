//! Serviceability checks in the workbench: member deflections (L/n limits
//! for live and total load) and storey drift (wind H/n or seismic Cd·δ/Ie),
//! each with an input window, a results table and, for deflections, ratio
//! colours in the model windows.
//!
//! Inputs and results last for the session of the model (they are not
//! written to the model file).

use crate::state::{ResultView, State};
use eframe::egui::{self, Context, DragValue, RichText, Ui};
use keystone_core::*;
use keystone_design::CheckStatus;
use keystone_design::serviceability::{
    DeflectionKind, DeflectionParams, DeflectionSource, DriftCheck, DriftCriterion, DriftParams, MemberDeflection, check_deflections, check_storey_drift,
};
use keystone_io::tables::Table;

/// Deflection check inputs and results.
#[derive(Default)]
pub struct DeflectionWindow {
    pub open: bool,
    pub params: DeflectionParams,
    /// Load kind per result source (`None`: not checked). Filled when the window opens.
    pub sources: Vec<(ResultSource, Option<DeflectionKind>)>,
    /// Horizontal frames only (beams).
    pub beams_only: bool,
    /// Results with the analysis revision they belong to.
    pub results: Option<(u64, Vec<MemberDeflection>)>,
    /// Colour frames by deflection ratio.
    pub show: bool,
    pub rev: u64,
}

/// Storey drift inputs and results.
#[derive(Default)]
pub struct DriftWindow {
    pub open: bool,
    pub seismic: bool,
    pub wind_divisor: f64,
    pub cd: f64,
    pub ie: f64,
    pub allowable: f64,
    pub sources: Vec<(ResultSource, bool)>,
    pub results: Option<(u64, DriftCheck)>,
}

#[derive(Default)]
pub struct ServiceState {
    pub deflection: DeflectionWindow,
    pub drift: DriftWindow,
}

fn pattern_kind(model: &Model, case: CaseId) -> Option<DeflectionKind> {
    let c = model.cases.get(case)?;
    let LoadCaseKind::LinearStatic { loads, .. } = &c.kind else { return None };
    let live = |p: PatternId| model.patterns.get(p).is_some_and(|p| matches!(p.kind, PatternType::Live | PatternType::RoofLive));
    (!loads.is_empty() && loads.iter().all(|l| live(l.pattern))).then_some(DeflectionKind::Live)
}

/// Default deflection sources: live-only static cases as live load,
/// unfactored (all factors 1) linear combinations as total load.
fn default_deflection_sources(model: &Model) -> Vec<(ResultSource, Option<DeflectionKind>)> {
    let mut out: Vec<(ResultSource, Option<DeflectionKind>)> =
        model.cases.iter().filter(|(_, c)| c.is_static()).map(|(id, _)| (ResultSource::Case(id), pattern_kind(model, id))).collect();
    for (id, c) in model.combos.iter() {
        let service = c.kind == ComboType::LinearAdd && !c.items.is_empty() && c.items.iter().all(|i| (i.factor - 1.0).abs() < 1e-9);
        out.push((ResultSource::Combo(id), service.then_some(DeflectionKind::Total)));
    }
    out
}

/// Default drift sources: response spectrum cases, else lateral static cases, else every combination.
fn default_drift_sources(model: &Model) -> (Vec<(ResultSource, bool)>, bool) {
    let rs: Vec<CaseId> = model.cases.iter().filter(|(_, c)| matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. })).map(|(id, _)| id).collect();
    let lateral = |id: CaseId| {
        matches!(&model.cases[id].kind, LoadCaseKind::LinearStatic { loads, .. }
            if loads.iter().any(|l| model.patterns.get(l.pattern).is_some_and(|p| matches!(p.kind, PatternType::Wind | PatternType::Quake))))
    };
    let mut out = Vec::new();
    for (id, _) in model.cases.iter().filter(|(_, c)| c.is_combinable()) {
        out.push((ResultSource::Case(id), if rs.is_empty() { lateral(id) } else { rs.contains(&id) }));
    }
    let none = !out.iter().any(|s| s.1);
    for id in model.combos.ids() {
        out.push((ResultSource::Combo(id), none));
    }
    (out, !rs.is_empty())
}

pub fn open_deflection(state: &mut State) {
    let w = &mut state.design.service.deflection;
    if w.sources.is_empty() || w.sources.iter().any(|(s, _)| !source_exists(&state.model, *s)) {
        w.sources = default_deflection_sources(&state.model);
        w.beams_only = true;
    }
    w.open = true;
}

pub fn open_drift(state: &mut State) {
    let w = &mut state.design.service.drift;
    if w.sources.is_empty() || w.sources.iter().any(|(s, _)| !source_exists(&state.model, *s)) {
        let (sources, seismic) = default_drift_sources(&state.model);
        w.sources = sources;
        w.seismic = seismic;
    }
    if w.wind_divisor <= 0.0 {
        (w.wind_divisor, w.cd, w.ie, w.allowable) = (400.0, 5.5, 1.0, 0.020);
    }
    w.open = true;
}

fn source_exists(model: &Model, s: ResultSource) -> bool {
    match s {
        ResultSource::Case(c) => model.cases.contains(c),
        ResultSource::Combo(c) => model.combos.contains(c),
    }
}

/// Valid deflection results (of the current analysis).
pub fn deflections(state: &State) -> Option<&[MemberDeflection]> {
    state.results.as_ref()?;
    let (rev, r) = state.design.service.deflection.results.as_ref()?;
    (*rev == state.results_rev).then_some(r.as_slice())
}

/// True when the model windows colour frames by deflection ratio.
pub fn deflection_shown(state: &State) -> bool {
    state.result_view == ResultView::None && state.design.service.deflection.show && deflections(state).is_some()
}

/// Runs the deflection check with the window's inputs.
pub fn run_deflection(state: &mut State) {
    let Some(res) = state.results.clone() else {
        state.status = "Deflection check: run the analysis first".into();
        return;
    };
    let w = &state.design.service.deflection;
    let sources: Vec<DeflectionSource> = w.sources.iter().filter_map(|&(source, k)| Some(DeflectionSource { source, kind: k? })).collect();
    if sources.is_empty() {
        state.status = "Deflection check: give at least one case or combination a load kind".into();
        return;
    }
    let model = &state.model;
    let frames: Vec<FrameId> = model
        .frames
        .ids()
        .filter(|&f| {
            if !w.beams_only {
                return true;
            }
            let (a, b) = model.frame_endpoints(f);
            let l = distance(a, b);
            l > 0.0 && (b[2] - a[2]).abs() / l <= 0.174
        })
        .collect();
    let checks = check_deflections(model, &res, &sources, &w.params, Some(&frames));
    let over = checks.iter().filter(|c| c.status == CheckStatus::Overstressed).count();
    let worst = checks.iter().map(|c| c.ratio).fold(0.0, f64::max);
    state.status = format!("Deflection check: {} member(s), {over} over the limit, largest ratio {worst:.2}", checks.len());
    let w = &mut state.design.service.deflection;
    w.results = Some((state.results_rev, checks));
    w.show = true;
    w.rev = crate::state::next_revision();
    state.result_view = ResultView::None;
    // Deflection colours replace the design ratios.
    state.design.display.steel = false;
    state.design.display.concrete = false;
}

pub fn run_drift(state: &mut State) {
    let Some(res) = state.results.clone() else {
        state.status = "Storey drift check: run the analysis first".into();
        return;
    };
    let w = &state.design.service.drift;
    let sources: Vec<ResultSource> = w.sources.iter().filter(|s| s.1).map(|s| s.0).collect();
    if sources.is_empty() {
        state.status = "Storey drift check: select at least one case or combination".into();
        return;
    }
    let params = if w.seismic { DriftParams::seismic(w.cd, w.ie, w.allowable) } else { DriftParams { criterion: DriftCriterion::Wind { limit_divisor: w.wind_divisor }, ..DriftParams::wind() } };
    let check = check_storey_drift(&state.model, &res, &sources, &params);
    let worst = check.governing.and_then(|k| check.storeys.get(k)).map(|s| s.ratio).unwrap_or(0.0);
    state.status = format!("Storey drift check: {} storey result(s), largest utilisation {worst:.2}", check.storeys.len());
    state.design.service.drift.results = Some((state.results_rev, check));
}

fn table_ui(ui: &mut Ui, id: &str, t: &Table, height: f32) {
    egui::ScrollArea::both().id_salt(id).max_height(height).show(ui, |ui| {
        egui::Grid::new(id).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
            for h in &t.headers {
                ui.label(RichText::new(h).strong().size(11.5));
            }
            ui.end_row();
            for r in &t.rows {
                for c in r {
                    let text = RichText::new(c).size(11.5);
                    let text = if c.starts_with("Overstressed") || c.starts_with("Not OK") { text.color(egui::Color32::from_rgb(220, 50, 40)) } else { text };
                    ui.label(text);
                }
                ui.end_row();
            }
        });
    });
}

fn source_label(model: &Model, s: ResultSource) -> String {
    let what = match s {
        ResultSource::Combo(_) => "combination",
        ResultSource::Case(_) => "case",
    };
    format!("{} ({what})", model.source_name(s))
}

pub fn show(ctx: &Context, state: &mut State) {
    deflection_window(ctx, state);
    drift_window(ctx, state);
}

fn deflection_window(ctx: &Context, state: &mut State) {
    if !state.design.service.deflection.open {
        return;
    }
    let units = state.units();
    let mut open = true;
    let mut run = false;
    let valid = deflections(state).is_some();
    let table = deflections(state).map(|d| keystone_io::design_tables::member_deflections(d, &units));
    let model = state.model.clone();
    let w = &mut state.design.service.deflection;
    crate::util::dialog(ctx, "Deflection check").id(egui::Id::unique("design_deflection")).open(&mut open).default_width(640.0).show(ctx, |ui| {
        ui.label(RichText::new("Deflection relative to the member chord (cantilevers: to the tangent at the support), compared with L/n.").weak());
        egui::Grid::new("defl_limits").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            ui.label("Live load limit  L /");
            ui.add(DragValue::new(&mut w.params.live_divisor).range(50.0..=2000.0).speed(5.0));
            ui.end_row();
            ui.label("Total load limit  L /");
            ui.add(DragValue::new(&mut w.params.total_divisor).range(50.0..=2000.0).speed(5.0));
            ui.end_row();
            ui.label("Cantilevers: limit x");
            ui.add(DragValue::new(&mut w.params.cantilever_factor).range(1.0..=4.0).speed(0.1).max_decimals(2));
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut w.params.detect_cantilevers, "Detect cantilevers from supports");
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut w.beams_only, "Horizontal frames only");
            ui.end_row();
        });
        ui.label(RichText::new("Load kind per case or combination (use unfactored service combinations)").strong());
        egui::ScrollArea::vertical().id_salt("defl_sources").max_height(120.0).show(ui, |ui| {
            egui::Grid::new("defl_src").num_columns(2).spacing([12.0, 2.0]).show(ui, |ui| {
                for (src, kind) in w.sources.iter_mut() {
                    ui.label(source_label(&model, *src));
                    ui.horizontal(|ui| {
                        ui.selectable_value(kind, None, "-");
                        ui.selectable_value(kind, Some(DeflectionKind::Live), "Live");
                        ui.selectable_value(kind, Some(DeflectionKind::Total), "Total");
                    });
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            run = ui.button("Check deflections").clicked();
            if valid {
                ui.checkbox(&mut w.show, "Colour members by deflection ratio");
            }
        });
        if let Some(t) = &table {
            ui.separator();
            table_ui(ui, "defl_table", t, 260.0);
        }
    });
    if !open {
        state.design.service.deflection.open = false;
    }
    if run {
        run_deflection(state);
    }
}

fn drift_window(ctx: &Context, state: &mut State) {
    if !state.design.service.drift.open {
        return;
    }
    let units = state.units();
    let mut open = true;
    let mut run = false;
    let table = match (&state.results, &state.design.service.drift.results) {
        (Some(_), Some((rev, c))) if *rev == state.results_rev => Some(keystone_io::design_tables::storey_drifts(c, &units)),
        _ => None,
    };
    let model = state.model.clone();
    let w = &mut state.design.service.drift;
    crate::util::dialog(ctx, "Storey drift check").id(egui::Id::unique("design_drift")).open(&mut open).default_width(700.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.radio_value(&mut w.seismic, false, "Wind (drift / H <= 1/n)");
            ui.radio_value(&mut w.seismic, true, "Seismic (Cd·δ/Ie / H <= allowable)");
        });
        egui::Grid::new("drift_inputs").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            if w.seismic {
                ui.label("Cd");
                ui.add(DragValue::new(&mut w.cd).range(1.0..=8.0).speed(0.05).max_decimals(2));
                ui.end_row();
                ui.label("Ie");
                ui.add(DragValue::new(&mut w.ie).range(1.0..=1.5).speed(0.05).max_decimals(2));
                ui.end_row();
                ui.label("Allowable drift ratio");
                ui.add(DragValue::new(&mut w.allowable).range(0.001..=0.05).speed(0.001).max_decimals(4));
                ui.end_row();
            } else {
                ui.label("H /");
                ui.add(DragValue::new(&mut w.wind_divisor).range(50.0..=2000.0).speed(5.0));
                ui.end_row();
            }
        });
        ui.label(RichText::new("Cases and combinations").strong());
        egui::ScrollArea::vertical().id_salt("drift_sources").max_height(120.0).show(ui, |ui| {
            for (src, on) in w.sources.iter_mut() {
                ui.checkbox(on, source_label(&model, *src));
            }
        });
        run = ui.button("Check storey drift").clicked();
        if let Some(t) = &table {
            ui.separator();
            table_ui(ui, "drift_table", t, 260.0);
        }
    });
    if !open {
        state.design.service.drift.open = false;
    }
    if run {
        run_drift(state);
    }
}
