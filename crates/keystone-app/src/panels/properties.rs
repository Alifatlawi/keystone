//! Properties panel: the editable properties of the current selection.
//!
//! Shared values are shown as they are; values that differ between the selected
//! objects of a kind show as "varies". Editing a field sets that one property on
//! every selected object of the kind in a single undoable edit.

use crate::panels::{self, Inspector};
use crate::state::{ResultView, Selection, State};
use eframe::egui::{self, Checkbox, Id, RichText, TextEdit, Ui};
use keystone_core::*;
use crate::util::fmt_num;
use keystone_solver::{AnalysisResults, StaticResult};

// ---------------------------------------------------------------------------
// Shared / varies summarisation
// ---------------------------------------------------------------------------

/// The value of one property over a group of objects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Shared<T> {
    /// No objects.
    Empty,
    /// All objects have this value.
    One(T),
    /// At least two objects differ.
    Varies,
}

impl<T: PartialEq + Copy> Shared<T> {
    /// Single pass over `items`, stopping at the first difference.
    pub(crate) fn of<O>(items: &[O], f: impl Fn(&O) -> T) -> Self {
        let mut it = items.iter();
        let Some(first) = it.next() else { return Self::Empty };
        let v = f(first);
        if it.all(|o| f(o) == v) { Self::One(v) } else { Self::Varies }
    }

    pub(crate) fn map<U>(self, f: impl Fn(T) -> U) -> Shared<U> {
        match self {
            Self::Empty => Shared::Empty,
            Self::One(v) => Shared::One(f(v)),
            Self::Varies => Shared::Varies,
        }
    }
}

type Joints<'a> = Vec<&'a Joint>;
type Frames<'a> = Vec<(FrameId, &'a Frame)>;
type Areas<'a> = Vec<(AreaId, &'a Area)>;

fn joints_of<'a>(model: &'a Model, sel: &Selection) -> Joints<'a> {
    sel.joints.iter().filter_map(|&j| model.joints.get(j)).collect()
}

fn frames_of<'a>(model: &'a Model, sel: &Selection) -> Frames<'a> {
    sel.frames.iter().filter_map(|&f| model.frames.get(f).map(|x| (f, x))).collect()
}

fn areas_of<'a>(model: &'a Model, sel: &Selection) -> Areas<'a> {
    sel.areas.iter().filter_map(|&a| model.areas.get(a).map(|x| (a, x))).collect()
}

/// Shared/varies summary of the selected joints.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct JointSummary {
    pub n: usize,
    pub pos: [Shared<f64>; 3],
    pub restraint: [Shared<bool>; 6],
    pub spring: [Shared<f64>; 6],
    pub mass: [Shared<f64>; 6],
    pub diaphragm: Shared<Option<DiaphragmId>>,
}

impl JointSummary {
    pub(crate) fn new(joints: &[&Joint]) -> Self {
        Self {
            n: joints.len(),
            pos: std::array::from_fn(|k| Shared::of(joints, |j| j.position[k])),
            restraint: std::array::from_fn(|k| Shared::of(joints, |j| j.restraint[k])),
            spring: std::array::from_fn(|k| Shared::of(joints, |j| j.spring[k])),
            mass: std::array::from_fn(|k| Shared::of(joints, |j| j.mass[k])),
            diaphragm: Shared::of(joints, |j| j.diaphragm),
        }
    }
}

/// Shared/varies summary of the selected frames.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameSummary {
    pub n: usize,
    pub section: Shared<SectionId>,
    pub auto_select: Shared<Option<SectionListId>>,
    pub angle: Shared<f64>,
    pub rel_i: [Shared<bool>; 6],
    pub rel_j: [Shared<bool>; 6],
    pub off_i: Shared<f64>,
    pub off_j: Shared<f64>,
    pub rigid: Shared<f64>,
    pub length: Shared<f64>,
    pub joint_i: Shared<JointId>,
    pub joint_j: Shared<JointId>,
}

impl FrameSummary {
    pub(crate) fn new(model: &Model, frames: &[(FrameId, &Frame)]) -> Self {
        Self {
            n: frames.len(),
            section: Shared::of(frames, |f| f.1.section),
            auto_select: Shared::of(frames, |f| f.1.auto_select),
            angle: Shared::of(frames, |f| f.1.angle),
            rel_i: std::array::from_fn(|k| Shared::of(frames, |f| f.1.releases.i[k])),
            rel_j: std::array::from_fn(|k| Shared::of(frames, |f| f.1.releases.j[k])),
            off_i: Shared::of(frames, |f| f.1.offsets.i),
            off_j: Shared::of(frames, |f| f.1.offsets.j),
            rigid: Shared::of(frames, |f| f.1.offsets.rigid_factor),
            length: Shared::of(frames, |f| model.frame_length(f.0)),
            joint_i: Shared::of(frames, |f| f.1.joint_i),
            joint_j: Shared::of(frames, |f| f.1.joint_j),
        }
    }
}

/// Shared/varies summary of the selected areas.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AreaSummary {
    pub n: usize,
    pub section: Shared<ShellSectionId>,
    pub area: Shared<f64>,
    pub total_area: f64,
}

impl AreaSummary {
    pub(crate) fn new(model: &Model, areas: &[(AreaId, &Area)]) -> Self {
        let value = |a: &(AreaId, &Area)| model.area_size(a.0);
        Self {
            n: areas.len(),
            section: Shared::of(areas, |a| a.1.section),
            area: Shared::of(areas, value),
            total_area: areas.iter().map(value).sum(),
        }
    }
}

// ---------------------------------------------------------------------------
// Edits
// ---------------------------------------------------------------------------

