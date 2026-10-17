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
    /// Find in the analysis mesh instead (`kind` is then ignored).
    pub mesh: Option<crate::selection::MeshFind>,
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
            let shown = match self.mesh {
                Some(m) => m.label(),
                None => name(self.kind),
            };
            egui::ComboBox::from_id_salt("find_kind").selected_text(shown).show_ui(ui, |ui| {
                for k in std::iter::once(None).chain(ObjectKind::ALL.into_iter().map(Some)) {
                    if ui.selectable_label(self.mesh.is_none() && self.kind == k, name(k)).clicked() {
                        self.kind = k;
                        self.mesh = None;
                    }
                }
                ui.separator();
                for m in crate::selection::MeshFind::ALL {
                    if ui.selectable_label(self.mesh == Some(m), m.label()).on_hover_text("By number in the analysis mesh of the meshed areas (made when the model is analysed; numbers change when the mesh is made again)").clicked() {
                        self.mesh = Some(m);
                    }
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
            match self.mesh {
                Some(m) => {
                    state.find_mesh_object(m, &self.text);
                }
                None => {
                    state.find_and_show(self.kind, &self.text);
                }
            }
        }
        if !state.find_marker.is_empty() || state.find_mesh.is_some() {
            ui.label(RichText::new(&state.status).weak());
        }
    }
}
