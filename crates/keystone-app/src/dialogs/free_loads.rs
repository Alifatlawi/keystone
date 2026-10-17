//! Assign › Free loads…: loads not attached to objects (RFEM 6 free
//! loads). One tab per shape: concentrated, line, rectangular, circular and
//! polygon. The load is drawn in a global plane (XY, YZ or XZ) and projected
//! along the plane's normal onto the selected areas, or onto every area it
//! hits (optionally only between two levels along the projection axis).
//! Surface loads are uniform or vary linearly along the plane's first or
//! second axis (circles also radially); line loads vary from one end to the
//! other. Values are per unit of the load plane (projected) or of the
//! surface's true area or length. The window lists the pattern's free loads
//! with a delete button each; "Apply & Next" adds the load and keeps the
//! window open; every change is one undo step.
//!
//! A rectangle can be turned in its plane (about its centre, right-hand
//! rule about the projection axis); a concentrated load can be a moment
//! about a global axis or the surface normal; the selected floor load
//! areas can take the load too (carried to their beams).

use super::*;
use eframe::egui::{Align2, Color32, FontId, Pos2, Stroke, pos2, vec2};

/// The shape tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FreeTab {
    Point,
    Line,
    Rectangle,
    Circle,
    Polygon,
}

impl FreeTab {
    const ALL: [FreeTab; 5] = [Self::Point, Self::Line, Self::Rectangle, Self::Circle, Self::Polygon];

    fn label(self) -> &'static str {
        match self {
            Self::Point => "Concentrated",
            Self::Line => "Line",
            Self::Rectangle => "Rectangular",
            Self::Circle => "Circular",
            Self::Polygon => "Polygon",
        }
    }
}

/// How a surface load varies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Variation {
    Uniform,
    /// Linear along the plane's first axis (u), from its smallest to its largest u.
    AlongU,
    /// Linear along the plane's second axis (v).
    AlongV,
    Radial,
}

/// The free load window's state.
pub(crate) struct FreeForm {
    pub(crate) pattern: Option<PatternId>,
    pub(crate) tab: FreeTab,
    pub(crate) plane: FreePlane,
    pub(crate) direction: LoadDirection,
    pub(crate) projected: bool,
    /// Coordinates in the plane (m): point / line start / rectangle corner / centre.
    pub(crate) a: [f64; 2],
    /// Line end / opposite rectangle corner.
    pub(crate) b: [f64; 2],
    pub(crate) radius: f64,
    /// Polygon corners "u v; u v; …" in display length units.
    pub(crate) polygon: String,
    pub(crate) force: f64,
    pub(crate) values: [f64; 2],
    pub(crate) variation: Variation,
    /// Load only the selected areas (else every area the projection hits).
    pub(crate) selected_only: bool,
    /// Rectangles: rotation in the plane (degrees).
    pub(crate) rotation: f64,
    /// Concentrated loads: a moment about `moment_axis` instead of a force.
    pub(crate) moment: bool,
    pub(crate) moment_axis: LoadDirection,
    pub(crate) limit: bool,
    pub(crate) range: [f64; 2],
    pub(crate) comment: String,
    /// The user coordinate system of the plane, the coordinates and X, Y, Z
    /// (`None`: global).
    pub(crate) system: Option<String>,
    status: String,
}

impl FreeForm {
    pub(crate) fn new(state: &State) -> Self {
        let pattern = state.display.loads.filter(|p| state.model.patterns.contains(*p)).or_else(|| state.model.patterns.first_id());
        let mut f = Self {
            pattern,
            tab: FreeTab::Rectangle,
            plane: FreePlane::XY,
            direction: LoadDirection::Gravity,
            projected: true,
            a: [0.0, 0.0],
            b: [1.0, 1.0],
            radius: 0.5,
            polygon: "0 0; 2 0; 1 1.5".into(),
            force: 10.0e3,
            values: [5.0e3, 5.0e3],
            variation: Variation::Uniform,
            selected_only: !state.selection.areas.is_empty() || !state.selection.load_areas.is_empty(),
            rotation: 0.0,
            moment: false,
            moment_axis: LoadDirection::GlobalX,
            limit: false,
            range: [0.0, 0.0],
            comment: String::new(),
            system: None,
            status: String::new(),
        };
        f.coordinates_from_selection(state);
        f
    }

