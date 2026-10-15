//! The member check sheet: the calculation record (trace) of a member's
//! design check, rendered with headings, formulas, substituted values in
//! display units and pass/fail results, plus a plain-text copy.

use super::{DesignKind, DesignRun, MemberRow, RowKind, RunOutput, row_of, steel_code_label, summary, valid_run};
use crate::state::State;
use eframe::egui::{self, Color32, Context, RichText, Ui};
use keystone_core::*;
use keystone_design::trace::{CheckTrace, TraceStep, TraceUnit, TraceValue, substitute, symbolic};
use keystone_design::{CheckStatus, DesignCode, SteelCheckResults};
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
        TraceUnit::Area => q(Quantity::Area),
        TraceUnit::SectionModulus => q(Quantity::SectionModulus),
        TraceUnit::Inertia => q(Quantity::Inertia),
        TraceUnit::Warping => (l.powi(6), format!("{ll}^6")),
        TraceUnit::Force => q(Quantity::Force),
        TraceUnit::Moment => q(Quantity::Moment),
        TraceUnit::Stress => q(Quantity::Stress),
        TraceUnit::ForcePerLength => q(Quantity::ForcePerLength),
        TraceUnit::AreaPerLength => (l, format!("{ll}²/{ll}")),
    }
}

/// A number with four significant digits (scientific outside 1e-3 .. 1e7).
pub fn fmt_value(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v.is_infinite() { if v > 0.0 { "inf".into() } else { "-inf".into() } } else { "0".into() };
    }
    let a = v.abs();
    if (1e-3..1e7).contains(&a) {
        let decimals = (3 - a.log10().floor() as i32).clamp(0, 6) as usize;
        format!("{v:.decimals$}")
    } else {
        format!("{v:.3e}")
    }
}

/// A value in display units with its unit label.
pub fn fmt_quantity(v: f64, unit: TraceUnit, units: &UnitSystem) -> String {
    let (f, label) = unit_of(unit, units);
    let n = fmt_value(v / f);
    if label.is_empty() { n } else { format!("{n} {label}") }
}

fn input_text(i: &TraceValue, units: &UnitSystem) -> String {
    fmt_quantity(i.value, i.unit, units)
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
                            out.push(Line::Formula(format!("   = {}", substitute(expression, inputs, |i| input_text(i, units)))));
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
        DesignKind::Steel => RunOutput::Steel(match settings.steel.code {
            DesignCode::Aisc360_16 => SteelCheckResults::Aisc360_16(vec![keystone_design::check_frame(model, frame, results, &sources, settings.aisc_params(frame))]),
            DesignCode::En1993_1_1 => {
                SteelCheckResults::En1993_1_1(vec![keystone_design::ec3::check_frame(model, frame, results, &sources, settings.ec3_params(frame))])
            }
        }),
        DesignKind::Concrete => RunOutput::Concrete(vec![keystone_design::concrete::design_frame(model, frame, results, &sources, settings.concrete_params(frame))]),
    };
    let rows = match &output {
        RunOutput::Steel(c) => super::steel_rows(c),
        RunOutput::Concrete(d) => super::concrete_rows(d, settings),
    };
    let code = match kind {
        DesignKind::Steel => steel_code_label(settings),
        DesignKind::Concrete => settings.concrete_code.label().to_string(),
    };
    let index = rows.iter().enumerate().map(|(k, r)| (r.frame, k)).collect();
    DesignRun { kind, results_rev: rev, settings: settings.clone(), sources, code, output, rows, index, elapsed_ms: 0.0 }
}

/// The detailed trace of a member, or a summary built from its check results.
pub(crate) fn trace_of(model: &Model, run: &DesignRun, frame: FrameId) -> Option<(CheckTrace, bool)> {
    if let Some(t) = run.trace(frame) {
        return Some((t.clone(), true));
    }
    let k = run.rows.iter().position(|r| r.frame == frame)?;
    let t = match &run.output {
        RunOutput::Steel(SteelCheckResults::Aisc360_16(v)) => summary::aisc(model, v.get(k)?),
        RunOutput::Steel(SteelCheckResults::En1993_1_1(v)) => summary::ec3(model, v.get(k)?),
        RunOutput::Concrete(v) => summary::concrete(model, v.get(k)?),
    }?;
    Some((t, false))
}

/// The calculation record of a designed frame from the current runs, and
/// whether it is the engine's detailed trace (otherwise a summary).
pub fn record(state: &State, frame: FrameId) -> Option<(CheckTrace, bool)> {
    let (run, _) = row_of(state, frame)?;
    trace_of(&state.model, run, frame)
}

