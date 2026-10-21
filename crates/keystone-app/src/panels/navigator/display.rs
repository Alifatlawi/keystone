//! The Display tab: what the model windows draw and how objects are coloured.

use super::*;

pub(crate) fn heading(ui: &mut Ui, text: &str) {
    crate::theme::section_heading(ui, text);
}

fn swatch(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(2), color);
        ui.label(RichText::new(text).size(11.5));
    });
}

fn unpack(c: u32) -> Color32 {
    let [r, g, b, _] = c.to_le_bytes();
    Color32::from_rgb(r, g, b)
}

pub(crate) fn display_tab(ui: &mut Ui, s: &mut State) {
    let d = &mut s.display;
    heading(ui, "Objects");
    ui.checkbox(&mut d.show_joints, "Joints");
    ui.checkbox(&mut d.show_frames, "Frames");
    ui.checkbox(&mut d.show_areas, "Areas");
    ui.checkbox(&mut d.show_supports, "Supports");
    ui.checkbox(&mut d.local_axes, "Frame local axes");

    heading(ui, "Labels");
    ui.checkbox(&mut d.joint_labels, "Joint labels");
    ui.checkbox(&mut d.frame_labels, "Frame and area labels");
    ui.checkbox(&mut d.section_labels, "Section names");

    heading(ui, "Load display");
    let current = d.loads.and_then(|p| s.session.model.patterns.get(p)).map_or("None".to_string(), |p| p.name.clone());
    egui::ComboBox::from_id_salt("nav_loads").selected_text(current).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut d.loads, None, "None");
        for (id, p) in s.session.model.patterns.iter() {
            ui.selectable_value(&mut d.loads, Some(id), &p.name);
        }
    });

    heading(ui, "Colours");
    ui.radio_value(&mut d.color_mode, ColorMode::Section, "By section");
    ui.radio_value(&mut d.color_mode, ColorMode::Material, "By material");
    ui.radio_value(&mut d.color_mode, ColorMode::ObjectType, "By object type");
    ui.radio_value(&mut d.color_mode, ColorMode::Group, "By group")
        .on_hover_text("Each object in the colour of its group (Define › Groups…); objects in several groups take the first ticked group of the list");
    ui.add_space(2.0);
    if d.color_mode == ColorMode::Group {
        group_legend(ui, s);
        return display_rest(ui, s);
    }
    let d = &mut s.display;
    let m = &s.session.model;
    match d.color_mode {
        ColorMode::Section => {
            let solid = s.gpu && s.display_mode == DisplayMode::Extruded;
            for (id, x) in m.sections.iter() {
                let c = if solid { unpack(mesh_builder::section_color(id)) } else { crate::viewport::section_color(id) };
                swatch(ui, c, &x.name);
            }
            for (id, x) in m.shell_sections.iter() {
                let c = if solid { unpack(mesh_builder::shell_color(id)) } else { crate::viewport::shell_color(id) };
                swatch(ui, c, &x.name);
            }
        }
        ColorMode::Material => {
            for (id, x) in m.materials.iter() {
                swatch(ui, unpack(mesh_builder::material_color(id)), &x.name);
            }
        }
        ColorMode::ObjectType => {
            for t in ObjectType::ALL {
                swatch(ui, unpack(t.color()), t.label());
            }
        }
        ColorMode::Group => {}
    }
    display_rest(ui, s);
}

/// The legend of "colour by group": every group with its colour, a tick to
/// leave it out, and the colour of the objects in no ticked group.
pub(crate) fn group_legend(ui: &mut Ui, s: &mut State) {
    if s.model.groups.is_empty() {
        ui.label(RichText::new("The model has no groups: every object is grey. Define › Groups… creates them.").weak());
        return;
    }
    let groups: Vec<(GroupId, String, [u8; 3], usize)> = s.model.groups.iter().map(|(id, g)| (id, g.name.clone(), g.color, g.objects.len())).collect();
    for (id, name, color, n) in groups {
        ui.horizontal(|ui| {
            let mut on = !s.display.uncoloured_groups.contains(&id);
            let c = Color32::from_rgb(color[0], color[1], color[2]);
            if ui.checkbox(&mut on, "").on_hover_text("Colour the objects of this group").changed() {
                if on {
                    s.display.uncoloured_groups.remove(&id);
                } else {
                    s.display.uncoloured_groups.insert(id);
                }
            }
            let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(2), if on { c } else { c.gamma_multiply(0.3) });
            ui.label(RichText::new(format!("{name}  ({n})")).size(11.5));
        });
    }
    swatch(ui, unpack(mesh_builder::UNGROUPED), "In no ticked group");
    ui.horizontal(|ui| {
        if ui.small_button("All").clicked() {
            s.display.uncoloured_groups.clear();
        }
        if ui.small_button("None").clicked() {
            s.display.uncoloured_groups = s.model.groups.ids().collect();
        }
    });
}

fn display_rest(ui: &mut Ui, s: &mut State) {
    heading(ui, "Hidden objects");
    if s.visibility.is_empty() {
        ui.label(RichText::new("Nothing hidden in the active window. Right-click a tree entry to hide objects or show only some.").weak());
    } else {
        let (j, f, a) = s.visibility.hidden_counts();
        ui.label(format!("{j} joint(s), {f} frame(s), {a} area(s) hidden in the active window"));
        if ui.button("Show all objects").clicked() {
            show_all(s);
        }
    }

    heading(ui, "Projection");
    ui.checkbox(&mut s.camera.perspective, "Perspective (active window)");
    ui.checkbox(&mut s.view_cube, "View cube (3D windows)").on_hover_text("The cube in the top-right corner of 3D windows: click a side, edge or corner to look from there, drag it to rotate");
}
