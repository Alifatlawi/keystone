//! Assign › Releases…: named release types (RFEM's member hinges, SAP2000's
//! frame releases with partial fixity).
//!
//! * Quick types along the top (pinned both ends, pinned at start or end,
//!   truss bar, M3 or M2 released both ends, no releases), each drawn as a
//!   member with its hinges: one click assigns it to the selected frames.
//! * The model's release types with the number of frames of each, and the
//!   released frames without a type (with a button that gives them types).
//! * The selected type: per component (P, V2, V3, T, M2, M3, local member
//!   axes) and end, released or not ("ticked = released", the opposite of the
//!   support convention), and for a released component an optional
//!   partial-fixity spring. Unstable patterns (torsion released at both
//!   ends, …) are explained in the window and, when assigned, in the
//!   messages window with the cause and the fix.

use super::*;
use eframe::egui::{Color32, Painter, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Default)]
pub struct ReleasesDialog {
    pub open: bool,
    pub(crate) selected: Option<ReleaseTypeId>,
    pub(crate) draft: Option<ReleaseType>,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<ReleaseTypeId>,
}

#[derive(Clone, Copy)]
enum Quick {
    Preset(ReleasePreset),
    Remove,
}

impl ReleasesDialog {
    /// Opens the window at the type of the first selected frame (or the first type).
    pub fn open(&mut self, state: &State) {
        let was_open = std::mem::replace(&mut self.open, true);
        let m = &state.model;
        let of_selection = state.selection.frames.iter().find_map(|&f| m.release_type_of(f));
        let id = of_selection.or_else(|| m.release_types.first_id());
        if was_open {
            // Unapplied edits are not dropped: ask first.
            self.request(widgets::Pending::Select(id), state);
        } else {
            self.select(state, id);
        }
    }

