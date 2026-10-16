//! Options › Units and decimals…: the display unit and the decimal places
//! of each group of values (after RFEM's "Units and Decimal Places"; SAP2000
//! keeps a similar per-item table in its display units form). Storage stays
//! SI; only the display changes.

use super::*;
use keystone_core::UnitTemplate;
use keystone_core::units::{ForceUnit, LengthUnit, RotationUnit, TemperatureUnit, UnitCategory};

/// "sections mm · properties cm^4 · displacements mm · rotations mrad · stresses MPa".
pub(crate) fn units_detail(u: &UnitSystem) -> String {
    format!(
        "sections {} · properties {} · displacements {} · rotations {} · stresses {}",
        u.label(Quantity::SectionDimension),
        u.label(Quantity::Inertia),
        u.label(Quantity::Displacement),
        u.label(Quantity::Rotation),
        u.label(Quantity::Stress),
    )
}

/// An SI value shown as an example in each row.
fn sample(c: UnitCategory) -> (Quantity, f64) {
    match c {
        UnitCategory::Length => (Quantity::Length, 3.5),
        UnitCategory::SectionDimension => (Quantity::SectionDimension, 0.0135),
        UnitCategory::SectionProperty => (Quantity::Inertia, 8.356e-5),
        UnitCategory::Displacement => (Quantity::Displacement, 0.012_345),
        UnitCategory::Rotation => (Quantity::Rotation, 0.001_234),
        UnitCategory::Force => (Quantity::Force, 12_345.6),
        UnitCategory::Moment => (Quantity::Moment, 23_456.7),
        UnitCategory::ForcePerLength => (Quantity::ForcePerLength, 12_500.0),
        UnitCategory::Stress => (Quantity::Stress, 355.0e6),
        UnitCategory::Pressure => (Quantity::Pressure, 5_000.0),
        UnitCategory::Ratio => (Quantity::Dimensionless, 0.876_6),
    }
}

/// Unit text of a category ("cm², cm³, cm^4, cm^6" for section properties).
fn unit_text(u: &UnitSystem, c: UnitCategory) -> String {
    match c {
        UnitCategory::SectionProperty => {
            [Quantity::SectionArea, Quantity::SectionModulus, Quantity::Inertia, Quantity::WarpingConstant].map(|q| u.label(q)).join(", ")
        }
        UnitCategory::Ratio => "–".into(),
        c => u.label(sample(c).0),
    }
}

/// A length unit choice with "Default (…)" for `None`.
fn length_choice(ui: &mut Ui, id: &str, value: &mut Option<LengthUnit>, default: LengthUnit) {
    let text = |v: &Option<LengthUnit>| v.map_or_else(|| format!("Default ({})", default.label()), |l| l.label().to_string());
    egui::ComboBox::from_id_salt(id).selected_text(text(value)).width(110.0).show_ui(ui, |ui| {
        ui.selectable_value(value, None, text(&None));
        for l in LengthUnit::ALL {
            ui.selectable_value(value, Some(l), l.label());
        }
    });
}

#[derive(Default)]
pub struct UnitsDialog {
    pub open: bool,
    draft: Option<UnitSystem>,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
}

