//! Auto-select section lists (Define > Section lists…), their assignment to
//! frames (Assign > Auto-select list…), iterative steel optimisation
//! (Design > Optimise steel sections…) and the comparison of analysis and
//! design sections (Design > Verify analysis vs design sections…).
//!
//! The optimisation runs in a background thread like the analysis; each
//! finished iteration is reported in the window, and the result is applied to
//! the model as one undoable edit together with the analysis of the chosen
//! sections, after which the steel design runs again. With "Re-analyse and
//! repeat until sections match" off, one design pass picks sections with the
//! forces of the current sections; the verify window then lists where the
//! design would pick differently with the new forces.

use crate::state::State;
use eframe::egui::{self, Color32, Context, RichText, Ui};
use keystone_core::{FrameId, MaterialKind, Model, Quantity, ResultSource, SectionId, SectionList, SectionListId, UnitSystem};
use keystone_design::{
    IterationSummary, OptimizeOptions, OptimizeReport, SectionComparison, SteelDesignSettings, compare_sections,
    optimize_steel_with_progress, section_weight_per_length,
};
use crate::util::fmt_num;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// The three windows of this module.
#[derive(Default)]
pub(crate) struct SectionListTools {
    pub lists_open: bool,
    selected: Option<SectionListId>,
    /// Name being typed for the selected list.
    name_draft: Option<String>,
    pub assign_open: bool,
    assign_choice: Option<SectionListId>,
    pub optimise: OptimiseWindow,
    pub verify: VerifyWindow,
}

