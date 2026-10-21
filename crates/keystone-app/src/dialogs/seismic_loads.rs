//! Define › Seismic loads window: automatic equivalent lateral forces by
//! ASCE 7-22 (12.8) or EN 1998-1 (4.3.3.2).
//!
//! The left column edits a draft definition; the right column previews the
//! storey table (W, h, Fx, cumulative V, torsion), the calculation trace and,
//! after an analysis of generated cases, the irregularity indicators.
//! Generate writes the loads through the session command (one undo step);
//! running it again regenerates the same patterns and cases.

use super::*;
use keystone_core::seismic::*;
use keystone_loads::seismic::{self as sz, Direction, Indicators, SeismicOutcome, TraceStep, TraceUnit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    Asce,
    En,
    /// V = C·W with a height exponent (any code by hand).
    UserCoefficient,
    /// Storey forces typed in (any code by hand).
    UserForces,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Approximate,
    Modal,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Levels {
    Auto,
    Grid,
    User,
}

pub struct SeismicDialog {
    pub open: bool,
    loaded: bool,
    code: Code,
    asce: Asce7Elf,
    en: En1998Lf,
    user_c: UserCoefficient,
    user_forces: UserStoreyForces,
    common: SeismicLoads,
    ie_given: bool,
    period: Period,
    modal_case: Option<CaseId>,
    user_t: [f64; 2],
    mode_shape: bool,
    levels: Levels,
    levels_text: String,
    base_given: bool,
    base: f64,
    /// Direction shown in the storey table.
    shown: Direction,
    /// Preview of the draft and the inputs it was computed from.
    preview: Option<(SeismicLoads, u64, u64, Result<SeismicOutcome, String>)>,
    /// Indicators of the generated loads for (model, results) revisions.
    indicators: Option<(u64, u64, Result<Indicators, String>)>,
    /// The multi-period spectrum of Method 1 as text ("T Sa" per line) and
    /// the reading error of the last edit.
    sa_text: String,
    sa_error: Option<String>,
}

impl Default for SeismicDialog {
    fn default() -> Self {
        Self {
            open: false,
            loaded: false,
            code: Code::Asce,
            asce: Asce7Elf::default(),
            en: En1998Lf::default(),
            user_c: UserCoefficient::default(),
            user_forces: UserStoreyForces::default(),
            common: SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default())),
            ie_given: false,
            period: Period::Approximate,
            modal_case: None,
            user_t: [1.0, 1.0],
            mode_shape: false,
            levels: Levels::Auto,
            levels_text: String::new(),
            base_given: false,
            base: 0.0,
            shown: Direction::X,
            preview: None,
            indicators: None,
            sa_text: String::new(),
            sa_error: None,
        }
    }
}

/// A traced value in display units (shared by the seismic and wind windows).
pub(crate) fn fmt_trace(units: &UnitSystem, v: f64, unit: TraceUnit) -> String {
    let q = match unit {
        TraceUnit::Length => Some(Quantity::Length),
        TraceUnit::Force => Some(Quantity::Force),
        TraceUnit::Moment => Some(Quantity::Moment),
        TraceUnit::Mass => Some(Quantity::Mass),
        TraceUnit::Pressure => Some(Quantity::Pressure),
        TraceUnit::Area => Some(Quantity::Area),
        TraceUnit::LineLoad => Some(Quantity::ForcePerLength),
        TraceUnit::UnitWeight => Some(Quantity::UnitWeight),
        TraceUnit::Dimensionless | TraceUnit::Time | TraceUnit::Acceleration | TraceUnit::Velocity | TraceUnit::Angle => None,
    };
    match (q, unit) {
        (Some(q), _) => format!("{} {}", fmt_num(units.to_display(q, v)), q.label(units)),
        (None, TraceUnit::Time) => format!("{} s", fmt_num(v)),
        (None, TraceUnit::Acceleration) => format!("{} g", fmt_num(v)),
        (None, TraceUnit::Velocity) => format!("{} m/s", fmt_num(v)),
        (None, TraceUnit::Angle) => format!("{}°", fmt_num(v)),
        _ => fmt_num(v),
    }
}

