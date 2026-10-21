//! Analyze › Run panel… (Ctrl+F5): the calm place around the analysis.
//!
//! - **Before:** the model check runs by itself (cached per model
//!   revision): errors and warnings with Show (selects and frames the
//!   objects); errors turn Run into "Run anyway".
//! - **What is analysed:** the load cases by kind and the combinations.
//! - **While it runs:** a spinner with the time so far.
//! - **After:** the summary of the last run: joints, frames, areas,
//!   equations, time, P-Delta iterations, Σ loads against Σ reactions per
//!   case, the largest displacement with its joint, the first periods, and
//!   the messages by severity.
//!
//! F5 still runs at once (the panel follows the run when it is open).

use crate::state::State;
use eframe::egui::{self, Context, Id, RichText, Ui};
use keystone_core::check::{self, CheckOptions, ModelIssue, Severity};
use keystone_core::{CaseId, LoadCaseKind, Model, Quantity};
use keystone_solver::{AnalysisResults, CaseResult};

/// Issues listed per severity before "…and n more".
const LISTED: usize = 8;

#[derive(Clone, Default)]
struct Win {
    open: bool,
    /// Model revision the issues were found for.
    checked: Option<u64>,
    issues: Vec<ModelIssue>,
}

fn win_id() -> Id {
    Id::unique("keystone_run_panel")
}

pub fn open(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(win_id(), Win { open: true, ..Win::default() }));
}

/// The quick model check the panel shows (crossings skipped on big models).
pub fn pre_check(model: &Model) -> Vec<ModelIssue> {
    let opts = CheckOptions { crossings: model.frames.len() <= 20_000, ..Default::default() };
    check::check(model, &opts)
}

/// The load cases by kind ("3 linear static, 1 modal") and the combinations.
pub fn cases_line(model: &Model) -> String {
    let mut kinds: Vec<(&'static str, usize)> = Vec::new();
    for c in model.cases.values() {
        let k = match &c.kind {
            LoadCaseKind::LinearStatic { use_pdelta: true, .. } => "linear static with P-Delta",
            LoadCaseKind::LinearStatic { .. } => "linear static",
            LoadCaseKind::Modal { .. } => "modal",
            LoadCaseKind::ResponseSpectrum { .. } => "response spectrum",
            LoadCaseKind::LinearTimeHistory { .. } => "time history",
            #[allow(unreachable_patterns)]
            _ => "other",
        };
        match kinds.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 += 1,
            None => kinds.push((k, 1)),
        }
    }
    let mut parts: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    if parts.is_empty() {
        parts.push("no load cases".into());
    }
    let combos = model.combos.len();
    format!("{}; {combos} combination{}", parts.join(", "), if combos == 1 { "" } else { "s" })
}

/// The largest translation of a static case and its joint.
pub fn largest_displacement(results: &AnalysisResults, case: CaseId) -> Option<(f64, keystone_core::JointId)> {
    let Some(CaseResult::Static(r)) = results.cases.get(&case) else { return None };
    r.displacements.iter().map(|(j, d)| ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), *j)).max_by(|a, b| a.0.total_cmp(&b.0))
}

fn severity_colour(ui: &Ui, s: Severity) -> egui::Color32 {
    let c = crate::theme::colors(ui);
    match s {
        Severity::Error => c.error,
        Severity::Warning => c.warn,
        Severity::Info => ui.visuals().weak_text_color(),
    }
}