impl SectionListTools {
    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        self.lists_window(ctx, state);
        self.assign_window(ctx, state);
        self.optimise.show(ctx, state);
        match self.verify.show(ctx, state, self.optimise.running()) {
            Some(VerifyAction::Repeat) => {
                self.optimise.open = true;
                self.optimise.single_pass = false;
                let combos = state.design.settings.steel_sources(&state.model);
                if !self.optimise.running() && state.job.is_none() && !combos.is_empty() {
                    self.optimise.start(ctx, state, combos);
                }
            }
            None => {}
        }
    }

    /// Opens Assign > Auto-select list… preset to the list the selection shares.
    pub fn open_assign(&mut self, state: &State) {
        let mut lists = state.selection.frames.iter().filter_map(|&f| state.model.frames.get(f)).map(|f| f.auto_select);
        let first = lists.next().flatten();
        self.assign_choice = first.or(state.model.section_lists.first_id());
        self.assign_open = true;
    }

    // ---- Define > Section lists… -------------------------------------------

    fn lists_window(&mut self, ctx: &Context, state: &mut State) {
        if !self.lists_open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.section_lists.contains(id)) {
            self.selected = state.model.section_lists.first_id();
            self.name_draft = None;
        }
        let units = state.units();
        let mut open = true;
        let mut close = false;
        crate::util::dialog(ctx, "Section lists").open(&mut open).default_size([620.0, 560.0]).show(ctx, |ui| {
            ui.label(RichText::new("Auto-select lists: design optimisation gives each assigned frame the lightest passing section of its list.").weak());
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    egui::ScrollArea::vertical().id_salt("seclist_lists").max_height(280.0).show(ui, |ui| {
                        for (id, l) in state.model.section_lists.iter() {
                            let text = format!("{} ({})", l.name, l.sections.len());
                            if ui.selectable_label(self.selected == Some(id), text).clicked() {
                                self.selected = Some(id);
                                self.name_draft = None;
                            }
                        }
                        if state.model.section_lists.is_empty() {
                            ui.label(RichText::new("No lists yet").weak());
                        }
                    });
                    ui.separator();
                    if ui.button("New list").clicked() {
                        let name = state.model.section_lists.unique_name("LIST");
                        let mut new_id = None;
                        state.edit(&format!("Added section list {name}"), |m| {
                            new_id = Some(m.section_lists.insert(SectionList { name, sections: Vec::new() }));
                        });
                        self.selected = new_id;
                        self.name_draft = None;
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete list").clicked() {
                            let name = state.model.section_lists[id].name.clone();
                            state.edit(&format!("Deleted section list {name}"), |m| m.delete_section_list(id));
                            self.selected = None;
                        }
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    if let Some(id) = self.selected {
                        self.list_editor(ui, state, id, &units);
                    } else {
                        ui.label("Create a list with \"New list\".");
                    }
                });
            });
        });
        self.lists_open = open && !close;
    }

    fn list_editor(&mut self, ui: &mut Ui, state: &mut State, id: SectionListId, units: &UnitSystem) {
        let list = state.model.section_lists[id].clone();
        ui.horizontal(|ui| {
            let l = ui.label("List name");
            let draft = self.name_draft.get_or_insert_with(|| list.name.clone());
            let r = ui.add(egui::TextEdit::singleline(draft).desired_width(160.0)).labelled_by(l.id);
            if r.lost_focus() {
                let new = draft.trim().to_string();
                if !new.is_empty() && new != list.name {
                    if state.model.section_lists.find(&new).is_some() {
                        state.status = format!("A section list named {new} already exists");
                    } else {
                        state.edit(&format!("Renamed section list {} to {new}", list.name), |m| m.section_lists[id].name = new);
                    }
                }
                self.name_draft = None;
            }
        });
        let used = state.model.frames.values().filter(|f| f.auto_select == Some(id)).count();
        ui.label(RichText::new(format!("Assigned to {used} frame(s)")).weak());
        ui.add_space(4.0);

        let sections = sections_by_weight(&state.model);
        let mut toggled: Option<(SectionId, bool)> = None;
        let mut set_all: Option<bool> = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Frame sections, lightest first").strong());
            if ui.small_button("All steel").clicked() {
                set_all = Some(true);
            }
            if ui.small_button("None").clicked() {
                set_all = Some(false);
            }
        });
        let wq = Quantity::ForcePerLength;
        egui::ScrollArea::vertical().id_salt("seclist_sections").max_height(440.0).show(ui, |ui| {
            egui::Grid::new("seclist_grid").num_columns(3).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                ui.label(RichText::new("In list / section").weak());
                ui.label(RichText::new("Shape").weak());
                ui.label(RichText::new(format!("Weight ({})", wq.label(units))).weak());
                ui.end_row();
                for s in &sections {
                    let mut on = list.sections.contains(&s.id);
                    // Only steel sections can be checked; others can only be removed.
                    let r = ui.add_enabled(s.steel || on, egui::Checkbox::new(&mut on, &s.name));
                    if r.changed() {
                        toggled = Some((s.id, on));
                    }
                    ui.label(if s.steel { RichText::new(&s.shape) } else { RichText::new(format!("{} (not steel)", s.shape)).weak() });
                    ui.label(format!("{:.3}", units.to_display(wq, s.weight)));
                    ui.end_row();
                }
            });
        });
        let new_sections = match (toggled, set_all) {
            (_, Some(true)) => Some(sections.iter().filter(|s| s.steel).map(|s| s.id).collect::<Vec<_>>()),
            (_, Some(false)) => Some(Vec::new()),
            (Some((sid, on)), None) => {
                let mut v = list.sections.clone();
                v.retain(|&x| x != sid);
                if on {
                    v.push(sid);
                }
                Some(v)
            }
            (None, None) => None,
        };
        if let Some(mut v) = new_sections {
            // Keep the list in weight order, as the window shows it.
            let rank = |x: &SectionId| sections.iter().position(|s| s.id == *x).unwrap_or(usize::MAX);
            v.sort_by_key(rank);
            state.edit(&format!("Edited section list {}", list.name), |m| m.section_lists[id].sections = v);
        }
    }

    // ---- Assign > Auto-select list… ----------------------------------------

    fn assign_window(&mut self, ctx: &Context, state: &mut State) {
        if !self.assign_open {
            return;
        }
        let mut open = true;
        let n = state.selection.frames.len();
        crate::util::dialog(ctx, "Auto-select list").open(&mut open).resizable(false).show(ctx, |ui| {
            if state.model.section_lists.is_empty() {
                ui.label("No section lists yet: define them under Define > Section lists…");
                if ui.button("Section lists…").clicked() {
                    self.lists_open = true;
                }
                return;
            }
            ui.horizontal(|ui| {
                ui.label("List");
                let text = self.assign_choice.and_then(|l| state.model.section_lists.get(l)).map_or("None".to_string(), |l| l.name.clone());
                egui::ComboBox::from_id_salt("assign_autoselect").selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.assign_choice, None, "None");
                    for (id, l) in state.model.section_lists.iter() {
                        ui.selectable_value(&mut self.assign_choice, Some(id), &l.name);
                    }
                });
            });
            if n == 0 {
                ui.label(RichText::new("Select frames to assign the list to.").weak());
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(n > 0, egui::Button::new(format!("Assign to {n} frame(s)"))).clicked() {
                    assign_list(state, self.assign_choice);
                }
                if ui.button("Close").clicked() {
                    self.assign_open = false;
                }
            });
        });
        self.assign_open &= open;
    }
}

