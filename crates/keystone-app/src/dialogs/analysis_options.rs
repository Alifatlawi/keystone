//! Analyze › Analysis options window.

use super::*;

#[derive(Default)]
pub struct OptionsDialog {
    pub open: bool,
    draft: Option<AnalysisOptions>,
}

impl OptionsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.draft = None;
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let d = self.draft.get_or_insert_with(|| state.model.options.clone());
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Analysis options").open(&mut open).default_width(460.0).show(ctx, |ui| {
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
                for (k, n) in DOF_LABELS.iter().enumerate() {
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
            ui.label(RichText::new("Mass source").strong());
            ui.checkbox(&mut d.mass_source.element_self_mass, "Element self mass");
            ui.checkbox(&mut d.mass_source.joint_mass, "Additional joint masses");
            ui.label("Gravity loads converted to mass:");
            pattern_factor_table(ui, "mass_loads", &mut d.mass_source.patterns, &state.model);
            ui.separator();
            apply = ui.button("Apply").clicked();
        });
        if apply {
            let opts = d.clone();
            state.edit("Edited analysis options", |m| m.options = opts);
        }
        self.open = open;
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
