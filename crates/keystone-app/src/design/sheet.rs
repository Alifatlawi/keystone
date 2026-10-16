//! The member check sheet: the calculation record (trace) of a member's
//! design check, rendered with headings, formulas, substituted values in
//! display units and pass/fail results, plus a plain-text copy.

use super::{DesignKind, DesignRun, MemberRow, RowKind, RunOutput, row_of, steel_code_label, summary, valid_run};
use crate::state::State;
use eframe::egui::{self, Color32, Context, RichText, Ui};
use keystone_core::*;
use keystone_design::common::trace::{CheckTrace, TraceStep, TraceUnit, TraceValue, substitute, symbolic};
use keystone_design::ConcreteResults;
use keystone_design::{CheckStatus, ClauseRef, CodeEdition, EnvelopeSide, SteelCheckResults};
use keystone_design::common::member_sets;
use keystone_solver::AnalysisResults;

/// Summary lines above the calculation record.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Header {
    pub rows: Vec<(String, String)>,
    pub status: Option<CheckStatus>,
}

/// Display factor (SI per display unit) and label of a traced quantity.
pub fn unit_of(unit: TraceUnit, units: &UnitSystem) -> (f64, String) {
    let q = |q: Quantity| (q.si_per_unit(units), q.label(units));
    let l = units.length.to_si();
    let ll = units.length.label();
    match unit {
        TraceUnit::Dimensionless => (1.0, String::new()),
        TraceUnit::Length => q(Quantity::Length),
        TraceUnit::Area => q(Quantity::SectionArea),
        TraceUnit::SectionModulus => q(Quantity::SectionModulus),
        TraceUnit::Inertia => q(Quantity::Inertia),
        TraceUnit::Warping => q(Quantity::WarpingConstant),
        TraceUnit::Force => q(Quantity::Force),
        TraceUnit::Moment => q(Quantity::Moment),
        TraceUnit::Stress => q(Quantity::Stress),
        TraceUnit::ForcePerLength => q(Quantity::ForcePerLength),
        TraceUnit::AreaPerLength => {
            // cm²/m and in²/ft (or in²/in); mm²/mm with millimetre lengths.
            let sp = match units.length {
                keystone_core::units::LengthUnit::Mm | keystone_core::units::LengthUnit::Cm => units.length,
                _ => units.section_property_unit(),
            };
            (sp.to_si().powi(2) / l, format!("{}²/{ll}", sp.label()))
        }
    }
}

/// A number with four significant digits, never in exponent notation.
pub fn fmt_value(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v.is_infinite() { if v > 0.0 { "inf".into() } else { "-inf".into() } } else { "0".into() };
    }
    let a = v.abs();
    if (1e-3..1e7).contains(&a) {
        let decimals = (3 - a.log10().floor() as i32).clamp(0, 6) as usize;
        format!("{v:.decimals$}")
    } else {
        keystone_core::units::fmt_sig(v, 4)
    }
}

/// A value in display units with its unit label.
pub fn fmt_quantity(v: f64, unit: TraceUnit, units: &UnitSystem) -> String {
    let (f, label) = unit_of(unit, units);
    let d = v / f;
    // Forces, moments and stresses at round-off level read as 0.
    let force_like = matches!(unit, TraceUnit::Force | TraceUnit::Moment | TraceUnit::Stress | TraceUnit::ForcePerLength);
    let d = if force_like && d.abs() < keystone_io::tables::results::FORCE_NOISE_ABS { 0.0 } else { d };
    let n = fmt_value(d);
    if label.is_empty() { n } else { format!("{n} {label}") }
}

fn input_text(i: &TraceValue, units: &UnitSystem) -> String {
    fmt_quantity(i.value, i.unit, units)
}

