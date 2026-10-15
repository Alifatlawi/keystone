//! Application shell: menus, toolbar, status bar, panels and file handling.

use crate::dialogs::Dialogs;
use crate::panels::{self, Inspector};
use crate::state::*;
use crate::tables_view::TablesView;
use crate::render::{Gfx, GfxStats};
use crate::viewport::{self, Viewport};
use eframe::egui::{self, Key, Modifiers, RichText, Ui};
use keystone_core::{Model, UnitSystem, templates};
use std::path::PathBuf;

enum Pending {
    Replace(Box<Model>, Option<PathBuf>),
    Open,
    Quit,
}

pub struct KeystoneApp {
    state: State,
    dialogs: Dialogs,
    inspector: Inspector,
    viewport: Viewport,
    tables: TablesView,
    pending: Option<Pending>,
    last_title: String,
    allow_close: bool,
    /// Hardware 3D view; `None` without a usable wgpu device (wireframe only).
    gfx: Option<Gfx>,
    gfx_probed: bool,
}

impl KeystoneApp {
    pub fn new(path: Option<PathBuf>) -> Self {
        let mut app = Self {
            state: State::new(templates::portal_frame_2d(3, 6.0, 4, 3.5)),
            dialogs: Dialogs::default(),
            inspector: Inspector::default(),
            viewport: Viewport::default(),
            tables: TablesView::default(),
            pending: None,
            last_title: String::new(),
            allow_close: false,
            gfx: None,
            gfx_probed: false,
        };
        if let Some(p) = path {
            app.open_path(p);
        }
        app
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    /// True once the hardware 3D view has been set up on a wgpu device.
    pub fn gpu_available(&self) -> bool {
        self.gfx.is_some()
    }

    /// Statistics of the hardware view (scene builds, frames rendered/skipped).
    pub fn gfx_stats(&self) -> Option<GfxStats> {
        self.gfx.as_ref().map(|g| g.stats)
    }

    /// Display-mode buttons (and menu entries) for the model view.
    fn display_mode_buttons(&mut self, ui: &mut Ui) {
        let gpu = self.gfx.is_some();
        let mode = &mut self.state.display_mode;
        let solid_tip = if gpu { "Solid members and slabs (hardware 3D view)" } else { "Hardware 3D view unavailable on this device" };
        if ui.add_enabled(gpu, egui::Button::selectable(*mode == DisplayMode::Extruded, "Solid")).on_hover_text(solid_tip).on_disabled_hover_text(solid_tip).clicked() {
            *mode = DisplayMode::Extruded;
        }
        if ui.selectable_label(*mode == DisplayMode::Wireframe, "Wire").on_hover_text("Centre-line wireframe").clicked() {
            *mode = DisplayMode::Wireframe;
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        match keystone_io::load_model(&path) {
            Ok(m) => {
                self.state.replace_model(m, Some(path.clone()));
                self.state.status = format!("Opened {}", path.display());
            }
            Err(e) => self.state.status = format!("Could not open {}: {e}", path.display()),
        }
    }

    /// Runs `p` now if there are no unsaved changes, otherwise asks first.
    fn request(&mut self, p: Pending) {
        if self.state.dirty {
            self.pending = Some(p);
        } else {
            self.perform(p);
        }
    }

    fn perform(&mut self, p: Pending) {
        match p {
            Pending::Replace(m, path) => self.state.replace_model(*m, path),
            Pending::Open => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Keystone model", &[keystone_io::EXTENSION]).pick_file() {
                    self.open_path(path);
                }
            }
            Pending::Quit => self.allow_close = true,
        }
    }

