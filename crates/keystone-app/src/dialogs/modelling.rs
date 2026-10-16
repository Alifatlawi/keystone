//! Assign › Insertion point…, Property modifiers…, Frame local axes…, Joint
//! local axes… and Edit › Align joints…, Trim/extend frames…, Change
//! labels…: small windows over the session's modelling commands (each Apply
//! is one undo step).

use super::*;
use keystone_core::edit::{AlignTarget, LabelOrder, LabelPattern};
use keystone_session::LabelTargets;
use std::collections::BTreeSet;

/// The open modelling windows (`None` when closed).
#[derive(Default)]
pub struct ModellingDialogs {
    insertion: Option<InsertionForm>,
    modifiers: Option<ModifiersForm>,
    frame_axes: Option<FrameAxesForm>,
    joint_axes: Option<JointAxesForm>,
    align: Option<AlignForm>,
    trim: Option<TrimForm>,
    labels: Option<LabelsForm>,
}

struct InsertionForm {
    ins: InsertionPoint,
}

struct ModifiersForm {
    frame: [f64; 8],
    area: [f64; 10],
}

struct FrameAxesForm {
    angle: f64,
    /// 0: angle only, 1: reference vector, 2: reference point.
    mode: usize,
    plane: AxesPlane,
    v: [f64; 3],
}

struct JointAxesForm {
    angles: [f64; 3],
}

struct AlignForm {
    /// 0: coordinate, 1: line, 2: plane.
    mode: usize,
    axis: usize,
    value: f64,
    a: [f64; 3],
    b: [f64; 3],
    normal: [f64; 3],
}

struct TrimForm {
    target: Option<FrameId>,
}

struct LabelsForm {
    /// 0 joints, 1 frames, 2 areas.
    kind: usize,
    prefix: String,
    start: u64,
    step: u64,
    by_position: bool,
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

/// Three length fields in a grid row.
fn xyz(ui: &mut Ui, label: &str, v: &mut [f64; 3], names: [&str; 3], units: &UnitSystem) {
    ui.label(label);
    ui.horizontal(|ui| {
        for k in 0..3 {
            ui.label(names[k]);
            widgets::quantity(ui, &mut v[k], Quantity::Length, units);
        }
    });
    ui.end_row();
}

/// Three plain numbers (directions, angles) in a grid row.
fn three(ui: &mut Ui, label: &str, v: &mut [f64; 3], names: [&str; 3], suffix: &str) {
    ui.label(label);
    ui.horizontal(|ui| {
        for k in 0..3 {
            ui.label(names[k]);
            widgets::formula_value(ui, &mut v[k], suffix, 0.1);
        }
    });
    ui.end_row();
}

/// The OK / Cancel / Apply footer as (apply, close).
fn buttons(ui: &mut Ui) -> (bool, bool) {
    match widgets::action_footer(ui, None) {
        Some(widgets::Footer::Ok) => (true, true),
        Some(widgets::Footer::Apply) => (true, false),
        Some(widgets::Footer::Cancel) => (false, true),
        None => (false, false),
    }
}

impl ModellingDialogs {
    pub fn open_insertion(&mut self, state: &State) {
        let ins = state.selection.frames.first().and_then(|f| state.model.frames.get(*f)).map(|f| f.insertion).unwrap_or_default();
        self.insertion = Some(InsertionForm { ins });
    }

    pub fn open_modifiers(&mut self, state: &State) {
        let frame = state.selection.frames.first().and_then(|f| state.model.frames.get(*f)).and_then(|f| f.modifiers).unwrap_or_default();
        let area = state.selection.areas.first().and_then(|a| state.model.areas.get(*a)).and_then(|a| a.modifiers).unwrap_or_default();
        self.modifiers = Some(ModifiersForm { frame: frame.to_array(), area: area.to_array() });
    }

    pub fn open_frame_axes(&mut self, state: &State) {
        let f = state.selection.frames.first().and_then(|f| state.model.frames.get(*f));
        let (mode, plane, v) = match f.and_then(|f| f.axes_reference) {
            Some(AxesReference { plane, target: AxesTarget::Vector(v) }) => (1, plane, v),
            Some(AxesReference { plane, target: AxesTarget::Point(p) }) => (2, plane, p),
            None => (0, AxesPlane::Plane12, [0.0, 0.0, 1.0]),
        };
        self.frame_axes = Some(FrameAxesForm { angle: f.map_or(0.0, |f| f.angle), mode, plane, v });
    }