/// Fills the placeholders of an expression with values in display units. A
/// value with a unit (or a negative one) followed by a power (`²`, `³`, `^`)
/// is bracketed: `{d}²` becomes `(540 mm)²`.
pub fn substitute_display(expression: &str, inputs: &[TraceValue], units: &UnitSystem) -> String {
    // Each placeholder becomes a marker so the text after it is known.
    let marked = substitute(expression, inputs, |i| format!("\u{1}{}\u{2}", input_text(i, units)));
    let mut out = String::with_capacity(marked.len());
    let mut rest = marked.as_str();
    while let Some(a) = rest.find('\u{1}') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        let b = after.find('\u{2}').unwrap_or(after.len());
        let value = &after[..b];
        rest = after.get(b + 1..).unwrap_or("");
        let power = rest.starts_with(['²', '³', '^', '⁴']);
        if power && (value.contains(' ') || value.starts_with('-')) {
            out.push_str(&format!("({value})"));
        } else {
            out.push_str(value);
        }
    }
    out.push_str(rest);
    // Products of values with units read better spaced.
    out.replace(" · ", "·").replace('·', " · ")
}

/// One rendered line of a step (shared by the window and the text copy).
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Heading(String),
    /// Title and clause of a step.
    Title(String, String),
    Formula(String),
    Result(String),
    Check { text: String, passed: bool },
    Note(String),
}

/// The lines of a trace in display units.
pub fn lines(trace: &CheckTrace, units: &UnitSystem) -> Vec<Line> {
    let mut out = Vec::new();
    for sec in &trace.sections {
        out.push(Line::Heading(sec.heading.clone()));
        for step in &sec.steps {
            match step {
                TraceStep::Value { clause, title, symbol, expression, inputs, value, unit } => {
                    out.push(Line::Title(title.clone(), clause.clone()));
                    let sym = symbolic(expression);
                    let result = fmt_quantity(*value, *unit, units);
                    // A bare pass-through ("{X}") or an empty formula needs no substitution line.
                    let trivial = expression.trim().is_empty() || (inputs.len() == 1 && expression.trim() == format!("{{{}}}", inputs[0].symbol));
                    if trivial {
                        out.push(Line::Result(format!("{symbol} = {result}")));
                    } else {
                        out.push(Line::Formula(format!("{symbol} = {sym}")));
                        if !inputs.is_empty() {
                            out.push(Line::Formula(format!("   = {}", substitute_display(expression, inputs, units))));
                        }
                        out.push(Line::Result(format!("   = {result}")));
                    }
                }
                TraceStep::Check { clause, title, symbol, value, limit, comparison, passed } => {
                    out.push(Line::Title(title.clone(), clause.clone()));
                    out.push(Line::Check {
                        text: format!("{symbol} = {} {} {}   {}", fmt_value(*value), comparison.symbol(), fmt_value(*limit), if *passed { "OK" } else { "NOT OK" }),
                        passed: *passed,
                    });
                }
                TraceStep::Note(text) => out.push(Line::Note(text.clone())),
            }
        }
    }
    out
}

/// Plain text of the header and the trace (Copy as text).
pub fn plain_text(title: &str, header: &[(String, String)], body: &[Line]) -> String {
    let mut s = format!("{title}\n");
    let w = header.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    for (k, v) in header {
        s.push_str(&format!("{k:<w$}  {v}\n"));
    }
    for l in body {
        match l {
            Line::Heading(h) => s.push_str(&format!("\n{h}\n{}\n", "-".repeat(h.chars().count().max(3)))),
            Line::Title(t, c) if c.is_empty() => s.push_str(&format!("{t}\n")),
            Line::Title(t, c) => s.push_str(&format!("{t}  [{c}]\n")),
            Line::Formula(f) | Line::Result(f) => s.push_str(&format!("    {f}\n")),
            Line::Check { text, .. } => s.push_str(&format!("    {text}\n")),
            Line::Note(n) => s.push_str(&format!("  ({n})\n")),
        }
    }
    s
}

