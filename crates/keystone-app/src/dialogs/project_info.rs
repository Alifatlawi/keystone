//! File › Project information…: the project data printed on the report
//! cover, in the page header and in the project information chapter.
//! Edits a copy; OK / Cancel / Apply, each apply one undo step that keeps
//! the analysis results.

use super::*;
use keystone_core::ProjectInfo;

#[derive(Default)]
pub struct ProjectInfoDialog {
    pub open: bool,
    draft: ProjectInfo,
    /// The information as last applied (or as opened).
    original: ProjectInfo,
    unsaved: widgets::Unsaved<()>,
}

impl ProjectInfoDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.draft = state.model.project.clone().unwrap_or_default();
        self.original = self.draft.clone();
        self.unsaved.clear();
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        let (mut apply, mut close) = (false, false);
        let dirty = self.draft != self.original;
        crate::util::dialog(ctx, "Project information").open(&mut open).default_width(520.0).resizable(false).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Project information") {
                Some((widgets::Answer::Apply, _)) => (apply, close) = (true, true),
                Some((widgets::Answer::Discard, _)) => close = true,
                _ => {}
            }
            widgets::window_body(ui, |ui| {
                ui.label(RichText::new("Printed on the report cover, in the page header and in the project information chapter.").small().weak());
                ui.add_space(4.0);
                let today = keystone_report::today();
                egui::Grid::new("project_info_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    for (label, value) in self.draft.fields_mut() {
                        let name = ui.label(label).id;
                        if label == "Notes" {
                            ui.add(egui::TextEdit::multiline(value).desired_rows(4).desired_width(360.0).hint_text("Scope, purpose of this issue or revision")).labelled_by(name);
                        } else if label == "Date" {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(value).desired_width(250.0).hint_text("the printing date when empty")).labelled_by(name);
                                if ui.button("Today").on_hover_text(format!("Set the date to {today}")).clicked() {
                                    *value = today.clone();
                                }
                            });
                        } else {
                            ui.add(egui::TextEdit::singleline(value).desired_width(360.0)).labelled_by(name);
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Model: {}", state.model.title)).small().weak());
            });
            match widgets::edit_footer(ui, dirty, None) {
                Some(widgets::Footer::Ok) => (apply, close) = (true, true),
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => close = true,
                None => {}
            }
        });
        if apply && dirty {
            let changed = state.session.set_project_info(self.draft.clone());
            state.apply(Ok(changed));
            // Read back what was stored (trimmed fields).
            self.draft = state.model.project.clone().unwrap_or_default();
            self.original = self.draft.clone();
        }
        if !open && !close && !apply && self.unsaved.request(widgets::Pending::Close, dirty).is_some() {
            close = true;
        }
        if close {
            self.open = false;
            self.unsaved.clear();
        }
    }
}
