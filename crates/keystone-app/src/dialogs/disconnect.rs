//! Define › Disconnect generated loads…: the generators that own loads in
//! the model (floor load areas, snow, wind, seismic), what each owns, and
//! Disconnect, which turns the chosen ones' loads into ordinary loads in one
//! undo step (RFEM 6: "Disconnect Loads" on a load wizard's loads).

use super::*;
use keystone_core::LoadOwner;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct DisconnectDialog {
    pub open: bool,
    chosen: BTreeSet<LoadOwner>,
}

/// How many loads an owner has: (frame and joint loads, patterns).
fn owned(m: &Model, o: LoadOwner) -> String {
    match o {
        LoadOwner::LoadArea(id) => {
            let n = m.frame_loads.iter().filter(|l| l.generated.and_then(|g| g.load_area()) == Some(id)).count()
                + m.joint_loads.iter().filter(|l| l.generated.and_then(|g| g.load_area()) == Some(id)).count();
            format!("{n} frame/joint load(s)")
        }
        _ => {
            let patterns: Vec<&str> = m.patterns.iter().filter(|(p, _)| m.pattern_owner(*p) == Some(o)).map(|(_, p)| p.name.as_str()).collect();
            format!("pattern(s) {}", patterns.join(", "))
        }
    }
}

impl DisconnectDialog {
    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let owners = state.model.load_owners();
        self.chosen.retain(|o| owners.contains(o));
        let mut open = true;
        let mut go = false;
        crate::util::dialog(ctx, "Disconnect generated loads").open(&mut open).default_width(480.0).show(ctx, |ui| {
            ui.label("Generated loads are read-only: their generator replaces them whenever it runs. Disconnecting turns them into ordinary loads you can edit; the generator no longer owns them.");
            ui.label(
                RichText::new("A disconnected floor load area is removed (its frame and joint loads stay). A disconnected snow, wind or seismic definition keeps its inputs; generating it again makes new patterns beside the disconnected ones.")
                    .small()
                    .weak(),
            );
            ui.separator();
            if owners.is_empty() {
                ui.label(RichText::new("The model has no generated loads.").weak());
                return;
            }
            let model = &state.model;
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                egui::Grid::new("disconnect_owners").num_columns(2).striped(true).show(ui, |ui| {
                    for &o in &owners {
                        let mut on = self.chosen.contains(&o);
                        if ui.checkbox(&mut on, o.label(model)).changed() {
                            if on {
                                self.chosen.insert(o);
                            } else {
                                self.chosen.remove(&o);
                            }
                        }
                        ui.label(RichText::new(owned(model, o)).weak());
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button("All").clicked() {
                    self.chosen = owners.iter().copied().collect();
                }
                let sel: BTreeSet<LoadOwner> =
                    state.selection.load_areas.iter().map(|&a| LoadOwner::LoadArea(a)).filter(|o| owners.contains(o)).collect();
                if ui.add_enabled(!sel.is_empty(), egui::Button::new("Selected floor load areas")).clicked() {
                    self.chosen = sel;
                }
                if ui.button("None").clicked() {
                    self.chosen.clear();
                }
            });
            ui.separator();
            go = ui
                .add_enabled(!self.chosen.is_empty(), egui::Button::new(format!("Disconnect ({})", self.chosen.len())))
                .on_hover_text("One undo step")
                .clicked();
        });
        if go {
            let owners: Vec<LoadOwner> = self.chosen.iter().copied().collect();
            state.disconnect_generated(&owners);
            self.chosen.clear();
        }
        if !open {
            self.open = false;
        }
    }
}