/// Re-runs the design of one member for one result source.
pub(crate) fn run_member(kind: DesignKind, model: &Model, results: &AnalysisResults, rev: u64, settings: &keystone_design::DesignSettings, frame: FrameId, source: ResultSource) -> DesignRun {
    let sources = vec![source];
    let output = match kind {
        // A frame of a member set is checked with its whole set.
        DesignKind::Steel => RunOutput::Steel(keystone_design::check_steel_frame(model, frame, results, &sources, &settings.steel)),
        DesignKind::Concrete => {
            RunOutput::Concrete(keystone_design::design_concrete_frame(model, frame, results, &sources, settings.concrete_edition(), &settings.concrete))
        }
    };
    let rows = match &output {
        RunOutput::Steel(c) => super::steel_rows(c),
        RunOutput::Concrete(d) => super::concrete_rows(d, settings),
    };
    let code = match kind {
        DesignKind::Steel => steel_code_label(settings),
        DesignKind::Concrete => settings.concrete_code.label().to_string(),
    };
    // (`DesignRun::new` adds the full standard label from the settings.)
    DesignRun::new(kind, rev, settings.clone(), sources, code, output, rows, 0.0)
}

/// The detailed trace of a member, or a summary built from its check results.
/// `results` are those the run used (a run without kept records rebuilds the
/// record of the member from them).
pub(crate) fn trace_of(model: &Model, results: Option<&AnalysisResults>, run: &DesignRun, frame: FrameId) -> Option<(CheckTrace, bool)> {
    if let Some(t) = results.and_then(|r| run.trace(model, r, frame)) {
        return Some((t.into_owned(), true));
    }
    // Names of an envelope run's combinations are in its own model.
    let model = run.envelope.as_ref().map_or(model, |e| &e.model);
    let k = run.rows.iter().position(|r| r.frame == frame)?;
    let t = match &run.output {
        // AISC 360 results of either edition; the run's settings name it.
        RunOutput::Steel(SteelCheckResults::Aisc360_16(v)) => summary::aisc(model, v.get(k)?, run.settings.steel_standard().edition),
        RunOutput::Steel(SteelCheckResults::En1993_1_1(v)) => summary::ec3(model, v.get(k)?),
        RunOutput::Concrete(ConcreteResults::Aci318_19(v)) => summary::concrete(model, v.get(k)?),
        RunOutput::Concrete(ConcreteResults::En1992_1_1(v)) => summary::ec2(model, v.get(k)?),
    }?;
    Some((t, false))
}

/// Name of a result source of the run of `kind` (an envelope run names its
/// own envelope combinations).
fn source_label(state: &State, kind: DesignKind, s: ResultSource) -> String {
    match valid_run(state, kind) {
        Some(run) => run.source_name(&state.model, s).to_string(),
        None => state.model.source_name(s).to_string(),
    }
}

/// The calculation record of a designed frame from the current runs, and
/// whether it is the engine's detailed trace (otherwise a summary).
pub fn record(state: &State, frame: FrameId) -> Option<(CheckTrace, bool)> {
    let (run, _) = row_of(state, frame)?;
    trace_of(&state.model, state.results.as_deref(), run, frame)
}

