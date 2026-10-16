//! Define › Time functions window.

use super::*;

/// Text import settings and the last file read.
struct TimeImport {
    file: Option<(String, String)>,
    header_lines: usize,
    pairs: bool,
    dt: f64,
    /// Unit of the record's values; converted to g on import.
    unit: RecordUnit,
    message: Option<Result<String, String>>,
}

impl Default for TimeImport {
    fn default() -> Self {
        Self { file: None, header_lines: 0, pairs: false, dt: 0.01, unit: RecordUnit::G, message: None }
    }
}

/// Tables longer than this are not shown as editable text.
const MAX_EDITABLE_VALUES: usize = 2000;

#[derive(Default)]
pub struct TimeFunctionsDialog {
    pub open: bool,
    selected: Option<TimeFunctionId>,
    draft: Option<TimeFunction>,
    text: String,
    text_error: Option<String>,
    import: TimeImport,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<TimeFunctionId>,
}

fn values_to_text(values: &[f64]) -> String {
    values.iter().map(|v| fmt_num(*v)).collect::<Vec<_>>().join("\n")
}

fn time_function_plot(ui: &mut Ui, kind: &TimeFunctionKind) {
    let (t_max, samples) = time_function_samples(kind, 360);
    time_plot(ui, egui::vec2(380.0, 170.0), t_max, &[("f(t)", egui::Color32::from_rgb(90, 160, 255), samples)], "f(t)");
}

impl TimeFunctionsDialog {
    pub fn open(&mut self) {
        self.open = true;
    }

