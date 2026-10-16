//! Quick draw on the grid: frames on grid line segments, braces, secondary
//! beams and areas in grid cells (SAP2000's Quick Draw commands).
//!
//! A [`GridPlane`] is a plan (normal Z) or an elevation (normal X or Y) at a
//! grid line. Its in-plane axes are `u` and `v`: X and Y in plan, X and Z in
//! an XZ elevation, Y and Z in a YZ elevation. A cell's corners are listed
//! counter-clockwise in (u, v): [u0v0, u1v0, u1v1, u0v1], so in an elevation
//! the first two are the bottom corners.
//!
//! The drawing functions reuse joints that exist at a point and never add a
//! frame or area that already exists between the same joints. Joints placed
//! on existing frames (the midpoint joints of V braces, the ends of secondary
//! beams) do not split them: the analysis connects them by frame meshing
//! (`AnalysisOptions::auto_mesh_frames`).

use super::*;
use crate::model::{GridSystem, Releases};

/// A plane of the grid: `axis` is its normal (0 = X, 1 = Y, 2 = Z) and
/// `level` the coordinate along it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPlane {
    pub axis: usize,
    pub level: f64,
}

impl GridPlane {
    /// The in-plane axes (u, v).
    pub fn axes(&self) -> (usize, usize) {
        match self.axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        }
    }

    /// The 3D point at (u, v) in this plane.
    pub fn point(&self, u: f64, v: f64) -> V3 {
        let (a, b) = self.axes();
        let mut p = [0.0; 3];
        p[self.axis] = self.level;
        p[a] = u;
        p[b] = v;
        p
    }

    fn lines<'g>(&self, grid: &'g GridSystem) -> (&'g [f64], &'g [f64]) {
        let pick = |k: usize| match k {
            0 => grid.x.as_slice(),
            1 => grid.y.as_slice(),
            _ => grid.z.as_slice(),
        };
        let (a, b) = self.axes();
        (pick(a), pick(b))
    }
}

/// Sorted, de-duplicated grid coordinates.
fn sorted(v: &[f64]) -> Vec<f64> {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    s.dedup();
    s
}

/// The interval [lo, hi] of consecutive values of `lines` that contains `x`.
fn bracket(lines: &[f64], x: f64) -> Option<(f64, f64)> {
    lines.windows(2).find(|w| x >= w[0] && x <= w[1]).map(|w| (w[0], w[1]))
}

/// The grid line segment nearest to `p` (a point of `plane`) between two
/// neighbouring grid intersections, when it is within `reach`.
pub fn grid_segment_near(grid: &GridSystem, plane: GridPlane, p: V3, reach: f64) -> Option<(V3, V3)> {
    let (a, b) = plane.axes();
    let (us, vs) = plane.lines(grid);
    let (us, vs) = (sorted(us), sorted(vs));
    let (u, v) = (p[a], p[b]);
    let mut best: Option<(f64, V3, V3)> = None;
    // Lines u = const run along v; lines v = const run along u.
    for &ul in &us {
        if let Some((v0, v1)) = bracket(&vs, v) {
            let d = (u - ul).abs();
            if d <= reach && best.is_none_or(|(bd, ..)| d < bd) {
                best = Some((d, plane.point(ul, v0), plane.point(ul, v1)));
            }
        }
    }
    for &vl in &vs {
        if let Some((u0, u1)) = bracket(&us, u) {
            let d = (v - vl).abs();
            if d <= reach && best.is_none_or(|(bd, ..)| d < bd) {
                best = Some((d, plane.point(u0, vl), plane.point(u1, vl)));
            }
        }
    }
    best.map(|(_, s, e)| (s, e))
}

/// The grid cell of `plane` that contains `p`, corners counter-clockwise in
/// (u, v) starting at the smallest u and v.
pub fn grid_cell_at(grid: &GridSystem, plane: GridPlane, p: V3) -> Option<[V3; 4]> {
    let (a, b) = plane.axes();
    let (us, vs) = plane.lines(grid);
    let (u0, u1) = bracket(&sorted(us), p[a])?;
    let (v0, v1) = bracket(&sorted(vs), p[b])?;
    Some([plane.point(u0, v0), plane.point(u1, v0), plane.point(u1, v1), plane.point(u0, v1)])
}

/// Adds a frame from `a` to `b` unless one exists between those joints.
pub fn quick_frame(model: &mut Model, a: V3, b: V3, section: SectionId, releases: Releases) -> Option<FrameId> {
    let tol = model.merge_tolerance();
    if distance(a, b) <= tol {
        return None;
    }
    let i = model.joint_at_or_add(a, tol);
    let j = model.joint_at_or_add(b, tol);
    if model.frame_between(i, j).is_some() {
        return None;
    }
    let f = model.add_frame(i, j, section);
    model.frames[f].releases = releases;
    Some(f)
}

