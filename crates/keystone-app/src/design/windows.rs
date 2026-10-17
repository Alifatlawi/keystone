//! Design preferences (code and edition, national parameters with the NDP set
//! they came from, default member parameters) and the choice of design
//! combinations, one window each for steel and concrete.

use super::DesignKind;
use crate::state::State;
use eframe::egui::{self, Context, DragValue, RichText, Ui};
use keystone_core::units::LengthUnit;
use keystone_core::*;
use keystone_design::concrete::aci318::{BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteMemberType, Confinement, FlangeInput, RebarStrength, SecondOrderMethod, SwayMagnification};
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
        "gamma_ce" => "γcE",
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
        row(ui, "Axial force and flexure", "H1 (H2 for single angles), or H2-1 with the signs of the stresses at the section corners for any shape", |ui| {
            egui::ComboBox::from_id_salt((id, "interaction")).selected_text(p.interaction.label()).show_ui(ui, |ui| {
                for m in keystone_design::InteractionMethod::ALL {
                    ui.selectable_value(&mut p.interaction, m, m.label());
                }
            });
        });
        row(
            ui,
            "Torsion (H3)",
            "Check torsion: H3.1/H3.2 for HSS; for other shapes the normal and shear stresses of H3.3 with warping torsion by AISC Design Guide 9 (I-shapes, channels) or pure torsion",
            |ui| {
                ui.checkbox(&mut p.torsion, "check");
            },
        );
        if p.torsion {
            row(ui, "Warping at the ends", "End restraint of warping of I-shapes and channels (twist is restrained at both ends)", |ui| {
                egui::ComboBox::from_id_salt((id, "warping")).selected_text(p.warping.label()).show_ui(ui, |ui| {
                    for w in keystone_design::WarpingRestraint::ALL {
                        ui.selectable_value(&mut p.warping, w, w.label());
                    }
                });
            });
        }
        row(
            ui,
            "Double-angle connectors (m)",
            "E6: distance a between intermediate connectors of double angles (modified slenderness about the axis of symmetry); untick when the angles act as a unit",
            |ui| {
                ui.horizontal(|ui| {
                    let mut on = p.connectors.is_some();
                    if ui.checkbox(&mut on, "").changed() {
                        p.connectors = on.then_some(keystone_design::Connectors { spacing: 1.0, kind: keystone_design::ConnectorKind::default() });
                    }
                    if let Some(c) = &mut p.connectors {
                        ui.add(DragValue::new(&mut c.spacing).speed(0.01).range(0.01..=50.0).max_decimals(3));
                        egui::ComboBox::from_id_salt((id, "connector_kind")).selected_text(c.kind.label()).show_ui(ui, |ui| {
                            for k in keystone_design::ConnectorKind::ALL {
                                ui.selectable_value(&mut c.kind, k, k.label());
                            }
                        });
                    } else {
                        ui.label(RichText::new("act as a unit").weak());
                    }
                });
            },
        );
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

