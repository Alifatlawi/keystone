//! Project standards: the "Standards" step of File › New model and the
//! Define › Project standards… window (RFEM: Base Data › Standards I).
//! One table of standard groups — combinations and action categories,
//! steel and concrete design, material grades, seismic mass, response
//! spectra, axis naming — with the region choice and National Annex on top.

use super::*;
use keystone_core::loads::combination_settings::CombinationCode;
use keystone_core::model::standards::NATIONAL_ANNEXES;
use keystone_core::{AxisNaming, En1998Occupancy, MassPreset, ProjectStandards, Region, SpectrumStandard};
use keystone_design::common::edition::{CodeEdition, CodeFamily};
use keystone_design::common::registry;
use keystone_library::materials::StarterSet;

/// The implemented editions of the families designing `kind` ("AISC 360-16", …).
fn editions(kind: MaterialKind) -> Vec<String> {
    CodeFamily::ALL
        .into_iter()
        .filter(|f| f.material() == kind)
        .flat_map(registry::editions_of)
        .map(|e: CodeEdition| e.to_string())
        .collect()
}

/// The editions offered for a region first, then the others.
fn ordered_editions(kind: MaterialKind, region: Region) -> Vec<String> {
    let mut all = editions(kind);
    let eurocode = region == Region::Eurocode;
    all.sort_by_key(|e| e.starts_with("EN") != eurocode);
    all
}

fn optional_label(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| "None (choose in the design preferences)".into())
}

/// What the form changed (the caller decides what follows from it).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FormChange {
    /// The region was switched: every row took the region's defaults.
    pub region: bool,
    pub any: bool,
}

