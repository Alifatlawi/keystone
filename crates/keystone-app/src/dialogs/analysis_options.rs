//! Analyze › Analysis options window.

use super::*;

#[derive(Default)]
pub struct OptionsDialog {
    pub open: bool,
    draft: Option<AnalysisOptions>,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
}

impl OptionsDialog {
    pub fn open(&mut self) {
        if !self.open {
            self.draft = None;
        }
        self.open = true;
    }

    fn dirty(&self, state: &State) -> bool {
        self.draft.as_ref().is_some_and(|d| *d != state.model.options)
    }

    fn close(&mut self) {
        self.open = false;
        self.draft = None;
        self.unsaved.clear();
    }

    /// Applies the working copy (one undo step).
    fn apply(&mut self, state: &mut State) -> bool {
        if let Some(opts) = self.draft.clone().filter(|d| *d != state.model.options) {
            state.edit("Edited analysis options", |m| m.options = opts);
        }
        true
    }

    /// "… has changes that are not applied" after the title-bar close.
    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        match self.unsaved.prompt(ui, "Analysis options") {
            Some((widgets::Answer::Apply, _)) => {
                if self.apply(state) {
                    self.close();
                }
            }
            Some((widgets::Answer::Discard, _)) => self.close(),
            _ => {}
        }
    }

    /// OK, Apply, Cancel or the title-bar close.
    fn finish(&mut self, footer: Option<widgets::Footer>, open: bool, state: &mut State) {
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.close();
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.close(),
            None if !open && self.unsaved.request(widgets::Pending::Close, self.dirty(state)).is_some() => self.close(),
            None => {}
        }
    }


    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.draft.is_none() {
            self.draft = Some(state.model.options.clone());
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Analysis options").open(&mut open).default_width(560.0).show(ctx, |ui| {
            self.prompt(ui, state);
            let Some(d) = self.draft.as_mut() else { return };
            widgets::window_body(ui, |ui| {
                ui.label(RichText::new("Active degrees of freedom").strong());
                ui.horizontal(|ui| {
                    for (label, preset) in [
                        ("Space frame", AnalysisOptions::SPACE_FRAME),
                        ("Plane frame XZ", AnalysisOptions::PLANE_FRAME_XZ),
                        ("Plane grid XY", AnalysisOptions::PLANE_GRID_XY),
                        ("Space truss", AnalysisOptions::SPACE_TRUSS),
                    ] {
                        if ui.selectable_label(d.active_dofs == preset, label).clicked() {
                            d.active_dofs = preset;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    for (k, n) in crate::terms::global_dofs(&state.model).iter().enumerate() {
                        ui.checkbox(&mut d.active_dofs[k], *n);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Output stations per frame (minimum)");
                    ui.add(egui::DragValue::new(&mut d.output_stations).range(2..=101));
                });
                ui.separator();
                ui.label(RichText::new("Equation solver").strong());
                ui.horizontal(|ui| {
                    for s in EquationSolver::ALL {
                        ui.radio_value(&mut d.equation_solver, s, s.label());
                    }
                });
                let from = keystone_solver::linalg::factorization::AUTO_SPARSE_FROM;
                let help = match d.equation_solver {
                    EquationSolver::Auto => format!(
                        "Skyline below {from} equations, sparse from {from}. Both give the same results to round-off."
                    ),
                    EquationSolver::Skyline => {
                        "Variable-band LDL^T factorisation on one thread: the reference solver. Time and memory grow quickly with model size.".into()
                    }
                    EquationSolver::Sparse => {
                        "Supernodal LDL^T factorisation with minimum-degree ordering on all cores: far faster and leaner for large models.".into()
                    }
                };
                ui.label(RichText::new(help).small().weak());
                ui.separator();
                let mut has_pdelta = d.p_delta.is_some();
                if ui.checkbox(&mut has_pdelta, RichText::new("P-Delta (geometric stiffness from gravity loads)").strong()).changed() {
                    d.p_delta = if has_pdelta { Some(PDeltaOptions::default()) } else { None };
                }
                if let Some(pd) = &mut d.p_delta {
                    pattern_factor_table(ui, "pd_loads", &mut pd.loads, &state.model);
                    ui.horizontal(|ui| {
                        ui.label("Max iterations");
                        ui.add(egui::DragValue::new(&mut pd.max_iterations).range(2..=200));
                        ui.label("Tolerance");
                        ui.add(egui::DragValue::new(&mut pd.tolerance).range(1e-10..=0.1).speed(1e-5));
                    });
                    ui.label(RichText::new("Load cases opt in with “Use P-Delta stiffness”.").small().weak());
                    ui.add_space(4.0);
                    let mut dam = pd.direct_analysis.is_some();
                    if ui
                        .checkbox(&mut dam, "Direct analysis method (AISC 360-16 Chapter C)")
                        .on_hover_text(
                            "Static P-Delta cases use 0.8·τb·EI and 0.8·EA for steel members (C2.3); \
                             steel design then takes K = 1 (C3). Modal cases keep the full stiffness.",
                        )
                        .changed()
                    {
                        pd.direct_analysis = dam.then(DirectAnalysis::default);
                    }
                    if let Some(da) = &mut pd.direct_analysis {
                        ui.indent("dam", |ui| {
                            for t in TauB::ALL {
                                ui.radio_value(&mut da.tau_b, t, t.label());
                            }
                            ui.horizontal(|ui| {
                                ui.label("Design basis");
                                ui.radio_value(&mut da.asd, false, "LRFD (α = 1.0)");
                                ui.radio_value(&mut da.asd, true, "ASD (α = 1.6)")
                                    .on_hover_text("P-Delta loads are ASD level; their axial forces are multiplied by 1.6 (C2.1(4)).");
                            });
                            ui.label(
                                RichText::new(format!(
                                    "Notional loads: {} × gravity (Define › Notional loads…).",
                                    da.notional_ratio()
                                ))
                                .small()
                                .weak(),
                            );
                        });
                    }
                }
                ui.separator();
                mass_source_editor(ui, &mut d.mass_source, &state.model);
            });
            let dirty = *d != state.model.options;
            footer = widgets::edit_footer(ui, dirty, None);
        });
        self.finish(footer, open, state);
    }
}