/// T- and L-beams: where the flange comes from (both codes).
fn flange_fields(ui: &mut Ui, p: &mut ConcreteDesignParams, units: &UnitSystem, aci: bool) {
    let tip = if aci {
        "T- and L-beams: the flange from the slab areas along the beam (effective width per ACI 318-19 6.3.2.1) or a given effective width; a Tee section always uses its own flange"
    } else {
        "T- and L-beams: the flange from the slab areas along the beam (beff per EN 1992-1-1 5.3.2.1 with l0 between the points of zero moment) or a given effective width; a Tee section always uses its own flange"
    };
    row(ui, "Beam flange", tip, |ui| {
        let given = match p.flange {
            g @ FlangeInput::Given { .. } => g,
            _ => FlangeInput::Given { width: 1.0, thickness: 0.15 },
        };
        egui::ComboBox::from_id_salt("concrete_flange").selected_text(p.flange.label()).show_ui(ui, |ui| {
            for f in [FlangeInput::None, FlangeInput::FromSlab, given] {
                ui.selectable_value(&mut p.flange, f, f.label());
            }
        });
    });
    if let FlangeInput::Given { width, thickness } = &mut p.flange {
        row(ui, "Flange width / thickness", "Effective flange width be (web included) and flange thickness hf", |ui| {
            ui.horizontal(|ui| {
                quantity(ui, width, Quantity::Length, units, 0.01);
                quantity(ui, thickness, Quantity::Length, units, 0.005);
            });
        });
    }
    if aci && !p.flange.is_none() {
        row(ui, "Statically determinate", "Cantilever T-beams: with the flange in tension As,min uses min(bf, 2·bw) (9.6.1.2)", |ui| {
            ui.checkbox(&mut p.statically_determinate, "");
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
        row(ui, "γcE", "Partial factor of Ecd = Ecm/γcE for the nominal-stiffness method (5.8.6(3)); recommended 1.2", |ui| factor(ui, &mut n.gamma_ce, 1.0, 2.0));
        row(ui, "xu/d max", "Largest beam neutral-axis depth without redistribution, up to C50/60 and above (5.6.3(2)); 0.45 and 0.35", |ui| {
            ui.horizontal(|ui| {
                factor(ui, &mut n.xu_d_max, 0.1, 0.8);
                factor(ui, &mut n.xu_d_max_high, 0.1, 0.8);
            });
        });
    });
}

// ---- concrete cover and reinforcement -------------------------------------------------------

/// Bar sizes and covers in the customary small unit of the display length
/// unit: mm for metric units, in for imperial ones (factor from SI, label).
pub(crate) fn bar_unit(units: &UnitSystem) -> (f64, &'static str) {
    match units.length {
        LengthUnit::In | LengthUnit::Ft => (1.0 / 0.0254, "in"),
        _ => (1.0e3, "mm"),
    }
}

/// A bar size or cover in [`bar_unit`]; returns whether it changed.
fn bar_length(ui: &mut Ui, v: &mut f64, units: &UnitSystem) -> bool {
    let (k, label) = bar_unit(units);
    let mut d = *v * k;
    let speed = if label == "mm" { 1.0 } else { 0.05 };
    let r = ui.add(DragValue::new(&mut d).speed(speed).range(0.0..=f64::MAX).max_decimals(3).suffix(format!(" {label}")));
    if r.changed() && d > 0.0 {
        *v = d / k;
        return true;
    }
    false
}

/// Short text of a bar size or cover with its unit.
pub(crate) fn fmt_bar(units: &UnitSystem, si: f64) -> String {
    let (k, label) = bar_unit(units);
    let v = si * k;
    if label == "mm" { format!("{} mm", trim(v, 1)) } else { format!("{} in", trim(v, 3)) }
}

fn trim(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Tooltip of the nominal cover, per code.
pub(crate) fn cover_tip(aci: bool) -> &'static str {
    if aci {
        "Specified cover: concrete surface to the outermost bars, the stirrups or ties (ACI 318-19 20.5.1.3; Table 20.5.1.3.1: \
         40 mm / 1.5 in for beams and columns not exposed to weather or ground, 50 mm / 2 in exposed with No. 6 bars and larger, \
         75 mm / 3 in cast against ground)"
    } else {
        "Nominal cover cnom = cmin + Δcdev to the surface of the links (EN 1992-1-1 4.4.1; cmin from the bond and the exposure \
         class, Table 4.4N, e.g. 15 mm for XC1 and 25 mm for XC3 in structural class S4; Δcdev = 10 mm recommended)"
    }
}

/// The axis distances and effective depths as a short text.
pub(crate) fn derived_text(p: &ConcreteDesignParams, units: &UnitSystem, depth: Option<f64>) -> (String, String) {
    let [t, b, s] = p.axis_distances();
    let unit = bar_unit(units).1;
    let n = |v: f64| fmt_bar(units, v).trim_end_matches(unit).trim_end().to_string();
    let axis = format!("{} / {} / {} {unit}", n(t), n(b), n(s));
    let d = match depth {
        Some(h) => {
            let (db, dt) = p.effective_depths(h);
            format!("{} / {} {unit}", n(db), n(dt))
        }
        None => format!("h − {} / h − {} {unit}", n(b), n(t)),
    };
    (axis, d)
}

/// Tooltips of the derived rows.
pub(crate) const AXIS_TIP: &str = "Face to the centre of the bars, top / bottom / sides: a = cnom + Øw + Ø/2";
pub(crate) const DEPTH_TIP: &str = "d = h − a of the bottom bars (+M) / of the top bars (−M)";

/// Converts old axis-distance covers to the equivalent nominal cover (faces
/// with no room for a link and half a bar get 1 mm).
pub(crate) fn convert_to_nominal(p: &mut ConcreteDesignParams) {
    let mut c = p.equivalent_nominal_cover();
    for v in [&mut c.top, &mut c.bottom, &mut c.side] {
        *v = v.max(0.001);
    }
    p.nominal_cover = Some(c);
    p.sync_axis_distances();
}

/// Nominal cover, link and bar diameters with the derived axis distances
/// and effective depths; old settings (axis distances) are shown as such
/// with their equivalent nominal cover. Returns whether anything changed.
fn cover_fields(ui: &mut Ui, p: &mut ConcreteDesignParams, units: &UnitSystem, aci: bool) -> bool {
    let before = *p;
    let tip = cover_tip(aci);
    let (cnom, link) = if aci { ("Cover", "Tie / stirrup Ø") } else { ("cnom", "Link Øw") };
    egui::Grid::new("concrete_cover").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        match &mut p.nominal_cover {
            Some(c) => {
                row(ui, &format!("{cnom} top"), tip, |ui| {
                    bar_length(ui, &mut c.top, units);
                });
                row(ui, &format!("{cnom} bottom"), tip, |ui| {
                    bar_length(ui, &mut c.bottom, units);
                });
                row(ui, &format!("{cnom} sides"), &format!("{tip}. Sides of beams and every face of columns."), |ui| {
                    bar_length(ui, &mut c.side, units);
                });
            }
            None => {
                let axis_tip = "Old settings: distance from the face to the centre of the bars (axis distance), not the cover";
                row(ui, "Axis distance top", axis_tip, |ui| {
                    bar_length(ui, &mut p.cover_top, units);
                });
                row(ui, "Axis distance bottom", axis_tip, |ui| {
                    bar_length(ui, &mut p.cover_bottom, units);
                });
                row(ui, "Axis distance sides", axis_tip, |ui| {
                    bar_length(ui, &mut p.cover_side, units);
                });
            }
        }
        row(ui, link, "Diameter of the links, stirrups or ties (axis distance, torsion)", |ui| {
            bar_length(ui, &mut p.stirrup_diameter, units);
        });
        row(ui, "Bar Ø", "Longitudinal bar diameter: column bars, beam bars in design mode (beams in check mode use the given bars)", |ui| {
            bar_length(ui, &mut p.bar_diameter, units);
        });
        let (axis, d) = derived_text(p, units, None);
        row(ui, "Axis distance a", AXIS_TIP, |ui| {
            ui.label(RichText::new(axis).monospace());
        });
        row(ui, "Effective depth d", DEPTH_TIP, |ui| {
            ui.label(RichText::new(d).weak());
        });
    });
    if p.nominal_cover.is_none() {
        let e = p.equivalent_nominal_cover();
        let text = format!(
            "From an older file: these values are axis distances to the bar centres, not the cover. Equivalent {cnom}: top {}, bottom {}, sides {}.",
            fmt_bar(units, e.top),
            fmt_bar(units, e.bottom),
            fmt_bar(units, e.side)
        );
        ui.scope(|ui| {
            ui.set_max_width(420.0);
            ui.add(egui::Label::new(RichText::new(text).color(ui.visuals().warn_fg_color).size(11.0)).wrap());
        });
        if ui.button("Use nominal cover").on_hover_text("Enter the cover to the links instead; the equivalent values keep the bar positions").clicked() {
            convert_to_nominal(p);
        }
    } else if *p != before {
        p.sync_axis_distances();
    }
    *p != before
}