    fn save(&mut self, save_as: bool) -> bool {
        let path = match (&self.state.path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter("Keystone model", &[keystone_io::EXTENSION])
                .set_file_name(format!("{}.{}", self.state.model.title.replace(' ', "_"), keystone_io::EXTENSION))
                .save_file(),
        };
        let Some(path) = path else { return false };
        match keystone_io::save_model(&path, &self.state.model) {
            Ok(()) => {
                self.state.status = format!("Saved {}", path.display());
                self.state.path = Some(path);
                self.state.dirty = false;
                true
            }
            Err(e) => {
                self.state.status = format!("Save failed: {e}");
                false
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) {
            self.state.redo();
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.state.undo();
        }
        if pressed(Modifiers::COMMAND, Key::S) {
            self.save(false);
        }
        if pressed(Modifiers::COMMAND, Key::O) {
            self.request(Pending::Open);
        }
        if pressed(Modifiers::COMMAND, Key::N) {
            self.dialogs.new_model.open = true;
        }
        if typing {
            return;
        }
        if pressed(Modifiers::COMMAND, Key::A) {
            self.state.select_all();
        }
        if pressed(Modifiers::NONE, Key::F5) {
            self.state.run_analysis(ctx);
        }
        if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
            self.state.delete_selection();
        }
        if self.state.tool == Tool::DrawArea && self.state.area_draft.len() >= 3 && pressed(Modifiers::NONE, Key::Enter) {
            self.state.finish_area();
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            if self.state.draw_from.is_some() {
                self.state.draw_from = None;
            } else if !self.state.area_draft.is_empty() {
                self.state.area_draft.clear();
            } else if self.state.tool != Tool::Select {
                self.state.tool = Tool::Select;
            } else {
                self.state.selection.clear();
            }
        }
        for (key, tool) in [(Key::S, Tool::Select), (Key::F, Tool::DrawFrame), (Key::J, Tool::DrawJoint), (Key::A, Tool::DrawArea)] {
            if pressed(Modifiers::NONE, key) {
                self.set_tool(tool);
            }
        }
        if pressed(Modifiers::NONE, Key::PageUp) {
            self.state.view.step(&self.state.model.grid, 1);
        }
        if pressed(Modifiers::NONE, Key::PageDown) {
            self.state.view.step(&self.state.model.grid, -1);
        }
    }

    fn set_tool(&mut self, tool: Tool) {
        self.state.tool = tool;
        self.state.draw_from = None;
        self.state.area_draft.clear();
        if tool != Tool::Select && self.state.results.is_some() {
            self.state.result_view = ResultView::None;
        }
    }

    fn set_view(&mut self, view: ViewPlane) {
        self.state.view = view;
        self.state.fit_requested = true;
    }

