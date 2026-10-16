//! Cross-section drawing in true proportions with its dimensions, and the
//! readable units section windows use (the display units of section
//! dimensions and properties: mm, cm², cm^4 or in, in², in^4).

use eframe::egui::{self, Color32, Pos2, Stroke, Ui, Vec2};
use keystone_core::units::LengthUnit;
use keystone_core::{Quantity, SectionShape, UnitSystem};

/// Unit of section dimensions: the display unit of section dimensions
/// (mm with metric model units, in otherwise, unless chosen in Options ›
/// Units and decimals).
pub(crate) fn dim_unit(u: &UnitSystem) -> LengthUnit {
    u.section_unit()
}

/// A section dimension (m) in the dimension unit with its decimals, without the unit.
pub(crate) fn dim(v: f64, u: &UnitSystem) -> String {
    u.format(Quantity::SectionDimension, v)
}

/// Units for section properties, from the display units: section
/// dimensions for lengths (radii of gyration), the section property unit
/// for areas, moduli and second moments (cm², cm³, cm^4 or in², in³,
/// in^4), and the mass per length.
pub(crate) struct PropertyUnits {
    pub units: UnitSystem,
    pub us: bool,
}

impl PropertyUnits {
    pub fn new(u: &UnitSystem) -> Self {
        Self { units: *u, us: !u.is_metric() }
    }

    fn quantity(power: i32) -> Quantity {
        match power {
            1 => Quantity::SectionDimension,
            2 => Quantity::SectionArea,
            3 => Quantity::SectionModulus,
            6 => Quantity::WarpingConstant,
            _ => Quantity::Inertia,
        }
    }

    /// A property value (SI) in its unit with the unit's decimals, without the unit.
    pub fn num(&self, v: f64, power: i32) -> String {
        self.units.format(Self::quantity(power), v)
    }

    /// A property value with its unit.
    pub fn show(&self, v: f64, power: i32) -> String {
        self.units.format_with_unit(Self::quantity(power), v)
    }

    /// Mass per length (kg/m) in kg/m or lb/ft.
    pub fn mass(&self, kg_per_m: f64) -> String {
        if self.us {
            format!("{:.2} lb/ft", kg_per_m / (0.453_592_37 / 0.3048))
        } else {
            format!("{:.2} kg/m", kg_per_m)
        }
    }
}

/// A labelled thickness or radius: drawn as a leader from `at` (bounding-box
/// coordinates: height from the bottom, distance from the left, m) to its text.
struct Callout {
    at: [f64; 2],
    text: String,
}