pub(crate) fn show(ctx: &Context, state: &mut State) {
    let Some(mut win) = ctx.data(|d| d.get_temp::<Win>(win_id())) else { return };
    if !win.open {
        return;
    }
    if win.checked != Some(state.model_rev) {
        win.issues = pre_check(&state.model);
        win.checked = Some(state.model_rev);
    }
    let mut open = true;
    let mut run = false;
    let mut show_objects = None;
    let mut open_check = false;
    let mut show_messages = false;
    crate::util::dialog(ctx, "Run panel").open(&mut open).default_width(520.0).show(ctx, |ui| {
        let (errors, warnings, _) = check::summary(&win.issues);
        crate::theme::section_heading(ui, "Before the analysis: model check");
        if errors + warnings == 0 {
            ui.label(RichText::new("No errors or warnings.").color(crate::theme::colors(ui).ok));
        } else {
            ui.label(format!("{errors} error(s), {warnings} warning(s)"));
        }
        for sev in [Severity::Error, Severity::Warning] {
            let list: Vec<&ModelIssue> = win.issues.iter().filter(|i| i.severity == sev).collect();
            for issue in list.iter().take(LISTED) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(sev.label()).small().strong().color(severity_colour(ui, sev)));
                    if !issue.objects.is_empty() && ui.small_button("Show").on_hover_text("Select the objects and frame them in the view").clicked() {
                        show_objects = Some(issue.objects.clone());
                    }
                    ui.add(egui::Label::new(&issue.message).wrap());
                });
            }
            if list.len() > LISTED {
                crate::theme::hint(ui, format!("…and {} more {}(s)", list.len() - LISTED, sev.label().to_lowercase()));
            }
        }
        if ui.small_button("Check model…").on_hover_text("The full model check with fixes").clicked() {
            open_check = true;
        }

        crate::theme::section_heading(ui, "What is analysed");
        ui.label(cases_line(&state.model));

        ui.add_space(crate::theme::tokens().space_md);
        let running = state.job.is_some();
        ui.horizontal(|ui| {
            let label = if errors > 0 { "Run anyway" } else { "Run analysis" };
            let tip = if errors > 0 { "The model check found errors: the analysis may fail or give wrong results" } else { "Run the analysis (F5)" };
            if ui.add_enabled(!running, egui::Button::new(label).min_size(egui::vec2(crate::theme::tokens().footer_button_width, 0.0))).on_hover_text(tip).clicked() {
                run = true;
            }
            if let Some(job) = &state.job {
                ui.spinner();
                ui.label(format!("Analysing… {:.1} s", job.started.elapsed().as_secs_f64()));
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        });

        crate::theme::section_heading(ui, "Last run");
        if let Some(e) = state.session.analysis_error() {
            let m = e.message(&state.model);
            ui.label(RichText::new(format!("The analysis failed: {}", m.text)).color(crate::theme::colors(ui).error));
            show_messages |= ui.small_button("Show messages").clicked();
            return;
        }
        let Some(res) = state.results.clone() else {
            crate::theme::hint(ui, "No results: the model has not been analysed since it was opened or last changed.");
            return;
        };
        summary(ui, state, &res);
        let (e, w) = state.messages.iter().fold((0, 0), |(e, w), m| match m.severity {
            keystone_core::message::Severity::Error => (e + 1, w),
            keystone_core::message::Severity::Warning => (e, w + 1),
            _ => (e, w),
        });
        ui.horizontal(|ui| {
            ui.label(format!("Messages: {e} error(s), {w} warning(s), {} in all", state.messages.len()));
            if !state.messages.is_empty() {
                show_messages |= ui.small_button("Show messages").clicked();
            }
        });
    });
    if let Some(objects) = show_objects {
        super::model_check::select(state, &objects);
    }
    if open_check {
        super::model_check::open(ctx);
    }
    if show_messages {
        state.show_messages = true;
    }
    if run {
        state.run_analysis(ctx);
    }
    win.open = open;
    ctx.data_mut(|d| d.insert_temp(win_id(), win));
}

