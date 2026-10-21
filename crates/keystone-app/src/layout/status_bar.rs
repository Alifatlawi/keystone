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

/// Cursor coordinates in grid system `def` (global when `None`): "X 1  Y 2
/// Z 0 m" in Cartesian systems, "R 5  T 30°  Z 0 m" in cylindrical ones.
pub fn cursor_text_in(p: Option<[f64; 3]>, units: &UnitSystem, def: Option<&keystone_core::GridDef>) -> String {
    let Some(def) = def else { return cursor_text(p, units) };
    let Some(p) = p else { return cursor_text(None, units) };
    let g = def.to_grid(p);
    match def.kind {
        keystone_core::GridKind::Cartesian => cursor_text(Some(g), units),
        keystone_core::GridKind::Cylindrical => {
            let xyz = cursor_text(Some([g[0], 0.0, g[2]]), units);
            let mut parts = xyz.split("  ");
            let (r, z) = (parts.next().unwrap_or_default().replacen('X', "R", 1), parts.nth(1).unwrap_or_default().to_string());
            format!("{r}  T {:.2}°  {z}", g[1])
        }
    }
}

pub fn show(ui: &mut Ui, app: &mut KeystoneApp) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut units = app.state.units();
            // Right to left: the box, then its label in front of it.
            let r = egui::ComboBox::from_id_salt("status_units").selected_text(units.to_string()).show_ui(ui, |ui| {
                for u in UnitSystem::PRESETS {
                    ui.selectable_value(&mut units, u, u.to_string());
                }
            });
            r.response.on_hover_text("Units of the values on screen (Options › Units and decimals… sets each quantity)");
            ui.label(RichText::new("Units").weak());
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
            // Out-of-date badge: the model changed after the last analysis or design.
            let notes = app.state.session.out_of_date_notes();
            if !notes.is_empty() {
                ui.separator();
                let what = if matches!(app.state.session.results_state(), keystone_session::freshness::ResultsState::OutOfDate { .. }) {
                    "Results out of date"
                } else {
                    "Design out of date"
                };
                ui.label(RichText::new(what).color(ui.visuals().warn_fg_color)).on_hover_text(notes.join("\n"));
            }
            ui.separator();
            crate::drawing::ui::command_bar(ui, &mut app.state);
            let names = app.state.model.grid.csys_names();
            if app.state.aids.csys >= names.len() {
                app.state.aids.csys = 0;
            }
            let csys = app.state.aids.csys;
            if names.len() > 1 {
                let mut k = csys;
                egui::ComboBox::from_id_salt("coordinate_system").selected_text(&names[k]).width(90.0).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut k, i, n);
                    }
                })
                .response
                .on_hover_text("Coordinate system of the cursor position and of typed points (the grid systems of Define › Grid systems… and the systems of Define › Coordinate systems…)");
                app.state.aids.csys = k;
            } else {
                ui.label(RichText::new("Global").weak()).on_hover_text("Coordinate system of the cursor position (add grid systems in Define › Grid systems… or coordinate systems in Define › Coordinate systems…)");
            }
            let def = (csys > 0).then(|| app.state.model.grid.csys(csys)).flatten();
            let cursor = cursor_text_in(app.state.cursor, &app.state.units(), def.as_ref());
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
                .on_hover_text(
                    "Where drawing, selecting and assigning act: on this floor only, also on the similar floors (Define › Storeys: Similar to) or on all floors. \
                     A selected or assigned object brings the objects of the same kind at the same plan position on those floors along.",
                );
                app.state.floor_scope = scope;
                ui.label("Floors");
                ui.separator();
            }
            if let Some(g) = app.state.session.current_group() {
                let name = app.state.model.groups.name_of(g);
                let locked = app.state.model.groups[g].locked;
                let text = if locked { format!("Group {name} (locked)") } else { format!("Group {name}") };
                let r = ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text(
                    "The current group: new joints, frames, areas and floor load areas join it. Click to stop (Define › Groups… or the navigator chooses it).",
                );
                if r.clicked() {
                    crate::dialogs::groups::set_current(&mut app.state, None);
                }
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
        let mut ring = keystone_core::GridDef::cylindrical("Ring", &[5.0], &[0.0], &[]);
        ring.origin = [1.0, 0.0, 0.0];
        assert_eq!(cursor_text_in(Some([1.0, 5.0, 3.0]), &u, Some(&ring)), "R 5  T 90.00°  Z 3 m");
        let mut wing = keystone_core::GridDef::cartesian("Wing", &[0.0], &[0.0], &[]);
        wing.origin = [10.0, 0.0, 0.0];
        wing.rotation = 90.0;
        assert_eq!(cursor_text_in(Some([10.0, 2.0, 0.0]), &u, Some(&wing)), "X 2  Y 0  Z 0 m");
    }
}
