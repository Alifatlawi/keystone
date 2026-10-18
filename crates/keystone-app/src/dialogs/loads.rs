//! Assign › Joint loads…, Frame loads…, Area loads…: RFEM-style load
//! dialogs for the selection (also opened from the properties panel's
//! assign tools). Each shows a small sketch of the load being entered, has a
//! load pattern picker and an "add / replace / delete" choice, and
//! "Apply & Next" applies the load and keeps the dialog open for the next one
//! (RFEM's "Apply & Next"); every apply is one undo step.
//!
//! Frame loads: uniform, partial trapezoidal, one or several point forces
//! (e.g. at 1/3 and 2/3 in one entry), point moments, uniform temperature
//! and a temperature gradient through the depth; distances relative to the
//! length or absolute (m from joint i, kept when the frame's length changes);
//! loads in a global direction per true or projected length (snow on a
//! rafter per horizontal metre). Area loads: uniform, linear through three
//! points, hydrostatic (γ·(level − Z) below a level), temperature; global
//! loads per true or projected area. Joint loads: forces and moments in
//! global or joint local axes, and imposed displacements (support
//! settlement). Frame loads also take imposed strains (axial strain,
//! axial displacement or lack of fit, curvature about local 2 or 3).
//!
//! Temperatures, temperature gradients and strains of frames and areas,
//! and uniform area pressures, can be given "by joint pattern": the value
//! is then a multiplier of the pattern's value at each point (Define ›
//! Joint patterns…). Areas also take a temperature gradient through the
//! thickness and imposed strains (ε11, ε22, γ12, κ11, κ22, κ12). Several
//! selected frames get one load on the list of frames by default (shown
//! once in the tables and the properties; RFEM's member load on a list of
//! members, each member loaded separately).
//!
//! Assign › Free loads… (`super::free_loads`) enters loads that are not
//! attached to objects: concentrated, line, rectangular, circular and
//! polygon loads projected onto areas.

use super::*;
use eframe::egui::{Align2, Color32, FontId, Pos2, Stroke, Vec2, pos2, vec2};
use keystone_core::AssignMode;

/// Which kind of objects a load dialog loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadTarget {
    Joints,
    Frames,
    Areas,
}

/// The open load dialogs (`None` when closed).
#[derive(Default)]
pub struct LoadDialogs {
    joint: Option<JointForm>,
    frame: Option<FrameForm>,
    area: Option<AreaForm>,
    free: Option<super::free_loads::FreeForm>,
}

/// Pattern, add/replace/delete and the last apply's outcome.
struct Common {
    pattern: Option<PatternId>,
    mode: AssignMode,
    status: String,
}

impl Common {
    fn new(state: &State) -> Self {
        let pattern = state.display.loads.filter(|p| state.model.patterns.contains(*p)).or_else(|| state.model.patterns.first_id());
        Self { pattern, mode: AssignMode::Add, status: String::new() }
    }

    /// Pattern picker and the mode choice.
    fn header(&mut self, ui: &mut Ui, state: &State, salt: &str) {
        ui.horizontal(|ui| {
            ui.label("Load pattern");
            widgets::pick(ui, (salt, "pattern"), &mut self.pattern, &state.model.patterns);
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.mode, AssignMode::Add, "Add to existing loads");
            ui.radio_value(&mut self.mode, AssignMode::Replace, "Replace").on_hover_text("Remove the selection's loads of this type in the pattern first");
            ui.radio_value(&mut self.mode, AssignMode::Delete, "Delete").on_hover_text("Only remove the selection's loads of this type in the pattern");
        });
    }
}

/// What the buttons at the bottom of a load dialog asked for.
#[derive(Default)]
struct Buttons {
    apply: bool,
    close: bool,
}

fn buttons(ui: &mut Ui, enabled: bool, status: &str) -> Buttons {
    let mut b = Buttons::default();
    ui.separator();
    if !status.is_empty() {
        ui.label(RichText::new(status).small().weak());
    }
    // RFEM's load dialogs: OK, Cancel, Apply & Next (the shared footer's
    // order, with Apply named for what it does here).
    let min = egui::vec2(64.0, 0.0);
    ui.horizontal(|ui| {
        if ui.add_enabled(enabled, egui::Button::new("OK").min_size(min)).on_hover_text("Apply to the selection and close").clicked() {
            b.apply = true;
            b.close = true;
        }
        if ui.add(egui::Button::new("Cancel").min_size(min)).on_hover_text("Close without applying").clicked() {
            b.close = true;
        }
        if ui.add_enabled(enabled, egui::Button::new("Apply & Next").min_size(min)).on_hover_text("Apply to the selection and keep this dialog open for the next load").clicked() {
            b.apply = true;
        }
    });
    b
}

fn mode_word(mode: AssignMode) -> &'static str {
    match mode {
        AssignMode::Add => "Added",
        AssignMode::Replace => "Replaced with",
        AssignMode::Delete => "Deleted",
    }
}

// ---------------------------------------------------------------------------------------------
// Joint loads
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JointType {
    Force,
    Displacement,
}

struct JointForm {
    common: Common,
    kind: JointType,
    force: [f64; 6],
    local: bool,
    /// The user coordinate system of global loads (`None`: global).
    system: Option<String>,
    /// Translations (m) and rotations (rad).
    displacement: [f64; 6],
}

// ---------------------------------------------------------------------------------------------
// Frame loads
// ---------------------------------------------------------------------------------------------

/// The load types of the frame load dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameType {
    Uniform,
    Trapezoidal,
    Point,
    Moment,
    Temperature,
    Gradient,
    Strain,
}

impl FrameType {
    const ALL: [FrameType; 7] = [Self::Uniform, Self::Trapezoidal, Self::Point, Self::Moment, Self::Temperature, Self::Gradient, Self::Strain];

    fn label(self) -> &'static str {
        match self {
            Self::Uniform => "Uniform",
            Self::Trapezoidal => "Trapezoidal",
            Self::Point => "Point force",
            Self::Moment => "Point moment",
            Self::Temperature => "Temperature",
            Self::Gradient => "Temperature gradient",
            Self::Strain => "Strain / lack of fit",
        }
    }

    fn has_distances(self) -> bool {
        matches!(self, Self::Trapezoidal | Self::Point | Self::Moment)
    }
}

struct FrameForm {
    common: Common,
    kind: FrameType,
    direction: LoadDirection,
    moment_axis: LoadDirection,
    gradient_axis: LoadDirection,
    projected: bool,
    absolute: bool,
    /// Uniform / trapezoidal intensities (start, end).
    w: [f64; 2],
    /// Trapezoidal range as fractions and as lengths (m).
    range_rel: [f64; 2],
    range_abs: [f64; 2],
    /// Positions of the point loads and moments, display units.
    at_rel: String,
    at_abs: String,
    force: f64,
    moment: f64,
    delta_t: f64,
    gradient: f64,
    /// Imposed strain kind and a value per kind (ε, Δ in m, κ in 1/m).
    strain: FrameStrain,
    strains: [f64; 4],
    /// Shortest selected frame (m), to warn about absolute distances beyond it.
    shortest: f64,
    /// Temperatures, gradients and strains by joint pattern (the value is a multiplier).
    joint_pattern: Option<JointPatternId>,
    /// Several frames get one load on the list of frames.
    as_list: bool,
    /// The user coordinate system of X, Y, Z directions (`None`: global).
    system: Option<String>,
}

/// True for the directions a user coordinate system turns (X, Y, Z).
fn turns_with_system(d: LoadDirection) -> bool {
    matches!(d, LoadDirection::GlobalX | LoadDirection::GlobalY | LoadDirection::GlobalZ)
}

/// The "Coordinate system" row of the frame and area load windows, enabled
/// for X, Y and Z.
fn system_row(ui: &mut Ui, salt: &str, system: &mut Option<String>, direction: LoadDirection, m: &Model) {
    if m.grid.systems.is_empty() && m.grid.coordinate_systems.is_empty() && system.is_none() {
        return;
    }
    ui.label("Coordinate system");
    ui.add_enabled_ui(turns_with_system(direction), |ui| super::coord_systems::system_combo(ui, salt, system, m))
        .response
        .on_disabled_hover_text("Gravity and local directions do not depend on a coordinate system");
    ui.end_row();
}