    pub fn open_joint_axes(&mut self, state: &State) {
        let angles = state.selection.joints.first().and_then(|j| state.model.joints.get(*j)).and_then(|j| j.local_axes).unwrap_or([0.0; 3]);
        self.joint_axes = Some(JointAxesForm { angles });
    }

    pub fn open_align(&mut self, state: &State) {
        let p = state.selection.joints.first().and_then(|j| state.model.joints.get(*j)).map_or([0.0; 3], |j| j.position);
        let b = [p[0] + 1.0, p[1], p[2]];
        self.align = Some(AlignForm { mode: 0, axis: 2, value: p[2], a: p, b, normal: [0.0, 0.0, 1.0] });
    }

    pub fn open_trim(&mut self, state: &State) {
        self.trim = Some(TrimForm { target: state.selection.frames.last().copied() });
    }

    pub fn open_labels(&mut self, state: &State) {
        let s = &state.selection;
        let kind = if !s.frames.is_empty() {
            1
        } else if !s.areas.is_empty() {
            2
        } else {
            0
        };
        let prefix = ["J", "B", "A"][kind].to_string();
        self.labels = Some(LabelsForm { kind, prefix, start: 1, step: 1, by_position: true });
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        self.show_insertion(ctx, state);
        self.show_modifiers(ctx, state);
        self.show_frame_axes(ctx, state);
        self.show_joint_axes(ctx, state);
        self.show_align(ctx, state);
        self.show_trim(ctx, state);
        self.show_labels(ctx, state);
    }