    /// The working copy differs from the type in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.release_types.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    fn request(&mut self, target: widgets::Pending<ReleaseTypeId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<ReleaseTypeId>, state: &State) {
        match target {
            widgets::Pending::Select(id) => self.select(state, id),
            widgets::Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.select(state, self.selected);
            }
        }
    }

    /// "… has changes that are not applied": the answer, inside the window.
    fn prompt(&mut self, ui: &mut Ui, state: &mut State, frames: &std::collections::BTreeSet<FrameId>) {
        let name = self.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        match self.unsaved.prompt(ui, &name) {
            Some((widgets::Answer::Apply, target)) => {
                if self.apply(state, frames, false) {
                    self.perform(target, state);
                }
            }
            Some((widgets::Answer::Discard, target)) => self.perform(target, state),
            _ => {}
        }
    }

    /// OK, Apply, Cancel or the title-bar close.
    fn finish(&mut self, footer: Option<widgets::Footer>, open: bool, state: &mut State, frames: &std::collections::BTreeSet<FrameId>) {
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state, frames, false) {
                    self.perform(widgets::Pending::Close, state);
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state, frames, false);
            }
            Some(widgets::Footer::Cancel) => self.perform(widgets::Pending::Close, state),
            None if !open => self.request(widgets::Pending::Close, state),
            None => {}
        }
    }

    /// Saves the working copy (one undo step) with its stability warnings;
    /// with `assign`, also gives the type to `frames` in the same step.
    /// False when it cannot be saved.
    fn apply(&mut self, state: &mut State, frames: &std::collections::BTreeSet<FrameId>, assign: bool) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        let t = ReleaseType { name: d.name.clone(), releases: d.releases.normalised() };
        let r = state.session.edit_release_type(id, t);
        let (ok, edited) = (r.is_ok(), matches!(&r, Ok((Some(_), _))));
        if !ok || !assign {
            apply_with_warnings(state, r);
        } else if edited {
            // One step: the edit and the assignment; warnings for every frame of the type.
            let t = state.model.release_types[id].clone();
            let what = format!("Edited release type {} and assigned it to {} frame(s)", t.name, frames.len());
            if let Some(c) = state.session.amend_last(&what, |m| m.assign_release_type(frames.iter().copied(), id)) {
                state.after_change(c);
            }
            let typed = state.model.release_type_usage().remove(&id).unwrap_or_default();
            let warnings = keystone_core::properties::release_messages(&t.releases, &format!("Release type '{}'", t.name), &typed);
            apply_with_warnings(state, Ok((None, warnings)));
        } else {
            // The assignment repeats the warnings with the frames; show them once.
            let r = state.session.assign_release_type(frames, id);
            apply_with_warnings(state, r);
        }
        if ok {
            self.select(state, Some(id));
        }
        ok
    }

    /// Why the working copy cannot be saved.
    fn problem(&self, state: &State) -> Option<String> {
        let d = self.draft.as_ref()?;
        d.validate().err().or_else(|| {
            state.model.release_types.find(&d.name).filter(|&o| Some(o) != self.selected).map(|_| format!("a type named '{}' already exists", d.name))
        })
    }

    fn select(&mut self, state: &State, id: Option<ReleaseTypeId>) {
        self.unsaved.clear();
        self.selected = id.filter(|&i| state.model.release_types.contains(i));
        self.draft = self.selected.map(|i| state.model.release_types[i].clone());
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_some_and(|id| !state.model.release_types.contains(id)) || (self.selected.is_none() && self.draft.is_some()) {
            self.select(state, state.model.release_types.first_id());
        }
        let units = state.units();
        let frames = state.selection.frames.clone();
        let mut open = true;
        let mut quick = None;
        let mut footer = None;
        crate::util::dialog(ctx, "Releases").open(&mut open).default_width(700.0).show(ctx, |ui| {
            self.prompt(ui, state, &frames);
            widgets::window_body(ui, |ui| {
                ui.label(
                    RichText::new(
                        "A release type frees member end forces in the member's local axes (ticked = released). A released \
                         component with a spring is partially fixed: the spring joins the member end to the joint.",
                    )
                    .weak(),
                );
                ui.add_space(4.0);
                let naming = crate::terms::naming(&state.model);
                ui.horizontal_wrapped(|ui| {
                    for p in ReleasePreset::ALL {
                        let (name, tip) = (crate::terms::force_text(naming, p.name()), crate::terms::force_text(naming, p.description()));
                        if release_button(ui, &p.releases(), &name, &tip, !frames.is_empty()).clicked() {
                            quick = Some(Quick::Preset(p));
                        }
                    }
                    if release_button(ui, &Releases::NONE, "No releases", "Make the ends of the selected frames continuous", !frames.is_empty())
                        .clicked()
                    {
                        quick = Some(Quick::Remove);
                    }
                });
                ui.label(
                    RichText::new(if frames.is_empty() {
                        "Select frames, then click a type to assign it.".to_string()
                    } else {
                        format!("{} frame(s) selected: a click assigns the type to them.", frames.len())
                    })
                    .small()
                    .weak(),
                );
                ui.separator();
                ui.horizontal_top(|ui| {
                    self.type_list(ui, state);
                    ui.separator();
                    ui.vertical(|ui| self.editor(ui, state, &units, &frames));
                });
                ui.separator();
                ui.label(
                    RichText::new(
                        "Avoid very large or very small springs (numerical trouble): use a continuous end or a full release instead. \
                         Nonlinear hinges (fixed if N is negative) and plastic hinges come with the nonlinear analysis.",
                    )
                    .small()
                    .weak(),
                );
            });
            footer = widgets::edit_footer(ui, self.dirty(state), self.problem(state).as_deref());
        });
        match quick {
            Some(Quick::Preset(p)) => {
                let r = state.session.assign_release_preset(&frames, p);
                state.apply(r);
                let id = state.model.release_types.iter().find(|(_, t)| ReleasePreset::matching(&t.releases) == Some(p)).map(|(id, _)| id);
                self.request(widgets::Pending::Select(id), state);
            }
            Some(Quick::Remove) => {
                let r = state.session.remove_releases(&frames);
                state.apply(r);
            }
            None => {}
        }
        self.finish(footer, open, state, &frames);
    }

    fn type_list(&mut self, ui: &mut Ui, state: &mut State) {
        ui.vertical(|ui| {
            ui.set_width(220.0);
            ui.strong("Release types");
            let usage = state.model.release_type_usage();
            let mut pick = None;
            egui::ScrollArea::vertical().id_salt("release_types").max_height(220.0).show(ui, |ui| {
                for (id, t) in state.model.release_types.iter() {
                    let n = usage.get(&id).map_or(0, Vec::len);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(30.0, 16.0), Sense::hover());
                        paint_release_symbol(ui.painter(), rect, &t.releases, ui.visuals().text_color(), ui.visuals().window_fill);
                        let tip = crate::terms::force_text(crate::terms::naming(&state.model), &t.summary());
                        if ui.selectable_label(self.selected == Some(id), format!("{}  ({n})", t.name)).on_hover_text(tip).clicked() {
                            pick = Some(id);
                        }
                    });
                }
                if state.model.release_types.is_empty() {
                    ui.label(RichText::new("No release types yet: click a quick type or New.").weak());
                }
            });
            if let Some(id) = pick {
                if self.selected != Some(id) {
                    self.request(widgets::Pending::Select(Some(id)), state);
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("New").on_hover_text("A new type (from the first selected frame's releases, or pinned at both ends)").clicked() {
                    let m = &state.model;
                    let releases = state
                        .selection
                        .frames
                        .iter()
                        .find_map(|&f| m.frames.get(f).filter(|f| f.releases.any()))
                        .map(|f| f.releases)
                        .unwrap_or(Releases::PINNED);
                    let name = m.release_types.unique_name("Hinge 1");
                    let r = state.session.add_release_type(ReleaseType { name: name.clone(), releases });
                    apply_with_warnings(state, r);
                    let id = state.model.release_types.find(&name);
                    self.request(widgets::Pending::Select(id), state);
                }
                if let Some(id) = self.selected {
                    if ui.button("Copy").clicked() {
                        let mut t = state.model.release_types[id].clone();
                        t.name = state.model.release_types.unique_name(&t.name);
                        let name = t.name.clone();
                        let r = state.session.add_release_type(t);
                        apply_with_warnings(state, r);
                        let id = state.model.release_types.find(&name);
                        self.request(widgets::Pending::Select(id), state);
                    }
                    if ui.button("Delete").on_hover_text("Its frames keep their releases as their own values").clicked() {
                        let r = state.session.delete_release_type(id);
                        state.apply(r);
                        self.select(state, state.model.release_types.first_id());
                    }
                }
            });
            let untyped = state.model.untyped_released_frames().len();
            if untyped > 0 {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("{untyped} released frame(s) without a type")).small());
                if ui
                    .button("Give them types")
                    .on_hover_text("Make a release type for each different set of releases (existing or preset types where they match); releases are kept, results do not change")
                    .clicked()
                {
                    let r = state.session.release_types_from_frames();
                    state.apply(r);
                    if self.selected.is_none() {
                        self.select(state, state.model.release_types.first_id());
                    }
                }
            }
        });
    }

    fn editor(&mut self, ui: &mut Ui, state: &mut State, units: &UnitSystem, frames: &std::collections::BTreeSet<FrameId>) {
        let Some(d) = &mut self.draft else {
            ui.label(RichText::new("Pick a release type, or click a quick type above.").weak());
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut d.name);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 26.0), Sense::hover());
            paint_release_symbol(ui.painter(), rect, &d.releases, ui.visuals().text_color(), ui.visuals().window_fill);
        });
        ui.label(RichText::new("Ticked = released at that end. A spring makes a released component partially fixed (0: fully released).").small().weak());
        let naming = crate::terms::naming(&state.model);
        let f = naming.forces();
        let (minor, major) = (naming.member_axis(2), naming.member_axis(3));
        let names = [
            format!("{} (axial)", f[0]),
            format!("{} (shear along {minor})", f[1]),
            format!("{} (shear along {major})", f[2]),
            format!("{} (torsion)", f[3]),
            format!("{} (minor-axis moment)", f[4]),
            format!("{} (major-axis moment)", f[5]),
        ];
        egui::Grid::new("release_grid").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.strong("Component");
            ui.strong("End i");
            ui.strong("Spring at i");
            ui.strong("End j");
            ui.strong("Spring at j");
            ui.end_row();
            let r = &mut d.releases;
            for k in 0..6 {
                ui.label(&names[k]);
                let q = if k < 3 { Quantity::TranslationalStiffness } else { Quantity::RotationalStiffness };
                ui.checkbox(&mut r.i[k], "");
                ui.add_enabled_ui(r.i[k], |ui| widgets::quantity(ui, &mut r.spring_i[k], q, units));
                ui.checkbox(&mut r.j[k], "");
                ui.add_enabled_ui(r.j[k], |ui| widgets::quantity(ui, &mut r.spring_j[k], q, units));
                ui.end_row();
            }
        });
        ui.label(RichText::new(crate::terms::force_text(naming, &keystone_core::properties::releases_summary(&d.releases))).weak());
        // Inline stability check (what, why, fix).
        for p in d.releases.instabilities() {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Unstable: {}", p.text));
            ui.label(RichText::new(format!("Why: {}. Fix: {}", p.cause, p.help)).small());
        }
        ui.add_space(4.0);
        let ok = self.problem(state).is_none();
        if ui
            .add_enabled(ok && !frames.is_empty(), egui::Button::new(format!("Assign to selected frames ({})", frames.len())))
            .on_hover_text("Save the type and give it to the selected frames (one undo step)")
            .clicked()
        {
            self.apply(state, frames, true);
        }
    }
}