impl FrameForm {
    /// The loads to assign (their frame is set per selected frame).
    fn loads(&self, units: &UnitSystem) -> Result<Vec<FrameLoad>, String> {
        let template = |kind: FrameLoadKind| {
            let mut l = FrameLoad::new(PatternId(0), FrameId(0), kind);
            l.absolute = self.absolute && self.kind.has_distances();
            l.projected = self.projected && self.direction.is_global() && matches!(self.kind, FrameType::Uniform | FrameType::Trapezoidal);
            l.joint_pattern = self.joint_pattern.filter(|_| l.kind.takes_joint_pattern());
            let dir = match l.kind {
                FrameLoadKind::Distributed { direction, .. } | FrameLoadKind::Point { direction, .. } | FrameLoadKind::PointMoment { direction, .. } => Some(direction),
                _ => None,
            };
            l.system = self.system.clone().filter(|_| dir.is_some_and(turns_with_system));
            l
        };
        let positions = || -> Result<Vec<f64>, String> {
            let list = if self.absolute {
                widgets::parse_list(&self.at_abs, Quantity::Length, units)?
            } else {
                let v = widgets::parse_list(&self.at_rel, Quantity::Dimensionless, units)?;
                if v.iter().any(|x| !(0.0..=1.0).contains(x)) {
                    return Err("relative distances run from 0 (joint i) to 1 (joint j)".into());
                }
                v
            };
            if list.is_empty() {
                return Err("give at least one distance".into());
            }
            if list.iter().any(|x| *x < 0.0) {
                return Err("distances are measured from joint i and cannot be negative".into());
            }
            Ok(list)
        };
        Ok(match self.kind {
            FrameType::Uniform => vec![template(FrameLoadKind::uniform(self.direction, self.w[0]))],
            FrameType::Trapezoidal => {
                let [a, b] = if self.absolute { self.range_abs } else { self.range_rel };
                if b <= a {
                    return Err("the end of the load must be beyond its start".into());
                }
                if !self.absolute && (a < 0.0 || b > 1.0) {
                    return Err("relative distances run from 0 (joint i) to 1 (joint j)".into());
                }
                vec![template(FrameLoadKind::Distributed { direction: self.direction, start: a, end: b, value_start: self.w[0], value_end: self.w[1] })]
            }
            FrameType::Point => positions()?.into_iter().map(|at| template(FrameLoadKind::Point { direction: self.direction, at, value: self.force })).collect(),
            FrameType::Moment => positions()?.into_iter().map(|at| template(FrameLoadKind::PointMoment { direction: self.moment_axis, at, value: self.moment })).collect(),
            FrameType::Temperature => vec![template(FrameLoadKind::Temperature { delta: self.delta_t })],
            FrameType::Gradient => vec![template(FrameLoadKind::TemperatureGradient { direction: self.gradient_axis, delta: self.gradient })],
            FrameType::Strain => vec![template(FrameLoadKind::Strain { strain: self.strain, value: self.strains[strain_index(self.strain)] })],
        })
    }

    /// True when the current type can be given by joint pattern.
    fn takes_joint_pattern(&self) -> bool {
        match self.kind {
            FrameType::Temperature | FrameType::Gradient => true,
            FrameType::Strain => self.strain != FrameStrain::Elongation,
            _ => false,
        }
    }