    /// The working copy differs from the item in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.time_functions.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    pub(crate) fn request(&mut self, target: widgets::Pending<TimeFunctionId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<TimeFunctionId>, state: &State) {
        self.unsaved.clear();
        match target {
            widgets::Pending::Select(id) => self.select(state, id),
            widgets::Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.select(state, self.selected);
            }
        }
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        if let Some(e) = d.kind.validate().err().or_else(|| self.text_error.clone()) {
            state.status = e;
            return false;
        }
        let item = d.clone();
        if state.model.time_functions.find(&item.name).is_some_and(|o| o != id) {
            state.status = format!("A time function named '{}' already exists", item.name);
            return false;
        }
        if state.model.time_functions.get(id) != Some(&item) {
            state.edit("Edited time function", |m| m.time_functions[id] = item);
        }
        true
    }

    /// "… has changes that are not applied": the answer, inside the window.
    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        let name = self.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        match self.unsaved.prompt(ui, &name) {
            Some((widgets::Answer::Apply, target)) => {
                if self.apply(state) {
                    self.perform(target, state);
                }
            }
            Some((widgets::Answer::Discard, target)) => self.perform(target, state),
            _ => {}
        }
    }

    /// OK, Apply, Cancel or the title-bar close.
    fn finish(&mut self, footer: Option<widgets::Footer>, open: bool, state: &mut State) {
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.perform(widgets::Pending::Close, state);
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.perform(widgets::Pending::Close, state),
            None if !open => self.request(widgets::Pending::Close, state),
            None => {}
        }
    }

    /// Shows `id` (no prompt: see [`Self::request`]).
    pub(crate) fn select(&mut self, state: &State, id: Option<TimeFunctionId>) {
        self.unsaved.clear();
        let id = id.filter(|&i| state.model.time_functions.contains(i));
        self.selected = id;
        self.draft = id.map(|i| state.model.time_functions[i].clone());
        self.refresh_text();
    }

    fn refresh_text(&mut self) {
        self.text = match self.draft.as_ref().map(|d| &d.kind) {
            Some(TimeFunctionKind::Points { points }) => points_to_text(points),
            Some(TimeFunctionKind::Table { values, .. }) if values.len() <= MAX_EDITABLE_VALUES => values_to_text(values),
            _ => String::new(),
        };
        self.text_error = None;
    }

    /// Re-reads the imported file with the current settings into the draft.
    fn apply_import(&mut self) {
        let Some((name, text)) = &self.import.file else { return };
        let layout = if self.import.pairs { SeriesLayout::TimeValue } else { SeriesLayout::EqualSpacing { dt: self.import.dt } };
        let unit = self.import.unit;
        match parse_time_series(text, self.import.header_lines, layout) {
            Ok(kind) => {
                let raw_peak = kind.peak();
                let kind = if unit == RecordUnit::G { kind } else { kind.scaled(unit.to_g()) };
                let converted = if unit == RecordUnit::G {
                    String::new()
                } else {
                    format!(" (converted from {} {})", fmt_num(raw_peak), unit.label())
                };
                self.import.message = Some(Ok(format!(
                    "{name}: {} values over {} s, peak {} g{converted}",
                    kind.sample_count(),
                    fmt_num(kind.duration()),
                    fmt_num(kind.peak())
                )));
                if let Some(d) = &mut self.draft {
                    d.kind = kind;
                }
                self.refresh_text();
            }
            Err(e) => self.import.message = Some(Err(format!("{name}: {e}"))),
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.time_functions.contains(id)) {
            let first = state.model.time_functions.first_id();
            self.select(state, first);
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Time functions").open(&mut open).default_size([680.0, 500.0]).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        let mut clicked = None;
                        for (id, f) in state.model.time_functions.iter() {
                            if ui.selectable_label(self.selected == Some(id), format!("{} ({})", f.name, f.kind.label())).clicked() {
                                clicked = Some(id);
                            }
                        }
                        if let Some(id) = clicked.filter(|&id| self.selected != Some(id)) {
                            self.request(widgets::Pending::Select(Some(id)), state);
                        }
                        ui.separator();
                        let names = &state.model.time_functions;
                        let mut add = None;
                        if ui.button("Add sine").clicked() {
                            add = Some(TimeFunction {
                                name: names.unique_name("SINE"),
                                kind: TimeFunctionKind::Sine { period: 0.5, amplitude: 1.0, cycles: 4.0 },
                            });
                        }
                        if ui.button("Add ramp").clicked() {
                            add = Some(TimeFunction { name: names.unique_name("RAMP"), kind: TimeFunctionKind::Ramp { rise_time: 1.0, amplitude: 1.0 } });
                        }
                        if ui.button("Add points").clicked() {
                            add = Some(TimeFunction {
                                name: names.unique_name("POINTS"),
                                kind: TimeFunctionKind::Points { points: vec![[0.0, 0.0], [0.1, 1.0], [0.2, 0.0]] },
                            });
                        }
                        if ui.button("Add table").clicked() {
                            add = Some(TimeFunction {
                                name: names.unique_name("RECORD"),
                                kind: TimeFunctionKind::Table { dt: 0.01, values: vec![0.0, 0.05, -0.08, 0.1, -0.04, 0.0] },
                            });
                        }
                        if let Some(f) = add {
                            let mut new_id = None;
                            state.edit("Added time function", |m| new_id = Some(m.time_functions.insert(f)));
                            self.request(widgets::Pending::Select(new_id), state);
                        }
                        if let Some(id) = self.selected {
                            if ui.button("Delete").clicked() {
                                if state.model.time_function_in_use(id) {
                                    state.status = "Time function is used by a load case and cannot be deleted".into();
                                } else {
                                    state.edit("Deleted time function", |m| {
                                        m.time_functions.remove(id);
                                    });
                                    self.select(state, None);
                                }
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| self.editor(ui));
                });
            });
            let error = self.draft.as_ref().and_then(|d| d.kind.validate().err()).or_else(|| self.text_error.clone());
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
        self.finish(footer, open, state);
    }

    fn editor(&mut self, ui: &mut Ui) {
        if self.draft.is_none() {
            ui.label("Add a time function. Accelerograms can be imported from text files into a table or points function.");
            return;
        }
        let mut import_now = false;
        {
            let d = self.draft.as_mut().unwrap();
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut d.name);
            });
            match &mut d.kind {
                TimeFunctionKind::Sine { period, amplitude, cycles } => {
                    egui::Grid::new("tf_sine").num_columns(2).show(ui, |ui| {
                        ui.label("Period (s)");
                        ui.add(egui::DragValue::new(period).speed(0.01).range(1e-4..=1000.0));
                        ui.end_row();
                        ui.label("Amplitude");
                        ui.add(egui::DragValue::new(amplitude).speed(0.01));
                        ui.end_row();
                        ui.label("Number of cycles");
                        ui.add(egui::DragValue::new(cycles).speed(0.1).range(0.01..=1.0e5));
                        ui.end_row();
                    });
                }
                TimeFunctionKind::Ramp { rise_time, amplitude } => {
                    egui::Grid::new("tf_ramp").num_columns(2).show(ui, |ui| {
                        ui.label("Rise time (s)");
                        ui.add(egui::DragValue::new(rise_time).speed(0.01).range(1e-6..=1000.0));
                        ui.end_row();
                        ui.label("Amplitude");
                        ui.add(egui::DragValue::new(amplitude).speed(0.01));
                        ui.end_row();
                    });
                }
                TimeFunctionKind::Points { points } => {
                    ui.label("One 'time (s), value' pair per line:");
                    let edit = egui::TextEdit::multiline(&mut self.text).desired_rows(6).desired_width(240.0);
                    if egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.add(edit)).inner.changed() {
                        match text_to_points(&self.text) {
                            Ok(p) => {
                                *points = p;
                                self.text_error = None;
                            }
                            Err(e) => self.text_error = Some(e),
                        }
                    }
                }
                TimeFunctionKind::Table { dt, values } => {
                    ui.horizontal(|ui| {
                        ui.label("Time step (s)");
                        ui.add(egui::DragValue::new(dt).speed(0.001).range(1e-6..=100.0).max_decimals(6));
                    });
                    if values.len() <= MAX_EDITABLE_VALUES {
                        ui.label("Values at t = 0, dt, 2 dt, ... (any separators; g for ground accelerations):");
                        let edit = egui::TextEdit::multiline(&mut self.text).desired_rows(6).desired_width(240.0);
                        if egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.add(edit)).inner.changed() {
                            match parse_time_series(&self.text, 0, SeriesLayout::EqualSpacing { dt: *dt }) {
                                Ok(TimeFunctionKind::Table { values: v, .. }) => {
                                    *values = v;
                                    self.text_error = None;
                                }
                                Ok(_) => {}
                                Err(e) => self.text_error = Some(e),
                            }
                        }
                    } else {
                        ui.label(RichText::new("Large table: edit the source file and import it again.").weak());
                    }
                }
            }
            if let Some(e) = &self.text_error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            let k = &d.kind;
            let what = if matches!(k, TimeFunctionKind::Points { .. }) { "points" } else { "values" };
            let summary = match k.sample_count() {
                0 => format!("Duration {} s, peak {}", fmt_num(k.duration()), fmt_num(k.peak())),
                n => format!("{n} {what}, duration {} s, peak {}", fmt_num(k.duration()), fmt_num(k.peak())),
            };
            ui.label(RichText::new(summary).small().weak());
            time_function_plot(ui, k);
        }

        egui::CollapsingHeader::new("Import from text file").default_open(true).show(ui, |ui| {
            let imp = &mut self.import;
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.radio_value(&mut imp.pairs, false, "Values at equal steps").changed();
                changed |= ui.radio_value(&mut imp.pairs, true, "Time, value pairs").changed();
            });
            ui.horizontal(|ui| {
                ui.label("Values in")
                    .on_hover_text("Ground accelerations are stored in g (acceleration = f(t) · scale · g); other units are converted on import");
                egui::ComboBox::from_id_salt("tf_unit").selected_text(imp.unit.label()).show_ui(ui, |ui| {
                    for u in RecordUnit::ALL {
                        changed |= ui.selectable_value(&mut imp.unit, u, u.label()).changed();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label("Header lines to skip");
                changed |= ui.add(egui::DragValue::new(&mut imp.header_lines).range(0..=1000)).changed();
                if !imp.pairs {
                    ui.label("Time step (s)");
                    changed |= ui.add(egui::DragValue::new(&mut imp.dt).speed(0.001).range(1e-6..=100.0).max_decimals(6)).changed();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Choose file...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Text", &["txt", "csv", "dat", "acc", "at2", "th"]).add_filter("All files", &["*"]).pick_file() {
                        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        match std::fs::read_to_string(&path) {
                            Ok(text) => {
                                imp.file = Some((name, text));
                                import_now = true;
                            }
                            Err(e) => imp.message = Some(Err(format!("Could not read {name}: {e}"))),
                        }
                    }
                }
                if imp.file.is_some() && ui.button("Read again").on_hover_text("Re-read the file with these settings").clicked() {
                    import_now = true;
                }
            });
            import_now |= changed && imp.file.is_some();
            if let Some((_, text)) = &imp.file {
                let head: Vec<&str> = text.lines().take(3).collect();
                ui.label(RichText::new(format!("First lines:\n{}", head.join("\n"))).small().monospace().weak());
            }
            match &imp.message {
                Some(Ok(m)) => {
                    ui.label(RichText::new(m).small());
                }
                Some(Err(e)) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                None => {
                    ui.label(RichText::new("The file replaces this function's data (Apply to keep it).").small().weak());
                }
            }
        });
        if import_now {
            self.apply_import();
        }

    }
}
