//! Serviceability checks in the workbench: member deflections (L/n limits
//! for live and total load) and storey drift (wind H/n or seismic Cd·δ/Ie),
//! each with an input window, a results table and, for deflections, ratio
//! colours in the model windows.
//!
//! The inputs are saved with the model (`DesignSettings::service`); results
//! last for the session.

use crate::state::{ResultView, State};
use eframe::egui::{self, Context, DragValue, RichText, Ui};
use keystone_core::*;
use keystone_design::CheckStatus;
use keystone_design::common::serviceability::settings::{DeflectionInputs, DriftInputs, run_deflection_check, run_drift_check};
use keystone_design::common::serviceability::{DeflectionKind, DeflectionParams, DriftCheck, MemberDeflection};
use keystone_io::tables::results::Table;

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
    /// Colour the columns of each storey by its drift utilisation.
    pub show: bool,
    pub rev: u64,
}

#[derive(Default)]
pub struct ServiceState {
    pub deflection: DeflectionWindow,
    pub drift: DriftWindow,
}

impl DeflectionWindow {
    /// The window's inputs as saved with the model.
    pub fn inputs(&self) -> DeflectionInputs {
        DeflectionInputs {
            live_divisor: self.params.live_divisor,
            total_divisor: self.params.total_divisor,
            cantilever_factor: self.params.cantilever_factor,
            detect_cantilevers: self.params.detect_cantilevers,
            beams_only: self.beams_only,
            sources: self.sources.clone(),
        }
    }

    fn apply(&mut self, i: &DeflectionInputs) {
        self.params = i.params();
        self.beams_only = i.beams_only;
        self.sources = i.sources.clone();
    }
}

impl DriftWindow {
    /// The window's inputs as saved with the model.
    pub fn inputs(&self) -> DriftInputs {
        DriftInputs { seismic: self.seismic, wind_divisor: self.wind_divisor, cd: self.cd, ie: self.ie, allowable: self.allowable, sources: self.sources.clone() }
    }

    fn apply(&mut self, i: &DriftInputs) {
        (self.seismic, self.wind_divisor, self.cd, self.ie, self.allowable) = (i.seismic, i.wind_divisor, i.cd, i.ie, i.allowable);
        self.sources = i.sources.clone();
    }
}

/// Stores the window inputs in the design settings; marks the model changed when they differ.
fn save_inputs(state: &mut State) {
    let d = state.design.service.deflection.inputs();
    let r = state.design.service.drift.inputs();
    let svc = &mut state.design.settings.service;
    let mut changed = false;
    if !state.design.service.deflection.sources.is_empty() && svc.deflection.as_ref() != Some(&d) {
        svc.deflection = Some(d);
        changed = true;
    }
    if !state.design.service.drift.sources.is_empty() && svc.drift.as_ref() != Some(&r) {
        svc.drift = Some(r);
        changed = true;
    }
    if changed {
        state.dirty = true;
    }
}

pub fn open_deflection(state: &mut State) {
    let inputs = state.design.settings.service.deflection_or_default(&state.model);
    let w = &mut state.design.service.deflection;
    w.apply(&inputs);
    w.open = true;
}

pub fn open_drift(state: &mut State) {
    let inputs = state.design.settings.service.drift_or_default(&state.model);
    let w = &mut state.design.service.drift;
    w.apply(&inputs);
    w.open = true;
}

/// Valid deflection results (of the current analysis).
pub fn deflections(state: &State) -> Option<&[MemberDeflection]> {
    state.results.as_ref()?;
    let (rev, r) = state.design.service.deflection.results.as_ref()?;
    (*rev == state.results_rev).then_some(r.as_slice())
}

/// Valid storey drift results (of the current analysis).
pub fn drift_check(state: &State) -> Option<&DriftCheck> {
    state.results.as_ref()?;
    let (rev, c) = state.design.service.drift.results.as_ref()?;
    (*rev == state.results_rev).then_some(c)
}

/// True when the model windows colour columns by storey drift utilisation.
pub fn drift_shown(state: &State) -> bool {
    state.result_view == ResultView::None && state.design.service.drift.show && drift_check(state).is_some()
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
    save_inputs(state);
    let inputs = state.design.service.deflection.inputs();
    let checks = match run_deflection_check(&state.model, &res, &inputs) {
        Ok(c) => c,
        Err(e) => {
            state.status = format!("Deflection check: {e}");
            return;
        }
    };
    let over = checks.iter().filter(|c| c.status == CheckStatus::Overstressed).count();
    let worst = checks.iter().map(|c| c.ratio).fold(0.0, f64::max);
    state.status = format!("Deflection check: {} member(s), {over} over the limit, largest ratio {worst:.2}", checks.len());
    let w = &mut state.design.service.deflection;
    w.results = Some((state.results_rev, checks));
    w.show = true;
    w.rev = crate::state::next_revision();
    state.design.service.drift.show = false;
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
    save_inputs(state);
    let inputs = state.design.service.drift.inputs();
    let check = match run_drift_check(&state.model, &res, &inputs) {
        Ok(c) => c,
        Err(e) => {
            state.status = format!("Storey drift check: {e}");
            return;
        }
    };
    let worst = check.governing.and_then(|k| check.storeys.get(k)).map(|s| s.ratio).unwrap_or(0.0);
    state.status = format!("Storey drift check: {} storey result(s), largest utilisation {worst:.2}", check.storeys.len());
    let d = &mut state.design.service.drift;
    d.results = Some((state.results_rev, check));
    d.show = true;
    d.rev = crate::state::next_revision();
    state.design.service.deflection.show = false;
    state.result_view = ResultView::None;
    // Drift colours replace the design ratios.
    state.design.display.steel = false;
    state.design.display.concrete = false;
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
    let table = deflections(state).map(|d| keystone_io::tables::design::member_deflections(d, &units));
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
    save_inputs(state);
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
        (Some(_), Some((rev, c))) if *rev == state.results_rev => Some(keystone_io::tables::design::storey_drifts(c, &units)),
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
        ui.horizontal(|ui| {
            run = ui.button("Check storey drift").clicked();
            if table.is_some() {
                ui.checkbox(&mut w.show, "Colour columns by drift ratio");
            }
        });
        if let Some(t) = &table {
            ui.separator();
            table_ui(ui, "drift_table", t, 260.0);
        }
    });
    if !open {
        state.design.service.drift.open = false;
    }
    save_inputs(state);
    if run {
        run_drift(state);
    }
}
