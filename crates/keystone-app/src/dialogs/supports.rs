//! Assign › Supports…: named nodal support types, RFEM style.
//!
//! * Quick types along the top (Fixed, Pinned, Roller, Roller in X, Roller
//!   in Y, No support), each drawn as a symbol: one click assigns it to the
//!   selected joints (the model gets the type the first time it is used).
//! * The model's support types with the number of joints of each, and the
//!   supported joints without a type (older files, single-joint edits), with
//!   a button that gives them types (values unchanged).
//! * The selected type: per degree of freedom free, fixed or a spring (in
//!   the display units), and the support axes (the joint's own, or rotated by
//!   A, B, C: an inclined support). Apply saves the type (its joints follow);
//!   "Assign to selection" applies and assigns.
//!
//! Every change is one undo step through the session's support commands.

use super::*;
use eframe::egui::{Color32, Painter, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Default)]
pub struct SupportsDialog {
    pub open: bool,
    pub(crate) selected: Option<SupportTypeId>,
    pub(crate) draft: Option<SupportType>,
}

/// One of the quick-type buttons: a preset, or "No support".
#[derive(Clone, Copy)]
enum Quick {
    Preset(SupportPreset),
    Remove,
}

impl SupportsDialog {
    /// Opens the window at the type of the first selected joint (or the first type).
    pub fn open(&mut self, state: &State) {
        self.open = true;
        let m = &state.model;
        let of_selection = state.selection.joints.iter().find_map(|&j| m.support_type_of(j));
        self.select(state, of_selection.or_else(|| m.support_types.first_id()));
    }