    /// Largest absolute distance asked for (to compare with the frames).
    fn farthest(&self, units: &UnitSystem) -> f64 {
        if !self.absolute || !self.kind.has_distances() {
            return 0.0;
        }
        match self.kind {
            FrameType::Trapezoidal => self.range_abs[1],
            _ => widgets::parse_list(&self.at_abs, Quantity::Length, units).ok().and_then(|v| v.last().copied()).unwrap_or(0.0),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Area loads
// ---------------------------------------------------------------------------------------------

/// The load types of the area load dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaType {
    Uniform,
    Linear,
    Hydrostatic,
    Temperature,
    Gradient,
    Strain,
}

impl AreaType {
    const ALL: [AreaType; 6] = [Self::Uniform, Self::Linear, Self::Hydrostatic, Self::Temperature, Self::Gradient, Self::Strain];

    fn label(self) -> &'static str {
        match self {
            Self::Uniform => "Uniform",
            Self::Linear => "Linear (3 points)",
            Self::Hydrostatic => "Hydrostatic",
            Self::Temperature => "Temperature",
            Self::Gradient => "Temperature gradient",
            Self::Strain => "Strain",
        }
    }

    /// Loads with a direction (forces).
    fn is_force(self) -> bool {
        matches!(self, Self::Uniform | Self::Linear | Self::Hydrostatic)
    }

    /// Types a joint pattern can scale.
    fn takes_joint_pattern(self) -> bool {
        matches!(self, Self::Uniform | Self::Temperature | Self::Gradient | Self::Strain)
    }
}

struct AreaForm {
    common: Common,
    kind: AreaType,
    direction: LoadDirection,
    projected: bool,
    value: f64,
    points: [[f64; 3]; 3],
    values: [f64; 3],
    level: f64,
    unit_weight: f64,
    delta_t: f64,
    /// ΔT = T(+3 face) − T(−3 face) through the thickness.
    gradient: f64,
    strain: ShellStrain,
    /// A value per strain component (ε, γ dimensionless; κ in 1/m).
    strains: [f64; 6],
    joint_pattern: Option<JointPatternId>,
    /// The user coordinate system of X, Y, Z directions (`None`: global).
    system: Option<String>,
}

impl AreaForm {
    fn load(&self) -> Result<AreaLoad, String> {
        let kind = match self.kind {
            AreaType::Uniform => AreaLoadKind::Uniform { direction: self.direction, value: self.value },
            AreaType::Linear => {
                if keystone_core::linear_gradient(&self.points, &self.values).is_none() {
                    return Err("the three points are in a line: they must span a plane".into());
                }
                AreaLoadKind::Linear { direction: self.direction, points: self.points, values: self.values }
            }
            AreaType::Hydrostatic => AreaLoadKind::Hydrostatic { direction: self.direction, level: self.level, unit_weight: self.unit_weight },
            AreaType::Temperature => AreaLoadKind::Temperature { delta: self.delta_t },
            AreaType::Gradient => AreaLoadKind::TemperatureGradient { delta: self.gradient },
            AreaType::Strain => AreaLoadKind::Strain { strain: self.strain, value: self.strains[self.strain.index()] },
        };
        let mut l = AreaLoad::new(PatternId(0), AreaId(0), kind);
        l.projected = self.projected && self.kind.is_force() && self.direction.is_global();
        l.joint_pattern = self.joint_pattern.filter(|_| self.kind.takes_joint_pattern());
        l.system = self.system.clone().filter(|_| self.kind.is_force() && turns_with_system(self.direction));
        Ok(l)
    }
}

fn strain_index(s: FrameStrain) -> usize {
    FrameStrain::ALL.iter().position(|&k| k == s).unwrap_or(0)
}

/// "By joint pattern" choice: none (the value as given) or a pattern whose
/// value at each point the load's value multiplies.
fn joint_pattern_row(ui: &mut Ui, salt: &str, selected: &mut Option<JointPatternId>, m: &Model) {
    ui.label("Distribution");
    ui.horizontal(|ui| {
        let current = selected.and_then(|id| m.joint_patterns.get(id)).map_or("uniform (as given)".to_string(), |p| format!("by joint pattern {}", p.name));
        egui::ComboBox::from_id_salt(salt).selected_text(current).show_ui(ui, |ui| {
            ui.selectable_value(selected, None, "uniform (as given)");
            for (id, p) in m.joint_patterns.iter() {
                ui.selectable_value(selected, Some(id), format!("by joint pattern {}", p.name));
            }
        })
        .response
        .on_hover_text("By joint pattern: the value is a multiplier of the pattern's value at each point (interpolated from the joints). Define › Joint patterns…");
        if m.joint_patterns.is_empty() {
            ui.label(RichText::new("(no joint patterns defined)").small().weak());
        }
    });
    ui.end_row();
}

/// A plain multiplier (of a joint pattern's values).
fn multiplier_row(ui: &mut Ui, label: &str, value: &mut f64) {
    ui.label(label);
    widgets::formula_value(ui, value, "", 0.01);
    ui.end_row();
}

/// Corner positions of area `id`.
fn corners(m: &Model, id: AreaId) -> Vec<[f64; 3]> {
    m.areas.get(id).map(|a| a.joints.iter().filter_map(|&j| m.joints.get(j).map(|j| j.position)).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Opening and showing
// ---------------------------------------------------------------------------------------------

impl LoadDialogs {
    pub fn open(&mut self, target: LoadTarget, state: &State) {
        match target {
            LoadTarget::Joints => self.open_joint(state),
            LoadTarget::Frames => self.open_frame(state),
            LoadTarget::Areas => self.open_area(state),
        }
    }

    pub fn open_joint(&mut self, state: &State) {
        if self.joint.is_none() {
            self.joint = Some(JointForm {
                common: Common::new(state),
                kind: JointType::Force,
                force: [0.0, 0.0, -10.0e3, 0.0, 0.0, 0.0],
                local: false,
                system: None,
                displacement: [0.0, 0.0, -0.01, 0.0, 0.0, 0.0],
            });
        }
    }

    pub fn open_frame(&mut self, state: &State) {
        let shortest = state.selection.frames.iter().filter(|f| state.model.frames.contains(**f)).map(|&f| state.model.frame_length(f)).fold(f64::INFINITY, f64::min);
        let shortest = if shortest.is_finite() { shortest } else { 0.0 };
        match &mut self.frame {
            Some(f) => f.shortest = shortest,
            None => {
                let u = state.units();
                let half = u.format(Quantity::Length, shortest / 2.0);
                self.frame = Some(FrameForm {
                    common: Common::new(state),
                    kind: FrameType::Uniform,
                    direction: LoadDirection::Gravity,
                    moment_axis: LoadDirection::Local3,
                    gradient_axis: LoadDirection::Local2,
                    projected: false,
                    absolute: false,
                    w: [10.0e3, 10.0e3],
                    range_rel: [0.0, 0.5],
                    range_abs: [0.0, shortest / 2.0],
                    at_rel: "0.5".into(),
                    at_abs: half,
                    force: 10.0e3,
                    moment: 10.0e3,
                    delta_t: 20.0,
                    gradient: 10.0,
                    strain: FrameStrain::Axial,
                    strains: [1.0e-4, 0.005, 1.0e-3, 1.0e-3],
                    shortest,
                    joint_pattern: None,
                    as_list: true,
                    system: None,
                });
            }
        }
    }

    pub fn open_area(&mut self, state: &State) {
        if self.area.is_none() {
            let pts = state.selection.areas.iter().next().map(|&a| corners(&state.model, a)).unwrap_or_default();
            let points = if pts.len() >= 3 { [pts[0], pts[1], pts[2]] } else { [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] };
            let top = state.selection.areas.iter().flat_map(|&a| corners(&state.model, a)).map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
            self.area = Some(AreaForm {
                common: Common::new(state),
                kind: AreaType::Uniform,
                direction: LoadDirection::Gravity,
                projected: false,
                value: 5.0e3,
                points,
                values: [5.0e3, 5.0e3, 0.0],
                level: if top.is_finite() { top } else { 0.0 },
                unit_weight: 9.81e3,
                delta_t: 20.0,
                gradient: 10.0,
                strain: ShellStrain::E11,
                strains: [1.0e-4, 1.0e-4, 1.0e-4, 1.0e-3, 1.0e-3, 1.0e-3],
                joint_pattern: None,
                system: None,
            });
        }
    }

    /// Assign › Free loads….
    pub fn open_free(&mut self, state: &State) {
        if self.free.is_none() {
            self.free = Some(super::free_loads::FreeForm::new(state));
        }
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        self.show_joint(ctx, state);
        self.show_frame(ctx, state);
        self.show_area(ctx, state);
        if let Some(form) = &mut self.free {
            if !super::free_loads::show(form, ctx, state) {
                self.free = None;
            }
        }
    }

    fn show_joint(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.joint else { return };
        let joints = state.assign_targets().joints;
        let units = state.units();
        let naming = crate::terms::naming(&state.model);
        let with_axes = joints.iter().filter(|&&j| state.model.joints.get(j).is_some_and(|j| j.rotation().is_some())).count();
        let mut open = true;
        let mut b = Buttons::default();
        crate::util::dialog(ctx, "Joint loads").open(&mut open).default_width(430.0).show(ctx, |ui| {
            ui.label(if joints.is_empty() { "Select joints to load.".to_string() } else { format!("{} selected joint(s).", joints.len()) });
            form.common.header(ui, state, "joint_loads");
            ui.horizontal(|ui| {
                ui.label("Load type");
                ui.selectable_value(&mut form.kind, JointType::Force, "Force and moment");
                ui.selectable_value(&mut form.kind, JointType::Displacement, "Imposed displacement");
            });
            ui.horizontal(|ui| {
                joint_sketch(ui, form);
                ui.vertical(|ui| match form.kind {
                    JointType::Force => {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut form.local, false, "Global X, Y, Z");
                            ui.add_enabled_ui(with_axes > 0 || form.local, |ui| {
                                let a = |k| naming.local_axis(k);
                                ui.radio_value(&mut form.local, true, format!("{} local {}, {}, {}", crate::terms::object(&state.model, "Joint"), a(1), a(2), a(3)))
                                    .on_hover_text("Along the joint's local axes (Assign › Joint local axes…); joints without them use the global axes");
                            });
                        });
                        let m = &state.model;
                        if !m.grid.systems.is_empty() || !m.grid.coordinate_systems.is_empty() || form.system.is_some() {
                            ui.horizontal(|ui| {
                                ui.label("Coordinate system");
                                ui.add_enabled_ui(!form.local, |ui| super::coord_systems::system_combo(ui, "joint_load_system", &mut form.system, m));
                            });
                        }
                        let names = if form.local { naming.local_loads() } else { ["FX", "FY", "FZ", "MX", "MY", "MZ"] };
                        egui::Grid::new("joint_load_values").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            for k in 0..6 {
                                let q = if k < 3 { Quantity::Force } else { Quantity::Moment };
                                widgets::quantity_row(ui, names[k], &mut form.force[k], q, &units);
                            }
                        });
                        if form.local && with_axes < joints.len() {
                            ui.label(RichText::new(format!("{} of the joints have no local axes: global there.", joints.len() - with_axes)).small().weak());
                        }
                    }
                    JointType::Displacement => {
                        let (local, global) = (naming.local_dofs(), naming.global_dofs());
                        let names: [String; 6] = std::array::from_fn(|k| if with_axes > 0 { format!("{} / {}", local[k], global[k]) } else { global[k].to_string() });
                        egui::Grid::new("joint_displacement_values").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            for k in 0..6 {
                                if k < 3 {
                                    widgets::quantity_row(ui, &names[k], &mut form.displacement[k], Quantity::Length, &units);
                                } else {
                                    ui.label(&names[k]);
                                    widgets::formula_value(ui, &mut form.displacement[k], "rad", 1e-4);
                                    ui.end_row();
                                }
                            }
                        });
                        // RFEM 000282: only effective where the node is supported in that direction.
                        let unrestrained = joints
                            .iter()
                            .filter(|&&j| state.model.joints.get(j).is_some_and(|jt| (0..6).any(|d| form.displacement[d] != 0.0 && !jt.restraint[d])))
                            .count();
                        ui.label(
                            RichText::new("Support settlement: acts only in the directions the joint is restrained in (its local axes if it has them).")
                                .small()
                                .weak(),
                        );
                        if unrestrained > 0 {
                            ui.colored_label(ui.visuals().warn_fg_color, format!("{unrestrained} joint(s) are not restrained in a direction with a value: ignored there."));
                        }
                    }
                });
            });
            b = buttons(ui, !joints.is_empty() && form.common.pattern.is_some(), &form.common.status);
        });
        if b.apply {
            if let Some(pattern) = form.common.pattern {
                let mode = form.common.mode;
                match form.kind {
                    JointType::Force => {
                        let (values, local, system) = (form.force, form.local, form.system.clone());
                        state.edit("Assigned joint loads", |m| m.assign_joint_loads_in(&joints, pattern, values, local, system, mode));
                    }
                    JointType::Displacement => {
                        let values = form.displacement;
                        state.edit("Assigned imposed displacements", |m| m.assign_joint_displacements(&joints, pattern, values, mode));
                    }
                }
                state.display.loads = Some(pattern);
                form.common.status = format!("{} {} on {} joint(s).", mode_word(mode), if form.kind == JointType::Force { "joint loads" } else { "imposed displacements" }, joints.len());
            }
        }
        if !open || b.close {
            self.joint = None;
        }
    }

    fn show_frame(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.frame else { return };
        let frames = state.assign_targets().frames;
        let units = state.units();
        let naming = crate::terms::naming(&state.model);
        let mut open = true;
        let mut b = Buttons::default();
        let loads = form.loads(&units);
        crate::util::dialog(ctx, "Frame loads").open(&mut open).default_width(470.0).show(ctx, |ui| {
            ui.label(if frames.is_empty() { "Select frames to load.".to_string() } else { format!("{} selected frame(s).", frames.len()) });
            form.common.header(ui, state, "frame_loads");
            ui.horizontal_wrapped(|ui| {
                ui.label("Load type");
                for t in FrameType::ALL {
                    ui.selectable_value(&mut form.kind, t, t.label());
                }
            });
            frame_sketch(ui, form, &units);
            egui::Grid::new("frame_load_values").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                match form.kind {
                    FrameType::Uniform | FrameType::Trapezoidal | FrameType::Point => {
                        ui.label("Direction");
                        let dir = |d| crate::terms::frame_direction(naming, d);
                        egui::ComboBox::from_id_salt("frame_load_dir").selected_text(dir(form.direction)).show_ui(ui, |ui| {
                            for d in LoadDirection::ALL {
                                ui.selectable_value(&mut form.direction, d, dir(d));
                            }
                        });
                        ui.end_row();
                        system_row(ui, "frame_load_system", &mut form.system, form.direction, &state.model);
                    }
                    FrameType::Moment => {
                        ui.label("About axis");
                        let dir = |d| crate::terms::frame_direction(naming, d);
                        egui::ComboBox::from_id_salt("frame_moment_axis").selected_text(dir(form.moment_axis)).show_ui(ui, |ui| {
                            for d in LoadDirection::MOMENT_AXES {
                                ui.selectable_value(&mut form.moment_axis, d, dir(d));
                            }
                        });
                        ui.end_row();
                        system_row(ui, "frame_moment_system", &mut form.system, form.moment_axis, &state.model);
                    }
                    FrameType::Gradient => {
                        ui.label("Across");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut form.gradient_axis, LoadDirection::Local2, format!("depth (local {})", naming.member_axis(2)));
                            ui.radio_value(&mut form.gradient_axis, LoadDirection::Local3, format!("width (local {})", naming.member_axis(3)));
                        });
                        ui.end_row();
                    }
                    FrameType::Temperature => {}
                    FrameType::Strain => {
                        ui.label("Strain");
                        ui.vertical(|ui| {
                            for s in FrameStrain::ALL {
                                ui.radio_value(&mut form.strain, s, s.label());
                            }
                        });
                        ui.end_row();
                    }
                }
                if matches!(form.kind, FrameType::Uniform | FrameType::Trapezoidal) {
                    ui.label("Length");
                    ui.add_enabled_ui(form.direction.is_global(), |ui| {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut form.projected, false, "true length");
                            ui.radio_value(&mut form.projected, true, "projected length").on_hover_text(
                                "The value is per metre of the frame projected on the plane normal to the load (snow or roofing on a rafter per horizontal metre). Applied as value × cos α per true metre for gravity on a member at α to the horizontal.",
                            );
                        });
                    });
                    ui.end_row();
                }
                if form.takes_joint_pattern() {
                    joint_pattern_row(ui, "frame_joint_pattern", &mut form.joint_pattern, &state.model);
                }
                let by_pattern = form.joint_pattern.is_some() && form.takes_joint_pattern();
                if form.kind.has_distances() {
                    ui.label("Distances");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut form.absolute, false, "relative (0 to 1)");
                        ui.radio_value(&mut form.absolute, true, format!("absolute ({})", Quantity::Length.label(&units)))
                            .on_hover_text("Lengths from joint i; they stay where they are when the frame's length changes");
                    });
                    ui.end_row();
                }
                match form.kind {
                    FrameType::Uniform => {
                        if widgets::quantity_row(ui, "Load w", &mut form.w[0], Quantity::ForcePerLength, &units).changed() {
                            form.w[1] = form.w[0];
                        }
                    }
                    FrameType::Trapezoidal => {
                        if form.absolute {
                            widgets::quantity_row(ui, "Start a", &mut form.range_abs[0], Quantity::Length, &units);
                            widgets::quantity_row(ui, "End b", &mut form.range_abs[1], Quantity::Length, &units);
                        } else {
                            ui.label("Start a");
                            ui.add(egui::DragValue::new(&mut form.range_rel[0]).range(0.0..=1.0).speed(0.01).suffix(" ·L"));
                            ui.end_row();
                            ui.label("End b");
                            ui.add(egui::DragValue::new(&mut form.range_rel[1]).range(0.0..=1.0).speed(0.01).suffix(" ·L"));
                            ui.end_row();
                        }
                        widgets::quantity_row(ui, "Load at a", &mut form.w[0], Quantity::ForcePerLength, &units);
                        widgets::quantity_row(ui, "Load at b", &mut form.w[1], Quantity::ForcePerLength, &units);
                    }
                    FrameType::Point | FrameType::Moment => {
                        ui.label("At");
                        let text = if form.absolute { &mut form.at_abs } else { &mut form.at_rel };
                        ui.add(egui::TextEdit::singleline(text).desired_width(160.0))
                            .on_hover_text("One distance, or several separated by spaces or commas for equal loads at each (e.g. 0.333 0.667)");
                        ui.end_row();
                        if form.kind == FrameType::Point {
                            widgets::quantity_row(ui, "Force P", &mut form.force, Quantity::Force, &units);
                        } else {
                            widgets::quantity_row(ui, "Moment M", &mut form.moment, Quantity::Moment, &units);
                        }
                    }
                    FrameType::Temperature if by_pattern => multiplier_row(ui, "ΔT = × pattern", &mut form.delta_t),
                    FrameType::Temperature => {
                        widgets::quantity_row(ui, "ΔT", &mut form.delta_t, Quantity::TemperatureChange, &units);
                    }
                    FrameType::Gradient if by_pattern => multiplier_row(ui, "ΔT = × pattern", &mut form.gradient),
                    FrameType::Strain if by_pattern => {
                        let k = strain_index(form.strain);
                        multiplier_row(ui, "Value = × pattern", &mut form.strains[k]);
                    }
                    FrameType::Gradient => {
                        let a = naming.member_axis(if form.gradient_axis == LoadDirection::Local3 { 3 } else { 2 });
                        let face = format!("ΔT = T(+{a}) − T(−{a})");
                        widgets::quantity_row(ui, &face, &mut form.gradient, Quantity::TemperatureChange, &units);
                    }
                    FrameType::Strain => {
                        let k = strain_index(form.strain);
                        match form.strain {
                            FrameStrain::Axial => {
                                ui.label("ε");
                                widgets::formula_value(ui, &mut form.strains[k], "", 1e-5);
                                ui.end_row();
                            }
                            FrameStrain::Elongation => {
                                widgets::quantity_row(ui, "Δ", &mut form.strains[k], Quantity::Displacement, &units);
                            }
                            FrameStrain::Curvature2 | FrameStrain::Curvature3 => {
                                widgets::quantity_row(ui, "κ", &mut form.strains[k], Quantity::Curvature, &units);
                            }
                        }
                    }
                }
            });
            match form.kind {
                FrameType::Moment => {
                    ui.label(RichText::new("Positive about the axis by the right-hand rule. The moment diagram jumps by M at the point.").small().weak());
                }
                FrameType::Gradient => {
                    ui.label(
                        RichText::new("Free curvature α·ΔT/h over the section depth (or width): a restrained member gets M = E·I·α·ΔT/h, a simply supported one only deflects.")
                            .small()
                            .weak(),
                    );
                }
                FrameType::Strain => {
                    let text = match form.strain {
                        FrameStrain::Axial => "Positive lengthens the member. A free member only lengthens by ε·L; a restrained one gets N = −E·A·ε (shrinkage: negative ε).",
                        FrameStrain::Elongation => {
                            "The member is too long by Δ (positive) or too short (negative), e.g. a fabrication error or a jacked strut: the strain Δ/L over its flexible length. A restrained member gets N = −E·A·Δ/L."
                        }
                        _ => "Curvature with the sign of the moment that would cause it (a precamber or an imposed bend). A free member bends by κ·L²/8 at mid-span; a fully restrained one gets M = −E·I·κ.",
                    };
                    ui.label(RichText::new(text).small().weak());
                }
                _ => {}
            }
            if form.shortest > 0.0 && form.farthest(&units) > form.shortest + 1e-9 {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!(
                        "Beyond the shortest selected frame ({} {}): loads there stop at its end.",
                        units.format(Quantity::Length, form.shortest),
                        Quantity::Length.label(&units)
                    ),
                );
            }
            if frames.len() > 1 {
                ui.checkbox(&mut form.as_list, format!("One load on the list of {} frames", frames.len())).on_hover_text(
                    "Shown once in the tables and the properties, edited and deleted as one; each frame is loaded separately (positions along each frame). Off: a separate load on each frame.",
                );
            }
            if let Err(e) = &loads {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            b = buttons(ui, !frames.is_empty() && form.common.pattern.is_some() && loads.is_ok(), &form.common.status);
        });
        if b.apply {
            if let (Some(pattern), Ok(loads)) = (form.common.pattern, loads) {
                let mode = form.common.mode;
                let listed = form.as_list && frames.len() > 1;
                state.edit("Assigned frame loads", |m| {
                    if listed {
                        m.assign_frame_loads_listed(&frames, pattern, &loads, mode)
                    } else {
                        m.assign_frame_loads(&frames, pattern, &loads, mode)
                    }
                });
                state.display.loads = Some(pattern);
                form.common.status = format!("{} {} {} load(s) on {} frame(s).", mode_word(mode), loads.len(), form.kind.label().to_lowercase(), frames.len());
            }
        }
        if !open || b.close {
            self.frame = None;
        }
    }

    fn show_area(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.area else { return };
        let areas = state.assign_targets().areas;
        let units = state.units();
        let naming = crate::terms::naming(&state.model);
        let mut open = true;
        let mut b = Buttons::default();
        let load = form.load();
        crate::util::dialog(ctx, "Area loads").open(&mut open).default_width(470.0).show(ctx, |ui| {
            ui.label(if areas.is_empty() { "Select areas to load.".to_string() } else { format!("{} selected area(s).", areas.len()) });
            form.common.header(ui, state, "area_loads");
            ui.horizontal_wrapped(|ui| {
                ui.label("Load type");
                for t in AreaType::ALL {
                    ui.selectable_value(&mut form.kind, t, t.label());
                }
            });
            area_sketch(ui, form, &units);
            egui::Grid::new("area_load_values").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                if form.kind.takes_joint_pattern() {
                    joint_pattern_row(ui, "area_joint_pattern", &mut form.joint_pattern, &state.model);
                }
                let by_pattern = form.joint_pattern.is_some() && form.kind.takes_joint_pattern();
                if form.kind.is_force() {
                    ui.label("Direction");
                    let dir = |d| crate::terms::area_direction(naming, d);
                    egui::ComboBox::from_id_salt("area_load_dir").selected_text(dir(form.direction)).show_ui(ui, |ui| {
                        for d in LoadDirection::ALL {
                            ui.selectable_value(&mut form.direction, d, dir(d));
                        }
                    });
                    ui.end_row();
                    system_row(ui, "area_load_system", &mut form.system, form.direction, &state.model);
                    ui.label("Area");
                    ui.add_enabled_ui(form.direction.is_global(), |ui| {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut form.projected, false, "true area");
                            ui.radio_value(&mut form.projected, true, "projected area").on_hover_text(
                                "The value is per unit of the area projected on the plane normal to the load (snow per plan area of a pitched roof): applied as value × cos α per true area.",
                            );
                        });
                    });
                    ui.end_row();
                }
                match form.kind {
                    AreaType::Uniform if by_pattern => multiplier_row(ui, "p = × pattern", &mut form.value),
                    AreaType::Temperature if by_pattern => multiplier_row(ui, "ΔT = × pattern", &mut form.delta_t),
                    AreaType::Gradient if by_pattern => multiplier_row(ui, "ΔT = × pattern", &mut form.gradient),
                    AreaType::Uniform => {
                        widgets::quantity_row(ui, "Load p", &mut form.value, Quantity::Pressure, &units);
                    }
                    AreaType::Gradient => {
                        let a = naming.local_axis(3);
                        widgets::quantity_row(ui, &format!("ΔT = T(+{a}) − T(−{a})"), &mut form.gradient, Quantity::TemperatureChange, &units);
                    }
                    AreaType::Strain => {
                        ui.label("Component");
                        egui::ComboBox::from_id_salt("area_strain").selected_text(form.strain.label()).show_ui(ui, |ui| {
                            for c in ShellStrain::ALL {
                                ui.selectable_value(&mut form.strain, c, c.label());
                            }
                        });
                        ui.end_row();
                        let k = form.strain.index();
                        if by_pattern {
                            multiplier_row(ui, "Value = × pattern", &mut form.strains[k]);
                        } else if form.strain.is_curvature() {
                            widgets::quantity_row(ui, form.strain.symbol(), &mut form.strains[k], Quantity::Curvature, &units);
                        } else {
                            ui.label(form.strain.symbol());
                            widgets::formula_value(ui, &mut form.strains[k], "", 1e-5);
                            ui.end_row();
                        }
                    }
                    AreaType::Linear => {
                        for k in 0..3 {
                            ui.label(format!("Point {}", k + 1));
                            ui.horizontal(|ui| {
                                for c in 0..3 {
                                    widgets::quantity(ui, &mut form.points[k][c], Quantity::Length, &units);
                                }
                            });
                            ui.end_row();
                            widgets::quantity_row(ui, &format!("p{}", k + 1), &mut form.values[k], Quantity::Pressure, &units);
                        }
                    }
                    AreaType::Hydrostatic => {
                        widgets::quantity_row(ui, "Level Z (surface)", &mut form.level, Quantity::Length, &units);
                        widgets::quantity_row(ui, "Unit weight γ", &mut form.unit_weight, Quantity::UnitWeight, &units);
                    }
                    AreaType::Temperature => {
                        widgets::quantity_row(ui, "ΔT", &mut form.delta_t, Quantity::TemperatureChange, &units);
                    }
                }
            });
            match form.kind {
                AreaType::Linear => {
                    ui.horizontal(|ui| {
                        let first = areas.iter().next().map(|&a| corners(&state.model, a)).unwrap_or_default();
                        if ui.add_enabled(first.len() >= 3, egui::Button::new("Points from the first selected area")).on_hover_text("Its first three corners").clicked() {
                            form.points = [first[0], first[1], first[2]];
                        }
                    });
                    ui.label(RichText::new("The load varies linearly through the plane of the three points (they may lie outside the area).").small().weak());
                }
                AreaType::Gradient => {
                    ui.label(
                        RichText::new("Free curvature α·ΔT/t in both directions (the hotter face lengthens): a restrained plate gets M = −E·t²·α·ΔT/(12·(1 − ν)) per unit width, a free one only curls.")
                            .small()
                            .weak(),
                    );
                }
                AreaType::Strain => {
                    ui.label(
                        RichText::new("In the area's local axes. Membrane strains: positive lengthens (shrinkage negative); a restrained area gets the opposite stress, −E·ε/(1 − ν) under equal strains both ways. Curvatures with the sign of the moment that would cause them.")
                            .small()
                            .weak(),
                    );
                }
                AreaType::Hydrostatic => {
                    ui.horizontal(|ui| {
                        let top = areas.iter().flat_map(|&a| corners(&state.model, a)).map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
                        if ui.add_enabled(top.is_finite(), egui::Button::new("Level at the top of the selection")).clicked() {
                            form.level = top;
                        }
                        if ui.button("Water").on_hover_text("γ = 9.81 kN/m³").clicked() {
                            form.unit_weight = 9.81e3;
                        }
                    });
                    ui.label(
                        RichText::new("p = γ·(level − Z) below the level, zero above (tanks, basement walls; for soil at rest use γ·K₀). Positive acts along the direction: Local 3 is the area's normal.")
                            .small()
                            .weak(),
                    );
                }
                _ => {}
            }
            if let Err(e) = &load {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            b = buttons(ui, !areas.is_empty() && form.common.pattern.is_some() && load.is_ok(), &form.common.status);
        });
        if b.apply {
            if let (Some(pattern), Ok(load)) = (form.common.pattern, load) {
                let mode = form.common.mode;
                state.edit("Assigned area loads", |m| m.assign_area_loads(&areas, pattern, std::slice::from_ref(&load), mode));
                state.display.loads = Some(pattern);
                form.common.status = format!("{} {} load on {} area(s).", mode_word(mode), form.kind.label().to_lowercase(), areas.len());
            }
        }
        if !open || b.close {
            self.area = None;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Sketches
// ---------------------------------------------------------------------------------------------

fn load_color(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(255, 150, 90) } else { Color32::from_rgb(196, 70, 30) }
}

