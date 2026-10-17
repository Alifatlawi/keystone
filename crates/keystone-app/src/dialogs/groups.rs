//! Define › Groups… window: create, rename, recolour and delete groups, add or
//! remove the selection, select a group and show or hide it in the active
//! window, lock a group against edits and choose the current group that new
//! drawn objects join. Group edits (locking too) are undo steps; selecting,
//! showing and the current group are not.

use super::*;
use keystone_core::groups::{GROUP_COLORS, ObjectSet};
use keystone_session::SelectMode;

/// Changes the selection by `objects` and says so in the status line.
pub(crate) fn select(state: &mut State, objects: &ObjectSet, mode: SelectMode, what: &str) {
    let before = state.session.selection_len();
    let n = state.session.select_objects(objects, mode);
    state.status = match mode {
        SelectMode::Replace => format!("Selected {n} object(s): {what}"),
        SelectMode::Add => format!("Added {} object(s) to the selection: {what}", n.saturating_sub(before)),
        SelectMode::Remove => format!("Deselected {} object(s): {what}", before.saturating_sub(n)),
    };
}

/// Shows only `objects` in the active window.
pub(crate) fn show_only(state: &mut State, objects: &ObjectSet, what: &str) {
    let set = crate::views::ObjectSet::from_objects(&state.session.model, objects);
    state.visibility.show_only(&state.session.model, &set);
    state.status = format!("Showing only {what}");
}

/// Hides `objects` in the active window.
pub(crate) fn hide(state: &mut State, objects: &ObjectSet, what: &str) {
    let set = crate::views::ObjectSet::from_objects(&state.session.model, objects);
    state.visibility.hide(&state.session.model, &set);
    state.status = format!("Hid {what}");
}

/// Shows `objects` again in the active window.
pub(crate) fn reveal(state: &mut State, objects: &ObjectSet, what: &str) {
    let set = crate::views::ObjectSet::from_objects(&state.session.model, objects);
    state.visibility.reveal(&state.session.model, &set);
    state.status = format!("Showing {what} again");
}

/// "locked", "current" or both, for lists of groups.
pub(crate) fn group_flags(locked: bool, current: bool) -> &'static str {
    match (locked, current) {
        (true, true) => "locked, current",
        (true, false) => "locked",
        (false, true) => "current",
        (false, false) => "",
    }
}

/// Makes `id` the current group (`None`: none) and says so in the status line.
pub(crate) fn set_current(state: &mut State, id: Option<GroupId>) {
    match state.session.set_current_group(id) {
        Ok(()) => {
            state.status = match id {
                Some(g) => format!("Current group: {} (new drawn objects join it)", state.model.groups.name_of(g)),
                None => "No current group: new drawn objects join no group".into(),
            }
        }
        Err(e) => state.status = e.to_string(),
    }
}

/// A small filled square in a group's colour.
pub(crate) fn swatch(ui: &mut Ui, color: [u8; 3]) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
    let c = egui::Color32::from_rgb(color[0], color[1], color[2]);
    ui.painter().rect_filled(rect, 2.0, c);
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
    resp
}

#[derive(Default)]
pub struct GroupsDialog {
    pub open: bool,
    /// The group the buttons act on.
    pub selected: Option<GroupId>,
    /// Name typed for a new group or a rename.
    new_name: String,
    rename: String,
}

impl GroupsDialog {
    /// Opens the window (at group `at`, if given).
    pub fn open_at(&mut self, at: Option<GroupId>) {
        self.open = true;
        if at.is_some() {
            self.selected = at;
            self.rename.clear();
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Groups").open(&mut open).default_width(470.0).show(ctx, |ui| self.ui(ui, state));
        self.open = open;
    }

    fn ui(&mut self, ui: &mut Ui, state: &mut State) {
        ui.label(RichText::new("Named sets of joints, frames, areas, floor load areas and member sets, saved with the model.").weak());
        if self.selected.is_some_and(|g| !state.model.groups.contains(g)) {
            self.selected = None;
        }
        if self.selected.is_none() {
            self.selected = state.model.groups.first_id();
        }
        // ---- list ----
        let mut pick = None;
        egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
            let current = state.session.current_group();
            egui::Grid::new("groups_list").num_columns(4).striped(true).show(ui, |ui| {
                for (id, g) in state.model.groups.iter() {
                    swatch(ui, g.color);
                    if ui.selectable_label(self.selected == Some(id), &g.name).clicked() {
                        pick = Some(id);
                    }
                    ui.label(RichText::new(g.objects.summary()).weak());
                    ui.label(RichText::new(group_flags(g.locked, current == Some(id))).weak());
                    ui.end_row();
                }
            });
            if state.model.groups.is_empty() {
                ui.label(RichText::new("No groups yet: select objects and create one below.").weak());
            }
        });
        if let Some(id) = pick {
            self.selected = Some(id);
            self.rename.clear();
        }
        ui.separator();

