//! Design preferences (code and edition, national parameters with the NDP set
//! they came from, default member parameters) and the choice of design
//! combinations, one window each for steel and concrete.

use super::DesignKind;
use crate::state::State;
use eframe::egui::{self, Context, DragValue, RichText, Ui};
use keystone_core::*;
use keystone_design::concrete::aci318::{BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteMemberType, Confinement};
use keystone_design::concrete::en1992::Ec2Ndp;
use keystone_design::steel::en1993::{Ec3Params, HollowSectionProcess, LtbMethod};
use keystone_design::common::{ndp, registry};
use keystone_design::{
    AngleCompression, AngleLeg, AnnexId, CodeEdition, CodeFamily, ConcreteCode, DesignCode, DesignSettings, DesignStandard, SteelCodeChoice,
    SteelDesignParams,
};

pub fn show(ctx: &Context, state: &mut State) {
    preferences(ctx, state);
    combinations(ctx, state);
}

/// Opens the preferences window of a design.
pub fn open_preferences(state: &mut State, kind: DesignKind) {
    state.design_ui.prefs = Some(kind);
}

/// Opens the design-combination window of a design.
pub fn open_combinations(state: &mut State, kind: DesignKind) {
    let s = &state.design.settings;
    let chosen = match kind {
        DesignKind::Steel => &s.steel_combos,
        DesignKind::Concrete => &s.concrete_combos,
    };
    let auto = chosen.is_none();
    let list = DesignSettings::sources(&state.model, chosen);
    state.design_ui.combos = Some(kind);
    state.design_ui.combo_draft = Some((kind, list, auto));
}

// ---- small field helpers ----------------------------------------------------------------

fn row(ui: &mut Ui, label: &str, tip: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(label).on_hover_text(tip);
    add(ui);
    ui.end_row();
}

fn ratio(ui: &mut Ui, v: &mut f64, max: f64) {
    ui.add(DragValue::new(v).speed(0.01).range(0.0..=max).max_decimals(3));
}

/// A value in display units of `q`.
fn quantity(ui: &mut Ui, v: &mut f64, q: Quantity, units: &UnitSystem, speed_si: f64) {
    let mut d = units.to_display(q, *v);
    let speed = units.to_display(q, speed_si).abs().max(1e-9);
    let label = q.label(units);
    let r = ui.add(DragValue::new(&mut d).speed(speed).range(0.0..=f64::MAX).max_decimals(4).suffix(format!(" {label}")));
    if r.changed() {
        *v = units.from_display(q, d);
    }
}

/// An optional factor: unchecked means "computed".
fn optional(ui: &mut Ui, v: &mut Option<f64>, default: f64, auto_text: &str) {
    ui.horizontal(|ui| {
        let mut on = v.is_some();
        if ui.checkbox(&mut on, "").on_hover_text("Tick to give a value; untick to compute it").changed() {
            *v = on.then_some(v.unwrap_or(default));
        }
        match v {
            Some(x) => {
                ui.add(DragValue::new(x).speed(0.01).range(0.01..=5.0).max_decimals(3));
            }
            None => {
                ui.label(RichText::new(auto_text).weak());
            }
        }
    });
}

fn validation(ui: &mut Ui, result: Result<(), String>) {
    if let Err(e) = result {
        ui.label(RichText::new(format!("Invalid: {e}")).color(ui.visuals().error_fg_color));
    }
}

/// A small wrapped note (does not widen the window).
fn note(ui: &mut Ui, text: &str) -> egui::Response {
    ui.scope(|ui| {
        ui.set_max_width(420.0);
        ui.add(egui::Label::new(RichText::new(text).weak().size(11.0)).wrap())
    })
    .inner
}

// ---- edition and NDP set ------------------------------------------------------------------

/// The edition of the selected code, with a note when a newer edition has
/// superseded it (the note does not block anything).
fn edition_selector(ui: &mut Ui, s: &mut DesignSettings, family: CodeFamily) {
    let current = s.standard_of(family);
    let mut edition = current.edition;
    let title = |e| registry::registration(e).map_or("", |r| r.title);
    ui.horizontal(|ui| {
        ui.label("Edition").on_hover_text(title(edition));
        egui::ComboBox::from_id_salt(("design_edition", family.designation())).selected_text(edition.to_string()).width(180.0).show_ui(ui, |ui| {
            for e in registry::editions_of(family) {
                ui.selectable_value(&mut edition, e, e.to_string()).on_hover_text(title(e));
            }
        });
    });
    if edition != current.edition {
        // Keep the NDP set when the new edition has one of the same name.
        let ndp = current.ndp.filter(|a| ndp::find(edition, a).is_some()).or_else(|| family.has_ndps().then(AnnexId::recommended));
        let _ = s.set_standard(DesignStandard { edition, ndp });
    }
    if let Some(sup) = registry::superseded(edition) {
        note(ui, &format!("Note: {}", sup.warning().message));
    }
}

