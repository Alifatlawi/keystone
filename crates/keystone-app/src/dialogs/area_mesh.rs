//! Assign › Area mesh… window: analysis-time meshing of areas.

use super::*;
use std::collections::BTreeSet;

/// Who the settings apply to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Target {
    /// The selected areas (their own setting).
    #[default]
    Selected,
    /// The model default (areas without a setting of their own).
    Default,
}

/// Assign › Area mesh…: how areas are divided into shell elements at
/// analysis time (the areas stay single objects in the model).
#[derive(Default)]
pub struct AreaMeshDialog {
    pub open: bool,
    target: Target,
    /// The selected areas use the model default (no setting of their own).
    use_default: bool,
    method: usize,
    size: f64,
    n12: u32,
    n23: u32,
    restrain_edges: bool,
    /// Summary of the mesh the settings would give (preview).
    preview: Option<Result<String, String>>,
}

impl AreaMeshDialog {
    /// Opens with the setting of the first selected area (or the model default).
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.preview = None;
        let selected = state.selection.areas.first().copied();
        self.target = if selected.is_some() { Target::Selected } else { Target::Default };
        let current = selected.and_then(|a| state.model.areas.get(a)).and_then(|a| a.mesh);
        self.use_default = selected.is_some() && current.is_none();
        self.load(current.unwrap_or(state.model.options.area_mesh));
    }

    fn load(&mut self, m: AreaMesh) {
        self.method = m.method.index();
        self.size = m.method.size().unwrap_or(1.0);
        (self.n12, self.n23) = match m.method {
            MeshMethod::Divisions { n12, n23 } => (n12, n23),
            _ => (4, 4),
        };
        self.restrain_edges = m.restrain_edges;
    }

    fn setting(&self) -> AreaMesh {
        let method = match self.method {
            1 => MeshMethod::MaxSize { size: self.size },
            2 => MeshMethod::Divisions { n12: self.n12, n23: self.n23 },
            3 => MeshMethod::Auto { size: self.size },
            _ => MeshMethod::None,
        };
        AreaMesh { method, restrain_edges: self.restrain_edges && !method.is_none() }
    }

    /// The model with the settings applied (for the preview).
    fn applied(&self, state: &State, areas: &BTreeSet<AreaId>) -> Model {
        let mut m = state.model.clone();
        match self.target {
            Target::Selected => {
                for &a in areas {
                    if let Some(x) = m.areas.get_mut(a) {
                        x.mesh = (!self.use_default).then(|| self.setting());
                    }
                }
            }
            Target::Default => m.options.area_mesh = self.setting(),
        }
        m
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let areas: BTreeSet<AreaId> = state.selection.areas.iter().copied().collect();
        let units = state.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Area mesh").open(&mut open).default_width(440.0).show(ctx, |ui| {
            ui.label("Areas stay single objects; the analysis divides them into shell elements and reports results per area.");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Apply to");
                ui.add_enabled_ui(!areas.is_empty(), |ui| {
                    ui.radio_value(&mut self.target, Target::Selected, format!("Selected areas ({})", areas.len()));
                });
                ui.radio_value(&mut self.target, Target::Default, "Model default")
                    .on_hover_text("Used by every area without a setting of its own");
            });
            if self.target == Target::Selected && areas.is_empty() {
                self.target = Target::Default;
            }
            if self.target == Target::Selected {
                let default = state.model.options.area_mesh.describe();
                ui.checkbox(&mut self.use_default, format!("Use the model default ({default})"));
            }
            ui.add_enabled_ui(!(self.target == Target::Selected && self.use_default), |ui| {
                egui::Grid::new("area_mesh_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Method");
                    egui::ComboBox::from_id_salt("area_mesh_method").selected_text(MeshMethod::NAMES[self.method]).show_ui(ui, |ui| {
                        for (k, name) in MeshMethod::NAMES.iter().enumerate() {
                            ui.selectable_value(&mut self.method, k, *name);
                        }
                    });
                    ui.end_row();
                    match self.method {
                        1 | 3 => {
                            widgets::quantity_row(ui, "Maximum element size", &mut self.size, Quantity::Length, &units);
                        }
                        2 => {
                            ui.label("Along edges 1–2 and 3–4");
                            ui.add(egui::DragValue::new(&mut self.n12).range(1..=1000));
                            ui.end_row();
                            ui.label("Along edges 2–3 and 4–1");
                            ui.add(egui::DragValue::new(&mut self.n23).range(1..=1000));
                            ui.end_row();
                        }
                        _ => {}
                    }
                });
                let hint = match self.method {
                    0 => "Each area is one shell element (3 or 4 joints), as drawn.",
                    1 => "Every edge is divided so no element is longer than the size; four-sided areas get a mapped mesh, others a free quadrilateral mesh.",
                    2 => "A fixed number of elements; triangles and polygons use the first number on every edge.",
                    _ => "As the maximum size, and also cut along the grid lines crossing the area, so the mesh follows the grid.",
                };
                ui.label(RichText::new(hint).small().weak());
                ui.add_enabled_ui(self.method != 0, |ui| {
                    ui.checkbox(&mut self.restrain_edges, "Restrain edges like their corner joints").on_hover_text(
                        "Joints the mesh makes on an edge get the restraints that both corner joints of that edge have \
                         (a slab supported along its edges). Leave off for a slab on corner columns.",
                    );
                });
            });
            ui.label(
                RichText::new(
                    "Always: joints and frame ends on the edges or inside an area, beams and other areas' edges lying in it, \
                     and edges shared with neighbouring areas are followed (same joints on shared edges). Joints made on an \
                     edge of an unmeshed neighbour are tied to that edge.",
                )
                .small()
                .weak(),
            );
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Preview").on_hover_text("Make the mesh with these settings and count its elements by quality").clicked() {
                    let m = self.applied(state, &areas);
                    self.preview = Some(match keystone_solver::analysis_mesh(&m) {
                        Ok(mesh) if mesh.is_empty() => Ok("No area is meshed.".into()),
                        Ok(mesh) => Ok(mesh.summary.message()),
                        Err(e) => Err(e.to_string()),
                    });
                }
                if ui.checkbox(&mut state.display.show_mesh, "Show analysis mesh").changed() && state.display.show_mesh {
                    state.result_view = crate::state::ResultView::None;
                }
            });
            if let Some(p) = &self.preview {
                match p {
                    Ok(text) => ui.label(RichText::new(text).small()),
                    Err(e) => ui.label(RichText::new(e).small().color(ui.visuals().error_fg_color)),
                };
            }
            match widgets::action_footer(ui, None) {
                Some(widgets::Footer::Ok) => {
                    apply = true;
                    self.open = false;
                }
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => self.open = false,
                None => {}
            }
        });
        if apply {
            let result = match self.target {
                Target::Selected => state.session.assign_area_mesh(&areas, (!self.use_default).then(|| self.setting())),
                Target::Default => state.session.set_default_area_mesh(self.setting()),
            };
            state.apply(result);
            self.preview = None;
        }
        if !open {
            self.open = false;
        }
    }
}
