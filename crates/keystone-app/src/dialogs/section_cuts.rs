//! Define › Section cuts… window: cuts by group or by plane, their reference
//! point and axes, and their forces for every load case and combination when
//! results exist. Draw › Section cut adds a planar cut drawn as a line in a
//! plan or elevation window.

use super::*;
use keystone_solver::post::section_cuts::Contribution;

#[derive(Default)]
pub struct SectionCutsDialog {
    pub open: bool,
    /// The cut being edited (`None`: a new one).
    pub selected: Option<SectionCutId>,
    pub draft: Option<SectionCut>,
    /// The new cut as first proposed (a new cut is "edited" once it differs).
    fresh: Option<SectionCut>,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<SectionCutId>,
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

fn vector_row(ui: &mut Ui, label: &str, v: &mut [f64; 3], q: Option<(Quantity, &UnitSystem)>) {
    ui.label(label);
    ui.horizontal(|ui| {
        for (k, x) in v.iter_mut().enumerate() {
            ui.label(AXES[k]);
            match q {
                Some((q, u)) => {
                    widgets::quantity(ui, x, q, u);
                }
                None => {
                    widgets::formula_value(ui, x, "", 0.1);
                }
            }
        }
    });
    ui.end_row();
}

impl SectionCutsDialog {
    /// Opens the window at cut `id` (or a new cut).
    pub fn open_at(&mut self, state: &State, id: Option<SectionCutId>) {
        if std::mem::replace(&mut self.open, true) {
            self.request(widgets::Pending::Select(id), state);
        } else {
            self.select(state, id);
        }
    }

