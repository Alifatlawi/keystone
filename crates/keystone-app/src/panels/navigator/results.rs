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
    let mut open_table = None;

    // RFEM-style results tree: pick the result type here, the case below.
    heading(ui, "Results");
    let current = current_target(&view, design_on, s.display.deform_component);
    for row in results_tree(model, &res, has_design) {
        let indent = 10.0 * row.depth as f32;
        let Some(target) = row.target else {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.label(RichText::new(&row.text).strong().size(12.0));
            });
            continue;
        };
        let enabled = src.is_some() || !target.needs_source();
        let selected = current.as_ref() == Some(&target);
        let resp = ui.add_enabled_ui(enabled, |ui| list_row(ui, selected, &row.text, &row.detail, indent)).inner;
        if !resp.clicked() {
            continue;
        }
        match target {
            ResultTarget::Undeformed => {
                view = ResultView::None;
                design_pick = Some(false);
            }
            ResultTarget::Deform(c) => {
                if let Some(src) = src {
                    view = ResultView::Deformed(src);
                    s.display.deform_component = c;
                    design_pick = Some(false);
                }
            }
            ResultTarget::Force(k) => {
                if let Some(src) = src {
                    view = ResultView::Forces(src, k);
                    design_pick = Some(false);
                }
            }
            ResultTarget::Reactions => {
                if let Some(src) = src {
                    view = ResultView::Reactions(src);
                    design_pick = Some(false);
                }
            }
            ResultTarget::Shell(k) => {
                if let Some(src) = src {
                    view = ResultView::AreaForces(src, k);
                    design_pick = Some(false);
                }
            }
            ResultTarget::Mode(case) => {
                if !matches!(view, ResultView::Mode(c, _) if c == case) {
                    view = ResultView::Mode(case, 0);
                }
                design_pick = Some(false);
            }
            ResultTarget::Design => {
                view = ResultView::None;
                design_pick = Some(true);
            }
            ResultTarget::StoreyPlot => app.dialogs.storey_plot.open = true,
            ResultTarget::Table(t) => open_table = Some(t),
        }
    }

    // What is written on the result.
    if matches!(view, ResultView::Deformed(_) | ResultView::Forces(..) | ResultView::Reactions(_) | ResultView::AreaForces(..)) {
        heading(ui, "Values");
        ui.checkbox(&mut s.display.show_values, "Show values").on_hover_text("Write result values on the model (with their units)");
        ui.add_enabled_ui(s.display.show_values, |ui| {
            egui::ComboBox::from_id_salt("value_labels").selected_text(s.display.value_labels.label()).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for v in ValueLabels::ALL {
                    ui.selectable_value(&mut s.display.value_labels, v, v.label());
                }
            });
        });
        ui.label(RichText::new("Overlapping values are left out; zoom in to see more. The panel at the top right lists the largest and smallest value: click one to select its object.").weak().size(11.0));
        match view {
            ResultView::Forces(..) => {
                ui.checkbox(&mut s.display.fill_diagrams, "Fill diagrams");
            }
            ResultView::AreaForces(..) => {
                ui.checkbox(&mut s.display.smooth_contours, "Smooth contours").on_hover_text("Average the values of the elements meeting at a joint (off: each element's own values, so jumps show)");
                ui.label(RichText::new("Per unit length in area local axes (F membrane, M bending, V shear).").weak().size(11.0));
            }
            _ => {}
        }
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

    if let ResultView::Reactions(src) = view {
        if s.model.joints.values().any(|j| j.is_supported() && j.rotation().is_some()) {
            ui.checkbox(&mut s.display.reactions_local, "In joint local axes")
                .on_hover_text("Reactions of joints with local axes (inclined supports) in their axes 1, 2, 3, here and in the joint reactions table; off: global X, Y, Z");
        }
        heading(ui, "Σ loads = Σ reactions");
        if let Some(b) = s.post.balance(&s.session).iter().find(|b| b.source == src) {
            let (lines, status) = crate::viewport::balance_lines(&s.units(), b);
            let color = (status == keystone_session::review::balance::BalanceStatus::Unbalanced).then_some(Color32::from_rgb(215, 40, 40));
            for (k, line) in lines.iter().enumerate() {
                let mut t = RichText::new(line).size(11.0);
                if k < 2 {
                    t = t.monospace();
                }
                if let (Some(c), true) = (color, k >= 2) {
                    t = t.color(c);
                }
                ui.label(t);
            }
        }
        if ui.button("Base reactions table…").on_hover_text("Base reactions of every case and combination with the Σ loads check").clicked() {
            open_table = Some(crate::tables::schema::ResultTable::BaseReactions);
        }
    }

    if matches!(view, ResultView::Deformed(_) | ResultView::Forces(..) | ResultView::Reactions(_) | ResultView::AreaForces(..)) {
        probes_section(ui, s);
    }

    if !matches!(view, ResultView::None | ResultView::AreaForces(..)) {
        heading(ui, "Scale");
        ui.add(egui::Slider::new(&mut s.display.scale, 0.05..=20.0).logarithmic(true));
    }
    s.result_view = view;
    if let Some(t) = open_table {
        app.table_editor.open = true;
        app.table_editor.set_table(crate::tables::schema::TableId::Result(t));
    }
    let s = &mut app.state;
    if let Some(on) = design_pick {
        crate::design::set_display(s, on);
    }
    if crate::design::display_active(s) && crate::design::navigator_section(ui, s) {
        app.table_editor.open = true;
        app.table_editor.set_table(crate::tables::schema::TableId::Result(crate::tables::schema::ResultTable::Design));
    }
}

