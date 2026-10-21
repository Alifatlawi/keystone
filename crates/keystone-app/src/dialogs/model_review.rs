//! The model review window (Analyze > Model review…): the reviewer-style
//! checklist of `keystone_session::review` grouped by category with pass,
//! note, warning and fail marks. Clicking an item selects its objects and
//! frames them in the active view; the review copies or saves as Markdown,
//! and the design criteria and assumptions record opens beside it.
//!
//! The review follows the model: it is computed again whenever the model or
//! the analysis results change (and on Re-run, for checks run since).

use crate::state::State;
use eframe::egui::{self, Color32, Context, Id, RichText, Ui};
use keystone_session::review::{Category, ModelReview, RANGES_NOTE, Status};

#[derive(Clone, Default)]
struct Win {
    open: bool,
    review: Option<ModelReview>,
    /// (model, results) revisions the review was made for, and whether the
    /// last analysis had failed.
    revs: (u64, u64, bool),
    /// Hidden statuses, in `Status::ALL` order.
    hide: [bool; 4],
    selected: Option<usize>,
    /// The design criteria and assumptions window, with its Markdown.
    basis: Option<String>,
}

fn win_id() -> Id {
    Id::unique("keystone_model_review_window")
}

/// Opens the window (the review is made on the next frame).
pub fn open(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(win_id(), Win { open: true, ..Win::default() }));
}

/// Default file names offered by Save….
const REVIEW_FILE: &str = "model-review.md";
const BASIS_FILE: &str = "design-criteria.md";

fn color(status: Status, ui: &Ui) -> Color32 {
    match status {
        Status::Fail => ui.visuals().error_fg_color,
        Status::Warn => ui.visuals().warn_fg_color,
        Status::Note => ui.visuals().weak_text_color(),
        Status::Pass => {
            if ui.visuals().dark_mode {
                Color32::from_rgb(110, 190, 120)
            } else {
                Color32::from_rgb(40, 130, 60)
            }
        }
    }
}

fn save(state: &mut State, text: String, file: &str, what: &str) {
    if let Some(path) = rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_file_name(file).save_file() {
        state.status = match std::fs::write(&path, text) {
            Ok(()) => format!("Saved the {what} to {}", path.display()),
            Err(e) => format!("Could not save the {what}: {e}"),
        };
    }
}