fn sketch_area(ui: &mut Ui, size: Vec2) -> (egui::Painter, egui::Rect) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    (painter, rect)
}

/// A curved arrow for a moment at `c` (anticlockwise when `positive`).
pub(crate) fn moment_arrow(p: &egui::Painter, c: Pos2, r: f32, positive: bool, stroke: Stroke) {
    let (a0, a1) = (-2.4f32, 1.4f32);
    let pts: Vec<Pos2> = (0..=16).map(|k| a0 + (a1 - a0) * k as f32 / 16.0).map(|a| c + vec2(a.cos(), -a.sin()) * r).collect();
    let (end, prev) = if positive { (pts[16], pts[15]) } else { (pts[0], pts[1]) };
    p.add(egui::Shape::line(pts, stroke));
    let d = (end - prev).normalized();
    let n = vec2(-d.y, d.x);
    p.add(egui::Shape::convex_polygon(vec![end + d * 5.0, end - d * 2.0 + n * 4.0, end - d * 2.0 - n * 4.0], stroke.color, Stroke::NONE));
}

/// Beam (or rafter, for projected loads) with the load being entered.
fn frame_sketch(ui: &mut Ui, f: &FrameForm, units: &UnitSystem) {
    let (p, rect) = sketch_area(ui, vec2(ui.available_width().clamp(300.0, 440.0), 120.0));
    let ink = ui.visuals().text_color();
    let col = load_color(ui);
    let font = FontId::proportional(11.0);
    let thin = Stroke::new(1.0, col);
    let incline = f.projected && matches!(f.kind, FrameType::Uniform | FrameType::Trapezoidal) && f.direction.is_global();
    // Beam from i to j (inclined for a projected load).
    let (i, j) = if incline {
        (pos2(rect.left() + 40.0, rect.bottom() - 22.0), pos2(rect.right() - 40.0, rect.top() + 52.0))
    } else {
        (pos2(rect.left() + 40.0, rect.bottom() - 30.0), pos2(rect.right() - 40.0, rect.bottom() - 30.0))
    };
    p.line_segment([i, j], Stroke::new(3.0, ink));
    p.text(i + vec2(-6.0, 4.0), Align2::RIGHT_TOP, "i", font.clone(), ink);
    p.text(j + vec2(6.0, 4.0), Align2::LEFT_TOP, "j", font.clone(), ink);
    let at = |t: f32| i + (j - i) * t;
    let axis = (j - i).normalized();
    let normal = vec2(axis.y, -axis.x); // "up" side of the beam
    // Arrow direction on paper: gravity and local 2/3 point at the beam from above.
    let down = match f.direction {
        LoadDirection::GlobalX => vec2(1.0, 0.0),
        LoadDirection::GlobalZ => vec2(0.0, -1.0),
        LoadDirection::Local1 => axis,
        LoadDirection::Gravity => vec2(0.0, 1.0),
        _ => -normal,
    };
    let fmt = |q: Quantity, v: f64| format!("{} {}", units.format(q, v), q.label(units));
    let dist_label = |rel: f32, abs: f64| if f.absolute { fmt(Quantity::Length, abs) } else { format!("{}·L", crate::util::fmt_num(rel as f64)) };
    let shortest = f.shortest.max(1e-9) as f32;
    let rel_of = |abs: f64| if f.absolute { (abs as f32 / shortest).clamp(0.0, 1.0) } else { abs.clamp(0.0, 1.0) as f32 };
    match f.kind {
        FrameType::Uniform | FrameType::Trapezoidal => {
            let (a, b) = match f.kind {
                FrameType::Uniform => (0.0, 1.0),
                _ if f.absolute => (rel_of(f.range_abs[0]), rel_of(f.range_abs[1])),
                _ => (f.range_rel[0].clamp(0.0, 1.0) as f32, f.range_rel[1].clamp(0.0, 1.0) as f32),
            };
            let (wa, wb) = if f.kind == FrameType::Uniform { (f.w[0], f.w[0]) } else { (f.w[0], f.w[1]) };
            let peak = wa.abs().max(wb.abs()).max(f64::MIN_POSITIVE);
            let mut tails = Vec::new();
            for k in 0..=10 {
                let t = a + (b - a) * k as f32 / 10.0;
                let w = wa + (wb - wa) * k as f64 / 10.0;
                let len = 34.0 * (w.abs() / peak) as f32;
                let d = down * w.signum() as f32;
                let tip = at(t);
                if len > 2.0 {
                    p.arrow(tip - d * len, d * (len - 1.0), thin);
                }
                tails.push(tip - d * len);
            }
            p.add(egui::Shape::line(tails.clone(), thin));
            let text = if f.kind == FrameType::Uniform { fmt(Quantity::ForcePerLength, wa) } else { format!("{} … {}", fmt(Quantity::ForcePerLength, wa), fmt(Quantity::ForcePerLength, wb)) };
            p.text(tails[5] - down * 4.0, Align2::CENTER_BOTTOM, text, font.clone(), col);
            if f.kind == FrameType::Trapezoidal {
                p.text(at(a) + normal * -6.0 + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("a = {}", dist_label(a, f.range_abs[0])), font.clone(), ink);
                p.text(at(b) + normal * -6.0 + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("b = {}", dist_label(b, f.range_abs[1])), font.clone(), ink);
            }
            if incline {
                // The projected length the value refers to.
                let y = rect.bottom() - 8.0;
                p.line_segment([pos2(i.x, y), pos2(j.x, y)], Stroke::new(1.0, ink));
                for x in [i.x, j.x] {
                    p.line_segment([pos2(x, y - 4.0), pos2(x, y + 4.0)], Stroke::new(1.0, ink));
                }
                p.text(pos2((i.x + j.x) / 2.0, y - 2.0), Align2::CENTER_BOTTOM, "projected length", font.clone(), ink);
            }
        }
        FrameType::Point | FrameType::Moment => {
            let list = if f.absolute { widgets::parse_list(&f.at_abs, Quantity::Length, units).unwrap_or_default() } else { widgets::parse_list(&f.at_rel, Quantity::Dimensionless, units).unwrap_or_default() };
            for x in list {
                let t = rel_of(x);
                let tip = at(t);
                if f.kind == FrameType::Point {
                    let d = down * f.force.signum() as f32;
                    p.arrow(tip - d * 40.0, d * 38.0, Stroke::new(1.8, col));
                    p.text(tip - d * 44.0, Align2::CENTER_BOTTOM, fmt(Quantity::Force, f.force.abs()), font.clone(), col);
                } else {
                    moment_arrow(&p, tip, 14.0, f.moment >= 0.0, Stroke::new(1.8, col));
                    p.text(tip + vec2(0.0, -18.0), Align2::CENTER_BOTTOM, fmt(Quantity::Moment, f.moment), font.clone(), col);
                }
                p.text(tip + vec2(0.0, 8.0), Align2::CENTER_TOP, dist_label(t, x), font.clone(), ink);
            }
        }
        FrameType::Temperature => {
            p.text(at(0.5) - normal * -14.0 + vec2(0.0, -14.0), Align2::CENTER_BOTTOM, format!("ΔT = {}", fmt(Quantity::TemperatureChange, f.delta_t)), font.clone(), col);
        }
        FrameType::Gradient => {
            let (hot, cold) = if f.gradient >= 0.0 { ("T + ΔT/2", "T − ΔT/2") } else { ("T − ΔT/2", "T + ΔT/2") };
            let face = if f.gradient_axis == LoadDirection::Local3 { ("+3 face", "−3 face") } else { ("+2 face", "−2 face") };
            p.text(at(0.5) + vec2(0.0, -8.0), Align2::CENTER_BOTTOM, format!("{}: {hot}", face.0), font.clone(), col);
            p.text(at(0.5) + vec2(0.0, 8.0), Align2::CENTER_TOP, format!("{}: {cold}", face.1), font.clone(), col);
            // The free bend: away from the hotter face.
            let sag = if f.gradient >= 0.0 { 12.0 } else { -12.0 };
            let pts: Vec<Pos2> = (0..=20).map(|k| k as f32 / 20.0).map(|t| at(t) + vec2(0.0, sag * 4.0 * t * (1.0 - t) - 22.0)).collect();
            p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, ink), 4.0, 3.0));
        }
        FrameType::Strain => {
            let v = f.strains[strain_index(f.strain)];
            let text = match f.strain {
                FrameStrain::Axial => format!("ε = {}", crate::util::fmt_num(v)),
                FrameStrain::Elongation => format!("Δ = {}", fmt(Quantity::Displacement, v)),
                FrameStrain::Curvature2 => format!("κ about 2 = {}", fmt(Quantity::Curvature, v)),
                FrameStrain::Curvature3 => format!("κ about 3 = {}", fmt(Quantity::Curvature, v)),
            };
            p.text(at(0.5) + vec2(0.0, -30.0), Align2::CENTER_BOTTOM, text, font.clone(), col);
            match f.strain {
                FrameStrain::Axial | FrameStrain::Elongation => {
                    // The free member's change of length at both ends.
                    let d = axis * if v >= 0.0 { 1.0 } else { -1.0 };
                    let stroke = Stroke::new(1.8, col);
                    p.arrow(j - d * 6.0 + vec2(0.0, -12.0), d * 18.0, stroke);
                    p.arrow(i + d * 6.0 + vec2(0.0, -12.0), -d * 18.0, stroke);
                }
                _ => {
                    // The free bend (sagging for a positive curvature).
                    let sag = if v >= 0.0 { 12.0 } else { -12.0 };
                    let pts: Vec<Pos2> = (0..=20).map(|k| k as f32 / 20.0).map(|t| at(t) + vec2(0.0, sag * 4.0 * t * (1.0 - t) - 6.0)).collect();
                    p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, ink), 4.0, 3.0));
                }
            }
        }
    }
}

