//! File › Report…: the report editor. On the left the chapter tree with a
//! check box per chapter (grouped as front matter, model data, loads,
//! results and design), in the middle the options of the selected chapter
//! (load cases and combinations, a group, full tables) and the paper, on
//! the right the outline and a preview of the laid-out pages, refreshed
//! when the model, the results or the settings change. Export PDF… and
//! Export Word… write the report as shown. The settings are edited as a
//! copy and saved with the model by OK / Apply (one undo step, results
//! kept).

use super::report_preview;
use super::*;
use keystone_core::{ChapterKind, Named, PageSize, ReportPart, ReportSettings, ResultSource};
use keystone_report::{BuildOptions, Layout, Report, build_report};
use keystone_session::DesignKind;

/// What the preview was built from.
#[derive(Clone, PartialEq)]
struct Key {
    model_rev: u64,
    results_rev: u64,
    design: Vec<u64>,
    settings: ReportSettings,
}

struct Preview {
    key: Key,
    report: Report,
    layout: Layout,
}

pub struct ReportDialog {
    pub open: bool,
    draft: ReportSettings,
    original: ReportSettings,
    selected: ChapterKind,
    page: usize,
    preview: Option<Preview>,
    unsaved: widgets::Unsaved<()>,
    /// The last file written: what it was built from, its name and when.
    exported: Option<(Key, String, String)>,
}

impl Default for ReportDialog {
    fn default() -> Self {
        Self {
            open: false,
            draft: ReportSettings::default(),
            original: ReportSettings::default(),
            selected: ChapterKind::Cover,
            page: 0,
            preview: None,
            unsaved: widgets::Unsaved::default(),
            exported: None,
        }
    }
}

/// The design runs a report shows (changes when a design is run again).
fn design_key(state: &State) -> Vec<u64> {
    DesignKind::ALL.iter().map(|&k| state.session.valid_run(k).map_or(0, |r| r.elapsed_ms.to_bits() ^ r.rows.len() as u64)).collect()
}