/// Probes: the value under the pointer, pinned values, member diagrams.
fn probes_section(ui: &mut Ui, s: &mut crate::state::State) {
    use crate::viewport::probes::{DiagramWindow, ProbeTarget};
    heading(ui, "Probes");
    ui.checkbox(&mut s.probes.hover, "Value under the pointer").on_hover_text("Write the result value at the pointer beside it: the member force at that point, the contour value, the joint displacement or reaction");
    ui.checkbox(&mut s.probes.pin_on_click, "Pin values on click").on_hover_text("A click on the result pins a numbered probe instead of selecting (P pins the value under the pointer at any time)");
    let mut remove = None;
    for p in &s.probes.pinned {
        let place = match p.target {
            ProbeTarget::Frame { frame, x } => crate::viewport::probes::frame_place(s, frame, x),
            ProbeTarget::Joint(j) => format!("joint {}", s.model.joints.name_of(j)),
            ProbeTarget::Area { area, .. } => format!("area {}", s.model.areas.name_of(area)),
        };
        ui.horizontal(|ui| {
            if named(ui.small_button("x"), &format!("Remove probe {}", p.number), false).on_hover_text("Remove this probe").clicked() {
                remove = Some(p.number);
            }
            ui.label(RichText::new(format!("{}  {place}", p.number)).size(11.0));
        });
    }
    if let Some(n) = remove {
        s.probes.remove(n);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(!s.probes.pinned.is_empty(), egui::Button::new("Clear probes")).clicked() {
            s.probes.clear();
        }
        let one = (s.selection.frames.len() == 1).then(|| *s.selection.frames.iter().next().expect("one frame"));
        if ui
            .add_enabled(one.is_some(), egui::Button::new("Member diagrams…"))
            .on_hover_text("Force and deflection diagrams of the selected frame, with values at any position (also: double-click a frame)")
            .on_disabled_hover_text("Select one frame (or double-click a frame in the result view)")
            .clicked()
        {
            s.probes.diagram = one.map(|frame| DiagramWindow { frame, x: None, source: None });
        }
    });
}

/// What a row of the results tree shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultTarget {
    Undeformed,
    /// Deformed shape, labelled with this component.
    Deform(DeformComponent),
    /// Member internal force (index into `FORCE_LABELS`).
    Force(usize),
    Reactions,
    /// Shell resultant (index into `RESULTANT_LABELS`).
    Shell(usize),
    Mode(CaseId),
    Design,
    /// Display › Building › Storey response plot.
    StoreyPlot,
    /// A result table in the table editor.
    Table(crate::tables::schema::ResultTable),
}

impl ResultTarget {
    /// Needs a static case or combination to show.
    fn needs_source(self) -> bool {
        matches!(self, Self::Deform(_) | Self::Force(_) | Self::Reactions | Self::Shell(_))
    }
}

/// One row of the results tree: a folder (no target) or a result.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResultRow {
    pub depth: u8,
    pub text: String,
    pub detail: String,
    pub target: Option<ResultTarget>,
}