/// The joint with the load or the imposed displacement.
fn joint_sketch(ui: &mut Ui, f: &JointForm) {
    let (p, rect) = sketch_area(ui, vec2(140.0, 150.0));
    let ink = ui.visuals().text_color();
    let col = load_color(ui);
    let font = FontId::proportional(11.0);
    let c = rect.center() + vec2(0.0, 10.0);
    // Axis directions on paper (oblique view).
    let axes = [vec2(1.0, 0.0), vec2(0.55, -0.45).normalized(), vec2(0.0, -1.0)];
    let names = if f.local { ["1", "2", "3"] } else { ["X", "Y", "Z"] };
    for k in 0..3 {
        p.line_segment([c, c + axes[k] * 26.0], Stroke::new(1.0, ink.gamma_multiply(0.5)));
        p.text(c + axes[k] * 32.0, Align2::CENTER_CENTER, names[k], font.clone(), ink.gamma_multiply(0.7));
    }
    match f.kind {
        JointType::Force => {
            let v = f.force;
            let mag = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if mag > 0.0 {
                let d = (axes[0] * v[0] as f32 + axes[1] * v[1] as f32 + axes[2] * v[2] as f32) / mag as f32;
                if d.length() > 1e-3 {
                    let d = d.normalized();
                    p.arrow(c - d * 50.0, d * 46.0, Stroke::new(2.0, col));
                }
            }
            if v[3..].iter().any(|&m| m != 0.0) {
                moment_arrow(&p, c, 16.0, true, Stroke::new(1.5, col));
            }
            p.circle_filled(c, 4.0, ink);
        }
        JointType::Displacement => {
            // The support and the joint moved by the settlement.
            let base = c + vec2(0.0, 6.0);
            p.add(egui::Shape::convex_polygon(vec![base, base + vec2(-12.0, 16.0), base + vec2(12.0, 16.0)], Color32::TRANSPARENT, Stroke::new(1.5, ink)));
            p.circle_filled(c, 4.0, ink);
            let d = f.displacement;
            let v = axes[0] * d[0] as f32 + axes[1] * d[1] as f32 + axes[2] * d[2] as f32;
            if v.length() > 0.0 {
                let moved = c + v.normalized() * 30.0;
                p.extend(egui::Shape::dashed_line(&[c, moved], Stroke::new(1.0, col), 3.0, 2.0));
                p.circle_stroke(moved, 4.0, Stroke::new(1.5, col));
                p.add(egui::Shape::convex_polygon(
                    vec![moved + vec2(0.0, 6.0), moved + vec2(-12.0, 22.0), moved + vec2(12.0, 22.0)],
                    Color32::TRANSPARENT,
                    Stroke::new(1.0, col),
                ));
            }
        }
    }
}