/// Display name of an NDP field in the change list.
fn ndp_name(field: &str) -> &str {
    match field {
        "gamma_m0" => "γM0",
        "gamma_m1" => "γM1",
        "gamma_m2" => "γM2",
        "ltb_method" => "LTB method",
        "lambda_lt_0" => "λLT,0",
        "beta_lt" => "β",
        "ltb_f_modification" => "modification f",
        "gamma_c" => "γc",
        "gamma_s" => "γs",
        "alpha_cc" => "αcc",
        "alpha_ct" => "αct",
        "crd_c" => "CRd,c · γc",
        "cot_theta_min" => "cot θ min",
        "cot_theta_max" => "cot θ max",
        "nu_coefficient" => "ν coefficient",
        "rho_w_min" => "ρw,min coefficient",
        "as_min_fctm" | "as_min_floor" => "beam As,min",
        "as_max" => "beam As,max",
        "col_as_min_axial" | "col_as_min_floor" => "column As,min",
        "col_as_max" => "column As,max",
        "theta_0" => "θ0",
        "lambda_lim" => "λlim factor",
        "xu_d_max" | "xu_d_max_high" => "xu/d max",
        other => other,
    }
}

/// The NDP set of a Eurocode (recommended values or a National Annex), where
/// the values came from and which ones the project changed. Choosing a set
/// loads its values; individual values can still be changed below.
fn ndp_set_selector(ui: &mut Ui, s: &mut DesignSettings, family: CodeFamily) {
    let standard = s.standard_of(family);
    let current = standard.ndp.clone();
    let set = s.ndp_set(family);
    let mut picked: Option<AnnexId> = None;
    ui.horizontal(|ui| {
        ui.label("NDP set").on_hover_text("Nationally determined parameters: the values recommended in the Eurocode or those of a National Annex");
        let shown = match (set, &current) {
            (Some(set), _) => set.meta.name.clone(),
            (None, Some(a)) => a.to_string(),
            (None, None) => "none".into(),
        };
        egui::ComboBox::from_id_salt(("ndp_set", family.designation())).selected_text(shown).width(260.0).show_ui(ui, |ui| {
            for set in ndp::sets_of(standard.edition) {
                let r = ui
                    .selectable_label(Some(&set.meta.annex) == current.as_ref(), &set.meta.name)
                    .on_hover_text(format!("{}\n{}", set.meta.source, set.meta.licence));
                if r.clicked() {
                    picked = Some(set.meta.annex.clone());
                }
            }
        });
    });
    if let Some(annex) = picked {
        let _ = s.apply_ndp_set(family, &annex);
    }
    let changes = s.ndp_changes(family);
    match s.ndp_set(family) {
        Some(set) => {
            let mut text = format!("Values from: {}, {} (data revision {}).", set.meta.name, set.meta.edition, set.meta.revision);
            if !changes.is_empty() {
                let mut names: Vec<&str> = changes.iter().map(|c| ndp_name(c)).collect();
                names.dedup();
                text.push_str(&format!(" Changed for this project: {}.", names.join(", ")));
            }
            note(ui, &text).on_hover_text(format!("{}\n{}", set.meta.source, set.meta.licence));
        }
        None => {
            note(ui, "The NDP set of these values is not available in this version of Keystone; the values saved with the model are used.");
        }
    }
}

// ---- steel ---------------------------------------------------------------------------------

/// AISC 360 member parameters (defaults or an overwrite); `aisc_22` adds the
/// lateral bracing offsets of AISC 360-22 E4(d)/(e).
pub(crate) fn aisc_fields(ui: &mut Ui, id: &str, p: &mut SteelDesignParams, aisc_22: bool) {
    egui::Grid::new(id).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, "K33 (major axis)", "Effective length factor for flexural buckling about local 3", |ui| ratio(ui, &mut p.k33, 10.0));
        row(ui, "K22 (minor axis)", "Effective length factor for flexural buckling about local 2", |ui| ratio(ui, &mut p.k22, 10.0));
        row(ui, "Kz (torsion)", "Effective length factor for torsional buckling (on the LTB unbraced length)", |ui| ratio(ui, &mut p.kz, 10.0));
        row(ui, "L33 / L", "Unbraced length for major-axis buckling, as a fraction of the member length", |ui| ratio(ui, &mut p.unbraced_length_ratio_major, 1.0));
        row(ui, "L22 / L", "Unbraced length for minor-axis buckling, as a fraction of the member length", |ui| ratio(ui, &mut p.unbraced_length_ratio_minor, 1.0));
        row(ui, "Lb / L (LTB)", "Distance between lateral-torsional bracing points, as a fraction of the member length", |ui| {
            ratio(ui, &mut p.unbraced_length_ratio_ltb, 1.0)
        });
        row(ui, "Cb", "Lateral-torsional buckling modification factor; untick to compute it from the moment diagram (F1-1)", |ui| {
            optional(ui, &mut p.cb, 1.0, "from moment diagram")
        });
        row(ui, "An / Ag", "Net area over gross area for tensile rupture (D2-2)", |ui| {
            ui.add(DragValue::new(&mut p.net_area_ratio).speed(0.01).range(0.05..=1.0).max_decimals(3));
        });
        row(ui, "U (shear lag)", "Shear lag factor of Table D3.1, Ae = U·An (e.g. angles connected through one leg)", |ui| {
            ui.add(DragValue::new(&mut p.shear_lag_factor).speed(0.01).range(0.05..=1.0).max_decimals(3));
        });
        row(ui, "Single angles in compression", "E5 effective slenderness for angles loaded through one leg, or principal axes (E3, E4)", |ui| {
            egui::ComboBox::from_id_salt((id, "angle_mode")).selected_text(p.angle_compression.label()).show_ui(ui, |ui| {
                for m in AngleCompression::ALL {
                    ui.selectable_value(&mut p.angle_compression, m, m.label());
                }
            });
        });
        row(ui, "Connected leg", "Leg of a single angle through which it is connected (E5)", |ui| {
            egui::ComboBox::from_id_salt((id, "angle_leg")).selected_text(p.angle_connected_leg.label()).show_ui(ui, |ui| {
                for l in AngleLeg::ALL {
                    ui.selectable_value(&mut p.angle_connected_leg, l, l.label());
                }
            });
        });
        if aisc_22 {
            row(
                ui,
                "Bracing offset ya (m)",
                "E4(d): distance along local 2 from the shear centre to the lateral bracing that prevents minor-axis buckling (e.g. girts on a flange: d/2); 0 = at the shear centre. Doubly symmetric I-shapes only",
                |ui| {
                    ui.add(DragValue::new(&mut p.bracing_offset_minor).speed(0.005).range(0.0..=5.0).max_decimals(3));
                },
            );
            row(
                ui,
                "Bracing offset xa (m)",
                "E4(e): distance along local 3 from the shear centre to the lateral bracing that prevents major-axis buckling; 0 = at the shear centre. Offsets about both axes need an elastic buckling analysis (E4(f))",
                |ui| {
                    ui.add(DragValue::new(&mut p.bracing_offset_major).speed(0.005).range(0.0..=5.0).max_decimals(3));
                },
            );
        }
    });
}

