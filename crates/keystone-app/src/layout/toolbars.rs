//! The top toolbar and the left tool strip, built from the command table.

use super::commands::{Cmd, Cmd::*, command};
use super::icons::icon_button;
use crate::app::KeystoneApp;
use crate::state::Tool;
use eframe::egui::{self, Ui};

/// Top toolbar groups, separated by vertical rules.
pub const TOP: &[&[Cmd]] = &[
    &[New, Open, Save],
    &[Undo, Redo],
    &[Run, Tables],
    &[Fit, ZoomIn, ZoomOut],
    &[View3D, ViewPlan, ViewXZ, ViewYZ, GridUp, GridDown, Perspective],
    &[Solid, Wire, FlyThrough],
    &[OneWindow, TwoSideBySide, FourWindows],
    &[ShowModel, ShowDeformed, ShowForces, ShowReactions, ShowModes],
    &[Materials, FrameSections, ShellSections, LoadPatterns, LoadCases, Combinations, Spectra, Diaphragms],
    &[Move, Replicate, Mirror, DivideFrames, Extrude],
];

/// Left tool strip groups.
pub const STRIP: &[&[Cmd]] = &[
    &[ToolSelect, ToolJoint, ToolFrame, ToolArea, ToolLoadArea],
    &[SelectAll, PreviousSelection, ClearSelection],
    &[SnapJoints, SnapGrid, SnapEndsMid, SnapIntersections, SnapPerpendicular, SnapOnLine, SnapAreaMid, SnapGuides],
    &[SupportFixed, SupportPinned, SupportRoller, SupportFree],
];

fn button(ui: &mut Ui, app: &mut KeystoneApp, id: Cmd) {
    let c = command(id);
    let Some(icon) = c.icon else { return };
    let ctx = ui.ctx().clone();
    let r = icon_button(ui, icon, c.button_label(), &c.hover_text(&ctx), c.is_checked(app), c.is_enabled(&app.state));
    if r.clicked() {
        if let Some(f) = c.execute {
            f(app, &ctx);
        }
    }
}

/// The top toolbar.
pub fn top(ui: &mut Ui, app: &mut KeystoneApp) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (k, group) in TOP.iter().enumerate() {
            if k > 0 {
                ui.add_space(3.0);
                ui.separator();
                ui.add_space(3.0);
            }
            for &id in *group {
                button(ui, app, id);
            }
            if group.contains(&Tables) {
                if let Some(job) = &app.state.job {
                    ui.spinner();
                    ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                }
            }
        }
        // Drawing section of the active tool (wraps as one unit).
        let s = &mut app.state;
        if s.tool == Tool::DrawFrame {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Section");
                crate::widgets::pick(ui, "draw_section", &mut s.active_section, &s.session.model.sections);
            });
        }
        if s.tool == Tool::DrawArea {
            ui.separator();
            if s.model.shell_sections.is_empty() {
                if ui.button("Define shell section…").clicked() {
                    app.dialogs.shell_sections.open = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label("Shell section");
                    crate::widgets::pick(ui, "draw_shell_section", &mut s.active_shell_section, &s.session.model.shell_sections);
                });
            }
        }
        if app.state.tool == Tool::DrawLoadArea {
            ui.separator();
            let mut open_dialog = false;
            ui.horizontal(|ui| {
                let f = &mut app.state.floor;
                ui.selectable_value(&mut f.cells, true, "Cells").on_hover_text("Click inside a closed cell of beams");
                if ui.selectable_value(&mut f.cells, false, "Corners").on_hover_text("Pick the corner joints; right-click, Enter or the first corner finishes").clicked() {
                    f.draft.clear();
                }
                let loads = match f.loads.len() {
                    0 => "no loads".to_string(),
                    1 => "1 load".to_string(),
                    n => format!("{n} loads"),
                };
                ui.label(format!("{}, {loads}", f.distribution.label()));
                open_dialog = ui.button("Loads…").on_hover_text("Distribution and loads of new floor load areas").clicked();
            });
            if open_dialog {
                app.dialogs.floor_loads.open();
            }
        }
    });
}

/// The vertical tool strip on the left.
pub fn strip(ui: &mut Ui, app: &mut KeystoneApp) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add_space(2.0);
        for (k, group) in STRIP.iter().enumerate() {
            if k > 0 {
                ui.add_space(2.0);
                ui.add(egui::Separator::default().horizontal().spacing(6.0));
            }
            for &id in *group {
                button(ui, app, id);
            }
        }
    });
}