/// The area seen edge-on with its pressure diagram.
fn area_sketch(ui: &mut Ui, f: &AreaForm, units: &UnitSystem) {
    let (p, rect) = sketch_area(ui, vec2(ui.available_width().clamp(300.0, 440.0), 120.0));
    let ink = ui.visuals().text_color();
    let col = load_color(ui);
    let thin = Stroke::new(1.0, col);
    let font = FontId::proportional(11.0);
    let fmt = |q: Quantity, v: f64| format!("{} {}", units.format(q, v), q.label(units));
    match f.kind {
        AreaType::Hydrostatic => {
            // A wall from the bottom to the top of the sketch, the fluid on its left.
            let (top, bottom) = (rect.top() + 14.0, rect.bottom() - 10.0);
            let x = rect.center().x + 40.0;
            p.line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(3.0, ink));
            let level = top + 18.0;
            p.line_segment([pos2(rect.left() + 10.0, level), pos2(x, level)], Stroke::new(1.0, Color32::from_rgb(70, 130, 220)));
            p.text(pos2(rect.left() + 12.0, level - 2.0), Align2::LEFT_BOTTOM, format!("Z = {}", fmt(Quantity::Length, f.level)), font.clone(), ink);
            let depth = bottom - level;
            for k in 1..=6 {
                let y = level + depth * k as f32 / 6.0;
                let len = 70.0 * k as f32 / 6.0;
                p.arrow(pos2(x - len, y), vec2(len - 1.0, 0.0), thin);
            }
            p.line_segment([pos2(x, level), pos2(x - 70.0, bottom)], thin);
            p.text(pos2(x - 74.0, bottom - 2.0), Align2::RIGHT_BOTTOM, format!("γ·h, γ = {}", fmt(Quantity::UnitWeight, f.unit_weight)), font.clone(), col);
        }
        AreaType::Temperature => {
            let y = rect.center().y + 10.0;
            p.line_segment([pos2(rect.left() + 30.0, y), pos2(rect.right() - 30.0, y)], Stroke::new(3.0, ink));
            p.text(pos2(rect.center().x, y - 10.0), Align2::CENTER_BOTTOM, format!("ΔT = {}", fmt(Quantity::TemperatureChange, f.delta_t)), font, col);
        }
        AreaType::Gradient | AreaType::Strain => {
            // The plate edge-on, curled (gradient, curvature) or stretched (membrane strain).
            let y = rect.center().y + 10.0;
            let (x0, x1) = (rect.left() + 40.0, rect.right() - 40.0);
            let curl = f.kind == AreaType::Gradient || f.strain.is_curvature();
            let pts: Vec<Pos2> = (0..=20)
                .map(|k| {
                    let t = k as f32 / 20.0;
                    let x = x0 + (x1 - x0) * t;
                    let bow = if curl { 18.0 * (4.0 * t * (1.0 - t)) } else { 0.0 };
                    pos2(x, y + 9.0 - bow)
                })
                .collect();
            p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(3.0, ink.gamma_multiply(0.4)));
            p.add(egui::Shape::line(pts, Stroke::new(2.0, col)));
            let text = if f.kind == AreaType::Gradient {
                format!("ΔT = {} (+3 face hotter)", fmt(Quantity::TemperatureChange, f.gradient))
            } else {
                let q = if f.strain.is_curvature() { Quantity::Curvature } else { Quantity::Dimensionless };
                format!("{} = {}", f.strain.symbol(), fmt(q, f.strains[f.strain.index()]))
            };
            p.text(pos2(rect.center().x, rect.top() + 8.0), Align2::CENTER_TOP, text, font, col);
        }
        AreaType::Uniform | AreaType::Linear => {
            let y = rect.bottom() - 26.0;
            let (x0, x1) = (rect.left() + 30.0, rect.right() - 30.0);
            p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(3.0, ink));
            let (va, vb) = match f.kind {
                AreaType::Uniform => (f.value, f.value),
                _ => {
                    let lo = f.values.iter().copied().fold(f64::INFINITY, f64::min);
                    let hi = f.values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    (hi, lo)
                }
            };
            let peak = va.abs().max(vb.abs()).max(f64::MIN_POSITIVE);
            let down = if f.direction == LoadDirection::GlobalZ { -1.0 } else { 1.0 };
            let mut tails = Vec::new();
            for k in 0..=10 {
                let t = k as f32 / 10.0;
                let w = va + (vb - va) * t as f64;
                let len = 50.0 * (w.abs() / peak) as f32;
                let d = vec2(0.0, down * w.signum() as f32);
                let tip = pos2(x0 + (x1 - x0) * t, y);
                if len > 2.0 {
                    p.arrow(tip - d * len, d * (len - 1.0), thin);
                }
                tails.push(tip - d * len);
            }
            p.add(egui::Shape::line(tails.clone(), thin));
            let text = if f.kind == AreaType::Uniform { fmt(Quantity::Pressure, f.value) } else { format!("{} … {}", fmt(Quantity::Pressure, va), fmt(Quantity::Pressure, vb)) };
            p.text(tails[5] + vec2(0.0, -4.0), Align2::CENTER_BOTTOM, text, font.clone(), col);
            if f.projected && f.direction.is_global() {
                p.text(pos2(x1, y + 6.0), Align2::RIGHT_TOP, "per projected area", font, ink);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Summaries (info popup, properties panel)
// ---------------------------------------------------------------------------------------------

fn fmt_q(u: &UnitSystem, q: Quantity, v: f64) -> String {
    format!("{} {}", u.format(q, v), q.label(u))
}

/// (type and direction, value) of a frame load, for lists.
pub(crate) fn frame_load_summary(l: &FrameLoad, u: &UnitSystem, naming: AxisNaming) -> (String, String) {
    // X, Y, Z of a user system: "X (Roof)".
    let dir = |d: LoadDirection| match l.system.as_deref() {
        Some(s) if turns_with_system(d) => d.label_in(Some(s)),
        _ => crate::terms::frame_direction(naming, d),
    };
    let at = |x: f64| if l.absolute { fmt_q(u, Quantity::Length, x) } else { format!("{}·L", crate::util::fmt_num(x)) };
    let projected = if l.uses_projection() { ", projected" } else { "" };
    match l.kind {
        FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
            let full = !l.absolute && start == 0.0 && end == 1.0;
            (
                format!("{}, {}{projected}", if value_start == value_end && full { "Uniform" } else { "Trapezoidal" }, dir(direction)),
                if value_start == value_end && full {
                    fmt_q(u, Quantity::ForcePerLength, value_start)
                } else {
                    format!("{} to {} from {} to {}", fmt_q(u, Quantity::ForcePerLength, value_start), fmt_q(u, Quantity::ForcePerLength, value_end), at(start), at(end))
                },
            )
        }
        FrameLoadKind::Point { direction, at: x, value } => (format!("Point, {}", dir(direction)), format!("{} at {}", fmt_q(u, Quantity::Force, value), at(x))),
        FrameLoadKind::PointMoment { direction, at: x, value } => (format!("Moment about {}", dir(direction)), format!("{} at {}", fmt_q(u, Quantity::Moment, value), at(x))),
        FrameLoadKind::Temperature { delta } => ("Temperature change".into(), fmt_q(u, Quantity::TemperatureChange, delta)),
        FrameLoadKind::TemperatureGradient { direction, delta } => {
            (format!("Temperature gradient across {}", dir(direction)), fmt_q(u, Quantity::TemperatureChange, delta))
        }
        FrameLoadKind::Strain { strain, value } => (strain.label().into(), fmt_q(u, crate::tables::schema::strain_quantity(strain), value)),
    }
}

