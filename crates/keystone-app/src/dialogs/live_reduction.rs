//! Design › Live load reduction…: the reduction of the live load design
//! forces per member (ASCE 7-22 4.7 and 4.8, EN 1991-1-1 6.3.1.2), with
//! the tributary areas, floors and factors the model gives, and values given
//! for selected members. Saved with the design settings; the analysis is
//! not changed and the design must be started again to use it.

use super::*;
use keystone_loads::live_reduction::{self, ColumnForces, EnColumnRule, LiveReduction, MemberInput, MemberRole, ReductionCode, Reductions};

#[derive(Default)]
pub struct LiveReductionDialog {
    pub open: bool,
    /// The working copy (`None` = reduction off) and what was last applied.
    draft: Option<LiveReduction>,
    original: Option<LiveReduction>,
    /// Values typed for the selected members.
    input: MemberInput,
    preview: Option<(Option<LiveReduction>, u64, Reductions)>,
    unsaved: widgets::Unsaved<()>,
}

/// Reduction code of a new definition from the project standards.
fn default_code(state: &State) -> ReductionCode {
    match state.model.standards.as_ref().map(|s| s.region) {
        Some(keystone_core::model::standards::Region::Eurocode) => ReductionCode::En1991_1_1,
        Some(_) => ReductionCode::Asce7_22,
        None => match state.design.settings.concrete_code {
            keystone_design::ConcreteCode::En1992_1_1 => ReductionCode::En1991_1_1,
            keystone_design::ConcreteCode::Aci318_19 => ReductionCode::Asce7_22,
        },
    }
}

fn optional(ui: &mut Ui, v: &mut Option<f64>, q: Option<Quantity>, units: &UnitSystem, default: f64) {
    let mut on = v.is_some();
    if ui.checkbox(&mut on, "").changed() {
        *v = on.then_some(default);
    }
    if let Some(x) = v {
        match q {
            Some(q) => {
                widgets::quantity(ui, x, q, units);
            }
            None => {
                ui.add(egui::DragValue::new(x).speed(0.01).range(0.0..=1000.0).max_decimals(3));
            }
        }
    } else {
        ui.weak("from the model");
    }
}

