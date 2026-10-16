//! Define › Load cases window, including the linear time history case editor.

use super::*;

#[derive(Default)]
pub struct CasesDialog {
    pub open: bool,
    pub(crate) selected: Option<CaseId>,
    pub(crate) draft: Option<LoadCase>,
    /// Rayleigh helper inputs: damping ratio and two periods (s).
    rayleigh_helper: Option<[f64; 3]>,
}

impl CasesDialog {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.cases.contains(id)) {
            self.selected = state.model.cases.first_id();
            self.draft = self.selected.map(|id| state.model.cases[id].clone());
        }
        let mut open = true;
        crate::util::dialog(ctx, "Load cases").open(&mut open).default_size([560.0, 360.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    for (id, c) in state.model.cases.iter() {
                        if ui.selectable_label(self.selected == Some(id), format!("{} ({})", c.name, c.type_label())).clicked() {
                            self.selected = Some(id);
                            self.draft = Some(c.clone());
                        }
                    }
                    ui.separator();
                    let mut add = None;
                    if ui.button("Add static case").clicked() {
                        add = Some(LoadCase {
                            name: state.model.cases.unique_name("CASE"),
                            kind: LoadCaseKind::LinearStatic { loads: Vec::new(), use_pdelta: false },
                        });
                    }
                    if ui.button("Add modal case").clicked() {
                        add = Some(LoadCase { name: state.model.cases.unique_name("MODAL"), kind: LoadCaseKind::Modal { modes: 12, use_pdelta: false } });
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
                            add = Some(LoadCase {
                                name: state.model.cases.unique_name("RS"),
                                kind: LoadCaseKind::ResponseSpectrum {
                                    modal_case,
                                    loads: vec![SpectrumLoad { direction: 0, function, scale: 1.0 }],
                                    modal_combination: ModalCombination::Cqc,
                                    directional_combination: DirectionalCombination::Srss,
                                    damping: 0.05,
                                },
                            });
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
                        let draft = c.clone();
                        let mut new_id = None;
                        state.edit("Added load case", |m| new_id = Some(m.cases.insert(c)));
                        self.selected = new_id;
                        self.draft = Some(draft);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            state.edit("Deleted load case", |m| m.delete_case(id));
                            self.selected = None;
                            self.draft = None;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a load case.");
                        return;
                    };
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                    });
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
                        LoadCaseKind::Modal { modes, use_pdelta } => {
                            ui.horizontal(|ui| {
                                ui.label("Number of modes");
                                ui.add(egui::DragValue::new(modes).range(1..=1000));
                            });
                            ui.add_enabled(pdelta_defined, egui::Checkbox::new(use_pdelta, "Use P-Delta stiffness"));
                        }
                        LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping } => {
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
                                    ui.add(egui::DragValue::new(&mut l.scale).speed(0.01)).on_hover_text("For design spectra this is often Ie/R");
                                    if ui.small_button("x").clicked() {
                                        remove = Some(k);
                                    }
                                    ui.end_row();
                                }
                            });
                            if let Some(k) = remove {
                                loads.remove(k);
                            }
                            if ui.button("Add direction").clicked() {
                                if let Some(f) = state.model.spectra.first_id() {
                                    let used: Vec<usize> = loads.iter().map(|l| l.direction).collect();
                                    let direction = (0..3).find(|d| !used.contains(d)).unwrap_or(0);
                                    loads.push(SpectrumLoad { direction, function: f, scale: 1.0 });
                                }
                            }
                        }
                        LoadCaseKind::LinearTimeHistory { method, loads, steps, dt } => {
                            let helper = self.rayleigh_helper.get_or_insert([0.05, 1.0, 0.1]);
                            time_history_case_editor(ui, &state.model, method, loads, steps, dt, helper);
                        }
                    }
                    if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let c = d.clone();
                            if state.model.cases.find(&c.name).is_some_and(|o| o != id) {
                                state.status = format!("A load case named '{}' already exists", c.name);
                            } else {
                                state.edit("Edited load case", |m| m.cases[id] = c);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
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
    LoadCase {
        name: model.cases.unique_name("TH"),
        kind: LoadCaseKind::LinearTimeHistory {
            method,
            loads: vec![TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function, scale: 1.0 }],
            steps,
            dt,
        },
    }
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