/// (type and direction, value) of an area load, for lists.
pub(crate) fn area_load_summary(l: &AreaLoad, u: &UnitSystem, naming: AxisNaming) -> (String, String) {
    let dir = |d: LoadDirection| match l.system.as_deref() {
        Some(s) if turns_with_system(d) => d.label_in(Some(s)),
        _ => crate::terms::area_direction(naming, d),
    };
    let projected = if l.projected && l.kind.direction().is_some_and(|d| d.is_global()) { ", projected" } else { "" };
    match &l.kind {
        AreaLoadKind::Uniform { direction, value } => (format!("Uniform, {}{projected}", dir(*direction)), fmt_q(u, Quantity::Pressure, *value)),
        AreaLoadKind::Temperature { delta } => ("Temperature change".into(), fmt_q(u, Quantity::TemperatureChange, *delta)),
        AreaLoadKind::Linear { direction, values, .. } => {
            (format!("Linear, {}{projected}", dir(*direction)), values.map(|v| fmt_q(u, Quantity::Pressure, v)).join(" / "))
        }
        AreaLoadKind::Hydrostatic { direction, level, unit_weight } => (
            format!("Hydrostatic, {}{projected}", dir(*direction)),
            format!("γ = {} below Z = {}", fmt_q(u, Quantity::UnitWeight, *unit_weight), fmt_q(u, Quantity::Length, *level)),
        ),
        AreaLoadKind::ZProfile { direction, points } => (
            format!("Profile in Z, {}", dir(*direction)),
            points.iter().map(|p| format!("{} at Z = {}", fmt_q(u, Quantity::Pressure, p[1]), fmt_q(u, Quantity::Length, p[0]))).collect::<Vec<_>>().join(", "),
        ),
        AreaLoadKind::TemperatureGradient { delta } => ("Temperature gradient through the thickness".into(), fmt_q(u, Quantity::TemperatureChange, *delta)),
        AreaLoadKind::Strain { strain, value } => {
            let q = if strain.is_curvature() { Quantity::Curvature } else { Quantity::Dimensionless };
            (strain.label().into(), fmt_q(u, q, *value))
        }
    }
}

