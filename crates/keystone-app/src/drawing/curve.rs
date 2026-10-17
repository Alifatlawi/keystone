//! The curved frame tool (arcs by three points or about a centre) and
//! rectangles on the drawing plane (the rectangle area and opening tools).

use super::*;
use keystone_core::{CurveSegments, FrameCurve};

/// How the curved frame tool defines an arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CurveMethod {
    /// Start, end, then a point on the arc (any plane).
    #[default]
    ThreePoints,
    /// Centre, start, then the direction of the end (counter-clockwise as
    /// seen on the drawing plane: the plan, elevation or work plane).
    Centre,
}

impl CurveMethod {
    pub const ALL: [CurveMethod; 2] = [Self::ThreePoints, Self::Centre];

    pub fn label(self) -> &'static str {
        match self {
            Self::ThreePoints => "Start, end, point on arc",
            Self::Centre => "Centre, start, end",
        }
    }

    /// What the next click picks, with `n` points picked.
    pub fn prompt(self, n: usize) -> &'static str {
        match (self, n) {
            (Self::ThreePoints, 0) => "curved frame: start point",
            (Self::ThreePoints, 1) => "curved frame: end point",
            (Self::ThreePoints, _) => "curved frame: a point on the arc",
            (Self::Centre, 0) => "curved frame: centre of the arc",
            (Self::Centre, 1) => "curved frame: start point (sets the radius)",
            (Self::Centre, _) => "curved frame: end (counter-clockwise on the drawing plane)",
        }
    }
}

/// Options of the curved frame tool.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CurveTool {
    pub method: CurveMethod,
    pub segments: CurveSegments,
}

/// The plane free points and rectangles use, without a pointer: the view
/// plane in plan and elevation, the work plane in 3D (the automatic work
/// plane: the level of `at`).
pub fn plane_at(state: &State, at: [f64; 3]) -> Plane {
    if let Some(p) = view_plane(state) {
        return p;
    }
    match state.aids.work_plane {
        WorkPlaneMode::XY(z) => Plane::axis_aligned(2, z),
        WorkPlaneMode::XZ(y) => Plane::axis_aligned(1, y),
        WorkPlaneMode::YZ(x) => Plane::axis_aligned(0, x),
        WorkPlaneMode::Points(p) => Plane::through(p).unwrap_or(Plane::axis_aligned(2, at[2])),
        WorkPlaneMode::Grid { .. } => grid_work_plane(state).unwrap_or(Plane::axis_aligned(2, at[2])),
        WorkPlaneMode::Auto => Plane::axis_aligned(2, at[2]),
    }
}

/// The rectangle with opposite corners `a` and `b`, its sides along the
/// axes of `plane` (a rotated grid's elevation or a sloping work plane too),
/// in the plane through `a`. `None` when the corners do not differ along
/// both axes.
pub fn plane_rectangle(plane: &Plane, a: [f64; 3], b: [f64; 3], tol: f64) -> Option<Vec<[f64; 3]>> {
    let (pa, pb) = (v3(a), v3(b));
    let d = pb - pa;
    let (du, dv) = (d.dot(plane.u), d.dot(plane.v));
    if du.abs() <= tol || dv.abs() <= tol {
        return None;
    }
    Some(vec![a, (pa + plane.u * du).to_array(), (pa + plane.u * du + plane.v * dv).to_array(), (pa + plane.v * dv).to_array()])
}

/// The rectangle the rectangle tools draw from `a` to `b`.
pub fn tool_rectangle(state: &State, a: [f64; 3], b: [f64; 3]) -> Option<Vec<[f64; 3]>> {
    plane_rectangle(&plane_at(state, a), a, b, state.model.merge_tolerance())
}

/// The arc the curved frame tool would draw with the points picked so far
/// and `p` as the last one: its ends and curve, or why there is none.
pub fn curve_from(state: &State, p: [f64; 3]) -> Result<([f64; 3], [f64; 3], FrameCurve), &'static str> {
    let d = &state.area_draft;
    let segments = state.curve.segments;
    if d.len() < 2 {
        return Err("pick more points");
    }
    match state.curve.method {
        CurveMethod::ThreePoints => {
            FrameCurve::through(d[0], d[1], p, segments).map(|c| (d[0], d[1], c)).ok_or("the third point is on the line through the first two")
        }
        CurveMethod::Centre => {
            let normal = plane_at(state, d[0]).normal();
            FrameCurve::about_centre(d[0], d[1], p, normal.to_array(), segments)
                .map(|(c, end)| (d[1], end, c))
                .ok_or("the end must be in another direction from the centre than the start")
        }
    }
}

/// The points of the preview: the arc through the pointer, or the picked
/// points and the pointer joined.
pub fn curve_preview(state: &State, p: [f64; 3]) -> Vec<[f64; 3]> {
    match curve_from(state, p) {
        Ok((a, b, c)) => c.points(a, b),
        Err(_) => state.area_draft.iter().copied().chain([p]).collect(),
    }
}

