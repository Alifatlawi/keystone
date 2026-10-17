//! Define › Load cases window, including the linear time history case editor.

use super::*;

#[derive(Default)]
pub struct CasesDialog {
    pub open: bool,
    pub(crate) selected: Option<CaseId>,
    pub(crate) draft: Option<LoadCase>,
    /// Rayleigh helper inputs: damping ratio and two periods (s).
    rayleigh_helper: Option<[f64; 3]>,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<CaseId>,
}

impl CasesDialog {
    /// The working copy differs from the item in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.cases.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    pub(crate) fn request(&mut self, target: widgets::Pending<CaseId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<CaseId>, state: &State) {
        self.unsaved.clear();
        match target {
            widgets::Pending::Select(id) => {
                self.selected = id;
                self.draft = id.and_then(|id| state.model.cases.get(id)).cloned();
            }
            widgets::Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.draft = self.selected.and_then(|id| state.model.cases.get(id)).cloned();
            }
        }
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        let item = d.clone();
        if state.model.cases.find(&item.name).is_some_and(|o| o != id) {
            state.status = format!("A load case named '{}' already exists", item.name);
            return false;
        }
        if state.model.cases.get(id) != Some(&item) {
            state.edit("Edited load case", |m| m.cases[id] = item);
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

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.cases.contains(id)) {
            self.selected = state.model.cases.first_id();
            self.draft = self.selected.map(|id| state.model.cases[id].clone());
            self.unsaved.clear();
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Load cases").open(&mut open).default_size([560.0, 360.0]).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                let mut select = None;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        for (id, c) in state.model.cases.iter() {
                            let label = format!("{} ({}){}", c.name, c.type_label(), if c.solve { "" } else { " – off" });
                            let resp = ui.selectable_label(self.selected == Some(id), label);
                            let resp = if c.description.is_empty() { resp } else { resp.on_hover_text(&c.description) };
                            if resp.clicked() && self.selected != Some(id) {
                                select = Some(Some(id));
                            }
                        }
                        ui.separator();
                        let mut add = None;
                        if ui.button("Add static case").clicked() {
                            add = Some(LoadCase::new(state.model.cases.unique_name("CASE"), LoadCaseKind::LinearStatic { loads: Vec::new(), use_pdelta: false }));
                        }
                        if ui.button("Add modal case").clicked() {
                            add = Some(LoadCase::modal(state.model.cases.unique_name("MODAL"), 12));
                        }
                        let modal = state.model.cases.iter().find(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { .. })).map(|(id, _)| id);
                        let spectrum = state.model.spectra.first_id();
                        let can_rs = modal.is_some() && spectrum.is_some();
                        if ui
                            .add_enabled(can_rs, egui::Button::new("Add response spectrum case"))
                            .on_disabled_hover_text("Needs a modal case and a response spectrum function")
                            .clicked()
                        {
                            if let (Some(modal_case), Some(function)) = (modal, spectrum) {
                                add = Some(LoadCase::new(state.model.cases.unique_name("RS"), LoadCaseKind::ResponseSpectrum {
                                    modal_case,
                                    loads: vec![SpectrumLoad { direction: 0, function, scale: 1.0 }],
                                    modal_combination: ModalCombination::Cqc,
                                    directional_combination: DirectionalCombination::Srss,
                                    damping: 0.05,
                                    rules: default_spectrum_rules(&state.model),
                                }));
                            }
                        }
                        let function = state.model.time_functions.first_id();
                        if ui
                            .add_enabled(function.is_some(), egui::Button::new("Add time history case"))
                            .on_disabled_hover_text("Needs a time function (Define > Time functions)")
                            .clicked()
                        {
                            if let Some(function) = function {
                                add = Some(new_time_history_case(&state.model, modal, function));
                            }
                        }
                        if let Some(c) = add {
                            let mut new_id = None;
                            state.edit("Added load case", |m| new_id = Some(m.cases.insert(c)));
                            select = Some(new_id);
                        }
                        if let Some(id) = self.selected {
                            if ui.button("Delete").clicked() {
                                state.edit("Deleted load case", |m| m.delete_case(id));
                                self.selected = None;
                                self.draft = None;
                                self.unsaved.clear();
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some(d) = &mut self.draft else {
                            ui.label("Select a load case.");
                            return;
                        };
                        egui::Grid::new("case_head").num_columns(2).show(ui, |ui| {
                            ui.label("Name");
                            ui.text_edit_singleline(&mut d.name);
                            ui.end_row();
                            ui.label("Description");
                            ui.add(egui::TextEdit::singleline(&mut d.description).hint_text("optional"));
                            ui.end_row();
                        });
                        ui.checkbox(&mut d.solve, "Analyse this case").on_hover_text(
                            "When off, the case is analysed only if a combination, a response spectrum or a time history case needs it (RFEM: To solve).",
                        );
                        let pdelta_defined = state.model.options.p_delta.is_some();
                        match &mut d.kind {
                            LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                                ui.label(RichText::new("Loads applied").strong());
                                let mut remove = None;
                                egui::Grid::new("case_loads").num_columns(3).show(ui, |ui| {
                                    for (k, pf) in loads.iter_mut().enumerate() {
                                        let mut p = Some(pf.pattern);
                                        widgets::pick(ui, ("case_pat", k), &mut p, &state.model.patterns);
                                        if let Some(p) = p {
                                            pf.pattern = p;
                                        }
                                        ui.add(egui::DragValue::new(&mut pf.factor).speed(0.05));
                                        if ui.small_button("x").clicked() {
                                            remove = Some(k);
                                        }
                                        ui.end_row();
                                    }
                                });
                                if let Some(k) = remove {
                                    loads.remove(k);
                                }
                                if ui.button("Add load pattern").clicked() {
                                    if let Some(p) = state.model.patterns.first_id() {
                                        loads.push(PatternFactor { pattern: p, factor: 1.0 });
                                    }
                                }
                                ui.add_enabled(pdelta_defined, egui::Checkbox::new(use_pdelta, "Use P-Delta stiffness"))
                                    .on_disabled_hover_text("Define P-Delta loads under Analyze > Options first");
                            }
                            LoadCaseKind::Modal { modes, use_pdelta, target } => {
                                modal_editor(ui, modes, use_pdelta, target, pdelta_defined);
                                if let Some(r) = self.selected.and_then(|id| state.results.as_ref()?.modal(id)) {
                                    ui.separator();
                                    participation_readout(ui, r, target.as_ref(), state.model.options.active_dofs);
                                }
                            }
                            LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping, rules } => {
                                egui::Grid::new("rs_settings").num_columns(2).show(ui, |ui| {
                                    ui.label("Modal case");
                                    let name = state.model.cases.name_of(*modal_case).to_string();
                                    egui::ComboBox::from_id_salt("rs_modal").selected_text(name).show_ui(ui, |ui| {
                                        for (id, c) in state.model.cases.iter() {
                                            if matches!(c.kind, LoadCaseKind::Modal { .. }) {
                                                ui.selectable_value(modal_case, id, &c.name);
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("Modal combination");
                                    egui::ComboBox::from_id_salt("rs_mc").selected_text(modal_combination.label()).show_ui(ui, |ui| {
                                        for c in ModalCombination::ALL {
                                            ui.selectable_value(modal_combination, c, c.label());
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("Directional combination");
                                    egui::ComboBox::from_id_salt("rs_dc").selected_text(directional_combination.label()).show_ui(ui, |ui| {
                                        for c in DirectionalCombination::ALL {
                                            ui.selectable_value(directional_combination, c, c.label());
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("Damping ratio");
                                    ui.add(egui::DragValue::new(damping).range(0.0..=0.5).speed(0.005));
                                    ui.end_row();
                                });
                                ui.label(RichText::new("Ground accelerations (acceleration = Sa · g · scale)").strong());
                                let mut remove = None;
                                egui::Grid::new("rs_loads").num_columns(4).show(ui, |ui| {
                                    ui.label("Direction");
                                    ui.label("Function");
                                    ui.label("Scale");
                                    ui.end_row();
                                    for (k, l) in loads.iter_mut().enumerate() {
                                        egui::ComboBox::from_id_salt(("rs_dir", k)).selected_text(["X", "Y", "Z"][l.direction.min(2)]).width(50.0).show_ui(ui, |ui| {
                                            for (d, n) in ["X", "Y", "Z"].iter().enumerate() {
                                                ui.selectable_value(&mut l.direction, d, *n);
                                            }
                                        });
                                        let mut f = Some(l.function);
                                        widgets::pick(ui, ("rs_fn", k), &mut f, &state.model.spectra);
                                        if let Some(f) = f {
                                            l.function = f;
                                        }
                                        ui.add(egui::DragValue::new(&mut l.scale).speed(0.01)).on_hover_text("Multiplies Sa. An ASCE 7 spectrum without R/Ie needs Ie/R here; EN 1998 design spectra (with q) and ASCE spectra with R/Ie take 1.");
                                        if ui.small_button("x").clicked() {
                                            remove = Some(k);
                                        }
                                        ui.end_row();
                                    }
                                });
                                if let Some(k) = remove {
                                    loads.remove(k);
                                }
                                let reduced: Vec<&str> = loads
                                    .iter()
                                    .filter(|l| matches!(state.model.spectra.get(l.function).map(|f| &f.kind), Some(SpectrumKind::Asce7(a)) if a.reduction.is_some()))
                                    .map(|l| state.model.spectra.name_of(l.function))
                                    .collect();
                                if !reduced.is_empty() {
                                    ui.label(
                                        RichText::new(format!("{} already include Ie/R: keep the scale at 1.", reduced.join(", ")))
                                            .small()
                                            .weak(),
                                    );
                                }
                                if ui.button("Add direction").clicked() {
                                    if let Some(f) = state.model.spectra.first_id() {
                                        let used: Vec<usize> = loads.iter().map(|l| l.direction).collect();
                                        let direction = (0..3).find(|d| !used.contains(d)).unwrap_or(0);
                                        loads.push(SpectrumLoad { direction, function: f, scale: 1.0 });
                                    }
                                }
                                ui.separator();
                                let result = self.selected.and_then(|id| state.results.as_ref()?.spectrum(id)).and_then(|r| r.rules.as_ref());
                                spectrum_rules_editor(ui, &state.model, rules, loads, result);
                            }
                            LoadCaseKind::LinearTimeHistory { method, loads, steps, dt } => {
                                let helper = self.rayleigh_helper.get_or_insert([0.05, 1.0, 0.1]);
                                time_history_case_editor(ui, &state.model, method, loads, steps, dt, helper);
                            }
                        }
                    });
                });
                if let Some(id) = select {
                    self.request(widgets::Pending::Select(id), state);
                }
            });
            footer = widgets::edit_footer(ui, self.dirty(state), None);
        });
        self.finish(footer, open, state);
    }
}

