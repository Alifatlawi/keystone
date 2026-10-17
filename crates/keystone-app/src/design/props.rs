//! The "Design" group of the properties panel: design results of the
//! selected frames and their per-member design overwrites (shared values
//! shown, differing ones as "varies"; an edit applies to every selected
//! frame of the matching material).

use super::{DesignKind, row_of, steel_code_label};
use crate::panels::properties::{Shared, num_field, tri_check, varies_text};
use crate::state::State;
use eframe::egui::{self, Id, RichText, TextEdit, Ui};
use keystone_core::*;
use keystone_design::concrete::aci318::{BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteMemberType, FlangeInput, NominalCover, SecondOrderMethod, SwayMagnification};
use keystone_design::steel::en1993::Ec3Params;
use keystone_design::{AngleCompression, AngleLeg, CheckStatus, ConcreteCode, DesignCode, SteelDesignParams};
use std::collections::BTreeSet;

type AiscEdit = Box<dyn Fn(&mut SteelDesignParams)>;
type Ec3Edit = Box<dyn Fn(&mut Ec3Params)>;
type AciEdit = Box<dyn Fn(&mut ConcreteDesignParams)>;

#[derive(Default)]
struct Edits {
    aisc: Vec<AiscEdit>,
    ec3: Vec<Ec3Edit>,
    aci: Vec<AciEdit>,
    reset: bool,
}

fn material_of(model: &Model, f: FrameId) -> Option<MaterialKind> {
    let fr = model.frames.get(f)?;
    Some(model.materials.get(model.sections.get(fr.section)?.material)?.kind)
}

/// How the member sets of the selected steel frames use the overwrites.
fn member_set_notes(model: &Model, s: &keystone_design::DesignSettings, steel: &[FrameId]) -> Vec<String> {
    if model.member_sets.is_empty() {
        return Vec::new();
    }
    let index = model.member_set_index();
    let sets: BTreeSet<MemberSetId> = steel.iter().filter_map(|f| index.get(f).copied()).collect();
    sets.into_iter()
        .take(3)
        .map(|id| {
            let name = model.member_sets.name_of(id);
            match keystone_design::common::member_sets::SetMember::new(model, id) {
                Ok(m) => {
                    let over = match s.steel.code {
                        DesignCode::Aisc360_16 => m.overwrite_frame(&s.steel.overrides),
                        DesignCode::En1993_1_1 => m.overwrite_frame(&s.steel.ec3.overrides),
                    };
                    let from = over.map_or("none (the defaults apply)".to_string(), |f| format!("those of frame {}", model.frames.name_of(f)));
                    format!(
                        "Member set {name} is designed as one {:.3} m member; length ratios refer to the set. Overwrites used: {from}.",
                        m.layout.length
                    )
                }
                Err(e) => format!("Member set {name} is designed frame by frame: {e}."),
            }
        })
        .collect()
}

