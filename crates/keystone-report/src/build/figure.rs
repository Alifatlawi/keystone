//! The drawing of the model in the model summary: frames, area outlines
//! and support symbols, in the elevation or plan the model lies in, else in
//! an isometric view.

use crate::doc::{Figure, FigureLine};
use keystone_core::Model;

const FRAME: [u8; 3] = [30, 50, 80];
const AREA: [u8; 3] = [150, 165, 185];
const SUPPORT: [u8; 3] = [24, 72, 120];

/// The view the drawing is made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    /// X right, Z up (a frame in the XZ plane).
    ElevationXz,
    /// Y right, Z up.
    ElevationYz,
    /// X right, Y up.
    Plan,
    Isometric,
}

impl View {
    pub fn label(self) -> &'static str {
        match self {
            Self::ElevationXz => "elevation in the XZ plane",
            Self::ElevationYz => "elevation in the YZ plane",
            Self::Plan => "plan",
            Self::Isometric => "isometric view",
        }
    }

    pub(crate) fn project(self, p: [f64; 3]) -> [f64; 2] {
        match self {
            Self::ElevationXz => [p[0], p[2]],
            Self::ElevationYz => [p[1], p[2]],
            Self::Plan => [p[0], p[1]],
            Self::Isometric => {
                let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
                [(p[0] - p[1]) * c, p[2] + (p[0] + p[1]) * s]
            }
        }
    }
}

/// The view a model is drawn in: the plane all joints lie in, else isometric.
pub(crate) fn view_of(model: &Model) -> View {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for j in model.joints.values() {
        for k in 0..3 {
            lo[k] = lo[k].min(j.position[k]);
            hi[k] = hi[k].max(j.position[k]);
        }
    }
    let size: f64 = (0..3).map(|k| (hi[k] - lo[k]).max(0.0)).fold(0.0, f64::max).max(1e-9);
    let flat = |k: usize| hi[k] - lo[k] <= 1e-6 * size;
    if flat(1) {
        View::ElevationXz
    } else if flat(0) {
        View::ElevationYz
    } else if flat(2) {
        View::Plan
    } else {
        View::Isometric
    }
}

/// The model drawing, or `None` for a model without joints.
pub(crate) fn model_figure(model: &Model) -> Option<Figure> {
    if model.joints.is_empty() {
        return None;
    }
    let view = view_of(model);
    let mut fig = Figure { caption: format!("Model geometry ({})", view.label()), max_height: 0.45, ..Default::default() };
    for (_, a) in model.areas.iter() {
        let pts: Vec<[f64; 2]> = a.joints.iter().filter_map(|j| model.joints.get(*j)).map(|j| view.project(j.position)).collect();
        for k in 0..pts.len() {
            fig.lines.push(FigureLine { a: pts[k], b: pts[(k + 1) % pts.len()], width: 0.4, color: AREA });
        }
    }
    for (id, _) in model.frames.iter() {
        let pts = model.frame_points(id);
        for w in pts.windows(2) {
            fig.lines.push(FigureLine { a: view.project(w[0]), b: view.project(w[1]), width: 0.9, color: FRAME });
        }
    }
    // Support symbols: triangles under the supported joints, sized by the drawing.
    let (lo, hi) = fig.bounds().unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let size = 0.025 * (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
    for j in model.joints.values().filter(|j| j.is_supported()) {
        let p = view.project(j.position);
        fig.polygons.push((vec![p, [p[0] - size, p[1] - 1.6 * size], [p[0] + size, p[1] - 1.6 * size]], SUPPORT));
    }
    if fig.lines.is_empty() && fig.polygons.is_empty() {
        return None;
    }
    Some(fig)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn plane_frames_are_drawn_in_their_plane() {
        let portal = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        assert_eq!(view_of(&portal), View::ElevationXz);
        let fig = model_figure(&portal).unwrap();
        assert_eq!(fig.lines.len(), portal.frames.len());
        assert_eq!(fig.polygons.len(), portal.joints.values().filter(|j| j.is_supported()).count());
        let building = templates::space_frame(2, 6.0, 2, 5.0, 2, 3.5);
        assert_eq!(view_of(&building), View::Isometric);
    }
}