/// The results tree for these results (RFEM's results navigator):
/// deformations, member internal forces (named per the project's axis
/// naming), support reactions with the base reactions table, surface
/// internal forces, mode shapes, storey and section cut results, design.
pub(crate) fn results_tree(model: &Model, res: &keystone_solver::AnalysisResults, has_design: bool) -> Vec<ResultRow> {
    use crate::tables::schema::ResultTable;
    let naming = axis_naming(model);
    let has_static = !keystone_io::tables::results::static_sources(model, res).is_empty();
    let mut rows = Vec::new();
    let folder = |rows: &mut Vec<ResultRow>, text: &str| rows.push(ResultRow { depth: 0, text: text.into(), detail: String::new(), target: None });
    let item = |rows: &mut Vec<ResultRow>, text: String, detail: &str, target: ResultTarget| rows.push(ResultRow { depth: 1, text, detail: detail.into(), target: Some(target) });
    rows.push(ResultRow { depth: 0, text: "Undeformed model".into(), detail: String::new(), target: Some(ResultTarget::Undeformed) });
    if has_static {
        folder(&mut rows, "Global deformations");
        for c in DeformComponent::ALL {
            let detail = if c == DeformComponent::Total { "deformed shape" } else { "" };
            item(&mut rows, c.label(naming).to_string(), detail, ResultTarget::Deform(c));
        }
        if !model.frames.is_empty() {
            folder(&mut rows, "Members: internal forces");
            // RFEM order N, Vy, Vz, MT, My, Mz; SAP order P, V2, V3, T, M2, M3.
            let order: [usize; 6] = if naming == AxisNaming::Sap { [0, 1, 2, 3, 4, 5] } else { [0, 2, 1, 3, 5, 4] };
            for k in order {
                let detail = if k < 3 { "force" } else { "moment" };
                item(&mut rows, force_name(model, k).to_string(), detail, ResultTarget::Force(k));
            }
        }
        folder(&mut rows, "Supports");
        item(&mut rows, "Support reactions".into(), "", ResultTarget::Reactions);
        item(&mut rows, "Base reactions and Σ loads".into(), "table", ResultTarget::Table(ResultTable::BaseReactions));
        if !model.areas.is_empty() {
            folder(&mut rows, "Surfaces: internal forces");
            for (k, name) in RESULTANT_LABELS.iter().enumerate() {
                let detail = match k {
                    0..=2 => "membrane",
                    3..=5 => "bending",
                    _ => "shear",
                };
                item(&mut rows, name.to_string(), detail, ResultTarget::Shell(k));
            }
        }
    }
    let modal: Vec<(CaseId, &str, usize)> = model.cases.iter().filter_map(|(id, c)| res.modal(id).map(|m| (id, c.name.as_str(), m.modes.len()))).collect();
    if !modal.is_empty() {
        folder(&mut rows, "Mode shapes");
        for (id, name, n) in modal {
            item(&mut rows, name.to_string(), &plural(n as u32, "mode"), ResultTarget::Mode(id));
        }
    }
    if has_static && (!model.storeys.is_empty() || !model.section_cuts.is_empty() || !model.result_lines.is_empty()) {
        folder(&mut rows, "Building");
        if !model.storeys.is_empty() {
            item(&mut rows, "Storey response plot".into(), "window", ResultTarget::StoreyPlot);
            item(&mut rows, "Storey results".into(), "table", ResultTarget::Table(ResultTable::StoreyResults));
        }
        if !model.section_cuts.is_empty() {
            item(&mut rows, "Section cut forces".into(), "table", ResultTarget::Table(ResultTable::SectionCuts));
        }
        if !model.result_lines.is_empty() {
            item(&mut rows, "Result lines".into(), "table", ResultTarget::Table(ResultTable::ResultLines));
        }
    }
    if has_design {
        folder(&mut rows, "Design");
        item(&mut rows, "Design ratios".into(), "", ResultTarget::Design);
    }
    rows
}

/// The tree row of the result shown.
fn current_target(view: &ResultView, design_on: bool, deform: DeformComponent) -> Option<ResultTarget> {
    Some(match *view {
        ResultView::None if design_on => ResultTarget::Design,
        ResultView::None => ResultTarget::Undeformed,
        ResultView::Deformed(_) => ResultTarget::Deform(deform),
        ResultView::Forces(_, k) => ResultTarget::Force(k),
        ResultView::Reactions(_) => ResultTarget::Reactions,
        ResultView::AreaForces(_, k) => ResultTarget::Shell(k),
        ResultView::Mode(case, _) => ResultTarget::Mode(case),
    })
}