/// EN 1993-1-1 member parameters (buckling lengths, C1, net area).
pub(crate) fn ec3_member_fields(ui: &mut Ui, id: &str, p: &mut Ec3Params) {
    egui::Grid::new(id).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, "ky (y-y)", "Buckling length factor about y-y (local 3)", |ui| ratio(ui, &mut p.k33, 10.0));
        row(ui, "kz (z-z)", "Buckling length factor about z-z (local 2)", |ui| ratio(ui, &mut p.k22, 10.0));
        row(ui, "kLT (torsion, LTB)", "Factor on the restraint spacing for Mcr and torsional buckling", |ui| ratio(ui, &mut p.kz, 10.0));
        row(ui, "Ly / L", "Unbraced length for y-y buckling, as a fraction of the member length", |ui| ratio(ui, &mut p.unbraced_length_ratio_major, 1.0));
        row(ui, "Lz / L", "Unbraced length for z-z buckling, as a fraction of the member length", |ui| ratio(ui, &mut p.unbraced_length_ratio_minor, 1.0));
        row(ui, "LLT / L", "Distance between lateral-torsional restraints, as a fraction of the member length (0: continuously restrained)", |ui| {
            ratio(ui, &mut p.unbraced_length_ratio_ltb, 1.0)
        });
        row(ui, "C1", "Equivalent uniform moment factor for Mcr; untick to derive it from the moment diagram", |ui| {
            optional(ui, &mut p.c1, 1.0, "from moment diagram")
        });
        row(ui, "Anet / A", "Net over gross area for the net-section resistance (6.2.3)", |ui| {
            ui.add(DragValue::new(&mut p.net_area_ratio).speed(0.01).range(0.05..=1.0).max_decimals(3));
        });
    });
}

/// EN 1993-1-1 nationally determined parameters.
fn ec3_ndp_fields(ui: &mut Ui, p: &mut Ec3Params) {
    egui::Grid::new("ec3_ndp").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        let gamma = |ui: &mut Ui, v: &mut f64| {
            ui.add(DragValue::new(v).speed(0.005).range(0.5..=2.0).max_decimals(3));
        };
        row(ui, "γM0", "Partial factor for cross-section resistance (6.1); recommended 1.00", |ui| gamma(ui, &mut p.gamma_m0));
        row(ui, "γM1", "Partial factor for member instability (6.1); recommended 1.00", |ui| gamma(ui, &mut p.gamma_m1));
        row(ui, "γM2", "Partial factor for fracture of net sections in tension (6.1); recommended 1.25", |ui| gamma(ui, &mut p.gamma_m2));
        row(ui, "LTB method", "Lateral-torsional buckling curves for rolled I/H sections (6.3.2.2 or 6.3.2.3)", |ui| {
            egui::ComboBox::from_id_salt("ec3_ltb").selected_text(p.ltb_method.label()).show_ui(ui, |ui| {
                for m in [LtbMethod::General, LtbMethod::RolledSections] {
                    ui.selectable_value(&mut p.ltb_method, m, m.label());
                }
            });
        });
        row(ui, "λLT,0", "Plateau length of the LTB curves (6.3.2.3); recommended 0.4", |ui| {
            ui.add(DragValue::new(&mut p.lambda_lt_0).speed(0.01).range(0.0..=1.0).max_decimals(3));
        });
        row(ui, "β", "Factor β of 6.3.2.3; recommended 0.75", |ui| {
            ui.add(DragValue::new(&mut p.beta_lt).speed(0.01).range(0.5..=1.0).max_decimals(3));
        });
        row(ui, "Modification f", "Apply the moment-distribution factor f of 6.3.2.3(2)", |ui| {
            ui.checkbox(&mut p.ltb_f_modification, "");
        });
        row(ui, "η (shear area)", "Shear area factor; 1.0 is permitted conservatively (6.2.6(3))", |ui| {
            ui.add(DragValue::new(&mut p.shear_eta).speed(0.01).range(1.0..=1.2).max_decimals(2));
        });
        row(ui, "Hollow sections", "Manufacturing process of hollow sections (buckling curve, Table 6.2)", |ui| {
            let label = |h: HollowSectionProcess| match h {
                HollowSectionProcess::HotFinished => "Hot finished",
                HollowSectionProcess::ColdFormed => "Cold formed",
            };
            egui::ComboBox::from_id_salt("ec3_hollow").selected_text(label(p.hollow_process)).show_ui(ui, |ui| {
                for h in [HollowSectionProcess::HotFinished, HollowSectionProcess::ColdFormed] {
                    ui.selectable_value(&mut p.hollow_process, h, label(h));
                }
            });
        });
    });
}

