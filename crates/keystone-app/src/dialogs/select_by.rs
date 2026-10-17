//! Select › By group…, By coordinate range / 3D box…, In plane…, By label…
//! and By property…: one window with a page per way of selecting. Each page
//! builds a one-condition rule (see `keystone_core::groups::rules`), shows how
//! many objects it matches and selects, adds or deselects them.

use super::*;
use super::groups::{select, show_only};
use crate::drawing::WorkPlaneMode;
use keystone_core::groups::{Condition, Join, ObjectKind, ObjectSet, RuleCondition, SelectionRule};
use keystone_session::SelectMode;
use std::collections::BTreeSet;

/// The pages of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectBy {
    #[default]
    Group,
    Coordinates,
    Plane,
    Label,
    Property,
}

impl SelectBy {
    pub const ALL: [SelectBy; 5] = [SelectBy::Group, SelectBy::Coordinates, SelectBy::Plane, SelectBy::Label, SelectBy::Property];

    pub fn label(self) -> &'static str {
        match self {
            SelectBy::Group => "Group",
            SelectBy::Coordinates => "Coordinates",
            SelectBy::Plane => "Plane",
            SelectBy::Label => "Label",
            SelectBy::Property => "Property",
        }
    }
}

/// The property of the Property page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Section(SectionId),
    ShellSection(ShellSectionId),
    Material(MaterialId),
}

pub struct SelectByDialog {
    pub open: bool,
    pub page: SelectBy,
    /// Joints, frames, areas, floor load areas.
    pub kinds: [bool; 4],
    pub groups: BTreeSet<GroupId>,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    /// The box takes objects with any point inside (else every point).
    pub touching: bool,
    box_set: bool,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub tolerance: f64,
    pub label: String,
    pub property: Option<Property>,
    /// Model revision, rule and its matches of the last evaluation.
    cache: Option<(u64, SelectionRule, ObjectSet)>,
}

impl Default for SelectByDialog {
    fn default() -> Self {
        Self {
            open: false,
            page: SelectBy::Group,
            kinds: [true, true, true, true],
            groups: BTreeSet::new(),
            lo: [0.0; 3],
            hi: [0.0; 3],
            touching: false,
            box_set: false,
            point: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            tolerance: 0.0,
            label: String::new(),
            property: None,
            cache: None,
        }
    }
}

impl SelectByDialog {
    /// Opens the window at `page`.
    pub fn open_at(&mut self, state: &State, page: SelectBy) {
        self.open = true;
        self.page = page;
        if page == SelectBy::Coordinates && !self.box_set {
            self.box_to(state.model.bounds());
        }
        if page == SelectBy::Plane && self.joints_plane(state).is_some() {
            self.plane_from_joints(state);
        }
    }

    fn box_to(&mut self, (lo, hi): ([f64; 3], [f64; 3])) {
        self.lo = lo;
        self.hi = hi;
        self.box_set = true;
    }

    fn kinds(&self) -> Vec<ObjectKind> {
        ObjectKind::ALL.iter().zip(self.kinds).filter(|(_, on)| *on).map(|(k, _)| *k).collect()
    }

    /// The rule of the current page, or `None` when the page is not filled in.
    pub fn rule(&self) -> Option<SelectionRule> {
        let kinds = self.kinds();
        let one = |c: Condition| Some(SelectionRule::one(&kinds, c));
        match self.page {
            SelectBy::Group => {
                if self.groups.is_empty() {
                    return None;
                }
                let conditions = self
                    .groups
                    .iter()
                    .map(|&g| RuleCondition { join: Join::Or, negate: false, test: Condition::InGroup(g) })
                    .collect();
                Some(SelectionRule::new("", &kinds, conditions))
            }
            SelectBy::Coordinates => one(Condition::InBox { min: self.lo, max: self.hi, touching: self.touching }),
            SelectBy::Plane => one(Condition::InPlane { point: self.point, normal: self.normal, tolerance: self.tolerance }),
            SelectBy::Label => (!self.label.trim().is_empty()).then(|| SelectionRule::one(&kinds, Condition::Label(self.label.clone()))),
            SelectBy::Property => one(match self.property? {
                Property::Section(s) => Condition::Section(s),
                Property::ShellSection(s) => Condition::ShellSection(s),
                Property::Material(m) => Condition::Material(m),
            }),
        }
    }

    /// The objects the current page matches (cached per model revision).
    pub fn matches(&mut self, state: &State) -> Option<ObjectSet> {
        let rule = self.rule()?;
        let rev = state.model_rev;
        if let Some((r, cached_rule, set)) = &self.cache {
            if *r == rev && *cached_rule == rule {
                return Some(set.clone());
            }
        }
        let set = state.session.evaluate_rule(&rule);
        self.cache = Some((rev, rule, set.clone()));
        Some(set)
    }