    fn select(&mut self, state: &State, id: Option<SupportTypeId>) {
        self.selected = id.filter(|&i| state.model.support_types.contains(i));
        self.draft = self.selected.map(|i| state.model.support_types[i].clone());
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_some_and(|id| !state.model.support_types.contains(id)) || (self.selected.is_none() && self.draft.is_some()) {
            self.select(state, state.model.support_types.first_id());
        }
        let units = state.units();
        let joints = state.selection.joints.clone();
        let mut open = true;
        let mut quick: Option<Quick> = None;
        crate::util::dialog(ctx, "Supports").open(&mut open).default_width(680.0).show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "A support type holds each degree of freedom of a joint: fixed, free or by a spring, along the joint's \
                     local axes (global unless rotated).",
                )
                .weak(),
            );
            ui.add_space(4.0);
            // ---- quick types ----
            ui.horizontal_wrapped(|ui| {
                for p in SupportPreset::ALL {
                    if symbol_button(ui, &p.support_type(), p.name(), p.description(), !joints.is_empty()).clicked() {
                        quick = Some(Quick::Preset(p));
                    }
                }
                let free = SupportType::from_values("", [false; 6], [0.0; 6], None);
                if symbol_button(ui, &free, "No support", "Remove every restraint and spring of the selected joints", !joints.is_empty())
                    .clicked()
                {
                    quick = Some(Quick::Remove);
                }
            });
            ui.label(
                RichText::new(if joints.is_empty() {
                    "Select joints, then click a type to assign it.".to_string()
                } else {
                    format!("{} joint(s) selected: a click assigns the type to them.", joints.len())
                })
                .small()
                .weak(),
            );
            ui.separator();
            ui.horizontal_top(|ui| {
                self.type_list(ui, state);
                ui.separator();
                ui.vertical(|ui| self.editor(ui, state, &units, &joints));
            });
            ui.separator();
            ui.label(
                RichText::new(
                    "Nonlinear supports (failure if the force is negative, lift-off) come with the nonlinear analysis. \
                     Springs from a column that is not modelled (\"fictitious column\") are planned.",
                )
                .small()
                .weak(),
            );
        });
        match quick {
            Some(Quick::Preset(p)) => {
                let r = state.session.assign_support_preset(&joints, p);
                state.apply(r);
                let id = state.model.support_types.iter().find(|(_, t)| t.preset() == Some(p)).map(|(id, _)| id);
                self.select(state, id);
            }
            Some(Quick::Remove) => {
                let r = state.session.remove_supports(&joints);
                state.apply(r);
            }
            None => {}
        }
        self.open = open;
    }

    /// The model's support types with their joint counts, and the untyped joints.
    fn type_list(&mut self, ui: &mut Ui, state: &mut State) {
        ui.vertical(|ui| {
            ui.set_width(210.0);
            ui.strong("Support types");
            let usage = state.model.support_type_usage();
            let mut pick = None;
            egui::ScrollArea::vertical().id_salt("support_types").max_height(220.0).show(ui, |ui| {
                for (id, t) in state.model.support_types.iter() {
                    let n = usage.get(&id).map_or(0, Vec::len);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                        paint_support_symbol(ui.painter(), rect, t, ui.visuals().text_color(), ui.visuals().weak_text_color());
                        if ui.selectable_label(self.selected == Some(id), format!("{}  ({n})", t.name)).on_hover_text(t.summary()).clicked() {
                            pick = Some(id);
                        }
                    });
                }
                if state.model.support_types.is_empty() {
                    ui.label(RichText::new("No support types yet: click a quick type or New.").weak());
                }
            });
            if let Some(id) = pick {
                self.select(state, Some(id));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("New").on_hover_text("A new user type (from the first selected joint's supports, or pinned)").clicked() {
                    let m = &state.model;
                    let base = state
                        .selection
                        .joints
                        .iter()
                        .find_map(|&j| m.joints.get(j).filter(|j| j.is_supported()))
                        .map(|j| SupportType::from_values("", j.restraint, j.spring, None))
                        .unwrap_or_else(|| SupportPreset::Pinned.support_type());
                    let name = m.support_types.unique_name("Support 1");
                    let r = state.session.add_support_type(SupportType { name: name.clone(), ..base });
                    state.apply(r);
                    let id = state.model.support_types.find(&name);
                    self.select(state, id);
                }
                if let Some(id) = self.selected {
                    if ui.button("Copy").clicked() {
                        let mut t = state.model.support_types[id].clone();
                        t.name = state.model.support_types.unique_name(&t.name);
                        let name = t.name.clone();
                        let r = state.session.add_support_type(t);
                        state.apply(r);
                        let id = state.model.support_types.find(&name);
                        self.select(state, id);
                    }
                    if ui.button("Delete").on_hover_text("Its joints keep their supports as their own values").clicked() {
                        let r = state.session.delete_support_type(id);
                        state.apply(r);
                        self.select(state, state.model.support_types.first_id());
                    }
                }
            });
            let untyped = state.model.untyped_supported_joints().len();
            if untyped > 0 {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("{untyped} supported joint(s) without a type")).small());
                if ui
                    .button("Give them types")
                    .on_hover_text("Make a support type for each different set of restraints and springs (existing or preset types where they match); values are kept, results do not change")
                    .clicked()
                {
                    let r = state.session.support_types_from_joints();
                    state.apply(r);
                    if self.selected.is_none() {
                        self.select(state, state.model.support_types.first_id());
                    }
                }
            }
        });
    }

    /// The selected type's editor.
    fn editor(&mut self, ui: &mut Ui, state: &mut State, units: &UnitSystem, joints: &std::collections::BTreeSet<JointId>) {
        let Some(d) = &mut self.draft else {
            ui.label(RichText::new("Pick a support type, or click a quick type above.").weak());
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut d.name);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            paint_support_symbol(ui.painter(), rect, d, ui.visuals().text_color(), ui.visuals().weak_text_color());
        });
        let rotated = d.axes.is_some_and(|a| a.iter().any(|&v| v != 0.0));
        let names = if rotated { LOCAL_DOF_LABELS } else { DOF_LABELS };
        egui::Grid::new("support_dofs").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.strong("DOF");
            ui.strong("Condition");
            ui.strong("Spring constant");
            ui.end_row();
            for k in 0..6 {
                ui.label(names[k]);
                let mut kind = match d.dofs[k] {
                    DofSupport::Free => 0,
                    DofSupport::Fixed => 1,
                    DofSupport::Spring(_) => 2,
                };
                let before = kind;
                egui::ComboBox::from_id_salt(("support_dof", k)).width(80.0).selected_text(["Free", "Fixed", "Spring"][kind]).show_ui(ui, |ui| {
                    for (i, l) in ["Free", "Fixed", "Spring"].iter().enumerate() {
                        ui.selectable_value(&mut kind, i, *l);
                    }
                });
                if kind != before {
                    d.dofs[k] = match kind {
                        0 => DofSupport::Free,
                        1 => DofSupport::Fixed,
                        _ => DofSupport::Spring(1.0e7),
                    };
                }
                if let DofSupport::Spring(v) = &mut d.dofs[k] {
                    let q = if k < 3 { Quantity::TranslationalStiffness } else { Quantity::RotationalStiffness };
                    widgets::quantity(ui, v, q, units);
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        let mut own = d.axes.is_none();
        ui.horizontal(|ui| {
            ui.label("Support axes");
            ui.radio_value(&mut own, true, "Joint's own (global unless rotated)")
                .on_hover_text("The joints keep their local axes (Assign › Joint local axes…)");
            ui.radio_value(&mut own, false, "Rotated").on_hover_text("Every joint of this type gets these local axes: an inclined support");
        });
        if own {
            d.axes = None;
        } else {
            let a = d.axes.get_or_insert([0.0; 3]);
            ui.horizontal(|ui| {
                for (k, l) in ["A", "B", "C"].iter().enumerate() {
                    ui.label(*l);
                    widgets::formula_value(ui, &mut a[k], "°", 1.0);
                }
            });
            ui.label(
                RichText::new("A turns about Z, then B about local −2 (tilts axis 1 towards +3: B = 30° makes a roller's U3 lean 30°), then C about local 1. The joints' loads in local axes follow these axes too.")
                    .small()
                    .weak(),
            );
        }
        ui.label(RichText::new(d.summary()).weak());
        let problem = d.validate().err().or_else(|| {
            state.model.support_types.find(&d.name).filter(|&o| Some(o) != self.selected).map(|_| format!("a type named '{}' already exists", d.name))
        });
        ui.add_space(4.0);
        let (mut apply, mut assign) = (false, false);
        ui.horizontal(|ui| {
            if let Some(p) = &problem {
                ui.colored_label(ui.visuals().error_fg_color, format!("Cannot apply: {p}"));
                return;
            }
            apply = ui.button("Apply").on_hover_text("Save the type; the joints that have it follow").clicked();
            assign = ui
                .add_enabled(!joints.is_empty(), egui::Button::new(format!("Assign to selected joints ({})", joints.len())))
                .on_hover_text("Save the type and give it to the selected joints")
                .clicked();
        });
        if (apply || assign) && let Some(id) = self.selected {
            let t = d.clone();
            let r = state.session.edit_support_type(id, t);
            let ok = r.is_ok();
            state.apply(r);
            if ok && assign {
                let r = state.session.assign_support_type(joints, id);
                state.apply(r);
            }
        }
    }
}