fn steel_preferences(ui: &mut Ui, s: &mut DesignSettings, n_overwrites: usize) {
    let mut choice = s.steel_choice();
    ui.horizontal(|ui| {
        ui.label("Design code");
        egui::ComboBox::from_id_salt("steel_code").selected_text(choice.family_label()).width(180.0).show_ui(ui, |ui| {
            for c in SteelCodeChoice::ALL {
                ui.selectable_value(&mut choice, c, c.family_label());
            }
        });
    });
    if choice != s.steel_choice() {
        s.set_steel_choice(choice);
    }
    edition_selector(ui, s, s.steel.code.family());
    ui.add_space(4.0);
    match s.steel.code {
        DesignCode::Aisc360_16 => {
            ui.label(RichText::new("Default member parameters").strong());
            let aisc_22 = s.steel_standard().edition == CodeEdition::AISC_360_22;
            aisc_fields(ui, "aisc_defaults", &mut s.steel.defaults, aisc_22);
            validation(ui, s.steel.defaults.validate());
            ui.label(RichText::new("Required strengths come from the analysis: include second-order effects there (P-Delta) when the direct analysis method is used, with K = 1.").weak().size(11.0));
        }
        DesignCode::En1993_1_1 => {
            ui.label(RichText::new("Nationally determined parameters").strong());
            ndp_set_selector(ui, s, CodeFamily::En1993_1_1);
            ec3_ndp_fields(ui, &mut s.steel.ec3.defaults);
            ui.add_space(4.0);
            ui.label(RichText::new("Default member parameters").strong());
            ec3_member_fields(ui, "ec3_defaults", &mut s.steel.ec3.defaults);
            validation(ui, s.steel.ec3.defaults.validate());
            ui.label(RichText::new("The NDPs come from the NDP set; change individual values here for the project.").weak().size(11.0));
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(format!("{n_overwrites} member overwrite(s)"));
        if ui.add_enabled(n_overwrites > 0, egui::Button::new("Clear overwrites")).on_hover_text("Remove the per-member parameters of this code").clicked() {
            match s.steel.code {
                DesignCode::Aisc360_16 => s.steel.overrides.clear(),
                DesignCode::En1993_1_1 => s.steel.ec3.overrides.clear(),
            }
        }
        if ui.button("Reset defaults").on_hover_text("Restore the default parameters of this code").clicked() {
            match s.steel.code {
                DesignCode::Aisc360_16 => {
                    let method = s.steel.defaults.method;
                    s.steel.defaults = SteelDesignParams { method, ..Default::default() };
                }
                DesignCode::En1993_1_1 => {
                    s.steel.ec3.defaults = Ec3Params::default();
                    // The NDPs come back from the selected NDP set.
                    if let Some(annex) = s.steel_standard().ndp {
                        let _ = s.apply_ndp_set(CodeFamily::En1993_1_1, &annex);
                    }
                }
            }
        }
    });
}

// ---- concrete ------------------------------------------------------------------------------

/// Column reinforcement layout: automatic or explicit bar counts.
pub(crate) fn layout_field(ui: &mut Ui, id: &str, layout: &mut Option<ColumnLayout>) {
    let label = |l: &Option<ColumnLayout>| match l {
        None => "From the section".to_string(),
        Some(ColumnLayout::Rectangular { bars_along_3, bars_along_2 }) => format!("Rectangular {bars_along_3} x {bars_along_2}"),
        Some(ColumnLayout::Circular { bars }) => format!("Circular, {bars} bars"),
    };
    ui.vertical(|ui| {
        egui::ComboBox::from_id_salt(id).selected_text(label(layout)).width(150.0).show_ui(ui, |ui| {
            if ui.selectable_label(layout.is_none(), "From the section").clicked() {
                *layout = None;
            }
            if ui.selectable_label(matches!(layout, Some(ColumnLayout::Rectangular { .. })), "Rectangular").clicked() {
                *layout = Some(ColumnLayout::Rectangular { bars_along_3: 3, bars_along_2: 3 });
            }
            if ui.selectable_label(matches!(layout, Some(ColumnLayout::Circular { .. })), "Circular").clicked() {
                *layout = Some(ColumnLayout::Circular { bars: 8 });
            }
        });
        match layout {
            Some(ColumnLayout::Rectangular { bars_along_3, bars_along_2 }) => {
                ui.horizontal(|ui| {
                    ui.label("along 3");
                    ui.add(DragValue::new(bars_along_3).range(2..=20));
                    ui.label("along 2");
                    ui.add(DragValue::new(bars_along_2).range(2..=20));
                });
            }
            Some(ColumnLayout::Circular { bars }) => {
                ui.horizontal(|ui| {
                    ui.label("bars");
                    ui.add(DragValue::new(bars).range(4..=48));
                });
            }
            None => {}
        }
    });
}