/// Adds an area on `corners` unless one exists on the same joints.
pub fn quick_area(model: &mut Model, corners: &[V3], section: ShellSectionId) -> Option<AreaId> {
    let tol = model.merge_tolerance();
    if polygon_area(corners) <= tol * tol {
        return None;
    }
    let joints: Vec<JointId> = corners.iter().map(|&p| model.joint_at_or_add(p, tol)).collect();
    let key: BTreeSet<JointId> = joints.iter().copied().collect();
    if key.len() != joints.len() || model.areas.values().any(|x| x.joints.iter().copied().collect::<BTreeSet<_>>() == key) {
        return None;
    }
    Some(model.add_area(joints, section))
}

/// Brace layouts for [`quick_braces`], in a cell [bottom-left, bottom-right,
/// top-right, top-left] (bottom = smaller v).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BraceKind {
    /// Both diagonals (not connected where they cross).
    #[default]
    X,
    /// Two braces from the top corners down to the middle of the bottom edge.
    V,
    /// Two braces from the bottom corners up to the middle of the top edge
    /// (a chevron).
    InvertedV,
    /// One diagonal from bottom left to top right.
    DiagonalUp,
    /// One diagonal from top left to bottom right.
    DiagonalDown,
}

impl BraceKind {
    pub const ALL: [BraceKind; 5] = [Self::X, Self::V, Self::InvertedV, Self::DiagonalUp, Self::DiagonalDown];

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::V => "V",
            Self::InvertedV => "Inverted V (chevron)",
            Self::DiagonalUp => "Single diagonal /",
            Self::DiagonalDown => "Single diagonal \\",
        }
    }
}

/// Draws braces of `kind` in a cell. Braces get `releases` (pinned ends are
/// usual). Returns the frames added.
pub fn quick_braces(model: &mut Model, cell: &[V3; 4], kind: BraceKind, section: SectionId, releases: Releases) -> Vec<FrameId> {
    let [bl, br, tr, tl] = *cell;
    let pairs: Vec<(V3, V3)> = match kind {
        BraceKind::X => vec![(bl, tr), (br, tl)],
        BraceKind::V => {
            let m = lerp(bl, br, 0.5);
            vec![(tl, m), (tr, m)]
        }
        BraceKind::InvertedV => {
            let m = lerp(tl, tr, 0.5);
            vec![(bl, m), (br, m)]
        }
        BraceKind::DiagonalUp => vec![(bl, tr)],
        BraceKind::DiagonalDown => vec![(tl, br)],
    };
    pairs.into_iter().filter_map(|(a, b)| quick_frame(model, a, b, section, releases)).collect()
}

/// Draws `count` secondary beams in a cell, parallel to its u edges
/// (`along_u`) or its v edges, equally spaced, each running from one edge of
/// the cell to the opposite one (where it frames into the girders on those
/// edges). Returns the frames added.
pub fn quick_secondary_beams(
    model: &mut Model,
    cell: &[V3; 4],
    count: usize,
    along_u: bool,
    section: SectionId,
    releases: Releases,
) -> Vec<FrameId> {
    let [c0, c1, c2, c3] = *cell;
    let n = count + 1;
    (1..n)
        .filter_map(|k| {
            let t = k as f64 / n as f64;
            let (a, b) = if along_u { (lerp(c0, c3, t), lerp(c1, c2, t)) } else { (lerp(c0, c1, t), lerp(c3, c2, t)) };
            quick_frame(model, a, b, section, releases)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> GridSystem {
        GridSystem { x: vec![0.0, 6.0, 12.0], y: vec![0.0, 8.0], z: vec![0.0, 4.0, 7.5], ..Default::default() }
    }

    #[test]
    fn segments_and_cells() {
        let g = grid();
        let plan = GridPlane { axis: 2, level: 4.0 };
        // Near grid line y = 0 between x = 6 and 12.
        let (a, b) = grid_segment_near(&g, plan, [9.0, 0.3, 4.0], 0.5).unwrap();
        assert_eq!((a, b), ([6.0, 0.0, 4.0], [12.0, 0.0, 4.0]));
        // Near x = 6 along y.
        let (a, b) = grid_segment_near(&g, plan, [5.8, 3.0, 4.0], 0.5).unwrap();
        assert_eq!((a, b), ([6.0, 0.0, 4.0], [6.0, 8.0, 4.0]));
        assert!(grid_segment_near(&g, plan, [3.0, 4.0, 4.0], 0.5).is_none());
        let cell = grid_cell_at(&g, plan, [7.0, 1.0, 4.0]).unwrap();
        assert_eq!(cell, [[6.0, 0.0, 4.0], [12.0, 0.0, 4.0], [12.0, 8.0, 4.0], [6.0, 8.0, 4.0]]);
        // An XZ elevation at y = 8: u = X, v = Z.
        let elev = GridPlane { axis: 1, level: 8.0 };
        let cell = grid_cell_at(&g, elev, [1.0, 8.0, 5.0]).unwrap();
        assert_eq!(cell[0], [0.0, 8.0, 4.0]);
        assert_eq!(cell[2], [6.0, 8.0, 7.5]);
        assert!(grid_cell_at(&g, elev, [13.0, 8.0, 5.0]).is_none());
    }
}