/// A quick-type button: the symbol over its name.
fn symbol_button(ui: &mut Ui, t: &SupportType, label: &str, tip: &str, enabled: bool) -> egui::Response {
    let size = Vec2::new(78.0, 70.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let visuals = ui.style().interact(&response);
    if response.hovered() && enabled {
        ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
    }
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
    let (fg, muted) = if enabled {
        (ui.visuals().text_color(), ui.visuals().weak_text_color())
    } else {
        (ui.visuals().weak_text_color(), ui.visuals().weak_text_color())
    };
    let icon = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 26.0), Vec2::splat(40.0));
    paint_support_symbol(ui.painter(), icon, t, fg, muted);
    ui.painter().text(
        Pos2::new(rect.center().x, rect.bottom() - 9.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        fg,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    response.on_hover_text(tip)
}

/// Draws the symbol of a support type in `rect` (an original drawing on a
/// 20 × 20 grid, the joint at the top): fixed is a bar with hatching, pinned
/// a triangle on the ground, rollers a triangle on wheels with arrows along
/// the free directions (X across, Y in depth), springs a zigzag, and any
/// other combination a 2 × 3 grid of the DOFs (filled: fixed, cross:
/// spring). Rotated support axes tilt the drawing by the angle B.
pub(crate) fn paint_support_symbol(painter: &Painter, rect: Rect, t: &SupportType, fg: Color32, muted: Color32) {
    let accent = Color32::from_rgb(0x2f, 0x7d, 0xd1);
    let s = rect.width().min(rect.height()) / 20.0;
    let origin = rect.center() - Vec2::splat(10.0 * s);
    let tilt = t.axes.map_or(0.0, |a| a[1]).to_radians() as f32;
    let (sn, cs) = tilt.sin_cos();
    // Rotation about the joint (10, 4); y grows downwards on screen.
    let p = |x: f32, y: f32| {
        let (dx, dy) = (x - 10.0, y - 4.0);
        let (rx, ry) = (dx * cs - dy * sn, dx * sn + dy * cs);
        origin + Vec2::new((10.0 + rx) * s, (4.0 + ry) * s)
    };
    let line = |pts: &[(f32, f32)], c: Color32, w: f32| {
        painter.add(egui::Shape::line(pts.iter().map(|&(x, y)| p(x, y)).collect(), Stroke::new(w * s.max(0.6) * 0.9, c)));
    };
    let ground = |y: f32| {
        line(&[(3.5, y), (16.5, y)], accent, 1.2);
        let mut x = 5.0;
        while x <= 16.6 {
            line(&[(x, y + 0.8), (x - 2.5, y + 3.2)], muted, 0.7);
            x += 2.8;
        }
    };
    let restraint = t.restraint();
    let springs = t.springs();
    let trans_fixed = restraint[..3].iter().all(|&r| r);
    let rot_fixed = restraint[3..].iter().all(|&r| r);
    let any_spring = springs.iter().any(|&k| k > 0.0);
    let joint = |painter: &Painter| painter.circle_filled(p(10.0, 4.0), 1.4 * s, fg);
    if trans_fixed && rot_fixed {
        line(&[(10.0, 4.0), (10.0, 10.0)], fg, 1.0);
        ground(10.0);
    } else if trans_fixed && !any_spring {
        line(&[(10.0, 4.0), (5.0, 12.5), (15.0, 12.5), (10.0, 4.0)], accent, 1.0);
        ground(13.5);
    } else if restraint[2] && !restraint[3] && !restraint[4] && !restraint[5] && !any_spring {
        // A roller: UZ held, at least one of UX, UY free.
        line(&[(10.0, 4.0), (6.0, 10.0), (14.0, 10.0), (10.0, 4.0)], accent, 1.0);
        for x in [7.6, 12.4] {
            painter.circle_stroke(p(x, 11.6), 1.3 * s, Stroke::new(0.8 * s.max(0.6), accent));
        }
        ground(13.2);
        if !restraint[0] {
            // Free along X: a double arrow across.
            line(&[(4.0, 18.2), (16.0, 18.2)], fg, 0.8);
            line(&[(5.6, 17.2), (4.0, 18.2), (5.6, 19.2)], fg, 0.8);
            line(&[(14.4, 17.2), (16.0, 18.2), (14.4, 19.2)], fg, 0.8);
        }
        if !restraint[1] {
            // Free along Y: a double arrow in depth (oblique).
            line(&[(15.5, 15.5), (19.0, 12.0)], fg, 0.8);
            line(&[(15.5, 14.0), (15.5, 15.5), (17.0, 15.5)], fg, 0.8);
            line(&[(17.5, 12.0), (19.0, 12.0), (19.0, 13.5)], fg, 0.8);
        }
    } else {
        // Springs under the joint when a translation is elastic, then the DOF grid.
        if springs[..3].iter().any(|&k| k > 0.0) {
            line(&[(10.0, 4.0), (10.0, 6.0), (7.5, 7.0), (12.5, 8.5), (7.5, 10.0), (12.5, 11.5), (10.0, 12.5), (10.0, 13.5)], accent, 1.0);
            ground(13.5);
        } else {
            line(&[(10.0, 4.0), (10.0, 7.0)], fg, 1.0);
            for (k, &r) in restraint.iter().enumerate() {
                let (cx, cy) = (4.5 + 5.5 * (k % 3) as f32, 9.5 + 5.0 * (k / 3) as f32);
                let cell = Rect::from_two_pos(p(cx - 1.8, cy - 1.8), p(cx + 1.8, cy + 1.8));
                if r {
                    painter.rect_filled(cell, 0.0, accent);
                } else {
                    painter.rect_stroke(cell, 0.0, Stroke::new(0.8, muted), egui::StrokeKind::Inside);
                    if springs[k] > 0.0 {
                        line(&[(cx - 1.8, cy - 1.8), (cx + 1.8, cy + 1.8)], accent, 0.8);
                        line(&[(cx - 1.8, cy + 1.8), (cx + 1.8, cy - 1.8)], accent, 0.8);
                    }
                }
            }
        }
    }
    joint(painter);
}
