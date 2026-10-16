//! Status bar: message | active window | cursor coordinates | units.

use crate::app::KeystoneApp;
use eframe::egui::{self, Align, Layout, RichText, Ui};
use keystone_core::{Quantity, UnitSystem};

/// Cursor coordinates in display units, e.g. "X 3.5  Y 0  Z 7 m".
pub fn cursor_text(p: Option<[f64; 3]>, units: &UnitSystem) -> String {
    match p {
        Some(p) => {
            // Millimetre resolution in metres (scaled for other length units).
            let f = |v: f64| {
                let d = units.to_display(Quantity::Length, v);
                let step = units.to_display(Quantity::Length, 1e-3);
                let decimals = (-step.log10()).ceil().clamp(0.0, 6.0) as usize;
                let text = format!("{d:.decimals$}");
                let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text };
                if text == "-0" { "0".into() } else { text }
            };
            format!("X {}  Y {}  Z {} {}", f(p[0]), f(p[1]), f(p[2]), units.length.label())
        }
        None => "X -  Y -  Z -".into(),
    }
}

pub fn show(ui: &mut Ui, app: &mut KeystoneApp) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut units = app.state.units();
            egui::ComboBox::from_label("Units").selected_text(units.to_string()).show_ui(ui, |ui| {
                for u in UnitSystem::PRESETS {
                    ui.selectable_value(&mut units, u, u.to_string());
                }
            });
            app.state.set_units(units);
            if let Some(st) = &app.state.model.standards {
                ui.separator();
                let short = match (st.region, st.national_annex()) {
                    (_, Some(a)) if a.id == "recommended" => "EN (CEN)".to_string(),
                    (_, Some(a)) => format!("EN ({})", a.id.to_uppercase()),
                    (keystone_core::Region::Us, _) => "US".into(),
                    (keystone_core::Region::Saudi, _) => "SBC (framework)".into(),
                    (keystone_core::Region::Egypt, _) => "ECP (framework)".into(),
                    (keystone_core::Region::Eurocode, None) => "EN".into(),
                };
                ui.label(RichText::new(short).weak()).on_hover_text(format!("Project standards: {}\nDefine › Project standards…", st.summary()));
            }
            ui.separator();
            crate::drawing::ui::command_bar(ui, &mut app.state);
            ui.label(RichText::new("Global").weak()).on_hover_text("Coordinate system of the cursor position");
            let cursor = cursor_text(app.state.cursor, &app.state.units());
            ui.add_sized([250.0, ui.available_height()], egui::Label::new(RichText::new(cursor).monospace()).truncate())
                .on_hover_text("Pointer position: in plan and elevation the point on the view plane, in 3D the snap point or the point on the work plane");
            ui.separator();
            if !app.state.model.storeys.is_empty() {
                use keystone_core::edit::FloorScope;
                let mut scope = app.state.floor_scope;
                egui::ComboBox::from_id_salt("floor_scope").selected_text(scope.label()).show_ui(ui, |ui| {
                    for s in FloorScope::ALL {
                        ui.selectable_value(&mut scope, s, s.label());
                    }
                })
                .response
                .on_hover_text("Where drawing adds objects: on this floor only, also on the similar floors (Define › Storeys: Similar to) or on all floors");
                app.state.floor_scope = scope;
                ui.label("Draw on");
                ui.separator();
            }
            ui.label(app.windows.describe_active(&app.state));
            ui.separator();
            design_progress(ui, app);
            if app.state.results.is_some() {
                ui.label(RichText::new("Analysed").color(egui::Color32::from_rgb(70, 180, 100)));
                ui.separator();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(app.state.status.as_str()).truncate());
            });
        });
    });
}

/// Progress of a running design with its Cancel button (right to left:
/// the button, then the bar).
fn design_progress(ui: &mut Ui, app: &mut KeystoneApp) {
    let Some(p) = app.state.session.design_progress() else {
        if let Some(kind) = app.state.session.design.busy_with() {
            if ui.small_button("Cancel").on_hover_text(format!("Do not start the {} design after the analysis", kind.noun())).clicked() {
                app.state.session.cancel_design();
                app.state.status = format!("{} cancelled", kind.title());
            }
            ui.label(format!("{}: waiting for the analysis", kind.title()));
            ui.separator();
        }
        return;
    };
    let cancel = ui.add_enabled(!p.cancelling, egui::Button::new("Cancel").small());
    if cancel.on_hover_text("Stop the design; the previous design results are kept").clicked() {
        app.state.session.cancel_design();
    }
    let text = if p.cancelling { "Cancelling…".to_string() } else { format!("{} / {} members", p.done, p.total) };
    ui.add(egui::ProgressBar::new(p.fraction()).text(text).desired_width(170.0))
        .on_hover_text(p.describe());
    ui.label(p.kind.title());
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_text_in_display_units() {
        let u = UnitSystem::KN_M_C;
        assert_eq!(cursor_text(Some([3.5, 0.0, 7.0]), &u), "X 3.5  Y 0  Z 7 m");
        assert_eq!(cursor_text(None, &u), "X -  Y -  Z -");
        assert_eq!(cursor_text(Some([7.344161, 3.0134, -0.0001]), &u), "X 7.344  Y 3.013  Z 0 m");
    }
}
