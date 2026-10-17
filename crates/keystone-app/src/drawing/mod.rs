//! Drawing aids for the model windows: snapping to model, grid and guide
//! geometry (through a screen-space bucket index), work planes, guide lines,
//! the Shift angle constraint, typed lengths and coordinate entry.
//!
//! Everything here works on the window whose fields are checked out into the
//! [`State`] (`state.view`, `state.camera`) and on the rectangle passed in.

use crate::viewport::camera::Ray;
use crate::state::{SnapOptions, State, Tool, ViewPlane};
use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use glam::DVec3;
use keystone_core::Quantity;
use crate::util::fmt_num;

mod curve;
pub mod expr;
mod geometry;
mod guides;
mod paint;
pub(crate) mod points;
mod snaps;
pub(crate) mod ui;
mod work_plane;
pub use curve::*;
pub use geometry::*;
pub use guides::*;
pub use paint::*;
pub use points::*;
pub use snaps::*;
pub use work_plane::*;

/// Pixel radius within which the drawing tools snap.
pub const SNAP_PIXELS: f32 = 14.0;
/// Side of a screen bucket of the snap index, in pixels (at least twice the snap radius).
const CELL: f32 = 32.0;
/// Most segments near the pointer tested against each other for intersections.
const MAX_NEAR: usize = 32;

/// What a drawing point was snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapKind {
    Joint,
    /// End of a frame.
    End,
    /// Intersection of grid lines.
    Grid,
    /// Midpoint of a frame.
    Midpoint,
    /// Midpoint of an area edge.
    EdgeMidpoint,
    /// Crossing of frames, grid lines, guide lines and background lines.
    Intersection,
    /// Foot of the perpendicular from the previous point onto a frame or guide.
    Perpendicular,
    /// Nearest point on a frame.
    OnLine,
    /// Nearest point on a guide line.
    OnGuide,
    /// No object near: the point on the work plane.
    WorkPlane,
    /// End point (or vertex, quadrant point) of a background layer.
    BackgroundEnd,
    /// Midpoint of a line or arc of a background layer.
    BackgroundMid,
    /// Centre of a circle or arc of a background layer.
    BackgroundCentre,
}

impl SnapKind {
    pub const ALL: [SnapKind; 13] = [
        SnapKind::Joint,
        SnapKind::End,
        SnapKind::Grid,
        SnapKind::Midpoint,
        SnapKind::EdgeMidpoint,
        SnapKind::Intersection,
        SnapKind::Perpendicular,
        SnapKind::OnLine,
        SnapKind::OnGuide,
        SnapKind::WorkPlane,
        SnapKind::BackgroundEnd,
        SnapKind::BackgroundMid,
        SnapKind::BackgroundCentre,
    ];

    /// Label shown next to the snap marker.
    pub fn label(self) -> &'static str {
        match self {
            Self::Joint => "Joint",
            Self::End => "End point",
            Self::Grid => "Grid point",
            Self::Midpoint => "Midpoint",
            Self::EdgeMidpoint => "Edge midpoint",
            Self::Intersection => "Intersection",
            Self::Perpendicular => "Perpendicular",
            Self::OnLine => "On frame",
            Self::OnGuide => "On guide line",
            Self::WorkPlane => "Work plane",
            Self::BackgroundEnd => "Background end point",
            Self::BackgroundMid => "Background midpoint",
            Self::BackgroundCentre => "Background centre",
        }
    }

    /// Pixels added to the pointer distance when ranking candidates, so a
    /// joint wins over a grid point or midpoint at (nearly) the same place.
    fn bias(self) -> f32 {
        match self {
            Self::Joint => 0.0,
            Self::End => 0.5,
            Self::Grid | Self::Midpoint => 1.0,
            Self::EdgeMidpoint => 1.2,
            Self::Intersection => 1.5,
            Self::Perpendicular => 2.0,
            // Model joints, ends, grid points and midpoints win over the
            // background drawing at the same place; a drawing's own end
            // point wins over a crossing of its lines there (CAD convention).
            Self::BackgroundEnd | Self::BackgroundCentre => 1.4,
            Self::BackgroundMid => 2.2,
            Self::OnLine | Self::OnGuide | Self::WorkPlane => 0.0,
        }
    }
}

/// The point the drawing tools would use at the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapHit {
    pub point: [f64; 3],
    pub kind: SnapKind,
    /// Held to a multiple of 45° from the previous point (Shift).
    pub constrained: bool,
}