/// A small cross-section sketch: concrete, links and bars at the axis
/// distances, with the nominal cover (left), the axis distance and d (right)
/// dimensioned and the values listed below. `section` is (h, b) of a
/// rectangular section, else a generic 300 × 500 beam.
pub(crate) fn cover_sketch(ui: &mut Ui, p: &ConcreteDesignParams, units: &UnitSystem, section: Option<(f64, f64)>) {
    let (h, b) = section.unwrap_or((0.5, 0.3));
    // Never wider than the space given (the properties panel must not grow).
    let size = egui::vec2(ui.available_width().clamp(100.0, 220.0), 196.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let v = ui.visuals();
    let (text, weak) = (v.text_color(), v.weak_text_color());
    let scale = (150.0 / h as f32).min(100.0 / b as f32);
    let (w, ht) = (b as f32 * scale, h as f32 * scale);
    let concrete = egui::Rect::from_min_size(rect.left_top() + egui::vec2(52.0, 4.0), egui::vec2(w, ht));
    painter.rect_filled(concrete, 0.0, v.faint_bg_color);
    painter.rect_stroke(concrete, 0.0, egui::Stroke::new(1.0, text), egui::StrokeKind::Inside);
    let [at, ab, aside] = p.axis_distances();
    let link = p.stirrup_diameter as f32 * scale;
    let (tb, bb, sb) = (p.top_bar_diameter(), p.bottom_bar_diameter(), p.bar_diameter);
    // Link centreline: half a link outside the bar surface.
    let inset = |a: f64, bar: f64| (a - 0.5 * bar) as f32 * scale - 0.5 * link;
    let link_rect = egui::Rect::from_min_max(
        concrete.min + egui::vec2(inset(aside, sb), inset(at, tb)),
        concrete.max - egui::vec2(inset(aside, sb), inset(ab, bb)),
    );
    painter.rect_stroke(link_rect, 2.0, egui::Stroke::new(link.max(1.5), egui::Color32::from_rgb(200, 120, 40)), egui::StrokeKind::Middle);
    let bar_row = |y: f32, d: f64| {
        let r = (d as f32 * scale * 0.5).max(2.0);
        let (x0, x1) = (concrete.min.x + aside as f32 * scale, concrete.max.x - aside as f32 * scale);
        for k in 0..3 {
            painter.circle_filled(egui::pos2(x0 + (x1 - x0) * k as f32 / 2.0, y), r, v.strong_text_color());
        }
    };
    let y_bot = concrete.max.y - ab as f32 * scale;
    bar_row(concrete.min.y + at as f32 * scale, tb);
    bar_row(y_bot, bb);
    let font = egui::FontId::proportional(11.0);
    let dim = |x: f32, y0: f32, y1: f32, tag: &str, left: bool| {
        let s = egui::Stroke::new(1.0, weak);
        painter.line_segment([egui::pos2(x, y0), egui::pos2(x, y1)], s);
        for y in [y0, y1] {
            painter.line_segment([egui::pos2(x - 3.0, y), egui::pos2(x + 3.0, y)], s);
        }
        let (pos, align) = if left { (egui::pos2(x - 5.0, 0.5 * (y0 + y1)), egui::Align2::RIGHT_CENTER) } else { (egui::pos2(x + 5.0, 0.5 * (y0 + y1)), egui::Align2::LEFT_CENTER) };
        painter.text(pos, align, tag, font.clone(), text);
    };
    let nominal = p.nominal_cover.unwrap_or_else(|| p.equivalent_nominal_cover());
    let cnom = if p.nominal_cover.is_some() { "cnom" } else { "c equiv." };
    dim(concrete.min.x - 8.0, concrete.max.y - nominal.bottom as f32 * scale, concrete.max.y, cnom, true);
    dim(concrete.max.x + 8.0, y_bot, concrete.max.y, "a", false);
    dim(concrete.max.x + 30.0, concrete.min.y, y_bot, "d", false);
    // The values, below the section.
    let d = match section {
        Some((h, _)) => fmt_bar(units, h - ab),
        None => format!("h − {}", fmt_bar(units, ab)),
    };
    let lines = [
        format!("{cnom} {}, Øw {}, Ø {}", fmt_bar(units, nominal.bottom), fmt_bar(units, p.stirrup_diameter), fmt_bar(units, bb)),
        format!("a = {cnom} + Øw + Ø/2 = {}", fmt_bar(units, ab)),
        format!("d = {d}"),
    ];
    for (k, line) in lines.iter().enumerate() {
        painter.text(egui::pos2(rect.left() + 4.0, concrete.max.y + 4.0 + 12.0 * k as f32), egui::Align2::LEFT_TOP, line, egui::FontId::proportional(10.5), weak);
    }
}

/// Rebar grade of a bar group: a model material of kind Rebar, or the number.
fn grade_field(ui: &mut Ui, id: &str, grade: &mut Option<MaterialId>, value: &mut f64, model: &Model, units: &UnitSystem) {
    let grades: Vec<(MaterialId, String, f64)> =
        model.materials.iter().filter(|(_, m)| m.kind == MaterialKind::Rebar).map(|(id, m)| (id, m.name.clone(), m.fy)).collect();
    let selected = match grade {
        Some(g) => model.materials.get(*g).map_or("(missing material)".to_string(), |m| m.name.clone()),
        None => "Value".to_string(),
    };
    ui.horizontal(|ui| {
        let tip = if grades.is_empty() { "No rebar materials in the model: add one (type Rebar) in the materials to reference its grade" } else { "Rebar material of the model, or a value" };
        egui::ComboBox::from_id_salt(id).selected_text(selected).width(110.0).show_ui(ui, |ui| {
            ui.selectable_value(grade, None, "Value");
            for (g, name, _) in &grades {
                ui.selectable_value(grade, Some(*g), name);
            }
        })
        .response
        .on_hover_text(tip);
        let probe = ConcreteDesignParams { rebar_material: *grade, fy: *value, ..Default::default() };
        match probe.longitudinal_strength(model) {
            RebarStrength::Value(_) => quantity(ui, value, Quantity::Stress, units, 5.0e6),
            RebarStrength::Grade(_, fy) => {
                ui.label(RichText::new(format!("{:.0} {}", units.to_display(Quantity::Stress, fy), Quantity::Stress.label(units))).monospace());
            }
            RebarStrength::Fallback(_, why) => {
                quantity(ui, value, Quantity::Stress, units, 5.0e6);
                ui.label(RichText::new("!").color(ui.visuals().warn_fg_color)).on_hover_text(format!("{why}; this value is used"));
            }
        }
    });
}

fn concrete_defaults(ui: &mut Ui, p: &mut ConcreteDesignParams, units: &UnitSystem, code: ConcreteCode, model: &Model) {
    let aci = code == ConcreteCode::Aci318_19;
    egui::Grid::new("aci_type_grid").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, "Member type", "How members are designed; Auto designs vertical members as columns", |ui| {
            egui::ComboBox::from_id_salt("aci_type").selected_text(member_type_label(p.member_type)).show_ui(ui, |ui| {
                for t in [ConcreteMemberType::Auto, ConcreteMemberType::Beam, ConcreteMemberType::Column] {
                    ui.selectable_value(&mut p.member_type, t, member_type_label(t));
                }
            });
        });
    });
    ui.add_space(2.0);
    ui.label(RichText::new("Cover and bars").strong());
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            cover_fields(ui, p, units, aci);
        });
        cover_sketch(ui, p, units, None);
    });
    ui.add_space(2.0);
    egui::Grid::new("aci_defaults").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        let (fy, fyt) = if aci { ("Bars: grade, fy", "Ties: grade, fyt") } else { ("Bars: grade, fyk", "Links: grade, fywk") };
        row(ui, fy, "Yield strength of the longitudinal bars: from a rebar material of the model, or a value", |ui| {
            grade_field(ui, "concrete_bar_grade", &mut p.rebar_material, &mut p.fy, model, units)
        });
        row(ui, fyt, "Yield strength of the transverse bars: from a rebar material of the model, or a value", |ui| {
            grade_field(ui, "concrete_link_grade", &mut p.link_material, &mut p.fyt, model, units)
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
        flange_fields(ui, p, units, aci);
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
        let n = ConcreteAxisNames::of(code);
        row(ui, n.k, n.k_tip, |ui| {
            ui.horizontal(|ui| {
                ratio(ui, &mut p.k33, 10.0);
                ratio(ui, &mut p.k22, 10.0);
            });
        });
        row(ui, n.lu, "Unsupported lengths as fractions of the member length", |ui| {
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
            if p.sway {
                row(ui, "Sway magnification", "Moment magnification of sway columns (6.6.4.6): off (the analysis moments must be second order), δs from the stability index Q or from ΣPc of the storey; δs = 1 when the combination ran with P-Delta", |ui| {
                    egui::ComboBox::from_id_salt("aci_sway_mag").selected_text(p.sway_magnification.label()).show_ui(ui, |ui| {
                        for m in SwayMagnification::ALL {
                            ui.selectable_value(&mut p.sway_magnification, m, m.label());
                        }
                    });
                });
                row(ui, "βds", "Sustained part of the storey shear for EI of sway columns (6.6.4.6.2); 0 for wind and seismic", |ui| {
                    ui.add(DragValue::new(&mut p.beta_ds).speed(0.01).range(0.0..=0.99).max_decimals(2));
                });
            }
        } else {
            row(ui, "Unbraced (sway)", "Columns not braced against sidesway: rm = 1, no equivalent moment; give l0 for the sway mode (5.8.3.2)", |ui| {
                ui.checkbox(&mut p.sway, "");
            });
            row(ui, "φef", "Effective creep ratio of columns (5.8.4) for λlim and the second-order method", |ui| {
                ui.add(DragValue::new(&mut p.creep_ratio).speed(0.05).range(0.0..=5.0).max_decimals(2));
            });
            row(ui, "Second order", "Second-order method of slender columns (5.8.5): nominal curvature (5.8.8) or nominal stiffness (5.8.7)", |ui| {
                egui::ComboBox::from_id_salt("ec2_second_order").selected_text(p.second_order.label()).show_ui(ui, |ui| {
                    for m in SecondOrderMethod::ALL {
                        ui.selectable_value(&mut p.second_order, m, m.label());
                    }
                });
            });
        }
    });
    // The provided beam bars set the top and bottom axis distances in check mode.
    if p.nominal_cover.is_some() {
        p.sync_axis_distances();
    }
}

