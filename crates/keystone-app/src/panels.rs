//! Side panels: the model explorer (left) and the inspector (right), which
//! assigns properties and loads to the selection and controls result display.

use crate::state::*;
use crate::widgets;
use eframe::egui::{self, RichText, Ui};
use keystone_core::*;
use keystone_io::tables::fmt_num;
use keystone_solver::FORCE_LABELS;
use std::collections::BTreeSet;

// ---------------------------------------------------------------------------------------------
// Explorer
// ---------------------------------------------------------------------------------------------

pub fn explorer(ui: &mut Ui, state: &mut State) {
    egui::ScrollArea::vertical().id_salt("explorer").show(ui, |ui| {
        ui.heading(&state.model.title);
        let m = &state.model;
        ui.label(format!("{} joints · {} frames", m.joints.len(), m.frames.len()));
        ui.separator();

        egui::CollapsingHeader::new(format!("Sections ({})", m.sections.len())).default_open(true).show(ui, |ui| {
            let mut select: Option<SectionId> = None;
            for (id, s) in m.sections.iter() {
                ui.horizontal(|ui| {
                    let n = m.frames.values().filter(|f| f.section == id).count();
                    let active = state.active_section == Some(id);
                    if ui.selectable_label(active, format!("{}  ({n})", s.name)).on_hover_text("Click to make this the drawing section").clicked() {
                        state.active_section = Some(id);
                    }
                    if ui.small_button("select").on_hover_text("Select all frames with this section").clicked() {
                        select = Some(id);
                    }
                });
            }
            if let Some(id) = select {
                state.selection.clear();
                state.selection.frames = state.model.frames.iter().filter(|(_, f)| f.section == id).map(|(i, _)| i).collect();
            }
        });

        let m = &state.model;
        egui::CollapsingHeader::new(format!("Load patterns ({})", m.patterns.len())).default_open(true).show(ui, |ui| {
            let mut show = state.display.loads;
            for (id, p) in m.patterns.iter() {
                let n = m.joint_loads.iter().filter(|l| l.pattern == id).count()
                    + m.frame_loads.iter().filter(|l| l.pattern == id).count();
                let on = show == Some(id);
                if ui.selectable_label(on, format!("{}  [{}]  {} load(s)", p.name, p.kind.label(), n)).on_hover_text("Show this pattern's loads").clicked() {
                    show = if on { None } else { Some(id) };
                }
            }
            state.display.loads = show;
        });

        let m = &state.model;
        egui::CollapsingHeader::new(format!("Load cases ({})", m.cases.len())).default_open(true).show(ui, |ui| {
            for c in m.cases.values() {
                ui.label(format!("{}  — {}", c.name, c.type_label()));
            }
        });
        egui::CollapsingHeader::new(format!("Combinations ({})", m.combos.len())).default_open(false).show(ui, |ui| {
            for c in m.combos.values() {
                ui.label(format!("{}  — {}", c.name, c.kind.label()));
            }
        });

        ui.separator();
        ui.label(RichText::new("Display").strong());
        let d = &mut state.display;
        ui.checkbox(&mut d.show_joints, "Joints");
        ui.checkbox(&mut d.joint_labels, "Joint labels");
        ui.checkbox(&mut d.frame_labels, "Frame labels");
        ui.checkbox(&mut d.section_labels, "Section names");
        ui.checkbox(&mut d.local_axes, "Frame local axes");
        ui.checkbox(&mut state.camera.perspective, "Perspective");
    });
}

// ---------------------------------------------------------------------------------------------
// Inspector
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameLoadForm {
    Uniform,
    Trapezoidal,
    Point,
    Temperature,
}

pub struct Inspector {
    restraint: [bool; 6],
    spring: [f64; 6],
    joint_mass: [f64; 6],
    load_pattern: Option<PatternId>,
    joint_load: [f64; 6],
    section: Option<SectionId>,
    releases: Releases,
    angle: f64,
    offsets: EndOffsets,
    frame_form: FrameLoadForm,
    direction: LoadDirection,
    w: [f64; 2],
    range: [f64; 2],
    point_at: f64,
    point_value: f64,
    delta_t: f64,
    coords: [f64; 3],
    coords_for: Option<JointId>,
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            restraint: restraint::FIXED,
            spring: [0.0; 6],
            joint_mass: [0.0; 6],
            load_pattern: None,
            joint_load: [0.0; 6],
            section: None,
            releases: Releases::NONE,
            angle: 0.0,
            offsets: EndOffsets::default(),
            frame_form: FrameLoadForm::Uniform,
            direction: LoadDirection::Gravity,
            w: [10.0e3, 10.0e3],
            range: [0.0, 1.0],
            point_at: 0.5,
            point_value: 10.0e3,
            delta_t: 20.0,
            coords: [0.0; 3],
            coords_for: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Add,
    Replace,
    Delete,
}