/// Callouts for the plate thicknesses and radii of a shape.
fn callouts(shape: &SectionShape, u: &UnitSystem) -> Vec<Callout> {
    let du = dim_unit(u).label();
    let c = |at: [f64; 2], name: &str, v: f64| Callout { at, text: format!("{name} = {} {du}", dim(v, u)) };
    let mut out = Vec::new();
    match *shape {
        SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
            out.push(c([d - tf / 2.0, b], "tf", tf));
            out.push(c([d / 2.0, (b + tw) / 2.0], "tw", tw));
            if r > 0.0 {
                out.push(c([tf + 0.3 * r, (b + tw) / 2.0 + 0.3 * r], "r", r));
            }
        }
        SectionShape::AsymmetricI {
            depth: d,
            top_flange_width: bt,
            top_flange_thickness: tt,
            bottom_flange_width: bb,
            bottom_flange_thickness: tb,
            web_thickness: tw,
        } => {
            let w = bt.max(bb);
            out.push(Callout { at: [d - tt / 2.0, (w + bt) / 2.0], text: format!("top {} × {} {du}", dim(bt, u), dim(tt, u)) });
            out.push(c([d / 2.0, (w + tw) / 2.0], "tw", tw));
            out.push(Callout { at: [tb / 2.0, (w + bb) / 2.0], text: format!("bottom {} × {} {du}", dim(bb, u), dim(tb, u)) });
        }
        SectionShape::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
            out.push(c([d - tf / 2.0, b], "tf", tf));
            out.push(c([d / 2.0, tw], "tw", tw));
            if r > 0.0 {
                out.push(c([tf + 0.3 * r, tw + 0.3 * r], "r", r));
            }
        }
        SectionShape::DoubleChannel {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
            separation: s,
            root_radius: r,
        } => {
            out.push(c([d - tf / 2.0, 2.0 * b + s], "tf", tf));
            out.push(c([d / 2.0, b + s + tw], "tw", tw));
            out.push(c([0.75 * d, b + s / 2.0], "s", s));
            if r > 0.0 {
                out.push(c([tf + 0.3 * r, b + s + tw + 0.3 * r], "r", r));
            }
        }
        SectionShape::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
            out.push(c([d - tf / 2.0, b], "tf", tf));
            out.push(c([(d - tf) / 2.0, (b + tw) / 2.0], "tw", tw));
            if r > 0.0 {
                out.push(c([d - tf - 0.3 * r, (b + tw) / 2.0 + 0.3 * r], "r", r));
            }
        }
        SectionShape::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
            out.push(c([d / 2.0, tw], "t (vertical)", tw));
            out.push(c([tf / 2.0, b], "t (horizontal)", tf));
            if r > 0.0 {
                out.push(c([tf + 0.3 * r, tw + 0.3 * r], "r", r));
            }
        }
        SectionShape::DoubleAngle {
            depth: d,
            width: b,
            flange_thickness: tf,
            web_thickness: tw,
            separation: s,
            root_radius: r,
        } => {
            out.push(c([d - tf / 2.0, 2.0 * b + s], "t (outstanding)", tf));
            out.push(c([d / 2.0, b + s + tw], "t (back)", tw));
            out.push(c([0.3 * d, b + s / 2.0], "s", s));
            if r > 0.0 {
                out.push(c([d - tf - 0.3 * r, b + s + tw + 0.3 * r], "r", r));
            }
        }
        SectionShape::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw, corner_radius: ro } => {
            if tf == tw {
                out.push(c([d / 2.0, b - tw / 2.0], "t", tw));
            } else {
                out.push(c([d - tf / 2.0, b / 2.0], "tf", tf));
                out.push(c([d / 2.0, b - tw / 2.0], "tw", tw));
            }
            if ro > 0.0 {
                out.push(c([d - 0.3 * ro, b - 0.3 * ro], "ro", ro));
            }
        }
        SectionShape::Pipe { diameter: dd, thickness: t } => out.push(c([dd / 2.0, dd - t / 2.0], "t", t)),
        SectionShape::Rectangle { .. } | SectionShape::Circle { .. } | SectionShape::General(_) | SectionShape::Designed(_) => {}
    }
    out
}

/// The loops of a profile grouped into regions: each counter-clockwise
/// loop with the clockwise loops (holes) that follow it.
pub(crate) fn loop_groups(loops: &[Vec<[f64; 2]>]) -> Vec<Vec<Vec<[f64; 2]>>> {
    let mut groups: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    for l in loops {
        if keystone_core::SectionProfile::loop_area(l) > 0.0 || groups.is_empty() {
            groups.push(vec![l.clone()]);
        } else if let Some(g) = groups.last_mut() {
            g.push(l.clone());
        }
    }
    groups
}

