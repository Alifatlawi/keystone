//! Windows of the view tools: "Save view", the saved-views manager and the
//! clipping window. They all act on the active model window (whose fields are
//! checked out into the state).

use crate::state::State;
use crate::views::{ClipPlane, SectionBox};
use eframe::egui::{self, Context, RichText, Ui};
use keystone_core::{Quantity, UnitSystem};

const AXES: [&str; 3] = ["X", "Y", "Z"];

#[derive(Default)]
pub struct ViewTools {
    /// "Save view" window and the name typed into it.
    pub save_open: bool,
    pub save_name: String,
    /// Saved views manager.
    pub manager_open: bool,
    /// Clipping window.
    pub clipping_open: bool,
    /// View › Set view angles….
    pub angles: crate::views::angles::ViewAnglesWindow,
}

impl ViewTools {
    /// Opens the "Save view" window with a free default name.
    pub fn open_save(&mut self, state: &State) {
        self.save_open = true;
        self.save_name = state.next_view_name();
    }

    /// Shows the open windows; `window` names the active model window ("window 1: 3D View").
    pub fn show(&mut self, ctx: &Context, state: &mut State, window: &str) {
        self.save_window(ctx, state, window);
        self.manager_window(ctx, state, window);
        self.clipping_window(ctx, state, window);
        self.angles.show(ctx, state, window);
    }

    fn save_window(&mut self, ctx: &Context, state: &mut State, window: &str) {
        if !self.save_open {
            return;
        }
        let mut open = true;
        let mut done = false;
        crate::util::dialog(ctx, "Save view").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(format!("Saves the view of {window}: view plane, camera, display mode and options, partial view, clipping and results shown."));
            ui.horizontal(|ui| {
                ui.label("Name");
                let r = ui.add(egui::TextEdit::singleline(&mut self.save_name).desired_width(200.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("OK").clicked() || enter {
                    done = true;
                }
            });
            if state.saved_views.iter().any(|v| v.name == self.save_name.trim()) {
                ui.label(RichText::new("A view with this name exists and will be replaced.").small().weak());
            }
        });
        if done {
            state.save_view(&self.save_name);
            open = false;
        }
        self.save_open = open;
    }

    fn manager_window(&mut self, ctx: &Context, state: &mut State, window: &str) {
        if !self.manager_open {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Saved views").open(&mut open).collapsible(false).resizable(false).default_width(360.0).show(ctx, |ui| {
            if state.saved_views.is_empty() {
                ui.label(RichText::new("No saved views yet.").weak());
            }
            let mut restore = None;
            let mut delete = None;
            egui::Grid::new("saved_views_grid").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                for (k, v) in state.saved_views.iter_mut().enumerate() {
                    let r = ui.add_sized([170.0, 20.0], egui::TextEdit::singleline(&mut v.name)).on_hover_text("Type to rename");
                    if r.lost_focus() && v.name.trim().is_empty() {
                        v.name = format!("View {}", k + 1);
                    }
                    if ui.button("Restore").on_hover_text(format!("Show this view in {window}")).clicked() {
                        restore = Some(k);
                    }
                    if ui.button("Delete").on_hover_text("Delete this saved view").clicked() {
                        delete = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = restore {
                state.restore_view(k);
            }
            if let Some(k) = delete {
                let v = state.saved_views.remove(k);
                state.status = format!("Deleted view \"{}\"", v.name);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Save current view").clicked() {
                    let name = state.next_view_name();
                    state.save_view(&name);
                }
                ui.label(RichText::new(format!("Views restore into {window}.")).small().weak());
            });
        });
        self.manager_open = open;
    }

    fn clipping_window(&mut self, ctx: &Context, state: &mut State, window: &str) {
        if !self.clipping_open {
            return;
        }
        let mut open = true;
        let units = state.units();
        let (lo, hi) = clip_range(state);
        crate::util::dialog(ctx, "Clipping").open(&mut open).collapsible(false).resizable(false).default_width(380.0).show(ctx, |ui| {
            ui.spacing_mut().slider_width = 190.0;
            ui.label(RichText::new(format!("Clip planes and section box of {window}.")).weak());
            for (k, p) in state.clip.planes.iter_mut().enumerate() {
                ui.separator();
                plane_row(ui, k, p, lo, hi, units);
            }
            ui.separator();
            let b = &mut state.clip.section_box;
            if ui.checkbox(&mut b.enabled, "Section box").changed() && b.enabled && b.min == b.max {
                *b = SectionBox { enabled: true, min: lo, max: hi };
            }
            ui.add_enabled_ui(b.enabled, |ui| {
                for k in 0..3 {
                    let (mut min, mut max) = (b.min[k], b.max[k]);
                    ui.horizontal(|ui| {
                        length_slider(ui, &format!("{} min", AXES[k]), &mut min, (lo[k], hi[k]), units);
                    });
                    ui.horizontal(|ui| {
                        length_slider(ui, &format!("{} max", AXES[k]), &mut max, (lo[k], hi[k]), units);
                    });
                    b.min[k] = min.min(max);
                    b.max[k] = max.max(min);
                }
            });
            let pts = state.selection_points();
            ui.horizontal(|ui| {
                let (mlo, mhi) = state.model.bounds();
                let pad = (0.02 * keystone_core::distance(mlo, mhi)).max(0.3);
                let r = ui.add_enabled(!pts.is_empty(), egui::Button::new("Section box from selection"));
                if r.on_hover_text("A box around the selected objects").on_disabled_hover_text("Select objects first").clicked() {
                    if let Some(b) = SectionBox::around(pts.iter().copied(), pad) {
                        state.clip.section_box = b;
                    }
                }
                if ui.button("Clear clipping").clicked() {
                    state.clip = Default::default();
                }
            });
            ui.label(RichText::new("Objects wholly outside the clip region cannot be picked or box-selected.").small().weak());
        });
        self.clipping_open = open;
    }
}