/// A construction line through two points (drawn and snapped to as an
/// unbounded line, clipped to the model extents).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub a: [f64; 3],
    pub b: [f64; 3],
}

/// Which plane free points lie on in 3D windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorkPlaneMode {
    /// The grid level under the pointer (the level of the previous point while drawing).
    Auto,
    /// Horizontal plane at Z.
    XY(f64),
    /// Vertical plane at Y.
    XZ(f64),
    /// Vertical plane at X.
    YZ(f64),
    /// Plane through three points.
    Points([[f64; 3]; 3]),
    /// The plan or elevation plane of line `line` in direction `axis` (0 X
    /// or radius, 1 Y or angle, 2 Z) of grid system `system` (1 = the first
    /// further system, as [`crate::state::ViewPlane::SystemLine`]): a
    /// rotated grid's plan level or the vertical plane along one of its lines.
    Grid { system: u16, axis: u8, line: u16 },
}

/// What the next clicks in a model window pick points for.
#[derive(Debug, Clone, PartialEq)]
pub enum Picking {
    /// A guide line through two points.
    Guide(Vec<[f64; 3]>),
    /// The work plane through three points.
    WorkPlane(Vec<[f64; 3]>),
    /// Select › In plane by three points: the objects in their plane.
    SelectPlane(Vec<[f64; 3]>),
    /// Select › In plane by a polygon boundary: the objects in the
    /// polygon's plane that lie within it (the first corner again, Enter or
    /// right-click closes it).
    SelectPlanePolygon(Vec<[f64; 3]>),
    /// Tools › Measure.
    Measure(crate::dimensions::MeasureKind, Vec<[f64; 3]>),
    /// Draw › Dimension.
    Dimension(crate::dimensions::DimTool, Vec<[f64; 3]>),
    /// Define › Grid systems: the origin of a grid system at a joint (RFEM
    /// "origin at node"); the joint's position goes to `DrawingAids::picked_origin`.
    GridOrigin(Vec<[f64; 3]>),
}

impl Picking {
    /// The points picked so far.
    pub fn points(&self) -> &[[f64; 3]] {
        match self {
            Self::Guide(p) | Self::WorkPlane(p) | Self::SelectPlane(p) | Self::SelectPlanePolygon(p) | Self::Measure(_, p) | Self::Dimension(_, p) | Self::GridOrigin(p) => p,
        }
    }
}

/// Drawing aid settings and transient drawing input. The guide lines, work
/// plane and rounding are saved in the model file (`views::file`).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingAids {
    pub work_plane: WorkPlaneMode,
    /// Show the work plane in the active 3D window while drawing.
    pub show_work_plane: bool,
    /// Round free points (no snap) to `increment` in the work plane.
    pub round: bool,
    /// Rounding increment (m).
    pub increment: f64,
    pub guides: Vec<Guide>,
    pub picking: Option<Picking>,
    /// Length typed while drawing a frame (display units, may be a formula).
    pub typed: String,
    /// Unit direction from the previous point to the pointer while drawing a frame.
    pub direction: Option<[f64; 3]>,
    /// The snap under the pointer in the hovered window, if a drawing tool is active.
    pub last_hit: Option<SnapHit>,
    /// Text of the coordinate entry in the status bar.
    pub command: String,
    /// Coordinate system of the coordinate entry and the cursor position:
    /// 0 = global, k = grid system k (see `GridSystem::all`).
    pub csys: usize,
    /// The last measurement of Tools › Measure (not saved).
    pub measured: Option<crate::dimensions::Measurement>,
    /// A joint picked as a grid system's origin, for the grid window (not saved).
    pub picked_origin: Option<[f64; 3]>,
}