impl SeismicDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.preview = None;
        self.indicators = None;
    }

    /// Loads the model's definition (or defaults) into the draft.
    fn load(&mut self, model: &Model) {
        let modal_cases: Vec<CaseId> = model.cases.iter().filter(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { .. })).map(|(id, _)| id).collect();
        self.modal_case = modal_cases.first().copied();
        let def = model.seismic.clone().unwrap_or_else(|| SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default())));
        let period = match &def.code {
            SeismicCode::Asce7_22(p) => {
                self.code = Code::Asce;
                self.asce = p.clone();
                self.ie_given = p.ie.is_some();
                self.sa_text = match &p.cs_method {
                    CsMethod::MultiPeriod(s) => s.points.iter().map(|q| format!("{}\t{}", fmt_num(q[0]), fmt_num(q[1]))).collect::<Vec<_>>().join("\n"),
                    CsMethod::TwoPeriod => String::new(),
                };
                self.sa_error = None;
                p.period
            }
            SeismicCode::En1998_1(p) => {
                self.code = Code::En;
                self.en = p.clone();
                if let En1998Distribution::ModeShape { case } = p.distribution {
                    self.mode_shape = true;
                    self.modal_case = Some(case);
                }
                p.period
            }
            SeismicCode::UserCoefficient(p) => {
                self.code = Code::UserCoefficient;
                self.user_c = p.clone();
                PeriodSource::Approximate
            }
            SeismicCode::UserForces(p) => {
                self.code = Code::UserForces;
                self.user_forces = p.clone();
                PeriodSource::Approximate
            }
        };
        self.period = match period {
            PeriodSource::Approximate => Period::Approximate,
            PeriodSource::Modal { case } => {
                self.modal_case = Some(case);
                Period::Modal
            }
            PeriodSource::User { tx, ty } => {
                self.user_t = [tx, ty];
                Period::User
            }
        };
        let u = &model.display_units;
        self.levels = match &def.levels {
            LevelSource::Auto => Levels::Auto,
            LevelSource::GridZ => Levels::Grid,
            LevelSource::User(v) => {
                self.levels_text = v.iter().map(|z| fmt_num(u.to_display(Quantity::Length, *z))).collect::<Vec<_>>().join(", ");
                Levels::User
            }
        };
        self.base_given = def.base_elevation.is_some();
        self.base = def.base_elevation.unwrap_or_else(|| sz::common::storeys::lowest_support(model).unwrap_or(0.0));
        self.common = def;
        self.loaded = true;
    }

    /// The definition the draft describes (`Err` for unreadable levels).
    fn definition(&self, model: &Model) -> Result<SeismicLoads, String> {
        let period = match (self.period, self.modal_case) {
            (Period::Approximate, _) | (Period::Modal, None) => PeriodSource::Approximate,
            (Period::Modal, Some(case)) => PeriodSource::Modal { case },
            (Period::User, _) => PeriodSource::User { tx: self.user_t[0], ty: self.user_t[1] },
        };
        let code = match self.code {
            Code::Asce => SeismicCode::Asce7_22(Asce7Elf { ie: if self.ie_given { self.asce.ie.or(Some(1.0)) } else { None }, period, ..self.asce.clone() }),
            Code::En => SeismicCode::En1998_1(En1998Lf {
                period,
                distribution: match (self.mode_shape, self.modal_case) {
                    (true, Some(case)) => En1998Distribution::ModeShape { case },
                    _ => En1998Distribution::Heights,
                },
                ..self.en.clone()
            }),
            Code::UserCoefficient => SeismicCode::UserCoefficient(self.user_c.clone()),
            Code::UserForces => SeismicCode::UserForces(self.user_forces.clone()),
        };
        let levels = match self.levels {
            Levels::Auto => LevelSource::Auto,
            Levels::Grid => LevelSource::GridZ,
            Levels::User => LevelSource::User(crate::widgets::parse_list(&self.levels_text, Quantity::Length, &model.display_units)?),
        };
        Ok(SeismicLoads { code, levels, base_elevation: self.base_given.then_some(self.base), ..self.common.clone() })
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.load(&state.model);
        }
        let mut open = true;
        let mut generate = None;
        let mut remove = false;
        crate::util::dialog(ctx, "Seismic loads").open(&mut open).default_size([1040.0, 600.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(400.0);
                    egui::ScrollArea::vertical().id_salt("seismic_inputs").max_height(560.0).show(ui, |ui| self.inputs_ui(ui, state));
                });
                ui.separator();
                ui.vertical(|ui| {
                    let def = self.definition(&state.model);
                    match def {
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, format!("Levels: {e}"));
                        }
                        Ok(def) => {
                            let fresh = self.preview.as_ref().is_some_and(|p| p.0 == def && p.1 == state.model_rev && p.2 == state.results_rev);
                            if !fresh {
                                let out = state.preview_seismic_loads(&def).map_err(|e| e.0);
                                self.preview = Some((def.clone(), state.model_rev, state.results_rev, out));
                            }
                            egui::ScrollArea::vertical().id_salt("seismic_preview").max_height(500.0).show(ui, |ui| {
                                self.preview_ui(ui, state);
                                self.indicators_ui(ui, state);
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                let ok = self.preview.as_ref().is_some_and(|p| p.3.is_ok());
                                let label = if state.model.seismic.is_some() { "Regenerate" } else { "Generate" };
                                if ui.add_enabled(ok, egui::Button::new(label)).on_hover_text("Write the loads as Quake patterns (and cases): one undo step").clicked() {
                                    generate = Some(def);
                                }
                                if state.model.seismic.is_some() && ui.button("Remove generated").clicked() {
                                    remove = true;
                                }
                            });
                        }
                    }
                });
            });
        });
        if let Some(def) = generate {
            match state.generate_seismic_loads(&def) {
                Ok(g) => {
                    let notes = g.applied.notes.join(" ");
                    state.apply(Ok(g.changed));
                    if !notes.is_empty() {
                        state.status = format!("{} {notes}", state.status);
                    }
                }
                Err(e) => state.apply(Err(e)),
            }
            self.indicators = None;
        }
        if remove {
            let r = state.remove_seismic_loads();
            state.apply(Ok(r));
            self.loaded = false;
        }
        self.open = open;
    }

    fn inputs_ui(&mut self, ui: &mut Ui, state: &State) {
        let model = &state.model;
        let u = &model.display_units;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Code").strong());
            ui.selectable_value(&mut self.code, Code::Asce, "ASCE 7-22");
            ui.selectable_value(&mut self.code, Code::En, "EN 1998-1");
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("By hand").strong()).on_hover_text(
                "For codes that are not built in (SBC 301, ECP 201, UBC 97, …): give the base shear coefficient or the storey forces worked out by hand; storeys, masses, accidental torsion, patterns and cases work as for the codes above.",
            );
            ui.selectable_value(&mut self.code, Code::UserCoefficient, "User coefficient");
            ui.selectable_value(&mut self.code, Code::UserForces, "User storey forces");
        });
        ui.add_space(4.0);
        let storeys: Vec<(String, [f64; 2])> = self
            .preview
            .as_ref()
            .and_then(|p| p.3.as_ref().ok())
            .map(|o| o.storeys.storeys.iter().map(|s| (s.name.clone(), s.centre_of_mass[0])).collect())
            .unwrap_or_default();
        let storey_names: Vec<String> = storeys.iter().map(|s| s.0.clone()).collect();
        match self.code {
            Code::Asce => {
                self.asce_ui(ui);
                self.cs_method_ui(ui);
                strength_ui(ui, &mut self.asce.strength, &storey_names, u);
            }
            Code::En => self.en_ui(ui),
            Code::UserCoefficient => user_coefficient_ui(ui, &mut self.user_c),
            Code::UserForces => user_forces_ui(ui, &mut self.user_forces, &storeys, u),
        }
        ui.add_space(4.0);
        let user = matches!(self.code, Code::UserCoefficient | Code::UserForces);
        if user {
            self.common_ui(ui, state);
            return;
        }
        ui.label(RichText::new("Period").strong());
        let modal_cases: Vec<(CaseId, String)> =
            model.cases.iter().filter(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { .. })).map(|(id, c)| (id, c.name.clone())).collect();
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.period, Period::Approximate, "Approximate");
            ui.add_enabled_ui(!modal_cases.is_empty(), |ui| ui.radio_value(&mut self.period, Period::Modal, "From modal case"))
                .inner
                .on_hover_text(if self.code == Code::Asce { "Mode with the largest mass in the direction; bounded by Cu·Ta (12.8.2)" } else { "Mode with the largest mass in the direction (4.3.3.2.2(2))" });
            ui.radio_value(&mut self.period, Period::User, "Given");
        });
        if self.period == Period::Modal || self.mode_shape {
            let name = self.modal_case.and_then(|c| modal_cases.iter().find(|m| m.0 == c)).map_or("—".to_string(), |m| m.1.clone());
            ui.horizontal(|ui| {
                ui.label("Modal case");
                egui::ComboBox::from_id_salt("seismic_modal").selected_text(name).show_ui(ui, |ui| {
                    for (id, n) in &modal_cases {
                        ui.selectable_value(&mut self.modal_case, Some(*id), n);
                    }
                });
            });
            if state.results.is_none() {
                ui.label(RichText::new("Run the analysis to use modal results; until then the approximate period is used.").small().weak());
            }
        }
        if self.period == Period::User {
            ui.horizontal(|ui| {
                ui.label("Tx");
                ui.add(egui::DragValue::new(&mut self.user_t[0]).speed(0.01).range(0.01..=20.0).suffix(" s"));
                ui.label("Ty");
                ui.add(egui::DragValue::new(&mut self.user_t[1]).speed(0.01).range(0.01..=20.0).suffix(" s"));
            });
        }
        ui.add_space(4.0);
        self.common_ui(ui, state);
    }

    /// Directions, accidental torsion, storeys, names and cases (every code).
    fn common_ui(&mut self, ui: &mut Ui, state: &State) {
        let model = &state.model;
        let u = &model.display_units;
        ui.label(RichText::new("Load").strong());
        let c = &mut self.common;
        ui.horizontal(|ui| {
            ui.label("Directions");
            ui.add_enabled(model.options.active_dofs[0], egui::Checkbox::new(&mut c.directions[0], "X"));
            ui.add_enabled(model.options.active_dofs[1], egui::Checkbox::new(&mut c.directions[1], "Y"));
        });
        egui::Grid::new("seismic_common").num_columns(2).show(ui, |ui| {
            ui.label("Accidental torsion");
            egui::ComboBox::from_id_salt("seismic_torsion").selected_text(c.torsion.label()).show_ui(ui, |ui| {
                for t in TorsionMode::ALL {
                    ui.selectable_value(&mut c.torsion, t, t.label());
                }
            });
            ui.end_row();
            if c.torsion != TorsionMode::None {
                ui.label("Eccentricity / plan dimension");
                ui.add(egui::DragValue::new(&mut c.eccentricity).speed(0.005).range(0.0..=0.5).max_decimals(3));
                ui.end_row();
                ui.label("Response spectrum cases");
                if c.torsion == TorsionMode::InPatterns {
                    ui.checkbox(&mut c.spectrum_torsion, "Torsion patterns for response spectrum cases").on_hover_text(
                        "Also write the storey moments Mt = e·Fx of each direction as their own pattern (EQX-T, EQY-T), which response spectrum cases add with either sign (ASCE 7-22 12.9.1.5, EN 1998-1 4.3.3.3.3). No static case uses them.",
                    );
                } else {
                    ui.label(RichText::new("use the torsion patterns").weak());
                }
                ui.end_row();
            }
            ui.label("Storey levels");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.levels, Levels::Auto, "Auto").on_hover_text("Diaphragm elevations, or the elevations of joints carrying mass");
                ui.radio_value(&mut self.levels, Levels::Grid, "Z grid");
                ui.radio_value(&mut self.levels, Levels::User, "Given");
            });
            ui.end_row();
            if self.levels == Levels::User {
                ui.label(format!("Elevations ({})", Quantity::Length.label(u)));
                ui.add(egui::TextEdit::singleline(&mut self.levels_text).hint_text("3.5, 7, 10.5").desired_width(180.0));
                ui.end_row();
            }
            ui.label("Base");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.base_given, "Given");
                if self.base_given {
                    crate::widgets::quantity(ui, &mut self.base, Quantity::Length, u);
                } else {
                    ui.label(RichText::new("lowest support").weak());
                }
            });
            ui.end_row();
            ui.label("Pattern names start with");
            ui.add(egui::TextEdit::singleline(&mut c.prefix).desired_width(80.0));
            ui.end_row();
        });
        ui.checkbox(&mut c.create_cases, "Create a linear static case per lateral load");
        ui.add_enabled(c.create_cases && c.directions == [true, true], egui::Checkbox::new(&mut c.orthogonal, "Also the orthogonal cases, 100 % + 30 %")).on_hover_text(
            "ASCE 7-22 12.5.1.2(a), EN 1998-1 4.3.3.5.1(3) (4.18, 4.19): 100 % of one direction with its accidental torsion and ±30 % of the other without torsion (12.8.4.2.2). Use the 'alternatives' direction rule in the combination wizard with these cases.",
        );
        ui.label(
            RichText::new("Storey weights come from the mass source (Analysis options); forces are shared by the storey joints in proportion to their mass.")
                .small()
                .weak(),
        );
    }

    fn asce_ui(&mut self, ui: &mut Ui) {
        let p = &mut self.asce;
        egui::Grid::new("seismic_asce").num_columns(2).show(ui, |ui| {
            let num = |ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, hover: &str| {
                ui.label(label).on_hover_text(hover);
                ui.add(egui::DragValue::new(v).speed(0.01).range(range).max_decimals(4));
                ui.end_row();
            };
            num(ui, "SDS (g)", &mut p.sds, 0.0..=5.0, "Design spectral acceleration, short periods (11.4)");
            num(ui, "SD1 (g)", &mut p.sd1, 0.0..=5.0, "Design spectral acceleration at 1 s (11.4)");
            num(ui, "S1 (g)", &mut p.s1, 0.0..=5.0, "Mapped MCE spectral acceleration at 1 s: 12.8-7 applies when S1 ≥ 0.6 g");
            num(ui, "TL (s)", &mut p.tl, 0.1..=20.0, "Long-period transition period");
            num(ui, "R", &mut p.r, 0.5..=10.0, "Response modification coefficient (Table 12.2-1)");
            num(ui, "Cd", &mut p.cd, 0.5..=10.0, "Deflection amplification factor (Table 12.2-1)");
            num(ui, "Ω0", &mut p.omega0, 1.0..=4.0, "Overstrength factor (Table 12.2-1), offered to the combination wizard");
            num(ui, "ρ", &mut p.rho, 1.0..=1.3, "Redundancy factor (12.3.4), offered to the combination wizard");
            ui.label("Risk category");
            egui::ComboBox::from_id_salt("seismic_risk").selected_text(p.risk.label()).show_ui(ui, |ui| {
                for r in RiskCategory::ALL {
                    ui.selectable_value(&mut p.risk, r, r.label());
                }
            });
            ui.end_row();
            ui.label("Importance factor Ie");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.ie_given, "Given");
                if self.ie_given {
                    let mut ie = p.ie.unwrap_or(1.0);
                    ui.add(egui::DragValue::new(&mut ie).speed(0.01).range(0.5..=2.0));
                    p.ie = Some(ie);
                } else {
                    ui.label(format!("{} (Table 1.5-2)", sz::asce7::tables::importance_factor(p.risk)));
                }
            });
            ui.end_row();
            ui.label("Structure type (Ct, x)");
            let systems = [
                Asce7PeriodSystem::SteelMomentFrame,
                Asce7PeriodSystem::ConcreteMomentFrame,
                Asce7PeriodSystem::SteelEbfBrbf,
                Asce7PeriodSystem::Other,
                Asce7PeriodSystem::StoreyCount,
                Asce7PeriodSystem::ShearWalls,
                Asce7PeriodSystem::User { ct: 0.0488, x: 0.75 },
            ];
            egui::ComboBox::from_id_salt("seismic_asce_system").selected_text(sz::asce7::tables::system_label(p.system)).width(230.0).show_ui(ui, |ui| {
                for s in systems {
                    let same = std::mem::discriminant(&s) == std::mem::discriminant(&p.system);
                    if ui.selectable_label(same, sz::asce7::tables::system_label(s)).clicked() && !same {
                        p.system = s;
                    }
                }
            });
            ui.end_row();
            if let Asce7PeriodSystem::User { ct, x } = &mut p.system {
                ui.label("Ct (hn in m), x");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(ct).speed(0.001).range(0.001..=1.0).max_decimals(4));
                    ui.add(egui::DragValue::new(x).speed(0.01).range(0.1..=1.5));
                });
                ui.end_row();
            }
            if p.system == Asce7PeriodSystem::ShearWalls {
                ui.label("Base area AB (m²)").on_hover_text("Area of the base of the structure (12.8-11)");
                ui.add(egui::DragValue::new(&mut p.walls.base_area).speed(1.0).range(0.0..=1.0e6).max_decimals(2));
                ui.end_row();
            }
            ui.label("Short regular buildings").on_hover_text(CAP_HOVER);
            ui.checkbox(&mut p.sds_cap, "Capped SDS for Cs (12.8.1.3)");
            ui.end_row();
            ui.label("Torsion amplification").on_hover_text(
                "12.8.4.3, SDC C–F with a Type 1 torsional irregularity: Mta × Ax, Ax = (δmax/1.2δavg)² within 1…3 (12.8-15). Generate without it, run the analysis, then turn it on and generate again: Ax comes from the cases analysed with Ax = 1 and is kept with the definition.",
            );
            ui.checkbox(&mut p.amplify_torsion, "Amplify Mta by Ax from the analysis");
            ui.end_row();
        });
        if p.system == Asce7PeriodSystem::ShearWalls {
            let mut rows: Vec<(f64, f64, usize)> = p.walls.walls.iter().map(|w| (w.area, w.length, w.direction)).collect();
            walls_table(ui, "seismic_asce_walls", "Shear walls (web area Ai, length Di; 12.8-11)", &mut rows);
            p.walls.walls = rows.into_iter().map(|(area, length, direction)| ShearWall { area, length, direction }).collect();
        }
        if !p.ax.is_empty() && p.amplify_torsion {
            let list: Vec<String> = p.ax.iter().enumerate().map(|(k, a)| format!("L{}: {:.2} / {:.2}", k + 1, a[0], a[1])).collect();
            ui.label(RichText::new(format!("Ax (X / Y) from the last generation: {}", list.join(", "))).small().weak());
        }
    }

    fn en_ui(&mut self, ui: &mut Ui) {
        let p = &mut self.en;
        egui::Grid::new("seismic_en").num_columns(2).show(ui, |ui| {
            ui.label("agR (g)").on_hover_text("Reference peak ground acceleration on type A ground (3.2.1)");
            ui.add(egui::DragValue::new(&mut p.agr).speed(0.01).range(0.0..=2.0));
            ui.end_row();
            ui.label("Importance factor γI");
            ui.add(egui::DragValue::new(&mut p.gamma_i).speed(0.01).range(0.5..=2.0));
            ui.end_row();
            ui.label("Ground type");
            egui::ComboBox::from_id_salt("seismic_soil").selected_text(p.soil.label()).show_ui(ui, |ui| {
                for s in SoilClass::ALL {
                    ui.selectable_value(&mut p.soil, s, s.label());
                }
            });
            ui.end_row();
            ui.label("Spectrum type");
            ui.horizontal(|ui| {
                ui.radio_value(&mut p.spectrum_type, 1, "1");
                ui.radio_value(&mut p.spectrum_type, 2, "2");
            });
            ui.end_row();
            ui.label("Behaviour factor q");
            ui.add(egui::DragValue::new(&mut p.q).speed(0.05).range(1.0..=8.0));
            ui.end_row();
            ui.label("Structure type (Ct)");
            let systems = [
                En1998PeriodSystem::SteelMomentFrame,
                En1998PeriodSystem::ConcreteFrameOrSteelEbf,
                En1998PeriodSystem::Other,
                En1998PeriodSystem::ShearWalls,
                En1998PeriodSystem::User { ct: 0.05 },
                En1998PeriodSystem::TopDisplacement { d: None },
            ];
            egui::ComboBox::from_id_salt("seismic_en_system").selected_text(sz::en1998::tables::system_label(p.system)).width(230.0).show_ui(ui, |ui| {
                for s in systems {
                    let same = std::mem::discriminant(&s) == std::mem::discriminant(&p.system);
                    if ui.selectable_label(same, sz::en1998::tables::system_label(s)).clicked() && !same {
                        p.system = s;
                    }
                }
            });
            ui.end_row();
            if let En1998PeriodSystem::User { ct } = &mut p.system {
                ui.label("Ct (H in m)");
                ui.add(egui::DragValue::new(ct).speed(0.001).range(0.001..=1.0).max_decimals(4));
                ui.end_row();
            }
            if let En1998PeriodSystem::TopDisplacement { d } = &mut p.system {
                ui.label("Top displacement d").on_hover_text(
                    "4.3.3.2.2(5): d is the lateral elastic displacement of the top of the building due to the gravity loads applied in the horizontal direction. From the analysis: a linear static run of the model with the storey weights (mass source × g) applied horizontally; or give d for X and Y.",
                );
                ui.horizontal(|ui| {
                    let mut given = d.is_some();
                    ui.radio_value(&mut given, false, "From a static analysis");
                    ui.radio_value(&mut given, true, "Given");
                    if given != d.is_some() {
                        *d = given.then_some([0.05, 0.05]);
                    }
                });
                ui.end_row();
                if let Some(v) = d {
                    ui.label("d  X, Y (m)");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut v[0]).speed(0.001).range(0.0..=10.0).max_decimals(4));
                        ui.add(egui::DragValue::new(&mut v[1]).speed(0.001).range(0.0..=10.0).max_decimals(4));
                    });
                    ui.end_row();
                }
            }
            ui.label("Distribution over the height");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.mode_shape, false, "Heights (4.11)");
                ui.radio_value(&mut self.mode_shape, true, "Mode shape (4.10)");
            });
            ui.end_row();
            ui.label("Accidental torsion by δ").on_hover_text(
                "4.3.3.2.4: multiply the action effects of one element (a planar frame) by δ = 1 + 0.6·x/Le (4.12), or 1 + 1.2·x/Le with two planar models (4.3.3.2.4(2)), instead of applying torsional moments",
            );
            let mut on = p.delta.is_some();
            if ui.checkbox(&mut on, "δ factor on the lateral forces (4.3.3.2.4)").changed() {
                p.delta = on.then(DeltaFactor::default);
                if on {
                    self.common.torsion = TorsionMode::None;
                }
            }
            ui.end_row();
            if let Some(df) = &mut p.delta {
                ui.label("x  X, Y (m)").on_hover_text("Distance of the element from the centre of mass, perpendicular to the action");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut df.x[0]).speed(0.1).range(0.0..=1.0e4).max_decimals(3));
                    ui.add(egui::DragValue::new(&mut df.x[1]).speed(0.1).range(0.0..=1.0e4).max_decimals(3));
                });
                ui.end_row();
                ui.label("Le X, Y (m)").on_hover_text("Distance between the two outermost lateral load resisting elements, perpendicular to the action");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut df.le[0]).speed(0.1).range(0.01..=1.0e4).max_decimals(3));
                    ui.add(egui::DragValue::new(&mut df.le[1]).speed(0.1).range(0.01..=1.0e4).max_decimals(3));
                });
                ui.end_row();
                ui.label("Model");
                ui.checkbox(&mut df.planar, "Two planar models (1.2·x/Le)");
                ui.end_row();
            }
        });
        if p.system == En1998PeriodSystem::ShearWalls {
            let mut rows: Vec<(f64, f64, usize)> = p.walls.iter().map(|w| (w.area, w.length, w.direction)).collect();
            walls_table(ui, "seismic_en_walls", "Shear walls of the first storey (area Ai, length lwi; 4.8)", &mut rows);
            p.walls = rows.into_iter().map(|(area, length, direction)| En1998Wall { area, length, direction }).collect();
        }
    }

    /// 12.8.1.1: Method 2 (SDS, SD1) or Method 1 (the multi-period spectrum).
    fn cs_method_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Cs from").on_hover_text(
                "ASCE 7-22 12.8.1.1. Method 2: Cs = SDS/(R/Ie) (12.8-3), not more than 12.8-4/12.8-5. Method 1: Cs = Sa/(R/Ie) (12.8-2) with Sa of the multi-period design spectrum (11.4.5.1) or a site-specific one (Chapter 21) at T, the largest Sa where T is below its period; no upper limit. The lower bounds 12.8-6 and 12.8-7 apply to both. Method 1 is not permitted where the multi-period values are not available (11.4.5 Exception 2).",
            );
            let mut multi = !self.asce.cs_method.is_two_period();
            ui.radio_value(&mut multi, false, "SDS, SD1 (Method 2)");
            ui.radio_value(&mut multi, true, "Spectrum Sa(T) (Method 1)");
            if multi == self.asce.cs_method.is_two_period() {
                self.asce.cs_method = if multi { CsMethod::MultiPeriod(MultiPeriodSpectrum::default()) } else { CsMethod::TwoPeriod };
                self.sa_text.clear();
                self.sa_error = None;
            }
        });
        let CsMethod::MultiPeriod(spec) = &mut self.asce.cs_method else { return };
        ui.checkbox(&mut spec.mcer, "Values are the MCER spectrum (Sa = 2/3 of them)");
        ui.label(RichText::new("Multi-period spectrum: one \"T (s)  Sa (g)\" pair per line, from the hazard tool (paste the table)").small());
        let edit = ui.add(egui::TextEdit::multiline(&mut self.sa_text).desired_rows(5).desired_width(260.0).hint_text("0\t0.40\n0.1\t1.00\n0.2\t0.80\n…\n10\t0.014"));
        if edit.changed() {
            match parse_pairs(&self.sa_text) {
                Ok(points) => {
                    spec.points = points;
                    self.sa_error = None;
                }
                Err(e) => self.sa_error = Some(e),
            }
        }
        if let Some(e) = &self.sa_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        } else {
            ui.label(RichText::new(format!("{} point(s)", spec.points.len())).small().weak());
        }
    }

    fn preview_ui(&mut self, ui: &mut Ui, state: &State) {
        let u = &state.model.display_units;
        let Some((_, _, _, out)) = &self.preview else { return };
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return;
            }
        };
        let sig = sz::common::trace::fmt_sig;
        // Numbers right-aligned, units once in the header (UI review #16).
        let force = |v: f64| sig(u.to_display(Quantity::Force, v));
        let fu = Quantity::Force.label(u);
        let num = crate::widgets::num_cell;
        ui.label(RichText::new(format!("{}: {} storey(s) above the base", out.code, out.storeys.storeys.len())).strong());
        egui::Grid::new("seismic_summary").num_columns(6).striped(true).show(ui, |ui| {
            ui.strong("");
            for h in ["T (s)".to_string(), "V / W".into(), format!("W ({fu})"), format!("V ({fu})"), "k".into()] {
                crate::widgets::num_header(ui, h);
            }
            ui.end_row();
            for r in &out.directions {
                ui.label(r.direction.label());
                num(ui, if r.period > 0.0 { sig(r.period) } else { "—".into() });
                num(ui, sig(r.coefficient));
                num(ui, force(r.weight));
                num(ui, force(r.base_shear));
                num(ui, r.exponent.map_or("—".to_string(), sig));
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        if !out.directions.iter().any(|r| r.direction == self.shown) {
            self.shown = out.directions[0].direction;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Storeys").strong());
            for r in &out.directions {
                ui.selectable_value(&mut self.shown, r.direction, format!("Direction {}", r.direction.label()));
            }
        });
        let Some(r) = out.direction(self.shown) else { return };
        let torsion = r.forces.iter().any(|f| f.torsion != 0.0);
        let cols = if torsion { 7 } else { 6 };
        egui::Grid::new("seismic_storeys").num_columns(cols).striped(true).show(ui, |ui| {
            let mut heads = vec![format!("h ({})", Quantity::Length.label(u)), format!("W ({fu})"), "Cvx".into(), format!("Fx ({fu})"), format!("V cumulative ({fu})")];
            if torsion {
                heads.push(format!("Mt = ±F·e ({})", Quantity::Moment.label(u)));
            }
            ui.strong("Storey");
            for h in heads {
                crate::widgets::num_header(ui, h);
            }
            ui.end_row();
            for f in r.forces.iter().rev() {
                ui.label(&f.name);
                num(ui, sig(u.to_display(Quantity::Length, f.height)));
                num(ui, force(f.weight));
                num(ui, format!("{:.4}", f.factor));
                num(ui, force(f.force));
                num(ui, force(f.shear));
                if torsion {
                    num(ui, sig(u.to_display(Quantity::Moment, f.torsion)));
                }
                ui.end_row();
            }
            ui.strong("Σ");
            ui.label("");
            crate::widgets::num_cell(ui, RichText::new(force(r.weight)).strong());
            crate::widgets::num_cell(ui, "1");
            crate::widgets::num_cell(ui, RichText::new(force(r.base_shear)).strong());
            ui.label("");
            ui.end_row();
        });
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Calculation trace").id_salt("seismic_trace").show(ui, |ui| {
            for sec in out.trace() {
                ui.label(RichText::new(&sec.heading).strong());
                for step in &sec.steps {
                    let text = sz::common::trace::render_step(step, &|v, unit| fmt_trace(u, v, unit));
                    match step {
                        TraceStep::Note(_) => ui.label(RichText::new(text).weak()),
                        TraceStep::Value { .. } => ui.label(RichText::new(text).monospace()),
                    };
                }
                ui.add_space(4.0);
            }
        });
    }

    fn indicators_ui(&mut self, ui: &mut Ui, state: &State) {
        egui::CollapsingHeader::new("Irregularity indicators (not code checks)").id_salt("seismic_indicators").show(ui, |ui| {
            let (Some(def), Some(results)) = (state.model.seismic.as_ref(), state.results.as_ref()) else {
                ui.label(RichText::new("Generate the loads with load cases and run the analysis to see the torsional and soft-storey indicators.").weak());
                return;
            };
            let fresh = self.indicators.as_ref().is_some_and(|i| i.0 == state.model_rev && i.1 == state.results_rev);
            if !fresh {
                let r = sz::compute(&state.model, def, Some(results)).and_then(|o| sz::indicators(&state.model, &o, results));
                self.indicators = Some((state.model_rev, state.results_rev, r));
            }
            match &self.indicators.as_ref().unwrap().2 {
                Err(e) => {
                    ui.label(RichText::new(e).weak());
                }
                Ok(ind) => {
                    egui::Grid::new("seismic_indicator_rows").num_columns(5).striped(true).show(ui, |ui| {
                        for h in ["Storey", "Drift / h", "δmax/δavg", "k / k above", "k / k 3 above"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        let opt = |v: Option<f64>| v.map_or("—".to_string(), |v| format!("{v:.3}"));
                        for row in &ind.rows {
                            ui.label(format!("{} {}", row.storey, row.direction.label()));
                            ui.label(format!("{:.5}", row.drift_ratio));
                            ui.label(opt(row.torsion_ratio));
                            ui.label(opt(row.stiffness_to_above));
                            ui.label(opt(row.stiffness_to_three_above));
                            ui.end_row();
                        }
                    });
                    for n in &ind.notes {
                        ui.label(RichText::new(n).small());
                    }
                }
            }
        });
    }
}

