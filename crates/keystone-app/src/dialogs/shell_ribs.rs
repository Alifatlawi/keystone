//! The rib part of Define › Shell sections: slab type (solid, ribbed,
//! waffle, hollow block), rib geometry, a drawing of one module and the
//! values the analysis uses.

use super::*;
use eframe::egui::{Color32, Pos2, Stroke, pos2, vec2};

/// The slab types offered in the window (solid, then the rib kinds).
const TYPES: [Option<RibKind>; 4] = [None, Some(RibKind::OneWay), Some(RibKind::Waffle), Some(RibKind::HollowBlock)];

fn type_label(k: Option<RibKind>) -> &'static str {
    k.map_or("Solid", RibKind::label)
}

/// Typical starting geometry for a kind (topping, ribs).
fn defaults(kind: RibKind) -> (f64, RibbedSlab) {
    match kind {
        RibKind::OneWay => (0.07, RibbedSlab::one_way(0.25, 0.12, 0.5)),
        RibKind::Waffle => (0.08, RibbedSlab::waffle(0.3, 0.15, 0.8)),
        RibKind::HollowBlock => (0.07, RibbedSlab::hollow_block(0.2, 0.12, 0.52, 1.0e3)),
    }
}

/// The slab type row of the section grid; switching type starts from
/// typical dimensions (the topping keeps a thickness below 150 mm).
pub(super) fn type_row(ui: &mut Ui, d: &mut ShellSection) {
    ui.label("Slab type");
    let current = d.ribs.map(|r| r.kind);
    let mut chosen = current;
    egui::ComboBox::from_id_salt("shell_slab_type").selected_text(type_label(current)).width(260.0).show_ui(ui, |ui| {
        for k in TYPES {
            ui.selectable_value(&mut chosen, k, type_label(k));
        }
    });
    if chosen != current {
        d.ribs = match (chosen, d.ribs) {
            (None, _) => None,
            // Between rib kinds keep the geometry the user typed.
            (Some(k), Some(r)) => {
                let (_, def) = defaults(k);
                Some(RibbedSlab {
                    kind: k,
                    spacing_2: if k == RibKind::Waffle { r.spacing } else { 0.0 },
                    block_weight: if k == RibKind::HollowBlock { def.block_weight } else { 0.0 },
                    ..r
                })
            }
            (Some(k), None) => {
                let (topping, def) = defaults(k);
                if d.thickness > 0.15 {
                    d.thickness = topping;
                }
                Some(def)
            }
        };
    }
    ui.end_row();
}

/// The rib rows of the section grid (nothing for a solid section).
pub(super) fn rib_rows(ui: &mut Ui, d: &mut ShellSection, u: &UnitSystem) {
    let Some(r) = &mut d.ribs else { return };
    let q = Quantity::SectionDimension;
    widgets::quantity_row(ui, "Rib depth below topping", &mut r.rib_depth, q, u);
    widgets::quantity_row(ui, "Rib width at top", &mut r.width_top, q, u);
    widgets::quantity_row(ui, "Rib width at bottom", &mut r.width_bottom, q, u);
    if r.is_waffle() {
        widgets::quantity_row(ui, "Spacing of ribs along 1", &mut r.spacing, q, u);
        if r.spacing_2 == 0.0 {
            r.spacing_2 = r.spacing;
        }
        widgets::quantity_row(ui, "Spacing of ribs along 2", &mut r.spacing_2, q, u);
    } else {
        widgets::quantity_row(ui, "Rib spacing (centres)", &mut r.spacing, q, u);
    }
    if r.kind == RibKind::HollowBlock {
        ui.label("Block weight per area");
        widgets::quantity(ui, &mut r.block_weight, Quantity::Pressure, u)
            .on_hover_text("Weight of the blocks per unit area of slab: weight of one block ÷ (rib spacing × block length).");
        ui.end_row();
    }
    ui.label("Ribs along");
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut r.angle).range(-180.0..=180.0).speed(1.0).suffix("°"))
            .on_hover_text("Angle of rib direction 1 from the area's local 1 axis (global X for floors), counter-clockwise about local 3.");
        if ui.selectable_label(r.angle == 0.0, "local 1").clicked() {
            r.angle = 0.0;
        }
        if ui.selectable_label(r.angle == 90.0, "local 2").clicked() {
            r.angle = 90.0;
        }
    });
    ui.end_row();
}