/// Summary rows of a member.
pub(crate) fn header(state: &State, run: &DesignRun, row: &MemberRow) -> Header {
    let m = &state.model;
    let u = state.units();
    let mut rows = vec![("Member".to_string(), format!("{} ({})", row.frame_name, row.kind.label()))];
    if let Some(set) = designed_set(m, run.kind, row.frame) {
        let names: Vec<&str> = set.frames.iter().map(|&f| m.frames.name_of(f)).collect();
        let len = fmt_value(u.to_display(Quantity::Length, set.layout.length));
        rows.push(("Member set".into(), format!("{} (frames {}; L = {len} {})", set.name, names.join(", "), u.length.label())));
    }
    rows.extend([
        ("Section".into(), row.section_name.clone()),
        ("Design code".into(), run.standard.clone()),
        ("Status".into(), row.status.label().to_string()),
    ]);
    if let Some(r) = row.ratio {
        rows.push(("Demand/capacity".into(), format!("{r:.3}")));
    }
    if row.kind == RowKind::ConcreteBeam {
        let (_, unit) = super::display::rebar_area(&u, 0.0);
        let f = |v: Option<f64>| super::display::fmt_rebar(&u, v.unwrap_or(0.0));
        rows.push(("Required As top / bottom".into(), format!("{} / {} {unit}", f(row.as_top), f(row.as_bottom))));
        if let Some(av) = row.av_s {
            let (v, unit) = super::display::rebar_area_per_length(&u, av);
            rows.push(("Required Av/s".into(), format!("{} {unit}", fmt_value(v))));
        }
        if let Some([top, bottom, av]) = row.provided {
            rows.push(("Provided As top / bottom".into(), format!("{} / {} {unit}", f(Some(top)), f(Some(bottom)))));
            let (v, unit) = super::display::rebar_area_per_length(&u, av);
            rows.push(("Provided Av/s".into(), format!("{} {unit}", fmt_value(v))));
        }
    }
    if let Some(rho) = row.rho {
        rows.push(("Steel ratio ρg".into(), format!("{:.2} %", rho * 100.0)));
    }
    if let Some(src) = row.source {
        rows.push(("Combination".into(), run.source_name(m, src).to_string()));
    }
    if let Some(x) = row.station {
        rows.push(("Station".into(), format!("{} {}", fmt_value(u.to_display(Quantity::Length, x)), u.length.label())));
    }
    if !row.governing.is_empty() {
        rows.push(("Governing".into(), row.governing.clone()));
    }
    if let Some(reason) = row.reason() {
        rows.push(("Reason".into(), reason.to_string()));
    }
    Header { rows, status: Some(row.status.clone()) }
}

/// The member set a frame is designed with (steel design of a valid set).
pub(crate) fn designed_set(model: &Model, kind: DesignKind, frame: FrameId) -> Option<member_sets::SetMember> {
    if kind != DesignKind::Steel {
        return None;
    }
    member_sets::set_member_of(model, frame)?.ok()
}

/// Opens the check sheet of a frame.
pub fn open(state: &mut State, frame: FrameId) {
    state.design_ui.sheet.frame = Some(frame);
    state.design_ui.sheet.source = None;
    state.design_ui.sheet.station = None;
    state.design_ui.sheet.cache = None;
}

fn status_color(ui: &Ui, s: &CheckStatus) -> Color32 {
    match s {
        CheckStatus::Pass => Color32::from_rgb(40, 160, 70),
        CheckStatus::Overstressed => Color32::from_rgb(220, 50, 40),
        _ => ui.visuals().weak_text_color(),
    }
}

/// Draws the lines of a record. With the `edition` of the record the clause
/// tags show their full reference on hover ("AISC 360-16 F2-1").
pub fn render(ui: &mut Ui, body: &[Line], edition: Option<CodeEdition>) {
    let pass = Color32::from_rgb(40, 160, 70);
    let fail = Color32::from_rgb(220, 50, 40);
    for l in body {
        match l {
            Line::Heading(h) => {
                ui.add_space(8.0);
                ui.label(RichText::new(h).strong().size(14.0));
                ui.separator();
            }
            Line::Title(t, c) => {
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t).strong());
                    if !c.is_empty() {
                        let tag = ui.label(RichText::new(format!("[{c}]")).weak().size(11.5));
                        if let Some(edition) = edition {
                            tag.on_hover_text(ClauseRef { edition, clause: c }.to_string());
                        }
                    }
                });
            }
            Line::Formula(f) => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(f).monospace());
                });
            }
            Line::Result(f) => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(f).monospace().strong());
                });
            }
            Line::Check { text, passed } => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(text).monospace().strong().color(if *passed { pass } else { fail }));
                });
            }
            Line::Note(n) => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(n).italics().weak());
                });
            }
        }
    }
}