/// Sets (or clears) the auto-select list of the selected frames, one undoable edit.
pub(crate) fn assign_list(state: &mut State, list: Option<SectionListId>) {
    let frames: Vec<FrameId> = state.assign_targets().frames.into_iter().collect();
    let what = match list.and_then(|l| state.model.section_lists.get(l)) {
        Some(l) => format!("Assigned auto-select list {} to {} frame(s)", l.name, frames.len()),
        None => format!("Removed the auto-select list of {} frame(s)", frames.len()),
    };
    state.edit(&what, |m| {
        for f in &frames {
            if let Some(fr) = m.frames.get_mut(*f) {
                fr.auto_select = list;
            }
        }
    });
}

struct SectionRow {
    id: SectionId,
    name: String,
    shape: String,
    weight: f64,
    steel: bool,
}

/// Every frame section with its weight per length, lightest first.
fn sections_by_weight(model: &Model) -> Vec<SectionRow> {
    let mut v: Vec<SectionRow> = model
        .sections
        .iter()
        .map(|(id, s)| SectionRow {
            id,
            name: s.name.clone(),
            // A tapered section is listed with its end shape too.
            shape: match &s.taper {
                None => s.shape.kind_label().to_string(),
                Some(t) => {
                    let (d0, _) = s.shape.outline();
                    let (d1, _) = t.end_shape(&s.shape).outline();
                    let (u, q) = (model.display_units, Quantity::SectionDimension);
                    format!("{} tapered, depth {} to {} {}", s.shape.kind_label(), u.format(q, d0), u.format(q, d1), u.label(q))
                }
            },
            weight: section_weight_per_length(model, id).unwrap_or(0.0),
            steel: model.materials.get(s.material).is_some_and(|m| m.kind == MaterialKind::Steel),
        })
        .collect();
    v.sort_by(|a, b| a.weight.total_cmp(&b.weight).then(a.id.cmp(&b.id)));
    v
}

// ---- Design > Optimise steel sections… --------------------------------------

enum Msg {
    Iteration(IterationSummary),
    /// The report, and analysis against design sections with its final analysis.
    Done(Box<Result<(OptimizeReport, Option<SectionComparison>), String>>),
}

struct Job {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    started: Instant,
    /// Model revision the run started from; the result is applied only to it.
    model_rev: u64,
}

/// What the last run did, as shown in the window.
struct Outcome {
    lines: Vec<(String, Option<Color32>)>,
    /// Frame, from, to, final ratio.
    changes: Vec<(String, String, String, String)>,
}

#[derive(Default)]
pub(crate) struct OptimiseWindow {
    pub open: bool,
    options: OptimizeOptions,
    /// One design pass with the forces of the current sections, instead of
    /// re-analysing and repeating until the sections match.
    pub single_pass: bool,
    job: Option<Job>,
    progress: Vec<IterationSummary>,
    outcome: Option<Outcome>,
}