fn mode_buttons(ui: &mut Ui) -> Option<Mode> {
    let mut out = None;
    ui.horizontal(|ui| {
        if ui.button("Add").clicked() {
            out = Some(Mode::Add);
        }
        if ui.button("Replace").on_hover_text("Remove existing loads of this kind in the pattern first").clicked() {
            out = Some(Mode::Replace);
        }
        if ui.button("Delete").on_hover_text("Remove loads of this kind in the pattern").clicked() {
            out = Some(Mode::Delete);
        }
    });
    out
}

pub fn inspector(ui: &mut Ui, state: &mut State, f: &mut Inspector) {
    egui::ScrollArea::vertical().id_salt("inspector").show(ui, |ui| {
        if state.results.is_some() {
            results_controls(ui, state);
            ui.separator();
        }
        let units = state.units();
        let nj = state.selection.joints.len();
        let nf = state.selection.frames.len();
        ui.heading("Selection");
        if nj + nf == 0 {
            ui.label("Nothing selected. Click objects or drag a box (left->right: window, right->left: crossing).");
            ui.add_space(6.0);
            ui.label(RichText::new("Navigation").strong());
            ui.label("Wheel: zoom · Middle-drag: pan · Right-drag: rotate (3D)");
            return;
        }
        ui.label(format!("{nj} joint(s), {nf} frame(s)"));
        ui.horizontal(|ui| {
            if ui.button("Clear").clicked() {
                state.selection.clear();
            }
            if ui.button("Delete").clicked() {
                state.delete_selection();
            }
        });
        if f.load_pattern.is_none_or(|p| !state.model.patterns.contains(p)) {
            f.load_pattern = state.model.patterns.first_id();
        }
        if nj > 0 {
            joint_forms(ui, state, f, &units);
        }
        if !state.selection.frames.is_empty() {
            frame_forms(ui, state, f, &units);
        }
    });
}