/// The check sheet window.
pub fn show(ctx: &Context, state: &mut State) {
    let Some(frame) = state.design_ui.sheet.frame else { return };
    if !state.model.frames.contains(frame) {
        state.design_ui.sheet.frame = None;
        return;
    }
    let mut name = state.model.frames[frame].name.clone();
    let kind = row_of(state, frame).map(|(r, _)| r.kind);
    if let Some(set) = kind.and_then(|k| designed_set(&state.model, k, frame)) {
        name = format!("{name} (member set {})", set.name);
    }
    let mut open = true;
    crate::util::dialog(ctx, format!("Check sheet - frame {name}"))
        .id(egui::Id::unique("design_check_sheet"))
        .open(&mut open)
        .default_size([560.0, 640.0])
        .resizable(true)
        .show(ctx, |ui| sheet_ui(ui, state, frame));
    if !open {
        state.design_ui.sheet.frame = None;
    }
}

fn sheet_ui(ui: &mut Ui, state: &mut State, frame: FrameId) {
    let Some((kind, base_row)) = row_of(state, frame).map(|(r, row)| (r.kind, row.clone())) else {
        ui.label(RichText::new("No design results for this member. Run the steel or concrete design (Design menu) after the analysis.").weak());
        return;
    };
    let Some(sources) = valid_run(state, kind).map(|r| r.sources.clone()) else { return };
    let units = state.units();
    // Combination picker: the governing one, or any design combination re-traced on demand.
    let mut source = state.design_ui.sheet.source;
    ui.horizontal(|ui| {
        ui.label("Combination");
        let governing = base_row.source.map(|s| format!("Governing ({})", source_label(state, kind, s))).unwrap_or_else(|| "Governing".into());
        let shown = source.map(|s| source_label(state, kind, s).to_string()).unwrap_or(governing.clone());
        egui::ComboBox::from_id_salt("sheet_combo").selected_text(shown).width(200.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut source, None, governing);
            for s in &sources {
                ui.selectable_value(&mut source, Some(*s), source_label(state, kind, *s));
            }
        });
    });
    if source != state.design_ui.sheet.source {
        state.design_ui.sheet.source = source;
        state.design_ui.sheet.station = None;
    }
    // Station picker: any output station (and envelope side) of the combination,
    // traced on demand where the code's engine provides it.
    let at_station = supports_station_traces(state, kind);
    let picked_source = source.or(base_row.source);
    let stations = match (valid_run(state, kind), &state.results, picked_source) {
        (Some(run), Some(res), Some(src)) if at_station => {
            let (m, res) = run.basis(&state.model, res);
            station_choices(m, kind, res, src, frame)
        }
        _ => Vec::new(),
    };
    let mut station = state.design_ui.sheet.station.filter(|s| stations.iter().any(|c| c.0 == *s));
    ui.horizontal(|ui| {
        ui.label("Station");
        let fmt_x = |x: f64| format!("x = {} {}", fmt_value(units.to_display(Quantity::Length, x)), units.length.label());
        let governing = match (source, base_row.station) {
            (None, Some(x)) => format!("Governing ({})", fmt_x(x)),
            _ => "Governing".into(),
        };
        let label_of = |c: &((EnvelopeSide, usize), f64, bool)| {
            let side = match (c.2, c.0.0) {
                (false, _) => "",
                (true, EnvelopeSide::Max) => " (max)",
                (true, EnvelopeSide::Min) => " (min)",
            };
            format!("{}{side}", fmt_x(c.1))
        };
        let shown = station.and_then(|st| stations.iter().find(|c| c.0 == st)).map(label_of).unwrap_or(governing.clone());
        ui.add_enabled_ui(at_station, |ui| {
            egui::ComboBox::from_id_salt("sheet_station").selected_text(shown).width(200.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut station, None, governing);
                for c in &stations {
                    ui.selectable_value(&mut station, Some(c.0), label_of(c));
                }
            });
        })
        .response
        .on_hover_text("Trace the check at any output station of the combination");
    });
    state.design_ui.sheet.station = station;
    if let (Some(st), Some(src)) = (station, picked_source) {
        let x = stations.iter().find(|c| c.0 == st).map_or(0.0, |c| c.1);
        let trace = station_trace(state, kind, frame, src, st);
        let mut rows: Vec<(String, String)> = Vec::new();
        if let Some(run) = valid_run(state, kind) {
            rows = header(state, run, &base_row).rows;
        }
        rows.retain(|(k, _)| k != "Combination" && k != "Station" && k != "Governing" && k != "Status" && k != "Demand/capacity");
        rows.push(("Combination".into(), source_label(state, kind, src)));
        rows.push(("Station".into(), format!("{} {}", fmt_value(units.to_display(Quantity::Length, x)), units.length.label())));
        let status = trace.as_ref().map(|t| if t.all_passed() { CheckStatus::Pass } else { CheckStatus::Overstressed });
        if let Some(st) = &status {
            rows.push(("Status".into(), format!("{} (at this station)", st.label())));
        }
        if draw_sheet(ui, state, frame, &rows, status, trace.map(|t| (t, true)), kind) {
            super::interaction::open(state, frame);
        }
        return;
    }
    // The record of the governing point (rebuilt from the run when it kept
    // none), or of the member re-run for the chosen combination; cached until
    // something changes.
    let key = (frame, source, state.results_rev, state.design.rev);
    if state.design_ui.sheet.cache.as_ref().is_none_or(|c| c.0 != key) {
        let Some(results) = state.results.clone() else { return };
        let Some(run) = valid_run(state, kind) else { return };
        let (trace, hdr) = match source {
            None => (trace_of(&state.model, Some(&results), run, frame), header(state, run, &base_row)),
            Some(src) => {
                let settings = run.settings.clone();
                let (m, res) = run.basis(&state.model, &results);
                let mut r = run_member(kind, m, res, state.results_rev, &settings, frame, src);
                r.envelope = run.envelope.clone();
                let hdr = r.row(frame).map(|row| header(state, &r, row)).unwrap_or_default();
                (trace_of(&state.model, Some(&results), &r, frame), hdr)
            }
        };
        state.design_ui.sheet.cache = Some((key, trace, hdr));
    }
    let (_, trace, hdr) = state.design_ui.sheet.cache.clone().expect("cached sheet");
    let (rows, status) = match source {
        // The governing header follows the display units and the run as they are now.
        None => match valid_run(state, kind) {
            Some(run) => {
                let h = header(state, run, &base_row);
                (h.rows, h.status)
            }
            None => return,
        },
        Some(_) => (hdr.rows, hdr.status),
    };
    if draw_sheet(ui, state, frame, &rows, status, trace, kind) {
        super::interaction::open(state, frame);
    }
}

