//! Define › Earth and water pressure window: lateral soil pressure on
//! basement and retaining walls and fluid pressure in tanks, generated as
//! area loads normal to the walls, one pattern per kind of pressure.
//!
//! The left column edits a draft definition: sets of walls taken from the
//! selection, each with the side the soil or fluid is on, the soil (unit
//! weights, φ', ground slope, coefficient at rest / Rankine / Coulomb /
//! given, ground level, surcharge), the water table or fluid level, and the
//! names and action categories of the generated patterns. The right column
//! previews each set: the coefficient, the resultants per metre of wall, a
//! pressure diagram over the walls' height and the calculation trace.
//! Generate writes the loads through the session command (one undo step);
//! running it again regenerates the same patterns and cases.

use super::*;
use super::seismic_loads::fmt_trace;
use keystone_core::earth::*;
use keystone_loads::earth::{EarthOutcome, SetResult};
use keystone_loads::trace::TraceStep;

#[derive(Default)]
pub struct EarthDialog {
    pub open: bool,
    loaded: bool,
    draft: EarthPressureLoads,
    /// Set edited on the left.
    set: usize,
    /// Set shown in the diagram.
    shown: usize,
    /// Preview of the draft and the model revision it was computed from.
    preview: Option<(EarthPressureLoads, u64, Result<EarthOutcome, String>)>,
}

/// Colours of the kinds of pressure in the diagram.
fn kind_color(kind: PressureKind) -> egui::Color32 {
    match kind {
        PressureKind::Earth => egui::Color32::from_rgb(170, 120, 70),
        PressureKind::Surcharge => egui::Color32::from_rgb(220, 160, 40),
        PressureKind::Groundwater | PressureKind::Fluid => egui::Color32::from_rgb(70, 130, 220),
    }
}

