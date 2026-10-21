//! Small windows for the model editing operations (Edit menu) and a few
//! workbench options. Each editing window acts on the current selection
//! through one undoable `state.edit`.

use crate::layout::commands::COMMANDS;
use crate::state::{DEFAULT_BACKGROUND, LIGHT_BACKGROUND, State};
use crate::widgets;
use eframe::egui::{self, Color32, Context, RichText, Ui};
use keystone_core::edit::{self, Axis, MirrorPlane, ReplicateOptions};
use keystone_core::*;

pub struct EditDialogs {
    pub moving: bool,
    move_delta: [f64; 3],
    pub replicate: bool,
    /// 0 linear, 1 radial, 2 mirror.
    pub replicate_tab: usize,
    linear_delta: [f64; 3],
    linear_count: usize,
    axis: Axis,
    axis_point: [f64; 3],
    angle: f64,
    radial_count: usize,
    /// Mirror plane normal axis (0: x = value, 1: y = value, 2: z = value).
    mirror_axis: usize,
    mirror_value: f64,
    options: ReplicateOptions,
    pub divide: bool,
    divide_at_crossings: bool,
    parts: usize,
    pub merge: bool,
    tolerance: f64,
    pub extrude: bool,
    /// 0 joints to frames, 1 frames to areas.
    pub extrude_tab: usize,
    extrude_delta: [f64; 3],
    extrude_count: usize,
    extrude_section: Option<SectionId>,
    extrude_shell: Option<ShellSectionId>,
    pub colours: bool,
    pub shortcuts: bool,
}

impl Default for EditDialogs {
    fn default() -> Self {
        Self {
            moving: false,
            move_delta: [0.0; 3],
            replicate: false,
            replicate_tab: 0,
            linear_delta: [6.0, 0.0, 0.0],
            linear_count: 1,
            axis: Axis::Z,
            axis_point: [0.0; 3],
            angle: 90.0,
            radial_count: 3,
            mirror_axis: 0,
            mirror_value: 0.0,
            options: ReplicateOptions::default(),
            divide: false,
            divide_at_crossings: false,
            parts: 2,
            merge: false,
            tolerance: 1e-3,
            extrude: false,
            extrude_tab: 0,
            extrude_delta: [0.0, 0.0, 3.5],
            extrude_count: 1,
            extrude_section: None,
            extrude_shell: None,
            colours: false,
            shortcuts: false,
        }
    }
}

fn selection_summary(ui: &mut Ui, s: &State) {
    let sel = &s.selection;
    let mut text = format!("Selection: {} joint(s), {} frame(s), {} area(s)", sel.joints.len(), sel.frames.len(), sel.areas.len());
    if !sel.openings.is_empty() {
        text.push_str(&format!(", {} opening(s)", sel.openings.len()));
    }
    ui.label(RichText::new(text).weak());
}

fn vector_rows(ui: &mut Ui, id: &str, v: &mut [f64; 3], names: [&str; 3], u: &UnitSystem) {
    egui::Grid::new(id).num_columns(2).show(ui, |ui| {
        for k in 0..3 {
            widgets::quantity_row(ui, names[k], &mut v[k], Quantity::Length, u);
        }
    });
}

fn count_row(ui: &mut Ui, label: &str, n: &mut usize, max: usize) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(n).range(1..=max));
    });
}

impl EditDialogs {
    pub fn open_move(&mut self) {
        self.moving = true;
    }

    pub fn open_replicate(&mut self, tab: usize) {
        self.replicate = true;
        self.replicate_tab = tab;
    }

    pub fn open_divide(&mut self) {
        self.divide = true;
    }

    pub fn open_merge(&mut self, s: &State) {
        self.merge = true;
        self.tolerance = s.model.merge_tolerance();
    }

    pub fn open_extrude(&mut self) {
        self.extrude = true;
    }

    pub fn show(&mut self, ctx: &Context, s: &mut State) {
        self.move_window(ctx, s);
        self.replicate_window(ctx, s);
        self.divide_window(ctx, s);
        self.merge_window(ctx, s);
        self.extrude_window(ctx, s);
        self.colours_window(ctx, s);
        self.shortcuts_window(ctx);
    }