/// Below the grid: the drawing of one module, the values the analysis uses
/// and the code conditions for treating the ribs as a plate.
pub(super) fn summary(ui: &mut Ui, d: &ShellSection, material: Option<&Material>, u: &UnitSystem) {
    let Some(r) = &d.ribs else { return };
    if let Err(e) = r.validate(d.thickness) {
        ui.colored_label(ui.visuals().warn_fg_color, e);
        return;
    }
    paint_module(ui, d.thickness, r);
    let len = |v: f64| u.format_with_unit(Quantity::SectionDimension, v);
    let t = r.t_section(d.thickness, false);
    ui.label(format!(
        "Overall depth {}; one rib with {} of topping: I = {}; same bending stiffness as a solid slab {} thick.",
        len(r.depth(d.thickness)),
        len(r.spacing),
        u.format_with_unit(Quantity::Inertia, t.inertia),
        len(r.equivalent_bending_thickness(d.thickness)),
    ));
    if let Some(m) = material {
        let k = r.stiffness(d.thickness, m.e, m.nu);
        let ratio = k.bending[1][1] / k.bending[0][0];
        ui.label(
            RichText::new(format!(
                "Orthotropic plate: bending stiffness across / along the ribs {:.2}; concrete per m² of slab as a solid thickness {}.",
                ratio,
                u.format_with_unit(Quantity::Length, r.concrete_per_area(d.thickness))
            ))
            .weak(),
        );
    }
    let notes = r.code_notes(d.thickness);
    if notes.is_empty() {
        ui.label(RichText::new("Within the EN 1992-1-1 5.3.1(6) and ACI 318-19 9.8.1 limits for analysis as a plate.").weak());
    } else {
        for n in notes {
            ui.colored_label(ui.visuals().warn_fg_color, n);
        }
    }
    if r.kind == RibKind::OneWay || r.kind == RibKind::HollowBlock {
        ui.label(RichText::new("Transverse (distribution) ribs are not part of the section; model them as beams if needed.").small().weak());
    }
}

/// One and a half modules of the section, to scale, with the topping and
/// the ribs (and blocks between them for a hollow-block slab).
fn paint_module(ui: &mut Ui, hf: f64, r: &RibbedSlab) {
    let (w_px, h_px) = (300.0, 90.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w_px, h_px), egui::Sense::hover());
    let width = 2.0 * r.spacing;
    let depth = hf + r.rib_depth;
    let scale = ((w_px - 20.0) / width as f32).min((h_px - 20.0) / depth as f32);
    let origin = pos2(rect.center().x - 0.5 * width as f32 * scale, rect.center().y - 0.5 * depth as f32 * scale);
    let at = |x: f64, z: f64| -> Pos2 { pos2(origin.x + x as f32 * scale, origin.y + z as f32 * scale) };
    let painter = ui.painter_at(rect);
    let fill = ui.visuals().widgets.inactive.bg_fill;
    let line = Stroke::new(1.0, ui.visuals().text_color());
    // Blocks between the ribs (drawn first, behind).
    if r.kind == RibKind::HollowBlock {
        let block = Color32::from_rgba_unmultiplied(190, 120, 90, 90);
        for k in -1..2 {
            let x0 = ((k as f64 + 0.5) * r.spacing + 0.5 * r.width_top).max(0.0);
            let x1 = ((k as f64 + 1.5) * r.spacing - 0.5 * r.width_top).min(width);
            if x1 > x0 {
                painter.rect_filled(egui::Rect::from_min_max(at(x0, hf), at(x1, depth)), 0.0, block);
            }
        }
    }
    // The concrete outline: topping and trapezoidal ribs at 0.5·s and 1.5·s.
    let mut outline = vec![at(0.0, 0.0), at(width, 0.0), at(width, hf)];
    for k in (0..2).rev() {
        let c = (k as f64 + 0.5) * r.spacing;
        outline.extend([at(c + 0.5 * r.width_top, hf), at(c + 0.5 * r.width_bottom, depth), at(c - 0.5 * r.width_bottom, depth), at(c - 0.5 * r.width_top, hf)]);
    }
    outline.push(at(0.0, hf));
    painter.add(egui::Shape::convex_polygon(vec![at(0.0, 0.0), at(width, 0.0), at(width, hf), at(0.0, hf)], fill, Stroke::NONE));
    for k in 0..2 {
        let c = (k as f64 + 0.5) * r.spacing;
        painter.add(egui::Shape::convex_polygon(
            vec![at(c - 0.5 * r.width_top, hf), at(c + 0.5 * r.width_top, hf), at(c + 0.5 * r.width_bottom, depth), at(c - 0.5 * r.width_bottom, depth)],
            fill,
            Stroke::NONE,
        ));
    }
    painter.add(egui::Shape::closed_line(outline, line));
    // Spacing dimension between the rib centres.
    let y = rect.bottom() - 4.0;
    let (a, b) = (at(0.5 * r.spacing, depth).x, at(1.5 * r.spacing, depth).x);
    let dim = Stroke::new(1.0, ui.visuals().weak_text_color());
    painter.line_segment([pos2(a, y), pos2(b, y)], dim);
    for x in [a, b] {
        painter.line_segment([pos2(x, y - 3.0), pos2(x, y + 3.0)], dim);
    }
}