/// True when the design code's engine can trace any station on demand.
fn supports_station_traces(state: &State, kind: DesignKind) -> bool {
    match kind {
        DesignKind::Concrete | DesignKind::Steel => valid_run(state, kind).is_some(),
    }
}

/// Output stations of a frame for a source: ((side, index), x, is envelope).
/// A frame designed with its member set has the stations of the whole set.
fn station_choices(model: &Model, kind: DesignKind, res: &AnalysisResults, src: ResultSource, frame: FrameId) -> Vec<((EnvelopeSide, usize), f64, bool)> {
    if kind == DesignKind::Steel {
        let mut out = Vec::new();
        for side in [EnvelopeSide::Max, EnvelopeSide::Min] {
            let Some((fr, envelope)) = member_sets::steel_frame_result(model, frame, res, src, side) else { continue };
            out.extend(fr.stations.iter().enumerate().map(|(k, &x)| ((side, k), x, envelope)));
            if !envelope {
                break;
            }
        }
        return out;
    }
    let Some((max, min)) = res.envelope(src) else { return Vec::new() };
    let envelope = !std::ptr::eq(max, min);
    let sides: &[(EnvelopeSide, &keystone_solver::StaticResult)] = if envelope { &[(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)] } else { &[(EnvelopeSide::Max, max)] };
    let mut out = Vec::new();
    for (side, r) in sides {
        if let Some(fr) = r.frames.get(&frame) {
            out.extend(fr.stations.iter().enumerate().map(|(k, &x)| ((*side, k), x, envelope)));
        }
    }
    out
}