    fn menu_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New model…").clicked() {
                    self.dialogs.new_model.open = true;
                    ui.close();
                }
                if ui.button("Open…").clicked() {
                    self.request(Pending::Open);
                    ui.close();
                }
                if ui.button("Save").clicked() {
                    self.save(false);
                    ui.close();
                }
                if ui.button("Save as…").clicked() {
                    self.save(true);
                    ui.close();
                }
                ui.separator();
                if ui.add_enabled(self.state.results.is_some(), egui::Button::new("Export results to CSV…")).clicked() {
                    self.tables.open = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    self.request(Pending::Quit);
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.add_enabled(self.state.can_undo(), egui::Button::new("Undo")).clicked() {
                    self.state.undo();
                    ui.close();
                }
                if ui.add_enabled(self.state.can_redo(), egui::Button::new("Redo")).clicked() {
                    self.state.redo();
                    ui.close();
                }
                ui.separator();
                if ui.button("Select all").clicked() {
                    self.state.select_all();
                    ui.close();
                }
                if ui.button("Clear selection").clicked() {
                    self.state.selection.clear();
                    ui.close();
                }
                if ui.add_enabled(!self.state.selection.is_empty(), egui::Button::new("Delete selection")).clicked() {
                    self.state.delete_selection();
                    ui.close();
                }
                if ui.button("Remove unused joints").clicked() {
                    self.state.edit("Removed unused joints", |m| m.delete_orphan_joints());
                    ui.close();
                }
            });
            ui.menu_button("Define", |ui| {
                if ui.button("Grid…").clicked() {
                    self.dialogs.grid.open();
                    ui.close();
                }
                if ui.button("Materials…").clicked() {
                    self.dialogs.materials.open = true;
                    ui.close();
                }
                if ui.button("Frame sections…").clicked() {
                    self.dialogs.sections.open = true;
                    ui.close();
                }
                if ui.button("Shell sections…").clicked() {
                    self.dialogs.shell_sections.open = true;
                    ui.close();
                }
                if ui.button("Diaphragms…").clicked() {
                    self.dialogs.diaphragms.open();
                    ui.close();
                }
                ui.separator();
                if ui.button("Load patterns…").clicked() {
                    self.dialogs.patterns.open();
                    ui.close();
                }
                if ui.button("Load cases…").clicked() {
                    self.dialogs.cases.open = true;
                    ui.close();
                }
                if ui.button("Load combinations…").clicked() {
                    self.dialogs.combos.open = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("Response spectrum functions…").clicked() {
                    self.dialogs.spectra.open = true;
                    ui.close();
                }
                if ui.button("Time functions…").clicked() {
                    self.dialogs.time_functions.open();
                    ui.close();
                }
            });
            ui.menu_button("Draw", |ui| {
                for (label, tool) in [
                    ("Select (S)", Tool::Select),
                    ("Draw frame (F)", Tool::DrawFrame),
                    ("Draw area (A)", Tool::DrawArea),
                    ("Add joint (J)", Tool::DrawJoint),
                ] {
                    if ui.selectable_label(self.state.tool == tool, label).clicked() {
                        self.set_tool(tool);
                        ui.close();
                    }
                }
            });
            ui.menu_button("View", |ui| {
                self.display_mode_buttons(ui);
            });
            ui.menu_button("Analyze", |ui| {
                if ui.button("Options…").clicked() {
                    self.dialogs.options.open();
                    ui.close();
                }
                if ui.add_enabled(self.state.job.is_none(), egui::Button::new("Run analysis (F5)")).clicked() {
                    self.state.run_analysis(&ctx);
                    ui.close();
                }
                if ui.button("Check model").clicked() {
                    let issues = self.state.model.validate();
                    self.state.messages = if issues.is_empty() {
                        vec!["No problems found.".into()]
                    } else {
                        issues.iter().map(|i| format!("{:?}: {}", i.severity, i.message)).collect()
                    };
                    self.state.show_messages = true;
                    ui.close();
                }
                if ui.add_enabled(!self.state.messages.is_empty(), egui::Button::new("Show messages")).clicked() {
                    self.state.show_messages = true;
                    ui.close();
                }
            });
            ui.menu_button("Display", |ui| {
                if ui.add_enabled(self.state.results.is_some(), egui::Button::new("Results tables…")).clicked() {
                    self.tables.open = true;
                    ui.close();
                }
                let has_th = self.state.results.as_ref().is_some_and(|r| r.cases.values().any(|c| matches!(c, keystone_solver::CaseResult::TimeHistory(_))));
                if ui.add_enabled(has_th, egui::Button::new("Time history plot…")).clicked() {
                    self.dialogs.time_history_plot.open = true;
                    ui.close();
                }
                ui.checkbox(&mut self.state.display.joint_labels, "Joint labels");
                ui.checkbox(&mut self.state.display.frame_labels, "Frame labels");
                ui.checkbox(&mut self.state.display.section_labels, "Section names");
                ui.checkbox(&mut self.state.display.local_axes, "Frame local axes");
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About Keystone").clicked() {
                    self.dialogs.about = true;
                    ui.close();
                }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            if ui.button("New").on_hover_text("New model (Cmd/Ctrl+N)").clicked() {
                self.dialogs.new_model.open = true;
            }
            if ui.button("Open").clicked() {
                self.request(Pending::Open);
            }
            if ui.button("Save").clicked() {
                self.save(false);
            }
            ui.separator();
            if ui.add_enabled(self.state.can_undo(), egui::Button::new("Undo")).on_hover_text("Undo").clicked() {
                self.state.undo();
            }
            if ui.add_enabled(self.state.can_redo(), egui::Button::new("Redo")).on_hover_text("Redo").clicked() {
                self.state.redo();
            }
            ui.separator();
            for (label, tool, tip) in [
                ("Select", Tool::Select, "Select objects (S)"),
                ("Frame", Tool::DrawFrame, "Draw frames between grid points/joints (F); right-click ends a chain"),
                ("Area", Tool::DrawArea, "Draw shell areas by picking 3 or 4 corners (A); right-click or Enter finishes a triangle"),
                ("Joint", Tool::DrawJoint, "Add joints at grid points (J)"),
            ] {
                if ui.selectable_label(self.state.tool == tool, label).on_hover_text(tip).clicked() {
                    self.set_tool(tool);
                }
            }
            if self.state.tool == Tool::DrawFrame {
                crate::widgets::pick(ui, "draw_section", &mut self.state.active_section, &self.state.model.sections);
            }
            if self.state.tool == Tool::DrawArea {
                if self.state.model.shell_sections.is_empty() {
                    if ui.button("Define shell section…").clicked() {
                        self.dialogs.shell_sections.open = true;
                    }
                } else {
                    crate::widgets::pick(ui, "draw_shell_section", &mut self.state.active_shell_section, &self.state.model.shell_sections);
                }
            }
            ui.separator();
            let v = self.state.view;
            let level = |view: ViewPlane| match view {
                ViewPlane::Plan(k) | ViewPlane::ElevationXZ(k) | ViewPlane::ElevationYZ(k) => k,
                ViewPlane::ThreeD => 0,
            };
            if ui.selectable_label(v == ViewPlane::ThreeD, "3D").clicked() {
                self.set_view(ViewPlane::ThreeD);
            }
            if ui.selectable_label(matches!(v, ViewPlane::Plan(_)), "XY").on_hover_text("Plan view").clicked() {
                let k = if matches!(v, ViewPlane::Plan(_)) { level(v) } else { self.state.model.grid.z.len().saturating_sub(1) };
                self.set_view(ViewPlane::Plan(k));
            }
            if ui.selectable_label(matches!(v, ViewPlane::ElevationXZ(_)), "XZ").on_hover_text("Elevation along X").clicked() {
                self.set_view(ViewPlane::ElevationXZ(level(v).min(self.state.model.grid.y.len().saturating_sub(1))));
            }
            if ui.selectable_label(matches!(v, ViewPlane::ElevationYZ(_)), "YZ").on_hover_text("Elevation along Y").clicked() {
                self.set_view(ViewPlane::ElevationYZ(level(v).min(self.state.model.grid.x.len().saturating_sub(1))));
            }
            if v != ViewPlane::ThreeD {
                if ui.small_button("Next").on_hover_text("Next grid line (PageUp)").clicked() {
                    self.state.view.step(&self.state.model.grid, 1);
                }
                if ui.small_button("Prev").on_hover_text("Previous grid line (PageDown)").clicked() {
                    self.state.view.step(&self.state.model.grid, -1);
                }
            }
            if ui.button("Fit").on_hover_text("Zoom to extents").clicked() {
                self.state.fit_requested = true;
            }
            self.display_mode_buttons(ui);
            ui.separator();
            let running = self.state.job.is_some();
            let run = ui.add_enabled(!running, egui::Button::new(RichText::new("Run").strong())).on_hover_text("Run analysis (F5)");
            if run.clicked() {
                self.state.run_analysis(&ctx);
            }
            if let Some(job) = &self.state.job {
                ui.spinner();
                ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
            }
            if ui.add_enabled(self.state.results.is_some(), egui::Button::new("Tables")).clicked() {
                self.tables.open = true;
            }
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(&self.state.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut units = self.state.units();
                egui::ComboBox::from_label("Units").selected_text(units.to_string()).show_ui(ui, |ui| {
                    for u in UnitSystem::PRESETS {
                        ui.selectable_value(&mut units, u, u.to_string());
                    }
                });
                self.state.set_units(units);
                if self.state.results.is_some() {
                    ui.label(RichText::new("Analysed").color(egui::Color32::from_rgb(70, 180, 100)));
                }
            });
        });
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut choice = None;
        egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label("The model has unsaved changes.");
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(0);
                }
                if ui.button("Discard").clicked() {
                    choice = Some(1);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                if self.save(false) {
                    if let Some(p) = self.pending.take() {
                        self.perform(p);
                    }
                }
            }
            Some(1) => {
                if let Some(p) = self.pending.take() {
                    self.perform(p);
                }
            }
            Some(_) => self.pending = None,
            None => {}
        }
    }
}

impl eframe::App for KeystoneApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.gfx_probed {
            self.gfx_probed = true;
            self.gfx = frame.wgpu_render_state().and_then(Gfx::try_new);
        }
        self.state.poll_analysis();
        self.shortcuts(&ctx);

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.state.dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("explorer").default_size(240.0).show(ui, |ui| panels::explorer(ui, &mut self.state));
        egui::Panel::right("inspector").default_size(310.0).show(ui, |ui| panels::inspector(ui, &mut self.state, &mut self.inspector));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| viewport::show(ui, &mut self.state, &mut self.viewport, self.gfx.as_mut()));

        if let Some(m) = self.dialogs.show(&ctx, &mut self.state) {
            self.request(Pending::Replace(Box::new(m), None));
        }
        self.tables.show(&ctx, &mut self.state);
        self.confirm_window(&ctx);

        if let Some(gfx) = &mut self.gfx {
            gfx.end_frame();
        }
        let title = self.state.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        if self.state.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