        // ---- the selected group ----
        if let Some(id) = self.selected {
            let g = state.model.groups[id].clone();
            if self.rename.is_empty() {
                self.rename = g.name.clone();
            }
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.rename).desired_width(160.0));
                let changed = self.rename.trim() != g.name;
                if ui.add_enabled(changed, egui::Button::new("Rename")).clicked() {
                    let r = state.session.rename_group(id, &self.rename);
                    state.apply(r);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Colour");
                for c in GROUP_COLORS {
                    let r = swatch(ui, c);
                    if c == g.color {
                        ui.painter().rect_stroke(r.rect.expand(2.0), 2.0, ui.visuals().selection.stroke, egui::StrokeKind::Outside);
                    }
                    if r.on_hover_text("Use this colour for the group").clicked() && c != g.color {
                        let r = state.session.set_group_color(id, c);
                        state.apply(r);
                    }
                }
            });
            ui.horizontal(|ui| {
                let mut locked = g.locked;
                if ui
                    .checkbox(&mut locked, "Locked")
                    .on_hover_text("Protect the group's objects: commands that would move, change or delete them are refused (loads by pattern and group membership stay editable)")
                    .changed()
                {
                    let r = state.session.set_group_locked(id, locked);
                    state.apply(r);
                }
                let mut current = state.session.current_group() == Some(id);
                if ui
                    .checkbox(&mut current, "Current group")
                    .on_hover_text("New joints, frames, areas and floor load areas drawn from now on join this group (shown in the status bar)")
                    .changed()
                {
                    set_current(state, current.then_some(id));
                }
            });
            let what = format!("group {}", g.name);
            let objects = state.model.group_objects(id);
            let has_sel = !state.selection.is_empty();
            ui.horizontal_wrapped(|ui| {
                if ui.button("Select").on_hover_text("Select the objects of the group").clicked() {
                    select(state, &objects, SelectMode::Replace, &what);
                }
                if ui.button("Add to selection").clicked() {
                    select(state, &objects, SelectMode::Add, &what);
                }
                if ui.button("Deselect").on_hover_text("Remove the group's objects from the selection").clicked() {
                    select(state, &objects, SelectMode::Remove, &what);
                }
            });
            ui.horizontal_wrapped(|ui| {
                let tip = "Select objects in the model windows first";
                if ui.add_enabled(has_sel, egui::Button::new("Add selection to group")).on_disabled_hover_text(tip).clicked() {
                    let r = state.session.add_selection_to_group(id);
                    state.apply(r);
                }
                if ui.add_enabled(has_sel, egui::Button::new("Remove selection from group")).on_disabled_hover_text(tip).clicked() {
                    let r = state.session.remove_selection_from_group(id);
                    state.apply(r);
                }
            });
            let brushing = state.group_brush == Some(id);
            let text = if brushing { "Assigning by clicking… (click to end)" } else { "Assign by clicking" };
            if ui
                .selectable_label(brushing, text)
                .on_hover_text("Click objects in the model windows (or drag around them) to add them to this group; Shift-click removes them; Esc ends. With similar or all floors (status bar), their counterparts on those floors too.")
                .clicked()
            {
                if brushing {
                    state.set_group_brush(None);
                } else {
                    state.tool = crate::state::Tool::Select;
                    state.select_line = false;
                    state.draw_cut = false;
                    state.set_group_brush(Some(id));
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Active window:");
                if ui.button("Show only group").on_hover_text("Hide every object that is not in the group").clicked() {
                    show_only(state, &objects, &what);
                }
                if ui.button("Hide group").clicked() {
                    hide(state, &objects, &what);
                }
                if ui.add_enabled(!state.visibility.is_empty(), egui::Button::new("Show group again")).on_hover_text("Show the group's hidden objects again").clicked() {
                    reveal(state, &objects, &what);
                }
            });
            if ui.button("Delete group").on_hover_text("Delete the group (its objects stay; can be undone)").clicked() {
                let r = state.session.delete_groups(&[id]);
                state.apply(r);
                self.selected = None;
                self.rename.clear();
            }
            ui.separator();
        }

        // ---- new group ----
        if self.new_name.trim().is_empty() || state.model.groups.find(self.new_name.trim()).is_some() {
            self.new_name = state.session.next_group_name();
        }
        ui.horizontal(|ui| {
            ui.label("New group");
            ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(120.0));
            let n = state.session.selection_len();
            let text = if n == 0 { "Create (empty)".to_string() } else { format!("Create from selection ({n})") };
            if ui.button(text).on_hover_text("A new group of the selected objects").clicked() {
                let objects = state.selection.objects();
                let name = self.new_name.trim().to_string();
                let r = state.session.create_group(&name, &objects);
                let ok = matches!(r, Ok(Some(_)));
                state.apply(r);
                if ok {
                    self.selected = state.model.groups.find(&name);
                    self.rename.clear();
                    self.new_name.clear();
                }
            }
        });
    }
}
