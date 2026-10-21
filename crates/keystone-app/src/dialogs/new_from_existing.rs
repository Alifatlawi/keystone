//! File › New from an existing model…: a new, unsaved model with the
//! definitions of a model the engineer chooses (an office's usual
//! materials, sections, load patterns, cases and combinations) and none of
//! its geometry. The window lists what is copied with the counts and what
//! is not, before anything changes; Create replaces the open model (asking
//! about unsaved changes first). The copy itself is
//! `keystone_session::definitions`.

use crate::theme;
use eframe::egui::{self, Context, RichText, Ui};
use keystone_core::Model;
use keystone_design::DesignSettings;
use keystone_session::definitions::{self, CopyOptions};
use std::path::{Path, PathBuf};

/// The model a new one is made from.
struct Source {
    path: PathBuf,
    model: Box<Model>,
    design: Box<DesignSettings>,
}

#[derive(Default)]
pub struct NewFromExistingDialog {
    pub open: bool,
    source: Option<Source>,
    error: Option<String>,
    pub options: CopyOptions,
}

/// What is never copied (said in the window so nothing is a surprise).
const NOT_COPIED: &[&str] = &[
    "Joints, frames, areas and openings",
    "Supports, releases and other assignments to objects",
    "Loads on objects and floor load areas",
    "Groups, section cuts and result lines",
    "Automatic seismic, wind, snow and earth pressure loads (their load patterns and cases are copied)",
    "Project information and analysis results",
];

impl NewFromExistingDialog {
    /// Opens the window, with `source` already chosen when given.
    pub fn open(&mut self, source: Option<&Path>) {
        self.open = true;
        self.error = None;
        if let Some(p) = source {
            self.set_source(p);
        }
    }

    /// Reads the model at `path` as the source (an error is shown in the window).
    pub fn set_source(&mut self, path: &Path) {
        match keystone_io::load_document(path) {
            Ok(doc) => {
                self.source = Some(Source { path: path.to_path_buf(), model: Box::new(doc.model), design: Box::new(doc.design) });
                self.error = None;
            }
            Err(e) => {
                self.source = None;
                self.error = Some(format!("Could not read {}: {e}", path.display()));
            }
        }
    }

    /// The chosen file, if any.
    pub fn source_path(&self) -> Option<&Path> {
        self.source.as_ref().map(|s| s.path.as_path())
    }

    /// The new model and its design settings, for the chosen source.
    pub fn build(&self) -> Option<(Model, DesignSettings)> {
        let s = self.source.as_ref()?;
        let model = definitions::definitions_of(&s.model, "Untitled", self.options);
        let design = definitions::design_of(&s.design, &model);
        Some((model, design))
    }

    /// Shows the window; returns the new model when Create is clicked.
    pub fn show(&mut self, ctx: &Context) -> Option<(Model, DesignSettings)> {
        if !self.open {
            return None;
        }
        let mut open = true;
        let mut created = None;
        let mut cancel = false;
        crate::util::dialog(ctx, "New from an existing model").open(&mut open).collapsible(false).resizable(false).default_width(640.0).show(ctx, |ui| {
            theme::hint(ui, "Starts a new, unsaved model with the definitions of a model you choose, and none of its geometry: useful for an office's usual materials, sections, loads and combinations.");
            ui.add_space(theme::tokens().space_md);
            self.source_row(ui);
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(theme::tokens().space_sm);
            crate::widgets::window_body(ui, |ui| self.lists(ui));
            ui.separator();
            let w = theme::tokens().footer_button_width;
            crate::widgets::footer_row(ui, 2, |ui| {
                if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(w, 0.0))).clicked() {
                    cancel = true;
                }
                let ready = self.source.is_some();
                let r = ui.add_enabled(ready, egui::Button::new("Create").min_size(egui::vec2(w, 0.0)));
                if !ready {
                    r.on_disabled_hover_text("Choose the model to copy from first");
                } else if r.clicked() {
                    created = self.build();
                }
            });
        });
        if created.is_some() || cancel || !open {
            self.open = false;
        }
        created
    }

    fn source_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Copy from");
            let text = self.source.as_ref().map_or_else(|| "No model chosen".to_string(), |s| s.path.display().to_string());
            let mut shown = text.clone();
            ui.add(egui::TextEdit::singleline(&mut shown).desired_width(430.0).interactive(false));
            if ui.button("Choose…").on_hover_text("Choose a Keystone model (.ksm)").clicked() {
                let mut d = rfd::FileDialog::new().add_filter("Keystone model", &[keystone_io::EXTENSION]);
                if let Some(dir) = self.source.as_ref().and_then(|s| s.path.parent()) {
                    d = d.set_directory(dir);
                }
                if let Some(p) = d.pick_file() {
                    self.set_source(&p);
                }
            }
        });
    }

    fn lists(&mut self, ui: &mut Ui) {
        let items = self.source.as_ref().map(|s| definitions::copied_items(&s.model, self.options)).unwrap_or_default();
        let options = &mut self.options;
        let chosen = self.source.is_some();
        crate::widgets::two_columns(ui, |ui, col| {
            ui.set_width(300.0);
            if col == 0 {
                theme::section_heading(ui, "Copied");
                if !chosen {
                    theme::hint(ui, "Choose a model to see what it holds.");
                    return;
                }
                egui::Grid::new("copied_items").num_columns(2).striped(true).spacing(egui::vec2(16.0, 3.0)).show(ui, |ui| {
                    for it in &items {
                        ui.label(it.what);
                        ui.label(RichText::new(it.count.to_string()).weak());
                        ui.end_row();
                    }
                });
            } else {
                theme::section_heading(ui, "Also copied when ticked");
                ui.checkbox(&mut options.grid_and_storeys, "Grid systems and storeys (no objects)");
                ui.checkbox(&mut options.report_layout, "Report layout (chapters and page settings)");
                theme::section_heading(ui, "Not copied");
                for t in NOT_COPIED {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new("–").weak());
                        theme::hint(ui, *t);
                    });
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_from_a_chosen_model_without_geometry() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
        let mut d = NewFromExistingDialog::default();
        assert!(d.build().is_none(), "nothing before a model is chosen");
        d.open(Some(&path));
        assert!(d.open && d.source_path().is_some());
        let (m, design) = d.build().expect("a model");
        let src = keystone_io::load_document(&path).unwrap();
        assert!(m.joints.is_empty() && m.frames.is_empty());
        assert_eq!(m.sections, src.model.sections);
        assert_eq!(m.combos, src.model.combos);
        assert_eq!(design.steel.code, src.design.steel.code);
        d.set_source(Path::new("missing.ksm"));
        assert!(d.error.is_some() && d.build().is_none());
    }
}