    /// Coordinates from the selection: the middle third of the selected
    /// areas' extent (or a selected joint for points and line starts).
    fn coordinates_from_selection(&mut self, state: &State) {
        let m = &state.model;
        // Plane coordinates in the load's coordinate system.
        let frame = FreeFrame { plane: self.plane, system: m.load_axes(self.system.as_deref()) };
        let pts: Vec<[f64; 3]> = state.selection.areas.iter().filter(|a| m.areas.contains(**a)).flat_map(|&a| m.area_points(a)).collect();
        if let Some(j) = state.selection.joints.iter().find_map(|&j| m.joints.get(j)) {
            self.a = frame.to2(j.position);
        }
        if pts.is_empty() {
            return;
        }
        let q: Vec<[f64; 2]> = pts.iter().map(|&p| frame.to2(p)).collect();
        let lo = [q.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), q.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min)];
        let hi = [q.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max), q.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max)];
        let third = |k: usize, t: f64| lo[k] + (hi[k] - lo[k]) * t;
        if state.selection.joints.is_empty() {
            self.a = [third(0, 1.0 / 3.0), third(1, 1.0 / 3.0)];
        }
        self.b = [third(0, 2.0 / 3.0), third(1, 2.0 / 3.0)];
        self.radius = ((hi[0] - lo[0]).min(hi[1] - lo[1]) / 6.0).max(0.05);
        let (w0, w1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| (a.min(frame.w_of(p)), b.max(frame.w_of(p))));
        self.range = [w0, w1];
    }

    fn polygon_points(&self, units: &UnitSystem) -> Result<Vec<[f64; 2]>, String> {
        let mut pts = Vec::new();
        for part in self.polygon.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            // In order (widgets::parse_list sorts).
            let v = part
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|t| !t.is_empty())
                .map(|t| t.parse::<f64>().map(|x| units.from_display(Quantity::Length, x)).map_err(|_| format!("'{t}' is not a number")))
                .collect::<Result<Vec<f64>, String>>()?;
            if v.len() != 2 {
                return Err(format!("'{part}': each corner is two coordinates"));
            }
            pts.push([v[0], v[1]]);
        }
        Ok(pts)
    }

    /// The free load to add (pattern and areas set from the form and the
    /// selection), or why it cannot be made.
    pub(crate) fn load(&self, selected: &std::collections::BTreeSet<AreaId>, units: &UnitSystem) -> Result<FreeLoad, String> {
        self.load_on(selected, &std::collections::BTreeSet::new(), units)
    }

    /// [`FreeForm::load`] with the selected floor load areas as targets too.
    pub(crate) fn load_on(
        &self,
        selected: &std::collections::BTreeSet<AreaId>,
        load_areas: &std::collections::BTreeSet<LoadAreaId>,
        units: &UnitSystem,
    ) -> Result<FreeLoad, String> {
        let pattern = self.pattern.ok_or("choose a load pattern")?;
        let shape = match self.tab {
            FreeTab::Point => FreeShape::Point { at: self.a },
            FreeTab::Line => FreeShape::Line { from: self.a, to: self.b },
            FreeTab::Rectangle => FreeShape::Rectangle { from: self.a, to: self.b },
            FreeTab::Circle => FreeShape::Circle { centre: self.a, radius: self.radius },
            FreeTab::Polygon => FreeShape::Polygon { points: self.polygon_points(units)? },
        };
        let values = match self.tab {
            FreeTab::Point => [self.force, 0.0],
            FreeTab::Line => self.values,
            _ if self.variation == Variation::Uniform => [self.values[0], self.values[0]],
            _ => self.values,
        };
        let moment = self.moment && self.tab == FreeTab::Point;
        let mut l = FreeLoad::new(pattern, self.plane, shape, values, if moment { self.moment_axis } else { self.direction });
        l.moment = moment;
        if self.tab == FreeTab::Rectangle {
            l.rotation = self.rotation;
        }
        if self.tab != FreeTab::Point && self.tab != FreeTab::Line {
            let (lo, hi) = l.bounds();
            l.variation = match self.variation {
                Variation::Uniform => FreeVariation::Uniform,
                Variation::AlongU => FreeVariation::Linear { from: lo, to: [hi[0], lo[1]] },
                Variation::AlongV => FreeVariation::Linear { from: lo, to: [lo[0], hi[1]] },
                Variation::Radial => FreeVariation::Radial,
            };
        }
        l.projected = self.projected && self.tab != FreeTab::Point;
        if self.selected_only {
            if selected.is_empty() && load_areas.is_empty() {
                return Err("select the areas or floor load areas to load, or load every area the projection hits".into());
            }
            l.areas = selected.iter().copied().collect();
            l.load_areas = load_areas.iter().copied().collect();
        }
        if self.limit {
            l.range = Some([self.range[0].min(self.range[1]), self.range[0].max(self.range[1])]);
        }
        l.comment = self.comment.trim().to_string();
        l.system = self.system.clone();
        match l.problem() {
            Some(p) => Err(p),
            None => Ok(l),
        }
    }
}