/// One property change applied to every selected object of its kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Change {
    JointPos(usize, f64),
    JointRestraint(usize, bool),
    JointSpring(usize, f64),
    JointMass(usize, f64),
    JointDiaphragm(Option<DiaphragmId>),
    FrameSection(SectionId),
    FrameAutoSelect(Option<SectionListId>),
    FrameAngle(f64),
    FrameRelease { end_j: bool, dof: usize, on: bool },
    FrameOffset { end_j: bool, value: f64 },
    FrameRigid(f64),
    /// The segments of the selected curved frames.
    FrameCurveSegments(keystone_core::CurveSegments),
    /// The selected curved frames become straight.
    FrameStraighten,
    AreaSection(ShellSectionId),
}

impl Change {
    pub(crate) fn describe(&self) -> &'static str {
        match self {
            Self::JointPos(..) => "Set joint coordinate",
            Self::JointRestraint(..) => "Set joint restraint",
            Self::JointSpring(..) => "Set joint spring",
            Self::JointMass(..) => "Set joint mass",
            Self::JointDiaphragm(..) => "Set joint diaphragm",
            Self::FrameSection(..) => "Set frame section",
            Self::FrameAutoSelect(..) => "Set auto-select list",
            Self::FrameAngle(..) => "Set frame angle",
            Self::FrameRelease { .. } => "Set frame release",
            Self::FrameOffset { .. } => "Set frame end offset",
            Self::FrameRigid(..) => "Set rigid-zone factor",
            Self::FrameCurveSegments(..) => "Set curved frame segments",
            Self::FrameStraighten => "Made frames straight",
            Self::AreaSection(..) => "Set area section",
        }
    }

    /// Sets the property on all selected objects of the right kind, leaving everything else alone.
    pub(crate) fn apply(&self, model: &mut Model, sel: &Selection) {
        match *self {
            Self::JointPos(..)
            | Self::JointRestraint(..)
            | Self::JointSpring(..)
            | Self::JointMass(..)
            | Self::JointDiaphragm(..) => {
                for &id in &sel.joints {
                    let Some(j) = model.joints.get_mut(id) else { continue };
                    match *self {
                        Self::JointPos(k, v) => j.position[k] = v,
                        Self::JointRestraint(k, v) => j.restraint[k] = v,
                        Self::JointSpring(k, v) => j.spring[k] = v.max(0.0),
                        Self::JointMass(k, v) => j.mass[k] = v.max(0.0),
                        Self::JointDiaphragm(d) => j.diaphragm = d,
                        _ => {}
                    }
                }
            }
            Self::AreaSection(s) => {
                for &id in &sel.areas {
                    if let Some(a) = model.areas.get_mut(id) {
                        a.section = s;
                    }
                }
            }
            _ => {
                for &id in &sel.frames {
                    let Some(f) = model.frames.get_mut(id) else { continue };
                    match *self {
                        Self::FrameSection(s) => f.section = s,
                        Self::FrameAutoSelect(l) => f.auto_select = l,
                        Self::FrameAngle(a) => f.angle = a,
                        Self::FrameRelease { end_j, dof, on } => {
                            if end_j {
                                f.releases.j[dof] = on
                            } else {
                                f.releases.i[dof] = on
                            }
                        }
                        Self::FrameOffset { end_j, value } => {
                            if end_j {
                                f.offsets.j = value.max(0.0)
                            } else {
                                f.offsets.i = value.max(0.0)
                            }
                        }
                        Self::FrameRigid(r) => f.offsets.rigid_factor = r.clamp(0.0, 1.0),
                        Self::FrameCurveSegments(seg) => {
                            if let Some(c) = f.curve.as_mut() {
                                c.segments = seg;
                            }
                        }
                        Self::FrameStraighten => f.curve = None,
                        _ => {}
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Field widgets
// ---------------------------------------------------------------------------

pub(crate) fn varies_text() -> RichText {
    RichText::new("varies").italics().weak()
}

/// Numeric text field. Shows the shared value or an empty field with a "varies"
/// hint; returns the new SI value when an edit is committed (Enter or focus loss).
pub(crate) fn num_field(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, label: Option<Id>, v: Shared<f64>, q: Quantity, units: &UnitSystem) -> Option<f64> {
    let id = ui.make_persistent_id(salt);
    let shown = match v {
        Shared::One(x) => fmt_num(units.to_display(q, x)),
        _ => String::new(),
    };
    let draft: Option<String> = ui.data(|d| d.get_temp(id));
    let mut buf = draft.unwrap_or_else(|| shown.clone());
    let te = TextEdit::singleline(&mut buf).id(id).desired_width(64.0).hint_text(varies_text());
    let mut resp: egui::Response = (*te.show(ui).response).clone();
    if let Some(l) = label {
        resp = resp.labelled_by(l);
    }
    // Entering the field selects its value, so typing replaces it.
    if resp.gained_focus() {
        if let Some(mut st) = TextEdit::load_state(ui.ctx(), id) {
            let n = buf.chars().count();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
            TextEdit::store_state(ui.ctx(), id, st);
        }
    }
    let mut out = None;
    if resp.lost_focus() {
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if !escaped && buf.trim() != shown {
            if let Ok(x) = buf.trim().parse::<f64>() {
                if x.is_finite() {
                    out = Some(units.from_display(q, x));
                }
            }
        }
        ui.data_mut(|d| d.remove::<String>(id));
    } else if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    out
}

/// Checkbox that shows an indeterminate state for mixed values.
pub(crate) fn tri_check(ui: &mut Ui, v: Shared<bool>, text: &str) -> Option<bool> {
    let mixed = v == Shared::Varies;
    let mut on = matches!(v, Shared::One(true));
    let r = ui.add(Checkbox::new(&mut on, text).indeterminate(mixed));
    r.changed().then_some(on)
}

/// Combo box over an arena's items (plus an optional "None" entry).
fn combo<I: EntityId, T: Named>(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    cur: Shared<Option<I>>,
    items: &Arena<I, T>,
    none_label: Option<&str>,
) -> Option<Option<I>> {
    let text = match cur {
        Shared::One(Some(id)) => RichText::new(items.get(id).map(|t| t.name()).unwrap_or("?")),
        Shared::One(None) => RichText::new(none_label.unwrap_or("-")),
        _ => varies_text(),
    };
    let mut chosen = None;
    egui::ComboBox::from_id_salt(salt).selected_text(text).show_ui(ui, |ui| {
        if let Some(n) = none_label {
            if ui.selectable_label(cur == Shared::One(None), n).clicked() {
                chosen = Some(None);
            }
        }
        for (id, item) in items.iter() {
            if ui.selectable_label(cur == Shared::One(Some(id)), item.name()).clicked() {
                chosen = Some(Some(id));
            }
        }
    });
    chosen
}

fn read_only(ui: &mut Ui, label: &str, v: Shared<f64>, q: Quantity, units: &UnitSystem) {
    ui.label(label);
    match v {
        Shared::One(x) => ui.label(units.format_with_unit(q, x)),
        _ => ui.label(varies_text()),
    };
    ui.end_row();
}

fn joint_name(model: &Model, v: Shared<JointId>) -> RichText {
    match v {
        Shared::One(j) => RichText::new(model.joints.name_of(j)),
        _ => varies_text(),
    }
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

/// The right-hand panel: properties of the selection, then the assign tools.
pub(crate) fn panel(ui: &mut Ui, state: &mut State, inspector: &mut Inspector) {
    egui::ScrollArea::vertical().id_salt("properties_scroll").show(ui, |ui| {
        // Keep the panel at the width it was given instead of growing to fit the content.
        ui.set_max_width(ui.available_width());
        properties(ui, state);
        ui.add_space(6.0);
        egui::CollapsingHeader::new("Assign tools").id_salt("assign_tools").default_open(false).show(ui, |ui| {
            panels::inspector(ui, state, inspector);
        });
    });
}

/// The properties block alone.
pub(crate) fn properties(ui: &mut Ui, state: &mut State) {
    ui.heading("Properties");
    let sel = state.selection.clone();
    if sel.is_empty() {
        ui.label(RichText::new("Nothing selected. Select objects to see and edit their properties.").weak());
        return;
    }
    let units = state.units();
    let mut changes: Vec<Change> = Vec::new();
    {
        let model = &state.model;
        let results = state.results.as_deref();
        let source = result_source(state);
        let joints = joints_of(model, &sel);
        let frames = frames_of(model, &sel);
        let areas = areas_of(model, &sel);
        if !joints.is_empty() {
            joint_group(ui, model, &sel, &joints, &units, results, source, &mut changes);
        }
        if !frames.is_empty() {
            frame_group(ui, model, &sel, &frames, &units, results, source, &mut changes);
        }
        if !areas.is_empty() {
            area_group(ui, model, &areas, &mut changes);
            if let (Some(res), Some(src)) = (results, source) {
                area_spring_results(ui, model, &sel, res, src, &units);
            }
        }
    }
    // One undoable edit for everything changed this frame.
    if let Some(first) = changes.first() {
        let desc = format!("{} ({} object(s))", first.describe(), sel.joints.len() + sel.frames.len() + sel.areas.len());
        state.edit(&desc, |m| {
            for c in &changes {
                c.apply(m, &sel);
            }
        });
    }
    if !sel.load_areas.is_empty() {
        crate::panels::floor_loads::group(ui, state, &sel.load_areas);
    }
    // Design overwrites of the selected frames (design settings, not model edits).
    if !sel.frames.is_empty() {
        crate::design::props::design_group(ui, state, &sel.frames);
    }
}

fn result_source(state: &State) -> Option<ResultSource> {
    let res = state.results.as_deref()?;
    match state.result_view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => Some(s),
        _ => keystone_io::tables::results::static_sources(&state.model, res).first().map(|s| s.0),
    }
}

fn group_title(kind: &str, n: usize, name: Option<&str>) -> String {
    match (n, name) {
        (1, Some(nm)) => format!("{kind} {nm}"),
        _ => format!("{kind} ({n} selected)"),
    }
}

#[allow(clippy::too_many_arguments)]
fn joint_group(
    ui: &mut Ui,
    model: &Model,
    sel: &Selection,
    joints: &[&Joint],
    units: &UnitSystem,
    results: Option<&AnalysisResults>,
    source: Option<ResultSource>,
    changes: &mut Vec<Change>,
) {
    let s = JointSummary::new(joints);
    let title = group_title(crate::terms::object(model, "Joint"), s.n, joints.first().map(|j| j.name.as_str()));
    let dofs = crate::terms::global_dofs(model);
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_joint").default_open(true).show(ui, |ui| {
        egui::Grid::new("props_joint_pos").num_columns(2).show(ui, |ui| {
            for (k, n) in ["X", "Y", "Z"].iter().enumerate() {
                let l = ui.label(format!("{n} ({})", Quantity::Length.label(units)));
                if let Some(v) = num_field(ui, ("jpos", k), Some(l.id), s.pos[k], Quantity::Length, units) {
                    changes.push(Change::JointPos(k, v));
                }
                ui.end_row();
            }
            ui.label("Diaphragm");
            if let Some(d) = combo(ui, "props_diaphragm", s.diaphragm, &model.diaphragms, Some("None")) {
                changes.push(Change::JointDiaphragm(d));
            }
            ui.end_row();
            text_row(
                ui,
                "Local axes",
                joints.iter().map(|j| match j.rotation().and(j.local_axes) {
                    None => "global".to_string(),
                    Some(a) => format!("A {}°, B {}°, C {}°", fmt_angle(a[0]), fmt_angle(a[1]), fmt_angle(a[2])),
                }),
                "Supports and springs act along the joint's local axes (Assign › Joint local axes…)",
            );
            if !model.constraints.is_empty() || joints.iter().any(|j| !j.constraints.is_empty()) {
                text_row(
                    ui,
                    "Constraints",
                    joints.iter().map(|j| {
                        if j.constraints.is_empty() {
                            "none".to_string()
                        } else {
                            j.constraints.iter().map(|c| model.constraints.name_of(*c)).collect::<Vec<_>>().join(", ")
                        }
                    }),
                    "Joint constraints this joint belongs to (Assign › Joint › Constraints…)",
                );
            }
        });
        ui.add_space(4.0);
        egui::Grid::new("props_joint_dofs").num_columns(4).spacing([8.0, 3.0]).show(ui, |ui| {
            ui.label(RichText::new("DOF").weak());
            ui.label(RichText::new("Fixed").weak());
            ui.label(RichText::new("Spring").weak());
            ui.label(RichText::new("Mass").weak());
            ui.end_row();
            for k in 0..6 {
                let (sq, mq) = if k < 3 {
                    (Quantity::TranslationalStiffness, Quantity::Mass)
                } else {
                    (Quantity::RotationalStiffness, Quantity::MassMomentOfInertia)
                };
                ui.label(dofs[k]).on_hover_text(format!("Spring in {}, mass in {}", sq.label(units), mq.label(units)));
                if let Some(v) = tri_check(ui, s.restraint[k], "") {
                    changes.push(Change::JointRestraint(k, v));
                }
                if let Some(v) = num_field(ui, ("jspring", k), None, s.spring[k], sq, units) {
                    changes.push(Change::JointSpring(k, v));
                }
                if let Some(v) = num_field(ui, ("jmass", k), None, s.mass[k], mq, units) {
                    changes.push(Change::JointMass(k, v));
                }
                ui.end_row();
            }
        });
        ui.label(
            RichText::new(format!(
                // Two lines: one long line would set the panel's width.
                "Spring: {} / {}\nMass: {} / {}",
                Quantity::TranslationalStiffness.label(units),
                Quantity::RotationalStiffness.label(units),
                Quantity::Mass.label(units),
                Quantity::MassMomentOfInertia.label(units)
            ))
            .small()
            .weak(),
        );
        if let (Some(res), Some(src)) = (results, source) {
            joint_results(ui, model, sel, res, src, units);
        }
    });
}

fn side_results(res: &AnalysisResults, src: ResultSource) -> Vec<&StaticResult> {
    match res.envelope(src) {
        Some((a, b)) if res.is_envelope(src) => vec![a, b],
        Some((a, _)) => vec![a],
        None => Vec::new(),
    }
}

/// Min/max of component `k` over a stream of 6-vectors.
fn range_of<'a>(it: impl Iterator<Item = &'a [f64; 6]>, k: usize) -> Option<(f64, f64)> {
    it.map(|v| v[k]).fold(None, |acc, x| match acc {
        None => Some((x, x)),
        Some((lo, hi)) => Some((lo.min(x), hi.max(x))),
    })
}

fn result_grid(ui: &mut Ui, id: &str, labels: &[&str], qs: &[Quantity], ranges: &[Option<(f64, f64)>], single: bool, units: &UnitSystem) {
    egui::Grid::new(id).num_columns(3).spacing([10.0, 2.0]).show(ui, |ui| {
        ui.label("");
        if single {
            ui.label(RichText::new("Value").weak());
        } else {
            ui.label(RichText::new("Min").weak());
            ui.label(RichText::new("Max").weak());
        }
        ui.end_row();
        // Round-off is judged against the largest value of the same quantity in the grid.
        let peak = |q: Quantity| {
            qs.iter()
                .zip(ranges)
                .filter(|(qq, _)| **qq == q)
                .filter_map(|(_, r)| *r)
                .map(|(lo, hi)| units.to_display(q, lo).abs().max(units.to_display(q, hi).abs()))
                .fold(0.0, f64::max)
        };
        for ((l, q), r) in labels.iter().zip(qs).zip(ranges) {
            ui.label(*l);
            match r {
                Some((lo, hi)) => {
                    let p = peak(*q);
                    let f = |v: f64| RichText::new(crate::util::fmt_result(units, units.to_display(*q, v), p, *q)).monospace();
                    if single {
                        ui.label(f(*hi));
                    } else {
                        ui.label(f(*lo));
                        ui.label(f(*hi));
                    }
                }
                None => {
                    ui.label("-");
                }
            }
            ui.end_row();
        }
    });
}

fn joint_results(ui: &mut Ui, model: &Model, sel: &Selection, res: &AnalysisResults, src: ResultSource, units: &UnitSystem) {
    let sides = side_results(res, src);
    if sides.is_empty() {
        return;
    }
    let disp: Vec<&[f64; 6]> = sides.iter().flat_map(|r| sel.joints.iter().filter_map(|j| r.displacements.get(j))).collect();
    let react: Vec<&[f64; 6]> = sides.iter().flat_map(|r| sel.joints.iter().filter_map(|j| r.reactions.get(j))).collect();
    if disp.is_empty() {
        return;
    }
    let single = sel.joints.len() == 1 && sides.len() == 1;
    ui.add_space(4.0);
    let title = format!("Results: {}", model.source_name(src));
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_joint_res").default_open(true).show(ui, |ui| {
        ui.label(RichText::new(format!("Displacements ({} / {})", units.label(Quantity::Displacement), units.label(Quantity::Rotation))).weak());
        let q = [
            Quantity::Displacement,
            Quantity::Displacement,
            Quantity::Displacement,
            Quantity::Rotation,
            Quantity::Rotation,
            Quantity::Rotation,
        ];
        let r: Vec<_> = (0..6).map(|k| range_of(disp.iter().copied(), k)).collect();
        result_grid(ui, "props_jdisp", &crate::terms::global_dofs(model), &q, &r, single, units);
        if !react.is_empty() {
            ui.label(RichText::new(format!("Reactions ({} / {})", units.label(Quantity::Force), units.label(Quantity::Moment))).weak());
            let q = [Quantity::Force, Quantity::Force, Quantity::Force, Quantity::Moment, Quantity::Moment, Quantity::Moment];
            let r: Vec<_> = (0..6).map(|k| range_of(react.iter().copied(), k)).collect();
            result_grid(ui, "props_jreact", &["FX", "FY", "FZ", "MX", "MY", "MZ"], &q, &r, single, units);
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn frame_group(
    ui: &mut Ui,
    model: &Model,
    sel: &Selection,
    frames: &[(FrameId, &Frame)],
    units: &UnitSystem,
    results: Option<&AnalysisResults>,
    source: Option<ResultSource>,
    changes: &mut Vec<Change>,
) {
    let s = FrameSummary::new(model, frames);
    let title = group_title(crate::terms::object(model, "Frame"), s.n, frames.first().map(|f| f.1.name.as_str()));
    let force_names = crate::terms::forces(model);
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_frame").default_open(true).show(ui, |ui| {
        egui::Grid::new("props_frame_main").num_columns(2).show(ui, |ui| {
            ui.label("Section");
            if let Some(Some(id)) = combo(ui, "props_fsection", s.section.map(Some), &model.sections, None) {
                changes.push(Change::FrameSection(id));
            }
            ui.end_row();
            ui.label("Auto-select");
            if let Some(l) = combo(ui, "props_fautoselect", s.auto_select, &model.section_lists, Some("None")) {
                changes.push(Change::FrameAutoSelect(l));
            }
            ui.end_row();
            member_set_row(ui, model, frames, units);
            let l = ui.label("Angle (deg)");
            if let Some(v) = num_field(ui, "fangle", Some(l.id), s.angle, Quantity::Angle, units) {
                changes.push(Change::FrameAngle(v));
            }
            ui.end_row();
            let l = ui.label(format!("Offset I ({})", Quantity::Length.label(units)));
            if let Some(v) = num_field(ui, "foff_i", Some(l.id), s.off_i, Quantity::Length, units) {
                changes.push(Change::FrameOffset { end_j: false, value: v });
            }
            ui.end_row();
            let l = ui.label(format!("Offset J ({})", Quantity::Length.label(units)));
            if let Some(v) = num_field(ui, "foff_j", Some(l.id), s.off_j, Quantity::Length, units) {
                changes.push(Change::FrameOffset { end_j: true, value: v });
            }
            ui.end_row();
            let l = ui.label("Rigid factor");
            if let Some(v) = num_field(ui, "frigid", Some(l.id), s.rigid, Quantity::Dimensionless, units) {
                changes.push(Change::FrameRigid(v));
            }
            ui.end_row();
            text_row(ui, "Insertion point", frames.iter().map(|f| insertion_text(&f.1.insertion)), "Assign › Insertion point…");
            text_row(
                ui,
                "Modifiers",
                frames.iter().map(|f| modifier_text(&PropertyModifiers::LABELS, f.1.modifiers.map(|m| m.to_array()).as_ref().map(|a| &a[..]))),
                "Assigned property modifiers (Assign › Property modifiers…), on top of the section's",
            );
            if frames.iter().any(|f| f.1.line_spring.is_some()) {
                text_row(
                    ui,
                    "Line springs",
                    frames.iter().map(|f| line_spring_text(f.1.line_spring.as_ref(), units)),
                    "Elastic foundation per unit length (Assign › Frame › Line springs…)",
                );
            }
            if frames.iter().any(|f| f.1.axes_reference.is_some()) {
                text_row(
                    ui,
                    "Local axes",
                    frames.iter().map(|f| match f.1.axes_reference {
                        None => "angle".to_string(),
                        Some(r) => format!("{} plane by reference", if r.plane == AxesPlane::Plane12 { "1-2" } else { "1-3" }),
                    }),
                    "Assign › Frame local axes…",
                );
            }
            read_only(ui, "Length", s.length, Quantity::Length, units);
            curve_rows(ui, model, frames, units, changes);
            ui.label("Joint I");
            ui.label(joint_name(model, s.joint_i));
            ui.end_row();
            ui.label("Joint J");
            ui.label(joint_name(model, s.joint_j));
            ui.end_row();
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Releases").weak());
        egui::Grid::new("props_frame_rel").num_columns(3).spacing([14.0, 3.0]).show(ui, |ui| {
            ui.label("");
            ui.label(RichText::new("End I").weak());
            ui.label(RichText::new("End J").weak());
            ui.end_row();
            for k in 0..6 {
                ui.label(force_names[k]);
                if let Some(on) = tri_check(ui, s.rel_i[k], "") {
                    changes.push(Change::FrameRelease { end_j: false, dof: k, on });
                }
                if let Some(on) = tri_check(ui, s.rel_j[k], "") {
                    changes.push(Change::FrameRelease { end_j: true, dof: k, on });
                }
                ui.end_row();
            }
        });
        if let (Some(res), Some(src)) = (results, source) {
            frame_results(ui, model, sel, res, src, units);
        }
    });
}

/// Rows of curved frames: the arc, its segments (editable) and "Make straight".
fn curve_rows(ui: &mut Ui, model: &Model, frames: &[(FrameId, &Frame)], units: &UnitSystem, changes: &mut Vec<Change>) {
    let curved: Vec<(FrameId, &Frame)> = frames.iter().copied().filter(|f| model.frame_is_curved(f.0)).collect();
    if curved.is_empty() {
        return;
    }
    text_row(
        ui,
        "Curve",
        frames.iter().map(|f| match model.frame_arc(f.0) {
            Some(arc) => format!("arc, R = {}, {:.1}°", units.format_with_unit(Quantity::Length, arc.radius), arc.angle.to_degrees()),
            None => "straight".to_string(),
        }),
        "A circular arc between the joints (Draw › Draw curved frame); length and loads are measured along its segments",
    );
    let counts = Shared::of(&curved, |f| (model.frame_points(f.0).len() - 1) as f64);
    let l = ui.label("Segments");
    if let Some(v) = num_field(ui, "fcurve_n", Some(l.id), counts, Quantity::Dimensionless, units) {
        let n = (v.round() as u32).clamp(1, keystone_core::model::curve::MAX_SEGMENTS as u32);
        changes.push(Change::FrameCurveSegments(keystone_core::CurveSegments::Count(n)));
    }
    ui.end_row();
    ui.label("");
    if ui.button("Make straight").on_hover_text("The selected curved frames become straight frames between their joints").clicked() {
        changes.push(Change::FrameStraighten);
    }
    ui.end_row();
}

/// A read-only text row showing the value shared by every selected object,
/// or "varies".
fn text_row(ui: &mut Ui, label: &str, mut values: impl Iterator<Item = String>, hint: &str) {
    ui.label(label);
    let first = values.next().unwrap_or_default();
    if values.all(|v| v == first) {
        ui.label(first).on_hover_text(hint);
    } else {
        ui.label(varies_text()).on_hover_text(hint);
    }
    ui.end_row();
}

/// "k2 5000 kN/m², k3 2000 kN/m²" (or kX, kY, kZ), "none".
fn line_spring_text(s: Option<&LineSpring>, units: &UnitSystem) -> String {
    let Some(s) = s.filter(|s| !s.is_zero()) else { return "none".into() };
    let names = if s.global { ["kX", "kY", "kZ"] } else { ["k1", "k2", "k3"] };
    let rot = if s.global { ["krX", "krY", "krZ"] } else { ["kr1", "kr2", "kr3"] };
    let q = Quantity::RotationalStiffnessPerLength;
    let parts: Vec<String> = (0..3)
        .filter(|&k| s.stiffness[k] != 0.0)
        .map(|k| format!("{} {} {}", names[k], fmt_num(units.to_display(Quantity::Pressure, s.stiffness[k])), Quantity::Pressure.label(units)))
        .chain((0..3).filter(|&k| s.rotation[k] != 0.0).map(|k| format!("{} {} {}", rot[k], fmt_num(units.to_display(q, s.rotation[k])), q.label(units))))
        .collect();
    parts.join(", ")
}

/// "normal 50000 kN/m³, in plane 1000 kN/m³", "none".
fn area_spring_text(s: Option<&AreaSpring>, units: &UnitSystem) -> String {
    let Some(s) = s.filter(|s| !s.is_zero()) else { return "none".into() };
    let q = Quantity::UnitWeight;
    let mut parts = vec![format!("normal {} {}", fmt_num(units.to_display(q, s.normal)), q.label(units))];
    if s.in_plane != 0.0 {
        parts.push(format!("in plane {} {}", fmt_num(units.to_display(q, s.in_plane)), q.label(units)));
    }
    parts.join(", ")
}

fn fmt_angle(v: f64) -> String {
    crate::util::fmt_num(v)
}

fn insertion_text(ins: &InsertionPoint) -> String {
    let mut s = format!("{} {}", ins.cardinal.number(), ins.cardinal.label().to_lowercase());
    if ins.offset_i != [0.0; 3] || ins.offset_j != [0.0; 3] {
        s.push_str(" + joint offsets");
    }
    if ins.is_eccentric() && !ins.transform_stiffness {
        s.push_str(" (drawing only)");
    }
    s
}

/// The factors that are not 1 ("I33 0.35"), or "none".
fn modifier_text(labels: &[&str], values: Option<&[f64]>) -> String {
    let Some(values) = values else { return "none".into() };
    let parts: Vec<String> = labels
        .iter()
        .zip(values)
        .filter(|(_, v)| **v != 1.0)
        .map(|(l, v)| format!("{l} {}", crate::util::fmt_num(*v)))
        .collect();
    if parts.is_empty() { "none".into() } else { parts.join(", ") }
}

/// The member set of the selected frames (read-only; sets are edited with
/// Design > Member sets and in the member sets table).
fn member_set_row(ui: &mut Ui, model: &Model, frames: &[(FrameId, &Frame)], units: &UnitSystem) {
    ui.label("Member set");
    if model.member_sets.is_empty() {
        ui.label(RichText::new("None").weak());
        ui.end_row();
        return;
    }
    let index = model.member_set_index();
    match Shared::of(frames, |f| index.get(&f.0).copied()) {
        Shared::One(Some(id)) => {
            let set = &model.member_sets[id];
            let detail = match model.member_set_layout(id) {
                Ok(l) => format!(
                    "{} frames, L = {} {}",
                    set.frames.len(),
                    crate::util::fmt_num(units.to_display(Quantity::Length, l.length)),
                    units.length.label()
                ),
                Err(e) => format!("not one member: {e}"),
            };
            ui.label(&set.name).on_hover_text(format!("Designed as one member: {detail}"));
        }
        Shared::One(None) | Shared::Empty => {
            ui.label(RichText::new("None").weak());
        }
        Shared::Varies => {
            ui.label(varies_text());
        }
    }
    ui.end_row();
}

fn frame_results(ui: &mut Ui, model: &Model, sel: &Selection, res: &AnalysisResults, src: ResultSource, units: &UnitSystem) {
    let sides = side_results(res, src);
    let forces: Vec<&[f64; 6]> =
        sides.iter().flat_map(|r| sel.frames.iter().filter_map(|f| r.frames.get(f))).flat_map(|fr| fr.forces.iter()).collect();
    if forces.is_empty() {
        return;
    }
    ui.add_space(4.0);
    let title = format!("Results: {}", model.source_name(src));
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_frame_res").default_open(true).show(ui, |ui| {
        ui.label(RichText::new("Member forces, all stations: min / max").weak());
        let q = [Quantity::Force, Quantity::Force, Quantity::Force, Quantity::Moment, Quantity::Moment, Quantity::Moment];
        let r: Vec<_> = (0..6).map(|k| range_of(forces.iter().copied(), k)).collect();
        result_grid(ui, "props_fforces", &crate::terms::forces(model), &q, &r, false, units);
        // Line springs: force per length along the frames (local axes) and
        // the resultant on each (global, about the middle of the frame).
        let springs: Vec<(FrameId, &keystone_solver::LineSpringResult)> =
            sides.iter().flat_map(|r| sel.frames.iter().filter_map(|f| r.line_springs.get(f).map(|s| (*f, s)))).collect();
        if !springs.is_empty() {
            let ml = format!("{}-{}/{}", units.force.label(), units.length.label(), units.length.label());
            ui.label(RichText::new(format!("Line spring forces per length ({} / {ml}): min / max", units.label(Quantity::ForcePerLength))).weak())
                .on_hover_text("What the springs exert on the frame, in its local axes; every station (Results tables…, Line spring forces).");
            let per: Vec<&[f64; 6]> = springs.iter().flat_map(|(_, s)| s.per_length.iter()).collect();
            let q = [Quantity::ForcePerLength, Quantity::ForcePerLength, Quantity::ForcePerLength, Quantity::Force, Quantity::Force, Quantity::Force];
            let r: Vec<_> = (0..6).map(|k| range_of(per.iter().copied(), k)).collect();
            let a = |k| crate::terms::naming(model).member_axis(k).to_string();
            let labels = [format!("q{}", a(1)), format!("q{}", a(2)), format!("q{}", a(3)), format!("m{}", a(1)), format!("m{}", a(2)), format!("m{}", a(3))];
            let labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            result_grid(ui, "props_fsprings", &labels, &q, &r, false, units);
            spring_resultants(ui, "props_fspring_total", springs.iter().map(|(f, s)| keystone_solver::resultant_about(&s.total, keystone_io::tables::results::frame_spring_centre(model, *f))).collect(), units);
        }
    });
}

/// The resultant of springs on the selection: one value, or min / max over
/// several objects and envelope sides.
fn spring_resultants(ui: &mut Ui, id: &str, totals: Vec<[f64; 6]>, units: &UnitSystem) {
    ui.label(RichText::new(format!("Spring resultant ({} / {}), about the object's centre", units.label(Quantity::Force), units.label(Quantity::Moment))).weak());
    let q = [Quantity::Force, Quantity::Force, Quantity::Force, Quantity::Moment, Quantity::Moment, Quantity::Moment];
    let r: Vec<_> = (0..6).map(|k| range_of(totals.iter(), k)).collect();
    result_grid(ui, id, &["FX", "FY", "FZ", "MX", "MY", "MZ"], &q, &r, totals.len() == 1, units);
}

/// Area spring forces of the selected areas in the result shown.
fn area_spring_results(ui: &mut Ui, model: &Model, sel: &Selection, res: &AnalysisResults, src: ResultSource, units: &UnitSystem) {
    let sides = side_results(res, src);
    let springs: Vec<(AreaId, &keystone_solver::AreaSpringResult)> =
        sides.iter().flat_map(|r| sel.areas.iter().filter_map(|a| r.area_springs.get(a).map(|s| (*a, s)))).collect();
    if springs.is_empty() {
        return;
    }
    ui.add_space(4.0);
    let title = format!("Results: {}", model.source_name(src));
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_area_res").default_open(true).show(ui, |ui| {
        ui.label(RichText::new(format!("Area spring forces per area ({}): min / max", units.label(Quantity::Pressure))).weak())
            .on_hover_text("What the springs exert on the area, in its local axes, mean per analysis element (Results tables…, Area spring forces).");
        let per: Vec<[f64; 6]> = springs.iter().flat_map(|(_, s)| s.per_area.iter().map(|v| [v[0], v[1], v[2], 0.0, 0.0, 0.0])).collect();
        let q = [Quantity::Pressure; 3];
        let r: Vec<_> = (0..3).map(|k| range_of(per.iter(), k)).collect();
        let a = |k| crate::terms::naming(model).local_axis(k).to_string();
        let labels = [format!("s{}", a(1)), format!("s{}", a(2)), format!("s{}", a(3))];
        let labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        result_grid(ui, "props_asprings", &labels, &q, &r, false, units);
        spring_resultants(ui, "props_aspring_total", springs.iter().map(|(a, s)| keystone_solver::resultant_about(&s.total, keystone_io::tables::results::area_spring_centre(model, *a))).collect(), units);
    });
}

