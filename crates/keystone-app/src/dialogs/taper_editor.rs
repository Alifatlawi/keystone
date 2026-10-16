//! The tapered (non-prismatic) part of Define › Frame sections.
//!
//! "Along the member: Tapered" turns the section into a tapered one (RFEM's
//! section distribution, SAP2000's non-prismatic section): the shape above
//! is the start (joint i), and segments follow, each to an end shape, with a
//! length (relative, or absolute in metres) and how the properties vary
//! (dimensions interpolated with exact properties, or SAP2000's rule with
//! I linear, parabolic or cubic). Presets lay out the common members:
//! haunched rafters and tapered columns. The right side shows an elevation
//! of the depth along a preview member, with a station slider whose shape
//! and properties are shown.

use super::section_drawing::dim_unit;
use super::*;

/// Common layouts (RFEM's section distributions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaperPreset {
    Linear,
    HaunchAtStart,
    HaunchAtEnd,
    HaunchesAtBothEnds,
    Saddle,
}

impl TaperPreset {
    pub(crate) const ALL: [Self; 5] = [Self::Linear, Self::HaunchAtStart, Self::HaunchAtEnd, Self::HaunchesAtBothEnds, Self::Saddle];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear (start to end)",
            Self::HaunchAtStart => "Haunch at start (10 %)",
            Self::HaunchAtEnd => "Haunch at end (10 %)",
            Self::HaunchesAtBothEnds => "Haunches at both ends (10 %)",
            Self::Saddle => "Saddle (start shape at both ends)",
        }
    }

    /// Segments from the start shape `s` with `other` the second shape.
    pub(crate) fn segments(self, s: &SectionShape, other: &SectionShape) -> Vec<TaperSegment> {
        let seg = |end: &SectionShape, length: f64| TaperSegment { length, ..TaperSegment::to(end.clone()) };
        match self {
            Self::Linear => vec![seg(other, 1.0)],
            Self::HaunchAtStart => vec![seg(other, 0.1), seg(other, 0.9)],
            Self::HaunchAtEnd => vec![seg(s, 0.9), seg(other, 0.1)],
            Self::HaunchesAtBothEnds => vec![seg(other, 0.1), seg(other, 0.8), seg(s, 0.1)],
            Self::Saddle => vec![seg(other, 0.5), seg(s, 0.5)],
        }
    }
}

/// The start shape with its depth multiplied by `f` (the first guess of a
/// taper's other end).
pub(crate) fn with_depth(shape: &SectionShape, f: f64) -> SectionShape {
    let mut s = shape.clone();
    match &mut s {
        SectionShape::Rectangle { depth, .. }
        | SectionShape::Tube { depth, .. }
        | SectionShape::ISection { depth, .. }
        | SectionShape::Channel { depth, .. }
        | SectionShape::Tee { depth, .. }
        | SectionShape::AsymmetricI { depth, .. }
        | SectionShape::DoubleChannel { depth, .. } => *depth *= f,
        SectionShape::Circle { diameter } | SectionShape::Pipe { diameter, .. } => *diameter *= f,
        SectionShape::Angle { depth, .. } | SectionShape::DoubleAngle { depth, .. } => *depth *= f,
        SectionShape::General(p) => {
            p.i33 *= f * f;
            p.area *= f;
        }
        // Not tapered (validation says so).
        SectionShape::Designed(_) => {}
    }
    s
}

/// State of the tapered part of the window.
pub(crate) struct TaperView {
    /// Station of the readout, 0..1 along the preview member.
    pub(crate) station: f64,
    /// Length of the preview member (m); `None`: the first member using the
    /// section, or 10 m.
    pub(crate) length: Option<f64>,
}

impl Default for TaperView {
    fn default() -> Self {
        Self { station: 0.5, length: None }
    }
}

const VARIATION_HELP: &str = "Dimensions: every dimension varies linearly and the properties are computed exactly at each point \
    (both ends the same kind of shape; RFEM). Properties (SAP2000): A, shear areas, J vary linearly; for I the 1st, 2nd or 3rd \
    root varies linearly: linear for a varying width, parabolic for an I-beam of varying depth (about 6 % stiff at mid-length \
    when the depth triples), cubic for a solid rectangle of varying depth.";