impl LiveReductionDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.draft = state.design.settings.live_reduction.clone();
        self.original = self.draft.clone();
        self.input = MemberInput::default();
        self.preview = None;
        self.unsaved.clear();
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let units = state.units();
        let dirty = self.draft != self.original;
        crate::util::dialog(ctx, "Live load reduction").open(&mut open).default_width(760.0).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Live load reduction") {
                Some((widgets::Answer::Apply, _)) => (apply, close) = (true, true),
                Some((widgets::Answer::Discard, _)) => close = true,
                _ => {}
            }
            self.body(ui, state, &units);
            match widgets::edit_footer(ui, dirty, None) {
                Some(widgets::Footer::Ok) => (apply, close) = (true, true),
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => close = true,
                None => {}
            }
        });
        if apply && self.draft != state.design.settings.live_reduction {
            state.design.settings.live_reduction = self.draft.clone();
            state.dirty = true;
            state.status = match &self.draft {
                Some(d) => format!("Live load reduction by {} saved: start the design again to use it", d.code.label()),
                None => "Live load reduction off: start the design again".into(),
            };
        }
        if apply {
            self.original = self.draft.clone();
        }
        if !open && !close && !apply && self.unsaved.request(widgets::Pending::Close, dirty).is_some() {
            close = true;
        }
        if close {
            self.open = false;
            self.unsaved.clear();
        }
    }

    fn body(&mut self, ui: &mut Ui, state: &State, units: &UnitSystem) {
        let mut on = self.draft.is_some();
        if ui
            .checkbox(&mut on, "Reduce the live load forces in design")
            .on_hover_text("The design forces of each member's live load cases are multiplied by its factor; the analysis results are not changed")
            .changed()
        {
            self.draft = on.then(|| LiveReduction::for_code(default_code(state)));
        }
        let Some(d) = self.draft.as_mut() else {
            ui.label(RichText::new("Off: members are designed for the full live load.").weak());
            return;
        };
        egui::Grid::new("llr_options").num_columns(2).show(ui, |ui| {
            ui.label("Code");
            ui.horizontal(|ui| {
                for c in ReductionCode::ALL {
                    ui.selectable_value(&mut d.code, c, c.label());
                }
            });
            ui.end_row();
            ui.label("Members");
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.columns, "Columns");
                ui.checkbox(&mut d.beams, "Beams");
            });
            ui.end_row();
            ui.label("Column forces").on_hover_text("Which forces of a column's live load cases are reduced");
            egui::ComboBox::from_id_salt("llr_column_forces").selected_text(d.column_forces.label()).show_ui(ui, |ui| {
                for f in ColumnForces::ALL {
                    ui.selectable_value(&mut d.column_forces, f, f.label());
                }
            });
            ui.end_row();
            match d.code {
                ReductionCode::En1991_1_1 => {
                    ui.label("Columns by").on_hover_text("6.3.1.2(11) αn by the storeys above, or 6.3.1.2(10) αA by the loaded area where the National Annex allows it; never both");
                    egui::ComboBox::from_id_salt("llr_en_columns").selected_text(d.en_columns.label()).show_ui(ui, |ui| {
                        for r in EnColumnRule::ALL {
                            ui.selectable_value(&mut d.en_columns, r, r.label());
                        }
                    });
                    ui.end_row();
                }
                ReductionCode::Asce7_22 => {
                    ui.label("Roofs");
                    ui.checkbox(&mut d.roof, "Reduce roof live loads (4.8.2)");
                    ui.end_row();
                }
            }
        });
        ui.label(
            RichText::new(match d.code {
                ReductionCode::Asce7_22 => {
                    "L = L0·(0.25 + 4.57/√(KLL·AT)) for KLL·AT ≥ 37.16 m², at least 0.50 L0 (one floor) or 0.40 L0 (two or more); loads above 4.79 kN/m² and garages \
                     (categories F, G) at most 20 % and only on members supporting two or more floors; assembly uses (category C) not reduced. Roofs: Lr = L0·R1·R2 ≥ 0.58 kN/m²."
                }
                ReductionCode::En1991_1_1 => {
                    "αA = 5/7·ψ0 + A0/A ≤ 1.0 (A0 = 10 m², ≥ 0.6 for categories C, D) for beams; αn = (2 + (n − 2)·ψ0)/n for columns over n > 2 storeys; categories A–D only; \
                     ψ0 from the combination settings (EN 1990 Table A1.1)."
                }
            })
            .small()
            .weak(),
        );
        ui.separator();
        // Patterns.
        let model = &state.model;
        ui.label(RichText::new("Live load patterns").strong());
        let probe = LiveReduction { excluded: Vec::new(), ..d.clone() };
        let mut any = false;
        ui.horizontal_wrapped(|ui| {
            for (p, pat) in model.patterns.iter() {
                let Some(u) = probe.pattern_use(model, p) else { continue };
                if model.pattern_owner(p).is_some() {
                    continue;
                }
                any = true;
                let mut reduce = !d.excluded.contains(&p);
                if ui.checkbox(&mut reduce, format!("{} ({})", pat.name, u.label())).on_hover_text("Untick for loads that must not be reduced (assembly, storage, garages …)").changed() {
                    if reduce {
                        d.excluded.retain(|&x| x != p);
                    } else {
                        d.excluded.push(p);
                    }
                }
            }
        });
        if !any {
            ui.label(RichText::new("No reducible live load pattern (type Live, category Live or Imposed A–D).").weak());
        }
        ui.separator();
        // Values for the selected members.
        let selected: Vec<FrameId> = state.selection.frames.iter().copied().filter(|&f| live_reduction::role(model, f).is_some()).collect();
        ui.label(RichText::new(format!("Values given for the selected members ({})", selected.len())).strong());
        egui::Grid::new("llr_given").num_columns(4).show(ui, |ui| {
            ui.label("Tributary area");
            optional(ui, &mut self.input.area, Some(Quantity::Area), units, 20.0);
            ui.label("Floors");
            let mut f = self.input.floors.map(|v| v as f64);
            optional(ui, &mut f, None, units, 1.0);
            self.input.floors = f.map(|v| v.round().max(1.0) as u32);
            ui.end_row();
            if d.code == ReductionCode::Asce7_22 {
                ui.label("KLL");
                optional(ui, &mut self.input.kll, None, units, 4.0);
            }
            ui.label("Factor");
            optional(ui, &mut self.input.factor, None, units, 1.0);
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(!selected.is_empty() && !self.input.is_empty(), egui::Button::new("Set for selected")).clicked() {
                for &f in &selected {
                    d.members.insert(f, self.input);
                }
            }
            if ui.add_enabled(selected.iter().any(|f| d.members.contains_key(f)), egui::Button::new("Clear for selected")).clicked() {
                for f in &selected {
                    d.members.remove(f);
                }
            }
            ui.weak(format!("{} member(s) with given values", d.members.len()));
        });
        ui.separator();
        // The members.
        let fresh = self.preview.as_ref().is_some_and(|p| p.0.as_ref() == Some(&*d) && p.1 == state.model_rev);
        if !fresh {
            self.preview = Some((Some(d.clone()), state.model_rev, live_reduction::compute(model, d)));
        }
        let Some((_, _, r)) = &self.preview else { return };
        members_table(ui, model, r, d.code, units);
    }
}