/// One line describing a free load (type, value, plane), for lists.
pub(crate) fn summary(l: &FreeLoad, u: &UnitSystem) -> String {
    let q = match l.shape {
        FreeShape::Point { .. } if l.is_moment() => Quantity::Moment,
        FreeShape::Point { .. } => Quantity::Force,
        FreeShape::Line { .. } => Quantity::ForcePerLength,
        _ => Quantity::Pressure,
    };
    let fmt = |v: f64| format!("{} {}", u.format(q, v), q.label(u));
    let value = match (&l.shape, l.variation) {
        (FreeShape::Point { .. }, _) => fmt(l.values[0]),
        (FreeShape::Line { .. }, _) | (_, FreeVariation::Linear { .. } | FreeVariation::Radial) if l.values[0] != l.values[1] => {
            format!("{} … {}", fmt(l.values[0]), fmt(l.values[1]))
        }
        _ => fmt(l.values[0]),
    };
    let on = match (l.areas.len(), l.load_areas.len()) {
        (0, 0) => "all areas hit".to_string(),
        (a, 0) => format!("{a} area(s)"),
        (0, b) => format!("{b} floor load area(s)"),
        (a, b) => format!("{a} area(s), {b} floor load area(s)"),
    };
    let proj = if l.projected { ", projected" } else { "" };
    let proj = if l.rotation != 0.0 { format!("{proj}, turned {}°", crate::util::fmt_num(l.rotation)) } else { proj.to_string() };
    let note = if l.comment.is_empty() { String::new() } else { format!(" — {}", l.comment) };
    let system = l.system.as_deref().map_or(String::new(), |s| format!(" of {s}"));
    format!("{}: {value}, {}, plane {}{system}{proj}, {on}{note}", l.type_label(), l.direction.label_in(l.system.as_deref()), ["XY", "YZ", "XZ"][FreePlane::ALL.iter().position(|&p| p == l.plane).unwrap_or(0)])
}

fn coordinate_row(ui: &mut Ui, label: &str, p: &mut [f64; 2], names: [&str; 3], units: &UnitSystem) {
    ui.label(label);
    ui.horizontal(|ui| {
        for k in 0..2 {
            ui.label(names[k]);
            widgets::quantity(ui, &mut p[k], Quantity::Length, units);
        }
    });
    ui.end_row();
}