impl OptimiseWindow {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    fn start(&mut self, ctx: &Context, state: &mut State, combos: Vec<ResultSource>) {
        let model = state.model.clone();
        // The steel design settings saved with the model: code, NDPs, defaults and overwrites.
        let settings: SteelDesignSettings = state.design.settings.steel.clone();
        let mut options = self.options;
        if self.single_pass {
            options.max_iterations = 1;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let progress_ctx = ctx.clone();
            let result = optimize_steel_with_progress(&model, &settings, &combos, &options, |s| {
                let _ = progress_tx.send(Msg::Iteration(s.clone()));
                progress_ctx.request_repaint();
                !stop.load(Ordering::Relaxed)
            })
            .map(|report| {
                let cmp = report.results.as_ref().and_then(|r| compare_sections(&report.model, &settings, &combos, r, &options).ok());
                (report, cmp)
            });
            let _ = tx.send(Msg::Done(Box::new(result)));
            ctx.request_repaint();
        });
        self.job = Some(Job { rx, cancel, started: Instant::now(), model_rev: state.model_rev });
        self.progress.clear();
        self.outcome = None;
        state.status = "Optimising steel sections…".into();
    }

    fn poll(&mut self, ctx: &Context, state: &mut State) {
        let Some(job) = &self.job else { return };
        let mut done = None;
        while let Ok(msg) = job.rx.try_recv() {
            match msg {
                Msg::Iteration(s) => self.progress.push(s),
                Msg::Done(r) => done = Some(*r),
            }
        }
        let Some(result) = done else { return };
        let rev = job.model_rev;
        let secs = job.started.elapsed().as_secs_f64();
        self.job = None;
        self.outcome = Some(match result {
            Err(e) => {
                state.status = format!("Optimisation failed: {e}");
                Outcome { lines: vec![(format!("Optimisation failed: {e}"), Some(Color32::from_rgb(220, 80, 80)))], changes: Vec::new() }
            }
            Ok((report, cmp)) => self.apply(ctx, state, report, cmp, rev, secs),
        });
    }

    /// Applies the chosen sections as one undoable edit, installs the analysis
    /// of those sections, restarts the steel design and builds the summary.
    fn apply(&mut self, ctx: &Context, state: &mut State, r: OptimizeReport, cmp: Option<SectionComparison>, rev: u64, secs: f64) -> Outcome {
        let units = state.units();
        let force = |v: f64| format!("{} {}", fmt_num(units.to_display(Quantity::Force, v)), Quantity::Force.label(&units));
        let mut lines = Vec::new();
        let n = r.changes.len();
        let applied = if state.model_rev != rev {
            lines.push(("The model changed while optimising: the result was not applied.".to_string(), Some(Color32::from_rgb(230, 160, 40))));
            false
        } else {
            let changes: Vec<(FrameId, SectionId)> = r.changes.iter().map(|c| (c.frame, c.to)).collect();
            let saving = r.weight_before - r.weight_after;
            state.edit(&format!("Optimised steel sections ({n} member(s) changed, weight {} -> {})", force(r.weight_before), force(r.weight_after)), |m| {
                for (f, s) in &changes {
                    if let Some(fr) = m.frames.get_mut(*f) {
                        fr.section = *s;
                    }
                }
            });
            state.status = format!(
                "Optimisation {}: {n} member(s) changed, steel weight {} -> {} ({}{:.1}%)",
                r.end.label(),
                force(r.weight_before),
                force(r.weight_after),
                if saving >= 0.0 { "-" } else { "+" },
                (saving.abs() / r.weight_before.max(1e-12)) * 100.0
            );
            // The final analysis belongs to the sections now in the model.
            if let Some(res) = &r.results {
                state.results = Some(res.clone());
                state.results_rev = crate::state::next_revision();
                state.result_view = crate::state::ResultView::None;
                if crate::design::member_count(&state.model, crate::design::DesignKind::Steel) > 0 {
                    let status = state.status.clone();
                    crate::design::start(state, crate::design::DesignKind::Steel, ctx);
                    state.status = status;
                }
            }
            true
        };
        lines.push((format!("Result: {} after {} iteration(s), {:.1} s", r.end.label(), r.iterations.len(), secs), None));
        lines.push((format!("Members changed: {n} of {} auto-select member(s){}", r.members.len(), if applied { "" } else { " (not applied)" }), None));
        let pct = if r.weight_before > 0.0 { (r.weight_after / r.weight_before - 1.0) * 100.0 } else { 0.0 };
        lines.push((format!("Steel weight before: {}", force(r.weight_before)), None));
        lines.push((format!("Steel weight after: {} ({pct:+.1}%)", force(r.weight_after)), None));
        lines.push((format!("Largest ratio of the auto-select members: {:.3}", r.final_max_ratio), None));
        if self.single_pass {
            lines.push(("One design pass: sections were picked with the forces of the previous sections.".to_string(), None));
        }
        let warn = Color32::from_rgb(230, 160, 40);
        match &cmp {
            Some(c) if c.matches() => {
                lines.push((format!("Analysis and design sections match for all {} auto-select member(s).", c.members), Some(Color32::from_rgb(40, 160, 70))))
            }
            Some(c) => lines.push((
                format!(
                    "Design sections differ from the analysis sections for {} of {} member(s): see Design > Verify analysis vs design sections…",
                    c.differences.len(),
                    c.members
                ),
                Some(warn),
            )),
            None => {}
        }
        if !r.failed.is_empty() {
            lines.push((format!("{} member(s) have no passing section (heaviest of the list kept)", r.failed.len()), Some(Color32::from_rgb(220, 80, 80))));
        }
        for note in &r.notes {
            lines.push((format!("Note: {note}"), Some(Color32::from_rgb(230, 160, 40))));
        }
        if !applied {
            state.status = "Optimisation finished; the model changed meanwhile, so the result was not applied".into();
        }
        let ratio = |f: FrameId| r.members.iter().find(|m| m.frame == f).map_or(String::new(), |m| format!("{:.3}", m.ratio));
        let changes = r.changes.iter().map(|c| (c.frame_name.clone(), c.from_name.clone(), c.to_name.clone(), ratio(c.frame))).collect();
        Outcome { lines, changes }
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        self.poll(ctx, state);
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !self.open {
            return;
        }
        let model = &state.model;
        // Code, parameters and combinations come from the steel design settings.
        let combos = state.design.settings.steel_sources(model);
        let code = crate::design::steel_code_label(&state.design.settings);
        let members = model.frames.values().filter(|f| f.auto_select.is_some_and(|l| model.section_lists.contains(l))).count();
        let mut open = true;
        let mut start = None;
        let running = self.job.is_some();
        crate::util::dialog(ctx, "Optimise steel sections").open(&mut open).resizable(false).default_width(520.0).show(ctx, |ui| {
            ui.label(RichText::new(
                "Gives every frame with an auto-select list the lightest section of its list that passes the steel check, re-analysing until the sections stop changing.",
            ).weak());
            ui.add_space(4.0);
            ui.add_enabled_ui(!running, |ui| {
                egui::Grid::new("opt_settings").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.label("Design code");
                    ui.label(code).on_hover_text("Set in Design > Steel frame design > Steel design preferences (with the member overwrites)");
                    ui.end_row();
                    ui.label("Target ratio");
                    ui.add(egui::DragValue::new(&mut self.options.target_ratio).range(0.1..=2.0).speed(0.01).max_decimals(3));
                    ui.end_row();
                    ui.label("");
                    let mut repeat = !self.single_pass;
                    ui.checkbox(&mut repeat, "Re-analyse and repeat until sections match").on_hover_text(
                        "Analyse again with the chosen sections and pick again until analysis and design sections agree; off: one design pass with the forces of the current sections",
                    );
                    self.single_pass = !repeat;
                    ui.end_row();
                    ui.label("Maximum iterations");
                    ui.add_enabled(repeat, egui::DragValue::new(&mut self.options.max_iterations).range(1..=50));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut self.options.group_by_list, "Same section for every member of a list");
                    ui.end_row();
                });
                ui.add_space(2.0);
                let names: Vec<&str> = combos.iter().map(|c| model.source_name(*c)).collect();
                ui.label(RichText::new("Design combinations").strong());
                ui.label(if names.is_empty() { "none".to_string() } else { names.join(", ") })
                    .on_hover_text("Set in Design > Steel frame design > Select steel design combinations");
            });
            ui.add_space(4.0);
            ui.label(format!("{members} frame(s) with an auto-select list"));
            ui.horizontal(|ui| {
                if running {
                    ui.spinner();
                    let cap = if self.single_pass { 1 } else { self.options.max_iterations.max(1) };
                    let k = (self.progress.len() + 1).min(cap);
                    ui.add(egui::ProgressBar::new(self.progress.len() as f32 / cap as f32).desired_width(140.0).text(format!("Iteration {k} of at most {cap}")));
                    if ui.button("Stop").clicked() {
                        if let Some(j) = &self.job {
                            j.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                } else {
                    let can = members > 0 && !combos.is_empty() && state.job.is_none();
                    if ui.add_enabled(can, egui::Button::new("Optimise")).clicked() {
                        start = Some(combos.clone());
                    }
                    if members == 0 {
                        ui.label(RichText::new("Assign auto-select lists first (Assign > Auto-select list…)").weak());
                    } else if combos.is_empty() {
                        ui.label(RichText::new("Select at least one combination").weak());
                    }
                }
            });
            if !self.progress.is_empty() {
                ui.separator();
                let units = state.units();
                egui::Grid::new("opt_progress").num_columns(4).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
                    for h in ["Iteration", "Max ratio", &format!("Steel weight ({})", Quantity::Force.label(&units)), "Sections changed"] {
                        ui.label(RichText::new(h).weak());
                    }
                    ui.end_row();
                    for s in &self.progress {
                        ui.label(s.iteration.to_string());
                        ui.label(format!("{:.3}", s.max_ratio));
                        ui.label(fmt_num(units.to_display(Quantity::Force, s.total_weight)));
                        ui.label(s.changes.len().to_string());
                        ui.end_row();
                    }
                });
            }
            if let Some(o) = &self.outcome {
                ui.separator();
                for (text, color) in &o.lines {
                    match color {
                        Some(c) => ui.colored_label(*c, text),
                        None => ui.label(text),
                    };
                }
                if !o.changes.is_empty() {
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(format!("Changed members ({})", o.changes.len())).id_salt("opt_changes").show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("opt_changes_scroll").min_scrolled_height(160.0).max_height(160.0).show(ui, |ui| {
                            egui::Grid::new("opt_change_grid").num_columns(4).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
                                for h in ["Frame", "From", "To", "Ratio"] {
                                    ui.label(RichText::new(h).weak());
                                }
                                ui.end_row();
                                for (f, a, b, ratio) in &o.changes {
                                    ui.label(f);
                                    ui.label(a);
                                    ui.label(b);
                                    ui.label(ratio);
                                    ui.end_row();
                                }
                            });
                        });
                    });
                }
            }
        });
        if let Some(c) = start {
            self.start(ctx, state, c);
        }
        self.open = open;
    }
}