/// The numbers of the last run: size, time, Σ check, displacements, periods.
fn summary(ui: &mut Ui, state: &State, res: &AnalysisResults) {
    let u = state.units();
    let s = &res.stats;
    egui::Grid::new("run_summary").num_columns(2).spacing(crate::theme::tokens().grid_spacing).show(ui, |ui| {
        let mut row = |k: &str, v: String| {
            ui.label(RichText::new(k).weak());
            ui.label(v);
            ui.end_row();
        };
        let mut size = format!("{} joints, {} frames", s.joints, s.frames);
        if s.areas > 0 {
            size.push_str(&format!(", {} areas", s.areas));
        }
        row("Model", size);
        row("Equations", s.equations.to_string());
        row("Time", format!("{:.1} ms", s.elapsed_ms));
        if let Some(n) = s.pdelta_iterations {
            row("P-Delta", format!("converged in {n} iterations"));
        }
    });
    // Σ loads against Σ reactions, the largest displacement, per static case.
    let balance = state.post.balance(&state.session);
    let cases: Vec<(CaseId, String)> = state.model.cases.iter().filter(|(id, c)| c.is_static() && res.cases.contains_key(id)).map(|(id, c)| (id, c.name.clone())).collect();
    if !cases.is_empty() {
        ui.add_space(crate::theme::tokens().space_sm);
        let (f, l) = (u.label(Quantity::Force), u.label(Quantity::Displacement));
        egui::Grid::new("run_cases").num_columns(5).striped(true).spacing([14.0, 3.0]).show(ui, |ui| {
            let right = |ui: &mut Ui, t: RichText| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(t));
            };
            ui.label(RichText::new("Case").weak());
            right(ui, RichText::new(format!("Σ loads Z ({f})")).weak());
            right(ui, RichText::new(format!("Σ reactions Z ({f})")).weak());
            right(ui, RichText::new("Difference").weak());
            right(ui, RichText::new(format!("Largest |u| ({l})")).weak());
            ui.end_row();
            for (id, name) in cases.iter().take(30) {
                ui.label(name);
                let b = balance.iter().find(|b| b.source == keystone_core::ResultSource::Case(*id));
                let num = |v: f64| crate::util::fmt_result(&u, u.to_display(Quantity::Force, v), 0.0, Quantity::Force);
                right(ui, RichText::new(b.and_then(|b| b.loads).map_or("–".into(), |x| num(x[2]))).monospace());
                right(ui, RichText::new(b.map_or("–".into(), |b| num(b.reactions[2]))).monospace());
                let diff = b.and_then(|b| b.difference);
                let text = diff.map_or("–".to_string(), |d| if d.abs() < 1e-9 { "0 %".into() } else { format!("{:.3} %", 100.0 * d) });
                let mut t = RichText::new(text).monospace();
                if diff.is_some_and(|d| d.abs() > 0.01) {
                    t = t.color(crate::theme::colors(ui).error);
                }
                right(ui, t);
                let d = largest_displacement(res, *id);
                let text = d.map_or("–".into(), |(v, j)| format!("{} at {}", u.format(Quantity::Displacement, v), state.model.joints.name_of(j)));
                right(ui, RichText::new(text).monospace());
                ui.end_row();
            }
        });
        if cases.len() > 30 {
            crate::theme::hint(ui, format!("{} more cases in Display › Results tables…", cases.len() - 30));
        }
    }
    // The first periods of each modal case.
    for (id, c) in state.model.cases.iter() {
        let Some(m) = res.modal(id) else { continue };
        let periods: Vec<String> = m.modes.iter().take(3).map(|md| format!("{} s", crate::util::fmt_num(md.period))).collect();
        if !periods.is_empty() {
            ui.label(format!("{}: {} modes; T1, T2, T3 = {}", c.name, m.modes.len(), periods.join(", ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn cases_and_displacements_of_a_portal() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let line = cases_line(&m);
        assert!(line.contains("linear static") && line.contains("combination"), "{line}");
        let mut s = State::new(m);
        let res = s.session.analyze().unwrap();
        let case = s.model.cases.iter().find(|(_, c)| c.is_static()).map(|(id, _)| id).unwrap();
        let (d, j) = largest_displacement(&res, case).unwrap();
        let CaseResult::Static(r) = &res.cases[&case] else { panic!() };
        // The length of the largest translation: at least its largest
        // component, at most √3 times it.
        let comp = r.max_translation();
        assert!(d >= comp * (1.0 - 1e-12) && d <= 3f64.sqrt() * comp * (1.0 + 1e-12), "{d} vs {comp}");
        assert!(s.model.joints.contains(j));
        // A model without supports: the pre-check reports the error.
        let mut free = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        for j in free.joints.ids().collect::<Vec<_>>() {
            free.joints[j].restraint = [false; 6];
        }
        let issues = pre_check(&free);
        assert!(issues.iter().any(|i| i.severity == Severity::Error && i.kind == keystone_core::check::IssueKind::NoSupports));
    }
}