pub fn show(ctx: &Context, state: &mut State) {
    let Some(mut win) = ctx.data(|d| d.get_temp::<Win>(win_id())) else { return };
    if !win.open {
        return;
    }
    let revs = (state.model_rev, state.results_rev, state.session.analysis_error().is_some());
    let analysing = state.is_analysing();
    if (win.review.is_none() || win.revs != revs) && !analysing {
        win.review = Some(state.session.model_review());
        win.revs = revs;
        win.selected = None;
    }
    let mut open = true;
    let mut clicked: Option<usize> = None;
    let mut rerun = false;
    let mut run = false;
    crate::util::dialog(ctx, "Model review").open(&mut open).default_width(660.0).default_height(560.0).show(ctx, |ui| {
        let Some(review) = &win.review else { return };
        ui.horizontal(|ui| {
            if analysing {
                ui.spinner();
                ui.label("Analysing…");
            } else if !review.analysed && ui.button("Run analysis").on_hover_text("Analyse the model, then review the results").clicked() {
                run = true;
            }
            if ui.button("Re-run review").on_hover_text("Review the model again (after a deflection or drift check, for example)").clicked() {
                rerun = true;
            }
            if ui.button("Copy Markdown").on_hover_text("Copy the review as Markdown for the calculation package").clicked() {
                ui.ctx().copy_text(review.to_markdown(&state.model));
                state.status = "Model review copied to the clipboard".into();
            }
            if ui.button("Save…").on_hover_text("Save the review as a Markdown file").clicked() {
                let text = review.to_markdown(&state.model);
                save(state, text, REVIEW_FILE, "model review");
            }
            if ui.button("Design criteria…").on_hover_text("The design criteria and assumptions record (codes, materials, loads, analysis options)").clicked() {
                win.basis = Some(state.session.design_basis().to_markdown());
            }
        });
        let counts = review.counts();
        ui.horizontal(|ui| {
            for (k, status) in Status::ALL.into_iter().enumerate() {
                let mut show = !win.hide[k];
                if ui
                    .checkbox(&mut show, RichText::new(format!("{} ({})", status.label(), counts[k])).color(color(status, ui)))
                    .on_hover_text(format!("Show or hide the items marked {}", status.label().to_lowercase()))
                    .changed()
                {
                    win.hide[k] = !show;
                }
            }
        });
        if !review.analysed && !analysing {
            ui.label(RichText::new("No analysis results: the checks that need them are notes.").color(ui.visuals().warn_fg_color));
        }
        // Out-of-date badges: results or design runs older than the model.
        for note in state.session.out_of_date_notes() {
            ui.label(RichText::new(note).color(ui.visuals().warn_fg_color));
        }
        ui.label(RichText::new(RANGES_NOTE).small().color(ui.visuals().weak_text_color()));
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for cat in Category::ALL {
                let group: Vec<usize> = (0..review.items.len())
                    .filter(|&n| review.items[n].category == cat && !win.hide[Status::ALL.iter().position(|s| *s == review.items[n].status).unwrap_or(0)])
                    .collect();
                if group.is_empty() {
                    continue;
                }
                let worst = group.iter().map(|&n| review.items[n].status).min().unwrap_or(Status::Pass);
                let n = |s: Status| review.category(cat).filter(|i| i.status == s).count();
                let mut parts = Vec::new();
                for s in Status::ALL {
                    if n(s) > 0 {
                        parts.push(format!("{} {}", n(s), s.label().to_lowercase()));
                    }
                }
                let title = RichText::new(format!("{}  ({})", cat.label(), parts.join(", "))).strong().color(color(worst, ui));
                egui::CollapsingHeader::new(title)
                    .id_salt(("review", cat as usize))
                    .default_open(matches!(worst, Status::Fail | Status::Warn))
                    .show(ui, |ui| {
                        for k in group {
                            let item = &review.items[k];
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(item.status.tag()).small().strong().color(color(item.status, ui)));
                                ui.label(RichText::new(&item.title).strong());
                                if !item.objects.is_empty() {
                                    ui.label(RichText::new(format!("{} object(s)", item.objects.len())).small().color(ui.visuals().weak_text_color()));
                                }
                            });
                            let r = ui.selectable_label(win.selected == Some(k), &item.message);
                            let r = if item.objects.is_empty() { r } else { r.on_hover_text("Select these objects and zoom to them") };
                            if r.clicked() {
                                clicked = Some(k);
                            }
                            ui.add_space(3.0);
                        }
                    });
            }
        });
        ui.separator();
        ui.label(format!("{}: {}", review.title, review.summary()));
    });
    if let Some(k) = clicked {
        win.selected = Some(k);
        if let Some(item) = win.review.as_ref().map(|r| r.items[k].clone()) {
            if !item.objects.is_empty() {
                crate::dialogs::model_check::select(state, &item.objects);
                state.status = format!("{}: {} object(s) selected", item.title, item.objects.len());
            }
        }
    }
    if run {
        state.run_analysis(ctx);
    }
    if rerun {
        win.review = None;
    }
    // The design criteria and assumptions record.
    if let Some(text) = win.basis.clone() {
        let mut basis_open = true;
        crate::util::dialog(ctx, "Design criteria and assumptions").open(&mut basis_open).default_width(620.0).default_height(520.0).show(ctx, |ui| {
            ui.label("Generated from the model for the calculation package: check it and add what the model does not hold (geotechnical data, exposure, fire).");
            ui.horizontal(|ui| {
                if ui.button("Copy Markdown").clicked() {
                    ui.ctx().copy_text(text.clone());
                    state.status = "Design criteria copied to the clipboard".into();
                }
                if ui.button("Save…").clicked() {
                    save(state, text.clone(), BASIS_FILE, "design criteria");
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut shown = text.as_str();
                ui.add(egui::TextEdit::multiline(&mut shown).desired_width(f32::INFINITY));
            });
        });
        if !basis_open {
            win.basis = None;
        }
    }
    win.open = open;
    ctx.data_mut(|d| d.insert_temp(win_id(), win));
}