/// Places point `p` for the curved frame tool: the third point draws the frame.
pub(super) fn place_curve_point(state: &mut State, p: [f64; 3]) {
    let tol = state.model.merge_tolerance();
    if state.area_draft.iter().any(|q| crate::util::same_point(*q, p, tol)) {
        return;
    }
    if state.area_draft.len() < 2 {
        state.area_draft.push(p);
        return;
    }
    let Some(section) = state.active_section else {
        state.status = "Define a frame section before drawing".into();
        return;
    };
    match curve_from(state, p) {
        Ok((a, b, curve)) => {
            state.area_draft.clear();
            state.drawing(|state| {
                state.edit("Drew curved frame", |m| {
                    keystone_core::edit::add_curved_frame(m, a, b, curve, section);
                })
            });
        }
        Err(e) => state.status = format!("Curved frame: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> State {
        let mut s = State::new(keystone_core::templates::portal_frame_2d(2, 6.0, 1, 4.0));
        s.view = ViewPlane::Plan(1);
        s.tool = Tool::DrawCurvedFrame;
        s
    }

    #[test]
    fn three_points_draw_one_curved_frame() {
        let mut s = plan();
        let frames = s.model.frames.len();
        for p in [[0.0, 0.0, 4.0], [12.0, 0.0, 4.0], [6.0, 6.0, 4.0]] {
            place_point(&mut s, p);
        }
        assert_eq!(s.model.frames.len(), frames + 1);
        let f = s.model.frames.ids().last().unwrap();
        let arc = s.model.frame_arc(f).expect("curved");
        assert!((arc.radius - 6.0).abs() < 1e-9 && (arc.angle - std::f64::consts::PI).abs() < 1e-9);
        // One step back removes it again.
        s.undo();
        assert_eq!(s.model.frames.len(), frames);
        // Three points in a line draw nothing and keep the two first ones.
        for p in [[0.0, 0.0, 4.0], [12.0, 0.0, 4.0], [6.0, 0.0, 4.0]] {
            place_point(&mut s, p);
        }
        assert_eq!(s.model.frames.len(), frames);
        assert_eq!(s.area_draft.len(), 2);
        assert!(s.status.contains("line"), "{}", s.status);
    }

    #[test]
    fn centre_start_end_turns_counter_clockwise_on_the_drawing_plane() {
        let mut s = plan();
        s.curve.method = CurveMethod::Centre;
        s.curve.segments = CurveSegments::Count(9);
        for p in [[6.0, 0.0, 4.0], [10.0, 0.0, 4.0], [6.0, 1.0, 4.0]] {
            place_point(&mut s, p);
        }
        let f = s.model.frames.ids().last().unwrap();
        let (a, b) = s.model.frame_endpoints(f);
        assert_eq!(a, [10.0, 0.0, 4.0]);
        assert!(keystone_core::distance(b, [6.0, 4.0, 4.0]) < 1e-9);
        assert_eq!(s.model.frame_points(f).len(), 10);
        // In an XZ elevation the arc stays in the elevation (normal ±Y).
        let mut s = plan();
        s.view = ViewPlane::ElevationXZ(0);
        s.curve.method = CurveMethod::Centre;
        for p in [[6.0, 0.0, 0.0], [9.0, 0.0, 0.0], [3.0, 0.0, 0.0]] {
            place_point(&mut s, p);
        }
        let f = s.model.frames.ids().last().unwrap();
        let arc = s.model.frame_arc(f).unwrap();
        // From x = 9 over the top (counter-clockwise on screen: X right, Z up) to x = 3.
        assert!((arc.point(0.5 * arc.angle)[2] - 3.0).abs() < 1e-9, "{:?}", arc.point(0.5 * arc.angle));
        assert!(arc.normal[1].abs() > 1.0 - 1e-12);
    }

    #[test]
    fn grid_origin_is_picked_at_a_joint() {
        let mut s = plan();
        s.aids.picking = Some(Picking::GridOrigin(Vec::new()));
        place_point(&mut s, [3.0, 1.0, 4.0]);
        assert!(s.aids.picked_origin.is_none() && s.aids.picking.is_some(), "{}", s.status);
        place_point(&mut s, [6.0, 0.0, 4.0]);
        assert_eq!(s.aids.picked_origin, Some([6.0, 0.0, 4.0]));
        assert!(s.aids.picking.is_none());
    }

    #[test]
    fn rectangles_follow_the_drawing_plane() {
        // A plan: sides along X and Y.
        let s = plan();
        let r = tool_rectangle(&s, [0.0, 0.0, 4.0], [6.0, 3.0, 4.0]).unwrap();
        assert_eq!(r, vec![[0.0, 0.0, 4.0], [6.0, 0.0, 4.0], [6.0, 3.0, 4.0], [0.0, 3.0, 4.0]]);
        assert!(tool_rectangle(&s, [0.0, 0.0, 4.0], [6.0, 0.0, 4.0]).is_none());
        // A sloping work plane in 3D: sides along its axes.
        let mut s = plan();
        s.view = ViewPlane::ThreeD;
        s.aids.work_plane = WorkPlaneMode::Points([[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 4.0, 3.0]]);
        let r = tool_rectangle(&s, [0.0, 0.0, 0.0], [10.0, 4.0, 3.0]).unwrap();
        assert!(keystone_core::distance(r[1], [10.0, 0.0, 0.0]) < 1e-9 && keystone_core::distance(r[3], [0.0, 4.0, 3.0]) < 1e-9, "{r:?}");
        // The area tool in rectangle mode: two clicks give one area.
        let mut s = plan();
        s.tool = Tool::DrawArea;
        s.area_rect = true;
        let areas = s.model.areas.len();
        if s.active_shell_section.is_none() {
            let mat = s.model.materials.first_id().unwrap();
            let ss = keystone_core::ShellSection::new("S", mat, keystone_core::ShellKind::Shell, 0.2);
            s.edit("shell", |m| {
                m.shell_sections.insert(ss.clone());
            });
            s.active_shell_section = s.model.shell_sections.first_id();
        }
        place_point(&mut s, [0.0, 0.0, 4.0]);
        place_point(&mut s, [6.0, 3.0, 4.0]);
        assert_eq!(s.model.areas.len(), areas + 1);
        let a = s.model.areas.ids().last().unwrap();
        assert_eq!(s.model.area_points(a).len(), 4);
    }
}
