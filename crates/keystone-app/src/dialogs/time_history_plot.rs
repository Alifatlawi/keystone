//! Time history result plot window.

use super::*;

#[derive(Default)]
pub struct TimeHistoryPlot {
    pub open: bool,
    case: Option<CaseId>,
    joint: Option<JointId>,
    base_reaction: bool,
}

impl TimeHistoryPlot {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Time history plot").open(&mut open).default_width(600.0).show(ctx, |ui| {
            let Some(res) = state.results.clone() else {
                ui.label("Run the analysis to see time history results.");
                return;
            };
            let model = &state.model;
            let cases: Vec<CaseId> = model.cases.ids().filter(|&id| res.time_history(id).is_some()).collect();
            if self.case.is_none_or(|c| !cases.contains(&c)) {
                self.case = cases.first().copied();
            }
            let Some(case) = self.case else {
                ui.label("No time history case has results.");
                return;
            };
            let th = res.time_history(case).unwrap();
            if self.joint.is_none_or(|j| !th.joint_histories.contains_key(&j)) {
                self.joint = state
                    .selection
                    .joints
                    .iter()
                    .copied()
                    .find(|j| th.joint_histories.contains_key(j))
                    .or_else(|| keystone_io::tables::results::default_history_joints(model, &res, case).first().copied());
            }
            ui.horizontal(|ui| {
                ui.label("Case");
                egui::ComboBox::from_id_salt("thp_case").selected_text(model.cases.name_of(case).to_string()).show_ui(ui, |ui| {
                    for &c in &cases {
                        ui.selectable_value(&mut self.case, Some(c), model.cases.name_of(c));
                    }
                });
                ui.radio_value(&mut self.base_reaction, false, "Joint displacement");
                ui.radio_value(&mut self.base_reaction, true, "Base reaction");
            });
            let units = state.units();
            let (labels, quantity, values): ([&str; 3], Quantity, Vec<[f64; 6]>) = if self.base_reaction {
                (["FX", "FY", "FZ"], Quantity::Force, th.base_reaction_history.clone())
            } else {
                ui.horizontal(|ui| {
                    ui.label("Joint");
                    let mut j = self.joint;
                    let current = j.map(|j| model.joints.name_of(j).to_string()).unwrap_or_else(|| "-".into());
                    egui::ComboBox::from_id_salt("thp_joint").selected_text(current).show_ui(ui, |ui| {
                        for &id in th.joint_histories.keys() {
                            ui.selectable_value(&mut j, Some(id), model.joints.name_of(id));
                        }
                    });
                    self.joint = j;
                });
                let h = self.joint.and_then(|j| th.joint_histories.get(&j)).cloned().unwrap_or_default();
                (["UX", "UY", "UZ"], Quantity::Length, h)
            };
            let colors = [egui::Color32::from_rgb(230, 90, 80), egui::Color32::from_rgb(90, 190, 100), egui::Color32::from_rgb(90, 160, 255)];
            let mut series = Vec::new();
            let mut peaks = Vec::new();
            let largest = values.iter().flat_map(|v| v[..3].iter()).fold(0.0f64, |m, v| m.max(v.abs()));
            for d in 0..3 {
                let pts: Vec<(f64, f64)> = th.times.iter().zip(&values).map(|(&t, v)| (t, units.to_display(quantity, v[d]))).collect();
                let (tp, vp) = pts.iter().fold((0.0, 0.0f64), |b, &(t, v)| if v.abs() > b.1.abs() { (t, v) } else { b });
                // Components at round-off level relative to the others are not shown.
                let raw_peak = values.iter().fold(0.0f64, |m, v| m.max(v[d].abs()));
                if raw_peak > 1e-6 * largest && raw_peak > 0.0 {
                    peaks.push((labels[d], vp, tp));
                    series.push((labels[d], colors[d], decimate(pts, th.times.last().copied().unwrap_or(1.0), 560)));
                }
            }
            let t_max = th.times.last().copied().unwrap_or(1.0).max(1e-9);
            let unit = units.label(quantity);
            time_plot(ui, egui::vec2(560.0, 240.0), t_max, &series, &unit);
            if peaks.is_empty() {
                ui.label(RichText::new("No response in X, Y or Z.").weak());
            }
            for (label, vp, tp) in peaks {
                ui.label(format!("{label} peak {} {unit} at t = {} s", fmt_num(vp), fmt_num(tp)));
            }
        });
        self.open = open;
    }
}
