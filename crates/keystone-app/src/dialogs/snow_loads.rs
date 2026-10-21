//! Define › Snow loads window: snow on roofs by EN 1991-1-3 or ASCE 7-22
//! Chapter 7, generated as one Snow pattern per load arrangement.
//!
//! The left column edits a draft definition: the code and its site inputs
//! (with clause references), the roofs (each a set of areas, floor load
//! areas or frames taken from the selection, with the ridge direction and
//! the roof surface options), the pattern prefix. The right column previews
//! each roof's geometry, a results table (shape coefficient and load per
//! side and arrangement, with the clause), a sketch of the selected
//! arrangement across the roof, the patterns and the calculation trace.
//! Generate writes the loads through the session command (one undo step);
//! running it again regenerates the same patterns and cases.

use super::*;
use super::seismic_loads::fmt_trace;
use keystone_core::snow::*;
use keystone_loads::snow::{Shape, SnowOutcome, TraceStep};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    En,
    Asce,
}

pub struct SnowDialog {
    pub open: bool,
    loaded: bool,
    code: Code,
    en: En1991Snow,
    asce: Asce7Snow,
    common: SnowLoads,
    /// Roof edited on the left.
    roof: usize,
    /// Arrangement and roof shown in the sketch.
    shown: usize,
    shown_roof: usize,
    /// Preview of the draft and the model revision it was computed from.
    preview: Option<(SnowLoads, u64, Result<SnowOutcome, String>)>,
}

impl Default for SnowDialog {
    fn default() -> Self {
        Self {
            open: false,
            loaded: false,
            code: Code::En,
            en: En1991Snow::default(),
            asce: Asce7Snow::default(),
            common: SnowLoads::new(SnowCode::En1991_1_3(En1991Snow::default())),
            roof: 0,
            shown: 0,
            shown_roof: 0,
            preview: None,
        }
    }
}

/// The code the project's standards suggest.
fn default_code(model: &Model) -> Code {
    match model.standards.as_ref().map(|s| s.region) {
        Some(keystone_core::model::standards::Region::Eurocode) => Code::En,
        Some(_) => Code::Asce,
        None => match model.combination_settings.as_ref().map(|s| s.code) {
            Some(keystone_core::combination_settings::CombinationCode::Asce7) => Code::Asce,
            _ => Code::En,
        },
    }
}