impl ReportDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.draft = state.model.report_settings();
        self.original = self.draft.clone();
        self.page = 0;
        self.unsaved.clear();
    }

    fn key(&self, state: &State) -> Key {
        Key { model_rev: state.model_rev, results_rev: state.results_rev, design: design_key(state), settings: self.draft.clone() }
    }

    /// The report and its pages for the current settings (rebuilt when stale).
    fn refresh(&mut self, state: &State) {
        let key = self.key(state);
        if self.preview.as_ref().is_some_and(|p| p.key == key) {
            return;
        }
        let report = build_report(&state.session, &self.draft, &BuildOptions::default());
        let layout = keystone_report::layout(&report);
        self.page = self.page.min(layout.pages.len().saturating_sub(1));
        self.preview = Some(Preview { key, report, layout });
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        self.refresh(state);
        let mut open = true;
        let (mut apply, mut close) = (false, false);
        let dirty = self.draft != self.original;
        crate::util::dialog(ctx, "Report").open(&mut open).default_size([1000.0, 760.0]).resizable(true).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Report") {
                Some((widgets::Answer::Apply, _)) => (apply, close) = (true, true),
                Some((widgets::Answer::Discard, _)) => close = true,
                _ => {}
            }
            self.paper_row(ui, state);
            ui.separator();
            // The three columns take what the screen leaves for the paper row and the footer.
            let height = (ui.ctx().content_rect().height() - 330.0).clamp(320.0, 640.0);
            // A bounded row: its vertical separators would otherwise fill the screen's height.
            let row = egui::vec2(ui.available_width().min(1200.0), height);
            ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.set_max_height(height);
                ui.vertical(|ui| {
                    ui.set_width(240.0);
                    ui.set_height(height);
                    egui::ScrollArea::vertical().id_salt("report_tree").max_height(height).auto_shrink([false, false]).show(ui, |ui| self.tree(ui, state));
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(290.0);
                    ui.set_height(height);
                    egui::ScrollArea::vertical().id_salt("report_options").max_height(height).auto_shrink([false, false]).show(ui, |ui| self.options(ui, state));
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_height(height);
                    self.preview_panel(ui, height);
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Export PDF…").on_hover_text("Write the report as shown as a PDF file").clicked() {
                    self.export(state, false);
                }
                if ui.button("Export Word…").on_hover_text("Write the report as a Word document (.docx); Word builds the contents when it opens the file").clicked() {
                    self.export(state, true);
                }
                if let Some(p) = &self.preview {
                    ui.weak(format!("{} chapters, {} pages", p.report.chapters.len(), p.layout.pages.len()));
                }
            });
            self.freshness_row(ui, state);
            match widgets::edit_footer(ui, dirty, None) {
                Some(widgets::Footer::Ok) => (apply, close) = (true, true),
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => close = true,
                None => {}
            }
        });
        if apply && dirty {
            let changed = state.session.set_report_settings(self.draft.clone());
            state.apply(Ok(changed));
            self.draft = state.model.report_settings();
            self.original = self.draft.clone();
        }
        if !open && !close && !apply && self.unsaved.request(widgets::Pending::Close, dirty).is_some() {
            close = true;
        }
        if close {
            self.open = false;
            self.preview = None;
            self.unsaved.clear();
        }
    }

    fn paper_row(&mut self, ui: &mut Ui, state: &State) {
        ui.horizontal(|ui| {
            ui.label("Paper");
            egui::ComboBox::from_id_salt("report_page").selected_text(self.draft.page.label()).width(170.0).show_ui(ui, |ui| {
                for p in PageSize::ALL {
                    ui.selectable_value(&mut self.draft.page, p, p.label());
                }
            });
            ui.radio_value(&mut self.draft.landscape, false, "Portrait");
            ui.radio_value(&mut self.draft.landscape, true, "Landscape");
            ui.separator();
            if ui.button("Default contents").on_hover_text("Every chapter switched on, in the default order, without filters").clicked() {
                self.draft = ReportSettings::defaults(state.model.display_units.is_metric());
            }
            ui.separator();
            match &state.model.project {
                None => {
                    ui.colored_label(ui.visuals().warn_fg_color, "No project information yet: File › Project information…");
                }
                Some(p) => {
                    ui.weak(format!("Project: {}", if p.name.is_empty() { "(no name)" } else { &p.name }));
                }
            }
        });
    }

    fn tree(&mut self, ui: &mut Ui, state: &State) {
        ui.label(RichText::new("Chapters").strong());
        for part in ReportPart::ALL {
            egui::CollapsingHeader::new(part.label()).id_salt(("report_part", part.label())).default_open(true).show(ui, |ui| {
                let kinds: Vec<ChapterKind> = self.draft.chapters.iter().map(|c| c.kind).filter(|k| k.part() == part).collect();
                for kind in kinds {
                    ui.horizontal(|ui| {
                        let ch = self.draft.chapter_mut(kind);
                        ui.checkbox(&mut ch.include, "").on_hover_text("Include in the report");
                        let text = if availability(state, kind).is_some() { RichText::new(kind.label()).weak() } else { RichText::new(kind.label()) };
                        if ui.selectable_label(self.selected == kind, text).clicked() {
                            self.selected = kind;
                            self.go_to(kind);
                        }
                    });
                }
            });
        }
    }

    /// Shows the page the chapter starts on.
    fn go_to(&mut self, kind: ChapterKind) {
        let Some(p) = &self.preview else { return };
        let page = match kind {
            ChapterKind::Cover => Some(0),
            ChapterKind::Contents => p.layout.pages.iter().position(|pg| pg.kind == keystone_report::layout::PageKind::Contents),
            k => p.layout.outline.iter().find(|e| e.level == 1 && e.title.split_once(' ').is_some_and(|(_, t)| t == k.label())).map(|e| e.page),
        };
        if let Some(page) = page {
            self.page = page;
        }
    }

    fn options(&mut self, ui: &mut Ui, state: &State) {
        let kind = self.selected;
        ui.label(RichText::new(kind.label()).strong());
        let model = &state.model;
        let ch = self.draft.chapter_mut(kind);
        ui.checkbox(&mut ch.include, "Print this chapter");
        if let Some(why) = availability(state, kind) {
            ui.label(RichText::new(why).small().color(ui.visuals().warn_fg_color));
        }
        ui.label(RichText::new(description(kind)).small().weak());
        ui.add_space(6.0);
        if kind.uses_sources() {
            ui.label(RichText::new("Load cases and combinations").strong());
            let sources: Vec<(ResultSource, String)> = model
                .cases
                .iter()
                .filter(|(_, c)| !matches!(c.kind, keystone_core::LoadCaseKind::Modal { .. }))
                .map(|(id, c)| (ResultSource::Case(id), c.name.clone()))
                .chain(model.combos.iter().map(|(id, c)| (ResultSource::Combo(id), c.name.clone())))
                .collect();
            let mut all = ch.sources.is_none();
            if ui.radio_value(&mut all, true, "All with results").clicked() {
                ch.sources = None;
            }
            // Choosing starts from every case and combination; untick the ones to leave out.
            if ui.radio_value(&mut all, false, "Only these:").clicked() && ch.sources.is_none() {
                ch.sources = Some(sources.iter().map(|s| s.0).collect());
            }
            if let Some(chosen) = ch.sources.as_mut() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("report_sources").max_height(220.0).show(ui, |ui| {
                        for (src, name) in sources {
                            let mut on = chosen.contains(&src);
                            if ui.checkbox(&mut on, name).changed() {
                                if on {
                                    chosen.push(src);
                                } else {
                                    chosen.retain(|s| *s != src);
                                }
                            }
                        }
                    });
                });
            }
            ui.add_space(6.0);
        }
        if kind.uses_group() {
            ui.label(RichText::new("Objects").strong());
            let label = |g: Option<keystone_core::GroupId>| g.and_then(|g| model.groups.get(g)).map_or("All objects".to_string(), |g| format!("Group {}", g.name()));
            egui::ComboBox::from_id_salt("report_group").selected_text(label(ch.group)).width(220.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut ch.group, None, "All objects");
                for (id, g) in model.groups.iter() {
                    ui.selectable_value(&mut ch.group, Some(id), format!("Group {}", g.name()));
                }
            });
            if model.groups.is_empty() {
                ui.label(RichText::new("Define groups (Define › Groups…) to print part of the model.").small().weak());
            }
            ui.add_space(6.0);
        }
        if kind.has_full_tables() {
            ui.checkbox(&mut ch.full_tables, "Print the full table (every object and case)")
                .on_hover_text("After the extremes; long for large models (limited to 20,000 rows)");
        }
    }

    fn preview_panel(&mut self, ui: &mut Ui, height: f32) {
        let Some(p) = &self.preview else { return };
        let pages = p.layout.pages.len();
        let mut page = self.page;
        ui.horizontal(|ui| {
            if ui.add_enabled(page > 0, egui::Button::new("Previous")).clicked() {
                page -= 1;
            }
            ui.label(format!("Page {} of {pages}", page + 1));
            if ui.add_enabled(page + 1 < pages, egui::Button::new("Next")).clicked() {
                page += 1;
            }
            let current = p.layout.outline.iter().rev().find(|e| e.level == 1 && e.page <= page).map_or("Cover and contents".to_string(), |e| e.title.clone());
            egui::ComboBox::from_id_salt("report_outline").selected_text(current).width(240.0).show_ui(ui, |ui| {
                for e in &p.layout.outline {
                    let text = if e.level == 1 { RichText::new(&e.title).strong() } else { RichText::new(format!("    {}", e.title)) };
                    if ui.selectable_label(false, text).clicked() {
                        page = e.page;
                    }
                }
            });
        });
        // As tall as the column; as wide as the page's proportions allow, at most 620 points.
        let h = (height - 40.0).max(200.0);
        let w = (h * (p.layout.width / p.layout.height) as f32).min(620.0);
        let size = egui::vec2(w.max(360.0), h);
        let r = report_preview::page(ui, &p.layout, page, size);
        // Page Down / Page Up turn pages while the pointer is on the page.
        if r.hovered() {
            let (next, prev) = ui.input(|i| (i.key_pressed(egui::Key::PageDown), i.key_pressed(egui::Key::PageUp)));
            if next && page + 1 < pages {
                page += 1;
            } else if prev && page > 0 {
                page -= 1;
            }
        }
        self.page = page;
    }

    /// Out-of-date badges: results or design older than the model, and the
    /// last exported file older than the model, its results or the settings.
    fn freshness_row(&self, ui: &mut Ui, state: &State) {
        let warn = ui.visuals().warn_fg_color;
        for note in state.session.out_of_date_notes() {
            ui.label(RichText::new(format!("{note} The report prints this state.")).color(warn));
        }
        if let Some((key, file, at)) = &self.exported {
            if *key == self.key(state) {
                ui.weak(format!("Exported to {file} at {at}: it matches the model, results and settings shown."));
            } else {
                ui.label(RichText::new(format!("The report exported to {file} at {at} is out of date: the model, the results or the report settings changed since. Export it again.")).color(warn));
            }
        }
    }

    fn export(&mut self, state: &mut State, word: bool) {
        self.refresh(state);
        let Some(p) = &self.preview else { return };
        let stem = state.session.path.as_ref().and_then(|p| p.file_stem()).map_or("report".to_string(), |s| format!("{}-report", s.to_string_lossy()));
        let (filter, ext) = if word { ("Word document", "docx") } else { ("PDF document", "pdf") };
        let Some(path) = rfd::FileDialog::new().add_filter(filter, &[ext]).set_file_name(format!("{stem}.{ext}")).save_file() else { return };
        let bytes = if word { keystone_report::write_docx(&p.report) } else { keystone_report::pdf_from_layout(&p.layout, &p.report) };
        let key = p.key.clone();
        state.status = match std::fs::write(&path, bytes) {
            Ok(()) => {
                let file = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                self.exported = Some((key, file, keystone_session::recovery::format_time(std::time::SystemTime::now())));
                format!("Saved the report to {}", path.display())
            }
            Err(e) => format!("Could not save the report: {e}"),
        };
    }
}