/// What 12.8.1.3 asks for, as a tooltip.
const CAP_HOVER: &str = "ASCE 7-22 12.8.1.3: Cs and Ev (0.2·SDS·D, offered to the combination wizard) from SDS = 1.0, but not less than 70 % of SDS, for structures with no irregularity, at most five storeys above the lower of the base or grade plane, T ≤ 0.5 s, ρ = 1.0 permitted by 12.3.4.2, site class not E or F, risk category I or II and R ≥ 3. The storeys, ρ, risk category, R and T are checked; you confirm regularity and site class.";

/// "T Sa" pairs, one per line (tabs, spaces, commas or semicolons between them).
fn parse_pairs(text: &str) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::new();
    for (k, line) in text.lines().enumerate() {
        let parts: Vec<&str> = line.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            continue;
        }
        let nums: Result<Vec<f64>, _> = parts.iter().map(|p| p.parse::<f64>()).collect();
        match nums {
            Ok(v) if v.len() == 2 => out.push([v[0], v[1]]),
            _ if out.is_empty() && k == 0 => continue, // a header line
            _ => return Err(format!("Line {}: give a period and an acceleration.", k + 1)),
        }
    }
    Ok(out)
}

/// The lateral strength of the seismic force-resisting elements for the
/// 75 % strength criterion of Table 12.3-1 Type 1.
fn strength_ui(ui: &mut Ui, rows: &mut Vec<LateralStrength>, storeys: &[String], u: &UnitSystem) {
    egui::CollapsingHeader::new(format!("Lateral strength of the elements ({})", rows.len())).id_salt("seismic_strength").show(ui, |ui| {
        ui.label(
            RichText::new("Table 12.3-1 Type 1: more than 75 % of a storey's lateral strength at or on one side of the centre of mass is a torsional irregularity. Give each frame or wall line: the direction it resists, its plan position across that direction (y for X, x for Y) and its lateral strength. Without rows the criterion is not checked.")
                .small()
                .weak(),
        );
        let mut remove = None;
        egui::Grid::new("seismic_strength_rows").num_columns(5).striped(true).show(ui, |ui| {
            for h in ["Direction".to_string(), format!("Position ({})", Quantity::Length.label(u)), format!("Strength ({})", Quantity::Force.label(u)), "Storey".into(), String::new()] {
                ui.strong(h);
            }
            ui.end_row();
            for (k, r) in rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut r.direction, 0, "X");
                    ui.radio_value(&mut r.direction, 1, "Y");
                });
                crate::widgets::quantity(ui, &mut r.position, Quantity::Length, u);
                crate::widgets::quantity(ui, &mut r.strength, Quantity::Force, u);
                let shown = r.storey.clone().unwrap_or_else(|| "All".into());
                egui::ComboBox::from_id_salt(("seismic_strength_storey", k)).selected_text(shown).width(70.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut r.storey, None, "All");
                    for n in storeys {
                        ui.selectable_value(&mut r.storey, Some(n.clone()), n);
                    }
                });
                if ui.small_button("x").on_hover_text("Remove this element").clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
        if let Some(k) = remove {
            rows.remove(k);
        }
        if ui.button("Add element").clicked() {
            rows.push(LateralStrength { direction: 0, position: 0.0, strength: 1.0e6, storey: None });
        }
    });
}

