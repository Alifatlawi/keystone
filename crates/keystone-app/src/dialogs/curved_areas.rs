//! Areas with curved edges: Edit › Edit areas › Curved edges… (an arc of a
//! given radius on any edge of the selected area) and Draw › Circular area…
//! (a disc of four quarter-circle edges). Areas with curved edges are meshed
//! for the analysis; the mesh follows the arcs.

use super::*;
use keystone_session::openings::EdgeShape;

/// One edge in the window: straight or an arc of a radius, bulging out of
/// the area or into it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct EdgeRow {
    arc: bool,
    radius: f64,
    outward: bool,
}

/// Edit › Edit areas › Curved edges…: the edges of the selected area.
#[derive(Default)]
pub struct CurvedEdgesDialog {
    pub open: bool,
    area: Option<AreaId>,
    rows: Vec<EdgeRow>,
}

impl CurvedEdgesDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.area = None;
    }

    /// The rows of area `id` as the model has them.
    fn load(&mut self, m: &Model, id: AreaId) {
        self.area = Some(id);
        let pts = m.area_points(id);
        let n = pts.len();
        let normal = keystone_core::polygon::PolygonPlane::of_polygon(&pts).map_or([0.0, 0.0, 1.0], |p| p.n);
        self.rows = (0..n)
            .map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % n]);
                let len = keystone_core::distance(a, b);
                match m.areas[id].curve(k).and_then(|c| c.arc(a, b).map(|arc| (c, arc))) {
                    Some((c, arc)) => {
                        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                        let out = [d[1] * normal[2] - d[2] * normal[1], d[2] * normal[0] - d[0] * normal[2], d[0] * normal[1] - d[1] * normal[0]];
                        let outward = out[0] * c.rise[0] + out[1] * c.rise[1] + out[2] * c.rise[2] > 0.0;
                        EdgeRow { arc: true, radius: arc.radius, outward }
                    }
                    None => EdgeRow { arc: false, radius: len, outward: true },
                }
            })
            .collect();
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let selected = state.selection.areas.iter().copied().find(|&a| state.model.areas.contains(a));
        if selected != self.area || self.area.is_some_and(|a| self.rows.len() != state.model.areas.get(a).map_or(0, |x| x.joints.len())) {
            match selected {
                Some(id) => self.load(&state.model, id),
                None => {
                    self.area = None;
                    self.rows.clear();
                }
            }
        }
        let units = state.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Curved edges").open(&mut open).default_width(460.0).show(ctx, |ui| {
            let m = &state.model;
            match self.area {
                None => {
                    ui.label("Select an area: its edges are listed here.");
                }
                Some(id) => {
                    ui.label(format!("Edges of area {} (from each corner to the next).", m.areas[id].name));
                    ui.add_space(4.0);
                    let pts = m.area_points(id);
                    let n = pts.len();
                    egui::Grid::new("curved_edges_grid").num_columns(4).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
                        ui.label(RichText::new("Edge").strong());
                        ui.label(RichText::new("Shape").strong());
                        ui.label(RichText::new("Radius").strong());
                        ui.label(RichText::new("Bulges").strong());
                        ui.end_row();
                        for (k, row) in self.rows.iter_mut().enumerate() {
                            let (ja, jb) = (m.areas[id].joints[k], m.areas[id].joints[(k + 1) % n]);
                            let len = keystone_core::distance(pts[k], pts[(k + 1) % n]);
                            ui.label(format!("{}: joints {} – {} ({})", k + 1, m.joints.name_of(ja), m.joints.name_of(jb), units.format_with_unit(Quantity::Length, len)));
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut row.arc, false, "Straight");
                                ui.radio_value(&mut row.arc, true, "Arc");
                            });
                            ui.add_enabled_ui(row.arc, |ui| {
                                widgets::quantity(ui, &mut row.radius, Quantity::Length, &units);
                            });
                            ui.add_enabled_ui(row.arc, |ui| {
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut row.outward, true, "out");
                                    ui.radio_value(&mut row.outward, false, "in");
                                });
                            });
                            ui.end_row();
                        }
                    });
                    ui.label(
                        RichText::new(
                            "An arc runs through the edge's two corners (the shorter arc of that radius, at least half the edge). \
                             The area is meshed for the analysis and the mesh follows the arc (segments of at most 5°, finer when the element size asks).",
                        )
                        .small()
                        .weak(),
                    );
                }
            }
            match widgets::action_footer(ui, self.area.is_none().then_some("Select an area first")) {
                Some(widgets::Footer::Ok) => {
                    apply = true;
                    self.open = false;
                }
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => self.open = false,
                None => {}
            }
        });
        if let (true, Some(id)) = (apply, self.area) {
            let edges: Vec<EdgeShape> = self
                .rows
                .iter()
                .map(|r| if r.arc { EdgeShape::Arc { radius: r.radius, outward: r.outward, segments: Default::default() } } else { EdgeShape::Straight })
                .collect();
            let r = state.session.set_area_edges(id, &edges);
            state.apply(r);
        }
        if !open {
            self.open = false;
        }
    }
}

