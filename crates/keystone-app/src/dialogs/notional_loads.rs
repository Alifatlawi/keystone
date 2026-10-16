//! Define › Notional loads window: AISC 360-16 notional loads or the
//! equivalent sway imperfection forces of EN 1993-1-1 5.3.2.

use super::*;
use keystone_loads::{imperfection, notional};

/// What the generated horizontal forces stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotionalBasis {
    /// AISC 360-16 C2.2b: Ni = ratio · Yi.
    #[default]
    Aisc,
    /// EN 1993-1-1 5.3.2: equivalent forces φ · NEd, φ = φ0·αh·αm.
    En1993,
}

impl NotionalBasis {
    fn label(self) -> &'static str {
        match self {
            Self::Aisc => "AISC 360-16 C2.2b notional loads",
            Self::En1993 => "EN 1993-1-1 5.3.2 sway imperfections",
        }
    }
}

/// Define › Notional loads…: creates one pattern (and case) of horizontal
/// forces per gravity pattern and direction, either AISC 360-16 C2.2b
/// notional loads or EN 1993-1-1 5.3.2 equivalent sway imperfections. The
/// forces are computed at analysis time from the gravity the pattern puts on
/// each joint, so they follow later changes of the gravity loads.
#[derive(Default)]
pub struct NotionalDialog {
    pub open: bool,
    basis: NotionalBasis,
    gravity: Vec<(PatternId, bool)>,
    directions: [bool; 2],
    ratio: f64,
    /// EN 1993-1-1: height of the structure (m) and columns in a row per direction.
    height: f64,
    columns: [usize; 2],
    /// Total gravity and horizontal force per selected pattern (preview).
    preview: Option<Result<Vec<(String, f64)>, String>>,
}

