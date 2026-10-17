//! Define › Joint constraints…, Assign › Joint › Constraints…, Assign ›
//! Frame › Line springs… and Assign › Area › Area springs…: small windows
//! over the session's constraint and spring commands (each Apply is one
//! undo step). The definitions are a working copy (OK / Apply / Cancel,
//! asking before unapplied edits are dropped); the assign windows act on the
//! selection (OK / Cancel / Apply, or their own buttons and Close).

use super::*;
use keystone_session::ConstraintAssign;

/// The open constraint and spring windows (`None` when closed).
#[derive(Default)]
pub struct ConstraintDialogs {
    define: Option<DefineForm>,
    assign: Option<AssignForm>,
    line: Option<LineForm>,
    area: Option<AreaForm>,
}

struct DefineForm {
    draft: Vec<(Option<ConstraintId>, JointConstraint)>,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
}

impl DefineForm {
    /// The working copy differs from the model's constraints.
    fn dirty(&self, model: &Model) -> bool {
        !self.draft.iter().map(|(id, c)| (*id, c)).eq(model.constraints.iter().map(|(id, c)| (Some(id), c)))
    }
}

/// OK / Cancel / Apply as (apply, close).
fn action_buttons(ui: &mut Ui) -> (bool, bool) {
    match widgets::action_footer(ui, None) {
        Some(widgets::Footer::Ok) => (true, true),
        Some(widgets::Footer::Apply) => (true, false),
        Some(widgets::Footer::Cancel) => (false, true),
        None => (false, false),
    }
}

struct AssignForm {
    target: Option<ConstraintId>,
}

struct LineForm {
    spring: LineSpring,
}

struct AreaForm {
    spring: AreaSpring,
}


/// What each kind ties, in a sentence (shown under the list).
fn kind_hint(kind: &ConstraintKind) -> &'static str {
    match kind {
        ConstraintKind::Body { .. } => "The joints move as one rigid body in the chosen DOFs (u = u₀ + θ₀ × r).",
        ConstraintKind::Diaphragm { .. } => "Rigid in the plane normal to the axis: both in-plane translations and the rotation about the axis.",
        ConstraintKind::Plate { .. } => "Rigid against bending out of the plane normal to the axis: the translation along it and both in-plane rotations.",
        ConstraintKind::Rod { .. } => "Rigid along the axis: equal translation along it.",
        ConstraintKind::Beam { .. } => "A straight rigid beam along the axis: transverse translations and rotations (axial and twist free).",
        ConstraintKind::Equal { .. } => "The chosen DOFs are equal (no lever arms).",
        ConstraintKind::Local { .. } => "The chosen DOFs are equal in each joint's own local axes (Assign › Joint local axes…).",
        ConstraintKind::Weld { .. } => "Joints within the tolerance of each other are tied as rigid bodies at analysis time; the geometry is not changed.",
    }
}

fn dof_checks(ui: &mut Ui, dofs: &mut [bool; 6], names: &[&str; 6]) {
    ui.horizontal(|ui| {
        for k in 0..6 {
            ui.checkbox(&mut dofs[k], names[k]);
        }
    });
}

impl ConstraintDialogs {
    pub fn open_define(&mut self, state: &State) {
        let draft = state.model.constraints.iter().map(|(id, c)| (Some(id), c.clone())).collect();
        self.define = Some(DefineForm { draft, unsaved: widgets::Unsaved::default() });
    }

    pub fn open_assign(&mut self, state: &State) {
        let first = state.selection.joints.iter().find_map(|j| state.model.joints.get(*j).and_then(|j| j.constraints.first().copied()));
        self.assign = Some(AssignForm { target: first.or_else(|| state.model.constraints.first_id()) });
    }

    pub fn open_line_springs(&mut self, state: &State) {
        let spring = state.selection.frames.iter().find_map(|f| state.model.frames.get(*f).and_then(|f| f.line_spring)).unwrap_or_default();
        self.line = Some(LineForm { spring });
    }

    pub fn open_area_springs(&mut self, state: &State) {
        let spring = state.selection.areas.iter().find_map(|a| state.model.areas.get(*a).and_then(|a| a.springs)).unwrap_or_default();
        self.area = Some(AreaForm { spring });
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        self.show_define(ctx, state);
        self.show_assign(ctx, state);
        self.show_line(ctx, state);
        self.show_area(ctx, state);
    }