pub(crate) fn member_type_label(t: ConcreteMemberType) -> &'static str {
    match t {
        ConcreteMemberType::Auto => "Auto (vertical: column)",
        ConcreteMemberType::Beam => "Beam",
        ConcreteMemberType::Column => "Column",
    }
}

pub(crate) fn mode_label(m: ColumnMode) -> &'static str {
    match m {
        ColumnMode::Design => "Design (find steel)",
        ColumnMode::Check => "Check (given bars)",
    }
}

pub(crate) fn beam_mode_label(m: BeamMode) -> &'static str {
    match m {
        BeamMode::Design => "Design (required steel)",
        BeamMode::Check => "Check (given bars)",
    }
}

/// A bar group: count and diameter.
fn bar_group(ui: &mut Ui, count: &mut u32, diameter: &mut f64, units: &UnitSystem) {
    ui.horizontal(|ui| {
        ui.add(DragValue::new(count).range(0..=20).suffix(" x"));
        quantity(ui, diameter, Quantity::Length, units, 0.001);
    });
}

/// Beam check mode and the provided bars (both codes).
fn beam_fields(ui: &mut Ui, p: &mut ConcreteDesignParams, units: &UnitSystem) {
    row(ui, "Beam mode", "Design reports the required steel; check gives demand/capacity ratios for the given bars", |ui| {
        egui::ComboBox::from_id_salt("concrete_beam_mode").selected_text(beam_mode_label(p.beam_mode)).show_ui(ui, |ui| {
            for m in [BeamMode::Design, BeamMode::Check] {
                ui.selectable_value(&mut p.beam_mode, m, beam_mode_label(m));
            }
        });
    });
    if p.beam_mode == BeamMode::Check {
        let b = &mut p.beam_bars;
        row(ui, "Beam top bars", "Number and diameter of the bars along the top face", |ui| bar_group(ui, &mut b.top_count, &mut b.top_diameter, units));
        row(ui, "Beam bottom bars", "Number and diameter of the bars along the bottom face", |ui| {
            bar_group(ui, &mut b.bottom_count, &mut b.bottom_diameter, units)
        });
        row(ui, "Stirrup legs / spacing", "Vertical stirrup legs and their spacing (stirrup diameter above)", |ui| {
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut b.stirrup_legs).range(1..=8).suffix(" legs"));
                quantity(ui, &mut b.stirrup_spacing, Quantity::Length, units, 0.005);
            });
        });
    }
}

/// EN 1992-1-1 nationally determined parameters.
fn ec2_ndp_fields(ui: &mut Ui, n: &mut Ec2Ndp) {
    let factor = |ui: &mut Ui, v: &mut f64, lo: f64, hi: f64| {
        ui.add(DragValue::new(v).speed(0.005).range(lo..=hi).max_decimals(4));
    };
    egui::Grid::new("ec2_ndp").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, "γc", "Partial factor for concrete, persistent and transient situations (2.4.2.4); recommended 1.5", |ui| factor(ui, &mut n.gamma_c, 1.0, 2.0));
        row(ui, "γs", "Partial factor for reinforcement (2.4.2.4); recommended 1.15", |ui| factor(ui, &mut n.gamma_s, 1.0, 1.5));
        row(ui, "αcc", "Long-term effects on the compressive strength (3.1.6(1)); recommended 1.0", |ui| factor(ui, &mut n.alpha_cc, 0.8, 1.0));
        row(ui, "αct", "Long-term effects on the tensile strength (3.1.6(2)); recommended 1.0", |ui| factor(ui, &mut n.alpha_ct, 0.8, 1.0));
        row(ui, "CRd,c · γc", "Coefficient of VRd,c: CRd,c = value/γc (6.2.2(1)); recommended 0.18", |ui| factor(ui, &mut n.crd_c, 0.1, 0.25));
        row(ui, "k1", "Axial-stress coefficient of VRd,c (6.2.2(1)); recommended 0.15", |ui| factor(ui, &mut n.k1, 0.0, 0.3));
        row(ui, "cot θ min / max", "Limits of the strut inclination (6.2.3(2)); recommended 1.0 and 2.5", |ui| {
            ui.horizontal(|ui| {
                factor(ui, &mut n.cot_theta_min, 1.0, 3.0);
                factor(ui, &mut n.cot_theta_max, 1.0, 3.0);
            });
        });
        row(ui, "ν coefficient", "ν = value·(1 − fck/250) for concrete cracked in shear (6.2.2(6)); recommended 0.6", |ui| factor(ui, &mut n.nu_coefficient, 0.4, 1.0));
        row(ui, "ρw,min coefficient", "ρw,min = value·√fck/fyk (9.2.2(5)); recommended 0.08", |ui| factor(ui, &mut n.rho_w_min, 0.0, 0.2));
        row(ui, "Beam As,min", "As,min = max(a·fctm/fyk, b)·bt·d (9.2.1.1(1)); recommended 0.26 and 0.0013", |ui| {
            ui.horizontal(|ui| {
                factor(ui, &mut n.as_min_fctm, 0.0, 1.0);
                factor(ui, &mut n.as_min_floor, 0.0, 0.01);
            });
        });
        row(ui, "Beam As,max / Ac", "Largest tension or compression steel (9.2.1.1(3)); recommended 0.04", |ui| factor(ui, &mut n.as_max, 0.01, 0.1));
        row(ui, "Column As,min", "As,min = max(a·NEd/fyd, b·Ac) (9.5.2(2)); recommended 0.10 and 0.002", |ui| {
            ui.horizontal(|ui| {
                factor(ui, &mut n.col_as_min_axial, 0.0, 0.5);
                factor(ui, &mut n.col_as_min_floor, 0.0, 0.02);
            });
        });
        row(ui, "Column As,max / Ac", "Largest column steel outside laps (9.5.2(3)); recommended 0.04", |ui| factor(ui, &mut n.col_as_max, 0.01, 0.1));
        row(ui, "θ0", "Basic inclination of the geometric imperfection (5.2(5)); recommended 1/200", |ui| factor(ui, &mut n.theta_0, 0.0, 0.02));
        row(ui, "λlim factor", "λlim = value·A·B·C/√n (5.8.3.1(1)); recommended 20", |ui| factor(ui, &mut n.lambda_lim, 5.0, 40.0));
        row(ui, "xu/d max", "Largest beam neutral-axis depth without redistribution, up to C50/60 and above (5.6.3(2)); 0.45 and 0.35", |ui| {
            ui.horizontal(|ui| {
                factor(ui, &mut n.xu_d_max, 0.1, 0.8);
                factor(ui, &mut n.xu_d_max_high, 0.1, 0.8);
            });
        });
    });
}

