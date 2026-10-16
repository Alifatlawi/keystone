//! Properties of the selected floor load areas: distribution (editable),
//! area, corners, loads and what carries them.

use crate::state::State;
use eframe::egui::{self, RichText, Ui};
use keystone_core::*;
use keystone_io::tables::results::fmt_num;
use std::collections::BTreeSet;

/// The distribution choices of the properties panel.
fn choices(current: Distribution) -> Vec<(String, Distribution)> {
    let mut v = vec![
        ("Two-way".to_string(), Distribution::TwoWay),
        ("One-way along X".to_string(), Distribution::OneWay { angle: 0.0 }),
        ("One-way along Y".to_string(), Distribution::OneWay { angle: 90.0 }),
        ("Tributary".to_string(), Distribution::Tributary),
    ];
    if !v.iter().any(|c| c.1 == current) {
        v.push((current.label(), current));
    }
    v
}

pub(crate) fn group(ui: &mut Ui, state: &mut State, ids: &BTreeSet<LoadAreaId>) {
    let model = &state.session.model;
    let areas: Vec<(LoadAreaId, &LoadArea)> = ids.iter().filter_map(|&id| model.load_areas.get(id).map(|a| (id, a))).collect();
    if areas.is_empty() {
        return;
    }
    let units = model.display_units;
    let title = match areas.as_slice() {
        [(_, a)] => format!("Floor load area {}", a.name),
        _ => format!("Floor load area ({} selected)", areas.len()),
    };
    let mut new_distribution = None;
    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("props_load_area").default_open(true).show(ui, |ui| {
        let first = areas[0].1.distribution;
        let same = areas.iter().all(|a| a.1.distribution == first);
        let dists: Vec<keystone_loads::area_to_frame::AreaDistribution> =
            areas.iter().filter_map(|(_, a)| keystone_loads::area_to_frame::distribute(model, a).ok()).collect();
        egui::Grid::new("props_load_area_grid").num_columns(2).show(ui, |ui| {
            ui.label("Distribution");
            let text = if same { first.label() } else { "varies".to_string() };
            egui::ComboBox::from_id_salt("props_la_dist").selected_text(text).show_ui(ui, |ui| {
                for (label, d) in choices(first) {
                    if ui.selectable_label(same && d == first, label).clicked() {
                        new_distribution = Some(d);
                    }
                }
            });
            ui.end_row();
            let area: f64 = dists.iter().map(|d| d.layout.area).sum();
            ui.label(if areas.len() > 1 { "Total area" } else { "Area" });
            ui.label(format!("{} {}", fmt_num(units.to_display(Quantity::Area, area)), Quantity::Area.label(&units)));
            ui.end_row();
            if let [(_, a)] = areas.as_slice() {
                ui.label("Corners");
                ui.label(a.joints.iter().map(|&j| model.joints.name_of(j)).collect::<Vec<_>>().join(", "));
                ui.end_row();
                ui.label("Loads");
                if a.loads.is_empty() {
                    ui.label(RichText::new("none").weak());
                } else {
                    ui.vertical(|ui| {
                        for l in &a.loads {
                            let v = format!("{} {}", fmt_num(units.to_display(Quantity::Pressure, l.value)), Quantity::Pressure.label(&units));
                            let proj = if l.projected { ", projected" } else { "" };
                            ui.label(format!("{}: {v} {}{proj}", model.patterns.name_of(l.pattern), l.direction.label()));
                        }
                    });
                }
                ui.end_row();
            }
            let frames: BTreeSet<FrameId> = dists.iter().flat_map(|d| d.frames.keys().copied()).collect();
            let joints: usize = dists.iter().map(|d| d.joints.len()).sum();
            ui.label("Carried by");
            let mut text = format!("{} frame(s)", frames.len());
            if joints > 0 {
                text.push_str(&format!(", {joints} joint(s) (sides without a frame)"));
            }
            ui.label(text);
            ui.end_row();
            let warnings: usize = dists.iter().map(|d| d.warnings.len()).sum::<usize>() + (areas.len() - dists.len());
            if warnings > 0 {
                ui.label("Warnings");
                ui.label(RichText::new(format!("{warnings} (see Define › Floor load areas…)")).color(ui.visuals().warn_fg_color));
                ui.end_row();
            }
        });
        ui.label(RichText::new("Loads and span direction: Define › Floor load areas…").small().weak());
    });
    if let Some(d) = new_distribution {
        let up = state.session.change_load_areas(ids, "Changed floor load area distribution", |a| a.distribution = d);
        if let Some(c) = up.changed {
            state.after_change(c);
        }
    }
}
