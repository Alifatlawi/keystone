//! Design › Design overview…: "is the structure OK?" in one look. Members
//! counted by status (fail, near the limit, pass, not supported, not
//! designed: frames no design covers count too, so "not designed" can never
//! pass for "fine"), the ratio bands with their counts, and the members with
//! the highest ratios; a click on a status or a member selects it in the
//! model windows. The status view (Design › Colour members by status)
//! colours the members the same way.

use super::{DesignKind, MemberRow, valid_run};
use crate::colours::{DesignStatus, ratio_bands, ratio_rgb, status_rgb};
use crate::state::State;
use eframe::egui::{self, Context, RichText, Sense, Ui, vec2};
use keystone_core::FrameId;
use std::collections::BTreeSet;

/// How many members the highest-ratio list shows.
pub const TOP: usize = 20;

/// The numbers of the overview.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    /// Members per status, in [`DesignStatus::ALL`] order.
    pub counts: [usize; 5],
    /// Frames of the model that no shown design covers (part of the
    /// "not designed" count).
    pub uncovered: Vec<FrameId>,
    /// Checked members per ratio band of the legend (highest first), and above 1.0.
    pub bands: Vec<(String, usize)>,
    /// The members with the highest ratios, highest first (frame, ratio, status, run index).
    pub top: Vec<(FrameId, f64, DesignStatus, usize)>,
}

/// The overview of the valid design runs of `kinds`.
pub fn overview(state: &State, kinds: &[DesignKind]) -> Overview {
    let scheme = state.colours.ratio;
    let runs: Vec<_> = kinds.iter().filter_map(|k| valid_run(state, *k)).collect();
    let rows: Vec<(usize, &MemberRow)> = runs.iter().enumerate().flat_map(|(i, r)| r.rows.iter().map(move |row| (i, row))).collect();
    let mut counts = [0usize; 5];
    for (_, row) in &rows {
        counts[index(super::display::row_status(row))] += 1;
    }
    let covered: BTreeSet<FrameId> = rows.iter().map(|(_, r)| r.frame).collect();
    let uncovered: Vec<FrameId> = state.model.frames.ids().filter(|f| !covered.contains(f)).collect();
    counts[index(DesignStatus::NotDesigned)] += uncovered.len();
    let ratios: Vec<f64> = rows.iter().filter(|(_, r)| r.is_checked()).filter_map(|(_, r)| r.color_ratio).collect();
    let mut bands = vec![("> 1.00".to_string(), ratios.iter().filter(|r| !r.is_finite() || **r > 1.0).count())];
    for &(lo, hi, label) in ratio_bands(scheme) {
        let hi = if hi >= 1.0 { 1.0 } else { hi };
        bands.push((label.to_string(), ratios.iter().filter(|r| **r >= lo && **r <= hi).count()));
    }
    let mut top: Vec<(FrameId, f64, DesignStatus, usize)> =
        rows.iter().filter(|(_, r)| r.is_checked()).filter_map(|(i, r)| Some((r.frame, r.color_ratio?, super::display::row_status(r), *i))).collect();
    top.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(TOP);
    Overview { counts, uncovered, bands, top }
}

fn index(s: DesignStatus) -> usize {
    DesignStatus::ALL.iter().position(|x| *x == s).unwrap_or(4)
}

/// The frames of `status` in the valid runs of `kinds` (with the uncovered frames for "not designed").
pub fn frames_with(state: &State, kinds: &[DesignKind], status: DesignStatus) -> Vec<FrameId> {
    let mut out: Vec<FrameId> = kinds.iter().filter_map(|k| valid_run(state, *k)).flat_map(|r| r.rows.iter()).filter(|r| super::display::row_status(r) == status).map(|r| r.frame).collect();
    if status == DesignStatus::NotDesigned {
        out.extend(overview(state, kinds).uncovered);
    }
    out.sort();
    out.dedup();
    out
}

fn swatch(ui: &mut Ui, c: [u8; 3]) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 10.0), Sense::hover());
    ui.painter().rect_filled(r, 2.0, super::display::rgb(c));
}