/// Axis names of the concrete column parameters per code: EN 1992-1-1 names
/// the axes y (major, local 3) and z (minor, local 2); ACI 318 keeps the local
/// axis numbers 3 and 2.
pub(crate) struct ConcreteAxisNames {
    pub k: &'static str,
    pub k_tip: &'static str,
    pub lu: &'static str,
    pub k_major: &'static str,
    pub k_minor: &'static str,
}

impl ConcreteAxisNames {
    pub fn of(code: ConcreteCode) -> Self {
        match code {
            ConcreteCode::Aci318_19 => Self {
                k: "k33 / k22",
                k_tip: "Effective length factors of columns about local 3 (major) and local 2 (minor)",
                lu: "lu33 / L, lu22 / L",
                k_major: "k33",
                k_minor: "k22",
            },
            ConcreteCode::En1992_1_1 => Self {
                k: "ky / kz",
                k_tip: "Effective length factors l0/l of columns about y-y (major, local 3) and z-z (minor, local 2) (5.8.3.2)",
                lu: "ly / L, lz / L",
                k_major: "ky",
                k_minor: "kz",
            },
        }
    }
}

fn concrete_preferences(ui: &mut Ui, s: &mut DesignSettings, n_overwrites: usize, units: &UnitSystem, model: &Model) {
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
        concrete_defaults(ui, &mut s.concrete.defaults, units, code, model);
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
            DesignKind::Concrete => concrete_preferences(ui, &mut settings, n, &units, &state.model),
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