/// Reinforcing steel materials of the model (name, fy), for taking fy and fyt from a grade.
fn rebar_grades(model: &Model) -> Vec<(String, f64)> {
    model.materials.iter().filter(|(_, m)| m.kind == MaterialKind::Rebar && m.fy > 0.0).map(|(_, m)| (m.name.clone(), m.fy)).collect()
}

fn concrete_defaults(ui: &mut Ui, p: &mut ConcreteDesignParams, units: &UnitSystem, code: ConcreteCode, rebars: &[(String, f64)]) {
    let aci = code == ConcreteCode::Aci318_19;
    egui::Grid::new("aci_defaults").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, "Member type", "How members are designed; Auto designs vertical members as columns", |ui| {
            egui::ComboBox::from_id_salt("aci_type").selected_text(member_type_label(p.member_type)).show_ui(ui, |ui| {
                for t in [ConcreteMemberType::Auto, ConcreteMemberType::Beam, ConcreteMemberType::Column] {
                    ui.selectable_value(&mut p.member_type, t, member_type_label(t));
                }
            });
        });
        row(ui, "Cover to top bars", "Distance from the top face to the centre of the top bars", |ui| quantity(ui, &mut p.cover_top, Quantity::Length, units, 0.005));
        row(ui, "Cover to bottom bars", "Distance from the bottom face to the centre of the bottom bars", |ui| {
            quantity(ui, &mut p.cover_bottom, Quantity::Length, units, 0.005)
        });
        row(ui, "Side cover", "Distance from the side faces to the centre of the bars (every column face)", |ui| {
            quantity(ui, &mut p.cover_side, Quantity::Length, units, 0.005)
        });
        row(ui, "Bar diameter", "Longitudinal bar diameter (column check mode, torsion geometry)", |ui| {
            quantity(ui, &mut p.bar_diameter, Quantity::Length, units, 0.001)
        });
        row(ui, "Tie / stirrup diameter", "Transverse bar diameter (torsion geometry)", |ui| quantity(ui, &mut p.stirrup_diameter, Quantity::Length, units, 0.001));
        let (fy, fyt) = if aci { ("fy", "fyt") } else { ("fyk", "fywk") };
        row(ui, fy, "Yield strength of the longitudinal bars", |ui| quantity(ui, &mut p.fy, Quantity::Stress, units, 5.0e6));
        row(ui, fyt, "Yield strength of the transverse bars", |ui| quantity(ui, &mut p.fyt, Quantity::Stress, units, 5.0e6));
        row(ui, "From rebar grade", "Set both yield strengths from a reinforcing steel material of the model (Define > Materials)", |ui| {
            let current = rebars.iter().find(|(_, fy)| *fy == p.fy && *fy == p.fyt).map_or("Choose…", |(n, _)| n.as_str());
            ui.add_enabled_ui(!rebars.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("concrete_rebar_grade").selected_text(current).show_ui(ui, |ui| {
                    for (name, fy) in rebars {
                        if ui.selectable_label(current == name, name).clicked() {
                            p.fy = *fy;
                            p.fyt = *fy;
                        }
                    }
                });
            })
            .response
            .on_disabled_hover_text("The model has no reinforcing steel material");
        });
        if aci {
            row(ui, "λ (lightweight)", "Lightweight concrete modification factor; 1.0 for normal weight", |ui| {
                ui.add(DragValue::new(&mut p.lambda).speed(0.01).range(0.5..=1.0).max_decimals(2));
            });
            row(ui, "4/3 rule (9.6.1.3)", "The beam minimum steel need not exceed 4/3 of the steel required by analysis", |ui| {
                ui.checkbox(&mut p.four_thirds_rule, "");
            });
            row(ui, "Beam ρ max", "Largest tension steel ratio accepted in a beam before it is reported as too small", |ui| {
                ui.add(DragValue::new(&mut p.beam_rho_max).speed(0.001).range(0.005..=0.08).max_decimals(3));
            });
        }
        beam_fields(ui, p, units);
        row(ui, "Column mode", "Design finds the smallest steel ratio (1 % to 8 %); check verifies the given bars", |ui| {
            egui::ComboBox::from_id_salt("aci_mode").selected_text(mode_label(p.column_mode)).show_ui(ui, |ui| {
                for m in [ColumnMode::Design, ColumnMode::Check] {
                    ui.selectable_value(&mut p.column_mode, m, mode_label(m));
                }
            });
        });
        row(ui, "Column bars", "Bar layout of columns", |ui| layout_field(ui, "aci_layout", &mut p.column_layout));
        if aci {
            row(ui, "Transverse steel", "Tied or spiral columns (φ factors and axial limit)", |ui| {
                egui::ComboBox::from_id_salt("aci_conf").selected_text(p.confinement.label()).show_ui(ui, |ui| {
                    for c in [Confinement::Tied, Confinement::Spiral] {
                        ui.selectable_value(&mut p.confinement, c, c.label());
                    }
                });
            });
        }
        let k_tip = if aci { "Effective length factors of columns" } else { "Effective length factors l0/l of columns (5.8.3.2)" };
        row(ui, "k33 / k22", k_tip, |ui| {
            ui.horizontal(|ui| {
                ratio(ui, &mut p.k33, 10.0);
                ratio(ui, &mut p.k22, 10.0);
            });
        });
        row(ui, "lu33 / L, lu22 / L", "Unsupported lengths as fractions of the member length", |ui| {
            ui.horizontal(|ui| {
                ratio(ui, &mut p.unsupported_ratio_33, 1.0);
                ratio(ui, &mut p.unsupported_ratio_22, 1.0);
            });
        });
        if aci {
            row(ui, "Sway storey", "Columns of storeys not braced against sidesway (analyse with P-Delta)", |ui| {
                ui.checkbox(&mut p.sway, "");
            });
            row(ui, "βdns", "Sustained-load ratio for EI of non-sway columns (6.6.4.4.4)", |ui| {
                ui.add(DragValue::new(&mut p.beta_dns).speed(0.01).range(0.0..=1.0).max_decimals(2));
            });
        } else {
            row(ui, "Unbraced (sway)", "Columns not braced against sidesway: rm = 1, no equivalent moment; give l0 for the sway mode (5.8.3.2)", |ui| {
                ui.checkbox(&mut p.sway, "");
            });
            row(ui, "φef", "Effective creep ratio of columns (5.8.4) for λlim and the nominal curvature", |ui| {
                ui.add(DragValue::new(&mut p.creep_ratio).speed(0.05).range(0.0..=5.0).max_decimals(2));
            });
        }
    });
}