/// The segment editor. `others` are the model's other sections (name,
/// shape) to copy a shape from. Returns true when anything changed.
pub(crate) fn taper_fields(ui: &mut Ui, start: &SectionShape, taper: &mut Taper, others: &[(String, SectionShape)], u: &UnitSystem, naming: AxisNaming) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Preset");
        egui::ComboBox::from_id_salt("taper_preset").selected_text("Choose…").show_ui(ui, |ui| {
            for p in TaperPreset::ALL {
                if ui.selectable_label(false, p.label()).clicked() {
                    let other = taper.end_shape(start).clone();
                    let other = if &other == start { with_depth(start, 0.5) } else { other };
                    // Haunches: the other shape is the member's own, the start the haunch.
                    taper.segments = p.segments(start, &other);
                    changed = true;
                }
            }
        })
        .response
        .on_hover_text("Lay out the segments for a common member; the shape above is the start, the other shape the end of the first segment");
    });
    let n = taper.segments.len();
    let mut remove = None;
    for k in 0..n {
        ui.push_id(("taper_segment", k), |ui| {
            let seg = &mut taper.segments[k];
            egui::CollapsingHeader::new(format!("Segment {}", k + 1)).default_open(n <= 3).show(ui, |ui| {
                egui::Grid::new("seg").num_columns(2).show(ui, |ui| {
                    ui.label("Length");
                    ui.horizontal(|ui| {
                        let unit = if seg.absolute { "m" } else { "" };
                        changed |= widgets::formula_value(ui, &mut seg.length, unit, 0.01).changed();
                        egui::ComboBox::from_id_salt("len_type").selected_text(if seg.absolute { "absolute" } else { "relative" }).show_ui(ui, |ui| {
                            changed |= ui.selectable_value(&mut seg.absolute, false, "relative").changed();
                            changed |= ui.selectable_value(&mut seg.absolute, true, "absolute").changed();
                        });
                    })
                    .response
                    .on_hover_text("Absolute lengths (m) are placed first; relative ones share the rest of the clear length in proportion (SAP2000)");
                    ui.end_row();
                    ui.label("Variation").on_hover_text(VARIATION_HELP);
                    let props = matches!(seg.variation, TaperVariation::Properties { .. });
                    egui::ComboBox::from_id_salt("variation")
                        .selected_text(if props { "Properties (SAP2000)" } else { "Dimensions (exact)" })
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(!props, "Dimensions (exact)").clicked() && props {
                                seg.variation = TaperVariation::Dimensions;
                                changed = true;
                            }
                            if ui.selectable_label(props, "Properties (SAP2000)").clicked() && !props {
                                seg.variation =
                                    TaperVariation::Properties { i33: InertiaVariation::Parabolic, i22: InertiaVariation::Linear };
                                changed = true;
                            }
                        })
                        .response
                        .on_hover_text(VARIATION_HELP);
                    ui.end_row();
                    if let TaperVariation::Properties { i33, i22 } = &mut seg.variation {
                        for (label, v) in [("I33 varies", i33), ("I22 varies", i22)] {
                            ui.label(label);
                            egui::ComboBox::from_id_salt(label).selected_text(v.label()).show_ui(ui, |ui| {
                                for x in InertiaVariation::ALL {
                                    changed |= ui.selectable_value(v, x, x.label()).changed();
                                }
                            });
                            ui.end_row();
                        }
                    }
                    if k > 0 {
                        ui.label("Step at start");
                        let mut step = seg.start.is_some();
                        if ui.checkbox(&mut step, "own start shape").on_hover_text("The segment starts with a shape of its own (a step) instead of the previous segment's end").changed() {
                            seg.start = step.then(|| seg.end.clone());
                            changed = true;
                        }
                        ui.end_row();
                    }
                });
                if let Some(st) = &mut seg.start {
                    ui.label(RichText::new("Start").strong());
                    changed |= shape_editor(ui, "start", st, others, u, naming);
                }
                ui.label(RichText::new("End").strong());
                changed |= shape_editor(ui, "end", &mut seg.end, others, u, naming);
                if n > 1 && ui.button("Remove segment").clicked() {
                    remove = Some(k);
                }
            });
        });
    }
    if let Some(k) = remove {
        taper.segments.remove(k);
        if k == 0 {
            taper.segments[0].start = None;
        }
        changed = true;
    }
    if ui.button("Add segment").on_hover_text("A segment after the last one, continuing from its end").clicked() {
        let end = taper.end_shape(start).clone();
        taper.segments.push(TaperSegment::to(end));
        changed = true;
    }
    changed
}