impl Default for DrawingAids {
    fn default() -> Self {
        Self {
            work_plane: WorkPlaneMode::Auto,
            show_work_plane: true,
            round: false,
            increment: 0.1,
            guides: Vec::new(),
            picking: None,
            typed: String::new(),
            direction: None,
            last_hit: None,
            command: String::new(),
            csys: 0,
            measured: None,
            picked_origin: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn close(a: DVec3, b: [f64; 3]) -> bool {
        (a - v3(b)).length() < 1e-9
    }

    #[test]
    fn intersection_of_segments() {
        let p = segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 4.0, 0.0), DVec3::new(0.0, 4.0, 0.0), DVec3::new(4.0, 0.0, 0.0), 1e-6);
        assert!(close(p.unwrap(), [2.0, 2.0, 0.0]));
        // T-junction at an end point.
        let p = segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(2.0, 0.0, 0.0), DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 1.0, 0.0), 1e-6);
        assert!(close(p.unwrap(), [2.0, 0.0, 0.0]));
        // Parallel, skew and non-overlapping segments do not meet.
        assert!(segment_intersection(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 0.0), 1e-6).is_none());
        assert!(segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0), DVec3::new(2.0, -1.0, 1.0), DVec3::new(2.0, 1.0, 1.0), 1e-6).is_none());
        assert!(segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0), DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 1.0, 0.0), 1e-6).is_none());
        // In space: a diagonal brace crossing a column.
        let p = segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(6.0, 0.0, 6.0), DVec3::new(3.0, 0.0, 0.0), DVec3::new(3.0, 0.0, 10.0), 1e-6);
        assert!(close(p.unwrap(), [3.0, 0.0, 3.0]));
    }

    #[test]
    fn perpendicular_foot_and_midpoint() {
        let foot = perpendicular_foot(DVec3::new(1.0, 3.0, 0.0), DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0));
        assert!(close(foot.unwrap(), [1.0, 0.0, 0.0]));
        let foot = perpendicular_foot(DVec3::new(0.0, 0.0, 0.0), DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.0, 2.0, 0.0));
        assert!(close(foot.unwrap(), [1.0, 1.0, 0.0]));
        assert!(perpendicular_foot(DVec3::new(9.0, 3.0, 0.0), DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)).is_none());
        assert!(close(midpoint(DVec3::new(0.0, 2.0, 4.0), DVec3::new(6.0, 2.0, 0.0)), [3.0, 2.0, 2.0]));
    }

    #[test]
    fn closest_point_to_the_pointer_ray() {
        let ray = Ray { origin: DVec3::new(1.5, 7.0, 10.0), dir: DVec3::new(0.0, 0.0, -1.0) };
        let p = closest_on_segment(&ray, DVec3::new(0.0, 7.0, 0.0), DVec3::new(6.0, 7.0, 0.0));
        assert!(close(p, [1.5, 7.0, 0.0]));
        // Clamped to the segment.
        let ray = Ray { origin: DVec3::new(9.0, 7.0, 10.0), dir: DVec3::new(0.0, 0.0, -1.0) };
        assert!(close(closest_on_segment(&ray, DVec3::new(0.0, 7.0, 0.0), DVec3::new(6.0, 7.0, 0.0)), [6.0, 7.0, 0.0]));
    }

    #[test]
    fn planes() {
        let xy = Plane::axis_aligned(2, 3.5);
        let ray = Ray { origin: DVec3::new(1.0, 2.0, 10.0), dir: DVec3::new(0.0, 0.6, -0.8) };
        let p = xy.intersect(&ray, true).unwrap();
        assert!((p.z - 3.5).abs() < 1e-12 && (p.y - (2.0 + 6.5 * 0.75)).abs() < 1e-9);
        assert!(xy.intersect(&Ray { origin: DVec3::ZERO, dir: DVec3::X }, false).is_none());
        assert!(close(xy.round(DVec3::new(1.26, -0.74, 3.5), 0.5), [1.5, -0.5, 3.5]));
        let xz = Plane::axis_aligned(1, 2.0);
        assert!(close(xz.point(3.0, 4.0), [3.0, 2.0, 4.0]));
        // Through three points: a sloping roof plane.
        let roof = Plane::through([[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [0.0, 4.0, 5.0]]).unwrap();
        assert!(roof.normal().dot(DVec3::new(0.0, 4.0, 2.0)).abs() < 1e-12);
        assert!(Plane::through([[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]).is_none());
        let p = roof.intersect(&Ray { origin: DVec3::new(3.0, 2.0, 20.0), dir: -DVec3::Z }, true).unwrap();
        assert!(close(p, [3.0, 2.0, 4.0]));
    }

    #[test]
    fn angle_constraint() {
        let xy = Plane::axis_aligned(2, 0.0);
        let from = DVec3::ZERO;
        assert!(close(constrain_direction(&xy, from, DVec3::new(4.0, 0.3, 0.0), 45.0), [4.0, 0.0, 0.0]));
        assert!(close(constrain_direction(&xy, from, DVec3::new(0.2, 3.0, 0.0), 45.0), [0.0, 3.0, 0.0]));
        assert!(close(constrain_direction(&xy, from, DVec3::new(2.0, 2.2, 0.0), 45.0), [2.1, 2.1, 0.0]));
        assert!(close(constrain_direction(&xy, from, DVec3::new(-3.0, -0.2, 0.0), 45.0), [-3.0, 0.0, 0.0]));
        assert!((plane_angle(&xy, from, DVec3::new(1.0, 1.0, 0.0)) - 45.0).abs() < 1e-12);
        let xz = Plane::axis_aligned(1, 0.0);
        assert!((plane_angle(&xz, from, DVec3::new(0.0, 0.0, 2.0)) - 90.0).abs() < 1e-12);
    }

    #[test]
    fn clipping_and_buckets() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
        let (a, b) = clip_segment(pos2(-50.0, 50.0), pos2(150.0, 50.0), r).unwrap();
        assert_eq!((a, b), (pos2(0.0, 50.0), pos2(100.0, 50.0)));
        assert!(clip_segment(pos2(-50.0, -10.0), pos2(150.0, -10.0), r).is_none());

        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(640.0, 480.0));
        let mut cells = ScreenBuckets::new(area);
        // A long diagonal and many short segments far away.
        cells.insert_segment(0, pos2(0.0, 0.0), pos2(640.0, 480.0));
        for k in 1..500u32 {
            let x = 400.0 + (k % 20) as f32 * 10.0;
            cells.insert_segment(k, pos2(x, 10.0), pos2(x + 5.0, 12.0));
        }
        cells.insert_point(1000, pos2(321.0, 239.0));
        let mut out = Vec::new();
        cells.near(pos2(330.0, 250.0), &mut out);
        assert!(out.contains(&0) && out.contains(&1000));
        assert!(out.len() <= 3, "{out:?}");
        // Any point within the snap radius of a segment finds it.
        for k in 0..200 {
            let t = k as f32 / 200.0;
            let on = pos2(640.0 * t, 480.0 * t);
            cells.near(on + vec2(SNAP_PIXELS * 0.7, -SNAP_PIXELS * 0.7), &mut out);
            assert!(out.contains(&0), "missed at t = {t}");
        }
    }

    fn plan_state() -> State {
        let mut s = State::new(keystone_core::templates::portal_frame_2d(2, 6.0, 1, 4.0));
        s.view = ViewPlane::ElevationXZ(0);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        if let Some((yaw, pitch)) = s.view.camera_angles(&s.model.grid) {
            s.camera.set_view(yaw, pitch);
        }
        s.camera.fit(rect, &[[-1.0, 0.0, -1.0], [13.0, 0.0, 5.0]]);
        s
    }

    #[test]
    fn locate_snaps_by_kind() {
        let mut s = plan_state();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let mut cache = SnapCache::default();
        s.snap = SnapOptions { joints: true, grid: true, ends_mid: true, intersections: true, perpendicular: true, on_line: true, area_mid: true, guides: true, background: true };
        s.tool = Tool::DrawFrame;
        let at = |s: &State, p: [f64; 3]| s.camera.project(rect, p);
        // The beam from (0,0,4) to (6,0,4): midpoint.
        let hit = locate(&s, &mut cache, rect, at(&s, [3.0, 0.0, 4.0]) + vec2(3.0, 2.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Midpoint);
        assert!(close(v3(hit.point), [3.0, 0.0, 4.0]));
        // A joint beats the grid point at the same place.
        let hit = locate(&s, &mut cache, rect, at(&s, [6.0, 0.0, 4.0]), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Joint);
        // On the beam away from special points.
        let hit = locate(&s, &mut cache, rect, at(&s, [1.3, 0.0, 4.0]) + vec2(0.0, 3.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::OnLine);
        assert!((hit.point[0] - 1.3).abs() < 0.05 && (hit.point[2] - 4.0).abs() < 1e-9);
        // Free point in the view plane, rounded.
        s.aids.round = true;
        s.aids.increment = 0.5;
        let hit = locate(&s, &mut cache, rect, at(&s, [2.3, 0.0, 1.9]), false).unwrap();
        assert_eq!(hit.kind, SnapKind::WorkPlane);
        assert!(close(v3(hit.point), [2.5, 0.0, 2.0]));
        // Perpendicular foot from a previous point onto the beam.
        s.draw_from = Some([1.0, 0.0, 1.5]);
        s.aids.round = false;
        let hit = locate(&s, &mut cache, rect, at(&s, [1.0, 0.0, 4.0]) + vec2(2.0, 0.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Perpendicular);
        assert!(close(v3(hit.point), [1.0, 0.0, 4.0]));
        // Shift holds the direction to 0/45/90 degrees.
        let hit = locate(&s, &mut cache, rect, at(&s, [3.0, 0.0, 1.8]), true).unwrap();
        assert!(hit.constrained);
        assert!((hit.point[2] - 1.5).abs() < 1e-9, "{:?}", hit.point);
        // A guide line crossing the beam gives an intersection.
        s.draw_from = None;
        s.aids.guides.push(Guide { a: [4.5, 0.0, 0.0], b: [4.5, 0.0, 1.0] });
        let hit = locate(&s, &mut cache, rect, at(&s, [4.5, 0.0, 4.0]) + vec2(2.0, -2.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Intersection);
        assert!(close(v3(hit.point), [4.5, 0.0, 4.0]));
        let hit = locate(&s, &mut cache, rect, at(&s, [4.5, 0.0, 2.2]) + vec2(3.0, 0.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::OnGuide);
        // Toggles are honoured.
        s.snap.on_line = false;
        s.snap.guides = false;
        let hit = locate(&s, &mut cache, rect, at(&s, [1.3, 0.0, 4.0]) + vec2(0.0, 3.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::WorkPlane);
    }

    #[test]
    fn coordinate_entry() {
        let mut s = plan_state();
        s.model.parameters.insert("span".into(), 6.0);
        assert_eq!(parse_point(&s, "1, 0, span/2").unwrap(), [1.0, 0.0, 3.0]);
        assert_eq!(parse_point(&s, "2, 3").unwrap(), [2.0, 0.0, 3.0]);
        assert!(parse_point(&s, "@1, 0, 0").is_err());
        s.tool = Tool::DrawFrame;
        s.draw_from = Some([1.0, 0.0, 1.0]);
        assert_eq!(parse_point(&s, "@1, 0, 2").unwrap(), [2.0, 0.0, 3.0]);
        assert!(parse_point(&s, "1, x").is_err());
    }

    #[test]
    fn index_scales_to_50k_frames() {
        // A 40 x 40 bay, 10 storey space frame (49 610 frames), built directly.
        use keystone_core::{Frame, Joint};
        let mut m = keystone_core::templates::blank(40, 5.0, 40, 5.0, 10, 3.5);
        let section = m.sections.first_id().unwrap();
        let n = 41;
        let mut ids = Vec::new();
        for k in 0..=10 {
            for j in 0..n {
                for i in 0..n {
                    let name = (ids.len() + 1).to_string();
                    ids.push(m.joints.insert(Joint::new(name, [i as f64 * 5.0, j as f64 * 5.0, k as f64 * 3.5])));
                }
            }
        }
        let at = |i: usize, j: usize, k: usize| ids[(k * n + j) * n + i];
        let mut pairs = Vec::new();
        for k in 0..=10 {
            for j in 0..n {
                for i in 0..n {
                    if k > 0 {
                        pairs.push((at(i, j, k - 1), at(i, j, k)));
                        if i + 1 < n {
                            pairs.push((at(i, j, k), at(i + 1, j, k)));
                        }
                        if j + 1 < n {
                            pairs.push((at(i, j, k), at(i, j + 1, k)));
                        }
                    }
                }
            }
        }
        for (k, (joint_i, joint_j)) in pairs.into_iter().enumerate() {
            let f = Frame::new((k + 1).to_string(), joint_i, joint_j, section);
            m.frames.insert(f);
        }
        let mut s = State::new(m);
        assert!(s.model.frames.len() > 49_000, "{}", s.model.frames.len());
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        let pts: Vec<[f64; 3]> = s.model.joints.values().map(|j| j.position).collect();
        s.camera.fit(rect, &pts);
        s.tool = Tool::DrawFrame;
        s.snap.intersections = true;
        s.snap.ends_mid = true;
        let mut cache = SnapCache::default();
        let start = std::time::Instant::now();
        for k in 0..200 {
            let h = pos2(100.0 + (k * 5) as f32, 400.0 + (k % 7) as f32);
            let _ = locate(&s, &mut cache, rect, h, false);
        }
        assert_eq!(cache.builds, 1, "the index is rebuilt only when the view changes");
        eprintln!("50k frames: build + 200 queries in {:?}", start.elapsed());
    }
}
