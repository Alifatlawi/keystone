//! Define › Wind loads window: automatic wind storey forces on buildings by
//! ASCE 7-22 (Chapters 26–27, directional procedure) or EN 1991-1-4 (7.2.2).
//!
//! The left column edits a draft definition; the right column previews the
//! storey table (z, tributary wall, velocity pressure, windward and leeward
//! pressures, F, cumulative V), the patterns that will be generated and the
//! calculation trace. Generate writes the loads through the session command
//! (one undo step); running it again regenerates the same patterns and cases.

use super::*;
use super::seismic_loads::fmt_trace;
use keystone_core::seismic::LevelSource;
use keystone_core::wind::*;
use keystone_loads::wind::{Direction, ForceSet, TraceStep, WindOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    Asce,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Levels {
    Auto,
    Grid,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gust {
    Rigid,
    Calculated,
    Given,
    Flexible,
}

const MPH: f64 = 0.44704;

pub struct WindDialog {
    pub open: bool,
    loaded: bool,
    code: Code,
    asce: Asce7Wind,
    en: En1991Wind,
    common: WindLoads,
    /// Wind speeds shown in mph (US units) rather than m/s.
    mph: bool,
    ke_given: bool,
    gust: Gust,
    g_given: f64,
    n1: [f64; 2],
    damping: f64,
    levels: Levels,
    levels_text: String,
    base_given: bool,
    base: f64,
    plan_given: bool,
    plan: [f64; 2],
    /// Direction shown in the storey table.
    shown: Direction,
    /// Preview of the draft and the model revision it was computed from.
    preview: Option<(WindLoads, u64, Result<WindOutcome, String>)>,
}

impl Default for WindDialog {
    fn default() -> Self {
        Self {
            open: false,
            loaded: false,
            code: Code::Asce,
            asce: Asce7Wind::default(),
            en: En1991Wind::default(),
            common: WindLoads::new(WindCode::Asce7_22(Asce7Wind::default())),
            mph: false,
            ke_given: false,
            gust: Gust::Rigid,
            g_given: 0.85,
            n1: [1.0, 1.0],
            damping: 0.02,
            levels: Levels::Auto,
            levels_text: String::new(),
            base_given: false,
            base: 0.0,
            plan_given: false,
            plan: [10.0, 10.0],
            shown: Direction::X,
            preview: None,
        }
    }
}

impl WindDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.preview = None;
    }

    /// Loads the model's definition (or defaults) into the draft.
    fn load(&mut self, model: &Model) {
        let u = &model.display_units;
        self.mph = matches!(u.length, keystone_core::units::LengthUnit::Ft | keystone_core::units::LengthUnit::In);
        let def = model.wind.clone().unwrap_or_else(|| WindLoads::new(WindCode::Asce7_22(Asce7Wind::default())));
        match &def.code {
            WindCode::Asce7_22(p) => {
                self.code = Code::Asce;
                self.asce = p.clone();
                self.ke_given = p.ke.is_some();
                self.gust = match p.gust {
                    Asce7Gust::Rigid => Gust::Rigid,
                    Asce7Gust::RigidCalculated => Gust::Calculated,
                    Asce7Gust::Given(g) => {
                        self.g_given = g;
                        Gust::Given
                    }
                    Asce7Gust::Flexible { n1, damping } => {
                        self.n1 = n1;
                        self.damping = damping;
                        Gust::Flexible
                    }
                };
            }
            WindCode::En1991_1_4(p) => {
                self.code = Code::En;
                self.en = p.clone();
            }
        }
        self.levels = match &def.levels {
            LevelSource::Auto => Levels::Auto,
            LevelSource::GridZ => Levels::Grid,
            LevelSource::User(v) => {
                self.levels_text = v.iter().map(|z| fmt_num(u.to_display(Quantity::Length, *z))).collect::<Vec<_>>().join(", ");
                Levels::User
            }
        };
        self.base_given = def.base_elevation.is_some();
        self.base = def.base_elevation.unwrap_or_else(|| keystone_loads::seismic::common::storeys::lowest_support(model).unwrap_or(0.0));
        self.plan_given = def.plan.is_some();
        if let Some(p) = def.plan {
            self.plan = p;
        } else {
            let (lo, hi) = model.bounds();
            if hi[0] > lo[0] && hi[1] > lo[1] {
                self.plan = [hi[0] - lo[0], hi[1] - lo[1]];
            }
        }
        self.common = def;
        self.loaded = true;
    }

    /// The definition the draft describes (`Err` for unreadable levels).
    fn definition(&self, model: &Model) -> Result<WindLoads, String> {
        let code = match self.code {
            Code::Asce => WindCode::Asce7_22(Asce7Wind {
                ke: if self.ke_given { self.asce.ke.or(Some(1.0)) } else { None },
                gust: match self.gust {
                    Gust::Rigid => Asce7Gust::Rigid,
                    Gust::Calculated => Asce7Gust::RigidCalculated,
                    Gust::Given => Asce7Gust::Given(self.g_given),
                    Gust::Flexible => Asce7Gust::Flexible { n1: self.n1, damping: self.damping },
                },
                ..self.asce.clone()
            }),
            Code::En => WindCode::En1991_1_4(self.en.clone()),
        };
        let levels = match self.levels {
            Levels::Auto => LevelSource::Auto,
            Levels::Grid => LevelSource::GridZ,
            Levels::User => LevelSource::User(crate::widgets::parse_list(&self.levels_text, Quantity::Length, &model.display_units)?),
        };
        Ok(WindLoads {
            code,
            levels,
            base_elevation: self.base_given.then_some(self.base),
            plan: self.plan_given.then_some(self.plan),
            ..self.common.clone()
        })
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
        crate::util::dialog(ctx, "Wind loads").open(&mut open).default_size([1140.0, 600.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(400.0);
                    egui::ScrollArea::vertical().id_salt("wind_inputs").max_height(560.0).show(ui, |ui| self.inputs_ui(ui, state));
                });
                ui.separator();
                ui.vertical(|ui| match self.definition(&state.model) {
                    Err(e) => {
                        ui.colored_label(ui.visuals().error_fg_color, format!("Levels: {e}"));
                    }
                    Ok(def) => {
                        let fresh = self.preview.as_ref().is_some_and(|p| p.0 == def && p.1 == state.model_rev);
                        if !fresh {
                            let out = state.preview_wind_loads(&def).map_err(|e| e.0);
                            self.preview = Some((def.clone(), state.model_rev, out));
                        }
                        egui::ScrollArea::vertical().id_salt("wind_preview").max_height(500.0).show(ui, |ui| self.preview_ui(ui, state));
                        ui.separator();
                        ui.horizontal(|ui| {
                            let ok = self.preview.as_ref().is_some_and(|p| p.2.is_ok());
                            let label = if state.model.wind.is_some() { "Regenerate" } else { "Generate" };
                            if ui.add_enabled(ok, egui::Button::new(label)).on_hover_text("Write the loads as Wind patterns (and cases): one undo step").clicked() {
                                generate = Some(def);
                            }
                            if state.model.wind.is_some() && ui.button("Remove generated").clicked() {
                                remove = true;
                            }
                        });
                    }
                });
            });
        });
        if let Some(def) = generate {
            match state.generate_wind_loads(&def) {
                Ok(g) => {
                    let notes = g.applied.notes.join(" ");
                    state.apply(Ok(g.changed));
                    if !notes.is_empty() {
                        state.status = format!("{} {notes}", state.status);
                    }
                }
                Err(e) => state.apply(Err(e)),
            }
        }
        if remove {
            let r = state.remove_wind_loads();
            state.apply(Ok(r));
            self.loaded = false;
        }
        self.open = open;
    }

    fn speed(&mut self, ui: &mut Ui, v: &mut f64) {
        let (factor, suffix) = if self.mph { (MPH, " mph") } else { (1.0, " m/s") };
        let mut shown = *v / factor;
        if ui.add(egui::DragValue::new(&mut shown).speed(0.5).range(1.0..=300.0).max_decimals(2).suffix(suffix)).changed() {
            *v = shown * factor;
        }
    }

    fn inputs_ui(&mut self, ui: &mut Ui, state: &State) {
        let model = &state.model;
        let u = &model.display_units;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Code").strong());
            ui.selectable_value(&mut self.code, Code::Asce, "ASCE 7-22");
            ui.selectable_value(&mut self.code, Code::En, "EN 1991-1-4");
        });
        ui.add_space(4.0);
        match self.code {
            Code::Asce => self.asce_ui(ui, u),
            Code::En => self.en_ui(ui),
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Building").strong());
        let c = &mut self.common;
        ui.horizontal(|ui| {
            ui.label("Wind along");
            ui.add_enabled(model.options.active_dofs[0], egui::Checkbox::new(&mut c.directions[0], "X"));
            ui.add_enabled(model.options.active_dofs[1], egui::Checkbox::new(&mut c.directions[1], "Y"));
        });
        egui::Grid::new("wind_common").num_columns(2).show(ui, |ui| {
            ui.label("Storey levels");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.levels, Levels::Auto, "Auto").on_hover_text("Diaphragm elevations, the Z grid, or the elevations of the structural joints");
                ui.radio_value(&mut self.levels, Levels::Grid, "Z grid");
                ui.radio_value(&mut self.levels, Levels::User, "Given");
            });
            ui.end_row();
            if self.levels == Levels::User {
                ui.label(format!("Elevations ({})", Quantity::Length.label(u)));
                ui.add(egui::TextEdit::singleline(&mut self.levels_text).hint_text("3.5, 7, 10.5").desired_width(180.0));
                ui.end_row();
            }
            ui.label("Ground (base)");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.base_given, "Given");
                if self.base_given {
                    crate::widgets::quantity(ui, &mut self.base, Quantity::Length, u);
                } else {
                    ui.label(RichText::new("lowest support").weak());
                }
            });
            ui.end_row();
            ui.label("Plan dimensions").on_hover_text("Loaded widths: needed for planar frames; otherwise each storey's plan extent is used");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.plan_given, "Given");
                if self.plan_given {
                    ui.label("Lx");
                    crate::widgets::quantity(ui, &mut self.plan[0], Quantity::Length, u);
                    ui.label("Ly");
                    crate::widgets::quantity(ui, &mut self.plan[1], Quantity::Length, u);
                } else {
                    ui.label(RichText::new("from the joints").weak());
                }
            });
            ui.end_row();
            ui.label("Pattern names start with");
            ui.add(egui::TextEdit::singleline(&mut c.prefix).desired_width(80.0));
            ui.end_row();
        });
        ui.checkbox(&mut c.create_cases, "Create a linear static case per pattern");
        ui.label(
            RichText::new("Each level takes the wind on the wall from halfway down to halfway up; the force is shared by the level's joints and acts at the middle of the face.")
                .small()
                .weak(),
        );
    }

    fn asce_ui(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let mut v = self.asce.v;
        egui::Grid::new("wind_asce").num_columns(2).show(ui, |ui| {
            ui.label("Basic wind speed V").on_hover_text("From the ASCE Hazard Tool for the risk category (26.5)");
            ui.horizontal(|ui| {
                self.speed(ui, &mut v);
                ui.selectable_value(&mut self.mph, false, "m/s");
                ui.selectable_value(&mut self.mph, true, "mph");
            });
            ui.end_row();
            let p = &mut self.asce;
            ui.label("Exposure");
            ui.horizontal(|ui| {
                for e in Exposure::ALL {
                    ui.radio_value(&mut p.exposure, e, e.label());
                }
            });
            ui.end_row();
            ui.label("Kzt").on_hover_text("Topographic factor (26.8), 1 on flat terrain");
            ui.add(egui::DragValue::new(&mut p.kzt).speed(0.01).range(0.5..=3.0).max_decimals(3));
            ui.end_row();
            ui.label("Kd").on_hover_text("Wind directionality factor (Table 26.6-1): 0.85 for the MWFRS of buildings");
            ui.add(egui::DragValue::new(&mut p.kd).speed(0.01).range(0.5..=1.0).max_decimals(3));
            ui.end_row();
            ui.label("Ke").on_hover_text("Ground elevation factor (Table 26.9-1); 1 is always permitted");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.ke_given, "Given");
                if self.ke_given {
                    let mut ke = p.ke.unwrap_or(1.0);
                    ui.add(egui::DragValue::new(&mut ke).speed(0.01).range(0.5..=1.0).max_decimals(3));
                    p.ke = Some(ke);
                } else {
                    ui.label("ground elevation");
                    crate::widgets::quantity(ui, &mut p.ground_elevation, Quantity::Length, u);
                }
            });
            ui.end_row();
            ui.label("Enclosure").on_hover_text("Internal pressure coefficient GCpi (Table 26.13-1); it cancels in the storey forces");
            egui::ComboBox::from_id_salt("wind_enclosure").selected_text(p.enclosure.label()).show_ui(ui, |ui| {
                for e in Enclosure::ALL {
                    ui.selectable_value(&mut p.enclosure, e, e.label());
                }
            });
            ui.end_row();
            ui.label("Gust-effect factor");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.gust, Gust::Rigid, "0.85").on_hover_text("Rigid building, 26.11.1");
                ui.radio_value(&mut self.gust, Gust::Calculated, "Rigid, calc.").on_hover_text("G of 26.11.4 from Iz̄ and Q");
                ui.radio_value(&mut self.gust, Gust::Given, "Given");
                ui.radio_value(&mut self.gust, Gust::Flexible, "Flexible").on_hover_text("Gf of 26.11.5 from n1 and β");
            });
            ui.end_row();
            match self.gust {
                Gust::Rigid | Gust::Calculated => {}
                Gust::Given => {
                    ui.label("G");
                    ui.add(egui::DragValue::new(&mut self.g_given).speed(0.01).range(0.5..=2.0).max_decimals(3));
                    ui.end_row();
                }
                Gust::Flexible => {
                    ui.label("n1 along X, Y (Hz)");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.n1[0]).speed(0.01).range(0.01..=10.0).max_decimals(3));
                        ui.add(egui::DragValue::new(&mut self.n1[1]).speed(0.01).range(0.01..=10.0).max_decimals(3));
                    });
                    ui.end_row();
                    ui.label("Damping ratio β");
                    ui.add(egui::DragValue::new(&mut self.damping).speed(0.001).range(0.001..=0.2).max_decimals(3));
                    ui.end_row();
                }
            }
            let p = &mut self.asce;
            ui.label("Load cases (Fig. 27.3-8)");
            ui.horizontal(|ui| {
                let tips = ["Full load in each direction", "75 % with ±15 % eccentricity", "75 % in both directions at once", "56.3 % in both directions with eccentricity"];
                for (k, tip) in tips.iter().enumerate() {
                    ui.checkbox(&mut p.cases[k], format!("{}", k + 1)).on_hover_text(*tip);
                }
            });
            ui.end_row();
            ui.label("Minimum load (27.1.5)");
            ui.checkbox(&mut p.minimum, "16 lb/ft² on the walls, own patterns");
            ui.end_row();
        });
        self.asce.v = v;
    }

    fn en_ui(&mut self, ui: &mut Ui) {
        let mut vb0 = self.en.vb0;
        egui::Grid::new("wind_en").num_columns(2).show(ui, |ui| {
            ui.label("vb,0").on_hover_text("Fundamental value of the basic wind velocity (National Annex)");
            ui.horizontal(|ui| {
                self.speed(ui, &mut vb0);
                ui.selectable_value(&mut self.mph, false, "m/s");
                ui.selectable_value(&mut self.mph, true, "mph");
            });
            ui.end_row();
            let p = &mut self.en;
            let num = |ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, hover: &str| {
                ui.label(label).on_hover_text(hover);
                ui.add(egui::DragValue::new(v).speed(0.01).range(range).max_decimals(3));
                ui.end_row();
            };
            num(ui, "cdir", &mut p.cdir, 0.1..=1.5, "Directional factor (4.2, recommended 1.0)");
            num(ui, "cseason", &mut p.cseason, 0.1..=1.5, "Season factor (4.2, recommended 1.0)");
            ui.label("Terrain category");
            egui::ComboBox::from_id_salt("wind_terrain").selected_text(p.terrain.label()).width(60.0).show_ui(ui, |ui| {
                for t in TerrainCategory::ALL {
                    ui.selectable_value(&mut p.terrain, t, format!("{}: {}", t.label(), t.description()));
                }
            });
            ui.end_row();
            num(ui, "co", &mut p.co, 0.5..=3.0, "Orography factor (4.3.3), constant over the height");
            num(ui, "ρ (kg/m³)", &mut p.rho, 0.5..=2.0, "Air density (recommended 1.25)");
            num(ui, "kI", &mut p.ki, 0.5..=2.0, "Turbulence factor (recommended 1.0)");
            ui.label("cs·cd").on_hover_text("Structural factor: 1 for buildings below 15 m and the other cases of 6.2(1); otherwise 6.3.1 with Annex B");
            ui.horizontal(|ui| {
                let detailed = matches!(p.structural, StructuralFactor::Detailed { .. });
                if ui.radio(!detailed, "Given").clicked() && detailed {
                    p.structural = StructuralFactor::Given(1.0);
                }
                if ui.radio(detailed, "Annex B").clicked() && !detailed {
                    p.structural = StructuralFactor::Detailed { n1: [1.0, 1.0], delta: [0.05, 0.05] };
                }
                if let StructuralFactor::Given(c) = &mut p.structural {
                    ui.add(egui::DragValue::new(c).speed(0.01).range(0.5..=2.0).max_decimals(3));
                }
            });
            ui.end_row();
            if let StructuralFactor::Detailed { n1, delta } = &mut p.structural {
                ui.label("n1 along X, Y (Hz)").on_hover_text("Fundamental along-wind frequency for wind along X and along Y");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut n1[0]).speed(0.01).range(0.01..=20.0).max_decimals(3));
                    ui.add(egui::DragValue::new(&mut n1[1]).speed(0.01).range(0.01..=20.0).max_decimals(3));
                });
                ui.end_row();
                ui.label("δ along X, Y").on_hover_text("Logarithmic decrement of damping: structural + aerodynamic + devices (F.5)");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut delta[0]).speed(0.001).range(0.001..=1.0).max_decimals(4));
                    ui.add(egui::DragValue::new(&mut delta[1]).speed(0.001).range(0.001..=1.0).max_decimals(4));
                });
                ui.end_row();
            }
            ui.label("Lack of correlation");
            ui.checkbox(&mut p.correlation, "0.85 … 1 by h/d (7.2.2(3))");
            ui.end_row();
            ui.label("Torsion");
            ui.checkbox(&mut p.torsion, "Figure 7.1 distribution (7.1.2)").on_hover_text("Zone D varying linearly from 0 to its full value across the face, zone E uniform; two extra patterns per direction");
            ui.end_row();
        });
        self.en.vb0 = vb0;
    }

    fn preview_ui(&mut self, ui: &mut Ui, state: &State) {
        let u = &state.model.display_units;
        let Some((def, _, out)) = &self.preview else { return };
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return;
            }
        };
        let sig = keystone_loads::trace::fmt_sig;
        let force = |v: f64| format!("{} {}", sig(u.to_display(Quantity::Force, v)), Quantity::Force.label(u));
        let len = |v: f64| sig(u.to_display(Quantity::Length, v));
        let press = |v: f64| sig(u.to_display(Quantity::Pressure, v));
        ui.label(RichText::new(format!("{}: {} storey(s), h = {} {}", out.code, out.storeys.storeys.len(), len(out.storeys.height()), Quantity::Length.label(u))).strong());
        egui::Grid::new("wind_summary").num_columns(5).striped(true).show(ui, |ui| {
            for h in ["Wind along", "B (across)", "L (along)", "Σ F", "Overturning"] {
                ui.strong(h);
            }
            ui.end_row();
            for r in &out.directions {
                ui.label(r.direction.label());
                ui.label(len(r.crosswind));
                ui.label(len(r.alongwind));
                ui.label(force(r.base_shear));
                ui.label(format!("{} {}", sig(u.to_display(Quantity::Moment, r.overturning)), Quantity::Moment.label(u)));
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
                ui.selectable_value(&mut self.shown, r.direction, format!("Wind along {}", r.direction.label()));
            }
        });
        let Some(r) = out.direction(self.shown) else { return };
        let minimum = matches!(&def.code, WindCode::Asce7_22(p) if p.minimum);
        let q_label = if matches!(def.code, WindCode::Asce7_22(_)) { "qz mean" } else { "qp(ze)" };
        let pl = Quantity::Pressure.label(u);
        let ll = Quantity::Length.label(u);
        let mut heads = vec![
            "Storey".to_string(),
            format!("z ({ll})"),
            format!("wall ({ll})"),
            format!("{q_label} ({pl})"),
            format!("windward ({pl})"),
            format!("leeward ({pl})"),
            "F".into(),
            "V cumulative".into(),
        ];
        if minimum {
            heads.push("F min".into());
        }
        egui::Grid::new("wind_storeys").num_columns(heads.len()).striped(true).show(ui, |ui| {
            for h in &heads {
                ui.strong(h);
            }
            ui.end_row();
            for f in r.forces.iter().rev() {
                ui.label(&f.name);
                ui.label(len(f.height));
                ui.label(format!("{}–{}", len(f.zone[0]), len(f.zone[1])));
                ui.label(press(f.q_windward));
                ui.label(press(f.p_windward));
                ui.label(press(f.p_leeward));
                ui.label(force(f.force));
                ui.label(force(f.shear));
                if minimum {
                    ui.label(force(f.minimum));
                }
                ui.end_row();
            }
            ui.strong("Σ");
            for _ in 0..5 {
                ui.label("");
            }
            ui.strong(force(r.base_shear));
            ui.label("");
            if minimum {
                ui.strong(force(r.minimum_shear()));
            }
            ui.end_row();
        });
        if r.below > 0.0 {
            ui.label(RichText::new(format!("The wind below the lowest tributary wall ({}) goes straight into the base.", force(r.below))).small().weak());
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new(format!("Patterns ({})", out.patterns.len())).id_salt("wind_patterns").show(ui, |ui| {
            egui::Grid::new("wind_pattern_rows").num_columns(3).striped(true).show(ui, |ui| {
                for h in ["Pattern", "Load case", "Content"] {
                    ui.strong(h);
                }
                ui.end_row();
                for p in &out.patterns {
                    ui.label(format!("{}{}", def.prefix, p.suffix));
                    ui.label(&p.case);
                    let set = match p.set {
                        ForceSet::Design => "F",
                        ForceSet::Minimum => "Fmin",
                        ForceSet::Torsional => "FT",
                    };
                    let mut parts: Vec<String> = p.forces.iter().map(|(d, f)| format!("{} {set}{}", sig(*f), d.label())).collect();
                    parts.extend(p.torsion.iter().map(|(d, f)| format!("{} Mt{}", sig(*f), d.label())));
                    ui.label(parts.join(" + ").replace("+ -", "− "));
                    ui.end_row();
                }
            });
        });
        egui::CollapsingHeader::new("Calculation trace").id_salt("wind_trace").show(ui, |ui| {
            for sec in out.trace() {
                ui.label(RichText::new(&sec.heading).strong());
                for step in &sec.steps {
                    let text = keystone_loads::trace::render_step(step, &|v, unit| fmt_trace(u, v, unit));
                    match step {
                        TraceStep::Note(_) => ui.label(RichText::new(text).weak()),
                        TraceStep::Value { .. } => ui.label(RichText::new(text).monospace()),
                    };
                }
                ui.add_space(4.0);
            }
        });
    }
}