/// Optional factor field: empty means "computed". Returns `Some(new value)` on commit.
fn opt_field(ui: &mut Ui, salt: &str, label: Id, v: Shared<Option<f64>>, auto: &str) -> Option<Option<f64>> {
    let id = ui.make_persistent_id(salt);
    let shown = match v {
        Shared::One(Some(x)) => crate::util::fmt_num(x),
        _ => String::new(),
    };
    let draft: Option<String> = ui.data(|d| d.get_temp(id));
    let mut buf = draft.unwrap_or_else(|| shown.clone());
    let hint = if v == Shared::Varies { varies_text() } else { RichText::new(auto).italics().weak() };
    let resp = TextEdit::singleline(&mut buf).id(id).desired_width(64.0).hint_text(hint).show(ui).response;
    let resp = (*resp).clone().labelled_by(label);
    let mut out = None;
    if resp.lost_focus() {
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let t = buf.trim();
        if !escaped && t != shown {
            if t.is_empty() {
                out = Some(None);
            } else if let Ok(x) = t.parse::<f64>() {
                if x.is_finite() && x > 0.0 {
                    out = Some(Some(x));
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

/// A dimensionless field row; returns the committed value.
fn factor_row(ui: &mut Ui, salt: &str, label: &str, tip: &str, v: Shared<f64>, units: &UnitSystem) -> Option<f64> {
    let l = ui.label(label).on_hover_text(tip);
    let out = num_field(ui, salt, Some(l.id), v, Quantity::Dimensionless, units);
    ui.end_row();
    out.filter(|x| *x >= 0.0)
}

fn length_row(ui: &mut Ui, salt: &str, label: &str, tip: &str, v: Shared<f64>, units: &UnitSystem) -> Option<f64> {
    let l = ui.label(format!("{label} ({})", Quantity::Length.label(units))).on_hover_text(tip);
    let out = num_field(ui, salt, Some(l.id), v, Quantity::Length, units);
    ui.end_row();
    out.filter(|x| *x > 0.0)
}

/// A cover or bar size in the customary small unit (mm or in); returns the
/// committed value in m.
fn bar_row(ui: &mut Ui, salt: &str, label: &str, tip: &str, v: Shared<f64>, units: &UnitSystem) -> Option<f64> {
    let (k, unit) = super::windows::bar_unit(units);
    let l = ui.label(format!("{label} ({unit})")).on_hover_text(tip);
    let out = num_field(ui, salt, Some(l.id), v.map(|x| x * k), Quantity::Dimensionless, units);
    ui.end_row();
    out.filter(|x| *x > 0.0).map(|x| x / k)
}

/// Depth and width of a frame with a rectangular section.
fn rect_of(model: &Model, f: FrameId) -> Option<(f64, f64)> {
    match model.sections.get(model.frames.get(f)?.section)?.shape {
        SectionShape::Rectangle { depth, width } => Some((depth, width)),
        _ => None,
    }
}

/// Combo box over fixed choices with a "varies" state.
fn choice<T: Copy + PartialEq>(ui: &mut Ui, salt: &str, v: Shared<T>, all: &[T], label: impl Fn(T) -> String) -> Option<T> {
    let text = match v {
        Shared::One(x) => RichText::new(label(x)),
        _ => varies_text(),
    };
    let mut out = None;
    egui::ComboBox::from_id_salt(salt).selected_text(text).show_ui(ui, |ui| {
        for &x in all {
            if ui.selectable_label(v == Shared::One(x), label(x)).clicked() {
                out = Some(x);
            }
        }
    });
    out
}

fn results_block(ui: &mut Ui, state: &mut State, frames: &[FrameId]) {
    let rows: Vec<_> = frames
        .iter()
        .filter_map(|&f| row_of(state, f).map(|(run, row)| (run.code.clone(), row.clone(), row.source.map(|s| run.source_name(&state.model, s).to_string()))))
        .collect();
    if rows.is_empty() {
        return;
    }
    let units = state.units();
    if rows.len() == 1 {
        let (code, row, combo) = &rows[0];
        let color = match row.status {
            CheckStatus::Pass => egui::Color32::from_rgb(40, 160, 70),
            CheckStatus::Overstressed => egui::Color32::from_rgb(220, 50, 40),
            _ => ui.visuals().weak_text_color(),
        };
        egui::Grid::new("props_design_res").num_columns(2).spacing([10.0, 2.0]).show(ui, |ui| {
            ui.label("Code");
            ui.label(code);
            ui.end_row();
            ui.label("Status");
            ui.label(RichText::new(row.status.label()).strong().color(color));
            ui.end_row();
            if let Some(r) = row.ratio {
                ui.label("Ratio");
                ui.label(RichText::new(format!("{r:.3}")).monospace().strong().color(super::display::rgb(super::display::row_rgb(row))));
                ui.end_row();
            }
            if let (Some(t), Some(b)) = (row.as_top, row.as_bottom) {
                let (_, unit) = super::display::rebar_area(&units, 0.0);
                ui.label(format!("As top / bottom ({unit})"));
                ui.label(RichText::new(format!("{} / {}", super::display::fmt_rebar(&units, t), super::display::fmt_rebar(&units, b))).monospace());
                ui.end_row();
            }
            if !row.governing.is_empty() {
                ui.label("Governing");
                ui.label(&row.governing);
                ui.end_row();
            }
            if let Some(name) = combo {
                ui.label("Combination");
                ui.label(name);
                ui.end_row();
            }
            if let Some(reason) = row.reason() {
                ui.label("Reason");
                ui.label(RichText::new(reason).weak());
                ui.end_row();
            }
        });
        if ui.button("Check sheet…").on_hover_text("The calculation record of this member").clicked() {
            super::sheet::open(state, row.frame);
        }
    } else {
        let worst = rows.iter().filter_map(|(_, r, _)| Some((r.color_ratio?, r))).max_by(|a, b| a.0.total_cmp(&b.0));
        let over = rows.iter().filter(|(_, r, _)| r.status == CheckStatus::Overstressed).count();
        if let Some((v, r)) = worst {
            ui.label(format!("Largest ratio {v:.3} (frame {})", r.frame_name));
        }
        ui.label(RichText::new(format!("{} designed, {over} overstressed", rows.len())).weak());
    }
}

/// The design group for the selected frames.
pub(crate) fn design_group(ui: &mut Ui, state: &mut State, selected: &BTreeSet<FrameId>) {
    let model = &state.model;
    let steel: Vec<FrameId> = selected.iter().copied().filter(|&f| material_of(model, f) == Some(MaterialKind::Steel)).collect();
    let concrete: Vec<FrameId> = selected.iter().copied().filter(|&f| material_of(model, f) == Some(MaterialKind::Concrete)).collect();
    let all: Vec<FrameId> = selected.iter().copied().collect();
    ui.add_space(4.0);
    let mut edits = Edits::default();
    egui::CollapsingHeader::new(RichText::new("Design").strong()).id_salt("props_design").default_open(true).show(ui, |ui| {
        results_block(ui, state, &all);
        let units = state.units();
        let s = &state.design.settings;
        if steel.is_empty() && concrete.is_empty() {
            ui.label(RichText::new("The selected frames are neither steel nor concrete: no design.").weak());
            return;
        }
        if !steel.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Steel overwrites ({}, {} frame(s))", steel_code_label(s), steel.len())).weak());
            for note in member_set_notes(&state.model, s, &steel) {
                ui.label(RichText::new(note).italics().weak());
            }
            match s.steel.code {
                DesignCode::Aisc360_16 => {
                    let p: Vec<SteelDesignParams> = steel.iter().map(|&f| *s.aisc_params(f)).collect();
                    egui::Grid::new("props_design_aisc").num_columns(2).show(ui, |ui| {
                        if let Some(v) = factor_row(ui, "d_k33", "K33", "Effective length factor, major axis", Shared::of(&p, |p| p.k33), &units) {
                            edits.aisc.push(Box::new(move |p| p.k33 = v));
                        }
                        if let Some(v) = factor_row(ui, "d_k22", "K22", "Effective length factor, minor axis", Shared::of(&p, |p| p.k22), &units) {
                            edits.aisc.push(Box::new(move |p| p.k22 = v));
                        }
                        if let Some(v) = factor_row(ui, "d_kz", "Kz", "Effective length factor, torsional buckling", Shared::of(&p, |p| p.kz), &units) {
                            edits.aisc.push(Box::new(move |p| p.kz = v));
                        }
                        if let Some(v) = factor_row(ui, "d_l33", "L33 / L", "Unbraced length ratio, major axis", Shared::of(&p, |p| p.unbraced_length_ratio_major), &units) {
                            edits.aisc.push(Box::new(move |p| p.unbraced_length_ratio_major = v));
                        }
                        if let Some(v) = factor_row(ui, "d_l22", "L22 / L", "Unbraced length ratio, minor axis", Shared::of(&p, |p| p.unbraced_length_ratio_minor), &units) {
                            edits.aisc.push(Box::new(move |p| p.unbraced_length_ratio_minor = v));
                        }
                        if let Some(v) = factor_row(ui, "d_lb", "Lb / L (LTB)", "Lateral-torsional bracing spacing ratio", Shared::of(&p, |p| p.unbraced_length_ratio_ltb), &units) {
                            edits.aisc.push(Box::new(move |p| p.unbraced_length_ratio_ltb = v));
                        }
                        let l = ui.label("Cb").on_hover_text("Moment gradient factor; leave empty to compute it (F1-1)");
                        if let Some(v) = opt_field(ui, "d_cb", l.id, Shared::of(&p, |p| p.cb), "auto") {
                            edits.aisc.push(Box::new(move |p| p.cb = v));
                        }
                        ui.end_row();
                        if let Some(v) = factor_row(ui, "d_ae", "An / Ag", "Net area ratio for tensile rupture", Shared::of(&p, |p| p.net_area_ratio), &units) {
                            let v = v.clamp(0.05, 1.0);
                            edits.aisc.push(Box::new(move |p| p.net_area_ratio = v));
                        }
                        if let Some(v) = factor_row(ui, "d_u", "U", "Shear lag factor (D3), Ae = U·An", Shared::of(&p, |p| p.shear_lag_factor), &units) {
                            let v = v.clamp(0.05, 1.0);
                            edits.aisc.push(Box::new(move |p| p.shear_lag_factor = v));
                        }
                        ui.label("Angle compression").on_hover_text("Single angles: E5 effective slenderness or principal axes");
                        if let Some(v) = choice(ui, "d_angle", Shared::of(&p, |p| p.angle_compression), &AngleCompression::ALL, |m| m.label().to_string()) {
                            edits.aisc.push(Box::new(move |p| p.angle_compression = v));
                        }
                        ui.end_row();
                        ui.label("Connected leg").on_hover_text("Leg of a single angle through which it is connected (E5)");
                        if let Some(v) = choice(ui, "d_leg", Shared::of(&p, |p| p.angle_connected_leg), &AngleLeg::ALL, |l| l.label().to_string()) {
                            edits.aisc.push(Box::new(move |p| p.angle_connected_leg = v));
                        }
                        ui.end_row();
                        // AISC 360-22 E4(d)/(e): lateral bracing offset from the shear centre.
                        if s.steel_standard().edition == keystone_design::CodeEdition::AISC_360_22 {
                            for (salt, name, tip, minor) in [
                                ("d_ya", "Bracing offset ya", "E4(d): offset along local 2 of the minor-axis lateral bracing from the shear centre (0 = at the shear centre)", true),
                                ("d_xa", "Bracing offset xa", "E4(e): offset along local 3 of the major-axis lateral bracing from the shear centre (0 = at the shear centre)", false),
                            ] {
                                let l = ui.label(format!("{name} ({})", Quantity::Length.label(&units))).on_hover_text(tip);
                                let v = if minor { Shared::of(&p, |p| p.bracing_offset_minor) } else { Shared::of(&p, |p| p.bracing_offset_major) };
                                if let Some(v) = num_field(ui, salt, Some(l.id), v, Quantity::Length, &units).filter(|x| *x >= 0.0) {
                                    if minor {
                                        edits.aisc.push(Box::new(move |p| p.bracing_offset_minor = v));
                                    } else {
                                        edits.aisc.push(Box::new(move |p| p.bracing_offset_major = v));
                                    }
                                }
                                ui.end_row();
                            }
                        }
                    });
                }
                DesignCode::En1993_1_1 => {
                    let p: Vec<Ec3Params> = steel.iter().map(|&f| *s.ec3_params(f)).collect();
                    egui::Grid::new("props_design_ec3").num_columns(2).show(ui, |ui| {
                        if let Some(v) = factor_row(ui, "d_k33", "ky", "Buckling length factor, y-y", Shared::of(&p, |p| p.k33), &units) {
                            edits.ec3.push(Box::new(move |p| p.k33 = v));
                        }
                        if let Some(v) = factor_row(ui, "d_k22", "kz", "Buckling length factor, z-z", Shared::of(&p, |p| p.k22), &units) {
                            edits.ec3.push(Box::new(move |p| p.k22 = v));
                        }
                        if let Some(v) = factor_row(ui, "d_kz", "kLT", "Factor on the restraint spacing (LTB, torsion)", Shared::of(&p, |p| p.kz), &units) {
                            edits.ec3.push(Box::new(move |p| p.kz = v));
                        }
                        if let Some(v) = factor_row(ui, "d_l33", "Ly / L", "Unbraced length ratio, y-y", Shared::of(&p, |p| p.unbraced_length_ratio_major), &units) {
                            edits.ec3.push(Box::new(move |p| p.unbraced_length_ratio_major = v));
                        }
                        if let Some(v) = factor_row(ui, "d_l22", "Lz / L", "Unbraced length ratio, z-z", Shared::of(&p, |p| p.unbraced_length_ratio_minor), &units) {
                            edits.ec3.push(Box::new(move |p| p.unbraced_length_ratio_minor = v));
                        }
                        if let Some(v) = factor_row(ui, "d_lb", "LLT / L", "Lateral-torsional restraint spacing ratio", Shared::of(&p, |p| p.unbraced_length_ratio_ltb), &units) {
                            edits.ec3.push(Box::new(move |p| p.unbraced_length_ratio_ltb = v));
                        }
                        let l = ui.label("C1").on_hover_text("Equivalent uniform moment factor; leave empty to derive it");
                        if let Some(v) = opt_field(ui, "d_c1", l.id, Shared::of(&p, |p| p.c1), "auto") {
                            edits.ec3.push(Box::new(move |p| p.c1 = v));
                        }
                        ui.end_row();
                        if let Some(v) = factor_row(ui, "d_ae", "Anet / A", "Net over gross area (6.2.3); for angles connected through one leg include EN 1993-1-8 3.10.3", Shared::of(&p, |p| p.net_area_ratio), &units) {
                            let v = v.clamp(0.05, 1.0);
                            edits.ec3.push(Box::new(move |p| p.net_area_ratio = v));
                        }
                        ui.label("Angle web member").on_hover_text("Single angles: truss web member with two or more bolts (or welded) at each end, effective slenderness of Annex BB.1.2; otherwise the principal axes with the analysis moments");
                        if let Some(v) = choice(ui, "d_bb12", Shared::of(&p, |p| p.angle_web_member), &[false, true], |b| if b { "BB.1.2 (truss web)".to_string() } else { "Principal axes".to_string() }) {
                            edits.ec3.push(Box::new(move |p| p.angle_web_member = v));
                        }
                        ui.end_row();
                        let l = ui.label(format!("Connector spacing ({})", Quantity::Length.label(&units))).on_hover_text("Double angles: centre-to-centre spacing of the interconnections, checked against 15·imin (6.4.4); 0 = not given");
                        if let Some(v) = num_field(ui, "d_conn", Some(l.id), Shared::of(&p, |p| p.connector_spacing), Quantity::Length, &units).filter(|x| *x >= 0.0) {
                            edits.ec3.push(Box::new(move |p| p.connector_spacing = v));
                        }
                        ui.end_row();
                    });
                }
            }
        }
        if !concrete.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Concrete overwrites ({}, {} frame(s))", s.concrete_code.label(), concrete.len())).weak());
            let p: Vec<ConcreteDesignParams> = concrete.iter().map(|&f| *s.concrete_params(f)).collect();
            egui::Grid::new("props_design_aci").num_columns(2).show(ui, |ui| {
                ui.label("Member type");
                let types = [ConcreteMemberType::Auto, ConcreteMemberType::Beam, ConcreteMemberType::Column];
                if let Some(v) = choice(ui, "d_type", Shared::of(&p, |p| p.member_type), &types, |t| super::windows::member_type_label(t).to_string()) {
                    edits.aci.push(Box::new(move |p| p.member_type = v));
                }
                ui.end_row();
                ui.label("Column mode");
                if let Some(v) = choice(ui, "d_mode", Shared::of(&p, |p| p.column_mode), &[ColumnMode::Design, ColumnMode::Check], |m| super::windows::mode_label(m).to_string()) {
                    edits.aci.push(Box::new(move |p| p.column_mode = v));
                }
                ui.end_row();
                ui.label("Column bars");
                match Shared::of(&p, |p| p.column_layout) {
                    Shared::One(mut layout) => {
                        let before = layout;
                        super::windows::layout_field(ui, "d_layout", &mut layout);
                        if layout != before {
                            edits.aci.push(Box::new(move |p| p.column_layout = layout));
                        }
                    }
                    _ => {
                        let auto: Option<ColumnLayout> = None;
                        if ui.button(varies_text()).on_hover_text("Click to use the layout from the section for all").clicked() {
                            edits.aci.push(Box::new(move |p| p.column_layout = auto));
                        }
                    }
                }
                ui.end_row();
                let aci = s.concrete_code == ConcreteCode::Aci318_19;
                let cnom = if aci { "Cover" } else { "cnom" };
                let tip = super::windows::cover_tip(aci);
                // Nominal cover (to the links) per face; frames from older
                // files give axis distances to the bar centres instead.
                let nominal = p.iter().all(|p| p.nominal_cover.is_some());
                if nominal {
                    for (salt, face, get, set) in [
                        ("d_ct", "top", (|c: &NominalCover| c.top) as fn(&NominalCover) -> f64, (|c: &mut NominalCover, v| c.top = v) as fn(&mut NominalCover, f64)),
                        ("d_cb_", "bottom", |c| c.bottom, |c, v| c.bottom = v),
                        ("d_cs", "sides", |c| c.side, |c, v| c.side = v),
                    ] {
                        let shared = Shared::of(&p, |p| p.nominal_cover.map_or(0.0, |c| get(&c)));
                        if let Some(v) = bar_row(ui, salt, &format!("{cnom} {face}"), tip, shared, &units) {
                            edits.aci.push(Box::new(move |p| {
                                let mut c = p.nominal_cover.unwrap_or_else(|| p.equivalent_nominal_cover());
                                set(&mut c, v);
                                p.nominal_cover = Some(c);
                                p.sync_axis_distances();
                            }));
                        }
                    }
                } else {
                    let axis_tip = "From an older file: distance from the face to the centre of the bars (axis distance), not the cover";
                    if let Some(v) = bar_row(ui, "d_ct", "Axis top", axis_tip, Shared::of(&p, |p| p.cover_top), &units) {
                        edits.aci.push(Box::new(move |p| p.cover_top = v));
                    }
                    if let Some(v) = bar_row(ui, "d_cb_", "Axis bottom", axis_tip, Shared::of(&p, |p| p.cover_bottom), &units) {
                        edits.aci.push(Box::new(move |p| p.cover_bottom = v));
                    }
                    if let Some(v) = bar_row(ui, "d_cs", "Axis sides", axis_tip, Shared::of(&p, |p| p.cover_side), &units) {
                        edits.aci.push(Box::new(move |p| p.cover_side = v));
                    }
                }
                let link = if aci { "Stirrup Ø" } else { "Link Øw" };
                if let Some(v) = bar_row(ui, "d_link", link, "Diameter of the links, stirrups or ties", Shared::of(&p, |p| p.stirrup_diameter), &units) {
                    edits.aci.push(Box::new(move |p| {
                        p.stirrup_diameter = v;
                        if p.nominal_cover.is_some() {
                            p.sync_axis_distances();
                        }
                    }));
                }
                if let Some(v) = bar_row(ui, "d_bar", "Bar Ø", "Longitudinal bar diameter (columns; beams in design mode)", Shared::of(&p, |p| p.bar_diameter), &units) {
                    edits.aci.push(Box::new(move |p| {
                        p.bar_diameter = v;
                        if p.nominal_cover.is_some() {
                            p.sync_axis_distances();
                        }
                    }));
                }
                // Derived axis distances and d (shared values only).
                let depth = Shared::of(&concrete, |&f| rect_of(&state.model, f).map(|(h, _)| h));
                if let (Shared::One(q), Shared::One(depth)) = (Shared::of(&p, |p| *p), depth) {
                    let (axis, d) = super::windows::derived_text(&q, &units, depth);
                    ui.label("Axis distance a").on_hover_text(super::windows::AXIS_TIP);
                    ui.label(RichText::new(axis).weak());
                    ui.end_row();
                    ui.label("Effective depth d").on_hover_text(super::windows::DEPTH_TIP);
                    ui.label(RichText::new(d).weak());
                    ui.end_row();
                }
                if !nominal {
                    ui.label("");
                    if ui.button("Use nominal cover").on_hover_text("Enter the cover to the links instead; the equivalent values keep the bar positions").clicked() {
                        edits.aci.push(Box::new(|p| {
                            if p.nominal_cover.is_none() {
                                super::windows::convert_to_nominal(p);
                            }
                        }));
                    }
                    ui.end_row();
                }
                let n = super::windows::ConcreteAxisNames::of(s.concrete_code);
                if let Some(v) = factor_row(ui, "d_ck33", n.k_major, "Effective length factor about the major axis (columns)", Shared::of(&p, |p| p.k33), &units) {
                    let v = v.max(0.01);
                    edits.aci.push(Box::new(move |p| p.k33 = v));
                }
                if let Some(v) = factor_row(ui, "d_ck22", n.k_minor, "Effective length factor about the minor axis (columns)", Shared::of(&p, |p| p.k22), &units) {
                    let v = v.max(0.01);
                    edits.aci.push(Box::new(move |p| p.k22 = v));
                }
                ui.label("Sway storey");
                if let Some(on) = tri_check(ui, Shared::of(&p, |p| p.sway), "") {
                    edits.aci.push(Box::new(move |p| p.sway = on));
                }
                ui.end_row();
                if s.concrete_code == ConcreteCode::En1992_1_1 {
                    if let Some(v) = factor_row(ui, "d_phief", "φef", "Effective creep ratio of columns (5.8.4)", Shared::of(&p, |p| p.creep_ratio), &units) {
                        edits.aci.push(Box::new(move |p| p.creep_ratio = v));
                    }
                    ui.label("Second order").on_hover_text("Second-order method of slender columns (5.8.5): nominal curvature (5.8.8) or nominal stiffness (5.8.7)");
                    if let Some(v) = choice(ui, "d_2nd", Shared::of(&p, |p| p.second_order), &SecondOrderMethod::ALL, |m| m.label().to_string()) {
                        edits.aci.push(Box::new(move |p| p.second_order = v));
                    }
                    ui.end_row();
                } else if p.iter().any(|p| p.sway) {
                    ui.label("Sway magnification").on_hover_text("Moment magnification of sway columns (6.6.4.6): off (second-order analysis moments as they are), δs from Q or from ΣPc of the storey");
                    if let Some(v) = choice(ui, "d_swaym", Shared::of(&p, |p| p.sway_magnification), &SwayMagnification::ALL, |m| m.label().to_string()) {
                        edits.aci.push(Box::new(move |p| p.sway_magnification = v));
                    }
                    ui.end_row();
                    if let Some(v) = factor_row(ui, "d_bds", "βds", "Sustained part of the storey shear for EI of sway columns (6.6.4.6.2); 0 for wind and seismic", Shared::of(&p, |p| p.beta_ds), &units) {
                        let v = v.clamp(0.0, 0.99);
                        edits.aci.push(Box::new(move |p| p.beta_ds = v));
                    }
                }
                ui.label("Beam flange").on_hover_text("T- and L-beams: flange from the slab areas along the beam, or a given effective width (a Tee section always uses its own flange)");
                let kind = |f: FlangeInput| match f {
                    FlangeInput::None => 0u8,
                    FlangeInput::FromSlab => 1,
                    FlangeInput::Given { .. } => 2,
                };
                let labels = ["Rectangular", "T/L from the slab", "T with given flange"];
                if let Some(v) = choice(ui, "d_flange", Shared::of(&p, |p| kind(p.flange)), &[0u8, 1, 2], |k| labels[k as usize].to_string()) {
                    edits.aci.push(Box::new(move |p| {
                        p.flange = match v {
                            0 => FlangeInput::None,
                            1 => FlangeInput::FromSlab,
                            _ => match p.flange {
                                g @ FlangeInput::Given { .. } => g,
                                _ => FlangeInput::Given { width: 1.0, thickness: 0.15 },
                            },
                        }
                    }));
                }
                ui.end_row();
                if p.iter().all(|p| matches!(p.flange, FlangeInput::Given { .. })) {
                    let w = |f: FlangeInput| if let FlangeInput::Given { width, .. } = f { width } else { 0.0 };
                    let t = |f: FlangeInput| if let FlangeInput::Given { thickness, .. } = f { thickness } else { 0.0 };
                    if let Some(v) = length_row(ui, "d_fw", "Flange width be", "Effective flange width, web included", Shared::of(&p, |p| w(p.flange)), &units) {
                        edits.aci.push(Box::new(move |p| {
                            if let FlangeInput::Given { width, .. } = &mut p.flange {
                                *width = v.max(0.01);
                            }
                        }));
                    }
                    if let Some(v) = bar_row(ui, "d_ft", "Flange thickness hf", "Thickness of the flange (slab)", Shared::of(&p, |p| t(p.flange)), &units) {
                        edits.aci.push(Box::new(move |p| {
                            if let FlangeInput::Given { thickness, .. } = &mut p.flange {
                                *thickness = v.max(0.001);
                            }
                        }));
                    }
                }
                if s.concrete_code != ConcreteCode::En1992_1_1 && p.iter().any(|p| !p.flange.is_none()) {
                    ui.label("Statically determinate").on_hover_text("Cantilever T-beams: with the flange in tension As,min uses min(bf, 2·bw) (9.6.1.2)");
                    if let Some(on) = tri_check(ui, Shared::of(&p, |p| p.statically_determinate), "") {
                        edits.aci.push(Box::new(move |p| p.statically_determinate = on));
                    }
                    ui.end_row();
                }
                ui.label("Beam mode");
                if let Some(v) = choice(ui, "d_bmode", Shared::of(&p, |p| p.beam_mode), &[BeamMode::Design, BeamMode::Check], |m| super::windows::beam_mode_label(m).to_string()) {
                    edits.aci.push(Box::new(move |p| p.beam_mode = v));
                }
                ui.end_row();
                if p.iter().any(|p| p.beam_mode == BeamMode::Check) {
                    let count = |v: f64| v.round().clamp(0.0, 50.0) as u32;
                    if let Some(v) = factor_row(ui, "d_ntop", "Top bars", "Number of bars along the top face", Shared::of(&p, |p| p.beam_bars.top_count as f64), &units) {
                        let n = count(v);
                        edits.aci.push(Box::new(move |p| p.beam_bars.top_count = n));
                    }
                    if let Some(v) = bar_row(ui, "d_dtop", "Top bar Ø", "Diameter of the top bars", Shared::of(&p, |p| p.beam_bars.top_diameter), &units) {
                        edits.aci.push(Box::new(move |p| {
                            p.beam_bars.top_diameter = v;
                            if p.nominal_cover.is_some() {
                                p.sync_axis_distances();
                            }
                        }));
                    }
                    if let Some(v) = factor_row(ui, "d_nbot", "Bottom bars", "Number of bars along the bottom face", Shared::of(&p, |p| p.beam_bars.bottom_count as f64), &units) {
                        let n = count(v);
                        edits.aci.push(Box::new(move |p| p.beam_bars.bottom_count = n));
                    }
                    if let Some(v) = bar_row(ui, "d_dbot", "Bottom bar Ø", "Diameter of the bottom bars", Shared::of(&p, |p| p.beam_bars.bottom_diameter), &units) {
                        edits.aci.push(Box::new(move |p| {
                            p.beam_bars.bottom_diameter = v;
                            if p.nominal_cover.is_some() {
                                p.sync_axis_distances();
                            }
                        }));
                    }
                    if let Some(v) = factor_row(ui, "d_legs", "Stirrup legs", "Vertical stirrup legs", Shared::of(&p, |p| p.beam_bars.stirrup_legs as f64), &units) {
                        let n = count(v).max(1);
                        edits.aci.push(Box::new(move |p| p.beam_bars.stirrup_legs = n));
                    }
                    if let Some(v) = length_row(ui, "d_sp", "Stirrup spacing", "Spacing of the stirrups along the beam", Shared::of(&p, |p| p.beam_bars.stirrup_spacing), &units) {
                        edits.aci.push(Box::new(move |p| p.beam_bars.stirrup_spacing = v));
                    }
                }
            });
            // Sketch of the cover when the selected frames share it.
            if let Shared::One(q) = Shared::of(&p, |p| *p) {
                let section = match Shared::of(&concrete, |&f| rect_of(&state.model, f)) {
                    Shared::One(s) => s,
                    _ => None,
                };
                egui::CollapsingHeader::new("Cover sketch").id_salt("props_cover_sketch").default_open(true).show(ui, |ui| {
                    super::windows::cover_sketch(ui, &q, &units, section);
                });
            }
        }
        let overwritten = all.iter().filter(|&&f| s.has_overwrite(f)).count();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{overwritten} of {} frame(s) overwritten", all.len())).weak().size(11.0));
            if ui.add_enabled(overwritten > 0, egui::Button::new("Reset to defaults")).on_hover_text("Remove the design overwrites of the selected frames").clicked() {
                edits.reset = true;
            }
        });
    });
    apply(state, &steel, &concrete, &all, edits);
}

fn apply(state: &mut State, steel: &[FrameId], concrete: &[FrameId], all: &[FrameId], e: Edits) {
    let s = &mut state.design.settings;
    let mut changed = false;
    if e.reset {
        s.clear_overwrites(all.iter().copied());
        changed = true;
    }
    if !e.aisc.is_empty() {
        for &f in steel {
            let mut p = *s.steel.params_for(f);
            e.aisc.iter().for_each(|ed| ed(&mut p));
            if p == s.steel.defaults {
                s.steel.overrides.remove(&f);
            } else {
                s.steel.overrides.insert(f, p);
            }
        }
        changed = true;
    }
    if !e.ec3.is_empty() {
        for &f in steel {
            let mut p = *s.steel.ec3.params_for(f);
            e.ec3.iter().for_each(|ed| ed(&mut p));
            if p == s.steel.ec3.defaults {
                s.steel.ec3.overrides.remove(&f);
            } else {
                s.steel.ec3.overrides.insert(f, p);
            }
        }
        changed = true;
    }
    if !e.aci.is_empty() {
        for &f in concrete {
            let mut p = *s.concrete.params_for(f);
            e.aci.iter().for_each(|ed| ed(&mut p));
            if p == s.concrete.defaults {
                s.concrete.overrides.remove(&f);
            } else {
                s.concrete.overrides.insert(f, p);
            }
        }
        changed = true;
    }
    if changed {
        state.dirty = true;
        state.status = format!("Design overwrites changed for {} frame(s); start the design again to apply them", all.len());
    }
}

/// Kinds of design that apply to a selection (for menus and tests).
pub fn kinds_for(model: &Model, frames: &BTreeSet<FrameId>) -> Vec<DesignKind> {
    let mut out = Vec::new();
    if frames.iter().any(|&f| material_of(model, f) == Some(MaterialKind::Steel)) {
        out.push(DesignKind::Steel);
    }
    if frames.iter().any(|&f| material_of(model, f) == Some(MaterialKind::Concrete)) {
        out.push(DesignKind::Concrete);
    }
    out
}