/// A new linear time history case: modal superposition when a modal case
/// exists, otherwise direct integration; X ground acceleration from `function`.
fn new_time_history_case(model: &Model, modal: Option<CaseId>, function: TimeFunctionId) -> LoadCase {
    let method = match modal {
        Some(modal_case) => TimeHistoryMethod::ModalSuperposition { modal_case, damping: 0.05 },
        None => TimeHistoryMethod::average_acceleration(RayleighDamping::from_periods(1.0, 0.1, 0.05)),
    };
    let dt = 0.01;
    let duration = model.time_functions[function].kind.duration();
    let steps = ((duration / dt).ceil() as usize).clamp(100, 100_000);
    LoadCase::new(model.cases.unique_name("TH"), LoadCaseKind::LinearTimeHistory {
        method,
        loads: vec![TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function, scale: 1.0 }],
        steps,
        dt,
    })
}

fn th_source_label(model: &Model, source: TimeHistorySource) -> String {
    match source {
        TimeHistorySource::GroundAcceleration { direction } => format!("Ground accel. {}", ["X", "Y", "Z"][direction.min(2)]),
        TimeHistorySource::Pattern(p) => format!("Pattern {}", model.patterns.name_of(p)),
    }
}

/// Editor for the settings and loads of a linear time history case.
fn time_history_case_editor(
    ui: &mut Ui,
    model: &Model,
    method: &mut TimeHistoryMethod,
    loads: &mut Vec<TimeHistoryLoad>,
    steps: &mut usize,
    dt: &mut f64,
    helper: &mut [f64; 3],
) {
    let modal = model.cases.iter().find(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { .. })).map(|(id, _)| id);
    egui::Grid::new("th_settings").num_columns(2).show(ui, |ui| {
        ui.label("Method");
        let mut is_modal = matches!(method, TimeHistoryMethod::ModalSuperposition { .. });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(modal.is_some(), egui::RadioButton::new(is_modal, "Modal superposition"))
                .on_disabled_hover_text("Needs a modal case")
                .clicked()
            {
                is_modal = true;
            }
            if ui.radio(!is_modal, "Direct integration").clicked() {
                is_modal = false;
            }
        });
        match (is_modal, &*method) {
            (true, TimeHistoryMethod::DirectIntegration { .. }) => {
                if let Some(modal_case) = modal {
                    *method = TimeHistoryMethod::ModalSuperposition { modal_case, damping: 0.05 };
                }
            }
            (false, TimeHistoryMethod::ModalSuperposition { .. }) => {
                *method = TimeHistoryMethod::average_acceleration(RayleighDamping::from_periods(helper[1], helper[2], helper[0]));
            }
            _ => {}
        }
        ui.end_row();
        match method {
            TimeHistoryMethod::ModalSuperposition { modal_case, damping } => {
                ui.label("Modal case");
                egui::ComboBox::from_id_salt("th_modal").selected_text(model.cases.name_of(*modal_case).to_string()).show_ui(ui, |ui| {
                    for (id, c) in model.cases.iter() {
                        if matches!(c.kind, LoadCaseKind::Modal { .. }) {
                            ui.selectable_value(modal_case, id, &c.name);
                        }
                    }
                });
                ui.end_row();
                ui.label("Damping ratio (all modes)");
                ui.add(egui::DragValue::new(damping).range(0.0..=0.99).speed(0.005));
                ui.end_row();
            }
            TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } => {
                ui.label("Rayleigh mass coeff. (1/s)");
                ui.add(egui::DragValue::new(&mut damping.mass_coeff).range(0.0..=f64::MAX).speed(0.01).max_decimals(6));
                ui.end_row();
                ui.label("Rayleigh stiffness coeff. (s)");
                ui.add(egui::DragValue::new(&mut damping.stiffness_coeff).range(0.0..=f64::MAX).speed(0.0001).max_decimals(8));
                ui.end_row();
                ui.label("Newmark gamma");
                ui.add(egui::DragValue::new(gamma).range(0.5..=1.0).speed(0.005));
                ui.end_row();
                ui.label("Newmark beta");
                ui.add(egui::DragValue::new(beta).range(0.01..=1.0).speed(0.005));
                ui.end_row();
                ui.label("HHT alpha");
                ui.add(egui::DragValue::new(alpha).range(-1.0 / 3.0..=0.0).speed(0.005));
                ui.end_row();
            }
        }
        ui.label("Time step (s)");
        ui.add(egui::DragValue::new(dt).range(1e-6..=10.0).speed(0.001).max_decimals(6));
        ui.end_row();
        ui.label("Number of steps");
        ui.add(egui::DragValue::new(steps).range(1..=MAX_TIME_STEPS));
        ui.end_row();
    });
    ui.label(RichText::new(format!("Analysed duration: {} s", fmt_num(*steps as f64 * *dt))).small().weak());
    if let TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } = method {
        ui.horizontal(|ui| {
            if ui.small_button("Average acceleration").on_hover_text("gamma = 1/2, beta = 1/4, alpha = 0").clicked() {
                (*gamma, *beta, *alpha) = (0.5, 0.25, 0.0);
            }
            if ui.small_button("HHT alpha = -0.1").on_hover_text("Mild numerical damping of the high modes").clicked() {
                if let TimeHistoryMethod::DirectIntegration { gamma: g, beta: b, alpha: a, .. } = TimeHistoryMethod::hht(*damping, -0.1) {
                    (*gamma, *beta, *alpha) = (g, b, a);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Damping");
            ui.add(egui::DragValue::new(&mut helper[0]).range(0.0..=0.5).speed(0.005));
            ui.label("at T1");
            ui.add(egui::DragValue::new(&mut helper[1]).range(0.001..=100.0).speed(0.01).suffix(" s"));
            ui.label("and T2");
            ui.add(egui::DragValue::new(&mut helper[2]).range(0.001..=100.0).speed(0.01).suffix(" s"));
            if ui.button("Set").on_hover_text("Rayleigh coefficients giving this damping ratio at both periods").clicked() {
                *damping = RayleighDamping::from_periods(helper[1], helper[2], helper[0]);
            }
        });
        let ratio = |t: f64| damping.ratio_at(2.0 * std::f64::consts::PI / t);
        ui.label(
            RichText::new(format!(
                "Damping ratio {:.3} at T1 = {} s, {:.3} at T2 = {} s",
                ratio(helper[1]),
                fmt_num(helper[1]),
                ratio(helper[2]),
                fmt_num(helper[2])
            ))
            .small()
            .weak(),
        );
    }
    ui.label(RichText::new("Loads (ground acceleration = f(t) · scale · g; pattern = loads · f(t) · scale)").strong());
    let mut remove = None;
    egui::Grid::new("th_loads").num_columns(4).show(ui, |ui| {
        ui.label("Load");
        ui.label("Function");
        ui.label("Scale");
        ui.end_row();
        for (k, l) in loads.iter_mut().enumerate() {
            egui::ComboBox::from_id_salt(("th_src", k)).selected_text(th_source_label(model, l.source)).width(150.0).show_ui(ui, |ui| {
                for direction in 0..3 {
                    let src = TimeHistorySource::GroundAcceleration { direction };
                    ui.selectable_value(&mut l.source, src, th_source_label(model, src));
                }
                for (p, _) in model.patterns.iter() {
                    let src = TimeHistorySource::Pattern(p);
                    ui.selectable_value(&mut l.source, src, th_source_label(model, src));
                }
            });
            let mut f = Some(l.function);
            widgets::pick(ui, ("th_fn", k), &mut f, &model.time_functions);
            if let Some(f) = f {
                l.function = f;
            }
            ui.add(egui::DragValue::new(&mut l.scale).speed(0.01));
            if ui.small_button("x").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        loads.remove(k);
    }
    if ui.button("Add load").clicked() {
        if let Some(function) = model.time_functions.first_id() {
            loads.push(TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function, scale: 1.0 });
        }
    }
}

/// Settings of a modal case: a fixed number of modes, or modes until a mass
/// participation target (with a maximum).
fn modal_editor(ui: &mut Ui, modes: &mut usize, use_pdelta: &mut bool, target: &mut Option<MassTarget>, pdelta_defined: bool) {
    ui.horizontal(|ui| {
        ui.label("Number of modes");
        if ui.radio(target.is_none(), "Fixed").clicked() {
            *target = None;
        }
        if ui
            .radio(target.is_some(), "Until a mass participation target")
            .on_hover_text("Modes are added until the sum of the effective modal masses reaches the target in every checked direction")
            .clicked()
            && target.is_none()
        {
            *target = Some(MassTarget::default());
            *modes = (*modes).max(100);
        }
    });
    match target {
        None => {
            ui.horizontal(|ui| {
                ui.label("Modes");
                ui.add(egui::DragValue::new(modes).range(1..=1000));
            });
        }
        Some(t) => {
            ui.horizontal(|ui| {
                ui.label("Target Σ effective mass");
                let mut pct = 100.0 * t.ratio;
                if ui.add(egui::DragValue::new(&mut pct).range(50.0..=100.0).speed(0.5).suffix(" %")).changed() {
                    t.ratio = pct / 100.0;
                }
                ui.label("in");
                for (d, n) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.checkbox(&mut t.directions[d], *n);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Maximum number of modes");
                ui.add(egui::DragValue::new(modes).range(1..=1000));
            });
            ui.label(
                RichText::new(
                    "EN 1998-1 4.3.3.3.1(3): Σ effective modal mass ≥ 90 % of the total mass in each relevant direction, \
                     and every mode with more than 5 %. ASCE 7-22 12.9.1.1: 100 % with a residual mode, or ≥ 90 % \
                     in each horizontal direction. Mass on supported joints does not take part.",
                )
                .small()
                .weak(),
            );
        }
    }
    ui.add_enabled(pdelta_defined, egui::Checkbox::new(use_pdelta, "Use P-Delta stiffness"));
}

/// Effective modal mass of the last analysis: per mode and cumulative, with
/// the target check (90 % when the case has no target).
fn participation_readout(ui: &mut Ui, result: &keystone_solver::ModalResult, target: Option<&MassTarget>, active: [bool; 6]) {
    ui.label(RichText::new("Effective modal mass (last analysis)").strong());
    if result.modes.is_empty() {
        ui.colored_label(ui.visuals().warn_fg_color, "No modes were found (the model has no mass?).");
        return;
    }
    let pct = |v: f64| format!("{:.1}", 100.0 * v);
    let dirs: Vec<usize> = (0..3).filter(|&d| active[d] && result.total_mass[d] > 0.0).collect();
    egui::ScrollArea::vertical().id_salt("modal_mass").max_height(150.0).show(ui, |ui| {
        egui::Grid::new("modal_mass_grid").num_columns(3 + 2 * dirs.len()).striped(true).show(ui, |ui| {
            ui.label(RichText::new("Mode").strong());
            ui.label(RichText::new("T (s)").strong());
            ui.label(RichText::new("f (Hz)").strong());
            for &d in &dirs {
                ui.label(RichText::new(format!("{} %", ["UX", "UY", "UZ"][d])).strong());
            }
            for &d in &dirs {
                ui.label(RichText::new(format!("Σ{} %", ["UX", "UY", "UZ"][d])).strong());
            }
            ui.end_row();
            for (k, m) in result.modes.iter().enumerate() {
                ui.label(format!("{}", k + 1));
                ui.label(RichText::new(format!("{:.4}", m.period)).monospace());
                ui.label(RichText::new(format!("{:.3}", m.frequency)).monospace());
                for &d in &dirs {
                    let t = RichText::new(pct(m.mass_ratio[d])).monospace();
                    ui.label(if m.mass_ratio[d] > 0.05 { t.strong() } else { t });
                }
                for &d in &dirs {
                    ui.label(RichText::new(pct(m.cumulative_ratio[d])).monospace());
                }
                ui.end_row();
            }
        });
    });
    let ratio = target.map_or(0.9, |t| t.ratio);
    let checked: Vec<usize> = match target {
        Some(t) => dirs.iter().copied().filter(|&d| t.directions[d]).collect(),
        None => dirs.iter().copied().filter(|&d| d < 2).collect(),
    };
    let last = result.modes.last().unwrap().cumulative_ratio;
    let sums: Vec<String> = dirs.iter().map(|&d| format!("{} {} %", ["UX", "UY", "UZ"][d], pct(last[d]))).collect();
    let short: Vec<&str> = checked.iter().filter(|&&d| last[d] < ratio - 1e-9).map(|&d| ["UX", "UY", "UZ"][d]).collect();
    let text = format!("{} modes: Σ {}.", result.modes.len(), sums.join(", "));
    if short.is_empty() {
        ui.label(RichText::new(format!("{text} {} % reached in the checked directions.", fmt_num(100.0 * ratio))).small());
    } else {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!("{text} Below {} % in {}: raise the (maximum) number of modes before using this case for a response spectrum.", fmt_num(100.0 * ratio), short.join(", ")),
        );
    }
}

/// Code rules for a new response spectrum case from the project standards:
/// ASCE 7-22 (US, and Saudi projects, which apply the US base standards)
/// scales to 100 % of the static base shear (12.9.1.4) and adds accidental
/// torsion (12.9.1.5); EN 1998-1 adds accidental torsion (4.3.3.3.3) but has
/// no scaling rule; without standards (or for Egypt) nothing is applied.
pub(crate) fn default_spectrum_rules(model: &Model) -> SpectrumRules {
    use keystone_core::model::standards::Region;
    match model.standards.as_ref().map(|s| s.region) {
        Some(Region::Us | Region::Saudi) => SpectrumRules::for_code(true),
        Some(Region::Eurocode) => SpectrumRules::for_code(false),
        _ => SpectrumRules::default(),
    }
}

/// The code rules of a response spectrum case: scaling to the static base
/// shear per direction and accidental torsion, with what the last analysis
/// did.
fn spectrum_rules_editor(ui: &mut Ui, model: &Model, rules: &mut SpectrumRules, loads: &[SpectrumLoad], result: Option<&keystone_solver::SpectrumRulesResult>) {
    let u = &model.display_units;
    let force = |v: f64| format!("{} {}", fmt_num(u.to_display(Quantity::Force, v)), Quantity::Force.label(u));
    let seismic = model.seismic.as_ref();
    let horizontal: Vec<usize> = (0..2).filter(|d| loads.iter().any(|l| l.direction == *d)).collect();
    ui.label(RichText::new("Code rules").strong());
    let mut scale = rules.scaling.is_some();
    ui.checkbox(&mut scale, "Scale to the static base shear where the spectrum gives less").on_hover_text(
        "ASCE 7-22 12.9.1.4.1: where the spectrum base shear Vt of a direction is below the equivalent lateral force base shear V, its forces are multiplied by V/Vt (never reduced). EN 1998-1 has no such rule (4.3.3.3): leave it off for Eurocode projects unless the National Annex asks for it.",
    );
    if scale != rules.scaling.is_some() {
        rules.scaling = scale.then(BaseShearScaling::default);
    }
    if let Some(s) = &mut rules.scaling {
        egui::Grid::new("rs_scaling").num_columns(3).show(ui, |ui| {
            for &d in &horizontal {
                let dl = ["X", "Y"][d];
                ui.label(format!("Static base shear V, {dl}"));
                let mut given = s.base_shear[d].is_some();
                ui.horizontal(|ui| {
                    ui.radio_value(&mut given, false, "From the seismic loads");
                    ui.radio_value(&mut given, true, "Given");
                });
                if given != s.base_shear[d].is_some() {
                    let from_definition = seismic.and_then(|x| x.generated_direction(d)).map_or(1.0e6, |g| g.base_shear);
                    s.base_shear[d] = given.then_some(from_definition);
                }
                match &mut s.base_shear[d] {
                    Some(v) => {
                        widgets::quantity(ui, v, Quantity::Force, u);
                    }
                    None => match seismic.and_then(|x| x.generated_direction(d)) {
                        Some(g) => {
                            ui.label(format!("{} ({})", force(g.base_shear), seismic.map_or("", |x| x.code.label())));
                        }
                        None => {
                            ui.colored_label(ui.visuals().warn_fg_color, format!("none generated in {dl}: Define › Seismic loads…"));
                        }
                    },
                }
                ui.end_row();
            }
            ui.label("Share of V to reach");
            let mut pct = s.ratio * 100.0;
            ui.add(egui::DragValue::new(&mut pct).range(1.0..=200.0).speed(1.0).suffix(" %")).on_hover_text("100 % in ASCE 7-22 12.9.1.4.1; other codes ask for other shares");
            s.ratio = pct / 100.0;
            ui.end_row();
            ui.label("Displacements");
            egui::ComboBox::from_id_salt("rs_disp_scaling").selected_text(s.displacements.label()).width(260.0).show_ui(ui, |ui| {
                for o in DisplacementScaling::ALL {
                    ui.selectable_value(&mut s.displacements, o, o.label());
                }
            });
            ui.end_row();
        });
    }
    ui.checkbox(&mut rules.torsion, "Add the accidental torsion of the seismic loads").on_hover_text(
        "ASCE 7-22 12.9.1.5 with 12.8.4.2, EN 1998-1 4.3.3.3.3: the effects of the static storey moments Mt = e·Fi (e = ±5 % of the plan dimension, Fi of the static distribution; with Ax where the seismic loads amplify it) are added to the spectrum results of each direction with either sign. They come from the torsion patterns of the seismic loads.",
    );
    if rules.torsion {
        let names: Vec<String> = horizontal
            .iter()
            .map(|&d| match seismic.and_then(|x| x.generated_direction(d)).and_then(|g| g.torsion).and_then(|p| model.patterns.get(p)) {
                Some(p) => p.name.clone(),
                None => format!("{} missing", ["X", "Y"][d]),
            })
            .collect();
        let missing = names.iter().any(|n| n.ends_with("missing"));
        let text = format!("Torsion patterns: {}", names.join(", "));
        if missing {
            ui.colored_label(ui.visuals().warn_fg_color, format!("{text}. Generate the seismic loads with accidental torsion and 'Torsion patterns for response spectrum cases'."));
        } else {
            ui.label(RichText::new(text).small().weak());
        }
    }
    let Some(r) = result else { return };
    ui.label(RichText::new("Last analysis").strong());
    egui::Grid::new("rs_rules_result").num_columns(6).striped(true).show(ui, |ui| {
        for h in ["", "Vt", "V", "Forces ×", "Displacements ×", "Torsion"] {
            ui.strong(h);
        }
        ui.end_row();
        for d in &r.directions {
            ui.label(["X", "Y", "Z"][d.direction.min(2)]);
            ui.label(force(d.spectrum_base_shear));
            ui.label(d.static_base_shear.map_or("—".to_string(), force));
            ui.label(RichText::new(format!("{:.4}", d.force_factor)).monospace());
            ui.label(RichText::new(format!("{:.4}", d.displacement_factor)).monospace());
            ui.label(d.torsion.clone().unwrap_or_else(|| "—".into()));
            ui.end_row();
        }
    });
    egui::CollapsingHeader::new("Calculation trace").id_salt("rs_rules_trace").show(ui, |ui| {
        for line in &r.trace {
            ui.label(RichText::new(line).small());
        }
    });
}