/// The engine's trace at one station.
fn station_trace(state: &State, kind: DesignKind, frame: FrameId, src: ResultSource, (side, k): (EnvelopeSide, usize)) -> Option<CheckTrace> {
    let res = state.results.as_ref()?;
    let run = valid_run(state, kind)?;
    let (m, res) = run.basis(&state.model, res);
    match kind {
        DesignKind::Steel => member_sets::trace_steel_at(m, frame, res, src, side, k, &run.settings.steel),
        DesignKind::Concrete => {
            keystone_design::trace_concrete_frame_at(m, frame, res, src, side, k, run.settings.concrete_edition(), &run.settings.concrete)
        }
    }
}

fn name_of(state: &State, frame: FrameId) -> String {
    state.model.frames.get(frame).map(|f| f.name.clone()).unwrap_or_default()
}

/// Draws the header, buttons and record; true when the interaction diagram was asked for.
fn draw_sheet(ui: &mut Ui, state: &State, frame: FrameId, rows: &[(String, String)], status: Option<CheckStatus>, trace: Option<(CheckTrace, bool)>, kind: DesignKind) -> bool {
    let name = &name_of(state, frame);
    let units = state.units();
    let mut diagram = false;
    egui::Grid::new("sheet_header").num_columns(2).striped(true).spacing([16.0, 3.0]).show(ui, |ui| {
        for (k, v) in rows {
            ui.label(RichText::new(k).weak());
            if k == "Status" {
                let c = status.as_ref().map(|s| status_color(ui, s)).unwrap_or(ui.visuals().text_color());
                ui.label(RichText::new(v).strong().color(c));
            } else {
                ui.label(v);
            }
            ui.end_row();
        }
    });
    let body = trace.as_ref().map(|(t, _)| lines(t, &units)).unwrap_or_default();
    ui.horizontal(|ui| {
        let title = trace.as_ref().map(|(t, _)| t.title.clone()).unwrap_or_else(|| format!("{} - frame {name}", kind.title()));
        if ui.button("Copy as text").on_hover_text("Copy the check sheet to the clipboard as plain text").clicked() {
            ui.ctx().copy_text(plain_text(&title, rows, &body));
        }
        if kind == DesignKind::Concrete && super::interaction::available(state, frame) {
            diagram = ui
                .button("Interaction diagram…")
                .on_hover_text("Plot the column's P–M design strength curve with the demands of every design combination")
                .clicked();
        }
        match &trace {
            Some((_, true)) => ui.label(RichText::new("Detailed calculation record").weak()),
            Some((_, false)) => ui.label(RichText::new("Summary of the governing check").weak()),
            None => ui.label(RichText::new("No calculation record").weak()),
        };
    });
    ui.separator();
    match &trace {
        Some((t, _)) => {
            ui.label(RichText::new(&t.title).strong());
            egui::ScrollArea::vertical().id_salt("sheet_scroll").auto_shrink([false, false]).show(ui, |ui| render(ui, &body, t.edition));
        }
        None => {
            let why = match status {
                Some(CheckStatus::NotSupported(r)) => format!("The member is outside the scope of the design code implementation: {r}."),
                Some(CheckStatus::NoResults) => "The design combinations have no results for this member.".into(),
                _ => "The check engine returned no calculation record for this member.".into(),
            };
            ui.label(RichText::new(why).italics().weak());
        }
    }
    diagram
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_design::common::trace::Comparison;

    #[test]
    fn values_are_formatted_in_display_units() {
        let u = UnitSystem::KN_M_C;
        assert_eq!(fmt_quantity(424_400.0, TraceUnit::Moment, &u), "424.4 kN-m");
        assert_eq!(fmt_quantity(0.83214, TraceUnit::Dimensionless, &u), "0.8321");
        assert_eq!(fmt_quantity(1.0e-6, TraceUnit::Warping, &u), "1000000 cm^6");
        assert_eq!(fmt_quantity(5.0e-4, TraceUnit::AreaPerLength, &u), "5.000 cm²/m");
        assert_eq!(fmt_quantity(5.38e-3, TraceUnit::Area, &u), "53.80 cm²");
        assert_eq!(fmt_value(1.5e-7), "0.00000015");
        let mm = UnitSystem::N_MM_C;
        assert_eq!(fmt_quantity(345.0e6, TraceUnit::Stress, &mm), "345.0 N/mm²");
        assert_eq!(fmt_quantity(0.5e-3, TraceUnit::AreaPerLength, &mm), "0.5000 mm²/mm");
        assert_eq!(fmt_value(0.0), "0");
        // Stresses in engineering units; force noise reads as 0.
        assert_eq!(fmt_quantity(355.0e6, TraceUnit::Stress, &u), "355.0 MPa");
        assert_eq!(fmt_quantity(210.0e9, TraceUnit::Stress, &u), "210000 MPa");
        assert_eq!(fmt_quantity(344.737_9e6, TraceUnit::Stress, &UnitSystem::KIP_IN_F), "50.00 ksi");
        assert_eq!(fmt_quantity(-2.9e-7, TraceUnit::Force, &u), "0 kN");
    }

    #[test]
    fn powers_of_values_with_units_are_bracketed() {
        let mm = UnitSystem::N_MM_C;
        let inputs = [
            TraceValue { symbol: "d".into(), value: 0.54, unit: TraceUnit::Length },
            TraceValue { symbol: "k".into(), value: 2.0, unit: TraceUnit::Dimensionless },
            TraceValue { symbol: "n".into(), value: -0.5, unit: TraceUnit::Dimensionless },
        ];
        assert_eq!(substitute_display("{b}·{d}²/4", &inputs, &mm), "b · (540.0 mm)²/4");
        assert_eq!(substitute_display("{k}² + {n}^2 + √({d})", &inputs, &mm), "2.000² + (-0.5000)^2 + √(540.0 mm)");
        assert_eq!(substitute_display("{d}", &inputs, &mm), "540.0 mm");
    }

    #[test]
    fn trace_lines_and_text() {
        let mut t = CheckTrace::new("Sheet");
        let s = t.section("Flexure");
        s.value("F2-1", "Plastic moment", "Mn", "{Fy}·{Zx}", &[("Fy", 345e6, TraceUnit::Stress), ("Zx", 1.23e-3, TraceUnit::SectionModulus)], 424.35e3, TraceUnit::Moment);
        s.value("", "Length", "L", "{L}", &[("L", 6.0, TraceUnit::Length)], 6.0, TraceUnit::Length);
        s.check("H1-1b", "Interaction", "ratio", 1.2, Comparison::LessOrEqual, 1.0);
        s.note("Second-order effects from the analysis");
        let l = lines(&t, &UnitSystem::KN_M_C);
        assert_eq!(l[0], Line::Heading("Flexure".into()));
        assert_eq!(l[2], Line::Formula("Mn = Fy·Zx".into()));
        assert_eq!(l[3], Line::Formula("   = 345.0 MPa · 1230 cm³".into()));
        assert_eq!(l[4], Line::Result("   = 424.4 kN-m".into()));
        assert_eq!(l[6], Line::Result("L = 6.000 m".into()));
        assert!(matches!(&l[8], Line::Check { passed: false, text } if text.contains("NOT OK")));
        let text = plain_text("Sheet", &[("Member".into(), "B1".into())], &l);
        assert!(text.contains("Plastic moment  [F2-1]") && text.contains("(Second-order effects"));
    }
}
