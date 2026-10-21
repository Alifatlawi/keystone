//! The analysis mesh of meshed areas: Display › Analysis mesh (elements
//! coloured by quality) and shell contours on the mesh elements.

use super::*;
use keystone_solver::{AnalysisMesh, MeshNodeId, QualityBand};
use std::sync::Arc;

/// The analysis mesh of the current model, made at most once per model
/// revision (for the mesh display before an analysis has run).
#[derive(Default)]
pub(crate) struct MeshCache {
    rev: Option<u64>,
    mesh: Option<Result<Arc<AnalysisMesh>, String>>,
}

impl MeshCache {
    /// The mesh of `state`'s model, made from the model (cached per revision).
    pub(crate) fn get(&mut self, state: &State) -> Option<Result<Arc<AnalysisMesh>, String>> {
        if self.rev != Some(state.model_rev) {
            self.rev = Some(state.model_rev);
            self.mesh = Some(keystone_solver::analysis_mesh(&state.model).map(Arc::new).map_err(|e| e.to_string()));
        }
        self.mesh.clone()
    }
}

/// Fill colour of a quality band.
pub(crate) fn quality_color(band: QualityBand) -> Color32 {
    match band {
        QualityBand::Good => Color32::from_rgb(70, 170, 95),
        QualityBand::Fair => Color32::from_rgb(225, 195, 60),
        QualityBand::Poor => Color32::from_rgb(235, 125, 40),
        QualityBand::Invalid => Color32::from_rgb(215, 40, 40),
    }
}

/// Draws the mesh elements of the shown meshed areas, filled by quality, and a legend.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_quality(
    painter: &egui::Painter,
    mesh: Result<&AnalysisMesh, &str>,
    shown: &dyn Fn(AreaId) -> bool,
    project: &dyn Fn([f64; 3]) -> Option<Pos2>,
    rect: Rect,
    pal: &Palette,
) {
    let mesh = match mesh {
        Ok(m) => m,
        Err("") => return,
        Err(e) => {
            let text = format!("Analysis mesh: {e}");
            painter.text(rect.right_bottom() + vec2(-12.0, -26.0), Align2::RIGHT_BOTTOM, text, FontId::proportional(12.0), Color32::from_rgb(215, 40, 40));
            return;
        }
    };
    let edge = Stroke::new(0.8, pal.text.gamma_multiply(0.75));
    let mut counts = [0usize; 4];
    for (&id, area) in &mesh.areas {
        if !shown(id) {
            continue;
        }
        for e in 0..area.elements.len() {
            let band = area.quality[e].band();
            counts[band as usize] += 1;
            let Some(pts) = area.element_points(e).into_iter().map(project).collect::<Option<Vec<Pos2>>>() else { continue };
            fill_polygon(painter, &pts, quality_color(band).gamma_multiply(0.45));
            let mut outline = pts.clone();
            outline.push(pts[0]);
            painter.add(Shape::line(outline, edge));
        }
    }
    if mesh.areas.is_empty() {
        let text = "Analysis mesh: no area is meshed (Assign › Area mesh…)";
        painter.text(rect.right_bottom() + vec2(-12.0, -26.0), Align2::RIGHT_BOTTOM, text, FontId::proportional(12.0), pal.text);
        return;
    }
    // Legend (bottom right): a title and one swatch and count per band.
    let total: usize = counts.iter().sum();
    let items: Vec<_> = QualityBand::ALL
        .iter()
        .map(|&band| (band, painter.layout_no_wrap(format!("{} {}", counts[band as usize], band.label()), FontId::proportional(11.5), pal.text)))
        .collect();
    let width: f32 = items.iter().map(|(_, g)| 16.0 + g.size().x + 14.0).sum::<f32>() - 14.0;
    let mut x = rect.right() - 12.0 - width;
    let y = rect.bottom() - 26.0;
    let title = painter.layout_no_wrap(format!("Analysis mesh: {total} elements"), FontId::proportional(12.0), pal.text);
    painter.galley(pos2(x, y - 18.0), title, pal.text);
    for (band, g) in items {
        let swatch = Rect::from_min_size(pos2(x, y), vec2(12.0, 12.0));
        painter.rect_filled(swatch, 2.0, quality_color(band));
        let gw = g.size().x;
        painter.galley(pos2(x + 16.0, y - 1.0), g, pal.text);
        x += 16.0 + gw + 14.0;
    }
}

