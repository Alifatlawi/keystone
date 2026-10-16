//! Select › Find by label…: a joint, frame, area or floor load area by its
//! label or number (RFEM "find via number"): it is selected, the active
//! window zooms to it and an arrow marks it until the next click.

use super::*;
use keystone_core::groups::ObjectKind;

#[derive(Default)]
pub struct FindDialog {
    pub open: bool,
    /// `None`: every kind.
    pub kind: Option<ObjectKind>,
    pub text: String,
    /// Give the text field the focus when the window opens.
    focused: bool,
}

impl FindDialog {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            self.focused = false;
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Find by label").open(&mut open).resizable(false).default_width(340.0).show(ctx, |ui| self.ui(ui, state));
        self.open = open;
    }

    fn ui(&mut self, ui: &mut Ui, state: &mut State) {
        ui.label(RichText::new("Selects the object with this label (or number), zooms to it and marks it with an arrow.").weak());
        let mut find = false;
        egui::Grid::new("find_grid").num_columns(2).show(ui, |ui| {
            ui.label("Object");
            let name = |k: Option<ObjectKind>| k.map_or("Any kind", |k| k.label());
            egui::ComboBox::from_id_salt("find_kind").selected_text(name(self.kind)).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.kind, None, name(None));
                for k in ObjectKind::ALL {
                    ui.selectable_value(&mut self.kind, Some(k), name(Some(k)));
                }
            });
            ui.end_row();
            ui.label("Label");
            let r = ui.add(egui::TextEdit::singleline(&mut self.text).hint_text("e.g. 12, B3, C12").desired_width(160.0));
            if !self.focused {
                r.request_focus();
                self.focused = true;
            }
            find |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
        });
        ui.separator();
        ui.horizontal(|ui| {
            find |= ui.add_enabled(!self.text.trim().is_empty(), egui::Button::new("Find")).clicked();
            if ui.button("Close").clicked() {
                self.open = false;
            }
        });
        if find && !self.text.trim().is_empty() {
            state.find_and_show(self.kind, &self.text);
        }
        if !state.find_marker.is_empty() {
            ui.label(RichText::new(&state.status).weak());
        }
    }
}