impl SnowDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.preview = None;
    }

    /// Loads the model's definition (or defaults with the selection as the first roof).
    fn load(&mut self, state: &State) {
        let model = &state.model;
        let def = match model.snow.clone() {
            Some(d) => d,
            None => {
                let code = match default_code(model) {
                    Code::En => SnowCode::En1991_1_3(En1991Snow::default()),
                    Code::Asce => SnowCode::Asce7_22(Asce7Snow::default()),
                };
                let mut d = SnowLoads::new(code);
                take_selection(&mut d.roofs[0], state);
                d
            }
        };
        match &def.code {
            SnowCode::En1991_1_3(p) => {
                self.code = Code::En;
                self.en = p.clone();
            }
            SnowCode::Asce7_22(p) => {
                self.code = Code::Asce;
                self.asce = p.clone();
            }
        }
        self.common = def;
        self.roof = 0;
        self.shown = 0;
        self.shown_roof = 0;
        self.loaded = true;
    }

    /// The definition the draft describes.
    fn definition(&self) -> SnowLoads {
        let code = match self.code {
            Code::En => SnowCode::En1991_1_3(self.en.clone()),
            Code::Asce => SnowCode::Asce7_22(self.asce.clone()),
        };
        SnowLoads { code, ..self.common.clone() }
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.load(state);
        }
        let mut open = true;
        let mut generate = None;
        let mut remove = false;
        crate::util::dialog(ctx, "Snow loads").open(&mut open).default_size([1180.0, 640.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(410.0);
                    egui::ScrollArea::vertical().id_salt("snow_inputs").max_height(600.0).show(ui, |ui| self.inputs_ui(ui, state));
                });
                ui.separator();
                ui.vertical(|ui| {
                    let def = self.definition();
                    let fresh = self.preview.as_ref().is_some_and(|p| p.0 == def && p.1 == state.model_rev);
                    if !fresh {
                        let out = state.preview_snow_loads(&def).map_err(|e| e.0);
                        self.preview = Some((def.clone(), state.model_rev, out));
                    }
                    egui::ScrollArea::vertical().id_salt("snow_preview").max_height(540.0).show(ui, |ui| self.preview_ui(ui, state));
                    ui.separator();
                    ui.horizontal(|ui| {
                        let ok = self.preview.as_ref().is_some_and(|p| p.2.is_ok());
                        let label = if state.model.snow.is_some() { "Regenerate" } else { "Generate" };
                        if ui
                            .add_enabled(ok, egui::Button::new(label))
                            .on_hover_text("Write one Snow pattern (and case) per load arrangement, replacing the loads generated before: one undo step")
                            .clicked()
                        {
                            generate = Some(def);
                        }
                        if state.model.snow.is_some() && ui.button("Remove generated").clicked() {
                            remove = true;
                        }
                    });
                });
            });
        });
        if let Some(def) = generate {
            match state.generate_snow_loads(&def) {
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
            let r = state.remove_snow_loads();
            state.apply(Ok(r));
            self.loaded = false;
        }
        self.open = open;
    }

    fn inputs_ui(&mut self, ui: &mut Ui, state: &State) {
        let u = &state.model.display_units;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Code").strong());
            ui.selectable_value(&mut self.code, Code::En, "EN 1991-1-3");
            ui.selectable_value(&mut self.code, Code::Asce, "ASCE 7-22");
        });
        ui.add_space(4.0);
        match self.code {
            Code::En => self.en_ui(ui, u),
            Code::Asce => self.asce_ui(ui, u),
        }
        ui.add_space(6.0);
        self.roofs_ui(ui, state);
        ui.add_space(6.0);
        let c = &mut self.common;
        egui::Grid::new("snow_common").num_columns(2).show(ui, |ui| {
            ui.label("Pattern names start with");
            ui.add(egui::TextEdit::singleline(&mut c.prefix).desired_width(80.0));
            ui.end_row();
        });
        ui.checkbox(&mut c.create_cases, "Create a linear static case per pattern");
        ui.label(
            RichText::new(
                "Snow acts per horizontal projection (EN: overhanging snow and snow guards as line loads; ASCE: domes from facets on one sphere). Areas and floor load areas get uniform or linear loads (free loads where the load changes inside them; \
                 load areas carry theirs to their beams), rafters and purlins a line load of their tributary width.",
            )
            .small()
            .weak(),
        );
    }

    fn en_ui(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let p = &mut self.en;
        egui::Grid::new("snow_en").num_columns(2).show(ui, |ui| {
            ui.label("sk").on_hover_text("Characteristic ground snow load at the site, from the National Annex (4.1); no maps are built in");
            widgets::quantity(ui, &mut p.sk, Quantity::Pressure, u);
            ui.end_row();
            ui.label("Ce").on_hover_text("Exposure coefficient, 5.2(7) and Table 5.1 (recommended values; the National Annex may give others)");
            ui.horizontal(|ui| {
                for (name, v, what) in keystone_loads::snow::en1991_1_3::EXPOSURE {
                    if ui.selectable_label(p.ce == v, format!("{name} {v}")).on_hover_text(what).clicked() {
                        p.ce = v;
                    }
                }
                ui.add(egui::DragValue::new(&mut p.ce).speed(0.01).range(0.1..=2.0).max_decimals(3));
            });
            ui.end_row();
            ui.label("Ct").on_hover_text("Thermal coefficient, 5.2(8): 1.0 unless a reduction for high thermal transmittance is justified");
            ui.add(egui::DragValue::new(&mut p.ct).speed(0.01).range(0.1..=1.5).max_decimals(3));
            ui.end_row();
            ui.label("μ1(0°)").on_hover_text("Table 5.2 as amended by A1:2015 (monopitch and flat roofs): nationally determined, recommended 0.8, at least 0.8");
            ui.add(egui::DragValue::new(&mut p.mu1_0).speed(0.01).range(0.8..=3.0).max_decimals(3));
            ui.end_row();
            ui.label("μ4,max").on_hover_text("Upper value of μ4 for cylindrical roofs (5.3.5(1) NOTE 1 as amended by A1:2015): nationally determined, recommended 2.0");
            ui.add(egui::DragValue::new(&mut p.mu4_max).speed(0.01).range(0.2..=5.0).max_decimals(2));
            ui.end_row();
            ui.label("Overhang k").on_hover_text("Coefficient k of snow overhanging the edge of a roof (6.3(2) NOTE): from the National Annex, or the recommended k = 3/d ≤ d·γ");
            ui.horizontal(|ui| {
                let mut na = p.overhang_k.is_some();
                if ui.checkbox(&mut na, "National Annex value").changed() {
                    p.overhang_k = na.then_some(1.0);
                }
                match &mut p.overhang_k {
                    Some(k) => {
                        ui.add(egui::DragValue::new(k).speed(0.01).range(0.0..=10.0).max_decimals(3));
                    }
                    None => {
                        ui.label(RichText::new("3/d ≤ d·γ").weak());
                    }
                }
            });
            ui.end_row();
            ui.label("Site altitude A").on_hover_text("For the snow combination factors of EN 1990 Table A1.1: above 1000 m the higher ψ apply; overhanging snow (6.3) is recommended above 800 m");
            widgets::quantity(ui, &mut p.altitude, Quantity::Length, u);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut p.nordic, "Finland, Iceland, Norway or Sweden").on_hover_text("EN 1990 Table A1.1: the higher ψ factors at any altitude");
            ui.end_row();
            ui.label("Combination factors");
            ui.label(match p.site() {
                SnowSite::High => "ψ0 0.70, ψ1 0.50, ψ2 0.20 (A1.1)",
                SnowSite::Low => "ψ0 0.50, ψ1 0.20, ψ2 0 (A1.1)",
            });
            ui.end_row();
        });
        ui.label(RichText::new("s = μi·Ce·Ct·sk (5.2(3)); μ1 (monopitch) and μ2 (duopitch) by Table 5.2 (A1:2015); drifted cases (ii), (iii) by Figure 5.2.").small().weak());
    }

    fn asce_ui(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let p = &mut self.asce;
        egui::Grid::new("snow_asce").num_columns(2).show(ui, |ui| {
            ui.label("pg").on_hover_text("Ground snow load for the risk category, from the ASCE Hazard Tool (7.2): strength level, no importance factor; no maps are built in");
            widgets::quantity(ui, &mut p.pg, Quantity::Pressure, u);
            ui.end_row();
            ui.label("Risk category").on_hover_text("Table 1.5-1; sets pm,max of Table 7.3-4 (25, 30, 35, 40 psf)");
            ui.horizontal(|ui| {
                for (k, n) in ["I", "II", "III", "IV"].iter().enumerate() {
                    ui.radio_value(&mut p.risk_category, k as u8 + 1, *n);
                }
            });
            ui.end_row();
            ui.label("Ce").on_hover_text("Exposure factor, Table 7.3-1: surface roughness and roof exposure");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut p.ce).speed(0.01).range(0.5..=1.5).max_decimals(3));
                ui.menu_button("Table 7.3-1…", |ui| {
                    egui::Grid::new("snow_ce_table").num_columns(4).show(ui, |ui| {
                        for h in ["Surface roughness", "Fully exposed", "Partially exposed", "Sheltered"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for (row, vals) in keystone_loads::snow::asce7::EXPOSURE {
                            ui.label(row);
                            for v in vals {
                                match v {
                                    Some(v) => {
                                        if ui.button(format!("{v}")).clicked() {
                                            p.ce = v;
                                            ui.close();
                                        }
                                    }
                                    None => {
                                        ui.label("-");
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
            });
            ui.end_row();
            ui.label("Ct").on_hover_text("Thermal factor, Tables 7.3-2 and 7.3-3; also selects the Cs curve of Figure 7.4-1");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut p.ct).speed(0.01).range(0.5..=1.5).max_decimals(3));
                ui.menu_button("Tables 7.3-2/3…", |ui| {
                    for (row, v) in keystone_loads::snow::asce7::THERMAL {
                        if ui.button(format!("{v}: {row}")).clicked() {
                            p.ct = v;
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.label("Heated structure, unventilated roof (Table 7.3-3):");
                    let id = ui.make_persistent_id("snow_r_roof");
                    let mut r = ui.data_mut(|d| *d.get_temp_mut_or(id, 30.0f64));
                    ui.horizontal(|ui| {
                        ui.label("R roof (h·ft²·°F/Btu)");
                        ui.add(egui::DragValue::new(&mut r).speed(1.0).range(1.0..=100.0));
                        let ct = keystone_loads::snow::asce7::ct_unventilated(r, p.pg / keystone_loads::snow::asce7::PSF);
                        if ui.button(format!("Use Ct = {ct:.3}")).on_hover_text("Interpolated in R and pg (footnote a); 1.2 above R = 50 (footnote b)").clicked() {
                            p.ct = (ct * 1000.0).round() / 1000.0;
                            ui.close();
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(id, r));
                });
            });
            ui.end_row();
            ui.label("W2").on_hover_text("Winter wind parameter (Figure 7.6-1, from the ASCE Hazard Tool): share of time the wind exceeds 10 mph, October to April; for the drift height of Eq. 7.6-1");
            ui.add(egui::DragValue::new(&mut p.w2).speed(0.01).range(0.0..=1.0).max_decimals(3));
            ui.end_row();
            ui.label("Minimum load (7.3.3)");
            ui.checkbox(&mut p.minimum, "Own pattern on roofs below 15°");
            ui.end_row();
            ui.label("Unbalanced (7.6.1)");
            ui.checkbox(&mut p.unbalanced, "Gable roofs, wind from each side");
            ui.end_row();
            ui.label("Rain-on-snow (7.10)");
            ui.checkbox(&mut p.rain_on_snow, "8 psf where pg ≤ pm,max and θ < W/50");
            ui.end_row();
        });
        ui.label(RichText::new("pf = 0.7·Ce·Ct·pg (7.3-1), ps = Cs·pf (7.4-1); pm = min(pg, pm,max) as a separate case.").small().weak());
    }

    fn roofs_ui(&mut self, ui: &mut Ui, state: &State) {
        let model = &state.model;
        let u = &model.display_units;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Roofs").strong());
            if ui.button("Add from selection").on_hover_text("A new roof made of the selected areas, floor load areas and frames").clicked() {
                let mut r = SnowRoof { name: next_roof_name(&self.common.roofs), ..Default::default() };
                take_selection(&mut r, state);
                self.common.roofs.push(r);
                self.roof = self.common.roofs.len() - 1;
            }
            if self.common.roofs.len() > 1 && ui.button("Remove").clicked() {
                self.common.roofs.remove(self.roof.min(self.common.roofs.len() - 1));
                self.roof = 0;
            }
        });
        if self.common.roofs.is_empty() {
            ui.label(RichText::new("Select the roof's areas, floor load areas or rafters and purlins, then Add from selection.").weak());
            return;
        }
        self.roof = self.roof.min(self.common.roofs.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (k, r) in self.common.roofs.iter().enumerate() {
                ui.selectable_value(&mut self.roof, k, &r.name);
            }
        });
        let asce = self.code == Code::Asce;
        let others: Vec<String> = self.common.roofs.iter().enumerate().filter(|(k, _)| *k != self.roof).map(|(_, r)| r.name.clone()).collect();
        let is_dome = self
            .preview
            .as_ref()
            .and_then(|p| p.2.as_ref().ok())
            .and_then(|o| o.roofs.get(self.roof))
            .is_some_and(|r| r.geometry.shape == Shape::Dome);
        let r = &mut self.common.roofs[self.roof];
        egui::Grid::new("snow_roof").num_columns(2).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(80.0));
            ui.end_row();
            ui.label("Carried by");
            ui.vertical(|ui| {
                ui.label(format!("{} area(s), {} floor load area(s), {} frame(s)", r.areas.len(), r.load_areas.len(), r.frames.len()));
                if ui.button("Set from selection").on_hover_text("Replace this roof's objects by the selected areas, floor load areas and frames").clicked() {
                    take_selection(r, state);
                }
            });
            ui.end_row();
            if !r.frames.is_empty() {
                ui.label("Frame tributary width").on_hover_text("Spacing of the rafters (or purlins): each frame carries the snow on this width");
                widgets::quantity(ui, &mut r.frame_width, Quantity::Length, u);
                ui.end_row();
            }
            ui.label("Ridge");
            ui.horizontal(|ui| {
                for a in RidgeAxis::ALL {
                    ui.radio_value(&mut r.ridge, a, a.label());
                }
            });
            ui.end_row();
            ui.label("Sliding");
            ui.checkbox(&mut r.obstructed, "Snow fences, guards or a parapet at the eaves").on_hover_text(if asce {
                "Snow cannot slide off: the slippery-surface curve of Figure 7.4-1 does not apply"
            } else {
                "Snow cannot slide off: μ1 not below 0.8 (5.3.2(2), 5.3.3(3))"
            });
            ui.end_row();
            if asce {
                ui.label("Surface");
                ui.checkbox(&mut r.slippery, "Slippery (metal, slate, glass, smooth membranes)").on_hover_text("Unobstructed slippery surfaces use the slippery-surface lines of Figure 7.4-1(b), (c) (Ct above 1.1)");
                ui.end_row();
                ui.label("Rafters");
                ui.checkbox(&mut r.simple_rafters, "Simply supported, prismatic, ridge to eave").on_hover_text("7.6.1: with W ≤ 20 ft the unbalanced load is pg on the leeward side only");
                ui.end_row();
            }
            ui.label("Taller part");
            ui.vertical(|ui| {
                let mut on = r.step.is_some();
                if ui.checkbox(&mut on, "Lower roof against a taller part").on_hover_text(if asce { "Leeward and windward drifts, 7.7.1" } else { "Drift at an abrupt change of height, 5.3.6" }).changed() {
                    r.step = on.then(RoofStep::default);
                }
                if let Some(st) = &mut r.step {
                    egui::Grid::new("snow_step").num_columns(2).show(ui, |ui| {
                        ui.label("Taller part at");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut st.at_end, false, "low edge (−)");
                            ui.radio_value(&mut st.at_end, true, "high edge (+)");
                        });
                        ui.end_row();
                        ui.label("h").on_hover_text("Height from the lower roof to the top of the taller part");
                        widgets::quantity(ui, &mut st.h, Quantity::Length, u);
                        ui.end_row();
                        ui.label(if asce { "lu upper" } else { "b1" }).on_hover_text("Plan length of the upper roof across the step");
                        widgets::quantity(ui, &mut st.b1, Quantity::Length, u);
                        ui.end_row();
                        if !asce {
                            ui.label("μs").on_hover_text("Snow sliding from the upper roof (5.3.6(1)): 0 for an upper roof pitch of 15° or less; otherwise from 50 % of the upper slope's total load");
                            ui.add(egui::DragValue::new(&mut st.mu_s).speed(0.01).range(0.0..=5.0).max_decimals(3));
                            ui.end_row();
                        }
                        ui.label("Upper roof").on_hover_text(if asce {
                            "Another roof of this definition above the step: snow sliding off it (7.9) as its own pattern"
                        } else {
                            "Another roof of this definition above the step: the trace shows 50 % of its adjacent slope's load for μs (5.3.6(1))"
                        });
                        egui::ComboBox::from_id_salt("snow_upper_roof").selected_text(st.upper_roof.clone().unwrap_or_else(|| "None".into())).show_ui(ui, |ui| {
                            ui.selectable_value(&mut st.upper_roof, None, "None");
                            for n in &others {
                                ui.selectable_value(&mut st.upper_roof, Some(n.clone()), n);
                            }
                        });
                        ui.end_row();
                    });
                }
            });
            ui.end_row();
            ui.label("Parapets, projections").on_hover_text(if asce {
                "Drifts at parapets and roof projections (7.8), flat roofs: windward drift method with 0.75·hd"
            } else {
                "Drifting at projections and obstructions (6.2), quasi-horizontal (flat) roofs: μ2 = γh/sk within 0.8…2.0 over ls = 2h within 5…15 m"
            });
            ui.vertical(|ui| {
                let mut remove = None;
                for (k, ob) in r.obstructions.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        match &mut ob.kind {
                            ObstructionKind::Parapet(edge) => {
                                ui.label("Parapet on");
                                egui::ComboBox::from_id_salt(("snow_ob_edge", k)).selected_text(edge.label()).show_ui(ui, |ui| {
                                    for e in RoofEdge::ALL {
                                        ui.selectable_value(edge, e, e.label());
                                    }
                                });
                            }
                            ObstructionKind::Projection { from, to } => {
                                ui.label("Projection X");
                                widgets::quantity(ui, &mut from[0], Quantity::Length, u);
                                widgets::quantity(ui, &mut to[0], Quantity::Length, u);
                                ui.label("Y");
                                widgets::quantity(ui, &mut from[1], Quantity::Length, u);
                                widgets::quantity(ui, &mut to[1], Quantity::Length, u);
                            }
                        }
                        ui.label("h");
                        widgets::quantity(ui, &mut ob.h, Quantity::Length, u);
                        if ui.small_button("Remove").clicked() {
                            remove = Some(k);
                        }
                    });
                }
                if let Some(k) = remove {
                    r.obstructions.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add parapet").clicked() {
                        r.obstructions.push(Obstruction::default());
                    }
                    if ui.button("Add projection").clicked() {
                        r.obstructions.push(Obstruction { kind: ObstructionKind::Projection { from: [0.0, 0.0], to: [2.0, 2.0] }, h: 1.0 });
                    }
                });
            });
            ui.end_row();
            if !asce {
                ui.label("Snow overhang").on_hover_text("6.3: snow overhanging the eaves of a roof cantilevered beyond the walls, se = k·s²/γ per metre at the edge (undrifted arrangement)");
                ui.horizontal_wrapped(|ui| {
                    for e in RoofEdge::ALL {
                        let mut on = r.overhang.contains(&e);
                        if ui.checkbox(&mut on, e.label()).changed() {
                            if on {
                                r.overhang.push(e);
                            } else {
                                r.overhang.retain(|x| *x != e);
                            }
                        }
                    }
                });
                ui.end_row();
                ui.label("Snow guards").on_hover_text("6.4: guards, fences or other obstacles parallel to an eave hold sliding snow: Fs = s·b·sin α per metre along the slope (undrifted arrangement); the slope keeps μ ≥ 0.8");
                ui.vertical(|ui| {
                    let mut remove = None;
                    for (k, gd) in r.guards.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label("Parallel to");
                            egui::ComboBox::from_id_salt(("snow_guard_edge", k)).selected_text(gd.edge.label()).show_ui(ui, |ui| {
                                for e in RoofEdge::ALL {
                                    ui.selectable_value(&mut gd.edge, e, e.label());
                                }
                            });
                            ui.label("at").on_hover_text("Plan distance from that edge (0: at the eave)");
                            widgets::quantity(ui, &mut gd.offset, Quantity::Length, u);
                            if ui.small_button("Remove").clicked() {
                                remove = Some(k);
                            }
                        });
                    }
                    if let Some(k) = remove {
                        r.guards.remove(k);
                    }
                    if ui.button("Add snow guard").clicked() {
                        r.guards.push(SnowGuard::default());
                    }
                });
                ui.end_row();
            }
            if asce && is_dome {
                ui.label("Dome").on_hover_text("7.6.4: the unbalanced load on the downwind 90° sector for each wind direction, evenly spaced from +X");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut r.dome_directions).range(1..=16));
                    ui.label("wind directions");
                });
                ui.end_row();
            }
            if asce {
                ui.label("Partial loads").on_hover_text("7.5: continuous members (purlins, beams, slabs over supports) with the balanced load on some spans and half on the others (Cases 1–3)");
                ui.vertical(|ui| {
                    let mut on = r.partial.is_some();
                    if ui.checkbox(&mut on, "Continuous members (7.5)").changed() {
                        r.partial = on.then(PartialLoading::default);
                    }
                    if let Some(pl) = &mut r.partial {
                        ui.horizontal(|ui| {
                            ui.label("Members along");
                            ui.radio_value(&mut pl.along_x, true, "X");
                            ui.radio_value(&mut pl.along_x, false, "Y");
                        });
                        let id = ui.make_persistent_id(("snow_supports", self.roof));
                        let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| pl.supports.iter().map(|v| keystone_loads::trace::fmt_sig(u.to_display(Quantity::Length, *v))).collect::<Vec<_>>().join(", "));
                        ui.horizontal(|ui| {
                            ui.label(format!("Support lines ({})", Quantity::Length.label(u))).on_hover_text("Coordinates along the members, comma separated; empty: the ends of the roof's frames that run along them");
                            if ui.add(egui::TextEdit::singleline(&mut text).desired_width(160.0)).changed() {
                                pl.supports = text.split(',').filter_map(|s| s.trim().parse::<f64>().ok()).map(|v| u.from_display(Quantity::Length, v)).collect();
                            }
                        });
                        ui.data_mut(|d| d.insert_temp(id, text));
                    }
                });
                ui.end_row();
            }
        });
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
        let len = |v: f64| format!("{} {}", sig(u.to_display(Quantity::Length, v)), Quantity::Length.label(u));
        let pl = Quantity::Pressure.label(u);
        let press = |v: f64| sig(u.to_display(Quantity::Pressure, v));
        ui.label(RichText::new(format!("{}: {} roof(s), {} load arrangement(s)", out.code, out.roofs.len(), out.patterns.len())).strong());
        egui::Grid::new("snow_roofs_summary").num_columns(4).striped(true).show(ui, |ui| {
            for h in ["Roof", "Shape", "Ridge", "Slopes"] {
                ui.strong(h);
            }
            ui.end_row();
            for r in &out.roofs {
                let g = &r.geometry;
                ui.label(&r.name);
                ui.label(g.shape.label());
                ui.label(if matches!(g.shape, Shape::Flat | Shape::Dome) { "-".to_string() } else { format!("along {}", ["X", "Y"][g.axis.along()]) });
                match &g.dome {
                    Some(d) => {
                        ui.label(format!("sphere R = {}, eaves r = {} at {}°", len(d.sphere), len(d.radius), sig(d.slope_at(d.radius))));
                    }
                    None => {
                        let slopes: Vec<String> = g.sides.iter().map(|s| format!("{}: α = {}°, {} wide", s.name, sig(s.pitch), len(s.width()))).collect();
                        ui.label(slopes.join("; "));
                    }
                }
                ui.end_row();
            }
        });
        for n in &out.notes {
            ui.colored_label(ui.visuals().warn_fg_color, n);
        }
        ui.add_space(4.0);
        let coef = if def.code.label() == "EN 1991-1-3" { "μ" } else { "p/pg" };
        ui.label(RichText::new("Results").strong());
        egui::Grid::new("snow_results").num_columns(6).striped(true).show(ui, |ui| {
            // Numbers right-aligned under right-aligned headers (UI review #16).
            for h in ["Pattern", "Roof", "Range"] {
                ui.strong(h);
            }
            crate::widgets::num_header(ui, coef);
            crate::widgets::num_header(ui, format!("load ({pl})"));
            ui.strong("Clause");
            ui.end_row();
            for (k, p) in out.patterns.iter().enumerate() {
                for (r, profile) in out.roofs.iter().zip(&p.profiles) {
                    for piece in &profile.pieces {
                        // A dome's load: the radii from the axis, once.
                        let radial = profile.radial.as_ref().map(|rad| rad.u0);
                        if radial.is_some_and(|u0| piece.u[0] < u0 - 1e-9) {
                            continue;
                        }
                        ui.label(format!("{}{}", def.prefix, p.suffix)).on_hover_text(&p.title);
                        ui.label(&r.name);
                        match radial {
                            Some(u0) => ui.label(format!("r = {} … {}", len(piece.u[0] - u0), len(piece.u[1] - u0))),
                            None => ui.label(range_label(&r.geometry, piece.u, &len)),
                        };
                        crate::widgets::num_cell(ui, pair(piece.coef, &|v| sig(v))).on_hover_text(&piece.what);
                        crate::widgets::num_cell(ui, pair(piece.q, &press));
                        ui.label(&piece.clause);
                        ui.end_row();
                    }
                    for line in &profile.lines {
                        let g = &r.geometry;
                        let (run, at) = if line.axis() == 0 { (g.axis.u_name(), (g.axis.v_name(), line.from[1])) } else { (g.axis.v_name(), (g.axis.u_name(), line.from[0])) };
                        let (a, b) = if line.axis() == 0 { (line.from[0], line.to[0]) } else { (line.from[1], line.to[1]) };
                        ui.label(format!("{}{}", def.prefix, p.suffix)).on_hover_text(&p.title);
                        ui.label(&r.name);
                        ui.label(format!("line {} = {}, {} {} … {}", at.0, len(at.1), run, len(a.min(b)), len(a.max(b))));
                        crate::widgets::num_cell(ui, "-");
                        crate::widgets::num_cell(ui, format!("{} {}", sig(u.to_display(Quantity::ForcePerLength, line.value)), Quantity::ForcePerLength.label(u))).on_hover_text(&line.what);
                        ui.label(&line.clause);
                        ui.end_row();
                    }
                    for patch in &profile.patches {
                        ui.label(format!("{}{}", def.prefix, p.suffix)).on_hover_text(&p.title);
                        ui.label(&r.name);
                        let (lo, hi) = patch.poly.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(l, h), q| ([l[0].min(q[0]), l[1].min(q[1])], [h[0].max(q[0]), h[1].max(q[1])]));
                        let g = &r.geometry;
                        ui.label(format!("{} {}…{}, {} {}…{}", g.axis.u_name(), len(lo[0]), len(hi[0]), g.axis.v_name(), len(lo[1]), len(hi[1])));
                        crate::widgets::num_cell(ui, pair(patch.coef, &|v| sig(v))).on_hover_text(&patch.what);
                        crate::widgets::num_cell(ui, pair(patch.q, &press));
                        ui.label(&patch.clause);
                        ui.end_row();
                    }
                }
                let _ = k;
            }
        });
        ui.add_space(4.0);
        // Sketch of one arrangement across one roof.
        self.shown = self.shown.min(out.patterns.len().saturating_sub(1));
        self.shown_roof = self.shown_roof.min(out.roofs.len().saturating_sub(1));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Sketch").strong());
            for (k, p) in out.patterns.iter().enumerate() {
                ui.selectable_value(&mut self.shown, k, format!("{}{}", def.prefix, p.suffix)).on_hover_text(&p.title);
            }
            if out.roofs.len() > 1 {
                ui.separator();
                for (k, r) in out.roofs.iter().enumerate() {
                    ui.selectable_value(&mut self.shown_roof, k, &r.name);
                }
            }
        });
        if let (Some(p), Some(r)) = (out.patterns.get(self.shown), out.roofs.get(self.shown_roof)) {
            ui.label(RichText::new(format!("{}  [{}]", p.title, p.clause)).small());
            sketch(ui, &r.geometry, &p.profiles[self.shown_roof], &|v| format!("{} {pl}", press(v)));
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Calculation trace").id_salt("snow_trace").show(ui, |ui| {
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

/// "a" or "a … b" for a value pair.
fn pair(v: [f64; 2], f: &dyn Fn(f64) -> String) -> String {
    let (a, b) = (f(v[0]), f(v[1]));
    if a == b { a } else { format!("{a} … {b}") }
}

/// A piece's plan range, named by its side when it covers a whole side.
fn range_label(g: &keystone_loads::snow::RoofGeometry, u: [f64; 2], len: &dyn Fn(f64) -> String) -> String {
    let tol = g.tol;
    if let Some(s) = g.sides.iter().find(|s| (s.u[0] - u[0]).abs() <= tol && (s.u[1] - u[1]).abs() <= tol) {
        return s.name.clone();
    }
    format!("{} = {} … {}", g.axis.u_name(), len(u[0]), len(u[1]))
}

fn next_roof_name(roofs: &[SnowRoof]) -> String {
    (1..).map(|n| format!("R{n}")).find(|n| !roofs.iter().any(|r| &r.name == n)).unwrap()
}

/// Puts the selected areas, floor load areas and frames on the roof.
fn take_selection(r: &mut SnowRoof, state: &State) {
    let s = &state.selection;
    r.areas = s.areas.iter().copied().collect();
    r.load_areas = s.load_areas.iter().copied().collect();
    r.frames = s.frames.iter().copied().collect();
}

/// The roof across the ridge with the load drawn above it.
fn sketch(ui: &mut Ui, g: &keystone_loads::snow::RoofGeometry, profile: &keystone_loads::snow::Profile, label: &dyn Fn(f64) -> String) {
    use egui::{Color32, Pos2, Shape as EShape, Stroke, pos2, vec2};
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width().clamp(360.0, 640.0), 210.0), egui::Sense::hover());
    let rect = resp.rect.shrink2(vec2(24.0, 14.0));
    let visuals = ui.visuals();
    let roof_color = visuals.text_color();
    let load_color = Color32::from_rgb(80, 140, 220);
    let span = (g.u[1] - g.u[0]).max(1e-9);
    let z_lo = g.sides.iter().map(|s| s.z_eave.min(s.z_ridge)).fold(f64::INFINITY, f64::min);
    let z_hi = g.sides.iter().map(|s| s.z_eave.max(s.z_ridge)).fold(f64::NEG_INFINITY, f64::max);
    let rise = (z_hi - z_lo).max(0.0);
    // Geometry gets the lower part of the box, the load the upper part.
    let geo_h = (rect.height() * 0.45) as f64;
    let scale = (rect.width() as f64 / span).min(if rise > 0.0 { geo_h / rise } else { f64::INFINITY });
    let x0 = rect.center().x as f64 - 0.5 * span * scale;
    let base = rect.bottom() as f64 - 18.0;
    let to = |u: f64, z: f64| pos2((x0 + (u - g.u[0]) * scale) as f32, (base - (z - z_lo) * scale) as f32);
    // Roof line (a dome: its meridian through the axis).
    let mut pts: Vec<Pos2> = Vec::new();
    match &g.dome {
        Some(d) => {
            let c = 0.5 * (g.u[0] + g.u[1]);
            for k in 0..=48 {
                let x = -d.radius + 2.0 * d.radius * k as f64 / 48.0;
                pts.push(to(c + x, d.z_at(x.abs())));
            }
        }
        None => {
            for s in &g.sides {
                pts.push(to(s.u[0], s.z_at(s.u[0])));
                pts.push(to(s.u[1], s.z_at(s.u[1])));
            }
        }
    }
    painter.add(EShape::line(pts, Stroke::new(2.0, roof_color)));
    let z_roof = |u: f64| match &g.dome {
        Some(d) => d.z_at((u - 0.5 * (g.u[0] + g.u[1])).abs()),
        None => g.z_at(u),
    };
    let qmax = profile.max();
    if qmax <= 0.0 {
        let text = if profile.patches.is_empty() { "no snow load" } else { "loads on parts of the roof in plan: see the results table" };
        painter.text(rect.center_top() + vec2(0.0, 8.0), egui::Align2::CENTER_TOP, text, egui::FontId::proportional(12.0), roof_color);
        return;
    }
    let top_room = (base - (rise * scale) - rect.top() as f64 - 22.0).max(30.0);
    let hq = top_room / qmax;
    let gap = 6.0;
    for piece in &profile.pieces {
        let (a, b) = (piece.u[0], piece.u[1]);
        let ya = to(a, z_roof(a)).y as f64 - gap;
        let yb = to(b, z_roof(b)).y as f64 - gap;
        let xa = to(a, 0.0).x;
        let xb = to(b, 0.0).x;
        let poly = vec![
            pos2(xa, ya as f32),
            pos2(xb, yb as f32),
            pos2(xb, (yb - piece.q[1] * hq) as f32),
            pos2(xa, (ya - piece.q[0] * hq) as f32),
        ];
        painter.add(EShape::convex_polygon(poly, load_color.gamma_multiply(0.25), Stroke::new(1.0, load_color)));
        // Arrows.
        let n = (((xb - xa) / 18.0).floor() as usize).max(1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let u = a + (b - a) * t;
            let q = piece.at(u);
            if q <= 0.0 {
                continue;
            }
            let y_roof = to(u, z_roof(u)).y as f64 - gap;
            let x = to(u, 0.0).x;
            let tip = pos2(x, y_roof as f32);
            painter.line_segment([pos2(x, (y_roof - q * hq) as f32), tip], Stroke::new(1.0, load_color));
            painter.line_segment([tip, tip + vec2(-3.0, -5.0)], Stroke::new(1.0, load_color));
            painter.line_segment([tip, tip + vec2(3.0, -5.0)], Stroke::new(1.0, load_color));
        }
        let mid = 0.5 * (a + b);
        let ymid = to(mid, z_roof(mid)).y as f64 - gap - piece.at(mid) * hq - 3.0;
        let text = format!("{}  ({})", label(0.5 * (piece.q[0] + piece.q[1])), pair(piece.coef, &|v| keystone_loads::trace::fmt_sig(v)));
        painter.text(pos2(to(mid, 0.0).x, ymid as f32), egui::Align2::CENTER_BOTTOM, text, egui::FontId::proportional(11.0), roof_color);
    }
    painter.text(
        pos2(rect.left(), rect.bottom()),
        egui::Align2::LEFT_BOTTOM,
        match &profile.radial {
            Some(rad) if rad.downwind.is_some() => "section through the axis along the wind, downwind to the right (load on the 90° sector, tapering over 22.5° each side)".to_string(),
            Some(_) => "section through the axis (the same all round)".to_string(),
            None if !profile.lines.is_empty() => format!("{} (across the ridge); line loads at edges and guards: see the results table", g.axis.u_name()),
            None => format!("{} (across the ridge)", g.axis.u_name()),
        },
        egui::FontId::proportional(11.0),
        visuals.weak_text_color(),
    );
}
