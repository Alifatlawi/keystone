//! The Views tab: the open model windows.

use super::*;

pub(crate) fn views_tab(ui: &mut Ui, app: &mut KeystoneApp) {
    heading(ui, "Model windows");
    let modes = app.windows.modes(&app.state);
    let mut activate = None;
    for k in 0..app.windows.len() {
        let solid = app.state.gpu && modes[k] == DisplayMode::Extruded;
        let text = format!("{}  {}", k + 1, app.windows.title(&app.state, k));
        let active = k == app.windows.active;
        let resp = list_row(ui, active, &text, if solid { "solid" } else { "wireframe" }, 0.0).on_hover_text("Click to make this the active window");
        if resp.clicked() {
            activate = Some(k);
        }
    }
    if let Some(k) = activate {
        app.windows.activate(&mut app.state, k);
    }
    ui.label(RichText::new("Commands, display options and the drawing tools work on the active window.").weak());

    let floors: Vec<(String, f64)> = app.state.model.storeys_bottom_up().into_iter().rev().map(|(_, s)| (s.name.clone(), s.elevation)).collect();
    if !floors.is_empty() {
        heading(ui, "Floors");
        let current = app.state.plan_storey().map(|(_, n)| n);
        let u = app.state.units();
        let mut go = None;
        for (name, z) in floors {
            let detail = format!("Z = {} {}", fmt_num(u.to_display(Quantity::Length, z)), u.length.label());
            if list_row(ui, current.as_deref() == Some(name.as_str()), &name, &detail, 0.0).on_hover_text("Click: plan at this floor in the active window").clicked() {
                go = Some(z);
            }
        }
        if let Some(z) = go {
            crate::layout::commands::plan_at(app, z);
        }
    }

    heading(ui, "Saved views");
    let mut restore = None;
    for (k, v) in app.state.saved_views.iter().enumerate() {
        let detail = v.view_plane.label(&app.state.model, &app.state.units());
        let resp = named(list_row(ui, false, &v.name, &detail, 0.0), &format!("Restore view {}", v.name), false);
        if resp.on_hover_text("Click to show this view in the active window").clicked() {
            restore = Some(k);
        }
    }
    if let Some(k) = restore {
        app.state.restore_view(k);
    }
    if app.state.saved_views.is_empty() {
        ui.label(RichText::new("None yet. A saved view keeps the camera, plane, display options, partial view and clipping of a window.").weak());
    }
    ui.horizontal(|ui| {
        if ui.button("Save current view…").on_hover_text("Save the active window's view under a name").clicked() {
            app.view_tools.open_save(&app.state);
        }
        if ui.add_enabled(!app.state.saved_views.is_empty(), egui::Button::new("Manage…")).on_hover_text("Rename or delete saved views").clicked() {
            app.view_tools.manager_open = true;
        }
    });
    groups_and_selections(ui, app);
}

/// Groups and saved selections as visibilities of the active window (shown
/// when the model has any).
fn groups_and_selections(ui: &mut Ui, app: &mut KeystoneApp) {
    use crate::dialogs::groups::{hide, reveal, show_only, swatch};
    let s = &mut app.state;
    if !s.model.groups.is_empty() {
        heading(ui, "Groups");
        let groups: Vec<(GroupId, String, [u8; 3])> = s.model.groups.iter().map(|(id, g)| (id, g.name.clone(), g.color)).collect();
        for (id, name, color) in groups {
            ui.horizontal(|ui| {
                swatch(ui, color);
                ui.label(&name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let what = format!("group {name}");
                    let objects = s.model.group_objects(id);
                    if ui.small_button("Show").on_hover_text("Show the group's hidden objects again").clicked() {
                        reveal(s, &objects, &what);
                    }
                    if ui.small_button("Hide").on_hover_text("Hide the group in the active window").clicked() {
                        hide(s, &objects, &what);
                    }
                    if ui.small_button("Only").on_hover_text("Show only this group in the active window").clicked() {
                        show_only(s, &objects, &what);
                    }
                });
            });
        }
    }
    if !s.model.selection_rules.is_empty() {
        heading(ui, "Saved selections");
        let rules: Vec<(SelectionRuleId, String)> = s.model.selection_rules.iter().map(|(id, r)| (id, r.name.clone())).collect();
        for (id, name) in rules {
            ui.horizontal(|ui| {
                ui.label(&name).on_hover_text(s.model.selection_rules.get(id).map(|r| r.describe(&s.model)).unwrap_or_default());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let what = format!("saved selection {name}");
                    if ui.small_button("Hide").on_hover_text("Hide the matching objects in the active window").clicked() {
                        let objects = s.session.saved_selection_objects(id);
                        hide(s, &objects, &what);
                    }
                    if ui.small_button("Only").on_hover_text("Show only the matching objects in the active window").clicked() {
                        let objects = s.session.saved_selection_objects(id);
                        show_only(s, &objects, &what);
                    }
                });
            });
        }
    }
    if !s.visibility.is_empty() && (!s.model.groups.is_empty() || !s.model.selection_rules.is_empty()) && ui.button("Show all").clicked() {
        s.visibility.show_all();
    }
}