    /// The working copy differs from the cut in the model (or a new cut
    /// from what was proposed).
    fn dirty(&self, state: &State) -> bool {
        match self.selected {
            Some(id) => self.draft.as_ref() != state.model.section_cuts.get(id),
            None => self.draft != self.fresh,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    fn request(&mut self, target: widgets::Pending<SectionCutId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<SectionCutId>, state: &State) {
        match target {
            widgets::Pending::Select(id) => self.select(state, id),
            widgets::Pending::Close => {
                self.open = false;
                self.select(state, self.selected);
            }
        }
    }

    /// Adds or changes the cut (one undo step); false when refused.
    fn apply(&mut self, state: &mut State) -> bool {
        let Some(c) = self.draft.clone() else { return true };
        if self.selected.is_some() && !self.dirty(state) {
            return true;
        }
        let selected = self.selected;
        let r = match selected {
            Some(id) => state.session.change_section_cut(id, c),
            None => state.session.add_section_cut(c),
        };
        let ok = r.is_ok();
        state.apply(r);
        if ok {
            let id = selected.or_else(|| state.model.section_cuts.ids().last());
            self.select(state, id);
        }
        ok
    }

    fn select(&mut self, state: &State, id: Option<SectionCutId>) {
        self.unsaved.clear();
        self.selected = id.filter(|&i| state.model.section_cuts.contains(i));
        self.draft = match self.selected {
            Some(i) => state.model.section_cuts.get(i).cloned(),
            None => {
                // A horizontal cut at the first storey level above the base, or mid-height.
                let (lo, hi) = state.model.bounds();
                let z = state.model.storeys_bottom_up().first().map_or(0.5 * (lo[2] + hi[2]), |(_, s)| s.bottom());
                Some(SectionCut::horizontal(state.session.next_section_cut_name(), z))
            }
        };
        self.fresh = if self.selected.is_none() { self.draft.clone() } else { None };
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_some_and(|i| !state.model.section_cuts.contains(i)) || self.draft.is_none() {
            self.select(state, None);
        }
        let u = state.units();
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Section cuts").open(&mut open).default_width(720.0).show(ctx, |ui| {
            let name = self.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
            match self.unsaved.prompt(ui, &name) {
                Some((widgets::Answer::Apply, target)) => {
                    if self.apply(state) {
                        self.perform(target, state);
                    }
                }
                Some((widgets::Answer::Discard, target)) => self.perform(target, state),
                _ => {}
            }
            widgets::window_body(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    ui.strong("Cuts");
                    let mut pick = None;
                    for (id, c) in state.model.section_cuts.iter() {
                        if ui.selectable_label(self.selected == Some(id), &c.name).clicked() {
                            pick = Some(Some(id));
                        }
                    }
                    if state.model.section_cuts.is_empty() {
                        ui.label(RichText::new("No cuts yet").weak());
                    }
                    ui.separator();
                    if ui.button("New cut").clicked() {
                        pick = Some(None);
                    }
                    ui.label(RichText::new("Or Draw › Section cut: drag a line in a plan or elevation window.").weak().small());
                    if let Some(p) = pick.filter(|&p| p != self.selected || p.is_none()) {
                        self.request(widgets::Pending::Select(p), state);
                    }
                });
                ui.separator();
                ui.vertical(|ui| self.editor(ui, state, &u));
            });
            });
            // A new cut can always be added; closing asks only once it was edited.
            footer = widgets::edit_footer(ui, self.selected.is_none() || self.dirty(state), None);
        });
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.perform(widgets::Pending::Close, state);
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.perform(widgets::Pending::Close, state),
            None if !open => self.request(widgets::Pending::Close, state),
            None => {}
        }
    }

    fn editor(&mut self, ui: &mut Ui, state: &mut State, u: &UnitSystem) {
        let Some(cut) = &mut self.draft else { return };
        egui::Grid::new("cut_def").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut cut.name).desired_width(160.0));
            ui.end_row();
            ui.label("Cut");
            let mut by_group = matches!(cut.definition, CutDefinition::Group { .. });
            ui.horizontal(|ui| {
                if ui.radio_value(&mut by_group, false, "By plane").clicked() && !matches!(cut.definition, CutDefinition::Plane { .. }) {
                    cut.definition = SectionCut::horizontal("", 0.0).definition;
                }
                if ui.radio_value(&mut by_group, true, "By group").clicked() && !matches!(cut.definition, CutDefinition::Group { .. }) {
                    if let Some(g) = state.model.groups.first_id() {
                        cut.definition = CutDefinition::Group { group: g, reverse: false };
                    }
                }
            });
            ui.end_row();
            match &mut cut.definition {
                CutDefinition::Group { group, reverse } => {
                    ui.label("Group");
                    let mut g = Some(*group);
                    widgets::pick(ui, "cut_group", &mut g, &state.model.groups);
                    if let Some(g) = g {
                        *group = g;
                    }
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(reverse, "Reverse: the force the rest exerts on the group's objects");
                    ui.end_row();
                    ui.label("");
                    ui.label(RichText::new("The group's joints are the cut; the forces of its frames and areas at those joints are summed.").weak().small());
                    ui.end_row();
                }
                CutDefinition::Plane { point, normal, negative, limit } => {
                    vector_row(ui, "Point", point, Some((Quantity::Length, u)));
                    vector_row(ui, "Normal", normal, None);
                    ui.label("Side");
                    ui.horizontal(|ui| {
                        ui.radio_value(negative, false, "In the normal's direction");
                        ui.radio_value(negative, true, "Opposite");
                    });
                    ui.end_row();
                    ui.label("Limit");
                    match limit {
                        Some([a, b]) => {
                            let f = |p: &[f64; 3]| p.iter().map(|&v| u.format(Quantity::Length, v)).collect::<Vec<_>>().join(", ");
                            let text = format!("between ({}) and ({})", f(a), f(b));
                            let mut clear = false;
                            ui.horizontal(|ui| {
                                ui.label(text);
                                clear = ui.small_button("Remove").on_hover_text("Cut everything the plane crosses").clicked();
                            });
                            if clear {
                                *limit = None;
                            }
                        }
                        None => {
                            ui.label(RichText::new("none (every object the plane crosses)").weak());
                        }
                    }
                    ui.end_row();
                }
            }
            ui.label("Moments about");
            let mut centroid = cut.origin == CutOrigin::Centroid;
            ui.horizontal(|ui| {
                if ui.radio_value(&mut centroid, true, "Centroid of the cut").clicked() {
                    cut.origin = CutOrigin::Centroid;
                }
                if ui.radio_value(&mut centroid, false, "Point").clicked() && cut.origin == CutOrigin::Centroid {
                    cut.origin = CutOrigin::Point([0.0; 3]);
                }
            });
            ui.end_row();
            if let CutOrigin::Point(p) = &mut cut.origin {
                vector_row(ui, "", p, Some((Quantity::Length, u)));
            }
            ui.label("Axes");
            ui.horizontal(|ui| {
                let mut turned = matches!(cut.axes, CutAxes::AngleZ(_));
                if ui.radio_value(&mut turned, false, "Global").clicked() {
                    cut.axes = CutAxes::Global;
                }
                if ui.radio_value(&mut turned, true, "Turned about Z by").clicked() && cut.axes == CutAxes::Global {
                    cut.axes = CutAxes::AngleZ(0.0);
                }
                if let CutAxes::AngleZ(a) = &mut cut.axes {
                    widgets::formula_value(ui, a, "°", 1.0);
                }
            });
            ui.end_row();
        });
        let selected = self.selected;
        let mut delete = false;
        if selected.is_none() {
            ui.label(RichText::new("A new cut: OK or Apply adds it.").weak().small());
        } else {
            delete = ui.button("Delete cut").clicked();
        }
        if let (true, Some(id)) = (delete, selected) {
            let r = state.session.delete_section_cuts(&[id]);
            state.apply(r);
            self.select(state, None);
            return;
        }
        ui.separator();
        self.results(ui, state, u);
    }

    /// What the selected cut passes through and its forces.
    fn results(&self, ui: &mut Ui, state: &State, u: &UnitSystem) {
        let Some(id) = self.selected else { return };
        let geometry = state.post.geometry(&state.session);
        if let Some((_, g)) = geometry.iter().find(|(c, _)| *c == id) {
            match g {
                Ok(g) => {
                    let frames = g.contributions.iter().filter(|c| matches!(c, Contribution::Frame { .. })).count();
                    let links = g.contributions.iter().filter(|c| matches!(c, Contribution::Constraint { .. } | Contribution::Diaphragm { .. })).count();
                    let areas = g.contributions.len() - frames - links;
                    let o = g.origin.map(|v| u.format(Quantity::Length, v)).join(", ");
                    let links = if links > 0 { format!(", {links} constrained or diaphragm joint(s)") } else { String::new() };
                    ui.label(format!("Cuts {frames} frame(s) and {areas} area part(s){links}; moments about ({o})"));
                    for n in &g.notes {
                        ui.label(RichText::new(n).weak().small());
                    }
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                    return;
                }
            }
        }
        if state.results.is_none() {
            ui.label(RichText::new("Run the analysis to see the cut forces.").weak());
            return;
        }
        let cuts = state.post.cuts(&state.session);
        let Some(c) = cuts.iter().find(|c| c.cut == id) else { return };
        let (f, m) = (u.label(Quantity::Force), u.label(Quantity::Moment));
        // Values below round-off of the largest force or moment show as 0.
        let mut peak = [0.0f64; 2];
        for fv in c.forces.iter().filter_map(|(_, f)| f.as_ref()) {
            for (k, &x) in fv.max.iter().chain(&fv.min).enumerate() {
                let q = if k % 6 < 3 { Quantity::Force } else { Quantity::Moment };
                peak[usize::from(k % 6 >= 3)] = peak[usize::from(k % 6 >= 3)].max(u.to_display(q, x).abs());
            }
        }
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            egui::Grid::new("cut_forces").num_columns(8).striped(true).show(ui, |ui| {
                ui.strong("Output case");
                ui.strong("");
                for h in ["F1", "F2", "F3"] {
                    ui.strong(format!("{h} ({f})"));
                }
                for h in ["M1", "M2", "M3"] {
                    ui.strong(format!("{h} ({m})"));
                }
                ui.end_row();
                for ((src, forces), &env) in c.forces.iter().zip(&c.envelopes) {
                    let name = state.model.source_name(*src);
                    let row = |ui: &mut Ui, step: &str, v: &[f64; 6]| {
                        ui.label(name);
                        ui.label(step);
                        for (k, &x) in v.iter().enumerate() {
                            let q = if k < 3 { Quantity::Force } else { Quantity::Moment };
                            ui.monospace(keystone_io::tables::results::fmt_result(u.to_display(q, x), peak[usize::from(k >= 3)], q));
                        }
                        ui.end_row();
                    };
                    match forces {
                        None => {
                            ui.label(name);
                            ui.label(RichText::new("not available (time history)").weak());
                            ui.end_row();
                        }
                        Some(fv) if env => {
                            row(ui, "Max", &fv.max);
                            row(ui, "Min", &fv.min);
                        }
                        Some(fv) => row(ui, "", &fv.max),
                    }
                }
            });
        });
    }
}