impl NotionalDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.gravity.clear();
        self.preview = None;
    }

    /// The sway imperfection of a direction (EN 1993-1-1).
    fn sway(&self, k: usize) -> imperfection::SwayImperfection {
        imperfection::sway_imperfection(self.height, self.columns[k])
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
            self.basis = if state.design.settings.steel.code == keystone_design::DesignCode::En1993_1_1 { NotionalBasis::En1993 } else { NotionalBasis::Aisc };
            self.height = imperfection::structure_height(&state.model);
            self.columns = NotionalDirection::ALL.map(|d| imperfection::columns_in_row(&state.model, d));
        }
        let mut open = true;
        let mut generate = false;
        crate::util::dialog(ctx, "Notional loads").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Basis");
                egui::ComboBox::from_id_salt("notional_basis").selected_text(self.basis.label()).width(260.0).show_ui(ui, |ui| {
                    for b in [NotionalBasis::Aisc, NotionalBasis::En1993] {
                        ui.selectable_value(&mut self.basis, b, b.label());
                    }
                });
            });
            match self.basis {
                NotionalBasis::Aisc => {
                    ui.label("AISC 360-16 C2.2b: Ni = ratio · Yi at every joint carrying gravity, in each horizontal direction.");
                }
                NotionalBasis::En1993 => {
                    ui.label("EN 1993-1-1 5.3.2: equivalent forces φ · NEd at every joint carrying gravity (every floor), φ = φ0 · αh · αm.");
                }
            }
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
            match self.basis {
                NotionalBasis::Aisc => {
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
                }
                NotionalBasis::En1993 => self.sway_inputs(ui),
            }
            let wizard = match self.basis {
                NotionalBasis::Aisc => "the combination wizard adds them to the ASCE 7 gravity combinations with the factor of their gravity case.",
                NotionalBasis::En1993 => {
                    "the combination wizard adds them to the EN 1990 ULS combinations with the factor of their gravity case, \
                     one direction at a time in both signs (5.3.2(8)). Not automated: the exemption HEd ≥ 0.15·VEd (5.3.2(4)B) \
                     and bow imperfections."
                }
            };
            ui.label(RichText::new(format!("One pattern and one linear static case per gravity pattern and direction; {wizard}")).small().weak());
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
                        let force = |v: f64| format!("{} {}", fmt_num(u.to_display(Quantity::Force, v)), Quantity::Force.label(u));
                        egui::Grid::new("notional_preview").num_columns(4).striped(true).show(ui, |ui| {
                            ui.strong("Pattern");
                            ui.strong("ΣYi");
                            match self.basis {
                                NotionalBasis::Aisc => {
                                    ui.strong("ΣNi");
                                }
                                NotionalBasis::En1993 => {
                                    ui.strong("ΣHX = φX·ΣV");
                                    ui.strong("ΣHY = φY·ΣV");
                                }
                            }
                            ui.end_row();
                            for (name, total) in rows {
                                ui.label(name);
                                ui.label(force(*total));
                                match self.basis {
                                    NotionalBasis::Aisc => {
                                        ui.label(force(self.ratio * total));
                                    }
                                    NotionalBasis::En1993 => {
                                        ui.label(force(self.sway(0).phi * total));
                                        ui.label(force(self.sway(1).phi * total));
                                    }
                                }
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
            let gravity: Vec<PatternId> = self.gravity.iter().filter(|g| g.1).map(|g| g.0).collect();
            let directions: Vec<(usize, NotionalDirection)> = NotionalDirection::ALL.into_iter().enumerate().zip(self.directions).filter(|d| d.1).map(|d| d.0).collect();
            let mut out = notional::NotionalOutcome::default();
            let what = match self.basis {
                NotionalBasis::Aisc => {
                    let spec = notional::NotionalSpec { gravity, directions: directions.iter().map(|d| d.1).collect(), ratio: self.ratio };
                    state.edit("Generated notional loads", |m| out = notional::add_notional_patterns(m, &spec));
                    "Notional loads"
                }
                NotionalBasis::En1993 => {
                    let spec = imperfection::SwaySpec { gravity, directions: directions.iter().map(|&(k, d)| (d, self.sway(k))).collect() };
                    state.edit("Generated sway imperfections", |m| out = imperfection::add_sway_imperfection_patterns(m, &spec));
                    "Sway imperfections"
                }
            };
            state.status = format!("{what}: {} pattern(s), {} new case(s), {} updated", out.patterns.len(), out.cases.len(), out.updated);
            open = false;
        }
        self.open = open;
    }

    /// EN 1993-1-1 inputs: h and m per direction, with αh, αm and φ.
    fn sway_inputs(&mut self, ui: &mut Ui) {
        egui::Grid::new("sway_inputs").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
            ui.label("Height h").on_hover_text("Height of the structure (5.3.2(3)); from the lowest column base to the highest column top");
            ui.add(egui::DragValue::new(&mut self.height).speed(0.1).range(0.0..=1000.0).max_decimals(3).suffix(" m"));
            ui.label(RichText::new(format!("αh = 2/√h = {:.3} (2/3 ≤ αh ≤ 1)", self.sway(0).alpha_h)).weak());
            ui.end_row();
            for (k, d) in NotionalDirection::ALL.iter().enumerate() {
                ui.label(format!("Columns in a row, {}", d.label())).on_hover_text(
                    "m of 5.3.2(3): columns in a row of the frame swaying in this direction, counting only columns that carry at least \
                     50 % of the average column load. Found as the smallest number of columns in a row at the base; change it where \
                     columns carry little load.",
                );
                ui.add(egui::DragValue::new(&mut self.columns[k]).range(1..=1000));
                let s = self.sway(k);
                ui.label(RichText::new(format!("αm = {:.3}, φ{} = 1/200 · {:.3} · {:.3} = 1/{:.0}", s.alpha_m, d.label(), s.alpha_h, s.alpha_m, 1.0 / s.phi)).weak());
                ui.end_row();
            }
        });
    }
}