/// Shows the window; false when it was closed.
pub(crate) fn show(form: &mut FreeForm, ctx: &Context, state: &mut State) -> bool {
    let units = state.units();
    let selected = state.selection.areas.clone();
    let selected_load_areas = state.selection.load_areas.clone();
    let load = form.load_on(&selected, &selected_load_areas, &units);
    let mut open = true;
    let (mut apply, mut close) = (false, false);
    let mut delete: Option<usize> = None;
    crate::util::dialog(ctx, "Free loads").open(&mut open).default_width(500.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Load pattern");
            widgets::pick(ui, ("free_loads", "pattern"), &mut form.pattern, &state.model.patterns);
        });
        ui.horizontal(|ui| {
            for t in FreeTab::ALL {
                ui.selectable_value(&mut form.tab, t, t.label());
            }
        });
        ui.separator();
        sketch(ui, form, &units);
        let names = form.plane.axis_names();
        egui::Grid::new("free_load_values").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            let m = &state.model;
            if !m.grid.systems.is_empty() || !m.grid.coordinate_systems.is_empty() || form.system.is_some() {
                ui.label("Coordinate system");
                let before = form.system.clone();
                super::coord_systems::system_combo(ui, "free_load_system", &mut form.system, m)
                    .on_hover_text("The load plane, its coordinates, the acting range and X, Y, Z are those of this system (gravity stays global −Z)");
                if form.system != before {
                    form.coordinates_from_selection(state);
                }
                ui.end_row();
            }
            ui.label("Load plane");
            egui::ComboBox::from_id_salt("free_plane").selected_text(form.plane.label()).show_ui(ui, |ui| {
                for p in FreePlane::ALL {
                    ui.selectable_value(&mut form.plane, p, p.label());
                }
            });
            ui.end_row();
            let naming = crate::terms::naming(&state.model);
            if form.tab == FreeTab::Point {
                ui.label("Load type");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut form.moment, false, "force");
                    ui.radio_value(&mut form.moment, true, "moment");
                });
                ui.end_row();
            }
            if form.tab == FreeTab::Point && form.moment {
                ui.label("About axis");
                egui::ComboBox::from_id_salt("free_moment_axis").selected_text(direction_label(naming, form.moment_axis)).show_ui(ui, |ui| {
                    for d in FREE_MOMENT_AXES {
                        ui.selectable_value(&mut form.moment_axis, d, direction_label(naming, d));
                    }
                });
                ui.end_row();
            } else {
                ui.label("Direction");
                egui::ComboBox::from_id_salt("free_dir").selected_text(direction_label(naming, form.direction)).show_ui(ui, |ui| {
                    for d in FREE_DIRECTIONS {
                        ui.selectable_value(&mut form.direction, d, direction_label(naming, d));
                    }
                });
                ui.end_row();
            }
            match form.tab {
                FreeTab::Point => coordinate_row(ui, "Point", &mut form.a, names, &units),
                FreeTab::Line => {
                    coordinate_row(ui, "From", &mut form.a, names, &units);
                    coordinate_row(ui, "To", &mut form.b, names, &units);
                }
                FreeTab::Rectangle => {
                    coordinate_row(ui, "Corner 1", &mut form.a, names, &units);
                    coordinate_row(ui, "Corner 2", &mut form.b, names, &units);
                    ui.label(format!("Rotation about {}", names[2]));
                    ui.add(egui::DragValue::new(&mut form.rotation).speed(1.0).range(-360.0..=360.0).suffix("°"))
                        .on_hover_text(format!("Turns the rectangle in its plane about its centre; positive by the right-hand rule about +{}", names[2]));
                    ui.end_row();
                }
                FreeTab::Circle => {
                    coordinate_row(ui, "Centre", &mut form.a, names, &units);
                    widgets::quantity_row(ui, "Radius", &mut form.radius, Quantity::Length, &units);
                }
                FreeTab::Polygon => {
                    ui.label("Corners");
                    ui.add(egui::TextEdit::singleline(&mut form.polygon).desired_width(260.0))
                        .on_hover_text(format!("{} {} of each corner, corners separated by ';' (e.g. 0 0; 4 0; 4 3)", names[0], names[1]));
                    ui.end_row();
                }
            }
            match form.tab {
                FreeTab::Point if form.moment => {
                    widgets::quantity_row(ui, "Moment M", &mut form.force, Quantity::Moment, &units);
                }
                FreeTab::Point => {
                    widgets::quantity_row(ui, "Force P", &mut form.force, Quantity::Force, &units);
                }
                FreeTab::Line => {
                    widgets::quantity_row(ui, "p at start", &mut form.values[0], Quantity::ForcePerLength, &units);
                    widgets::quantity_row(ui, "p at end", &mut form.values[1], Quantity::ForcePerLength, &units);
                }
                tab => {
                    ui.label("Distribution");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut form.variation, Variation::Uniform, "uniform");
                        ui.radio_value(&mut form.variation, Variation::AlongU, format!("linear in {}", names[0]));
                        ui.radio_value(&mut form.variation, Variation::AlongV, format!("linear in {}", names[1]));
                        if tab == FreeTab::Circle {
                            ui.radio_value(&mut form.variation, Variation::Radial, "centre to rim");
                        } else if form.variation == Variation::Radial {
                            form.variation = Variation::Uniform;
                        }
                    });
                    ui.end_row();
                    if form.variation == Variation::Uniform {
                        widgets::quantity_row(ui, "Load p", &mut form.values[0], Quantity::Pressure, &units);
                    } else {
                        let (a, b) = match form.variation {
                            Variation::Radial => ("p at the centre".to_string(), "p at the rim".to_string()),
                            Variation::AlongU => (format!("p at smallest {}", names[0]), format!("p at largest {}", names[0])),
                            _ => (format!("p at smallest {}", names[1]), format!("p at largest {}", names[1])),
                        };
                        widgets::quantity_row(ui, &a, &mut form.values[0], Quantity::Pressure, &units);
                        widgets::quantity_row(ui, &b, &mut form.values[1], Quantity::Pressure, &units);
                    }
                }
            }
            if form.tab != FreeTab::Point {
                ui.label(if form.tab == FreeTab::Line { "Length" } else { "Area" });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut form.projected, true, "of the load plane (projected)");
                    ui.radio_value(&mut form.projected, false, "true, on the surface").on_hover_text(
                        "Per unit of the loaded surface's own area (or length along it): on a roof at α the load per plan area is the value / cos α. Snow is per plan area; self weight and roofing per true area.",
                    );
                });
                ui.end_row();
            }
            ui.label("Acts on");
            ui.vertical(|ui| {
                let text = if selected_load_areas.is_empty() {
                    format!("the selected areas ({})", selected.len())
                } else {
                    format!("the selected areas ({}) and floor load areas ({})", selected.len(), selected_load_areas.len())
                };
                ui.radio_value(&mut form.selected_only, true, text)
                    .on_hover_text("Floor load areas carry the load to their beams by their own distribution (one-way, two-way or tributary); a moment cannot act on them");
                ui.radio_value(&mut form.selected_only, false, "every area the projection hits");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut form.limit, format!("only between {} =", names[2]));
                    ui.add_enabled_ui(form.limit, |ui| {
                        widgets::quantity(ui, &mut form.range[0], Quantity::Length, &units);
                        ui.label("and");
                        widgets::quantity(ui, &mut form.range[1], Quantity::Length, &units);
                    });
                })
                .response
                .on_hover_text("Leave out areas outside this range along the projection axis (one floor of several stacked ones)");
            });
            ui.end_row();
            ui.label("Comment");
            ui.add(egui::TextEdit::singleline(&mut form.comment).desired_width(220.0).hint_text("e.g. crane wheel"));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("Coordinates from the selection").on_hover_text("The middle third of the selected areas (a selected joint for a point or a line's start)").clicked() {
                form.coordinates_from_selection(state);
            }
        });
        ui.label(
            RichText::new(
                "The load is projected along the plane's normal onto the areas and shared to the analysis mesh by the element shape functions; parts off the areas are not applied (the analysis says how much).",
            )
            .small()
            .weak(),
        );
        if let Err(e) = &load {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        // The pattern's free loads.
        if let Some(p) = form.pattern {
            let list: Vec<(usize, String)> =
                state.model.free_loads.iter().enumerate().filter(|(_, l)| l.pattern == p).map(|(k, l)| (k, summary(l, &units))).collect();
            if !list.is_empty() {
                ui.separator();
                ui.label(format!("Free loads in {}", state.model.patterns.name_of(p)));
                egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                    for (k, text) in list {
                        ui.horizontal(|ui| {
                            if ui.small_button("Delete").clicked() {
                                delete = Some(k);
                            }
                            ui.label(RichText::new(format!("{}. {text}", k + 1)).small());
                        });
                    }
                });
            }
        }
        ui.separator();
        if !form.status.is_empty() {
            ui.label(RichText::new(&form.status).small().weak());
        }
        // The load dialogs' footer: OK, Cancel, Apply & Next (RFEM's order).
        let min = egui::vec2(64.0, 0.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(load.is_ok(), egui::Button::new("OK").min_size(min)).on_hover_text("Add this load and close").clicked() {
                apply = true;
                close = true;
            }
            if ui.add(egui::Button::new("Cancel").min_size(min)).on_hover_text("Close without adding").clicked() {
                close = true;
            }
            if ui.add_enabled(load.is_ok(), egui::Button::new("Apply & Next").min_size(min)).on_hover_text("Add this load and keep the window open for the next one").clicked() {
                apply = true;
            }
        });
    });
    if let Some(k) = delete {
        state.edit("Deleted free load", |m| {
            if k < m.free_loads.len() {
                m.free_loads.remove(k);
            }
        });
        form.status = format!("Deleted free load {}.", k + 1);
    }
    if apply {
        if let Ok(l) = load {
            let pattern = l.pattern;
            let text = summary(&l, &units);
            state.edit("Added free load", |m| m.free_loads.push(l));
            state.display.loads = Some(pattern);
            form.status = format!("Added {text}.");
        }
    }
    open && !close
}