/// Kind, dimensions and "copy from" of one shape of a segment.
fn shape_editor(ui: &mut Ui, salt: &str, shape: &mut SectionShape, others: &[(String, SectionShape)], u: &UnitSystem, naming: AxisNaming) -> bool {
    let before = shape.clone();
    egui::Grid::new(salt).num_columns(2).show(ui, |ui| {
        ui.label("Shape");
        ui.horizontal(|ui| {
            let current = shape.kind_label();
            egui::ComboBox::from_id_salt((salt, "kind")).selected_text(current).show_ui(ui, |ui| {
                for k in super::frame_sections::SHAPE_KINDS {
                    if ui.selectable_label(current == k, k).clicked() && current != k {
                        *shape = super::frame_sections::default_shape(k);
                    }
                }
            });
            if !others.is_empty() {
                egui::ComboBox::from_id_salt((salt, "copy")).selected_text("Copy from…").show_ui(ui, |ui| {
                    for (name, s) in others {
                        if ui.selectable_label(false, name).clicked() {
                            *shape = s.clone();
                        }
                    }
                });
            }
        });
        ui.end_row();
        super::frame_sections::shape_fields(ui, shape, u, naming);
    });
    *shape != before
}

/// Elevation of the depth along a member of length `length` (the joint
/// line in the middle), the segment ends and the readout station.
pub(crate) fn elevation(ui: &mut Ui, layout: &TaperLayout, station: f64, size: egui::Vec2, u: &UnitSystem) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 3.0, visuals.extreme_bg_color);
    let l = layout.length;
    let n = 120;
    let xs: Vec<f64> = (0..=n).map(|k| l * k as f64 / n as f64).collect();
    let depths: Vec<f64> = xs.iter().map(|&x| layout.outline_at(x).0).collect();
    let dmax = depths.iter().copied().fold(0.0, f64::max);
    if !(l > 0.0 && dmax > 0.0) {
        return;
    }
    let (ml, mr) = (10.0, 10.0);
    let w = rect.width() - ml - mr;
    let h = rect.height() - 26.0;
    // Depth exaggerated to fill the height: the drawing shows the shape of
    // the taper, its scale is in the labels.
    let sx = w as f64 / l;
    let sy = (h as f64 * 0.9) / dmax;
    let mid = rect.top() + 6.0 + h / 2.0;
    let to = |x: f64, y: f64| egui::pos2(rect.left() + ml + (x * sx) as f32, mid - (y * sy) as f32);
    let top: Vec<egui::Pos2> = xs.iter().zip(&depths).map(|(&x, &d)| to(x, d / 2.0)).collect();
    let bottom: Vec<egui::Pos2> = xs.iter().zip(&depths).rev().map(|(&x, &d)| to(x, -d / 2.0)).collect();
    let mut outline = top.clone();
    outline.extend(bottom);
    let fill = visuals.selection.bg_fill.gamma_multiply(0.45);
    // Fill by vertical strips (the outline need not be convex).
    for k in 0..n {
        let quad = vec![top[k], top[k + 1], to(xs[k + 1], -depths[k + 1] / 2.0), to(xs[k], -depths[k] / 2.0)];
        painter.add(egui::Shape::convex_polygon(quad, fill, egui::Stroke::NONE));
    }
    let stroke = egui::Stroke::new(1.5, visuals.strong_text_color());
    painter.add(egui::Shape::closed_line(outline, stroke));
    let weak = egui::Stroke::new(1.0, visuals.weak_text_color());
    painter.line_segment([to(0.0, 0.0), to(l, 0.0)], egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.6)));
    for b in layout.breaks() {
        let d = dmax / 2.0;
        painter.line_segment([to(b, d), to(b, -d)], weak);
    }
    let xs_station = station * l;
    let accent = visuals.selection.stroke.color;
    painter.line_segment([to(xs_station, dmax * 0.55), to(xs_station, -dmax * 0.55)], egui::Stroke::new(2.0, accent));
    let font = egui::FontId::proportional(11.0);
    let unit = dim_unit(u);
    let label = |d: f64| format!("{} {}", fmt_num(d / unit.to_si()), unit.label());
    painter.text(rect.left_bottom() + egui::vec2(ml, -4.0), egui::Align2::LEFT_BOTTOM, format!("h = {}", label(depths[0])), font.clone(), visuals.text_color());
    painter.text(rect.right_bottom() + egui::vec2(-mr, -4.0), egui::Align2::RIGHT_BOTTOM, format!("h = {}", label(depths[n])), font.clone(), visuals.text_color());
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 4.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{} m (depth not to scale)", fmt_num(l)),
        font,
        visuals.weak_text_color(),
    );
}