/// Summary rows of a member.
pub(crate) fn header(state: &State, run: &DesignRun, row: &MemberRow) -> Header {
    let m = &state.model;
    let u = state.units();
    let mut rows = vec![
        ("Member".to_string(), format!("{} ({})", row.frame_name, row.kind.label())),
        ("Section".into(), row.section_name.clone()),
        ("Design code".into(), run.code.clone()),
        ("Status".into(), row.status.label().to_string()),
    ];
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
    }
    if let Some(rho) = row.rho {
        rows.push(("Steel ratio ρg".into(), format!("{:.2} %", rho * 100.0)));
    }
    if let Some(src) = row.source {
        rows.push(("Combination".into(), m.source_name(src).to_string()));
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

/// Opens the check sheet of a frame.
pub fn open(state: &mut State, frame: FrameId) {
    state.design.sheet.frame = Some(frame);
    state.design.sheet.source = None;
    state.design.sheet.cache = None;
}

fn status_color(ui: &Ui, s: &CheckStatus) -> Color32 {
    match s {
        CheckStatus::Pass => Color32::from_rgb(40, 160, 70),
        CheckStatus::Overstressed => Color32::from_rgb(220, 50, 40),
        _ => ui.visuals().weak_text_color(),
    }
}

/// Draws the lines of a record.
pub fn render(ui: &mut Ui, body: &[Line]) {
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
                        ui.label(RichText::new(format!("[{c}]")).weak().size(11.5));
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
    let Some(frame) = state.design.sheet.frame else { return };
    if !state.model.frames.contains(frame) {
        state.design.sheet.frame = None;
        return;
    }
    let name = state.model.frames[frame].name.clone();
    let mut open = true;
    crate::util::dialog(ctx, format!("Check sheet - frame {name}"))
        .id(egui::Id::unique("design_check_sheet"))
        .open(&mut open)
        .default_size([560.0, 640.0])
        .resizable(true)
        .show(ctx, |ui| sheet_ui(ui, state, frame));
    if !open {
        state.design.sheet.frame = None;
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
    let mut source = state.design.sheet.source;
    ui.horizontal(|ui| {
        ui.label("Combination");
        let governing = base_row.source.map(|s| format!("Governing ({})", state.model.source_name(s))).unwrap_or_else(|| "Governing".into());
        let shown = source.map(|s| state.model.source_name(s).to_string()).unwrap_or(governing.clone());
        egui::ComboBox::from_id_salt("sheet_combo").selected_text(shown).width(200.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut source, None, governing);
            for s in &sources {
                ui.selectable_value(&mut source, Some(*s), state.model.source_name(*s));
            }
        });
        let station = base_row.station.map(|x| format!("{} {}", fmt_value(units.to_display(Quantity::Length, x)), units.length.label()));
        ui.label(RichText::new(format!("Station: governing{}", station.map(|s| format!(" (x = {s})")).unwrap_or_default())).weak())
            .on_hover_text("The record is taken at the governing station of the chosen combination.");
    });
    if source != state.design.sheet.source {
        state.design.sheet.source = source;
    }
    let (rows, status, trace) = match source {
        None => {
            let Some(run) = valid_run(state, kind) else { return };
            let h = header(state, run, &base_row);
            (h.rows, h.status, trace_of(&state.model, run, frame))
        }
        Some(src) => {
            // Re-run the member for the chosen combination (cached until something changes).
            let key = (frame, src, state.results_rev, state.design.rev);
            if state.design.sheet.cache.as_ref().is_none_or(|c| c.0 != key) {
                let Some(results) = state.results.clone() else { return };
                let Some(settings) = valid_run(state, kind).map(|r| r.settings.clone()) else { return };
                let r = run_member(kind, &state.model, &results, state.results_rev, &settings, frame, src);
                let hdr = r.row(frame).map(|row| header(state, &r, row)).unwrap_or_default();
                let trace = trace_of(&state.model, &r, frame);
                state.design.sheet.cache = Some((key, trace, hdr));
            }
            let (_, trace, hdr) = state.design.sheet.cache.clone().expect("cached sheet");
            (hdr.rows, hdr.status, trace)
        }
    };
    draw_sheet(ui, state, &name_of(state, frame), &rows, status, trace, kind);
}

fn name_of(state: &State, frame: FrameId) -> String {
    state.model.frames.get(frame).map(|f| f.name.clone()).unwrap_or_default()
}

fn draw_sheet(ui: &mut Ui, state: &State, name: &str, rows: &[(String, String)], status: Option<CheckStatus>, trace: Option<(CheckTrace, bool)>, kind: DesignKind) {
    let units = state.units();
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
            egui::ScrollArea::vertical().id_salt("sheet_scroll").auto_shrink([false, false]).show(ui, |ui| render(ui, &body));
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_design::trace::Comparison;

    #[test]
    fn values_are_formatted_in_display_units() {
        let u = UnitSystem::KN_M_C;
        assert_eq!(fmt_quantity(424_400.0, TraceUnit::Moment, &u), "424.4 kN-m");
        assert_eq!(fmt_quantity(0.83214, TraceUnit::Dimensionless, &u), "0.8321");
        assert_eq!(fmt_quantity(1.0e-6, TraceUnit::Warping, &u), "1.000e-6 m^6");
        let mm = UnitSystem::N_MM_C;
        assert_eq!(fmt_quantity(345.0e6, TraceUnit::Stress, &mm), "345.0 N/mm²");
        assert_eq!(fmt_quantity(0.5e-3, TraceUnit::AreaPerLength, &mm), "0.5000 mm²/mm");
        assert_eq!(fmt_value(0.0), "0");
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
        assert_eq!(l[3], Line::Formula("   = 345000 kN/m² · 0.001230 m³".into()));
        assert_eq!(l[4], Line::Result("   = 424.4 kN-m".into()));
        assert_eq!(l[6], Line::Result("L = 6.000 m".into()));
        assert!(matches!(&l[8], Line::Check { passed: false, text } if text.contains("NOT OK")));
        let text = plain_text("Sheet", &[("Member".into(), "B1".into())], &l);
        assert!(text.contains("Plastic moment  [F2-1]") && text.contains("(Second-order effects"));
    }
}