/// The members' tributary data and factors.
fn members_table(ui: &mut Ui, model: &Model, r: &Reductions, code: ReductionCode, units: &UnitSystem) {
    let reduced = r.members.values().filter(|m| m.smallest() < 1.0).count();
    ui.label(RichText::new(format!("Members: {} with a tributary area, {reduced} reduced; {} live load case(s) reduced", r.members.len(), r.cases.len())).strong());
    for n in &r.notes {
        ui.label(RichText::new(n).small().color(ui.visuals().warn_fg_color));
    }
    let area = Quantity::Area.label(units);
    let pressure = Quantity::Pressure.label(units);
    let third = match code {
        ReductionCode::Asce7_22 => "KLL",
        ReductionCode::En1991_1_1 => "ψ0",
    };
    egui::ScrollArea::vertical().id_salt("llr_members").max_height(260.0).show(ui, |ui| {
        egui::Grid::new("llr_members_grid").num_columns(8).striped(true).show(ui, |ui| {
            for h in ["Member", "Type", third, &format!("Area ({area})"), "Floors", &format!("L0 ({pressure})"), "Factor", "Roof"] {
                ui.strong(h);
            }
            ui.end_row();
            for (f, m) in &r.members {
                let name = model.frames.get(*f).map_or("?", |x| x.name.as_str());
                ui.label(if m.given { format!("{name} *") } else { name.to_string() });
                ui.label(match m.role {
                    MemberRole::Column => "Column",
                    MemberRole::Beam => "Beam",
                });
                ui.label(match code {
                    ReductionCode::Asce7_22 => m.kll.map(|k| format!("{k}")).unwrap_or_default(),
                    ReductionCode::En1991_1_1 => m.psi0.map(|p| format!("{p:.2}")).unwrap_or_default(),
                });
                ui.label(fmt_num(units.to_display(Quantity::Area, m.area)));
                ui.label(m.floors.to_string());
                ui.label(fmt_num(units.to_display(Quantity::Pressure, m.l0)));
                ui.label(format!("{:.3}", m.floor));
                ui.label(m.roof.map(|x| format!("{x:.3}")).unwrap_or_default());
                ui.end_row();
            }
        });
    });
    ui.label(RichText::new("* values given for the member. The check sheet of a member shows its calculation.").small().weak());
}