/// A direction in the project's naming (surface local axes: 3 = z, the normal).
fn direction_label(naming: AxisNaming, d: LoadDirection) -> String {
    match d {
        LoadDirection::Local3 => format!("Normal to the surface (local {})", naming.local_axis(3)),
        d => crate::terms::area_direction(naming, d),
    }
}

/// The load's shape in its plane, with the plane's axes.
fn sketch(ui: &mut Ui, f: &FreeForm, units: &UnitSystem) {
    let size = vec2(ui.available_width().clamp(300.0, 460.0), 130.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    let ink = ui.visuals().text_color();
    let col = if ui.visuals().dark_mode { Color32::from_rgb(255, 150, 90) } else { Color32::from_rgb(196, 70, 30) };
    let font = FontId::proportional(11.0);
    let names = f.plane.axis_names();
    // Axes in the lower left corner.
    let o = pos2(rect.left() + 16.0, rect.bottom() - 14.0);
    p.arrow(o, vec2(26.0, 0.0), Stroke::new(1.0, ink));
    p.arrow(o, vec2(0.0, -26.0), Stroke::new(1.0, ink));
    p.text(o + vec2(30.0, 0.0), Align2::LEFT_CENTER, names[0], font.clone(), ink);
    p.text(o + vec2(0.0, -30.0), Align2::CENTER_BOTTOM, names[1], font.clone(), ink);
    let Ok(l) = f.load(&std::collections::BTreeSet::from([AreaId(0)]), units) else { return };
    let (lo, hi) = l.bounds();
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
    let inner = rect.shrink2(vec2(60.0, 22.0));
    let scale = (inner.width().min(inner.height()) as f64 / span) as f32;
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let to = |q: [f64; 2]| inner.center() + vec2(((q[0] - centre[0]) as f32) * scale, -((q[1] - centre[1]) as f32) * scale);
    let stroke = Stroke::new(1.6, col);
    match &l.shape {
        FreeShape::Point { at } if l.is_moment() => {
            let c = to(*at);
            p.circle_filled(c, 3.0, col);
            super::loads::moment_arrow(&p, c, 14.0, l.values[0] >= 0.0, stroke);
            p.text(c + vec2(18.0, 4.0), Align2::LEFT_TOP, format!("M = {} {}", units.format(Quantity::Moment, l.values[0]), Quantity::Moment.label(units)), font, col);
        }
        FreeShape::Point { at } => {
            let c = to(*at);
            p.circle_filled(c, 3.0, col);
            p.arrow(c + vec2(-16.0, -22.0), vec2(14.0, 19.0), stroke);
            p.text(c + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("P = {} {}", units.format(Quantity::Force, l.values[0]), Quantity::Force.label(units)), font, col);
        }
        FreeShape::Line { from, to: end } => {
            let (a, b) = (to(*from), to(*end));
            p.line_segment([a, b], Stroke::new(2.4, col));
            p.text(a + vec2(-4.0, 4.0), Align2::RIGHT_TOP, units.format(Quantity::ForcePerLength, l.values[0]), font.clone(), col);
            p.text(b + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, format!("{} {}", units.format(Quantity::ForcePerLength, l.values[1]), Quantity::ForcePerLength.label(units)), font, col);
        }
        _ => {
            let pts: Vec<Pos2> = l.outline().into_iter().map(to).collect();
            let mut closed = pts.clone();
            closed.push(pts[0]);
            p.add(egui::Shape::line(closed, stroke));
            // Hatching by the value: denser marks where the load is larger.
            let peak = l.values[0].abs().max(l.values[1].abs()).max(f64::MIN_POSITIVE);
            for i in 0..=8 {
                for j in 0..=8 {
                    let q = [lo[0] + (hi[0] - lo[0]) * i as f64 / 8.0, lo[1] + (hi[1] - lo[1]) * j as f64 / 8.0];
                    let outline = l.outline();
                    if !keystone_core::polygon::inside(q, &outline) {
                        continue;
                    }
                    let r = 1.0 + 2.5 * (l.value_at(q).abs() / peak) as f32;
                    p.circle_filled(to(q), r, col.gamma_multiply(0.7));
                }
            }
            let text = if l.variation.is_uniform() {
                format!("p = {} {}", units.format(Quantity::Pressure, l.values[0]), Quantity::Pressure.label(units))
            } else {
                format!("p = {} … {} {}", units.format(Quantity::Pressure, l.values[0]), units.format(Quantity::Pressure, l.values[1]), Quantity::Pressure.label(units))
            };
            p.text(pos2(rect.right() - 6.0, rect.top() + 4.0), Align2::RIGHT_TOP, text, font, col);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn form() -> FreeForm {
        FreeForm {
            pattern: Some(PatternId(0)),
            tab: FreeTab::Rectangle,
            plane: FreePlane::XY,
            direction: LoadDirection::Gravity,
            projected: true,
            a: [1.0, 1.0],
            b: [3.0, 2.0],
            radius: 0.5,
            polygon: "0 0; 2 0; 1 1.5".into(),
            force: 10.0e3,
            values: [2.0e3, 4.0e3],
            variation: Variation::AlongU,
            selected_only: true,
            rotation: 0.0,
            moment: false,
            moment_axis: LoadDirection::GlobalX,
            limit: false,
            range: [0.0, 0.0],
            comment: "drift".into(),
            system: None,
            status: String::new(),
        }
    }

    #[test]
    fn free_loads_from_the_form() {
        let u = UnitSystem::default();
        let sel = BTreeSet::from([AreaId(3)]);
        let l = form().load(&sel, &u).unwrap();
        assert_eq!(l.shape, FreeShape::Rectangle { from: [1.0, 1.0], to: [3.0, 2.0] });
        assert_eq!(l.variation, FreeVariation::Linear { from: [1.0, 1.0], to: [3.0, 1.0] });
        assert_eq!(l.areas, vec![AreaId(3)]);
        assert!(l.projected && l.comment == "drift");
        assert!((l.nominal_total() - 6.0e3).abs() < 1e-9);
        // Without selected areas the load needs "every area".
        assert!(form().load(&BTreeSet::new(), &u).is_err());
        let mut f = form();
        f.selected_only = false;
        f.limit = true;
        f.range = [4.0, 2.0];
        let l = f.load(&BTreeSet::new(), &u).unwrap();
        assert!(l.areas.is_empty() && l.range == Some([2.0, 4.0]));
        // Polygon corners in display units (mm here).
        let mut f = form();
        f.tab = FreeTab::Polygon;
        f.variation = Variation::Uniform;
        let mm = UnitSystem { length: keystone_core::units::LengthUnit::Mm, ..UnitSystem::default() };
        f.polygon = "0 0; 2000 0; 1000 1500".into();
        let l = f.load(&sel, &mm).unwrap();
        assert_eq!(l.shape, FreeShape::Polygon { points: vec![[0.0, 0.0], [2.0, 0.0], [1.0, 1.5]] });
        assert_eq!(l.values, [2.0e3, 2.0e3]);
        f.polygon = "0 0; 1 1".into();
        assert!(f.load(&sel, &u).is_err(), "two corners are no polygon");
        // A point load: the force, never projected; summary text.
        let mut f = form();
        f.tab = FreeTab::Point;
        let l = f.load(&sel, &u).unwrap();
        assert!(!l.projected && l.values[0] == 10.0e3);
        assert!(summary(&l, &u).starts_with("Free concentrated"), "{}", summary(&l, &u));
        // A moment about global Z; a turned rectangle; a load on floor load areas only.
        f.moment = true;
        f.moment_axis = LoadDirection::GlobalZ;
        let l = f.load(&sel, &u).unwrap();
        assert!(l.is_moment() && l.direction == LoadDirection::GlobalZ);
        assert!(summary(&l, &u).starts_with("Free concentrated moment"), "{}", summary(&l, &u));
        let mut f = form();
        f.rotation = 30.0;
        let las = BTreeSet::from([LoadAreaId(2)]);
        let l = f.load_on(&BTreeSet::new(), &las, &u).unwrap();
        assert!(l.rotation == 30.0 && l.areas.is_empty() && l.load_areas == vec![LoadAreaId(2)] && !l.acts_on_areas());
        assert!(summary(&l, &u).contains("1 floor load area(s)") && summary(&l, &u).contains("turned 30°"), "{}", summary(&l, &u));
    }

    /// Adding through the window's edit path and analysing: Σ reactions =
    /// the load (app state without a GPU).
    #[test]
    fn added_free_load_is_analysed() {
        let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
        let (p, case) = m.add_pattern_with_case("FREE", PatternType::Live, 0.0);
        let mut state = State::new(m);
        let mut f = form();
        f.pattern = Some(p);
        f.selected_only = false;
        f.variation = Variation::Uniform;
        let l = f.load(&BTreeSet::new(), &state.units()).unwrap();
        state.edit("Added free load", |m| m.free_loads.push(l));
        assert_eq!(state.model.free_loads.len(), 1);
        let r = keystone_solver::analyze(&state.model).unwrap();
        let keystone_solver::CaseResult::Static(s) = &r.cases[&case] else { panic!() };
        // 2 × 1 m at 2 kPa.
        assert!((s.base_reaction[2] - 2.0e3 * 2.0).abs() < 1e-6, "{:?}", s.base_reaction);
    }
}