impl UnitsDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.draft = Some(state.units());
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let Some(u) = self.draft.as_mut() else {
            self.open = false;
            return;
        };
        let mut open = true;
        let (mut apply, mut close) = (false, false);
        let current = state.units();
        crate::util::dialog(ctx, "Units and decimals").open(&mut open).default_width(620.0).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Units and decimals") {
                Some((widgets::Answer::Apply, _)) => (apply, close) = (true, true),
                Some((widgets::Answer::Discard, _)) => close = true,
                _ => {}
            }
            widgets::window_body(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Templates");
                    for t in UnitTemplate::ALL {
                        if ui.button(match t {
                            UnitTemplate::Metric => "Metric (kN, m, mm, MPa)",
                            UnitTemplate::UsCustomary => "US customary (kip, ft, in, ksi)",
                        }).on_hover_text(t.label()).clicked() {
                            *u = t.units();
                        }
                    }
                    if let Some(s) = &state.model.standards {
                        if ui.button("Project standards").on_hover_text("The units of the project standards (Define › Project standards…)").clicked() {
                            *u = s.units.units();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Base units");
                    egui::ComboBox::from_id_salt("units_force").selected_text(u.force.label()).width(70.0).show_ui(ui, |ui| {
                        for f in ForceUnit::ALL {
                            ui.selectable_value(&mut u.force, f, f.label());
                        }
                    });
                    egui::ComboBox::from_id_salt("units_length").selected_text(u.length.label()).width(70.0).show_ui(ui, |ui| {
                        for l in LengthUnit::ALL {
                            ui.selectable_value(&mut u.length, l, l.label());
                        }
                    });
                    egui::ComboBox::from_id_salt("units_temperature").selected_text(u.temperature.label()).width(50.0).show_ui(ui, |ui| {
                        for t in [TemperatureUnit::C, TemperatureUnit::F] {
                            ui.selectable_value(&mut u.temperature, t, t.label());
                        }
                    });
                });
                ui.separator();
                egui::Grid::new("units_table").num_columns(5).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                    for h in ["Values", "Unit", "", "Decimals", "Example"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for c in UnitCategory::ALL {
                        ui.label(c.label());
                        match c {
                            UnitCategory::SectionDimension => {
                                let d = u.base().section_unit();
                                length_choice(ui, "units_section", &mut u.section, d);
                            }
                            UnitCategory::SectionProperty => {
                                let d = u.base().section_property_unit();
                                length_choice(ui, "units_property", &mut u.section_property, d);
                            }
                            UnitCategory::Displacement => {
                                let d = u.base().displacement_unit();
                                length_choice(ui, "units_displacement", &mut u.displacement, d);
                            }
                            UnitCategory::Rotation => {
                                let d = u.base().rotation_unit();
                                let text = |v: &Option<RotationUnit>| v.map_or_else(|| format!("Default ({})", d.label()), |r| r.label().to_string());
                                egui::ComboBox::from_id_salt("units_rotation").selected_text(text(&u.rotation)).width(110.0).show_ui(ui, |ui| {
                                    ui.selectable_value(&mut u.rotation, None, text(&None));
                                    for r in RotationUnit::ALL {
                                        ui.selectable_value(&mut u.rotation, Some(r), r.label());
                                    }
                                });
                            }
                            _ => {
                                ui.label(RichText::new("from the base units").weak());
                            }
                        }
                        ui.label(unit_text(u, c));
                        ui.horizontal(|ui| {
                            let mut d = u.decimals_of(c);
                            if ui.add(egui::DragValue::new(&mut d).range(0..=keystone_core::units::MAX_DECIMALS)).changed() {
                                u.decimals.set(c, Some(d));
                            }
                            if u.decimals.get(c).is_some() && ui.small_button("Default").on_hover_text("The default number for the unit").clicked() {
                                u.decimals.set(c, None);
                            }
                        });
                        let (q, v) = sample(c);
                        ui.monospace(u.format_with_unit(q, v));
                        ui.end_row();
                    }
                });
                ui.label(RichText::new("Values are stored in SI units; the display units are saved with the model. CSV export keeps full precision.").small().weak());
            });
            match widgets::edit_footer(ui, *u != current, None) {
                Some(widgets::Footer::Ok) => (apply, close) = (true, true),
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => close = true,
                None => {}
            }
        });
        if apply && *u != current {
            state.set_units(*u);
        }
        // The title-bar close asks first when there are unapplied edits.
        if !open && !close && !apply && self.unsaved.request(widgets::Pending::Close, *u != current).is_some() {
            close = true;
        }
        if close {
            self.open = false;
            self.draft = None;
            self.unsaved.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_name_the_units_of_each_group() {
        assert_eq!(
            units_detail(&UnitSystem::KN_M_C),
            "sections mm · properties cm^4 · displacements mm · rotations mrad · stresses MPa"
        );
        assert_eq!(units_detail(&UnitSystem::KIP_FT_F), "sections in · properties in^4 · displacements in · rotations rad · stresses ksi");
        assert_eq!(unit_text(&UnitSystem::KN_M_C, UnitCategory::SectionProperty), "cm², cm³, cm^4, cm^6");
        for c in UnitCategory::ALL {
            let (q, v) = sample(c);
            assert_eq!(q.category(), Some(c));
            assert!(!UnitSystem::KN_M_C.format(q, v).contains('e'));
        }
    }
}
