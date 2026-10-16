//! Define › Notional loads window.

use super::*;
use keystone_loads::notional;

/// Define › Notional loads…: creates one notional pattern (and case) per
/// gravity pattern and direction (AISC 360-16 C2.2b). The forces are computed
/// at analysis time from the gravity the pattern puts on each joint, so they
/// follow later changes of the gravity loads.
#[derive(Default)]
pub struct NotionalDialog {
    pub open: bool,
    gravity: Vec<(PatternId, bool)>,
    directions: [bool; 2],
    ratio: f64,
    /// Total gravity and notional force per selected pattern (preview).
    preview: Option<Result<Vec<(String, f64)>, String>>,
}

impl NotionalDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.gravity.clear();
        self.preview = None;
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.gravity.is_empty() {
            let defaults = notional::default_gravity_patterns(&state.model);
            self.gravity = state
                .model
                .patterns
                .iter()
                .filter(|(_, p)| p.notional.is_none())
                .map(|(id, _)| (id, defaults.contains(&id)))
                .collect();
            self.directions = [true, true];
            self.ratio = state.model.options.direct_analysis().map_or(0.002, |d| d.notional_ratio());
        }
        let mut open = true;
        let mut generate = false;
        crate::util::dialog(ctx, "Notional loads").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label("AISC 360-16 C2.2b: Ni = ratio · Yi at every joint carrying gravity, in each horizontal direction.");
            ui.add_space(4.0);
            ui.label(RichText::new("Gravity patterns").strong());
            for (id, on) in &mut self.gravity {
                ui.checkbox(on, state.model.patterns.name_of(*id));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Directions");
                ui.checkbox(&mut self.directions[0], "X");
                ui.checkbox(&mut self.directions[1], "Y");
            });
            ui.horizontal(|ui| {
                ui.label("Ratio Ni / Yi");
                ui.add(egui::DragValue::new(&mut self.ratio).speed(0.0001).range(0.0..=0.05).max_decimals(4));
            })
            .response
            .on_hover_text("0.002 (C2.2b, α applied by the analysis for ASD); 0.003 with the τb = 1 option of C2.3(c).");
            if state.model.options.direct_analysis().is_none() {
                ui.label(
                    RichText::new("The direct analysis method is off (Analysis options): notional loads are still generated.")
                        .small()
                        .weak(),
                );
            }
            ui.label(
                RichText::new(
                    "One pattern and one linear static case per gravity pattern and direction; the combination \
                     wizard adds them to the ASCE 7 gravity combinations with the factor of their gravity case.",
                )
                .small()
                .weak(),
            );
            ui.separator();
            if ui.button("Preview totals").clicked() {
                let mut rows = Vec::new();
                let mut err = None;
                for &(id, on) in &self.gravity {
                    if !on {
                        continue;
                    }
                    match keystone_solver::gravity_joint_loads(&state.model, id) {
                        Ok(y) => rows.push((state.model.patterns.name_of(id).to_string(), y.iter().map(|v| v.1).sum::<f64>())),
                        Err(e) => err = Some(e.to_string()),
                    }
                }
                self.preview = Some(match err {
                    Some(e) => Err(e),
                    None => Ok(rows),
                });
            }
            if let Some(p) = &self.preview {
                match p {
                    Ok(rows) => {
                        let u = &state.model.display_units;
                        egui::Grid::new("notional_preview").num_columns(3).striped(true).show(ui, |ui| {
                            ui.strong("Pattern");
                            ui.strong("ΣYi");
                            ui.strong("ΣNi");
                            ui.end_row();
                            for (name, total) in rows {
                                ui.label(name);
                                let force = |v: f64| format!("{} {}", fmt_num(u.to_display(Quantity::Force, v)), Quantity::Force.label(u));
                                ui.label(force(*total));
                                ui.label(force(self.ratio * total));
                                ui.end_row();
                            }
                        });
                    }
                    Err(e) => {
                        ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
                    }
                }
            }
            ui.separator();
            generate = ui.button("Generate").clicked();
        });
        if generate {
            let spec = notional::NotionalSpec {
                gravity: self.gravity.iter().filter(|g| g.1).map(|g| g.0).collect(),
                directions: NotionalDirection::ALL.into_iter().zip(self.directions).filter(|d| d.1).map(|d| d.0).collect(),
                ratio: self.ratio,
            };
            let mut out = notional::NotionalOutcome::default();
            state.edit("Generated notional loads", |m| out = notional::add_notional_patterns(m, &spec));
            state.status = format!(
                "Notional loads: {} pattern(s), {} new case(s), {} updated",
                out.patterns.len(),
                out.cases.len(),
                out.updated
            );
            open = false;
        }
        self.open = open;
    }
}