/// Why a chapter will be empty or left out now, if it will.
fn availability(state: &State, kind: ChapterKind) -> Option<String> {
    let model = &state.model;
    let results = state.session.results.as_deref();
    match kind {
        ChapterKind::AnalysisSummary
        | ChapterKind::Reactions
        | ChapterKind::Displacements
        | ChapterKind::MemberForces
        | ChapterKind::ResultDiagrams
        | ChapterKind::Compliance
            if results.is_none() =>
        {
            Some("No analysis results: run the analysis to fill this chapter.".into())
        }
        ChapterKind::Modal if results.is_none_or(|r| !model.cases.ids().any(|c| r.modal(c).is_some())) => {
            Some("Left out: no modal case has results.".into())
        }
        ChapterKind::SteelDesign | ChapterKind::ConcreteDesign => {
            let k = if kind == ChapterKind::SteelDesign { DesignKind::Steel } else { DesignKind::Concrete };
            if keystone_session::design::member_count(model, k) == 0 {
                Some(format!("Left out: the model has no {} members.", k.noun()))
            } else if state.session.valid_run(k).is_none() {
                Some(format!("No {} design results for the current analysis.", k.noun()))
            } else {
                None
            }
        }
        ChapterKind::CheckSheets => {
            let kinds: Vec<DesignKind> = DesignKind::ALL.into_iter().filter(|&k| keystone_session::design::member_count(model, k) > 0).collect();
            if kinds.is_empty() {
                Some("Left out: the model has no steel or concrete members.".into())
            } else if kinds.iter().all(|&k| state.session.valid_run(k).is_none()) {
                Some("No design results for the current analysis: run the design to print check sheets.".into())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// What a chapter prints.
fn description(kind: ChapterKind) -> &'static str {
    match kind {
        ChapterKind::Cover => "Title, project data (File › Project information…), model and standards, sign-off rows for the engineer and the checker.",
        ChapterKind::Contents => "Chapters and sub-chapters with their page numbers.",
        ChapterKind::ProjectInfo => "The project information as entered, the model title and the display units.",
        ChapterKind::DesignBasis => "Codes and editions, units, mass source, analysis options and solver, design settings, assumptions and sign conventions.",
        ChapterKind::ModelSummary => "Object counts, extent, a drawing of the model and the geometry, support and constraint notes.",
        ChapterKind::Materials => "Every material with E, ν, unit weight and strengths.",
        ChapterKind::Sections => "Frame sections with area, second moments, torsion constant and section modulus; shell sections.",
        ChapterKind::Supports => "Supported joints with their position, restrained directions, springs and support type.",
        ChapterKind::LoadPatterns => "Load patterns with their resultants, floor load areas and generated loads.",
        ChapterKind::LoadCases => "Load cases with their type and definition.",
        ChapterKind::Combinations => "Load combinations with their factors.",
        ChapterKind::AnalysisSummary => "Analysis size and messages; per case and combination the largest displacement, axial force, shear, moment and the vertical reaction.",
        ChapterKind::Reactions => "Σ applied loads against Σ reactions per case, and the largest and smallest reactions with the joint and case.",
        ChapterKind::Displacements => "Largest and smallest joint displacements and rotations with the joint and case.",
        ChapterKind::MemberForces => "Largest and smallest member forces with the member, position and case.",
        ChapterKind::Modal => "Periods, frequencies and mass participation of the modal cases; spectrum modal responses.",
        ChapterKind::SteelDesign => "Standard, status counts, governing members and the ratio, governing check and combination of every steel member.",
        ChapterKind::ConcreteDesign => "Standard, status counts and the ratio or required reinforcement of every concrete member.",
        ChapterKind::ResultDiagrams => {
            "Drawings of the deformed shape and the bending moment M3 (tension side, extremes labelled) of the chosen cases and combinations; by default the first dead, earthquake and wind cases."
        }
        ChapterKind::Compliance => {
            "The seismic and equilibrium checks with clause and code edition, inputs, result, limit and status: irregularities, stability coefficient θ, storey drift with Cd/Ie, spectrum scaling, modal mass, Σ loads = Σ reactions; and what is not checked."
        }
        ChapterKind::CheckSheets => {
            "The calculation record of members: formulas with substituted values, clauses and results. Without a group the failing members and the three with the largest ratios of each design; with a group all its members."
        }
    }
}