fn joint_forms(ui: &mut Ui, state: &mut State, f: &mut Inspector, units: &UnitSystem) {
    let joints: BTreeSet<JointId> = state.selection.joints.clone();
    ui.separator();
    ui.label(RichText::new("Joints").strong());

    if joints.len() == 1 {
        let id = *joints.iter().next().unwrap();
        if f.coords_for != Some(id) {
            f.coords = state.model.joints[id].position;
            f.coords_for = Some(id);
        }
        egui::CollapsingHeader::new("Coordinates").default_open(true).show(ui, |ui| {
            egui::Grid::new("coords").num_columns(2).show(ui, |ui| {
                for (k, n) in ["X", "Y", "Z"].iter().enumerate() {
                    widgets::quantity_row(ui, n, &mut f.coords[k], Quantity::Length, units);
                }
            });
            if ui.button("Move joint").clicked() {
                let p = f.coords;
                state.edit("Moved joint", |m| m.joints[id].position = p);
            }
        });
    }

    egui::CollapsingHeader::new("Restraints").default_open(true).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.small_button("Fixed").clicked() {
                f.restraint = restraint::FIXED;
            }
            if ui.small_button("Pinned").clicked() {
                f.restraint = restraint::PINNED;
            }
            if ui.small_button("Roller").clicked() {
                f.restraint = restraint::ROLLER_Z;
            }
            if ui.small_button("Free").clicked() {
                f.restraint = restraint::FREE;
            }
        });
        ui.horizontal(|ui| {
            for (k, n) in DOF_LABELS.iter().enumerate() {
                ui.checkbox(&mut f.restraint[k], *n);
            }
        });
        if ui.button("Assign restraints").clicked() {
            let r = f.restraint;
            state.edit("Assigned restraints", |m| {
                for &j in &joints {
                    m.joints[j].restraint = r;
                }
            });
        }
    });

    egui::CollapsingHeader::new("Springs").default_open(false).show(ui, |ui| {
        egui::Grid::new("springs").num_columns(2).show(ui, |ui| {
            for k in 0..6 {
                let q = if k < 3 { Quantity::TranslationalStiffness } else { Quantity::RotationalStiffness };
                widgets::quantity_row(ui, DOF_LABELS[k], &mut f.spring[k], q, units);
            }
        });
        if ui.button("Assign springs").clicked() {
            let s = f.spring;
            state.edit("Assigned springs", |m| {
                for &j in &joints {
                    m.joints[j].spring = s;
                }
            });
        }
    });

    egui::CollapsingHeader::new("Additional mass").default_open(false).show(ui, |ui| {
        egui::Grid::new("jmass").num_columns(2).show(ui, |ui| {
            for k in 0..6 {
                let q = if k < 3 { Quantity::Mass } else { Quantity::MassMomentOfInertia };
                widgets::quantity_row(ui, DOF_LABELS[k], &mut f.joint_mass[k], q, units);
            }
        });
        if ui.button("Assign mass").clicked() {
            let s = f.joint_mass;
            state.edit("Assigned joint mass", |m| {
                for &j in &joints {
                    m.joints[j].mass = s;
                }
            });
        }
    });

    egui::CollapsingHeader::new("Joint loads").default_open(true).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Pattern");
            widgets::pick(ui, "jl_pattern", &mut f.load_pattern, &state.model.patterns);
        });
        egui::Grid::new("jloads").num_columns(2).show(ui, |ui| {
            for (k, n) in ["Fx", "Fy", "Fz", "Mx", "My", "Mz"].iter().enumerate() {
                let q = if k < 3 { Quantity::Force } else { Quantity::Moment };
                widgets::quantity_row(ui, n, &mut f.joint_load[k], q, units);
            }
        });
        if let (Some(mode), Some(pattern)) = (mode_buttons(ui), f.load_pattern) {
            let values = f.joint_load;
            state.edit("Assigned joint loads", |m| {
                if matches!(mode, Mode::Replace | Mode::Delete) {
                    m.joint_loads.retain(|l| !(l.pattern == pattern && joints.contains(&l.joint)));
                }
                if matches!(mode, Mode::Add | Mode::Replace) {
                    for &j in &joints {
                        m.add_joint_load(pattern, j, values);
                    }
                }
            });
        }
    });
}