/// A load's summary when its value multiplies a joint pattern: the value is
/// a plain multiplier and the pattern is named.
fn with_joint_pattern(m: &Model, pattern: Option<JointPatternId>, takes: bool, (kind, value): (String, String), raw: f64) -> (String, String) {
    match pattern.filter(|_| takes) {
        Some(id) => (format!("{kind}, by joint pattern '{}'", m.joint_patterns.name_of(id)), format!("{} × pattern", crate::util::fmt_num(raw))),
        None => (kind, value),
    }
}

/// The scalar a joint pattern multiplies (temperatures, strains, pressures).
fn pattern_multiplier_frame(k: &FrameLoadKind) -> f64 {
    match *k {
        FrameLoadKind::Temperature { delta } | FrameLoadKind::TemperatureGradient { delta, .. } => delta,
        FrameLoadKind::Strain { value, .. } => value,
        _ => 0.0,
    }
}

fn pattern_multiplier_area(k: &AreaLoadKind) -> f64 {
    match *k {
        AreaLoadKind::Uniform { value, .. } | AreaLoadKind::Strain { value, .. } => value,
        AreaLoadKind::Temperature { delta } | AreaLoadKind::TemperatureGradient { delta } => delta,
        _ => 0.0,
    }
}

/// (type, value) of a frame load for lists, naming its joint pattern and,
/// for a load on a list of frames, the frames.
pub(crate) fn frame_load_line(m: &Model, l: &FrameLoad, u: &UnitSystem) -> (String, String) {
    let (kind, value) = with_joint_pattern(
        m,
        l.joint_pattern,
        l.kind.takes_joint_pattern(),
        frame_load_summary(l, u, crate::terms::naming(m)),
        pattern_multiplier_frame(&l.kind),
    );
    if l.list.is_none() {
        return (kind, value);
    }
    let frames = crate::tables::schema::Ctx::new(m).load_frames(l);
    if frames.len() > 1 {
        (format!("{kind} (on frames {})", keystone_core::frame_list_text(m, &frames)), value)
    } else {
        (kind, value)
    }
}

/// (type, value) of an area load for lists, naming its joint pattern.
pub(crate) fn area_load_line(m: &Model, l: &AreaLoad, u: &UnitSystem) -> (String, String) {
    with_joint_pattern(m, l.joint_pattern, l.kind.takes_joint_pattern(), area_load_summary(l, u, crate::terms::naming(m)), pattern_multiplier_area(&l.kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_form() -> FrameForm {
        FrameForm {
            common: Common { pattern: None, mode: AssignMode::Add, status: String::new() },
            kind: FrameType::Point,
            direction: LoadDirection::Gravity,
            moment_axis: LoadDirection::Local3,
            gradient_axis: LoadDirection::Local2,
            projected: true,
            absolute: false,
            w: [1.0, 2.0],
            range_rel: [0.0, 0.5],
            range_abs: [0.0, 2.0],
            at_rel: "0.333, 0.667".into(),
            at_abs: "2 4".into(),
            force: 5.0,
            moment: 7.0,
            delta_t: 20.0,
            gradient: 10.0,
            strain: FrameStrain::Axial,
            strains: [1.0e-4, 0.005, 1.0e-3, 2.0e-3],
            shortest: 6.0,
            joint_pattern: None,
            as_list: true,
            system: None,
        }
    }

    #[test]
    fn area_strains_gradients_and_joint_patterns_from_the_dialog() {
        let mut f = AreaForm {
            common: Common { pattern: None, mode: AssignMode::Add, status: String::new() },
            kind: AreaType::Strain,
            direction: LoadDirection::Gravity,
            projected: true,
            value: 2.0,
            points: [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            values: [0.0; 3],
            level: 0.0,
            unit_weight: 0.0,
            delta_t: 20.0,
            gradient: 15.0,
            strain: ShellStrain::K22,
            strains: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
            joint_pattern: Some(JointPatternId(1)),
            system: None,
        };
        let l = f.load().unwrap();
        assert_eq!(l.kind, AreaLoadKind::Strain { strain: ShellStrain::K22, value: 5.0 });
        assert!(!l.projected && l.joint_pattern == Some(JointPatternId(1)));
        f.kind = AreaType::Gradient;
        assert_eq!(f.load().unwrap().kind, AreaLoadKind::TemperatureGradient { delta: 15.0 });
        // A linear load takes no joint pattern; a uniform one does.
        f.kind = AreaType::Linear;
        f.values = [1.0, 2.0, 3.0];
        assert_eq!(f.load().unwrap().joint_pattern, None);
        f.kind = AreaType::Uniform;
        let l = f.load().unwrap();
        assert!(l.joint_pattern.is_some() && l.projected);
        let m = Model::new("t");
        let (kind, value) = area_load_line(&m, &l, &UnitSystem::default());
        assert!(kind.contains("by joint pattern") && value.contains("× pattern"), "{kind} {value}");
        // Frames: temperature by joint pattern; an elongation takes none.
        let mut ff = frame_form();
        ff.kind = FrameType::Temperature;
        ff.joint_pattern = Some(JointPatternId(1));
        assert_eq!(ff.loads(&UnitSystem::default()).unwrap()[0].joint_pattern, Some(JointPatternId(1)));
        ff.kind = FrameType::Strain;
        ff.strain = FrameStrain::Elongation;
        assert_eq!(ff.loads(&UnitSystem::default()).unwrap()[0].joint_pattern, None);
    }

    #[test]
    fn strain_loads_from_the_frame_dialog() {
        let u = UnitSystem::default();
        let mut f = frame_form();
        f.kind = FrameType::Strain;
        f.strain = FrameStrain::Curvature3;
        let l = f.loads(&u).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kind, FrameLoadKind::Strain { strain: FrameStrain::Curvature3, value: 2.0e-3 });
        assert!(!l[0].absolute && !l[0].projected);
        f.strain = FrameStrain::Elongation;
        assert_eq!(f.loads(&u).unwrap()[0].kind, FrameLoadKind::Strain { strain: FrameStrain::Elongation, value: 0.005 });
        let (kind, value) = frame_load_summary(&f.loads(&u).unwrap()[0], &u, AxisNaming::Sap);
        assert!(kind.contains("Axial displacement") && value.contains('5'), "{kind} {value}");
    }

    #[test]
    fn several_point_loads_in_one_entry() {
        let u = UnitSystem::default();
        let f = frame_form();
        let loads = f.loads(&u).unwrap();
        assert_eq!(loads.len(), 2);
        assert!(loads.iter().all(|l| !l.absolute && !l.projected), "projected only applies to distributed loads");
        assert!(matches!(loads[1].kind, FrameLoadKind::Point { at, value, .. } if (at - 0.667).abs() < 1e-12 && value == 5.0));
        let mut f = frame_form();
        f.absolute = true;
        f.kind = FrameType::Moment;
        let loads = f.loads(&u).unwrap();
        assert!(loads.iter().all(|l| l.absolute));
        assert!(matches!(loads[0].kind, FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at, value } if at == 2.0 && value == 7.0));
        assert_eq!(f.farthest(&u), 4.0);
        // Bad input is refused with a reason.
        let mut f = frame_form();
        f.at_rel = "1.5".into();
        assert!(f.loads(&u).is_err());
        f.at_rel = String::new();
        assert!(f.loads(&u).is_err());
        f.kind = FrameType::Trapezoidal;
        f.range_rel = [0.6, 0.2];
        assert!(f.loads(&u).is_err());
        f.kind = FrameType::Uniform;
        let l = f.loads(&u).unwrap();
        assert!(l[0].projected && l[0].uses_projection());
    }
}