/// Shows the outcome of a release command and its stability warnings in the
/// messages window.
fn apply_with_warnings(state: &mut State, r: keystone_session::ReleaseCommand) {
    match r {
        Ok((changed, warnings)) => {
            if let Some(c) = changed {
                state.after_change(c);
            }
            if !warnings.is_empty() {
                state.messages = warnings;
                state.show_messages = true;
            }
        }
        Err(e) => state.status = e.to_string(),
    }
}

fn release_button(ui: &mut Ui, r: &Releases, label: &str, tip: &str, enabled: bool) -> egui::Response {
    let size = Vec2::new(96.0, 58.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let visuals = ui.style().interact(&response);
    if response.hovered() && enabled {
        ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
    }
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
    let fg = if enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let icon = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 20.0), Vec2::new(72.0, 24.0));
    paint_release_symbol(ui.painter(), icon, r, fg, ui.visuals().window_fill);
    ui.painter().text(Pos2::new(rect.center().x, rect.bottom() - 10.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.5), fg);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    response.on_hover_text(tip)
}

/// Draws a member (a horizontal bar between two joints) with its end
/// conditions: a hollow circle where both moments are free, a half circle
/// where only M3 or only M2 is free, a short cross bar for a torsion
/// release, an open gap for a released force (P, V2, V3), and a small
/// zigzag where a component is partially fixed. Original drawing.
pub(crate) fn paint_release_symbol(painter: &Painter, rect: Rect, r: &Releases, fg: Color32, bg: Color32) {
    let accent = Color32::from_rgb(0xd1, 0x6b, 0x2f);
    let h = rect.height();
    let y = rect.center().y;
    let rad = (h * 0.22).max(2.5);
    let (xa, xb) = (rect.left() + h * 0.2, rect.right() - h * 0.2);
    let stroke = Stroke::new((h * 0.08).max(1.2), fg);
    for (x, _) in [(xa, false), (xb, true)] {
        painter.circle_filled(Pos2::new(x, y), (h * 0.1).max(1.5), fg);
    }
    // The member between the hinge circles.
    let (ia, ib) = (xa + rad * 1.6, xb - rad * 1.6);
    painter.line_segment([Pos2::new(xa, y), Pos2::new(xb, y)], Stroke::new(stroke.width, fg.gamma_multiply(0.35)));
    painter.line_segment([Pos2::new(ia, y), Pos2::new(ib, y)], stroke);
    for (end_j, x, dir) in [(false, xa + rad * 1.6, 1.0f32), (true, xb - rad * 1.6, -1.0f32)] {
        let (flags, _) = r.end(end_j);
        let partial = (0..6).any(|d| r.is_partial(end_j, d));
        let c = Pos2::new(x, y);
        let st = Stroke::new(stroke.width, accent);
        match (flags[4], flags[5]) {
            (true, true) => {
                painter.circle_filled(c, rad, bg);
                painter.circle_stroke(c, rad, st);
            }
            (false, true) | (true, false) => {
                // Half circle: free in one bending plane only (upper half for M3, lower for M2).
                let up = flags[5];
                let pts: Vec<Pos2> = (0..=12)
                    .map(|k| {
                        let a = std::f32::consts::PI * k as f32 / 12.0;
                        Pos2::new(c.x + rad * a.cos(), if up { c.y - rad * a.sin() } else { c.y + rad * a.sin() })
                    })
                    .collect();
                painter.add(egui::Shape::line(pts, st));
            }
            _ => {}
        }
        if flags[3] {
            // Torsion: a short cross bar on the member.
            let tx = x + dir * rad * 1.8;
            painter.line_segment([Pos2::new(tx, y - rad), Pos2::new(tx, y + rad)], st);
        }
        if flags[..3].iter().any(|&f| f) {
            // A released force: a gap mark (two short parallel ticks).
            let gx = x + dir * rad * 2.8;
            for o in [-0.25f32, 0.25] {
                painter.line_segment([Pos2::new(gx + o * rad, y - rad * 0.8), Pos2::new(gx + o * rad, y + rad * 0.8)], st);
            }
        }
        if partial {
            // Partial fixity: a small zigzag above the end.
            let zy = y - rad * 1.9;
            let pts: Vec<Pos2> = (0..5).map(|k| Pos2::new(x - rad + rad * 0.5 * k as f32, zy + if k % 2 == 0 { 0.0 } else { -rad * 0.6 })).collect();
            painter.add(egui::Shape::line(pts, st));
        }
    }
}
