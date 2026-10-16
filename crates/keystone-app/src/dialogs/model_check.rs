//! The model check window (Analyze > Check model…): a list of problems grouped
//! by severity. Clicking an issue selects the objects involved and frames them in
//! the active view; "Fix" applies the suggested repair as one undoable edit.

use crate::state::State;
use eframe::egui::{self, Color32, Context, Id, RichText, Ui};
use keystone_core::check::{self, CheckOptions, ModelIssue, ObjectRef, Severity};

/// Models with more frames than this skip the crossing search in the quick
/// summary shown when an analysis starts.
const QUICK_CROSSING_LIMIT: usize = 20_000;

#[derive(Clone)]
struct Win {
    open: bool,
    issues: Vec<ModelIssue>,
    /// Model revision the issues were computed for.
    checked_rev: u64,
    needs_check: bool,
    show: [bool; 3],
    selected: Option<usize>,
}

impl Default for Win {
    fn default() -> Self {
        Self { open: false, issues: Vec::new(), checked_rev: 0, needs_check: true, show: [true; 3], selected: None }
    }
}

fn win_id() -> Id {
    Id::unique("keystone_issues_window")
}

/// Opens the window and runs the check.
pub fn open(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(win_id(), Win { open: true, ..Win::default() }));
}

/// Runs a quick check and reports its summary in the status message. Never
/// blocks or prevents the analysis.
pub fn status_summary(state: &mut State) {
    let opts = CheckOptions { crossings: state.model.frames.len() <= QUICK_CROSSING_LIMIT, ..Default::default() };
    let issues = check::check(&state.model, &opts);
    let (e, w, _) = check::summary(&issues);
    if e + w > 0 {
        let plural = |n: usize, s: &str| format!("{n} {s}{}", if n == 1 { "" } else { "s" });
        state.status = format!(
            "{} (model check: {}, {}; see Analyze > Check model…)",
            state.status,
            plural(e, "error"),
            plural(w, "warning")
        );
    }
}

fn color(sev: Severity, ui: &Ui) -> Color32 {
    match sev {
        Severity::Error => ui.visuals().error_fg_color,
        Severity::Warning => ui.visuals().warn_fg_color,
        Severity::Info => ui.visuals().weak_text_color(),
    }
}

/// Selects the objects of an issue and frames them in the active view.
pub(crate) fn select(state: &mut State, objects: &[ObjectRef]) {
    state.selection.clear();
    let mut points: Vec<[f64; 3]> = Vec::new();
    for o in objects {
        match *o {
            ObjectRef::Joint(j) => {
                if let Some(joint) = state.session.model.joints.get(j) {
                    state.session.selection.joints.insert(j);
                    points.push(joint.position);
                }
            }
            ObjectRef::Frame(f) => {
                if state.model.frames.contains(f) {
                    state.selection.frames.insert(f);
                    let (a, b) = state.model.frame_endpoints(f);
                    points.extend([a, b]);
                }
            }
            ObjectRef::Area(a) => {
                if state.model.areas.contains(a) {
                    state.selection.areas.insert(a);
                    points.extend(state.model.area_points(a));
                }
            }
        }
    }
    if points.is_empty() || !state.viewport_rect.is_positive() {
        return;
    }
    // Keep a single joint or a short member from zooming in absurdly far.
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let (mlo, mhi) = state.model.bounds();
    let pad = keystone_core::distance(mlo, mhi) * 0.08;
    if keystone_core::distance(lo, hi) < pad {
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        points.push([c[0] - pad, c[1] - pad, c[2] - pad]);
        points.push([c[0] + pad, c[1] + pad, c[2] + pad]);
    }
    state.camera.fit(state.viewport_rect, &points);
}

pub fn show(ctx: &Context, state: &mut State) {
    let Some(mut win) = ctx.data(|d| d.get_temp::<Win>(win_id())) else { return };
    if !win.open {
        return;
    }
    if win.needs_check {
        win.issues = check::check(&state.model, &CheckOptions::default());
        win.checked_rev = state.model_rev;
        win.needs_check = false;
        win.selected = None;
    }
    let mut open = true;
    let mut clicked: Option<usize> = None;
    let mut fix: Option<usize> = None;
    crate::util::dialog(ctx, "Check model").open(&mut open).default_width(560.0).default_height(420.0).show(ctx, |ui| {
        let (e, w, i) = check::summary(&win.issues);
        ui.horizontal(|ui| {
            if ui.button("Re-check").on_hover_text("Run the model check again").clicked() {
                win.needs_check = true;
            }
            for (k, (sev, n)) in [(Severity::Error, e), (Severity::Warning, w), (Severity::Info, i)].into_iter().enumerate() {
                ui.checkbox(&mut win.show[k], RichText::new(format!("{} ({n})", sev.label())).color(color(sev, ui)))
                    .on_hover_text(format!("Show or hide {} entries", sev.label().to_lowercase()));
            }
        });
        if state.model_rev != win.checked_rev {
            ui.label(RichText::new("The model has changed since the last check.").color(ui.visuals().warn_fg_color));
        }
        ui.separator();
        if win.issues.is_empty() {
            ui.label("No problems found.");
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (k, sev) in Severity::ALL.into_iter().enumerate() {
                let group: Vec<usize> = (0..win.issues.len()).filter(|&n| win.issues[n].severity == sev).collect();
                if group.is_empty() || !win.show[k] {
                    continue;
                }
                let title = RichText::new(format!("{}s ({})", sev.label(), group.len())).strong().color(color(sev, ui));
                egui::CollapsingHeader::new(title).id_salt(("issues", k)).default_open(sev != Severity::Info).show(ui, |ui| {
                    for n in group {
                        let issue = &win.issues[n];
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(issue.kind.label()).small().color(color(sev, ui)));
                            if let Some(f) = &issue.fix {
                                if ui.small_button(format!("Fix: {}", f.label())).on_hover_text("Apply the suggested repair (undoable)").clicked() {
                                    fix = Some(n);
                                }
                            }
                        });
                        let (cause, help, _) = issue.kind.advice();
                        let advice = match cause {
                            Some(c) => format!("Likely cause: {c}.\n{help}"),
                            None => help.to_string(),
                        };
                        let r = ui.selectable_label(win.selected == Some(n), &issue.message).on_hover_text(&advice);
                        if win.selected == Some(n) {
                            ui.label(RichText::new(&advice).small().weak());
                        }
                        if r.clicked() && !issue.objects.is_empty() {
                            clicked = Some(n);
                        } else if r.clicked() {
                            win.selected = Some(n);
                        }
                        ui.add_space(2.0);
                    }
                });
            }
        });
    });
    if let Some(n) = clicked {
        win.selected = Some(n);
        let objects = win.issues[n].objects.clone();
        select(state, &objects);
        state.status = format!("{}: {} object(s) selected", win.issues[n].kind.label(), objects.len());
    }
    if let Some(n) = fix {
        if let Some(f) = win.issues[n].fix.clone() {
            let label = f.label();
            state.edit(&format!("Model check: {}", label.to_lowercase()), |m| f.apply(m));
            win.needs_check = true;
        }
    }
    win.open = open;
    ctx.data_mut(|d| d.insert_temp(win_id(), win));
}