/// Draws `shape` in true proportions in a `size` area: the filled outline,
/// the local axes through the centroid (2 up, 3 to the right), the shear
/// centre when it is elsewhere, and with `dimensions` the overall depth and
/// width as dimension lines and the plate thicknesses and radii as callouts.
pub(crate) fn section_drawing(ui: &mut Ui, shape: &SectionShape, size: Vec2, u: &UnitSystem, dimensions: bool) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 3.0, visuals.extreme_bg_color);
    painter.rect_stroke(rect, 3.0, visuals.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    let prof = shape.profile_with_segments(48);
    let (lo, hi) = prof.bounds();
    let (height, width) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(height > 0.0 && width > 0.0) {
        return;
    }
    // Margins: depth dimension on the left, width below, callouts on the right.
    let callouts = if dimensions { callouts(shape, u) } else { Vec::new() };
    let font = egui::FontId::proportional(11.0);
    let text_color = visuals.text_color();
    let dim_color = visuals.weak_text_color();
    let callout_w = callouts
        .iter()
        .map(|c| painter.layout_no_wrap(c.text.clone(), font.clone(), text_color).size().x)
        .fold(0.0f32, f32::max);
    let (ml, mb, mt) = if dimensions { (40.0, 36.0, 24.0) } else { (8.0, 8.0, 18.0) };
    let mr = if callouts.is_empty() { 14.0 } else { callout_w + 26.0 };
    let avail = egui::vec2((rect.width() - ml - mr).max(20.0), (rect.height() - mt - mb).max(20.0));
    let scale = (avail.x as f64 / width).min(avail.y as f64 / height);
    let drawn = egui::vec2((width * scale) as f32, (height * scale) as f32);
    let origin = Pos2::new(rect.left() + ml + (avail.x - drawn.x) / 2.0, rect.top() + mt + (avail.y - drawn.y) / 2.0 + drawn.y);
    // Bounding-box coordinates (height from the bottom, distance from the left) to screen.
    let bb = |p: [f64; 2]| Pos2::new(origin.x + (p[1] * scale) as f32, origin.y - (p[0] * scale) as f32);
    // Profile coordinates (centred on the centroid) to screen.
    let to_screen = |p: [f64; 2]| bb([p[0] - lo[0], p[1] - lo[1]]);

    // Fill: triangulate each counter-clockwise loop with the clockwise loops
    // that follow it (its holes), as the 3D view does.
    let fill = visuals.selection.bg_fill.gamma_multiply(0.45);
    let groups = loop_groups(&prof.loops);
    for g in &groups {
        let tris = keystone_render::mesh_builder::triangulate(g);
        let pts: Vec<[f64; 2]> = g.iter().flatten().copied().collect();
        let mut mesh = egui::Mesh::default();
        for p in &pts {
            mesh.colored_vertex(to_screen(*p), fill);
        }
        for t in tris {
            mesh.add_triangle(t[0], t[1], t[2]);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    let outline = Stroke::new(1.5, visuals.strong_text_color());
    for l in &prof.loops {
        painter.add(egui::Shape::closed_line(l.iter().map(|&p| to_screen(p)).collect(), outline));
    }

    // Local axes through the centroid, and the shear centre.
    let axis = Stroke::new(1.0, Color32::from_rgb(200, 90, 60).gamma_multiply(0.8));
    let c = to_screen([0.0, 0.0]);
    let (left, right) = (to_screen([0.0, lo[1]]).x - 8.0, to_screen([0.0, hi[1]]).x + 8.0);
    let (bottom, top) = (to_screen([lo[0], 0.0]).y + 8.0, to_screen([hi[0], 0.0]).y - 8.0);
    painter.extend(egui::Shape::dashed_line(&[Pos2::new(left, c.y), Pos2::new(right, c.y)], axis, 6.0, 3.0));
    painter.extend(egui::Shape::dashed_line(&[Pos2::new(c.x, bottom), Pos2::new(c.x, top)], axis, 6.0, 3.0));
    painter.text(Pos2::new(right + 2.0, c.y), egui::Align2::LEFT_CENTER, "3", font.clone(), axis.color);
    painter.text(Pos2::new(c.x + 3.0, top - 1.0), egui::Align2::LEFT_BOTTOM, "2", font.clone(), axis.color);
    painter.circle_stroke(c, 3.0, axis);
    let sc = shape.shear_centre();
    if (sc[0].abs() + sc[1].abs()) * scale > 2.0 {
        let s = to_screen(sc);
        painter.line_segment([s - egui::vec2(4.0, 4.0), s + egui::vec2(4.0, 4.0)], axis);
        painter.line_segment([s - egui::vec2(4.0, -4.0), s + egui::vec2(4.0, -4.0)], axis);
        painter.text(s + egui::vec2(5.0, 2.0), egui::Align2::LEFT_TOP, "S", font.clone(), axis.color);
    }
    if !dimensions {
        return;
    }

    // Overall dimensions with extension lines and arrows.
    let dim_stroke = Stroke::new(1.0, dim_color);
    let arrow = |p: Pos2, dir: Vec2| {
        let n = egui::vec2(-dir.y, dir.x);
        painter.add(egui::Shape::convex_polygon(vec![p, p - dir * 6.0 + n * 2.5, p - dir * 6.0 - n * 2.5], dim_color, Stroke::NONE));
    };
    let du = dim_unit(u).label();
    let (h_text, b_text) = match shape {
        SectionShape::Circle { diameter } | SectionShape::Pipe { diameter, .. } => {
            (String::new(), format!("D = {} {du}", dim(*diameter, u)))
        }
        SectionShape::General(_) => (String::new(), "equivalent rectangle (General section)".to_string()),
        _ => (format!("h = {} {du}", dim(height, u)), format!("b = {} {du}", dim(width, u))),
    };
    // Width, below.
    let (x0, x1, yb) = (bb([0.0, 0.0]).x, bb([0.0, width]).x, origin.y + 16.0);
    if !matches!(shape, SectionShape::General(_)) {
        painter.line_segment([Pos2::new(x0, origin.y + 3.0), Pos2::new(x0, yb + 4.0)], dim_stroke);
        painter.line_segment([Pos2::new(x1, origin.y + 3.0), Pos2::new(x1, yb + 4.0)], dim_stroke);
        painter.line_segment([Pos2::new(x0, yb), Pos2::new(x1, yb)], dim_stroke);
        arrow(Pos2::new(x0, yb), egui::vec2(-1.0, 0.0));
        arrow(Pos2::new(x1, yb), egui::vec2(1.0, 0.0));
    }
    painter.text(Pos2::new((x0 + x1) / 2.0, yb + 2.0), egui::Align2::CENTER_TOP, b_text, font.clone(), text_color);
    // Depth, on the left.
    if !h_text.is_empty() {
        let (y0, y1, xl) = (origin.y, bb([height, 0.0]).y, origin.x - 16.0);
        painter.line_segment([Pos2::new(origin.x - 3.0, y0), Pos2::new(xl - 4.0, y0)], dim_stroke);
        painter.line_segment([Pos2::new(origin.x - 3.0, y1), Pos2::new(xl - 4.0, y1)], dim_stroke);
        painter.line_segment([Pos2::new(xl, y0), Pos2::new(xl, y1)], dim_stroke);
        arrow(Pos2::new(xl, y0), egui::vec2(0.0, 1.0));
        arrow(Pos2::new(xl, y1), egui::vec2(0.0, -1.0));
        let galley = painter.layout_no_wrap(h_text, font.clone(), text_color);
        let pos = Pos2::new(xl - 3.0 - galley.size().y, (y0 + y1) / 2.0 + galley.size().x / 2.0);
        painter.add(egui::epaint::TextShape::new(pos, galley, text_color).with_angle(-std::f32::consts::FRAC_PI_2));
    }
    // Callouts on the right, top to bottom, at least a line apart.
    let mut items: Vec<(Pos2, String)> = callouts.into_iter().map(|c| (bb(c.at), c.text)).collect();
    items.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    let x_text = rect.right() - mr + 18.0;
    let mut next_y = rect.top() + 8.0;
    for (at, text) in items {
        let y = at.y.max(next_y).min(rect.bottom() - 8.0);
        next_y = y + 14.0;
        painter.line_segment([at, Pos2::new(x_text - 4.0, y)], Stroke::new(0.8, dim_color));
        painter.circle_filled(at, 1.8, dim_color);
        painter.text(Pos2::new(x_text, y), egui::Align2::LEFT_CENTER, text, font.clone(), text_color);
    }
}