    fn show_define(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.define else { return };
        let units = state.units();
        let naming = crate::terms::naming(&state.model);
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Joint constraints").open(&mut open).default_width(560.0).show(ctx, |ui| {
            match form.unsaved.prompt(ui, "Joint constraints") {
                Some((widgets::Answer::Apply, _)) => (apply, close) = (true, true),
                Some((widgets::Answer::Discard, _)) => close = true,
                _ => {}
            }
            ui.label(RichText::new("Constraints tie degrees of freedom of their joints together. Assign joints with Assign › Joint › Constraints…; floor diaphragms are under Define › Diaphragms….").weak());
            ui.add_space(4.0);
            let mut remove = None;
            let mut hint = None;
            egui::Grid::new("joint_constraints").num_columns(5).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Type");
                ui.strong("Axis / DOFs");
                ui.strong("Joints");
                ui.label("");
                ui.end_row();
                for (k, (id, c)) in form.draft.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(90.0));
                    let mut index = c.kind.index();
                    egui::ComboBox::from_id_salt(("constraint_kind", k)).selected_text(c.kind.name()).width(90.0).show_ui(ui, |ui| {
                        for (i, n) in ConstraintKind::NAMES.iter().enumerate() {
                            ui.selectable_value(&mut index, i, *n);
                        }
                    });
                    if index != c.kind.index() {
                        // Keep the axis or the DOFs across a change of kind.
                        let mut kind = ConstraintKind::default_of(index);
                        match (&mut kind, c.kind.axis(), c.kind.dofs()) {
                            (ConstraintKind::Diaphragm { axis } | ConstraintKind::Plate { axis } | ConstraintKind::Rod { axis } | ConstraintKind::Beam { axis }, Some(a), _) => *axis = a,
                            (ConstraintKind::Body { dofs } | ConstraintKind::Equal { dofs } | ConstraintKind::Local { dofs } | ConstraintKind::Weld { dofs, .. }, _, Some(d)) => *dofs = d,
                            _ => {}
                        }
                        c.kind = kind;
                    }
                    // What an automatic axis is for the joints the constraint has now.
                    let auto_text = id.filter(|_| c.kind.is_auto()).map(|id| {
                        let points: Vec<[f64; 3]> = state
                            .model
                            .constraint_joints(id)
                            .iter()
                            .map(|&j| &state.model.joints[j])
                            .filter(|j| j.rotation().is_none())
                            .map(|j| j.position)
                            .collect();
                        let (kind, note) = c.kind.resolve(&points, state.model.merge_tolerance());
                        let a = kind.axis().map_or("Z", |a| a.label());
                        match note {
                            None => format!("Now {a}."),
                            Some(n) => format!("Now {a}: {n}."),
                        }
                    });
                    ui.vertical(|ui| match &mut c.kind {
                        ConstraintKind::Diaphragm { axis } | ConstraintKind::Plate { axis } | ConstraintKind::Rod { axis } | ConstraintKind::Beam { axis } => {
                            ui.horizontal(|ui| {
                                ui.label("Axis");
                                for a in ConstraintAxis::CHOICES {
                                    let r = ui.radio_value(axis, a, a.label());
                                    if a == ConstraintAxis::Auto {
                                        r.on_hover_text("From the joints: normal to their plane (diaphragm, plate) or along their line (rod, beam); Z when they define none");
                                    }
                                }
                            });
                            if let Some(text) = auto_text.as_ref().filter(|_| *axis == ConstraintAxis::Auto) {
                                ui.label(RichText::new(text).small().weak());
                            }
                        }
                        ConstraintKind::Local { dofs } => dof_checks(ui, dofs, &naming.local_dofs()),
                        ConstraintKind::Body { dofs } | ConstraintKind::Equal { dofs } => dof_checks(ui, dofs, &naming.global_dofs()),
                        ConstraintKind::Weld { dofs, tolerance } => {
                            dof_checks(ui, dofs, &naming.global_dofs());
                            ui.horizontal(|ui| {
                                ui.label("Tolerance");
                                widgets::quantity(ui, tolerance, Quantity::Length, &units);
                            });
                        }
                    });
                    let n = id.map(|id| state.model.constraint_joints(id).len()).unwrap_or(0);
                    ui.label(n.to_string());
                    if ui.small_button("x").on_hover_text("Delete (its joints leave it)").clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                    if hint.is_none() {
                        hint = Some(c.kind);
                    }
                }
            });
            if let Some(k) = remove {
                form.draft.remove(k);
            }
            ui.horizontal(|ui| {
                for (i, n) in ConstraintKind::NAMES.iter().enumerate() {
                    if ui.small_button(format!("+ {n}")).on_hover_text(kind_hint(&ConstraintKind::default_of(i))).clicked() {
                        let prefix = &n[..1];
                        let name = (1..).map(|k| format!("{prefix}{k}")).find(|c| form.draft.iter().all(|(_, d)| &d.name != c)).unwrap_or_default();
                        form.draft.push((None, JointConstraint { name, kind: ConstraintKind::default_of(i) }));
                    }
                }
            });
            ui.add_space(4.0);
            for (_, c) in &form.draft {
                if let Some(p) = c.kind.problem() {
                    ui.colored_label(ui.visuals().error_fg_color, format!("{}: {p}", c.name));
                }
            }
            if let Some(kind) = hint {
                ui.label(RichText::new(kind_hint(&kind)).small().weak());
            }
            ui.label(
                RichText::new("A restrained DOF of a joint keeps its restraint and leaves the constraint. Joints with local axes take part in Local constraints only.")
                    .small()
                    .weak(),
            );
            match widgets::edit_footer(ui, form.dirty(&state.model), None) {
                Some(widgets::Footer::Ok) => (apply, close) = (true, true),
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => close = true,
                None => {}
            }
        });
        if apply {
            let r = state.session.set_joint_constraints(&form.draft);
            let ok = r.is_ok();
            state.apply(r);
            if ok {
                form.draft = state.model.constraints.iter().map(|(id, c)| (Some(id), c.clone())).collect();
            } else {
                close = false;
            }
        }
        // The title-bar close asks first when there are unapplied edits.
        if !open && !close && !apply && form.unsaved.request(widgets::Pending::Close, form.dirty(&state.model)).is_some() {
            close = true;
        }
        if close {
            self.define = None;
        }
    }

    fn show_assign(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.assign else { return };
        let joints = state.assign_targets().joints;
        let (mut open, mut close) = (true, false);
        let mut action = None;
        let mut define = false;
        crate::util::dialog(ctx, "Joint constraints of the selection").open(&mut open).default_width(400.0).show(ctx, |ui| {
            ui.label(format!("{} selected joint(s).", joints.len()));
            let current: std::collections::BTreeSet<&str> = joints
                .iter()
                .filter_map(|j| state.model.joints.get(*j))
                .flat_map(|j| j.constraints.iter().map(|c| state.model.constraints.name_of(*c)))
                .collect();
            ui.label(if current.is_empty() {
                "They belong to no joint constraint.".to_string()
            } else {
                format!("They belong to: {}.", current.into_iter().collect::<Vec<_>>().join(", "))
            });
            ui.add_space(4.0);
            if state.model.constraints.is_empty() {
                ui.label(RichText::new("No joint constraints are defined yet.").weak());
            } else {
                ui.horizontal(|ui| {
                    ui.label("Constraint");
                    let name = form.target.map_or("(pick)".to_string(), |c| {
                        let c = &state.model.constraints[c];
                        format!("{} ({})", c.name, c.kind.describe())
                    });
                    egui::ComboBox::from_id_salt("assign_constraint").selected_text(name).show_ui(ui, |ui| {
                        for (id, c) in state.model.constraints.iter() {
                            ui.selectable_value(&mut form.target, Some(id), format!("{} ({})", c.name, c.kind.describe()));
                        }
                    });
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                let can = form.target.is_some() && !joints.is_empty();
                if ui.add_enabled(can, egui::Button::new("Add to it")).on_hover_text("The joints join this constraint and keep their others").clicked() {
                    action = Some(ConstraintAssign::Add);
                }
                if ui.add_enabled(can, egui::Button::new("Replace")).on_hover_text("The joints leave their other constraints and join this one").clicked() {
                    action = Some(ConstraintAssign::Replace);
                }
                if ui.add_enabled(can, egui::Button::new("Remove from it")).clicked() {
                    action = Some(ConstraintAssign::Remove);
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!joints.is_empty(), egui::Button::new("Remove from all")).clicked() {
                    action = Some(ConstraintAssign::Remove);
                    form.target = None;
                }
                define = ui.button("Define constraints…").clicked();
            });
            close = widgets::close_footer(ui);
        });
        match (action, form.target) {
            (Some(how), Some(id)) => {
                let r = state.session.assign_joint_constraint(&joints, id, how);
                state.apply(r);
            }
            (Some(_), None) => {
                let r = state.session.clear_joint_constraints(&joints);
                state.apply(r);
                form.target = state.model.constraints.first_id();
            }
            _ => {}
        }
        if define {
            self.open_define(state);
        }
        if !open || close {
            self.assign = None;
        }
    }

    fn show_line(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.line else { return };
        let naming = crate::terms::naming(&state.model);
        let frames = state.assign_targets().frames;
        let units = state.units();
        let (mut open, mut apply, mut remove, mut close) = (true, false, false, false);
        crate::util::dialog(ctx, "Line springs").open(&mut open).default_width(400.0).show(ctx, |ui| {
            ui.label(format!(
                "{} selected frame(s). An elastic foundation along the frame: stiffness per unit length (a subgrade modulus times the width).",
                frames.len()
            ));
            ui.horizontal(|ui| {
                ui.label("Directions");
                let a = |k| naming.member_axis(k);
                ui.radio_value(&mut form.spring.global, false, format!("{} local {}, {}, {}", crate::terms::object(&state.model, "frame"), a(1), a(2), a(3)));
                ui.radio_value(&mut form.spring.global, true, "global X, Y, Z");
            });
            let a = |k| naming.member_axis(k);
            let names = if form.spring.global {
                ["kX".to_string(), "kY".into(), "kZ".into()]
            } else {
                [format!("k{} (axial)", a(1)), format!("k{}", a(2)), format!("k{}", a(3))]
            };
            let rot_names = if form.spring.global {
                ["about X".to_string(), "about Y".into(), "about Z".into()]
            } else {
                [format!("about {} (torsion)", a(1)), format!("about {}", a(2)), format!("about {}", a(3))]
            };
            ui.label(RichText::new("Translational, per unit length").strong());
            egui::Grid::new("line_springs").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                for k in 0..3 {
                    widgets::quantity_row(ui, &names[k], &mut form.spring.stiffness[k], Quantity::Pressure, &units);
                }
            });
            ui.label(RichText::new("Rotational, per unit length").strong());
            egui::Grid::new("line_springs_rotational").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                for k in 0..3 {
                    widgets::quantity_row(ui, &rot_names[k], &mut form.spring.rotation[k], Quantity::RotationalStiffnessPerLength, &units);
                }
            });
            ui.label(
                RichText::new("Acts along the flexible length of the frame (not on rigid end zones), in tension and compression. A rotational spring about the member axis restrains twist (e.g. a beam held by a slab or sheeting). The analysis divides the frame into short pieces internally, so one frame object is enough.")
                    .small()
                    .weak(),
            );
            if let Some(p) = form.spring.problem() {
                ui.colored_label(ui.visuals().error_fg_color, p);
            }
            remove = ui.button("Remove springs").clicked();
            (apply, close) = action_buttons(ui);
        });
        if apply || remove {
            let r = state.session.assign_line_springs(&frames, (!remove).then_some(form.spring));
            state.apply(r);
        }
        if !open || close {
            self.line = None;
        }
    }

    fn show_area(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.area else { return };
        let naming = crate::terms::naming(&state.model);
        let areas = state.assign_targets().areas;
        let units = state.units();
        let (mut open, mut apply, mut remove, mut close) = (true, false, false, false);
        crate::util::dialog(ctx, "Area springs").open(&mut open).default_width(400.0).show(ctx, |ui| {
            ui.label(format!("{} selected area(s). An elastic foundation under the area: stiffness per unit area (a subgrade modulus).", areas.len()));
            egui::Grid::new("area_springs").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                let a = |k| naming.local_axis(k);
                widgets::quantity_row(ui, &format!("Normal (local {})", a(3)), &mut form.spring.normal, Quantity::UnitWeight, &units);
                widgets::quantity_row(ui, &format!("In plane (local {} and {})", a(1), a(2)), &mut form.spring.in_plane, Quantity::UnitWeight, &units);
            });
            ui.label(
                RichText::new("Lumped to the corners of every analysis element (meshed areas included) by the element's shape functions, like a pressure. Linear, in tension and compression.")
                    .small()
                    .weak(),
            );
            remove = ui.button("Remove springs").clicked();
            (apply, close) = action_buttons(ui);
        });
        if apply || remove {
            let r = state.session.assign_area_springs(&areas, (!remove).then_some(form.spring));
            state.apply(r);
        }
        if !open || close {
            self.area = None;
        }
    }
}