fn frame_forms(ui: &mut Ui, state: &mut State, f: &mut Inspector, units: &UnitSystem) {
    let frames: BTreeSet<FrameId> = state.selection.frames.clone();
    ui.separator();
    ui.label(RichText::new("Frames").strong());
    if frames.len() == 1 {
        let id = *frames.iter().next().unwrap();
        let fr = &state.model.frames[id];
        ui.label(format!(
            "Frame {}: joints {} -> {}, L = {} {}",
            fr.name,
            state.model.joints.name_of(fr.joint_i),
            state.model.joints.name_of(fr.joint_j),
            fmt_num(units.to_display(Quantity::Length, state.model.frame_length(id))),
            units.length.label()
        ));
    }

    egui::CollapsingHeader::new("Section").default_open(true).show(ui, |ui| {
        if f.section.is_none_or(|s| !state.model.sections.contains(s)) {
            f.section = state.active_section;
        }
        ui.horizontal(|ui| {
            widgets::pick(ui, "frame_section", &mut f.section, &state.model.sections);
            if ui.button("Assign").clicked() {
                if let Some(s) = f.section {
                    state.edit("Assigned section", |m| {
                        for &id in &frames {
                            m.frames[id].section = s;
                        }
                    });
                }
            }
        });
    });

    egui::CollapsingHeader::new("End releases").default_open(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.small_button("Pinned both ends").clicked() {
                f.releases = Releases::PINNED;
            }
            if ui.small_button("None").clicked() {
                f.releases = Releases::NONE;
            }
        });
        egui::Grid::new("releases").num_columns(7).show(ui, |ui| {
            ui.label("");
            for n in FORCE_LABELS {
                ui.label(n);
            }
            ui.end_row();
            ui.label("End i");
            for k in 0..6 {
                ui.checkbox(&mut f.releases.i[k], "");
            }
            ui.end_row();
            ui.label("End j");
            for k in 0..6 {
                ui.checkbox(&mut f.releases.j[k], "");
            }
            ui.end_row();
        });
        if ui.button("Assign releases").clicked() {
            let r = f.releases;
            state.edit("Assigned releases", |m| {
                for &id in &frames {
                    m.frames[id].releases = r;
                }
            });
        }
    });

    egui::CollapsingHeader::new("Local axes & end offsets").default_open(false).show(ui, |ui| {
        egui::Grid::new("axes").num_columns(2).show(ui, |ui| {
            widgets::quantity_row(ui, "Rotation angle", &mut f.angle, Quantity::Angle, units);
            widgets::quantity_row(ui, "Offset at i", &mut f.offsets.i, Quantity::Length, units);
            widgets::quantity_row(ui, "Offset at j", &mut f.offsets.j, Quantity::Length, units);
            ui.label("Rigid-zone factor");
            ui.add(egui::DragValue::new(&mut f.offsets.rigid_factor).range(0.0..=1.0).speed(0.01));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("Assign angle").clicked() {
                let a = f.angle;
                state.edit("Assigned local axis angle", |m| {
                    for &id in &frames {
                        m.frames[id].angle = a;
                    }
                });
            }
            if ui.button("Assign offsets").clicked() {
                let o = f.offsets;
                state.edit("Assigned end offsets", |m| {
                    for &id in &frames {
                        m.frames[id].offsets = o;
                    }
                });
            }
        });
    });

    egui::CollapsingHeader::new("Frame loads").default_open(true).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Pattern");
            widgets::pick(ui, "fl_pattern", &mut f.load_pattern, &state.model.patterns);
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut f.frame_form, FrameLoadForm::Uniform, "Uniform");
            ui.selectable_value(&mut f.frame_form, FrameLoadForm::Trapezoidal, "Trapezoidal");
            ui.selectable_value(&mut f.frame_form, FrameLoadForm::Point, "Point");
            ui.selectable_value(&mut f.frame_form, FrameLoadForm::Temperature, "Temperature");
        });
        egui::Grid::new("floads").num_columns(2).show(ui, |ui| {
            if f.frame_form != FrameLoadForm::Temperature {
                ui.label("Direction");
                egui::ComboBox::from_id_salt("fl_dir").selected_text(f.direction.label()).show_ui(ui, |ui| {
                    for d in LoadDirection::ALL {
                        ui.selectable_value(&mut f.direction, d, d.label());
                    }
                });
                ui.end_row();
            }
            match f.frame_form {
                FrameLoadForm::Uniform => {
                    if widgets::quantity_row(ui, "Load", &mut f.w[0], Quantity::ForcePerLength, units).changed() {
                        f.w[1] = f.w[0];
                    }
                }
                FrameLoadForm::Trapezoidal => {
                    ui.label("Start (relative)");
                    ui.add(egui::DragValue::new(&mut f.range[0]).range(0.0..=1.0).speed(0.01));
                    ui.end_row();
                    ui.label("End (relative)");
                    ui.add(egui::DragValue::new(&mut f.range[1]).range(0.0..=1.0).speed(0.01));
                    ui.end_row();
                    widgets::quantity_row(ui, "Load at start", &mut f.w[0], Quantity::ForcePerLength, units);
                    widgets::quantity_row(ui, "Load at end", &mut f.w[1], Quantity::ForcePerLength, units);
                }
                FrameLoadForm::Point => {
                    ui.label("At (relative)");
                    ui.add(egui::DragValue::new(&mut f.point_at).range(0.0..=1.0).speed(0.01));
                    ui.end_row();
                    widgets::quantity_row(ui, "Force", &mut f.point_value, Quantity::Force, units);
                }
                FrameLoadForm::Temperature => {
                    widgets::quantity_row(ui, "Temperature change", &mut f.delta_t, Quantity::TemperatureChange, units);
                }
            }
        });
        if let (Some(mode), Some(pattern)) = (mode_buttons(ui), f.load_pattern) {
            let kind = match f.frame_form {
                FrameLoadForm::Uniform => FrameLoadKind::uniform(f.direction, f.w[0]),
                FrameLoadForm::Trapezoidal => FrameLoadKind::Distributed {
                    direction: f.direction,
                    start: f.range[0],
                    end: f.range[1],
                    value_start: f.w[0],
                    value_end: f.w[1],
                },
                FrameLoadForm::Point => FrameLoadKind::Point { direction: f.direction, at: f.point_at, value: f.point_value },
                FrameLoadForm::Temperature => FrameLoadKind::Temperature { delta: f.delta_t },
            };
            let same_kind = |a: &FrameLoadKind, b: &FrameLoadKind| std::mem::discriminant(a) == std::mem::discriminant(b);
            state.edit("Assigned frame loads", |m| {
                if matches!(mode, Mode::Replace | Mode::Delete) {
                    m.frame_loads.retain(|l| !(l.pattern == pattern && frames.contains(&l.frame) && same_kind(&l.kind, &kind)));
                }
                if matches!(mode, Mode::Add | Mode::Replace) {
                    for &id in &frames {
                        m.add_frame_load(pattern, id, kind.clone());
                    }
                }
            });
            state.display.loads = Some(pattern);
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Results controls
// ---------------------------------------------------------------------------------------------

fn results_controls(ui: &mut Ui, state: &mut State) {
    let Some(res) = state.results.clone() else { return };
    ui.heading("Results");
    let model = &state.model;
    let sources = keystone_io::tables::static_sources(model, &res);
    let modal_cases: Vec<(CaseId, String)> =
        model.cases.iter().filter(|(id, _)| res.modal(*id).is_some()).map(|(id, c)| (id, c.name.clone())).collect();
    let default_src = sources.first().map(|s| s.0);

    let current_src = match state.result_view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) => Some(s),
        _ => default_src,
    };
    let mut view = state.result_view;
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(view == ResultView::None, "Model").clicked() {
            view = ResultView::None;
        }
        if let Some(src) = current_src {
            if ui.selectable_label(matches!(view, ResultView::Deformed(_)), "Deformed").clicked() {
                view = ResultView::Deformed(src);
            }
            if ui.selectable_label(matches!(view, ResultView::Forces(..)), "Forces").clicked() {
                view = ResultView::Forces(src, 5);
            }
            if ui.selectable_label(matches!(view, ResultView::Reactions(_)), "Reactions").clicked() {
                view = ResultView::Reactions(src);
            }
        }
        if let Some((case, _)) = modal_cases.first() {
            if ui.selectable_label(matches!(view, ResultView::Mode(..)), "Modes").clicked() {
                view = ResultView::Mode(*case, 0);
            }
        }
    });

    match &mut view {
        ResultView::Deformed(src) | ResultView::Forces(src, _) | ResultView::Reactions(src) => {
            let name = model.source_name(*src).to_string();
            egui::ComboBox::from_id_salt("result_source").selected_text(name).width(200.0).show_ui(ui, |ui| {
                for (s, n) in &sources {
                    ui.selectable_value(src, *s, n);
                }
            });
        }
        ResultView::Mode(case, k) => {
            egui::ComboBox::from_id_salt("modal_case").selected_text(model.cases.name_of(*case).to_string()).show_ui(ui, |ui| {
                for (id, n) in &modal_cases {
                    ui.selectable_value(case, *id, n);
                }
            });
            if let Some(m) = res.modal(*case) {
                let n = m.modes.len();
                if n > 0 {
                    let mut one_based = *k + 1;
                    ui.horizontal(|ui| {
                        ui.label("Mode");
                        if ui.small_button("<").clicked() && one_based > 1 {
                            one_based -= 1;
                        }
                        ui.add(egui::DragValue::new(&mut one_based).range(1..=n));
                        if ui.small_button(">").clicked() && one_based < n {
                            one_based += 1;
                        }
                        ui.label(format!("of {n}"));
                    });
                    *k = one_based - 1;
                    let mode = &m.modes[*k];
                    ui.label(format!("T = {} s   f = {} Hz", fmt_num(mode.period), fmt_num(mode.frequency)));
                    ui.label(format!(
                        "Mass ratio UX {:.3}  UY {:.3}  UZ {:.3}",
                        mode.mass_ratio[0], mode.mass_ratio[1], mode.mass_ratio[2]
                    ));
                }
            }
            ui.checkbox(&mut state.display.animate, "Animate");
        }
        ResultView::None => {}
    }
    if let ResultView::Forces(_, comp) = &mut view {
        ui.horizontal(|ui| {
            for (k, n) in FORCE_LABELS.iter().enumerate() {
                ui.selectable_value(comp, k, *n);
            }
        });
        ui.checkbox(&mut state.display.fill_diagrams, "Fill diagrams");
        ui.checkbox(&mut state.display.show_values, "Show values");
    }
    if view != ResultView::None {
        ui.horizontal(|ui| {
            ui.label("Scale");
            ui.add(egui::Slider::new(&mut state.display.scale, 0.05..=20.0).logarithmic(true));
        });
    }
    state.result_view = view;
}