/// The standards table. `materials` is the material set of a new model
/// (`None` hides the row, as for an existing model).
pub(crate) fn standards_form(
    ui: &mut Ui,
    s: &mut ProjectStandards,
    materials: Option<(&mut Option<StarterSet>, &mut bool)>,
    id: &str,
) -> FormChange {
    let before = s.clone();
    let mut change = FormChange::default();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Standard family").strong());
        egui::ComboBox::from_id_salt((id, "region")).selected_text(s.region.label()).width(300.0).show_ui(ui, |ui| {
            for r in Region::ALL {
                if ui.selectable_label(s.region == r, r.label()).clicked() && s.region != r {
                    *s = ProjectStandards::for_region(r);
                    change.region = true;
                }
            }
        });
    });
    let note = RichText::new(s.region.description()).small();
    ui.label(if s.region.is_framework_only() { note.color(ui.visuals().warn_fg_color) } else { note.weak() });
    ui.add_space(4.0);
    egui::Grid::new((id, "standards")).num_columns(3).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new("Standard group").strong());
        ui.label(RichText::new("Standard").strong());
        ui.label(RichText::new("National Annex | Edition").strong());
        ui.end_row();

        // Load case classification and combinations.
        ui.label("Load combinations, action categories")
            .on_hover_text("The combination wizard's standard and the action categories offered for load patterns");
        let combo_label = |c: Option<CombinationCode>| c.map_or("None (no code combinations)", |c| c.label());
        egui::ComboBox::from_id_salt((id, "combination")).selected_text(combo_label(s.combination)).width(220.0).show_ui(ui, |ui| {
            for c in [Some(CombinationCode::En1990), Some(CombinationCode::Asce7), None] {
                ui.selectable_value(&mut s.combination, c, combo_label(c));
            }
        });
        if s.region.has_national_annex() {
            let current = s.national_annex().map_or(s.annex.clone(), |a| a.label.to_string());
            egui::ComboBox::from_id_salt((id, "annex")).selected_text(current).width(240.0).show_ui(ui, |ui| {
                for a in NATIONAL_ANNEXES {
                    let r = ui.add_enabled(a.available, egui::Button::selectable(s.annex == a.id, a.label));
                    let r = if a.available {
                        r.on_hover_text("NDPs recommended in the Eurocodes' NOTEs (EN 1990 Table A1.1 and A1.2, EN 1993-1-1, EN 1992-1-1)")
                    } else {
                        r.on_disabled_hover_text("Not available yet: the values of this National Annex must first be entered clause by clause from the published annex")
                    };
                    if r.clicked() {
                        s.annex = a.id.to_string();
                    }
                }
            });
        } else if let Some(local) = s.region.local_codes() {
            ui.label(RichText::new(format!("{} (framework)", local[0])).weak());
        } else {
            ui.label(RichText::new(s.combination.map_or("", |c| c.label())).weak());
        }
        ui.end_row();

        for (kind, group, value, local) in [
            (MaterialKind::Steel, "Steel design", &mut s.steel_design, 1usize),
            (MaterialKind::Concrete, "Concrete design", &mut s.concrete_design, 2),
        ] {
            ui.label(group);
            egui::ComboBox::from_id_salt((id, group)).selected_text(optional_label(value)).width(220.0).show_ui(ui, |ui| {
                for e in ordered_editions(kind, s.region) {
                    let text = e.clone();
                    ui.selectable_value(value, Some(e), text);
                }
                ui.selectable_value(value, None, optional_label(&None));
            });
            match (s.region.local_codes(), value.as_ref()) {
                (Some(local_codes), Some(_)) => {
                    ui.label(RichText::new(format!("{} follows it (framework)", local_codes[local])).weak());
                }
                (_, Some(e)) if e.starts_with("EN") => {
                    ui.label(RichText::new("NDPs of the National Annex").weak());
                }
                _ => {
                    ui.label("");
                }
            }
            ui.end_row();
        }

        if let Some((set, chosen)) = materials {
            ui.label("Material grades");
            let label = |v: &Option<StarterSet>| v.map_or("Template materials (pick grades in Define › Materials)", |s| s.label());
            egui::ComboBox::from_id_salt((id, "materials")).selected_text(label(set)).width(220.0).show_ui(ui, |ui| {
                for v in StarterSet::ALL.into_iter().map(Some).chain([None]) {
                    if ui.selectable_label(*set == v, label(&v)).clicked() {
                        *set = v;
                        *chosen = true;
                    }
                }
            });
            ui.label(RichText::new("concrete, structural steel, reinforcement").weak());
            ui.end_row();
        }

        ui.label("Seismic mass").on_hover_text(
            "The mass source preset (Analyze › Analysis options), resolved at analysis time from the patterns' action \
             categories. EN 1998-1 3.2.4 and 4.2.4: G + ψE·Q with ψE = φ·ψ2 (φ of Table 4.2 for imposed categories A–C: \
             1.0 roof, 0.8 storeys with correlated occupancies, 0.5 independently occupied storeys; 1.0 for D–F). \
             ASCE 7-22 12.7.2: the dead load, 25 % of the storage live load (category E), the partitions pattern, 20 % of \
             the snow where the flat roof snow load exceeds 1.44 kN/m².",
        );
        let kinds = [Some(MassPreset::en1998()), Some(MassPreset::asce7()), None];
        let kind_label = |m: &Option<MassPreset>| m.map_or("Keep the model's mass source", |m| m.label());
        let same = |a: &Option<MassPreset>, b: &Option<MassPreset>| std::mem::discriminant(&a.map(|x| x.label())) == std::mem::discriminant(&b.map(|x| x.label())) && a.map(|x| x.label()) == b.map(|x| x.label());
        egui::ComboBox::from_id_salt((id, "mass")).selected_text(kind_label(&s.seismic_mass)).width(220.0).show_ui(ui, |ui| {
            for k in kinds {
                if ui.selectable_label(same(&s.seismic_mass, &k), kind_label(&k)).clicked() && !same(&s.seismic_mass, &k) {
                    s.seismic_mass = k;
                }
            }
        });
        match &mut s.seismic_mass {
            Some(MassPreset::En1998 { occupancy }) => {
                egui::ComboBox::from_id_salt((id, "occupancy")).selected_text(occupancy.label()).width(240.0).show_ui(ui, |ui| {
                    for o in En1998Occupancy::ALL {
                        ui.selectable_value(occupancy, o, o.label());
                    }
                });
            }
            Some(MassPreset::Asce7 { storage_live, roof_snow, .. }) => {
                ui.horizontal(|ui| {
                    ui.checkbox(storage_live, "25 % storage live");
                    ui.checkbox(roof_snow, "20 % snow");
                });
            }
            None => {
                ui.label("");
            }
        }
        ui.end_row();

        ui.label("Response spectra");
        let spec_label = |v: Option<SpectrumStandard>| v.map_or("Keep the template's", |v| v.label());
        egui::ComboBox::from_id_salt((id, "spectrum")).selected_text(spec_label(s.spectrum)).width(220.0).show_ui(ui, |ui| {
            for v in [Some(SpectrumStandard::En1998), Some(SpectrumStandard::Asce7), None] {
                ui.selectable_value(&mut s.spectrum, v, spec_label(v));
            }
        });
        ui.label(RichText::new("type of the template's spectrum functions").weak());
        ui.end_row();

        ui.label("Axis naming");
        egui::ComboBox::from_id_salt((id, "axes")).selected_text(s.axis_naming.label()).width(220.0).show_ui(ui, |ui| {
            for a in AxisNaming::ALL {
                ui.selectable_value(&mut s.axis_naming, a, a.label());
            }
        });
        ui.label(RichText::new("stored with the model").weak())
            .on_hover_text("The preference is saved now; dialogs, tables and labels switch to it in a later version (EN y/z or SAP 2/3)");
        ui.end_row();
    });
    change.any = change.region || *s != before;
    change
}