    fn show_insertion(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.insertion else { return };
        let frames = state.assign_targets().frames;
        let units = state.units();
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Insertion point").open(&mut open).default_width(430.0).show(ctx, |ui| {
            ui.label(format!("{} selected frame(s). The cardinal point of the section lies on the line between the joints.", frames.len()));
            ui.add_space(4.0);
            let ins = &mut form.ins;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Section seen from end i (+2 up)").small().weak());
                    egui::Grid::new("cardinal_grid").spacing([4.0, 4.0]).show(ui, |ui| {
                        for row in [6u8, 3, 0] {
                            for col in 1..=3u8 {
                                let cp = CardinalPoint::from_number(row + col).unwrap_or_default();
                                ui.selectable_value(&mut ins.cardinal, cp, format!("{}", cp.number())).on_hover_text(cp.label());
                            }
                            ui.end_row();
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.selectable_value(&mut ins.cardinal, CardinalPoint::Centroid, "10  Centroid");
                    ui.selectable_value(&mut ins.cardinal, CardinalPoint::ShearCenter, "11  Shear centre");
                    ui.label(RichText::new(ins.cardinal.label()).strong());
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Joint offsets in");
                ui.radio_value(&mut ins.local, false, "global axes");
                ui.radio_value(&mut ins.local, true, "frame local axes");
            });
            let names = if ins.local { ["1", "2", "3"] } else { AXES };
            egui::Grid::new("joint_offsets").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                xyz(ui, "End i", &mut ins.offset_i, names, &units);
                xyz(ui, "End j", &mut ins.offset_j, names, &units);
            });
            ui.checkbox(&mut ins.transform_stiffness, "Transform frame stiffness for the offsets (rigid links)").on_hover_text(
                "On: the analysis connects the section's centroid to the joints by rigid links, so an eccentric \
                 beam couples axial force and bending. Off: the analysis uses the joint line; the offsets only move the drawing.",
            );
            if ui.button("Reset to centroid").clicked() {
                *ins = InsertionPoint::default();
            }
            (apply, close) = buttons(ui);
        });
        if apply {
            let r = state.session.assign_insertion_point(&frames, form.ins);
            state.apply(r);
        }
        if !open || close {
            self.insertion = None;
        }
    }

    fn show_modifiers(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.modifiers else { return };
        let targets = state.assign_targets();
        let frames = targets.frames.clone();
        let areas = targets.areas;
        let (mut open, mut apply, mut remove, mut close) = (true, false, false, false);
        crate::util::dialog(ctx, "Property modifiers").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label("Factors on the section's properties, multiplied with the section's own modifiers (e.g. 0.35 on I33 for cracked beams).");
            ui.label(
                RichText::new("With the direct analysis method its stiffness reductions multiply these again.").small().weak(),
            );
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new(format!("Frames ({})", frames.len())).strong());
                cols[0].add_enabled_ui(!frames.is_empty(), |ui| {
                    modifier_presets(ui, "frame_modifier_preset", StiffnessPreset::for_frames(), |p| {
                        // Stiffness factors only: mass and weight stay as entered.
                        if let Some(m) = p.frame_modifiers() {
                            form.frame[..6].copy_from_slice(&m.to_array()[..6]);
                        }
                    });
                    egui::Grid::new("frame_modifiers").num_columns(2).show(ui, |ui| {
                        for (k, l) in PropertyModifiers::LABELS.iter().enumerate() {
                            ui.label(*l);
                            widgets::formula_value(ui, &mut form.frame[k], "", 0.01);
                            ui.end_row();
                        }
                    });
                });
                cols[1].label(RichText::new(format!("Areas ({})", areas.len())).strong());
                cols[1].add_enabled_ui(!areas.is_empty(), |ui| {
                    modifier_presets(ui, "area_modifier_preset", StiffnessPreset::for_areas(), |p| {
                        if let Some(m) = p.area_modifiers() {
                            form.area[..8].copy_from_slice(&m.to_array()[..8]);
                        }
                    });
                    egui::Grid::new("area_modifiers").num_columns(2).show(ui, |ui| {
                        for (k, l) in ShellModifiers::LABELS.iter().enumerate() {
                            ui.label(*l);
                            widgets::formula_value(ui, &mut form.area[k], "", 0.01);
                            ui.end_row();
                        }
                    });
                });
            });
            remove = ui.button("Remove modifiers").on_hover_text("The selected objects use their sections' modifiers only").clicked();
            (apply, close) = buttons(ui);
        });
        if apply || remove {
            let fm = (!remove).then(|| PropertyModifiers::from_array(form.frame));
            let am = (!remove).then(|| ShellModifiers::from_array(form.area));
            let mut framed = false;
            if !frames.is_empty() {
                let r = state.session.assign_frame_modifiers(&frames, fm);
                framed = matches!(&r, Ok(Some(_)));
                state.apply(r);
            }
            if !areas.is_empty() {
                if framed && am.as_ref().is_none_or(|m| m.validate().is_ok()) {
                    // Frames and areas in one undo step.
                    let am = am.filter(|m| !m.is_one());
                    let what = format!("Assigned modifiers to {} frame(s) and {} area(s)", frames.len(), areas.len());
                    if let Some(c) = state.session.amend_last(&what, |m| {
                        for a in &areas {
                            m.areas[*a].modifiers = am;
                        }
                    }) {
                        state.after_change(c);
                    }
                } else {
                    let r = state.session.assign_area_modifiers(&areas, am);
                    state.apply(r);
                }
            }
        }
        if !open || close {
            self.modifiers = None;
        }
    }

    fn show_frame_axes(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.frame_axes else { return };
        let frames = state.assign_targets().frames;
        let units = state.units();
        let naming = crate::terms::naming(&state.model);
        let a = |k| naming.member_axis(k);
        let frame = crate::terms::object(&state.model, "frame");
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Frame local axes").open(&mut open).default_width(400.0).show(ctx, |ui| {
            ui.label(format!("{} selected {frame}(s). Local {} runs from end i to end j.", frames.len(), a(1)));
            ui.horizontal(|ui| {
                ui.radio_value(&mut form.mode, 0, "Default");
                ui.radio_value(&mut form.mode, 1, "Reference vector");
                ui.radio_value(&mut form.mode, 2, "Reference point");
            });
            egui::Grid::new("frame_axes").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                if form.mode > 0 {
                    ui.label("Plane");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut form.plane, AxesPlane::Plane12, format!("{0}-{1} (local {1} towards it)", a(1), a(2)));
                        ui.radio_value(&mut form.plane, AxesPlane::Plane13, format!("{0}-{1} (local {1} towards it)", a(1), a(3)));
                    });
                    ui.end_row();
                    if form.mode == 1 {
                        three(ui, "Vector", &mut form.v, AXES, "");
                    } else {
                        xyz(ui, "Point", &mut form.v, AXES, &units);
                    }
                }
                ui.label(if form.mode > 0 { "Additional rotation".to_string() } else { format!("Rotation about {}", a(1)) });
                widgets::formula_value(ui, &mut form.angle, "deg", 1.0);
                ui.end_row();
            });
            let hint = match form.mode {
                0 => format!("Local {} lies in the vertical plane through the member, pointing up (global +X for vertical members), turned by the angle.", a(2)),
                1 => "The chosen plane contains the member and the vector; a vector along the member keeps the default.".into(),
                _ => "The chosen plane contains the member and the point (seen from the member's midpoint).".into(),
            };
            ui.label(RichText::new(hint).small().weak());
            (apply, close) = buttons(ui);
        });
        if apply {
            let reference = match form.mode {
                1 => Some(AxesReference { plane: form.plane, target: AxesTarget::Vector(form.v) }),
                2 => Some(AxesReference { plane: form.plane, target: AxesTarget::Point(form.v) }),
                _ => None,
            };
            let r = state.session.assign_frame_axes(&frames, form.angle, reference);
            state.apply(r);
        }
        if !open || close {
            self.frame_axes = None;
        }
    }

    fn show_joint_axes(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.joint_axes else { return };
        let joints = state.assign_targets().joints;
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Joint local axes").open(&mut open).default_width(400.0).show(ctx, |ui| {
            ui.label(format!(
                "{} selected joint(s). Their restraints, springs and imposed displacements act along these axes (an inclined support); \
                 loads and reactions stay in global axes.",
                joints.len()
            ));
            egui::Grid::new("joint_axes").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                three(ui, "Rotations", &mut form.angles, ["A about 3", "B about −2", "C about 1"], "deg");
            });
            ui.label(RichText::new("Applied in turn: A about local 3, then B about local −2 (tilts axis 1 up), then C about local 1.").small().weak());
            if ui.button("Global axes").clicked() {
                form.angles = [0.0; 3];
            }
            (apply, close) = buttons(ui);
        });
        if apply {
            let r = state.session.assign_joint_axes(&joints, Some(form.angles));
            state.apply(r);
        }
        if !open || close {
            self.joint_axes = None;
        }
    }

    fn show_align(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.align else { return };
        let joints = state.selection.joints.clone();
        let units = state.units();
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Align joints").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label(format!("Moves the {} selected joint(s); frames and areas follow them.", joints.len()));
            ui.horizontal(|ui| {
                ui.radio_value(&mut form.mode, 0, "To a coordinate");
                ui.radio_value(&mut form.mode, 1, "Onto a line");
                ui.radio_value(&mut form.mode, 2, "Onto a plane");
            });
            egui::Grid::new("align").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| match form.mode {
                0 => {
                    ui.label("Coordinate");
                    ui.horizontal(|ui| {
                        for (k, n) in AXES.iter().enumerate() {
                            ui.radio_value(&mut form.axis, k, *n);
                        }
                        ui.label("=");
                        widgets::quantity(ui, &mut form.value, Quantity::Length, &units);
                    });
                    ui.end_row();
                }
                1 => {
                    xyz(ui, "Through", &mut form.a, AXES, &units);
                    xyz(ui, "and", &mut form.b, AXES, &units);
                }
                _ => {
                    xyz(ui, "Through", &mut form.a, AXES, &units);
                    three(ui, "Normal", &mut form.normal, AXES, "");
                }
            });
            ui.label(RichText::new("Joints move straight to the nearest point; joints that end up together are not merged (use Connect).").small().weak());
            (apply, close) = buttons(ui);
        });
        if apply {
            let target = match form.mode {
                0 => AlignTarget::Coordinate { axis: form.axis, value: form.value },
                1 => AlignTarget::Line { a: form.a, b: form.b },
                _ => AlignTarget::Plane { point: form.a, normal: form.normal },
            };
            let r = state.session.align_joints(&joints, target);
            if matches!(r, Ok(None)) {
                state.status = "Align joints: the joints are there already".into();
            }
            state.apply(r);
        }
        if !open || close {
            self.align = None;
        }
    }

    fn show_trim(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.trim else { return };
        let frames = state.selection.frames.clone();
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Trim/extend frames").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.label("The selected frames are trimmed or extended to the target: the end nearer to where they meet it moves there.");
            ui.horizontal(|ui| {
                ui.label("Target frame");
                let name = form.target.map_or("(pick)".to_string(), |f| state.model.frames.name_of(f).to_string());
                egui::ComboBox::from_id_salt("trim_target").selected_text(name).show_ui(ui, |ui| {
                    for &f in &frames {
                        ui.selectable_value(&mut form.target, Some(f), state.model.frames.name_of(f));
                    }
                });
            });
            ui.label(RichText::new("The target is not split; the analysis connects the new ends to it. Frames that cannot reach it are left alone.").small().weak());
            (apply, close) = buttons(ui);
        });
        if apply {
            match form.target {
                Some(t) => {
                    let others: BTreeSet<FrameId> = frames.iter().copied().filter(|&f| f != t).collect();
                    let r = state.session.trim_extend_frames(&others, t);
                    state.apply(r);
                }
                None => state.status = "Trim/extend: pick the target frame".into(),
            }
        }
        if !open || close {
            self.trim = None;
        }
    }

    fn show_labels(&mut self, ctx: &Context, state: &mut State) {
        let Some(form) = &mut self.labels else { return };
        let sel = state.selection.clone();
        let (mut open, mut apply, mut close) = (true, false, false);
        crate::util::dialog(ctx, "Change labels").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Rename the selected");
                ui.radio_value(&mut form.kind, 0, format!("joints ({})", sel.joints.len()));
                ui.radio_value(&mut form.kind, 1, format!("frames ({})", sel.frames.len()));
                ui.radio_value(&mut form.kind, 2, format!("areas ({})", sel.areas.len()));
            });
            egui::Grid::new("labels").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label("Prefix");
                ui.text_edit_singleline(&mut form.prefix);
                ui.end_row();
                ui.label("First number");
                ui.add(egui::DragValue::new(&mut form.start).range(0..=u32::MAX as u64));
                ui.end_row();
                ui.label("Step");
                ui.add(egui::DragValue::new(&mut form.step).range(1..=1000));
                ui.end_row();
                ui.label("Order");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut form.by_position, true, "by position (X, then Y, then Z)");
                    ui.radio_value(&mut form.by_position, false, "creation");
                });
                ui.end_row();
            });
            let example = format!("{}{}, {}{}, …", form.prefix, form.start, form.prefix, form.start + form.step);
            ui.label(RichText::new(format!("New labels: {example}")).small().weak());
            (apply, close) = buttons(ui);
        });
        if apply {
            let pattern = LabelPattern {
                prefix: form.prefix.trim().to_string(),
                start: form.start,
                step: form.step.max(1),
                order: if form.by_position { LabelOrder::Coordinates } else { LabelOrder::Creation },
            };
            let targets = match form.kind {
                0 => LabelTargets::Joints(sel.joints.iter().copied().collect()),
                1 => LabelTargets::Frames(sel.frames.iter().copied().collect()),
                _ => LabelTargets::Areas(sel.areas.iter().copied().collect()),
            };
            let r = state.session.change_labels(&targets, &pattern);
            state.apply(r);
        }
        if !open || close {
            self.labels = None;
        }
    }
}

/// A cracked-stiffness preset box (ACI 318-19 Table 6.6.3.1.1(a), EN
/// 1998-1 4.3.1(7)): picking one fills the stiffness factors; the hover
/// note says where it comes from and what it changes.
fn modifier_presets(ui: &mut Ui, salt: &str, presets: impl Iterator<Item = StiffnessPreset>, mut pick: impl FnMut(StiffnessPreset)) {
    ui.push_id(salt, |ui| {
        ui.menu_button("Cracked stiffness preset…", |ui| {
            for p in presets {
                if ui.button(p.label()).on_hover_text(p.note()).clicked() {
                    pick(p);
                    ui.close();
                }
            }
        });
    });
}