    fn move_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.moving {
            return;
        }
        let u = s.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Move selection").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            selection_summary(ui, s);
            ui.label("Offset");
            vector_rows(ui, "move_delta", &mut self.move_delta, ["dX", "dY", "dZ"], &u);
            ui.label(RichText::new("Unselected frames attached to moved joints stretch with them; coincident joints are merged. Openings move with their areas.").small().weak());
            apply = ui.add_enabled(!s.selection.is_empty(), egui::Button::new("Move")).clicked();
        });
        if apply {
            let sel = s.edit_selection();
            let delta = self.move_delta;
            let n = sel.with_area_openings(&s.model, false).all_joints(&s.model).len();
            let mut merged = 0;
            s.edit(&format!("Moved {n} joint(s)"), |m| merged = edit::move_objects(m, &sel, delta));
            if merged > 0 {
                s.status.push_str(&format!(", {merged} merged"));
            }
            open = false;
        }
        self.moving = open;
    }

    fn replicate_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.replicate {
            return;
        }
        let u = s.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Replicate selection").open(&mut open).collapsible(false).resizable(false).default_width(320.0).show(ctx, |ui| {
            selection_summary(ui, s);
            ui.horizontal(|ui| {
                for (k, label) in ["Linear", "Radial", "Mirror"].into_iter().enumerate() {
                    ui.selectable_value(&mut self.replicate_tab, k, label);
                }
            });
            ui.separator();
            match self.replicate_tab {
                0 => {
                    ui.label("Increment between copies");
                    vector_rows(ui, "rep_delta", &mut self.linear_delta, ["dX", "dY", "dZ"], &u);
                    ui.horizontal(|ui| {
                        let g = &s.model.grid;
                        let first_gap = |v: &[f64]| if v.len() >= 2 { v[1] - v[0] } else { 0.0 };
                        if ui.small_button("Grid spacing in X").clicked() {
                            self.linear_delta = [first_gap(&g.x), 0.0, 0.0];
                        }
                        if ui.small_button("Grid spacing in Y").clicked() {
                            self.linear_delta = [0.0, first_gap(&g.y), 0.0];
                        }
                        if ui.small_button("Storey height").clicked() {
                            self.linear_delta = [0.0, 0.0, first_gap(&g.z)];
                        }
                    });
                    count_row(ui, "Number of copies", &mut self.linear_count, 500);
                }
                1 => {
                    ui.horizontal(|ui| {
                        ui.label("Rotation axis parallel to");
                        for (a, n) in [(Axis::X, "X"), (Axis::Y, "Y"), (Axis::Z, "Z")] {
                            ui.radio_value(&mut self.axis, a, n);
                        }
                    });
                    ui.label("Axis passes through");
                    vector_rows(ui, "rep_axis_point", &mut self.axis_point, ["X", "Y", "Z"], &u);
                    ui.horizontal(|ui| {
                        ui.label("Angle between copies");
                        ui.add(egui::DragValue::new(&mut self.angle).speed(1.0).suffix(" deg"));
                    });
                    count_row(ui, "Number of copies", &mut self.radial_count, 360);
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.label("Mirror plane");
                        egui::ComboBox::from_id_salt("mirror_axis")
                            .selected_text(["X = constant", "Y = constant", "Z = constant"][self.mirror_axis])
                            .show_ui(ui, |ui| {
                                for (k, n) in ["X = constant", "Y = constant", "Z = constant"].into_iter().enumerate() {
                                    ui.selectable_value(&mut self.mirror_axis, k, n);
                                }
                            });
                    });
                    egui::Grid::new("mirror_value").num_columns(2).show(ui, |ui| {
                        widgets::quantity_row(ui, ["X", "Y", "Z"][self.mirror_axis], &mut self.mirror_value, Quantity::Length, &u);
                    });
                }
            }
            ui.separator();
            ui.checkbox(&mut self.options.copy_joint_assignments, "Copy supports, springs and masses of selected joints");
            ui.checkbox(&mut self.options.copy_loads, "Copy loads (all patterns)");
            ui.add_enabled(!s.selection.load_areas.is_empty(), egui::Checkbox::new(&mut self.options.copy_load_areas, "Copy the selected floor load areas with their loads"))
                .on_hover_text("Each selected floor load area is copied with the frames; its loads are distributed to the beams of the copy")
                .on_disabled_hover_text("No floor load areas are selected");
            ui.add_enabled(!s.model.groups.is_empty(), egui::Checkbox::new(&mut self.options.copy_groups, "Add the copies to the groups of the originals"))
                .on_hover_text("Each copy joins every group its original belongs to (frames, areas and the selected joints)")
                .on_disabled_hover_text("The model has no groups");
            if !s.model.openings.is_empty() {
                ui.label(RichText::new("Openings in the selected areas are copied with them; a selected opening alone is copied into the areas it then overlaps.").small().weak());
            }
            apply = ui.add_enabled(!s.selection.is_empty(), egui::Button::new("Replicate")).clicked();
        });
        if apply {
            let sel = s.edit_selection();
            let opts = self.options;
            let mut created = edit::Selection::default();
            let (tab, delta, count) = (self.replicate_tab, self.linear_delta, self.linear_count);
            let (point, axis, angle, rcount) = (self.axis_point, self.axis, self.angle, self.radial_count);
            let mut normal = [0.0; 3];
            normal[self.mirror_axis] = 1.0;
            let mut plane_point = [0.0; 3];
            plane_point[self.mirror_axis] = self.mirror_value;
            let what = ["Replicated (linear)", "Replicated (radial)", "Mirrored"][tab];
            let joints_before = s.model.joints.len();
            let copies = match tab {
                0 => count,
                1 => rcount,
                _ => 1,
            };
            let openings_wanted = sel.with_area_openings(&s.model, true).openings.len() * copies;
            s.edit(what, |m| {
                created = match tab {
                    0 => edit::replicate_linear(m, &sel, delta, count, &opts),
                    1 => edit::replicate_radial(m, &sel, point, axis, angle, rcount, &opts),
                    _ => edit::replicate_mirror(m, &sel, MirrorPlane { point: plane_point, normal }, &opts),
                };
                if !created.load_areas.is_empty() {
                    // The copies' floor loads, in the same undo step.
                    keystone_loads::area_to_frame::update(m);
                }
            });
            s.status = format!(
                "{what}: {} joint(s), {} frame(s), {} area(s), {} floor load area(s){} created",
                s.model.joints.len().saturating_sub(joints_before),
                created.frames.len(),
                created.areas.len(),
                created.load_areas.len(),
                if openings_wanted > 0 { format!(", {} opening(s)", created.openings.len()) } else { String::new() },
            );
            let skipped = openings_wanted.saturating_sub(created.openings.len());
            if skipped > 0 {
                s.status.push_str(&format!(
                    "; {skipped} opening cop{} not made (it would cut no area, repeat an opening or overlap another opening)",
                    if skipped == 1 { "y" } else { "ies" }
                ));
            }
            open = false;
        }
        self.replicate = open;
    }

    fn divide_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.divide {
            return;
        }
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Divide frames").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            selection_summary(ui, s);
            ui.radio_value(&mut self.divide_at_crossings, false, "Into equal parts");
            ui.add_enabled_ui(!self.divide_at_crossings, |ui| count_row(ui, "    Number of parts", &mut self.parts, 100));
            ui.radio_value(&mut self.divide_at_crossings, true, "Where selected frames cross each other or pass through joints");
            apply = ui.add_enabled(!s.selection.frames.is_empty(), egui::Button::new("Divide selected frames")).clicked();
        });
        if apply {
            let frames = s.selection.frames.clone();
            let (crossings, parts) = (self.divide_at_crossings, self.parts.max(1));
            let mut pieces = Vec::new();
            s.edit("Divided frames", |m| {
                if crossings {
                    pieces = edit::divide_frames_at_intersections(m, &frames);
                    pieces.extend(frames.iter().copied());
                } else {
                    for &f in &frames {
                        pieces.extend(edit::divide_frame(m, f, parts));
                    }
                }
            });
            s.selection.frames = pieces.into_iter().filter(|f| s.model.frames.contains(*f)).collect();
            s.status = format!("Divided frames: {} frame(s) selected", s.selection.frames.len());
            open = false;
        }
        self.divide = open;
    }

    fn merge_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.merge {
            return;
        }
        let u = s.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Merge joints").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label("Joints of the whole model that are closer than the tolerance become one joint.");
            egui::Grid::new("merge_tol").num_columns(2).show(ui, |ui| {
                widgets::quantity_row(ui, "Tolerance", &mut self.tolerance, Quantity::Length, &u);
            });
            apply = ui.button("Merge").clicked();
        });
        if apply {
            let tol = self.tolerance.max(0.0);
            let mut n = 0;
            s.edit("Merged joints", |m| n = edit::merge_joints(m, tol));
            s.status = format!("Merged joints: {n} joint(s) removed");
            open = false;
        }
        self.merge = open;
    }

    fn extrude_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.extrude {
            return;
        }
        if self.extrude_section.is_none_or(|x| !s.model.sections.contains(x)) {
            self.extrude_section = s.active_section;
        }
        if self.extrude_shell.is_none_or(|x| !s.model.shell_sections.contains(x)) {
            self.extrude_shell = s.active_shell_section;
        }
        let u = s.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Extrude selection").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            selection_summary(ui, s);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.extrude_tab, 0, "Joints to frames");
                ui.selectable_value(&mut self.extrude_tab, 1, "Frames to areas");
            });
            ui.separator();
            ui.label("Sweep per step");
            vector_rows(ui, "extrude_delta", &mut self.extrude_delta, ["dX", "dY", "dZ"], &u);
            count_row(ui, "Number of steps", &mut self.extrude_count, 200);
            let ready = if self.extrude_tab == 0 {
                ui.horizontal(|ui| {
                    ui.label("Frame section");
                    widgets::pick(ui, "extrude_section", &mut self.extrude_section, &s.model.sections);
                });
                !s.selection.joints.is_empty() && self.extrude_section.is_some()
            } else {
                if s.model.shell_sections.is_empty() {
                    ui.label(RichText::new("Define a shell section first (Define > Shell sections).").color(ui.visuals().warn_fg_color));
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Shell section");
                        widgets::pick(ui, "extrude_shell", &mut self.extrude_shell, &s.model.shell_sections);
                    });
                }
                !s.selection.frames.is_empty() && self.extrude_shell.is_some()
            };
            apply = ui.add_enabled(ready, egui::Button::new("Extrude")).clicked();
        });
        if apply {
            let (delta, count) = (self.extrude_delta, self.extrude_count);
            if self.extrude_tab == 0 {
                let (joints, sec) = (s.selection.joints.clone(), self.extrude_section.expect("section"));
                let mut made = Vec::new();
                s.edit("Extruded joints to frames", |m| made = edit::extrude_joints_to_frames(m, &joints, delta, count, sec));
                s.status = format!("Extruded joints: {} frame(s) created", made.len());
            } else {
                let (frames, sec) = (s.selection.frames.clone(), self.extrude_shell.expect("shell section"));
                let mut made = Vec::new();
                s.edit("Extruded frames to areas", |m| made = edit::extrude_frames_to_areas(m, &frames, delta, count, sec));
                s.status = format!("Extruded frames: {} area(s) created", made.len());
            }
            open = false;
        }
        self.extrude = open;
    }

    fn colours_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.colours {
            return;
        }
        let mut open = self.colours;
        crate::util::dialog(ctx, "Colours").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            crate::theme::section_heading(ui, "Interface");
            ui.horizontal(|ui| {
                let mut pref = ctx.options(|o| o.theme_preference);
                ui.label("Theme");
                for (p, name) in [(egui::ThemePreference::Light, "Light"), (egui::ThemePreference::Dark, "Dark"), (egui::ThemePreference::System, "As the system")] {
                    ui.selectable_value(&mut pref, p, name);
                }
                if pref != ctx.options(|o| o.theme_preference) {
                    ctx.set_theme(pref);
                }
            });
            ui.checkbox(&mut s.view_cube, "View cube in 3D windows").on_hover_text("The cube in the top-right corner of 3D model windows: click a side, edge or corner to look from there");
            ui.add_space(crate::theme::tokens().space_md);
            crate::theme::section_heading(ui, "Model windows");
            let mut follow = s.background_auto.is_some();
            if ui.checkbox(&mut follow, "Background matches the theme").on_hover_text("Black in the dark theme, near-white in the light theme").changed() {
                s.background_auto = follow.then_some(s.background);
            }
            ui.horizontal(|ui| {
                ui.label("Background");
                if ui.color_edit_button_srgba(&mut s.background).changed() {
                    s.background_auto = None;
                }
                for (name, c) in [("Black", DEFAULT_BACKGROUND), ("Graphite", Color32::from_rgb(30, 33, 38)), ("Navy", Color32::from_rgb(14, 24, 44)), ("Light", LIGHT_BACKGROUND), ("White", Color32::WHITE)] {
                    if ui.selectable_label(s.background_auto.is_none() && s.background == c, name).clicked() {
                        s.background = c;
                        s.background_auto = None;
                    }
                }
            });
            crate::theme::hint(ui, "Grid, text and selection colours adapt to the background for contrast.");
            ui.add_space(crate::theme::tokens().space_md);
            crate::theme::section_heading(ui, "Results");
            egui::Grid::new("result_colours").num_columns(2).spacing(crate::theme::tokens().grid_spacing).show(ui, |ui| {
                ui.label("Contours");
                egui::ComboBox::from_id_salt("contour_palette").width(280.0).selected_text(s.colours.contour.label()).show_ui(ui, |ui| {
                    for p in crate::colours::ContourPalette::ALL {
                        ui.selectable_value(&mut s.colours.contour, p, p.label());
                    }
                });
                ui.end_row();
                ui.label("");
                crate::widgets::colour_scale(ui, 280.0, |t| s.colours.contour.rgb(t));
                ui.end_row();
                ui.label("Design ratios");
                egui::ComboBox::from_id_salt("ratio_colours").width(280.0).selected_text(s.colours.ratio.label()).show_ui(ui, |ui| {
                    for p in crate::colours::RatioScheme::ALL {
                        ui.selectable_value(&mut s.colours.ratio, p, p.label());
                    }
                });
                ui.end_row();
                ui.label("");
                crate::widgets::colour_scale(ui, 280.0, |t| crate::colours::ratio_rgb(s.colours.ratio, 1.1 * t));
                ui.end_row();
            });
            crate::theme::hint(
                ui,
                "The colour-blind safe scales stay readable with red-green colour blindness (about 1 in 12 men) and in grey print. \
                 The signed scale puts zero at white, negative values blue and positive values red.",
            );
        });
        self.colours = open;
    }

    fn shortcuts_window(&mut self, ctx: &Context) {
        if !self.shortcuts {
            return;
        }
        let mut open = self.shortcuts;
        crate::util::dialog(ctx, "Keyboard shortcuts").open(&mut open).collapsible(false).default_width(380.0).show(ctx, |ui| {
            egui::Grid::new("shortcut_list").num_columns(2).striped(true).show(ui, |ui| {
                for c in COMMANDS.iter().filter(|c| c.shortcut.is_some()) {
                    ui.label(c.label);
                    ui.label(RichText::new(ctx.format_shortcut(&c.shortcut.unwrap())).monospace());
                    ui.end_row();
                }
                for (what, how) in [
                    ("Zoom", "Mouse wheel / pinch"),
                    ("Pan", "Middle-drag (right-drag in plan and elevation)"),
                    ("Rotate the 3D view", "Right-drag, or drag the view cube"),
                    ("Look from a side, edge or corner", "Click it on the view cube (top right of 3D windows)"),
                    ("Object information", "Right-click an object"),
                    ("End a frame chain", "Right-click or Esc"),
                    ("Hold 0/45/90 degrees while drawing", "Shift"),
                    ("Exact frame length", "Type the length, then Enter"),
                    ("Point by coordinates", "x, y, z or @dx, dy, dz in the status bar"),
                    ("Fly-through", "W A S D move, Q E down/up, right-drag look, Esc leaves"),
                ] {
                    ui.label(what);
                    ui.label(RichText::new(how).weak());
                    ui.end_row();
                }
            });
        });
        self.shortcuts = open;
    }
}