/// The window, while `state.design_ui.overview` is set.
pub(crate) fn show(ctx: &Context, state: &mut State) {
    if !state.design_ui.overview {
        return;
    }
    let mut open = true;
    let mut select: Option<Vec<FrameId>> = None;
    let mut sheet: Option<FrameId> = None;
    crate::util::dialog(ctx, "Design overview").open(&mut open).default_width(460.0).show(ctx, |ui| {
        let kinds: Vec<DesignKind> = DesignKind::ALL.into_iter().filter(|k| valid_run(state, *k).is_some()).collect();
        if kinds.is_empty() {
            crate::theme::hint(ui, "No design results: run the steel or concrete design (Design menu). The overview then counts the members by status.");
            return;
        }
        for k in &kinds {
            if let Some(run) = valid_run(state, *k) {
                ui.label(RichText::new(format!("{}: {}", k.title(), run.code)).strong());
            }
        }
        let o = overview(state, &kinds);
        let scheme = state.colours.ratio;
        crate::theme::section_heading(ui, "Members by status");
        egui::Grid::new("design_overview_status").num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
            for (k, s) in DesignStatus::ALL.into_iter().enumerate() {
                swatch(ui, status_rgb(scheme, s));
                ui.label(s.label());
                ui.horizontal(|ui| {
                    ui.add_sized([36.0, 18.0], egui::Label::new(RichText::new(o.counts[k].to_string()).monospace().strong()));
                    if o.counts[k] > 0 && ui.small_button("Select").on_hover_text(format!("Select the members: {}", s.short().to_lowercase())).clicked() {
                        select = Some(frames_with(state, &kinds, s));
                    }
                });
                ui.end_row();
            }
        });
        let fails = o.counts[0];
        let verdict = if fails == 0 { RichText::new("Every designed member passes.").color(crate::theme::colors(ui).ok) } else { RichText::new(format!("{fails} member(s) fail.")).color(crate::theme::colors(ui).error) };
        ui.label(verdict.strong());
        if o.counts[index(DesignStatus::NotDesigned)] > 0 {
            crate::theme::hint(ui, "Not designed: frames no design covers (other material, no design combinations) or without results. They are not checked.");
        }
        let mut by_status = state.design_ui.display.by_status;
        if ui.checkbox(&mut by_status, "Colour the members by status").on_hover_text("Off: by ratio band").changed() {
            state.design_ui.display.by_status = by_status;
            super::set_display(state, true);
        }

        crate::theme::section_heading(ui, "Ratio bands");
        let most = o.bands.iter().map(|b| b.1).max().unwrap_or(0).max(1);
        egui::Grid::new("design_overview_bands").num_columns(3).spacing([10.0, 3.0]).show(ui, |ui| {
            for (k, (label, n)) in o.bands.iter().enumerate() {
                let colour = if k == 0 { ratio_rgb(scheme, f64::INFINITY) } else { ratio_rgb(scheme, ratio_bands(scheme)[k - 1].1) };
                ui.label(RichText::new(label).monospace());
                let (r, _) = ui.allocate_exact_size(vec2(180.0, 10.0), Sense::hover());
                let w = r.width() * *n as f32 / most as f32;
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(w.max(if *n > 0 { 2.0 } else { 0.0 }), r.height())), 1.0, super::display::rgb(colour));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(n.to_string()));
                ui.end_row();
            }
        });

        crate::theme::section_heading(ui, &format!("Highest ratios (top {})", o.top.len()));
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            egui::Grid::new("design_overview_top").num_columns(5).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["Member", "Section", "Ratio", "Status", ""] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for &(f, r, s, _) in &o.top {
                    let name = state.model.frames.name_of(f).to_string();
                    if ui.link(&name).on_hover_text("Select this member and frame it in the view").clicked() {
                        select = Some(vec![f]);
                    }
                    ui.label(state.model.sections.name_of(state.model.frames[f].section));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(format!("{r:.3}")));
                    ui.horizontal(|ui| {
                        swatch(ui, status_rgb(scheme, s));
                        ui.label(s.short());
                    });
                    if ui.small_button("Check sheet…").clicked() {
                        sheet = Some(f);
                    }
                    ui.end_row();
                }
            });
        });
    });
    if let Some(frames) = select {
        let objects: Vec<_> = frames.iter().map(|&f| keystone_core::check::ObjectRef::Frame(f)).collect();
        crate::dialogs::model_check::select(state, &objects);
        state.status = format!("Design overview: {} member(s) selected", frames.len());
    }
    if let Some(f) = sheet {
        super::sheet::open(state, f);
    }
    state.design_ui.overview = open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_counts_every_frame() {
        let mut s = State::new(keystone_core::templates::portal_frame_2d(2, 6.0, 2, 3.0));
        s.session.analyze().unwrap();
        s.session.run_design(DesignKind::Steel).expect("a steel run");
        let o = overview(&s, &[DesignKind::Steel]);
        assert_eq!(o.counts.iter().sum::<usize>(), s.model.frames.len(), "{o:?}");
        let checked: usize = o.counts[..3].iter().sum();
        assert_eq!(o.bands.iter().map(|b| b.1).sum::<usize>(), checked);
        assert!(o.top.windows(2).all(|w| w[0].1 >= w[1].1));
        assert!(o.top.len() <= TOP);
        for (k, st) in DesignStatus::ALL.into_iter().enumerate() {
            assert_eq!(frames_with(&s, &[DesignKind::Steel], st).len(), o.counts[k], "{st:?}");
        }
    }
}