fn area_group(ui: &mut Ui, model: &Model, areas: &[(AreaId, &Area)], changes: &mut Vec<Change>) {
    let s = AreaSummary::new(model, areas);
    let units = &model.display_units;
    let title = group_title(crate::terms::object(model, "Area"), s.n, areas.first().map(|a| a.1.name.as_str()));
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_area").default_open(true).show(ui, |ui| {
        egui::Grid::new("props_area_main").num_columns(2).show(ui, |ui| {
            ui.label("Shell section");
            if let Some(Some(id)) = combo(ui, "props_asection", s.section.map(Some), &model.shell_sections, None) {
                changes.push(Change::AreaSection(id));
            }
            ui.end_row();
            // The material belongs to the section; shown here for orientation.
            ui.label("Material");
            let mat = match s.section {
                Shared::One(sec) => model
                    .shell_sections
                    .get(sec)
                    .and_then(|x| model.materials.get(x.material))
                    .map(|m| RichText::new(m.name.as_str()))
                    .unwrap_or_else(varies_text),
                _ => varies_text(),
            };
            ui.label(mat);
            ui.end_row();
            text_row(
                ui,
                "Modifiers",
                areas.iter().map(|a| modifier_text(&ShellModifiers::LABELS, a.1.modifiers.map(|m| m.to_array()).as_ref().map(|x| &x[..]))),
                "Assigned stiffness modifiers (Assign › Property modifiers…), on top of the shell section's",
            );
            if areas.iter().any(|a| a.1.springs.is_some()) {
                text_row(
                    ui,
                    "Area springs",
                    areas.iter().map(|a| area_spring_text(a.1.springs.as_ref(), units)),
                    "Elastic foundation per unit area (Assign › Area › Area springs…)",
                );
            }
            if areas.iter().any(|a| !a.1.edges.is_empty()) {
                text_row(
                    ui,
                    "Area edges",
                    areas.iter().map(|a| a.1.edges.iter().map(|e| e.summary(model)).collect::<Vec<_>>().join("; ")),
                    "Line supports and line hinges along the area's edges (Assign › Area › Area edges…)",
                );
            }
            if let Shared::One(sec) = s.section {
                if let Some(x) = model.shell_sections.get(sec).filter(|x| x.ribs.is_some()) {
                    ui.label("Slab");
                    ui.label(format!("{}, depth {}", x.type_label(), units.format_with_unit(Quantity::SectionDimension, x.depth())));
                    ui.end_row();
                }
            }
            read_only(ui, "Area", s.area, Quantity::Area, units);
            if s.n > 1 {
                read_only(ui, "Total area", Shared::One(s.total_area), Quantity::Area, units);
            }
            ui.label("Joints");
            if s.n == 1 {
                let a = areas[0].1;
                ui.label(a.joints.iter().map(|&j| model.joints.name_of(j)).collect::<Vec<_>>().join(", "));
            } else {
                ui.label(varies_text());
            }
            ui.end_row();
            // Analysis-time meshing (shown once any selected area is meshed).
            let meshes = Shared::of(areas, |a| model.area_mesh(a.0));
            if !matches!(meshes, Shared::One(m) if m.method.is_none()) {
                ui.label("Mesh").on_hover_text("Assign › Area mesh…");
                match meshes {
                    Shared::One(m) => {
                        let own = areas.iter().all(|a| a.1.mesh.is_some());
                        ui.label(if own { m.describe() } else { format!("{} (model default)", m.describe()) });
                    }
                    _ => {
                        ui.label(varies_text());
                    }
                }
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> (Model, Vec<FrameId>) {
        let m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let ids: Vec<FrameId> = m.frames.iter().map(|(i, _)| i).collect();
        (m, ids)
    }

    #[test]
    fn shared_values() {
        assert_eq!(Shared::of(&[] as &[f64], |x| *x), Shared::Empty);
        assert_eq!(Shared::of(&[2.0, 2.0, 2.0], |x| *x), Shared::One(2.0));
        assert_eq!(Shared::of(&[2.0, 2.0, 3.0], |x| *x), Shared::Varies);
        assert_eq!(Shared::One(1).map(|x| x + 1), Shared::One(2));
    }

    #[test]
    fn frame_summary_and_edit() {
        let (mut m, ids) = model();
        let sel = Selection { frames: ids.iter().copied().collect(), ..Default::default() };
        let s = FrameSummary::new(&m, &frames_of(&m, &sel));
        assert_eq!(s.angle, Shared::One(0.0));
        assert_eq!(s.length, Shared::Varies, "columns and beams differ in length");
        Change::FrameAngle(30.0).apply(&mut m, &sel);
        Change::FrameRelease { end_j: true, dof: 5, on: true }.apply(&mut m, &sel);
        let s = FrameSummary::new(&m, &frames_of(&m, &sel));
        assert_eq!(s.angle, Shared::One(30.0));
        assert_eq!(s.rel_j[5], Shared::One(true));
        assert_eq!(s.rel_j[4], Shared::One(false), "other releases untouched");
        // A frame outside the change's selection is untouched.
        let one = Selection { frames: [ids[0]].into(), ..Default::default() };
        Change::FrameAngle(10.0).apply(&mut m, &one);
        let s = FrameSummary::new(&m, &frames_of(&m, &sel));
        assert_eq!(s.angle, Shared::Varies);
        assert_eq!(s.rel_j[5], Shared::One(true));
    }

    #[test]
    fn joint_summary_and_edit() {
        let (mut m, _) = model();
        let ids: Vec<JointId> = m.joints.iter().map(|(i, _)| i).collect();
        let sel = Selection { joints: ids.iter().copied().collect(), ..Default::default() };
        let s = JointSummary::new(&joints_of(&m, &sel));
        assert_eq!(s.pos[0], Shared::Varies);
        Change::JointRestraint(2, true).apply(&mut m, &sel);
        Change::JointSpring(0, -5.0).apply(&mut m, &sel);
        let s = JointSummary::new(&joints_of(&m, &sel));
        assert_eq!(s.restraint[2], Shared::One(true));
        assert_eq!(s.spring[0], Shared::One(0.0), "negative stiffness is clamped");
        assert_eq!(s.diaphragm, Shared::One(None));
    }

    #[test]
    fn large_selection_is_fast() {
        let (mut m, ids) = model();
        let sec = m.frames[ids[0]].section;
        for k in 0..5000 {
            m.add_frame_between([100.0 + k as f64, 0.0, 0.0], [100.0 + k as f64, 0.0, 3.0], sec);
        }
        let new: Vec<FrameId> = m.frames.iter().map(|(i, _)| i).skip(ids.len()).collect();
        let sel = Selection { frames: new.into_iter().collect(), ..Default::default() };
        let t = std::time::Instant::now();
        let s = FrameSummary::new(&m, &frames_of(&m, &sel));
        assert_eq!(s.n, 5000);
        assert_eq!(s.length, Shared::One(3.0));
        assert_eq!(s.section, Shared::One(sec));
        assert!(t.elapsed().as_millis() < 500);
    }
}