fn concrete_preferences(ui: &mut Ui, s: &mut DesignSettings, n_overwrites: usize, units: &UnitSystem, rebars: &[(String, f64)]) {
    let mut code = s.concrete_code;
    ui.horizontal(|ui| {
        ui.label("Design code");
        egui::ComboBox::from_id_salt("concrete_code").selected_text(code.family().designation()).width(180.0).show_ui(ui, |ui| {
            for c in ConcreteCode::ALL {
                ui.selectable_value(&mut code, c, c.family().designation());
            }
        });
    });
    if code != s.concrete_code {
        s.set_concrete_code(code);
    }
    edition_selector(ui, s, s.concrete_code.family());
    ui.add_space(4.0);
    let code = s.concrete_code;
    // The edition and NDP-set rows above take about 120 px; the window keeps its former height.
    egui::ScrollArea::vertical().id_salt("concrete_prefs_scroll").max_height(480.0).show(ui, |ui| {
        if code == ConcreteCode::En1992_1_1 {
            ui.label(RichText::new("Nationally determined parameters").strong());
            ndp_set_selector(ui, s, CodeFamily::En1992_1_1);
            ec2_ndp_fields(ui, &mut s.concrete.ec2);
            validation(ui, s.concrete.ec2.validate());
            ui.label(RichText::new("The NDPs come from the NDP set; change individual values here for the project.").weak().size(11.0));
            ui.add_space(4.0);
        }
        ui.label(RichText::new("Default member parameters").strong());
        concrete_defaults(ui, &mut s.concrete.defaults, units, code, rebars);
        validation(ui, s.concrete.defaults.validate());
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(format!("{n_overwrites} member overwrite(s)"));
        if ui.add_enabled(n_overwrites > 0, egui::Button::new("Clear overwrites")).clicked() {
            s.concrete.overrides.clear();
        }
        let tip = if code == ConcreteCode::En1992_1_1 { "Restore the default parameters and the values of the NDP set" } else { "Restore the default parameters" };
        if ui.button("Reset defaults").on_hover_text(tip).clicked() {
            s.concrete.defaults = ConcreteDesignParams::default();
            if code == ConcreteCode::En1992_1_1 {
                s.concrete.ec2 = Ec2Ndp::default();
                if let Some(annex) = s.concrete_standard().ndp {
                    let _ = s.apply_ndp_set(CodeFamily::En1992_1_1, &annex);
                }
            }
        }
    });
}