fn pattern_factor_table(ui: &mut Ui, id: &str, rows: &mut Vec<PatternFactor>, model: &Model) {
    let mut remove = None;
    egui::Grid::new(id).num_columns(3).show(ui, |ui| {
        for (k, pf) in rows.iter_mut().enumerate() {
            let mut p = Some(pf.pattern);
            widgets::pick(ui, (id, k), &mut p, &model.patterns);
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
        rows.remove(k);
    }
    if ui.small_button("Add pattern").clicked() {
        if let Some(p) = model.patterns.first_id() {
            rows.push(PatternFactor { pattern: p, factor: 1.0 });
        }
    }
}

/// The mass source part of Analyze › Analysis options: the basis (mass from
/// loads, or element self mass plus applied loads), additional joint masses,
/// and the load patterns converted to mass, by a standard's rule (EN 1998-1
/// ψE = φ·ψ2, ASCE 7-22 12.7.2) with the factors shown, or as custom factors.
fn mass_source_editor(ui: &mut Ui, ms: &mut MassSource, model: &Model) {
    ui.label(RichText::new("Mass source").strong());
    let mut from_loads = !ms.element_self_mass;
    ui.horizontal(|ui| {
        ui.label("Basis");
        if ui
            .radio(from_loads, "From loads")
            .on_hover_text("Element self mass off: the gravity loads of the patterns below, including their self weight, become mass.")
            .clicked()
        {
            from_loads = true;
        }
        if ui
            .radio(!from_loads, "Element self mass + applied loads")
            .on_hover_text("Element self mass from the material densities; of the patterns below only the applied loads become mass (their self weight is ignored).")
            .clicked()
        {
            from_loads = false;
        }
    });
    if from_loads != !ms.element_self_mass {
        ms.element_self_mass = !from_loads;
        ms.pattern_self_weight = from_loads;
    }
    ui.checkbox(&mut ms.joint_mass, "Additional joint masses");

    let twice = ms.self_weight_counted_twice(model);
    if !twice.is_empty() {
        ui.horizontal_wrapped(|ui| {
            let names: Vec<&str> = twice.iter().map(|&p| model.patterns.name_of(p)).collect();
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("The self weight is counted twice: element self mass and the self weight of {}.", names.join(", ")),
            );
            if ui.small_button("Ignore the patterns' self weight").clicked() {
                ms.pattern_self_weight = false;
            }
        });
    }

    ui.label("Load patterns converted to mass (gravity component / g):");
    ui.horizontal(|ui| {
        let mut kind = match ms.preset {
            None => 0,
            Some(MassPreset::En1998 { .. }) => 1,
            Some(MassPreset::Asce7 { .. }) => 2,
        };
        let before = kind;
        ui.radio_value(&mut kind, 1, "EN 1998-1");
        ui.radio_value(&mut kind, 2, "ASCE 7-22");
        ui.radio_value(&mut kind, 0, "Custom factors");
        if kind != before {
            ms.preset = match kind {
                1 => Some(MassPreset::en1998()),
                2 => Some(MassPreset::asce7()),
                _ => {
                    // Start the custom table from the factors the preset gave.
                    if let Some(p) = &ms.preset {
                        ms.patterns = p.pattern_factors(model);
                    }
                    None
                }
            };
        }
    });
    match &mut ms.preset {
        None => pattern_factor_table(ui, "mass_loads", &mut ms.patterns, model),
        Some(preset) => {
            match preset {
                MassPreset::En1998 { occupancy } => {
                    ui.horizontal(|ui| {
                        ui.label("φ for imposed loads A–C (Table 4.2)");
                        egui::ComboBox::from_id_salt("ms_phi").selected_text(occupancy.label()).show_ui(ui, |ui| {
                            for o in En1998Occupancy::ALL {
                                ui.selectable_value(occupancy, o, o.label());
                            }
                        });
                    });
                    ui.label(
                        RichText::new(
                            "Σ Gk + Σ ψE·Qk with ψE = φ·ψ2 (EN 1998-1 3.2.4, 4.2.4); ψ2 from the combination settings (EN 1990 Table A1.1) \
                             and the action category of each pattern. Categories D–F and snow take φ = 1. One φ applies to every \
                             pattern: give the roof its own pattern for φ = 1 there.",
                        )
                        .small()
                        .weak(),
                    );
                }
                MassPreset::Asce7 { storage_live, partitions, roof_snow } => {
                    ui.checkbox(storage_live, "25 % of the storage live load (patterns of category “Imposed E storage”)");
                    ui.horizontal(|ui| {
                        ui.label("Partitions pattern (100 %, at least 0.48 kN/m²)");
                        widgets::pick(ui, "ms_partitions", partitions, &model.patterns);
                        if partitions.is_some() && ui.small_button("x").on_hover_text("No partitions pattern").clicked() {
                            *partitions = None;
                        }
                    });
                    ui.checkbox(roof_snow, "20 % of the snow load (flat roof snow load above 1.44 kN/m²)");
                    ui.label(
                        RichText::new(
                            "Effective seismic weight W (ASCE 7-22 12.7.2): dead load (operating equipment and roof gardens \
                             modelled as dead load) plus the items above; other floor live and roof live loads are not included.",
                        )
                        .small()
                        .weak(),
                    );
                }
            }
            let rows = preset.rows(model);
            egui::Grid::new("mass_rows").num_columns(4).striped(true).show(ui, |ui| {
                for h in ["Pattern", "Factor", "Rule", "Clause"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in &rows {
                    let text = |s: String| if r.factor == 0.0 { RichText::new(s).weak() } else { RichText::new(s) };
                    ui.label(text(model.patterns.name_of(r.pattern).to_string()));
                    ui.label(text(fmt_num(r.factor)).monospace());
                    ui.label(text(r.rule.clone()));
                    ui.label(RichText::new(r.reference).small().weak());
                    ui.end_row();
                }
            });
        }
    }
}