/// An editable list of walls (area, length, direction X = 0 / Y = 1).
fn walls_table(ui: &mut Ui, id: &str, title: &str, rows: &mut Vec<(f64, f64, usize)>) {
    ui.label(RichText::new(title).strong());
    let mut remove = None;
    egui::Grid::new(id).num_columns(4).striped(true).show(ui, |ui| {
        for h in ["Area (m²)", "Length (m)", "Direction", ""] {
            ui.strong(h);
        }
        ui.end_row();
        for (k, r) in rows.iter_mut().enumerate() {
            ui.add(egui::DragValue::new(&mut r.0).speed(0.01).range(0.0..=1.0e4).max_decimals(3));
            ui.add(egui::DragValue::new(&mut r.1).speed(0.05).range(0.0..=1.0e4).max_decimals(3));
            ui.horizontal(|ui| {
                ui.radio_value(&mut r.2, 0, "X");
                ui.radio_value(&mut r.2, 1, "Y");
            });
            if ui.small_button("x").on_hover_text("Remove this wall").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        rows.remove(k);
    }
    if ui.button("Add wall").clicked() {
        rows.push((1.0, 3.0, 0));
    }
}

/// V = C·W and the height exponent k, per direction.
fn user_coefficient_ui(ui: &mut Ui, p: &mut UserCoefficient) {
    ui.label(
        RichText::new("V = C·W, Fx = Cvx·V with Cvx = wx·hx^k / Σ wi·hi^k. W from the mass source. C and k are worked out by hand from the governing code; they are applied as given.")
            .small()
            .weak(),
    );
    egui::Grid::new("seismic_user_c").num_columns(3).show(ui, |ui| {
        ui.label("");
        ui.strong("X");
        ui.strong("Y");
        ui.end_row();
        ui.label("Base shear coefficient C = V/W");
        for d in 0..2 {
            ui.add(egui::DragValue::new(&mut p.c[d]).speed(0.001).range(0.0..=5.0).max_decimals(4));
        }
        ui.end_row();
        ui.label("Height exponent k").on_hover_text("1: forces proportional to height (inverted triangle); 2: parabolic; ASCE 7 interpolates 1…2 by the period");
        for d in 0..2 {
            ui.add(egui::DragValue::new(&mut p.k[d]).speed(0.01).range(0.0..=4.0).max_decimals(3));
        }
        ui.end_row();
    });
}

/// Storey forces per storey: Fx and Mz with the X loads, Fy and Mz with the
/// Y loads, at the centre of mass or a given point. The storeys are the
/// generator's (from the preview); rows of storeys no longer found are kept
/// and shown so that they can be removed.
fn user_forces_ui(ui: &mut Ui, p: &mut UserStoreyForces, storeys: &[(String, [f64; 2])], u: &UnitSystem) {
    ui.label(
        RichText::new("Forces worked out by hand from the governing code, applied as given: each storey force is shared by the storey's joints in proportion to their mass (at the centre of mass), or acts at a given point (its moment about the centre of mass is added).")
            .small()
            .weak(),
    );
    for (name, _) in storeys {
        if !p.rows.iter().any(|r| r.storey == *name) {
            p.rows.push(UserStoreyForce { storey: name.clone(), ..Default::default() });
        }
    }
    // Storeys top-down as in the storey table, unknown rows last.
    let order = |r: &UserStoreyForce| storeys.iter().position(|s| s.0 == r.storey).map_or(usize::MAX, |k| storeys.len() - k);
    p.rows.sort_by_key(order);
    let (f, m, l) = (Quantity::Force.label(u), Quantity::Moment.label(u), Quantity::Length.label(u));
    let mut remove = None;
    egui::Grid::new("seismic_user_forces").num_columns(7).striped(true).show(ui, |ui| {
        for h in ["Storey".to_string(), format!("Fx ({f})"), format!("Mz with X ({m})"), format!("Fy ({f})"), format!("Mz with Y ({m})"), format!("At x, y ({l})"), String::new()] {
            ui.strong(h);
        }
        ui.end_row();
        for (k, r) in p.rows.iter_mut().enumerate() {
            let known = storeys.iter().any(|s| s.0 == r.storey);
            if known {
                ui.label(&r.storey);
            } else {
                ui.colored_label(ui.visuals().warn_fg_color, format!("{} (not found)", r.storey));
            }
            crate::widgets::quantity(ui, &mut r.force[0], Quantity::Force, u);
            crate::widgets::quantity(ui, &mut r.moment[0], Quantity::Moment, u);
            crate::widgets::quantity(ui, &mut r.force[1], Quantity::Force, u);
            crate::widgets::quantity(ui, &mut r.moment[1], Quantity::Moment, u);
            ui.horizontal(|ui| {
                let mut at = r.point.is_some();
                if ui.checkbox(&mut at, "").on_hover_text("Off: at the centre of mass").changed() {
                    let cm = storeys.iter().find(|s| s.0 == r.storey).map_or([0.0, 0.0], |s| s.1);
                    r.point = at.then_some(cm);
                }
                if let Some(pt) = &mut r.point {
                    crate::widgets::quantity(ui, &mut pt[0], Quantity::Length, u);
                    crate::widgets::quantity(ui, &mut pt[1], Quantity::Length, u);
                } else {
                    ui.label(RichText::new("centre of mass").weak());
                }
            });
            if !known && ui.small_button("x").on_hover_text("Remove this row").clicked() {
                remove = Some(k);
            } else if known {
                ui.label("");
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        p.rows.remove(k);
    }
    if storeys.is_empty() {
        ui.label(RichText::new("The storeys appear here once the preview finds them.").small().weak());
    }
}