/// Draw › Circular area…: a disc of four quarter-circle edges.
pub struct CircularAreaDialog {
    pub open: bool,
    centre: [f64; 3],
    radius: f64,
    /// 0: horizontal (XY), 1: vertical XZ, 2: vertical YZ.
    plane: usize,
}

impl Default for CircularAreaDialog {
    fn default() -> Self {
        Self { open: false, centre: [0.0; 3], radius: 3.0, plane: 0 }
    }
}

const PLANES: [&str; 3] = ["Horizontal (X-Y)", "Vertical (X-Z)", "Vertical (Y-Z)"];

impl CircularAreaDialog {
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let units = state.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Circular area").open(&mut open).default_width(360.0).show(ctx, |ui| {
            egui::Grid::new("circular_area_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                for (k, name) in ["Centre X", "Centre Y", "Centre Z"].into_iter().enumerate() {
                    widgets::quantity_row(ui, name, &mut self.centre[k], Quantity::Length, &units);
                }
                widgets::quantity_row(ui, "Radius", &mut self.radius, Quantity::Length, &units);
                ui.label("Plane");
                egui::ComboBox::from_id_salt("circular_area_plane").selected_text(PLANES[self.plane]).show_ui(ui, |ui| {
                    for (k, p) in PLANES.iter().enumerate() {
                        ui.selectable_value(&mut self.plane, k, *p);
                    }
                });
                ui.end_row();
                ui.label("Shell section");
                let mut chosen = state.active_shell_section;
                let shown = chosen.and_then(|s| state.model.shell_sections.get(s)).map_or("(none)", |s| s.name.as_str());
                egui::ComboBox::from_id_salt("circular_area_section").selected_text(shown).show_ui(ui, |ui| {
                    for (id, s) in state.model.shell_sections.iter() {
                        ui.selectable_value(&mut chosen, Some(id), &s.name);
                    }
                });
                state.active_shell_section = chosen;
                ui.end_row();
            });
            ui.label(RichText::new("Four corners on the circle joined by quarter-circle edges; the area gets the automatic mesh.").small().weak());
            let blocked = state.active_shell_section.is_none().then_some("Define a shell section first");
            match widgets::action_footer(ui, blocked) {
                Some(widgets::Footer::Ok) => {
                    apply = true;
                    self.open = false;
                }
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => self.open = false,
                None => {}
            }
        });
        if let (true, Some(section)) = (apply, state.active_shell_section) {
            let (e1, e2) = match self.plane {
                0 => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                1 => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                _ => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            };
            let r = state.session.add_circular_area(self.centre, self.radius, e1, e2, section);
            state.apply(r);
        }
        if !open {
            self.open = false;
        }
    }
}