// ---- Design > Verify analysis vs design sections… ----------------------------

/// What the verify window asks the caller to do.
pub(crate) enum VerifyAction {
    /// Start the optimisation with re-analysis until the sections match.
    Repeat,
}

struct VerifyJob {
    rx: Receiver<Result<SectionComparison, String>>,
    results_rev: u64,
}

/// Compares the sections analysed with the sections the steel design picks
/// from each auto-select list with those forces.
#[derive(Default)]
pub(crate) struct VerifyWindow {
    pub open: bool,
    job: Option<VerifyJob>,
    /// The comparison and the `State::results_rev` of the analysis it used.
    result: Option<(u64, Result<SectionComparison, String>)>,
    /// An analysis was started from the window; compare once it is done.
    analysing: bool,
}

impl VerifyWindow {
    pub fn open(&mut self) {
        self.open = true;
    }

    /// The comparison of the current analysis, when there is one.
    pub fn current(&self, state: &State) -> Option<&Result<SectionComparison, String>> {
        state.results.as_ref()?;
        self.result.as_ref().filter(|r| r.0 == state.results_rev).map(|r| &r.1)
    }

    fn start(&mut self, ctx: &Context, state: &State) {
        let Some(results) = state.results.clone() else { return };
        let model = state.model.clone();
        let settings = state.design.settings.steel.clone();
        let combos = state.design.settings.steel_sources(&model);
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = compare_sections(&model, &settings, &combos, &results, &OptimizeOptions::default());
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.job = Some(VerifyJob { rx, results_rev: state.results_rev });
    }

