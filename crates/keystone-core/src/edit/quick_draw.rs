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
use crate::model::{GridDef, GridKind, GridSystem, Releases};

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

/// A plane of grid lines with any in-plane axes: points `origin + u·a + v·b`,
/// grid lines `a = us[k]` (running along `v`) and `b = vs[k]` (along `u`).
/// The global grid's plans and elevations, and those of a rotated or
/// cylindrical grid system (its plan levels drawn along its own X and Y, the
/// vertical planes along its straight lines), so quick draw works the same
/// in all of them and in 3D windows on such a work plane.
#[derive(Debug, Clone, PartialEq)]
pub struct LinePlane {
    pub origin: V3,
    pub u: V3,
    pub v: V3,
    pub us: Vec<f64>,
    pub vs: Vec<f64>,
}

impl LinePlane {
    /// A plan or elevation of the global grid.
    pub fn global(grid: &GridSystem, plane: GridPlane) -> Self {
        let (a, b) = plane.axes();
        let unit = |k: usize| std::array::from_fn(|c| if c == k { 1.0 } else { 0.0 });
        let (us, vs) = plane.lines(grid);
        Self { origin: plane.point(0.0, 0.0), u: unit(a), v: unit(b), us: sorted(us), vs: sorted(vs) }
    }

    /// The plane of line `k` in direction `axis` of a further grid system:
    /// a plan level (Z line; Cartesian systems only: a cylindrical plan has
    /// no rectangular cells; an inclined system's levels are inclined), or the plane along an X or Y line (vertical unless the system is inclined) or
    /// a radial line (its cells are bounded by the lines crossing it and the
    /// levels). `None` for circles and missing lines.
    pub fn system(def: &GridDef, axis: usize, k: usize) -> Option<Self> {
        let ord = def.lines.get(axis)?.get(k)?.ordinate;
        let visible = |a: usize| sorted(&def.lines[a].iter().filter(|l| l.visible).map(|l| l.ordinate).collect::<Vec<_>>());
        // Up in the vertical planes: the system's Z (global Z unless inclined).
        let up = def.z_dir();
        match (def.kind, axis) {
            (GridKind::Cartesian, 2) => {
                Some(Self { origin: def.cartesian_to_global([0.0, 0.0, ord]), u: def.x_dir(), v: def.y_dir(), us: visible(0), vs: visible(1) })
            }
            (GridKind::Cartesian, 0) => Some(Self { origin: def.cartesian_to_global([ord, 0.0, 0.0]), u: def.y_dir(), v: up, us: visible(1), vs: visible(2) }),
            (GridKind::Cartesian, _) => Some(Self { origin: def.cartesian_to_global([0.0, ord, 0.0]), u: def.x_dir(), v: up, us: visible(0), vs: visible(2) }),
            (GridKind::Cylindrical, 1) => {
                let t = (ord + def.rotation).to_radians();
                Some(Self { origin: def.origin, u: [t.cos(), t.sin(), 0.0], v: up, us: visible(0), vs: visible(2) })
            }
            _ => None,
        }
    }

    /// The 3D point at (a, b).
    pub fn point(&self, a: f64, b: f64) -> V3 {
        add(self.origin, add(scale(self.u, a), scale(self.v, b)))
    }

    /// In-plane coordinates of `p`.
    pub fn coords(&self, p: V3) -> (f64, f64) {
        let d = sub(p, self.origin);
        (dot(d, self.u), dot(d, self.v))
    }

    /// Unit normal (u × v).
    pub fn normal(&self) -> V3 {
        unit(cross(self.u, self.v))
    }

