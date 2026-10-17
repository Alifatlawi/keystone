//! Assign › Area › Area edges…: line supports and line hinges on the edges
//! of the selected areas (the edges whose two end joints are selected, or
//! every edge of the selected areas when no joint is selected).

use super::*;

/// Which part of the edge the window edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Part {
    #[default]
    Support,
    Hinge,
}

#[derive(Default)]
pub struct AreaEdgesDialog {
    open: bool,
    part: Part,
    support: Option<LineSupport>,
    hinge: Option<LineHinge>,
}

/// Free / Fixed / Spring choice for one degree of freedom (`names` are the
/// three labels); returns whether it changed.
fn dof_row(ui: &mut Ui, id: (&str, usize), dof: &mut DofSupport, names: [&str; 3], q: Quantity, units: &UnitSystem, unit_note: &str) {
    let mut kind = match dof {
        DofSupport::Free => 0,
        DofSupport::Fixed => 1,
        DofSupport::Spring(_) => 2,
    };
    let before = kind;
    egui::ComboBox::from_id_salt(id).width(96.0).selected_text(names[kind]).show_ui(ui, |ui| {
        for (i, l) in names.iter().enumerate() {
            ui.selectable_value(&mut kind, i, *l);
        }
    });
    if kind != before {
        *dof = match kind {
            0 => DofSupport::Free,
            1 => DofSupport::Fixed,
            _ => DofSupport::Spring(if q == Quantity::Pressure { 1.0e7 } else { 1.0e5 }),
        };
    }
    if let DofSupport::Spring(v) = dof {
        ui.horizontal(|ui| {
            widgets::quantity(ui, v, q, units);
            ui.label(RichText::new(unit_note).small().weak());
        });
    } else {
        ui.label("");
    }
}

impl AreaEdgesDialog {
    pub fn open(&mut self, state: &State) {
        let sel = state.assign_targets();
        let targets = state.model.edge_targets(&sel.areas, &sel.joints);
        let existing = |f: &dyn Fn(&AreaEdge) -> bool| targets.iter().filter_map(|&(a, [p, q])| state.model.area_edge(a, p, q)).find(|e| f(e)).copied();
        self.support = Some(existing(&|e| e.support.is_some()).and_then(|e| e.support).unwrap_or_else(|| LineSupportPreset::Hinged.support()));
        self.hinge = Some(existing(&|e| e.hinge.is_some()).and_then(|e| e.hinge).unwrap_or_else(|| LineHingePreset::Moment.hinge()));
        if existing(&|e| e.hinge.is_some()).is_some() && existing(&|e| e.support.is_some()).is_none() {
            self.part = Part::Hinge;
        }
        self.open = true;
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let units = state.units();
        let sel = state.assign_targets();
        let targets = state.model.edge_targets(&sel.areas, &sel.joints);
        let (mut open, mut apply, mut remove, mut close) = (true, false, false, false);
        crate::util::dialog(ctx, "Area edges").open(&mut open).default_width(470.0).show(ctx, |ui| {
            let how = if sel.joints.is_empty() { "every edge of the selected areas" } else { "the edges whose two end joints are selected" };
            ui.label(format!("{} edge(s) of {} area(s): {how}.", targets.len(), sel.areas.len()));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.part, Part::Support, "Line support");
                ui.selectable_value(&mut self.part, Part::Hinge, "Line hinge");
            });
            ui.separator();
            match self.part {
                Part::Support => {
                    let s = self.support.get_or_insert_with(|| LineSupportPreset::Hinged.support());
                    ui.horizontal(|ui| {
                        for p in LineSupportPreset::ALL {
                            if ui.selectable_label(s.preset() == Some(p), p.label()).clicked() {
                                *s = p.support();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Axes");
                        ui.radio_value(&mut s.axes, EdgeAxes::Global, EdgeAxes::Global.label());
                        ui.radio_value(&mut s.axes, EdgeAxes::Edge, EdgeAxes::Edge.label())
                            .on_hover_text("1 along the edge, 2 in the area's plane at right angles to it, 3 normal to the area");
                    });
                    let names = s.axes.dof_labels();
                    egui::Grid::new("edge_support_dofs").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        ui.strong("DOF");
                        ui.strong("Condition");
                        ui.strong("Spring per unit length");
                        ui.end_row();
                        for k in 0..6 {
                            ui.label(names[k]);
                            let (q, note) = if k < 3 { (Quantity::Pressure, "per m of edge") } else { (Quantity::Force, "·m/rad per m of edge") };
                            dof_row(ui, ("edge_support", k), &mut s.dofs[k], ["Free", "Fixed", "Spring"], q, &units, note);
                            ui.end_row();
                        }
                    });
                    ui.label(
                        RichText::new("Applied to every analysis joint along the edge (meshed areas included): restraints as they are, springs by each joint's share of the edge length.")
                            .small()
                            .weak(),
                    );
                    remove = ui.button("Remove line supports").clicked();
                }
                Part::Hinge => {
                    let h = self.hinge.get_or_insert_with(|| LineHingePreset::Moment.hinge());
                    ui.horizontal(|ui| {
                        for p in LineHingePreset::ALL {
                            if ui.selectable_label(*h == p.hinge(), p.label()).clicked() {
                                *h = p.hinge();
                            }
                        }
                    });
                    egui::Grid::new("edge_hinge_dofs").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        ui.strong("Edge axis");
                        ui.strong("Connection");
                        ui.strong("Spring per unit length");
                        ui.end_row();
                        for k in 0..4 {
                            ui.label(LineHinge::LABELS[k]);
                            let (q, note) = if k < 3 { (Quantity::Pressure, "per m of edge") } else { (Quantity::Force, "·m/rad per m of edge") };
                            dof_row(ui, ("edge_hinge", k), &mut h.dofs[k], ["Released", "Connected", "Spring"], q, &units, note);
                            ui.end_row();
                        }
                    });
                    ui.label(
                        RichText::new(
                            "The area is joined to whatever else lies on the edge (walls, beams, other slabs) only in the connected directions. \
                             Edge axes: u1 along the edge, u2 in the area's plane, u3 normal to it; φ1 is the rotation about the edge (released: no bending moment passes).",
                        )
                        .small()
                        .weak(),
                    );
                    remove = ui.button("Remove line hinges").clicked();
                }
            }
            (apply, close) = match widgets::action_footer(ui, None) {
                Some(widgets::Footer::Ok) => (true, true),
                Some(widgets::Footer::Apply) => (true, false),
                Some(widgets::Footer::Cancel) => (false, true),
                None => (false, false),
            };
        });
        if apply || remove {
            let change = match self.part {
                Part::Support => EdgeChange::Support(if remove { None } else { self.support.filter(|s| !s.is_empty()) }),
                Part::Hinge => EdgeChange::Hinge(if remove { None } else { self.hinge.filter(|h| !h.is_rigid()) }),
            };
            let r = state.session.assign_area_edges(&targets, change);
            state.apply(r);
        }
        if !open || close {
            self.open = false;
        }
    }
}