// ---- Define › Project standards… --------------------------------------------------------------

/// Define › Project standards…: edits the standards of the open model and
/// applies the defaults that follow from them on request.
#[derive(Default)]
pub struct ProjectStandardsDialog {
    pub open: bool,
    draft: Option<ProjectStandards>,
    /// The standards as last applied (or as opened).
    original: Option<ProjectStandards>,
    design: bool,
    combinations: bool,
    mass: bool,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
}

impl ProjectStandardsDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.draft = Some(state.model.standards.clone().unwrap_or_else(|| standards_of_model(state)));
        self.original = self.draft.clone();
        (self.design, self.combinations, self.mass) = (true, true, false);
        self.unsaved.clear();
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            self.open = false;
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let units = state.units();
        let dirty = Some(&*draft) != self.original.as_ref();
        crate::util::dialog(ctx, "Project standards").open(&mut open).default_width(640.0).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Project standards") {
                Some((widgets::Answer::Apply, _)) => (apply, close) = (true, true),
                Some((widgets::Answer::Discard, _)) => close = true,
                _ => {}
            }
            widgets::window_body(ui, |ui| {
                if state.model.standards.is_none() {
                    ui.label(RichText::new("This model has no project standards yet: the rows show what its design preferences and combination wizard use.").small().weak());
                }
                standards_form(ui, draft, None, "project_standards");
                ui.separator();
                ui.label(RichText::new("Also apply to the model").strong());
                ui.checkbox(&mut self.design, "Steel and concrete design codes, editions and NDPs (Design › preferences)");
                ui.checkbox(&mut self.combinations, "Combination standard (regenerates the wizard's combinations)");
                ui.checkbox(&mut self.mass, "Seismic mass (Analyze › Analysis options › mass source)");
                ui.label(RichText::new("Materials, sections and display units are not changed: add grades in Define › Materials, units in Options › Units and decimals.").small().weak());
            });
            match widgets::edit_footer(ui, dirty, None) {
                Some(widgets::Footer::Ok) => (apply, close) = (true, true),
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => close = true,
                None => {}
            }
        });
        if apply {
            let mut standards = draft.clone();
            standards.units = template_of(&units);
            apply_to_state(state, &standards, self.design, self.combinations, self.mass);
            self.original = Some(draft.clone());
        }
        // The title-bar close asks first when there are unapplied edits.
        if !open && !close && !apply && self.unsaved.request(widgets::Pending::Close, dirty).is_some() {
            close = true;
        }
        if close {
            self.open = false;
            self.draft = None;
            self.unsaved.clear();
        }
    }
}

/// The unit template closest to display units.
pub(crate) fn template_of(units: &UnitSystem) -> keystone_core::UnitTemplate {
    if units.is_metric() { keystone_core::UnitTemplate::Metric } else { keystone_core::UnitTemplate::UsCustomary }
}

/// The standards a model without saved standards effectively uses (its
/// design settings and combination wizard), for the first opening of
/// Define › Project standards….
fn standards_of_model(state: &State) -> ProjectStandards {
    let d = &state.design.settings;
    let en = d.steel.code == keystone_design::DesignCode::En1993_1_1;
    let mut s = ProjectStandards::for_region(if en { Region::Eurocode } else { Region::Us });
    s.steel_design = Some(d.steel_standard().edition.to_string());
    s.concrete_design = Some(d.concrete_standard().edition.to_string());
    if let Some(c) = &state.model.combination_settings {
        s.combination = Some(c.code);
    }
    s
}

/// Saves the standards with the model (one undoable edit, with the mass
/// source and combinations when chosen) and sets the design settings.
pub(crate) fn apply_to_state(state: &mut State, standards: &ProjectStandards, design: bool, combinations: bool, mass: bool) {
    let s = standards.clone();
    state.edit("Project standards", |m| {
        m.standards = Some(s.clone());
        if mass {
            s.apply_seismic_mass(m);
        }
        if combinations {
            if let Some(code) = s.combination {
                let mut settings = m.combination_settings.clone().unwrap_or_else(|| keystone_loads::combinations::standard_template_settings(m, code));
                if settings.code != code {
                    settings = keystone_loads::combinations::standard_template_settings(m, code);
                }
                let entries = keystone_loads::combinations::case_actions(m, &settings);
                keystone_loads::combinations::apply(m, settings, entries, true);
            }
        }
    });
    let mut notes = Vec::new();
    if design {
        let mut settings = state.design.settings.clone();
        notes = settings.apply_standards(standards);
        if settings != state.design.settings {
            state.design.settings = settings;
            state.dirty = true;
        }
    }
    state.status = if notes.is_empty() { format!("Project standards: {}", standards.summary()) } else { notes.join("; ") };
}