    /// The grid line segment nearest to `p` between two neighbouring
    /// intersections, when it is within `reach`.
    pub fn segment_near(&self, p: V3, reach: f64) -> Option<(V3, V3)> {
        let (a, b) = self.coords(p);
        let mut best: Option<(f64, V3, V3)> = None;
        for &ul in &self.us {
            if let Some((v0, v1)) = bracket(&self.vs, b) {
                let d = (a - ul).abs();
                if d <= reach && best.is_none_or(|(bd, ..)| d < bd) {
                    best = Some((d, self.point(ul, v0), self.point(ul, v1)));
                }
            }
        }
        for &vl in &self.vs {
            if let Some((u0, u1)) = bracket(&self.us, a) {
                let d = (b - vl).abs();
                if d <= reach && best.is_none_or(|(bd, ..)| d < bd) {
                    best = Some((d, self.point(u0, vl), self.point(u1, vl)));
                }
            }
        }
        best.map(|(_, s, e)| (s, e))
    }

    /// The grid cell containing `p`, corners counter-clockwise in (u, v)
    /// from the smallest u and v (in an elevation the first two are the
    /// bottom corners).
    pub fn cell_at(&self, p: V3) -> Option<[V3; 4]> {
        let (a, b) = self.coords(p);
        let (u0, u1) = bracket(&self.us, a)?;
        let (v0, v1) = bracket(&self.vs, b)?;
        Some([self.point(u0, v0), self.point(u1, v0), self.point(u1, v1), self.point(u0, v1)])
    }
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

    #[test]
    fn rotated_and_cylindrical_systems_give_their_own_planes() {
        let mut def = GridDef::cartesian("R", &[0.0, 6.0], &[0.0, 4.0], &[0.0, 3.0]);
        def.origin = [10.0, 0.0, 1.0];
        def.rotation = 30.0;
        let close = |a: V3, b: V3| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9);
        // The plan at level Z = 3 (global 4): cells along the rotated axes.
        let plan = LinePlane::system(&def, 2, 1).unwrap();
        let inside = def.cartesian_to_global([1.0, 1.0, 3.0]);
        let cell = plan.cell_at(inside).unwrap();
        assert!(close(cell[1], def.cartesian_to_global([6.0, 0.0, 3.0])) && close(cell[2], def.cartesian_to_global([6.0, 4.0, 3.0])), "{cell:?}");
        // Near the system's line x = 6: the segment between y = 0 and 4.
        let (a, b) = plan.segment_near(def.cartesian_to_global([5.9, 2.0, 3.0]), 0.5).unwrap();
        assert!(close(a, def.cartesian_to_global([6.0, 0.0, 3.0])) && close(b, def.cartesian_to_global([6.0, 4.0, 3.0])));
        // The elevation along its Y line y = 4: along local X and up.
        let elev = LinePlane::system(&def, 1, 1).unwrap();
        let cell = elev.cell_at(def.cartesian_to_global([2.0, 4.0, 1.0])).unwrap();
        assert!(close(cell[0], def.cartesian_to_global([0.0, 4.0, 0.0])) && close(cell[2], def.cartesian_to_global([6.0, 4.0, 3.0])));
        // A radial line of a cylindrical system: radii by levels.
        let cyl = GridDef::cylindrical("C", &[5.0, 8.0], &[0.0, 90.0], &[0.0, 3.5]);
        let radial = LinePlane::system(&cyl, 1, 1).unwrap();
        let cell = radial.cell_at([0.0, 6.0, 1.0]).unwrap();
        assert!(close(cell[0], [0.0, 5.0, 0.0]) && close(cell[2], [0.0, 8.0, 3.5]), "{cell:?}");
        // Circles and cylindrical plans have no rectangular cells.
        assert!(LinePlane::system(&cyl, 0, 0).is_none() && LinePlane::system(&cyl, 2, 0).is_none());
        // The global grid through the same type agrees with the old functions.
        let g = grid();
        let gp = GridPlane { axis: 1, level: 8.0 };
        let lp = LinePlane::global(&g, gp);
        assert_eq!(lp.cell_at([1.0, 8.0, 5.0]), grid_cell_at(&g, gp, [1.0, 8.0, 5.0]));
        assert_eq!(lp.segment_near([5.8, 8.0, 2.0], 0.5), grid_segment_near(&g, gp, [5.8, 8.0, 2.0], 0.5));
    }
}