    fn poll(&mut self, state: &mut State) {
        let Some(job) = &self.job else { return };
        let Ok(r) = job.rx.try_recv() else { return };
        let rev = job.results_rev;
        self.job = None;
        state.status = match &r {
            Ok(c) if c.matches() => format!("Analysis and design sections match ({} auto-select member(s))", c.members),
            Ok(c) => format!("Design sections differ from the analysis sections for {} of {} member(s)", c.differences.len(), c.members),
            Err(e) => format!("Verify sections: {e}"),
        };
        self.result = Some((rev, r));
    }

    /// Draws the window; returns what the caller should start.
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State, optimising: bool) -> Option<VerifyAction> {
        self.poll(state);
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !self.open {
            self.analysing = false;
            return None;
        }
        // Compare as soon as there are results the window has not compared yet.
        let stale = state.results.is_some() && self.current(state).is_none();
        if stale && self.job.as_ref().is_none_or(|j| j.results_rev != state.results_rev) && !optimising {
            self.start(ctx, state);
            self.analysing = false;
        }
        let mut action = None;
        let mut open = true;
        let members = state.model.frames.values().filter(|f| f.auto_select.is_some()).count();
        crate::util::dialog(ctx, "Verify analysis vs design sections").open(&mut open).default_width(520.0).show(ctx, |ui| {
            ui.label(RichText::new(
                "Steel design picks each auto-select member's section with the forces of the last analysis. Where it picks a different section than the one analysed, the forces no longer belong to the design sections.",
            ).weak());
            ui.add_space(4.0);
            if state.results.is_none() {
                ui.label("No analysis results: the comparison needs the forces of the current sections.");
                ui.horizontal(|ui| {
                    let busy = state.job.is_some() || self.analysing;
                    if ui.add_enabled(!busy, egui::Button::new("Run analysis")).clicked() {
                        state.run_analysis(ctx);
                        self.analysing = true;
                    }
                    if busy {
                        ui.spinner();
                        ui.label("Analysing…");
                    }
                });
                return;
            }
            if members == 0 {
                ui.label(RichText::new("No frame has an auto-select list (Assign > Auto-select list…): analysis and design sections are the same.").weak());
            }
            if self.job.is_some() || optimising {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if optimising { "Optimising…" } else { "Checking the auto-select members…" });
                });
            }
            let Some(result) = self.current(state).cloned() else { return };
            let c = match result {
                Ok(c) => c,
                Err(e) => {
                    ui.colored_label(Color32::from_rgb(220, 80, 80), format!("Cannot compare: {e}"));
                    return;
                }
            };
            if c.matches() {
                ui.colored_label(Color32::from_rgb(40, 160, 70), format!("All {} auto-select member(s): the design section is the section analysed.", c.members));
            } else {
                ui.colored_label(
                    Color32::from_rgb(230, 160, 40),
                    format!("{} of {} auto-select member(s) have a design section that differs from the analysis section.", c.differences.len(), c.members),
                );
            }
            if !c.no_passing.is_empty() {
                ui.colored_label(Color32::from_rgb(220, 80, 80), format!("{} member(s) have no passing section in their list (the heaviest is shown).", c.no_passing.len()));
            }
            for n in &c.notes {
                ui.label(RichText::new(format!("Note: {n}")).weak());
            }
            if !c.differences.is_empty() {
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("verify_rows").max_height(260.0).show(ui, |ui| {
                    egui::Grid::new("verify_grid").num_columns(3).striped(true).spacing([18.0, 2.0]).show(ui, |ui| {
                        for h in ["Frame", "Analysis section", "Design section"] {
                            ui.label(RichText::new(h).weak());
                        }
                        ui.end_row();
                        for d in &c.differences {
                            if ui.selectable_label(state.selection.frames.contains(&d.frame), &d.frame_name).clicked() {
                                state.selection.clear();
                                state.selection.frames.insert(d.frame);
                            }
                            ui.label(&d.from_name);
                            ui.label(&d.to_name);
                            ui.end_row();
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Select these frames").clicked() {
                        state.selection.clear();
                        state.selection.frames = c.differences.iter().map(|d| d.frame).collect();
                    }
                    let can = !optimising && state.job.is_none();
                    if ui
                        .add_enabled(can, egui::Button::new("Re-analyse and repeat until sections match"))
                        .on_hover_text("Run the optimisation: assign the design sections, analyse again and repeat until nothing changes (one undo step)")
                        .clicked()
                    {
                        action = Some(VerifyAction::Repeat);
                    }
                    if ui
                        .add_enabled(can, egui::Button::new("Use design sections"))
                        .on_hover_text("Give these frames their design sections without re-analysing (the analysis results are cleared)")
                        .clicked()
                    {
                        let changes: Vec<(FrameId, SectionId)> = c.differences.iter().map(|d| (d.frame, d.to)).collect();
                        state.edit(&format!("Assigned the design sections of {} frame(s)", changes.len()), |m| {
                            for (f, sec) in &changes {
                                if let Some(fr) = m.frames.get_mut(*f) {
                                    fr.section = *sec;
                                }
                            }
                        });
                    }
                });
            }
        });
        self.open = open;
        action
    }
}
