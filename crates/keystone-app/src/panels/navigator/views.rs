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

    heading(ui, "Saved views");
    let mut restore = None;
    for (k, v) in app.state.saved_views.iter().enumerate() {
        let detail = v.view_plane.label(&app.state.model.grid, &app.state.units());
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
}
