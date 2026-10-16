//! The Results tab: what result is shown, for which case, combination or mode.

use super::*;

pub(crate) fn results_tab(ui: &mut Ui, app: &mut KeystoneApp) {
    let Some(res) = app.state.results.clone() else {
        heading(ui, "Results");
        if app.state.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Analysing…");
            });
        } else {
            ui.label(RichText::new("No results yet. Run the analysis to show deformed shapes, forces, reactions and modes here.").weak());
            if ui.button("Run the analysis").clicked() {
                let ctx = ui.ctx().clone();
                app.state.run_analysis(&ctx);
            }
        }
        return;
    };
    let s = &mut app.state;
    let model = &s.session.model;
    let sources = keystone_io::tables::results::static_sources(model, &res);
    let modal: Vec<(CaseId, String)> = model.cases.iter().filter(|(id, _)| res.modal(*id).is_some()).map(|(id, c)| (id, c.name.clone())).collect();
    let src = match s.result_view {
        ResultView::Deformed(x) | ResultView::Forces(x, _) | ResultView::Reactions(x) | ResultView::AreaForces(x, _) => Some(x),
        _ => sources.first().map(|x| x.0),
    };
    let mut view = s.result_view;
    let design_on = crate::design::display_active(s);
    let has_design = crate::design::valid_runs(s).next().is_some();
    let mut design_pick = None;

    heading(ui, "Show");
    let radio = |ui: &mut Ui, on: bool, enabled: bool, text: &str| ui.add_enabled(enabled, egui::RadioButton::new(on, text)).clicked();
    if radio(ui, view == ResultView::None && !design_on, true, "Undeformed model") {
        view = ResultView::None;
        design_pick = Some(false);
    }
    if let Some(src) = src {
        if radio(ui, matches!(view, ResultView::Deformed(_)), true, "Deformed shape") {
            view = ResultView::Deformed(src);
        }
        if radio(ui, matches!(view, ResultView::Forces(..)), !model.frames.is_empty(), "Frame forces") {
            view = ResultView::Forces(src, 5);
        }
        if radio(ui, matches!(view, ResultView::AreaForces(..)), !model.areas.is_empty(), "Shell forces") {
            view = ResultView::AreaForces(src, 3);
        }
        if radio(ui, matches!(view, ResultView::Reactions(_)), true, "Support reactions") {
            view = ResultView::Reactions(src);
        }
    }
    if let Some((case, _)) = modal.first() {
        if radio(ui, matches!(view, ResultView::Mode(..)), true, "Mode shapes") {
            view = ResultView::Mode(*case, 0);
        }
    }
    if has_design && radio(ui, design_on && view == ResultView::None, true, "Design ratios") {
        view = ResultView::None;
        design_pick = Some(true);
    }

    match &mut view {
        ResultView::Forces(_, comp) => {
            heading(ui, "Component");
            ui.horizontal_wrapped(|ui| {
                for (k, n) in FORCE_LABELS.iter().enumerate() {
                    ui.selectable_value(comp, k, *n);
                }
            });
            ui.checkbox(&mut s.display.fill_diagrams, "Fill diagrams");
            ui.checkbox(&mut s.display.show_values, "Show values");
        }
        ResultView::AreaForces(_, comp) => {
            heading(ui, "Component");
            ui.horizontal_wrapped(|ui| {
                for (k, n) in RESULTANT_LABELS.iter().enumerate() {
                    ui.selectable_value(comp, k, *n);
                }
            });
            ui.label(RichText::new("Per unit length in area local axes (F membrane, M bending, V shear).").weak().size(11.0));
        }
        _ => {}
    }

    match &mut view {
        ResultView::Mode(case, k) => {
            heading(ui, "Modal case");
            for (id, name) in &modal {
                let n = res.modal(*id).map_or(0, |m| m.modes.len());
                if list_row(ui, *case == *id, name, &plural(n as u32, "mode"), 0.0).clicked() && *case != *id {
                    *case = *id;
                    *k = 0;
                }
            }
            if let Some(m) = res.modal(*case).filter(|m| !m.modes.is_empty()) {
                let n = m.modes.len();
                let mut one_based = (*k + 1).min(n);
                ui.horizontal(|ui| {
                    ui.label("Mode");
                    if named(ui.small_button("<"), "Previous mode", false).on_hover_text("Previous mode").clicked() && one_based > 1 {
                        one_based -= 1;
                    }
                    ui.add(egui::DragValue::new(&mut one_based).range(1..=n));
                    if named(ui.small_button(">"), "Next mode", false).on_hover_text("Next mode").clicked() && one_based < n {
                        one_based += 1;
                    }
                    ui.label(format!("of {n}"));
                });
                *k = one_based - 1;
                let mode = &m.modes[*k];
                ui.label(format!("T = {} s   f = {} Hz", fmt_num(mode.period), fmt_num(mode.frequency)));
                ui.label(RichText::new(format!("Mass ratio UX {:.3}  UY {:.3}  UZ {:.3}", mode.mass_ratio[0], mode.mass_ratio[1], mode.mass_ratio[2])).weak());
            }
            ui.checkbox(&mut s.display.animate, "Animate");
        }
        ResultView::None => {}
        ResultView::Deformed(cur) | ResultView::Forces(cur, _) | ResultView::Reactions(cur) | ResultView::AreaForces(cur, _) => {
            heading(ui, "Case or combination");
            let kind_of = |x: ResultSource| match x {
                ResultSource::Combo(_) => 3,
                ResultSource::Case(id) => match model.cases.get(id).map(|c| &c.kind) {
                    Some(LoadCaseKind::ResponseSpectrum { .. }) => 1,
                    Some(LoadCaseKind::LinearTimeHistory { .. }) => 2,
                    _ => 0,
                },
            };
            let groups = ["Static cases", "Response spectrum cases", "Time history cases", "Combinations"];
            for (g, title) in groups.iter().enumerate() {
                let members: Vec<&(ResultSource, String)> = sources.iter().filter(|x| kind_of(x.0) == g).collect();
                if members.is_empty() {
                    continue;
                }
                ui.label(RichText::new(*title).weak().size(11.0));
                for (x, name) in members {
                    let detail = if g == 1 || g == 2 { "envelope" } else { "" };
                    if list_row(ui, *cur == *x, name, detail, 8.0).clicked() {
                        *cur = *x;
                    }
                }
            }
            if sources.iter().any(|x| kind_of(x.0) == 2) && ui.button("Time history plot…").clicked() {
                app.dialogs.time_history_plot.open = true;
            }
        }
    }

    if !matches!(view, ResultView::None | ResultView::AreaForces(..)) {
        heading(ui, "Scale");
        ui.add(egui::Slider::new(&mut s.display.scale, 0.05..=20.0).logarithmic(true));
    }
    s.result_view = view;
    if let Some(on) = design_pick {
        crate::design::set_display(s, on);
    }
    if crate::design::display_active(s) && crate::design::navigator_section(ui, s) {
        app.table_editor.open = true;
        app.table_editor.set_table(crate::tables::schema::TableId::Result(crate::tables::schema::ResultTable::Design));
    }
}