fn preferences(ctx: &Context, state: &mut State) {
    let Some(kind) = state.design_ui.prefs else { return };
    let units = state.units();
    let rebars = rebar_grades(&state.model);
    let mut settings = state.design.settings.clone();
    let mut open = true;
    let title = match kind {
        DesignKind::Steel => "Steel design preferences",
        DesignKind::Concrete => "Concrete design preferences",
    };
    let n = match kind {
        DesignKind::Steel => match settings.steel.code {
            DesignCode::Aisc360_16 => settings.steel.overrides.len(),
            DesignCode::En1993_1_1 => settings.steel.ec3.overrides.len(),
        },
        DesignKind::Concrete => settings.concrete.overrides.len(),
    };
    let mut close = false;
    crate::util::dialog(ctx, title).id(egui::Id::unique(("design_prefs", kind))).open(&mut open).resizable(false).show(ctx, |ui| {
        match kind {
            DesignKind::Steel => steel_preferences(ui, &mut settings, n),
            DesignKind::Concrete => concrete_preferences(ui, &mut settings, n, &units, &rebars),
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Combinations").on_hover_text(
                "Enumeration checks every design combination at every station. Envelope first takes, at every station, \
                 the extreme of each force over all design combinations and checks the corners of that envelope: \
                 faster with many combinations, slightly conservative, and the governing combination is an envelope. \
                 Deflection and drift checks use the combinations themselves in both modes. Applies to steel and concrete.",
            );
            egui::ComboBox::from_id_salt("design_mode").selected_text(settings.mode.label()).width(220.0).show_ui(ui, |ui| {
                for m in keystone_design::DesignMode::ALL {
                    ui.selectable_value(&mut settings.mode, m, m.label());
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Saved with the model. Start the design again to apply changes.").weak().size(11.0));
            if ui.button("Close").clicked() {
                close = true;
            }
        });
    });
    if settings != state.design.settings {
        state.design.settings = settings;
        state.dirty = true;
    }
    if !open || close {
        state.design_ui.prefs = None;
    }
}

// ---- design combinations ---------------------------------------------------------------------

fn combinations(ctx: &Context, state: &mut State) {
    let Some(kind) = state.design_ui.combos else { return };
    let Some((draft_kind, mut list, mut auto)) = state.design_ui.combo_draft.take() else {
        state.design_ui.combos = None;
        return;
    };
    if draft_kind != kind {
        state.design_ui.combos = None;
        return;
    }
    let model = &state.model;
    let mut open = true;
    let mut done: Option<bool> = None;
    let title = match kind {
        DesignKind::Steel => "Steel design combinations",
        DesignKind::Concrete => "Concrete design combinations",
    };
    let candidates: Vec<(ResultSource, String, &'static str)> = model
        .combos
        .iter()
        .map(|(id, c)| (ResultSource::Combo(id), c.name.clone(), "Combination"))
        .chain(model.cases.iter().filter(|(_, c)| c.is_combinable()).map(|(id, c)| (ResultSource::Case(id), c.name.clone(), c.type_label())))
        .collect();
    crate::util::dialog(ctx, title).id(egui::Id::unique(("design_combos", kind))).open(&mut open).resizable(false).show(ctx, |ui| {
        if ui.checkbox(&mut auto, "Automatic: every load combination").on_hover_text("Without load combinations, every linear static case").changed() && auto {
            list = DesignSettings::automatic_sources(model);
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            egui::Grid::new("design_combo_list").num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
                for (src, name, what) in &candidates {
                    let mut on = list.contains(src);
                    let r = ui.add_enabled(!auto, egui::Checkbox::new(&mut on, name));
                    if r.changed() {
                        if on {
                            list.push(*src);
                        } else {
                            list.retain(|x| x != src);
                        }
                    }
                    ui.label(RichText::new(*what).weak());
                    ui.end_row();
                }
            });
        });
        if candidates.is_empty() {
            ui.label(RichText::new("The model has no load combinations or combinable cases.").weak());
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!auto, egui::Button::new("All")).clicked() {
                list = candidates.iter().map(|c| c.0).collect();
            }
            if ui.add_enabled(!auto, egui::Button::new("None")).clicked() {
                list.clear();
            }
            ui.label(RichText::new(format!("{} selected", if auto { DesignSettings::automatic_sources(model).len() } else { list.len() })).weak());
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                done = Some(true);
            }
            if ui.button("Cancel").clicked() {
                done = Some(false);
            }
        });
    });
    match done {
        Some(true) => {
            // Keep model order.
            let ordered: Vec<ResultSource> = candidates.iter().map(|c| c.0).filter(|s| list.contains(s)).collect();
            let value = (!auto).then_some(ordered);
            let s = &mut state.design.settings;
            let slot = match kind {
                DesignKind::Steel => &mut s.steel_combos,
                DesignKind::Concrete => &mut s.concrete_combos,
            };
            if *slot != value {
                *slot = value;
                state.dirty = true;
            }
            state.design_ui.combos = None;
        }
        Some(false) => state.design_ui.combos = None,
        None if !open => state.design_ui.combos = None,
        None => state.design_ui.combo_draft = Some((kind, list, auto)),
    }
}