    /// Plane through the three selected joints, if exactly three are selected
    /// and they are not in line.
    fn joints_plane(&self, state: &State) -> Option<([f64; 3], [f64; 3])> {
        let pts: Vec<[f64; 3]> = state.selection.joints.iter().filter_map(|&j| state.model.joints.get(j)).map(|j| j.position).collect();
        if pts.len() != 3 {
            return None;
        }
        let (a, b, c) = (pts[0], pts[1], pts[2]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        (len > 1e-12).then(|| (a, [n[0] / len, n[1] / len, n[2] / len]))
    }

    fn plane_from_joints(&mut self, state: &State) {
        if let Some((p, n)) = self.joints_plane(state) {
            self.point = p;
            self.normal = n;
        }
    }

    /// The work plane of 3D windows as point and normal (`None` for the automatic one).
    fn work_plane(state: &State) -> Option<([f64; 3], [f64; 3])> {
        let axis = |k: usize, v: f64| {
            let mut p = [0.0; 3];
            let mut n = [0.0; 3];
            p[k] = v;
            n[k] = 1.0;
            (p, n)
        };
        match state.aids.work_plane {
            WorkPlaneMode::Auto => None,
            WorkPlaneMode::XY(z) => Some(axis(2, z)),
            WorkPlaneMode::XZ(y) => Some(axis(1, y)),
            WorkPlaneMode::YZ(x) => Some(axis(0, x)),
            WorkPlaneMode::Points(p) => {
                let plane = crate::drawing::Plane::through(p)?;
                let n = plane.u.cross(plane.v).normalize();
                Some((p[0], n.to_array()))
            }
            WorkPlaneMode::Grid { .. } => {
                let plane = crate::drawing::grid_work_plane(state)?;
                Some((plane.origin.to_array(), plane.normal().to_array()))
            }
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Select by").open(&mut open).default_width(430.0).show(ctx, |ui| self.ui(ui, state));
        self.open = open;
    }

    fn ui(&mut self, ui: &mut Ui, state: &mut State) {
        ui.horizontal(|ui| {
            for p in SelectBy::ALL {
                if ui.selectable_label(self.page == p, p.label()).clicked() {
                    self.open_at(state, p);
                }
            }
        });
        ui.separator();
        let u = state.units();
        match self.page {
            SelectBy::Group => self.group_page(ui, state),
            SelectBy::Coordinates => {
                ui.label(RichText::new("Objects inside a box given by coordinate ranges (a 3D box).").weak());
                egui::Grid::new("select_box").num_columns(3).show(ui, |ui| {
                    for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.label(*axis);
                        widgets::quantity(ui, &mut self.lo[k], Quantity::Length, &u);
                        widgets::quantity(ui, &mut self.hi[k], Quantity::Length, &u);
                        ui.end_row();
                    }
                });
                ui.checkbox(&mut self.touching, "Touching: any point inside (else every point)");
                ui.horizontal(|ui| {
                    let pts = state.selection_points();
                    if ui.add_enabled(!pts.is_empty(), egui::Button::new("Box around the selection")).clicked() {
                        let mut lo = pts[0];
                        let mut hi = pts[0];
                        for p in &pts {
                            for k in 0..3 {
                                lo[k] = lo[k].min(p[k]);
                                hi[k] = hi[k].max(p[k]);
                            }
                        }
                        self.box_to((lo, hi));
                    }
                    if ui.button("Whole model").clicked() {
                        self.box_to(state.model.bounds());
                    }
                });
            }
            SelectBy::Plane => {
                ui.label(RichText::new("Objects lying in a plane (every point within the tolerance).").weak());
                egui::Grid::new("select_plane").num_columns(4).show(ui, |ui| {
                    ui.label("Point");
                    for k in 0..3 {
                        widgets::quantity(ui, &mut self.point[k], Quantity::Length, &u);
                    }
                    ui.end_row();
                    ui.label("Normal");
                    for k in 0..3 {
                        ui.add(egui::DragValue::new(&mut self.normal[k]).speed(0.01).max_decimals(4));
                    }
                    ui.end_row();
                    ui.label("Tolerance");
                    widgets::quantity(ui, &mut self.tolerance, Quantity::Length, &u);
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    let three = self.joints_plane(state).is_some();
                    if ui.add_enabled(three, egui::Button::new("Through 3 selected joints")).on_disabled_hover_text("Select exactly three joints that are not in line").clicked() {
                        self.plane_from_joints(state);
                    }
                    let wp = Self::work_plane(state);
                    if ui.add_enabled(wp.is_some(), egui::Button::new("Work plane")).on_disabled_hover_text("Set a work plane first (Draw > Work plane…)").clicked() {
                        (self.point, self.normal) = wp.unwrap();
                    }
                    let vp = state.view.coordinate(&state.model.grid);
                    if ui.add_enabled(vp.is_some(), egui::Button::new("Active view plane")).on_disabled_hover_text("Only in a plan or elevation window").clicked() {
                        let (k, v) = vp.unwrap();
                        self.point = [0.0; 3];
                        self.point[k] = v;
                        self.normal = [0.0; 3];
                        self.normal[k] = 1.0;
                    }
                });
            }
            SelectBy::Label => {
                ui.label(RichText::new("Names matching patterns: * any text, ? one character; several separated by commas.").weak());
                ui.add(egui::TextEdit::singleline(&mut self.label).hint_text("e.g. B1*, C?").desired_width(220.0));
            }
            SelectBy::Property => self.property_page(ui, state),
        }
        ui.separator();
        ui.horizontal(|ui| {
            for (k, kind) in ObjectKind::ALL.iter().enumerate() {
                ui.checkbox(&mut self.kinds[k], kind.label());
            }
        });
        let found = self.matches(state);
        let text = match &found {
            Some(o) => format!("Matches: {}", o.summary()),
            None => "Matches: (fill in the page)".to_string(),
        };
        ui.label(RichText::new(text).strong());
        let what = format!("by {}", self.page.label().to_lowercase());
        let objects = found.unwrap_or_default();
        ui.horizontal(|ui| {
            let any = !objects.is_empty();
            if ui.add_enabled(any, egui::Button::new("Select")).clicked() {
                select(state, &objects, SelectMode::Replace, &what);
            }
            if ui.add_enabled(any, egui::Button::new("Add to selection")).clicked() {
                select(state, &objects, SelectMode::Add, &what);
            }
            if ui.add_enabled(any, egui::Button::new("Deselect")).clicked() {
                select(state, &objects, SelectMode::Remove, &what);
            }
            if ui.add_enabled(any, egui::Button::new("Show only")).on_hover_text("Hide everything else in the active window").clicked() {
                show_only(state, &objects, &format!("the objects {what}"));
            }
        });
    }

    fn group_page(&mut self, ui: &mut Ui, state: &mut State) {
        if state.model.groups.is_empty() {
            ui.label(RichText::new("The model has no groups. Define > Groups… creates them.").weak());
            return;
        }
        ui.label(RichText::new("Objects in any of the ticked groups.").weak());
        self.groups.retain(|&g| state.model.groups.contains(g));
        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            for (id, g) in state.model.groups.iter() {
                ui.horizontal(|ui| {
                    super::groups::swatch(ui, g.color);
                    let mut on = self.groups.contains(&id);
                    if ui.checkbox(&mut on, &g.name).changed() {
                        if on {
                            self.groups.insert(id);
                        } else {
                            self.groups.remove(&id);
                        }
                    }
                    ui.label(RichText::new(g.objects.summary()).weak());
                });
            }
        });
    }

    fn property_page(&mut self, ui: &mut Ui, state: &mut State) {
        let m = &state.model;
        ui.label(RichText::new("Frames with a frame section, areas with a shell section, or both by material.").weak());
        let name = |p: Property| match p {
            Property::Section(s) => format!("Frame section {}", m.sections.name_of(s)),
            Property::ShellSection(s) => format!("Shell section {}", m.shell_sections.name_of(s)),
            Property::Material(x) => format!("Material {}", m.materials.name_of(x)),
        };
        let current = self.property.map(name).unwrap_or_else(|| "Choose…".into());
        let mut chosen = None;
        egui::ComboBox::from_id_salt("select_property").selected_text(current).width(240.0).show_ui(ui, |ui| {
            let options = m
                .sections
                .ids()
                .map(Property::Section)
                .chain(m.shell_sections.ids().map(Property::ShellSection))
                .chain(m.materials.ids().map(Property::Material));
            for p in options {
                if ui.selectable_label(self.property == Some(p), name(p)).clicked() {
                    chosen = Some(p);
                }
            }
        });
        if let Some(p) = chosen {
            self.property = Some(p);
            self.kinds = match p {
                Property::Section(_) => [false, true, false, false],
                Property::ShellSection(_) => [false, false, true, false],
                Property::Material(_) => [false, true, true, false],
            };
        }
    }
}
