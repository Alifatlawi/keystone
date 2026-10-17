//! Define › Named property sets…: named frame and area modifier sets (the
//! frame end release sets are the release types of Assign › Releases…).
//!
//! The window edits a copy of both lists (OK / Apply / Cancel, one undo step
//! per apply; objects that carry an edited set follow it). "Assign to
//! selection" gives the selected frames or areas a set's modifiers.

use super::*;
use keystone_core::properties::{AreaModifierSet, FrameModifierSet};

/// The two kinds of sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SetKind {
    #[default]
    Frame,
    Area,
}

#[derive(Default)]
pub struct NamedSetsDialog {
    pub open: bool,
    pub kind: SetKind,
    pub frame_draft: Vec<(Option<FrameModifierSetId>, FrameModifierSet)>,
    pub area_draft: Vec<(Option<AreaModifierSetId>, AreaModifierSet)>,
    loaded: bool,
    unsaved: widgets::Unsaved<()>,
}

impl NamedSetsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    fn load(&mut self, state: &State) {
        self.frame_draft = state.model.frame_modifier_sets.iter().map(|(id, s)| (Some(id), s.clone())).collect();
        self.area_draft = state.model.area_modifier_sets.iter().map(|(id, s)| (Some(id), s.clone())).collect();
        self.loaded = true;
    }

    /// The working copy differs from the model's sets.
    pub fn dirty(&self, state: &State) -> bool {
        self.loaded
            && (!self.frame_draft.iter().map(|(id, s)| (*id, s)).eq(state.model.frame_modifier_sets.iter().map(|(id, s)| (Some(id), s)))
                || !self.area_draft.iter().map(|(id, s)| (*id, s)).eq(state.model.area_modifier_sets.iter().map(|(id, s)| (Some(id), s))))
    }

    /// Why the working copy cannot be applied.
    pub fn error(&self) -> Option<String> {
        fn unique<'a>(names: impl Iterator<Item = &'a str> + Clone) -> bool {
            let set: std::collections::BTreeSet<&str> = names.clone().map(str::trim).collect();
            set.len() == names.count()
        }
        if !unique(self.frame_draft.iter().map(|(_, s)| s.name.as_str())) || !unique(self.area_draft.iter().map(|(_, s)| s.name.as_str())) {
            return Some("Set names must be unique".into());
        }
        for (_, s) in &self.frame_draft {
            if let Err(e) = s.validate() {
                return Some(format!("Frame set {}: {e}", s.name));
            }
        }
        for (_, s) in &self.area_draft {
            if let Err(e) = s.validate() {
                return Some(format!("Area set {}: {e}", s.name));
            }
        }
        None
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    pub fn apply(&mut self, state: &mut State) -> bool {
        if let Some(e) = self.error() {
            state.status = e;
            return false;
        }
        if !self.dirty(state) {
            return true;
        }
        let (frames, areas) = (self.frame_draft.clone(), self.area_draft.clone());
        state.edit("Edited named property sets", |m| {
            let keep: Vec<FrameModifierSetId> = frames.iter().filter_map(|(id, _)| *id).collect();
            for id in m.frame_modifier_sets.ids().filter(|id| !keep.contains(id)).collect::<Vec<_>>() {
                m.remove_frame_modifier_set(id);
            }
            for (id, s) in frames {
                match id {
                    Some(id) => {
                        m.update_frame_modifier_set(id, s);
                    }
                    None => {
                        m.frame_modifier_sets.insert(s);
                    }
                }
            }
            let keep: Vec<AreaModifierSetId> = areas.iter().filter_map(|(id, _)| *id).collect();
            for id in m.area_modifier_sets.ids().filter(|id| !keep.contains(id)).collect::<Vec<_>>() {
                m.remove_area_modifier_set(id);
            }
            for (id, s) in areas {
                match id {
                    Some(id) => {
                        m.update_area_modifier_set(id, s);
                    }
                    None => {
                        m.area_modifier_sets.insert(s);
                    }
                }
            }
        });
        self.loaded = false;
        true
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.load(state);
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Named property sets").open(&mut open).default_width(640.0).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Named property sets") {
                Some((widgets::Answer::Apply, _)) => {
                    if self.apply(state) {
                        self.close();
                    }
                }
                Some((widgets::Answer::Discard, _)) => self.close(),
                _ => {}
            }
            widgets::window_body(ui, |ui| self.body(ui, state));
            footer = widgets::edit_footer(ui, self.dirty(state), self.error().as_deref());
        });
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.close();
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.close(),
            None if !open && self.unsaved.request(widgets::Pending::Close, self.dirty(state)).is_some() => self.close(),
            None => {}
        }
    }

    fn body(&mut self, ui: &mut Ui, state: &mut State) {
        ui.label(
            RichText::new(
                "Named sets of property modifiers, assigned to the selection; objects that carry a set follow its edits. \
                 Named frame end releases are the release types of Assign › Releases….",
            )
            .weak(),
        );
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.kind, SetKind::Frame, "Frame modifiers");
            ui.selectable_value(&mut self.kind, SetKind::Area, "Area modifiers");
        });
        ui.separator();
        let dirty = self.dirty(state);
        let targets = state.assign_targets();
        let mut assign: Option<usize> = None;
        let mut remove: Option<usize> = None;
        match self.kind {
            SetKind::Frame => {
                let usage = state.model.frame_modifier_set_usage();
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    egui::Grid::new("frame_sets").num_columns(PropertyModifiers::LABELS.len() + 4).striped(true).show(ui, |ui| {
                        ui.strong("Name");
                        for l in PropertyModifiers::LABELS {
                            ui.strong(l);
                        }
                        ui.strong("Frames");
                        ui.label("");
                        ui.label("");
                        ui.end_row();
                        for (k, (id, s)) in self.frame_draft.iter_mut().enumerate() {
                            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(120.0));
                            let mut v = s.modifiers.to_array();
                            for x in v.iter_mut() {
                                widgets::formula_value(ui, x, "", 0.01);
                            }
                            s.modifiers = PropertyModifiers::from_array(v);
                            ui.label(id.and_then(|id| usage.get(&id)).map_or(0, Vec::len).to_string());
                            let can = id.is_some() && !dirty && !targets.frames.is_empty();
                            let tip = if dirty || id.is_none() { "Apply the changes first" } else { "Select frames first" };
                            if ui.add_enabled(can, egui::Button::new("Assign")).on_hover_text(format!("Give the {} selected frame(s) these modifiers", targets.frames.len())).on_disabled_hover_text(tip).clicked() {
                                assign = Some(k);
                            }
                            if ui.small_button("x").on_hover_text("Delete the set (its frames keep the modifiers)").clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                });
                if let Some(k) = remove {
                    self.frame_draft.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add set").clicked() {
                        let name = (1..).map(|n| format!("FM{n}")).find(|c| self.frame_draft.iter().all(|(_, s)| &s.name != c)).unwrap();
                        self.frame_draft.push((None, FrameModifierSet { name, modifiers: PropertyModifiers::ONE }));
                    }
                    let first = targets.frames.iter().next().and_then(|f| state.model.frames.get(*f)).and_then(|f| f.modifiers);
                    if ui.add_enabled(first.is_some(), egui::Button::new("Add from selection")).on_hover_text("A new set with the modifiers of the first selected frame").clicked() {
                        let name = (1..).map(|n| format!("FM{n}")).find(|c| self.frame_draft.iter().all(|(_, s)| &s.name != c)).unwrap();
                        self.frame_draft.push((None, FrameModifierSet { name, modifiers: first.unwrap_or_default() }));
                    }
                });
                if let Some(k) = assign {
                    if let Some(id) = self.frame_draft[k].0 {
                        let r = state.session.assign_frame_modifier_set(&targets.frames, id);
                        state.apply(r);
                    }
                }
            }
            SetKind::Area => {
                let usage = state.model.area_modifier_set_usage();
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    egui::Grid::new("area_sets").num_columns(ShellModifiers::LABELS.len() + 4).striped(true).show(ui, |ui| {
                        ui.strong("Name");
                        for l in ShellModifiers::LABELS {
                            ui.strong(l);
                        }
                        ui.strong("Areas");
                        ui.label("");
                        ui.label("");
                        ui.end_row();
                        for (k, (id, s)) in self.area_draft.iter_mut().enumerate() {
                            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(120.0));
                            let mut v = s.modifiers.to_array();
                            for x in v.iter_mut() {
                                widgets::formula_value(ui, x, "", 0.01);
                            }
                            s.modifiers = ShellModifiers::from_array(v);
                            ui.label(id.and_then(|id| usage.get(&id)).map_or(0, Vec::len).to_string());
                            let can = id.is_some() && !dirty && !targets.areas.is_empty();
                            let tip = if dirty || id.is_none() { "Apply the changes first" } else { "Select areas first" };
                            if ui.add_enabled(can, egui::Button::new("Assign")).on_hover_text(format!("Give the {} selected area(s) these modifiers", targets.areas.len())).on_disabled_hover_text(tip).clicked() {
                                assign = Some(k);
                            }
                            if ui.small_button("x").on_hover_text("Delete the set (its areas keep the modifiers)").clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                });
                if let Some(k) = remove {
                    self.area_draft.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add set").clicked() {
                        let name = (1..).map(|n| format!("AM{n}")).find(|c| self.area_draft.iter().all(|(_, s)| &s.name != c)).unwrap();
                        self.area_draft.push((None, AreaModifierSet { name, modifiers: ShellModifiers::ONE }));
                    }
                    let first = targets.areas.iter().next().and_then(|a| state.model.areas.get(*a)).and_then(|a| a.modifiers);
                    if ui.add_enabled(first.is_some(), egui::Button::new("Add from selection")).on_hover_text("A new set with the modifiers of the first selected area").clicked() {
                        let name = (1..).map(|n| format!("AM{n}")).find(|c| self.area_draft.iter().all(|(_, s)| &s.name != c)).unwrap();
                        self.area_draft.push((None, AreaModifierSet { name, modifiers: first.unwrap_or_default() }));
                    }
                });
                if let Some(k) = assign {
                    if let Some(id) = self.area_draft[k].0 {
                        let r = state.session.assign_area_modifier_set(&targets.areas, id);
                        state.apply(r);
                    }
                }
            }
        }
    }
}