impl EarthDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.preview = None;
    }

    /// Loads the model's definition (or defaults with the selection as the first set).
    fn load(&mut self, state: &State) {
        self.draft = match state.model.earth.clone() {
            Some(d) => d,
            None => {
                let mut d = EarthPressureLoads::default();
                take_selection(&mut d.sets[0], state);
                // Ground at the top of the selected walls.
                if let (Some(top), Some(soil)) = (top_of(&d.sets[0], &state.model), d.sets[0].soil.as_mut()) {
                    soil.ground = top;
                }
                d
            }
        };
        self.set = 0;
        self.shown = 0;
        self.loaded = true;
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
        crate::util::dialog(ctx, "Earth and water pressure").open(&mut open).default_size([1120.0, 640.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(400.0);
                    egui::ScrollArea::vertical().id_salt("earth_inputs").max_height(600.0).show(ui, |ui| self.inputs_ui(ui, state));
                });
                ui.separator();
                ui.vertical(|ui| {
                    let def = self.draft.clone();
                    let fresh = self.preview.as_ref().is_some_and(|p| p.0 == def && p.1 == state.model_rev);
                    if !fresh {
                        let out = state.preview_earth_pressure(&def).map_err(|e| e.0);
                        self.preview = Some((def.clone(), state.model_rev, out));
                    }
                    egui::ScrollArea::vertical().id_salt("earth_preview").max_height(540.0).show(ui, |ui| self.preview_ui(ui, state));
                    ui.separator();
                    ui.horizontal(|ui| {
                        let ok = self.preview.as_ref().is_some_and(|p| p.2.as_ref().is_ok_and(|o| !o.patterns.is_empty()));
                        let label = if state.model.earth.is_some() { "Regenerate" } else { "Generate" };
                        if ui
                            .add_enabled(ok, egui::Button::new(label))
                            .on_hover_text("Write one pattern (and case) per kind of pressure, replacing the loads generated before: one undo step")
                            .clicked()
                        {
                            generate = Some(def);
                        }
                        if state.model.earth.is_some() && ui.button("Remove generated").clicked() {
                            remove = true;
                        }
                    });
                });
            });
        });
        if let Some(def) = generate {
            let r = state.generate_earth_pressure(&def).map(|g| g.changed);
            state.apply(r);
        }
        if remove {
            let r = state.remove_earth_pressure();
            state.apply(Ok(r));
            self.loaded = false;
        }
        self.open = open;
    }

    fn inputs_ui(&mut self, ui: &mut Ui, state: &State) {
        let model = &state.model;
        let u = &model.display_units;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Wall sets").strong());
            if ui.button("Add from selection").on_hover_text("A new set made of the selected walls (areas)").clicked() {
                let mut s = WallSet { name: next_set_name(&self.draft.sets), ..Default::default() };
                take_selection(&mut s, state);
                if let (Some(top), Some(soil)) = (top_of(&s, model), s.soil.as_mut()) {
                    soil.ground = top;
                }
                self.draft.sets.push(s);
                self.set = self.draft.sets.len() - 1;
            }
            if self.draft.sets.len() > 1 && ui.button("Remove").clicked() {
                self.draft.sets.remove(self.set.min(self.draft.sets.len() - 1));
                self.set = 0;
            }
        });
        if self.draft.sets.is_empty() {
            ui.label(RichText::new("Select the walls (areas), then Add from selection.").weak());
            return;
        }
        self.set = self.set.min(self.draft.sets.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (k, s) in self.draft.sets.iter().enumerate() {
                ui.selectable_value(&mut self.set, k, &s.name);
            }
        });
        let s = &mut self.draft.sets[self.set];
        egui::Grid::new("earth_set").num_columns(2).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(80.0));
            ui.end_row();
            ui.label("Walls");
            ui.vertical(|ui| {
                ui.label(format!("{} area(s)", s.areas.len()));
                if ui.button("Set from selection").on_hover_text("Replace this set's walls by the selected areas").clicked() {
                    take_selection(s, state);
                }
            });
            ui.end_row();
            ui.label("Loaded from").on_hover_text("The side the soil or fluid is on; the pressure points from there into the wall");
            ui.horizontal_wrapped(|ui| {
                for side in PressureSide::ALL {
                    let tip = match side {
                        PressureSide::Outside => "Away from the centre of the set's walls (soil around a basement)",
                        PressureSide::Inside => "Towards the centre of the set's walls (fluid in a tank)",
                        PressureSide::Positive3 => "The side local axis 3 points to (View › Local axes shows it)",
                        PressureSide::Negative3 => "The side opposite local axis 3",
                    };
                    ui.radio_value(&mut s.side, side, side.label()).on_hover_text(tip);
                }
            });
            ui.end_row();
            ui.label("Contents");
            ui.horizontal(|ui| {
                let mut soil = s.soil.is_some();
                let a = ui.radio_value(&mut soil, true, "Soil (with groundwater)");
                let b = ui.radio_value(&mut soil, false, "Fluid only (tank)");
                if a.changed() || b.changed() {
                    s.soil = soil.then(Soil::default);
                    if soil {
                        if let (Some(top), Some(so)) = (top_of(s, &state.model), s.soil.as_mut()) {
                            so.ground = top;
                        }
                    } else {
                        s.side = PressureSide::Inside;
                        s.water = s.water.or(top_of(s, &state.model));
                    }
                }
            });
            ui.end_row();
        });
        ui.add_space(4.0);
        match &mut s.soil {
            Some(soil) => {
                soil_ui(ui, soil, u);
                ui.add_space(4.0);
                egui::Grid::new("earth_water").num_columns(2).show(ui, |ui| {
                    ui.label("Water table").on_hover_text("Groundwater behind the walls: the soil below it weighs γ' and the water adds γw·(W − z) (EN 1997-1 9.6)");
                    ui.horizontal(|ui| {
                        let mut on = s.water.is_some();
                        if ui.checkbox(&mut on, "at Z =").changed() {
                            s.water = on.then_some(soil.ground - 1.0);
                        }
                        if let Some(w) = &mut s.water {
                            widgets::quantity(ui, w, Quantity::Length, u);
                        }
                    });
                    ui.end_row();
                    if s.water.is_some() {
                        ui.label("γw").on_hover_text("Unit weight of the water");
                        widgets::quantity(ui, &mut s.gamma_w, Quantity::UnitWeight, u);
                        ui.end_row();
                    }
                });
            }
            None => {
                egui::Grid::new("earth_fluid").num_columns(2).show(ui, |ui| {
                    ui.label("Fluid level").on_hover_text("Surface of the fluid (global Z): the pressure is γw·(level − z) below it, normal to the walls and the floor");
                    let mut level = s.water.unwrap_or(0.0);
                    if widgets::quantity(ui, &mut level, Quantity::Length, u).changed() || s.water.is_none() {
                        s.water = Some(level);
                    }
                    ui.end_row();
                    ui.label("γw").on_hover_text("Unit weight of the fluid (water 9.81 kN/m³)");
                    widgets::quantity(ui, &mut s.gamma_w, Quantity::UnitWeight, u);
                    ui.end_row();
                });
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Patterns").strong());
        let d = &mut self.draft;
        egui::Grid::new("earth_patterns").num_columns(3).show(ui, |ui| {
            for kind in PressureKind::ALL {
                let spec = &mut d.specs[kind.index()];
                ui.label(kind.label());
                ui.add_sized([100.0, 20.0], egui::TextEdit::singleline(&mut spec.name));
                egui::ComboBox::from_id_salt(("earth_cat", kind.index())).selected_text(spec.category.label()).width(150.0).show_ui(ui, |ui| {
                    for c in ActionCategory::all() {
                        ui.selectable_value(&mut spec.category, c, c.label());
                    }
                });
                ui.end_row();
            }
        });
        ui.checkbox(&mut d.surcharge_apart, "Surcharge in its own pattern (a variable action)")
            .on_hover_text("Otherwise K·q is added to the soil pressure pattern");
        ui.checkbox(&mut d.create_cases, "Create a linear static case per pattern");
        ui.label(
            RichText::new(
                "Soil and surcharge act as a profile in Z, water as a hydrostatic load, normal to each wall. The analysis interpolates between mesh nodes: \
                 a mesh line at the ground level and at the water table puts the kinks exactly. Wall friction and cohesion are not applied.",
            )
            .small()
            .weak(),
        );
    }

    fn preview_ui(&mut self, ui: &mut Ui, state: &State) {
        let u = &state.model.display_units;
        let Some((_, _, out)) = &self.preview else { return };
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return;
            }
        };
        let sig = keystone_loads::trace::fmt_sig;
        let q = |q: Quantity, v: f64| format!("{} {}", sig(u.to_display(q, v)), q.label(u));
        ui.label(RichText::new(format!("{} set(s), {} pattern(s)", out.sets.len(), out.patterns.len())).strong());
        egui::Grid::new("earth_summary").num_columns(7).striped(true).show(ui, |ui| {
            for h in ["Set", "Walls", "K", "Ground", "Water", "Resultant", "at height"] {
                ui.strong(h);
            }
            ui.end_row();
            for s in &out.sets {
                let r = s.resultant(None);
                ui.label(&s.name);
                ui.label(format!("{}", s.walls.len()));
                ui.label(s.k.map_or("-".into(), sig));
                ui.label(s.ground.map_or("-".into(), |g| q(Quantity::Length, g)));
                ui.label(s.water.map_or("-".into(), |w| q(Quantity::Length, w)));
                ui.label(q(Quantity::ForcePerLength, r.force)).on_hover_text("Per metre of wall, all kinds of pressure");
                ui.label(q(Quantity::Length, r.height())).on_hover_text("Above the bottom of the walls");
                ui.end_row();
            }
        });
        if !out.patterns.is_empty() {
            ui.add_space(2.0);
            let list: Vec<String> = out.patterns.iter().map(|p| format!("{} ({}, {} load(s))", p.name, p.kind.label().to_lowercase(), p.loads.len())).collect();
            ui.label(format!("Patterns: {}", list.join("; ")));
        }
        for n in &out.notes {
            ui.colored_label(ui.visuals().warn_fg_color, n);
        }
        ui.add_space(4.0);
        self.shown = self.shown.min(out.sets.len().saturating_sub(1));
        if out.sets.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Diagram").strong());
                for (k, s) in out.sets.iter().enumerate() {
                    ui.selectable_value(&mut self.shown, k, &s.name);
                }
            });
        }
        if let Some(s) = out.sets.get(self.shown) {
            diagram(ui, s, &|v| q(Quantity::Pressure, v), &|v| q(Quantity::Length, v), &|v| q(Quantity::ForcePerLength, v));
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Calculation trace").id_salt("earth_trace").show(ui, |ui| {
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

fn soil_ui(ui: &mut Ui, soil: &mut Soil, u: &UnitSystem) {
    egui::Grid::new("earth_soil").num_columns(2).show(ui, |ui| {
        ui.label("Ground level").on_hover_text("Level (global Z) of the ground surface at the walls");
        widgets::quantity(ui, &mut soil.ground, Quantity::Length, u);
        ui.end_row();
        ui.label("γ").on_hover_text("Unit weight of the soil above the water table");
        widgets::quantity(ui, &mut soil.gamma, Quantity::UnitWeight, u);
        ui.end_row();
        ui.label("γ'").on_hover_text("Effective (submerged) unit weight below the water table, γsat − γw");
        widgets::quantity(ui, &mut soil.gamma_sub, Quantity::UnitWeight, u);
        ui.end_row();
        ui.label("φ'").on_hover_text("Effective angle of shearing resistance of the soil (degrees)");
        ui.add(egui::DragValue::new(&mut soil.phi).speed(0.1).range(0.0..=60.0).max_decimals(2).suffix("°"));
        ui.end_row();
        ui.label("β").on_hover_text("Slope of the ground rising from the wall (degrees, 0 = level)");
        ui.add(egui::DragValue::new(&mut soil.beta).speed(0.1).range(0.0..=60.0).max_decimals(2).suffix("°"));
        ui.end_row();
        ui.label("Coefficient");
        ui.vertical(|ui| {
            let c = &mut soil.coefficient;
            ui.horizontal_wrapped(|ui| {
                let choices = [
                    (EarthCoefficient::AtRest { ocr: 1.0 }, "Walls that do not move (basement walls held by the floors): EN 1997-1 9.5.2"),
                    (EarthCoefficient::Rankine, "Walls that move enough for the active state; smooth wall, level ground"),
                    (EarthCoefficient::Coulomb { delta: (2.0 * soil.phi / 3.0 * 100.0).round() / 100.0 }, "Active state with wall friction δ and a sloping ground β"),
                    (EarthCoefficient::Given { k: 0.5 }, "A coefficient from a geotechnical report, or passive pressure"),
                ];
                for (choice, tip) in choices {
                    let on = std::mem::discriminant(c) == std::mem::discriminant(&choice);
                    if ui.selectable_label(on, choice.label()).on_hover_text(tip).clicked() && !on {
                        *c = choice;
                    }
                }
            });
            match c {
                EarthCoefficient::AtRest { ocr } => {
                    ui.horizontal(|ui| {
                        ui.label("OCR").on_hover_text("Overconsolidation ratio: K0 = (1 − sin φ')·√OCR (EN 1997-1 Eq. 9.1); 1 for normally consolidated or placed fill");
                        ui.add(egui::DragValue::new(ocr).speed(0.05).range(1.0..=20.0).max_decimals(2));
                    });
                }
                EarthCoefficient::Coulomb { delta } => {
                    ui.horizontal(|ui| {
                        ui.label("δ").on_hover_text("Angle of wall friction (degrees, at most φ'); the pressure normal to the wall is Ka·cos δ");
                        ui.add(egui::DragValue::new(delta).speed(0.1).range(0.0..=60.0).max_decimals(2).suffix("°"));
                        if ui.button("2/3·φ'").on_hover_text("A common value for concrete against soil").clicked() {
                            *delta = (2.0 * soil.phi / 3.0 * 100.0).round() / 100.0;
                        }
                    });
                }
                EarthCoefficient::Given { k } => {
                    ui.horizontal(|ui| {
                        ui.label("K").on_hover_text("Applied normal to the wall as given");
                        ui.add(egui::DragValue::new(k).speed(0.01).range(0.0..=20.0).max_decimals(4));
                    });
                }
                EarthCoefficient::Rankine => {}
            }
        });
        ui.end_row();
        ui.label("Surcharge q").on_hover_text("Uniform load on the ground surface: K·q at every depth below the ground");
        widgets::quantity(ui, &mut soil.surcharge, Quantity::Pressure, u);
        ui.end_row();
    });
}

fn next_set_name(sets: &[WallSet]) -> String {
    (1..).map(|n| format!("W{n}")).find(|n| !sets.iter().any(|s| &s.name == n)).unwrap()
}

/// Puts the selected areas in the set.
fn take_selection(s: &mut WallSet, state: &State) {
    s.areas = state.selection.areas.iter().copied().collect();
}

/// The highest Z of the set's walls.
fn top_of(s: &WallSet, m: &Model) -> Option<f64> {
    s.areas
        .iter()
        .filter_map(|&a| m.areas.get(a))
        .flat_map(|a| a.joints.iter().filter_map(|&j| m.joints.get(j).map(|j| j.position[2])))
        .fold(None, |t: Option<f64>, z| Some(t.map_or(z, |t| t.max(z))))
}

/// The walls' height with the pressures stacked beside it (soil, surcharge,
/// water), the ground and water levels and the resultant.
fn diagram(ui: &mut Ui, s: &SetResult, pressure: &dyn Fn(f64) -> String, length: &dyn Fn(f64) -> String, line_load: &dyn Fn(f64) -> String) {
    use egui::{Align2, FontId, Shape as EShape, Stroke, pos2, vec2};
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width().clamp(380.0, 640.0), 260.0), egui::Sense::hover());
    let rect = resp.rect.shrink2(vec2(16.0, 16.0));
    let visuals = ui.visuals();
    let text = visuals.text_color();
    let weak = visuals.weak_text_color();
    let [lo, hi] = s.z;
    let height = (hi - lo).max(1e-9);
    // Evaluation heights from the top down, with both sides of a step.
    let mut zs: Vec<f64> = vec![hi, lo];
    for (_, p) in &s.profiles {
        zs.extend(p.iter().map(|q| q[0]).filter(|&z| z > lo && z < hi));
    }
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup();
    let rows: Vec<(f64, Vec<f64>)> = zs
        .iter()
        .flat_map(|&z| {
            let above: Vec<f64> = s.profiles.iter().map(|(_, p)| if z < hi { keystone_core::z_profile_value_above(p, z) } else { keystone_core::z_profile_value(p, z) }).collect();
            let below: Vec<f64> = s.profiles.iter().map(|(_, p)| keystone_core::z_profile_value(p, z)).collect();
            if above == below { vec![(z, below)] } else { vec![(z, above), (z, below)] }
        })
        .collect();
    let peak = rows.iter().map(|(_, v)| v.iter().map(|x| x.max(0.0)).sum::<f64>()).fold(0.0, f64::max);
    let wall_x = rect.left() + 70.0;
    let scale_z = rect.height() as f64 / height;
    let width = (rect.right() - wall_x - 90.0).max(60.0) as f64;
    let scale_p = if peak > 0.0 { width / peak } else { 0.0 };
    let y = |z: f64| (rect.bottom() as f64 - (z - lo) * scale_z) as f32;
    let x = |p: f64| wall_x + 6.0 + (p * scale_p) as f32;
    // The wall.
    painter.rect_filled(egui::Rect::from_min_max(pos2(wall_x - 6.0, y(hi)), pos2(wall_x, y(lo))), 0.0, weak.gamma_multiply(0.5));
    painter.line_segment([pos2(wall_x - 30.0, y(lo)), pos2(rect.right(), y(lo))], Stroke::new(1.0, weak));
    painter.text(pos2(rect.left(), y(hi)), Align2::LEFT_TOP, format!("Z {}", length(hi)), FontId::proportional(11.0), weak);
    painter.text(pos2(rect.left(), y(lo)), Align2::LEFT_BOTTOM, format!("Z {}", length(lo)), FontId::proportional(11.0), weak);
    if peak <= 0.0 {
        painter.text(rect.center(), Align2::CENTER_CENTER, "no pressure on these walls", FontId::proportional(12.0), text);
        return;
    }
    // Bands, stacked in the order of the profiles.
    for (k, (kind, _)) in s.profiles.iter().enumerate() {
        let color = kind_color(*kind);
        for w in rows.windows(2) {
            let ((za, va), (zb, vb)) = (&w[0], &w[1]);
            if za <= zb {
                continue;
            }
            let left = |v: &Vec<f64>| v[..k].iter().sum::<f64>();
            let (la, lb) = (left(va), left(vb));
            let (ra, rb) = (la + va[k], lb + vb[k]);
            if va[k] == 0.0 && vb[k] == 0.0 {
                continue;
            }
            let quad = vec![pos2(x(la), y(*za)), pos2(x(ra), y(*za)), pos2(x(rb), y(*zb)), pos2(x(lb), y(*zb))];
            painter.add(EShape::convex_polygon(quad, color.gamma_multiply(0.35), Stroke::NONE));
            painter.line_segment([pos2(x(ra), y(*za)), pos2(x(rb), y(*zb))], Stroke::new(1.5, color));
        }
    }
    // Levels.
    if let Some(g) = s.ground.filter(|&g| g >= lo && g <= hi + 1e-9 * height.max(1.0)) {
        let c = kind_color(PressureKind::Earth);
        painter.line_segment([pos2(wall_x - 40.0, y(g)), pos2(wall_x - 8.0, y(g))], Stroke::new(1.5, c));
        painter.text(pos2(wall_x - 40.0, y(g) - 2.0), Align2::LEFT_BOTTOM, "ground", FontId::proportional(10.0), c);
    }
    if let Some(wl) = s.water.filter(|&w| w >= lo && w <= hi) {
        let c = kind_color(PressureKind::Groundwater);
        painter.line_segment([pos2(wall_x - 40.0, y(wl)), pos2(wall_x - 8.0, y(wl))], Stroke::new(1.5, c));
        painter.text(pos2(wall_x - 40.0, y(wl) + 2.0), Align2::LEFT_TOP, "water", FontId::proportional(10.0), c);
    }
    // Values at the breakpoints (totals).
    let mut last_y = f32::NEG_INFINITY;
    for (z, v) in rows.iter().rev() {
        let total: f64 = v.iter().sum();
        let py = y(*z);
        if total.abs() > 0.0 && (py - last_y).abs() > 12.0 {
            painter.text(pos2(x(total) + 4.0, py), Align2::LEFT_CENTER, pressure(total), FontId::proportional(11.0), text);
            last_y = py;
        }
    }
    // The resultant.
    let r = s.resultant(None);
    if r.force > 0.0 {
        let ry = y(lo + r.height());
        let tip = pos2(wall_x + 1.0, ry);
        let tail = pos2(wall_x + 46.0, ry);
        let stroke = Stroke::new(2.0, text);
        painter.line_segment([tail, tip], stroke);
        painter.line_segment([tip, tip + vec2(7.0, -4.0)], stroke);
        painter.line_segment([tip, tip + vec2(7.0, 4.0)], stroke);
        painter.text(tail + vec2(2.0, -3.0), Align2::LEFT_BOTTOM, format!("R = {} at {}", line_load(r.force), length(r.height())), FontId::proportional(11.0), text);
    }
    // Legend.
    let mut lx = rect.right() - 4.0;
    for (kind, _) in s.profiles.iter().rev() {
        let g = painter.text(pos2(lx, rect.top()), Align2::RIGHT_TOP, kind.label(), FontId::proportional(11.0), kind_color(*kind));
        lx = g.left() - 12.0;
    }
}