/// Contour values at the corners of every mesh element: smoothed, the value
/// at a node is the mean over the elements meeting there that face the same
/// way (as for unmeshed areas); otherwise each element's own values.
pub(crate) fn contour_values(mesh: &AnalysisMesh, r: &StaticResult, comp: usize, smooth: bool) -> HashMap<AreaId, Vec<[f64; 4]>> {
    if !smooth {
        // Each element's own corner values.
        return mesh
            .areas
            .keys()
            .filter_map(|id| {
                let res = r.areas.get(id)?.mesh.as_ref()?;
                let n = mesh.areas[id].elements.len().min(res.forces.len() / 4);
                Some((*id, (0..n).map(|e| std::array::from_fn(|c| res.forces[4 * e + c][comp])).collect()))
            })
            .collect();
    }
    let normal = |pts: &[[f64; 3]]| shell_axes(pts).map(|m| [m[(2, 0)], m[(2, 1)], m[(2, 2)]]);
    let mut at: HashMap<MeshNodeId, Vec<([f64; 3], f64)>> = HashMap::new();
    let mut normals: HashMap<AreaId, Vec<Option<[f64; 3]>>> = HashMap::new();
    for (&id, area) in &mesh.areas {
        let Some(res) = r.areas.get(&id).and_then(|a| a.mesh.as_ref()) else { continue };
        let ns: Vec<Option<[f64; 3]>> = (0..area.elements.len()).map(|e| normal(&area.element_points(e))).collect();
        for (e, el) in area.elements.iter().enumerate() {
            let Some(n) = ns[e] else { continue };
            let k = if area.is_triangle(e) { 3 } else { 4 };
            for c in 0..k {
                at.entry(area.nodes[el[c] as usize]).or_default().push((n, res.forces[4 * e + c][comp]));
            }
        }
        normals.insert(id, ns);
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut out = HashMap::new();
    for (&id, area) in &mesh.areas {
        let Some(ns) = normals.get(&id) else { continue };
        let values = area
            .elements
            .iter()
            .enumerate()
            .map(|(e, el)| {
                let Some(n) = ns[e] else { return [0.0; 4] };
                std::array::from_fn(|c| {
                    let node = area.nodes[el[c] as usize];
                    let (sum, count) = at.get(&node).into_iter().flatten().filter(|(m, _)| dot(n, *m) > 0.99).fold((0.0, 0), |(s, k), (_, v)| (s + v, k + 1));
                    sum / count.max(1) as f64
                })
            })
            .collect();
        out.insert(id, values);
    }
    out
}

/// (min, max) of mesh contour values of the shown areas.
pub(crate) fn contour_range(values: &HashMap<AreaId, Vec<[f64; 4]>>, shown: &dyn Fn(AreaId) -> bool) -> Option<(f64, f64)> {
    let (lo, hi) = values
        .iter()
        .filter(|(id, _)| shown(**id))
        .flat_map(|(_, v)| v.iter().flatten())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    lo.is_finite().then_some((lo, hi))
}

/// Contours on the mesh elements (wireframe views; the solid view draws them on the GPU).
pub(crate) fn draw_contours(
    painter: &egui::Painter,
    mesh: &AnalysisMesh,
    values: &HashMap<AreaId, Vec<[f64; 4]>>,
    shown: &dyn Fn(AreaId) -> bool,
    project: &dyn Fn([f64; 3]) -> Option<Pos2>,
    range: (f64, f64),
    palette: crate::colours::ContourPalette,
) {
    let mut geoms = Vec::new();
    let mut vals = Vec::new();
    for (&id, area) in &mesh.areas {
        let Some(v) = values.get(&id).filter(|_| shown(id)) else { continue };
        for e in 0..area.elements.len() {
            let pts = area.element_points(e);
            let Some(screen) = pts.iter().map(|&p| project(p)).collect::<Option<Vec<Pos2>>>() else { continue };
            let n = pts.len();
            geoms.push(AreaGeom { id, pts, screen });
            vals.push(Some(v[e][..n].to_vec()));
        }
    }
    super::results::draw_contours(painter, &geoms, &vals, range, palette);
}

/// Mesh element outlines displaced by `scale` × the mesh node displacements.
pub(crate) fn draw_deformed(
    painter: &egui::Painter,
    mesh: &AnalysisMesh,
    r: &StaticResult,
    scale: f64,
    shown: &dyn Fn(AreaId) -> bool,
    project: &dyn Fn([f64; 3]) -> Option<Pos2>,
    stroke: Stroke,
) {
    for (&id, area) in &mesh.areas {
        let Some(res) = r.areas.get(&id).and_then(|a| a.mesh.as_ref()).filter(|_| shown(id)) else { continue };
        for (e, el) in area.elements.iter().enumerate() {
            let k = if area.is_triangle(e) { 3 } else { 4 };
            let pts: Option<Vec<Pos2>> = (0..=k)
                .map(|c| {
                    let local = el[c % k] as usize;
                    let (p, d) = (area.positions[local], res.displacements[local]);
                    project(add(p, [d[0], d[1], d[2]], scale))
                })
                .collect();
            if let Some(pts) = pts {
                painter.add(Shape::line(pts, Stroke::new(0.8, stroke.color)));
            }
        }
    }
}