/// Slider range of the clipping values: the model extents with a margin.
fn clip_range(state: &State) -> ([f64; 3], [f64; 3]) {
    let (lo, hi) = state.model.bounds();
    if !lo.iter().chain(&hi).all(|v| v.is_finite()) {
        return ([-10.0; 3], [10.0; 3]);
    }
    let pad = (0.05 * keystone_core::distance(lo, hi)).max(0.5);
    (lo.map(|v| v - pad), hi.map(|v| v + pad))
}

fn plane_row(ui: &mut Ui, k: usize, p: &mut ClipPlane, lo: [f64; 3], hi: [f64; 3], units: UnitSystem) {
    ui.horizontal(|ui| {
        if ui.checkbox(&mut p.enabled, format!("Plane {}", k + 1)).changed() && p.enabled && !(lo[p.axis]..=hi[p.axis]).contains(&p.value) {
            p.value = (lo[p.axis] + hi[p.axis]) / 2.0;
        }
        ui.add_enabled_ui(p.enabled, |ui| {
            for (a, name) in AXES.iter().enumerate() {
                if ui.selectable_label(p.axis == a, *name).on_hover_text(format!("Plane normal to {name}")).clicked() && p.axis != a {
                    p.axis = a;
                    p.value = (lo[a] + hi[a]) / 2.0;
                }
            }
            ui.separator();
            ui.selectable_value(&mut p.keep_above, false, "Keep below").on_hover_text("Hide what lies beyond the plane");
            ui.selectable_value(&mut p.keep_above, true, "Keep above").on_hover_text("Hide what lies before the plane");
        });
    });
    ui.add_enabled_ui(p.enabled, |ui| {
        let axis = p.axis.min(2);
        length_slider(ui, &format!("{} plane {}", AXES[axis], k + 1), &mut p.value, (lo[axis], hi[axis]), units);
    });
}

/// A slider for a length in display units; returns true when it changed.
fn length_slider(ui: &mut Ui, label: &str, si: &mut f64, (lo, hi): (f64, f64), units: UnitSystem) -> bool {
    let to = |v: f64| units.to_display(Quantity::Length, v);
    let mut d = to(*si);
    let slider = egui::Slider::new(&mut d, to(lo)..=to(hi)).text(label).suffix(format!(" {}", units.length.label()));
    let r = ui.add(slider.custom_formatter(|v, _| short_number(v)));
    if r.changed() {
        *si = units.from_display(Quantity::Length, d);
    }
    r.changed()
}

/// A number with at most three decimals and no trailing zeros ("6.342", "-0.3", "12").
fn short_number(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::short_number;

    #[test]
    fn short_numbers() {
        assert_eq!(short_number(6.342345), "6.342");
        assert_eq!(short_number(-0.3), "-0.3");
        assert_eq!(short_number(12.0), "12");
        assert_eq!(short_number(-0.0001), "0");
    }
}
