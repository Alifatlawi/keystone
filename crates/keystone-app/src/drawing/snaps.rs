//! Snapping: the screen bucket index and the snap candidates of a model window.

use super::*;

/// Item ids bucketed by screen cell, so the candidates near the pointer are
/// found without looking at every object.
#[derive(Default)]
pub struct ScreenBuckets {
    origin: Pos2,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl ScreenBuckets {
    pub fn new(area: Rect) -> Self {
        let cols = (area.width() / CELL).ceil().max(1.0) as usize;
        let rows = (area.height() / CELL).ceil().max(1.0) as usize;
        Self { origin: area.min, cols, rows, cells: vec![Vec::new(); cols * rows] }
    }

    fn cell(&self, p: Pos2) -> Option<(usize, usize)> {
        let (x, y) = ((p.x - self.origin.x) / CELL, (p.y - self.origin.y) / CELL);
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.cols && (y as usize) < self.rows).then_some((x as usize, y as usize))
    }

    pub fn insert_point(&mut self, id: u32, p: Pos2) {
        if let Some((x, y)) = self.cell(p) {
            self.cells[y * self.cols + x].push(id);
        }
    }

    /// Adds a segment to every cell it passes through (sampled at half a cell,
    /// which the 3 x 3 query neighbourhood covers).
    pub fn insert_segment(&mut self, id: u32, a: Pos2, b: Pos2) {
        let n = ((b - a).length() / (CELL * 0.5)).ceil().max(1.0) as usize;
        let mut last = usize::MAX;
        for k in 0..=n {
            if let Some((x, y)) = self.cell(a + (b - a) * (k as f32 / n as f32)) {
                let c = y * self.cols + x;
                if c != last {
                    last = c;
                    if self.cells[c].last() != Some(&id) {
                        self.cells[c].push(id);
                    }
                }
            }
        }
    }

    /// Ids in the cell of `p` and its neighbours (sorted, without duplicates).
    pub fn near(&self, p: Pos2, out: &mut Vec<u32>) {
        out.clear();
        let (x, y) = ((p.x - self.origin.x) / CELL, (p.y - self.origin.y) / CELL);
        let (cx, cy) = (x.floor() as i64, y.floor() as i64);
        for j in cy - 1..=cy + 1 {
            for i in cx - 1..=cx + 1 {
                if i >= 0 && j >= 0 && (i as usize) < self.cols && (j as usize) < self.rows {
                    out.extend_from_slice(&self.cells[j as usize * self.cols + i as usize]);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

// ---- snap index -------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegKind {
    Frame,
    Grid,
    Guide,
    Background,
}

struct Seg {
    a: DVec3,
    b: DVec3,
    sa: Pos2,
    sb: Pos2,
    kind: SegKind,
}

struct Pt {
    p: DVec3,
    s: Pos2,
    kind: SnapKind,
}

#[derive(Clone, PartialEq)]
struct CacheKey {
    model_rev: u64,
    view: ViewPlane,
    camera: crate::viewport::camera::Camera,
    rect: Rect,
    snap: SnapOptions,
    guides: Vec<Guide>,
    background: u64,
}

/// Snap candidates of one model window, rebuilt when the model, the view,
/// the camera, the snap options or the guide lines change.
#[derive(Default)]
pub struct SnapCache {
    key: Option<CacheKey>,
    segs: Vec<Seg>,
    pts: Vec<Pt>,
    seg_cells: ScreenBuckets,
    pt_cells: ScreenBuckets,
    /// Number of rebuilds (for tests).
    pub builds: u64,
}

/// Lowest and highest corner of the model and its grid.
pub(crate) fn scene_box(state: &State) -> (DVec3, DVec3) {
    let (lo, hi) = state.model.bounds();
    (v3(lo), v3(hi))
}

/// Length by which guide lines extend beyond the model.
pub(crate) fn guide_reach(state: &State) -> f64 {
    let (lo, hi) = scene_box(state);
    (hi - lo).length().max(1.0) * 0.6
}

/// The drawn (clipped) extent of a guide line.
pub fn guide_extent(g: &Guide, reach: f64, (lo, hi): (DVec3, DVec3)) -> Option<(DVec3, DVec3)> {
    let (a, b) = (v3(g.a), v3(g.b));
    let dir = (b - a).try_normalize()?;
    // Centre the drawn piece on the model box, measured along the guide.
    let centre = midpoint(lo, hi);
    let t = (centre - a).dot(dir);
    let half = (hi - lo).length() * 0.5 + reach;
    Some((a + dir * (t - half), a + dir * (t + half)))
}

/// Guide lines shown in the current view (in plan and elevation, the ones in its plane).
pub(crate) fn visible_guides(state: &State) -> impl Iterator<Item = &Guide> {
    let tol = state.model.merge_tolerance().max(1e-6);
    let (grid, view) = (&state.model.grid, state.view);
    state.aids.guides.iter().filter(move |g| view.contains(grid, g.a, tol) && view.contains(grid, g.b, tol))
}

impl SnapCache {
    pub(crate) fn ensure(&mut self, state: &State, rect: Rect) {
        let key = CacheKey {
            model_rev: state.model_rev,
            view: state.view,
            camera: state.camera,
            rect,
            snap: state.snap,
            guides: state.aids.guides.clone(),
            background: state.backgrounds.rev(),
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.build(state, rect);
        self.key = Some(key);
        self.builds += 1;
    }

    fn build(&mut self, state: &State, rect: Rect) {
        let area = rect.expand(SNAP_PIXELS);
        self.segs.clear();
        self.pts.clear();
        self.seg_cells = ScreenBuckets::new(area);
        self.pt_cells = ScreenBuckets::new(area);
        let cam = state.camera;
        let model = &state.model;
        let tol = model.merge_tolerance();
        let (grid, view) = (&model.grid, state.view);
        let inside = |p: [f64; 3]| view.contains(grid, p, tol);
        let near = cam.near_depth(rect);
        let snap = state.snap;

        let add_pt = |pts: &mut Vec<Pt>, cells: &mut ScreenBuckets, p: [f64; 3], kind: SnapKind| {
            if cam.depth(rect, p) < near {
                return;
            }
            if let Some(s) = cam.project_checked(rect, p).filter(|s| area.contains(*s)) {
                cells.insert_point(pts.len() as u32, s);
                pts.push(Pt { p: v3(p), s, kind });
            }
        };
        let add_seg = |segs: &mut Vec<Seg>, cells: &mut ScreenBuckets, a: [f64; 3], b: [f64; 3], kind: SegKind| {
            let Some((sa, sb)) = cam.project_segment(rect, a, b) else { return };
            if let Some((ca, cb)) = clip_segment(sa, sb, area) {
                cells.insert_segment(segs.len() as u32, ca, cb);
                segs.push(Seg { a: v3(a), b: v3(b), sa, sb, kind });
            }
        };

        if snap.joints {
            for j in model.joints.values() {
                if inside(j.position) {
                    add_pt(&mut self.pts, &mut self.pt_cells, j.position, SnapKind::Joint);
                }
            }
        }
        if snap.grid {
            for p in crate::viewport::grid_points(state) {
                add_pt(&mut self.pts, &mut self.pt_cells, p, SnapKind::Grid);
            }
        }
        let frame_segments = snap.intersections || snap.perpendicular || snap.on_line || snap.guides;
        if snap.ends_mid || frame_segments {
            for id in model.frames.ids() {
                let (a, b) = model.frame_endpoints(id);
                if !(inside(a) && inside(b)) {
                    continue;
                }
                // A curved frame: its ends, the middle of the arc and its segments.
                if model.frame_is_curved(id) {
                    let pts = model.frame_points(id);
                    if !pts.iter().all(|p| inside(*p)) {
                        continue;
                    }
                    if snap.ends_mid {
                        add_pt(&mut self.pts, &mut self.pt_cells, a, SnapKind::End);
                        add_pt(&mut self.pts, &mut self.pt_cells, b, SnapKind::End);
                        let mid = model.frame_point_at(id, 0.5 * model.frame_length(id)).0;
                        add_pt(&mut self.pts, &mut self.pt_cells, mid, SnapKind::Midpoint);
                    }
                    if frame_segments {
                        for w in pts.windows(2) {
                            add_seg(&mut self.segs, &mut self.seg_cells, w[0], w[1], SegKind::Frame);
                        }
                    }
                    continue;
                }
                if snap.ends_mid {
                    add_pt(&mut self.pts, &mut self.pt_cells, a, SnapKind::End);
                    add_pt(&mut self.pts, &mut self.pt_cells, b, SnapKind::End);
                    add_pt(&mut self.pts, &mut self.pt_cells, midpoint(v3(a), v3(b)).to_array(), SnapKind::Midpoint);
                }
                if frame_segments {
                    add_seg(&mut self.segs, &mut self.seg_cells, a, b, SegKind::Frame);
                }
            }
        }
        if snap.area_mid {
            for id in model.areas.ids() {
                let pts = model.area_points(id);
                if pts.len() < 3 || !pts.iter().all(|p| inside(*p)) {
                    continue;
                }
                for k in 0..pts.len() {
                    let m = midpoint(v3(pts[k]), v3(pts[(k + 1) % pts.len()]));
                    add_pt(&mut self.pts, &mut self.pt_cells, m.to_array(), SnapKind::EdgeMidpoint);
                }
            }
        }
        if snap.intersections || snap.guides {
            for line in crate::viewport::grid_lines(state) {
                add_seg(&mut self.segs, &mut self.seg_cells, line.a, line.b, SegKind::Grid);
            }
        }
        if snap.background {
            let btol = tol.max(1e-6);
            for (layer, level, prep) in state.backgrounds.shown(view, grid, btol) {
                if !layer.snap {
                    continue;
                }
                let plane = layer.placement.plane;
                for (p, kind) in &prep.points {
                    let kind = match kind {
                        crate::background::BgSnap::End => SnapKind::BackgroundEnd,
                        crate::background::BgSnap::Mid => SnapKind::BackgroundMid,
                        crate::background::BgSnap::Centre => SnapKind::BackgroundCentre,
                    };
                    add_pt(&mut self.pts, &mut self.pt_cells, plane.world(*p, level), kind);
                }
                for s in prep.segs.iter().filter(|s| s.straight) {
                    add_seg(&mut self.segs, &mut self.seg_cells, plane.world(s.a, level), plane.world(s.b, level), SegKind::Background);
                }
            }
        }
        if snap.guides {
            let (reach, bounds) = (guide_reach(state), scene_box(state));
            for g in visible_guides(state) {
                if let Some((a, b)) = guide_extent(g, reach, bounds) {
                    add_seg(&mut self.segs, &mut self.seg_cells, a.to_array(), b.to_array(), SegKind::Guide);
                }
            }
        }
    }

    /// The best object snap near `h` (`None`: nothing within reach).
    pub(crate) fn query(&self, state: &State, rect: Rect, h: Pos2, prev: Option<DVec3>) -> Option<SnapHit> {
        let cam = &state.camera;
        let snap = state.snap;
        let tol = state.model.merge_tolerance();
        let mut best: Option<(f32, SnapHit)> = None;
        let consider = |best: &mut Option<(f32, SnapHit)>, p: DVec3, kind: SnapKind| {
            if cam.depth(rect, p.to_array()) < cam.near_depth(rect) {
                return;
            }
            let Some(s) = cam.project_checked(rect, p.to_array()) else { return };
            let d = s.distance(h);
            if d >= SNAP_PIXELS {
                return;
            }
            let score = d + kind.bias();
            if best.is_none_or(|(b, _)| score < b) {
                *best = Some((score, SnapHit { point: p.to_array(), kind, constrained: false }));
            }
        };
        let mut ids = Vec::new();
        self.pt_cells.near(h, &mut ids);
        for &i in &ids {
            let pt = &self.pts[i as usize];
            if pt.s.distance(h) < SNAP_PIXELS {
                consider(&mut best, pt.p, pt.kind);
            }
        }
        self.seg_cells.near(h, &mut ids);
        let mut near: Vec<(f32, &Seg)> = ids
            .iter()
            .map(|&i| &self.segs[i as usize])
            .map(|s| (segment_distance(h, s.sa, s.sb), s))
            .filter(|(d, _)| *d < SNAP_PIXELS)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MAX_NEAR);
        for (k, (_, s)) in near.iter().enumerate() {
            for (_, t) in &near[k + 1..] {
                let allowed = match (s.kind, t.kind) {
                    (SegKind::Grid, SegKind::Grid) => false,
                    (SegKind::Guide, _) | (_, SegKind::Guide) => snap.guides,
                    (SegKind::Background, _) | (_, SegKind::Background) => snap.background,
                    _ => snap.intersections,
                };
                if allowed {
                    if let Some(p) = segment_intersection(s.a, s.b, t.a, t.b, tol) {
                        consider(&mut best, p, SnapKind::Intersection);
                    }
                }
            }
        }
        if let (true, Some(from)) = (snap.perpendicular, prev) {
            for (_, s) in &near {
                if matches!(s.kind, SegKind::Frame | SegKind::Guide | SegKind::Background) {
                    if let Some(foot) = perpendicular_foot(from, s.a, s.b).filter(|f| f.distance(from) > tol) {
                        consider(&mut best, foot, SnapKind::Perpendicular);
                    }
                }
            }
        }
        if best.is_none() {
            let ray = cam.ray(rect, h);
            for (_, s) in &near {
                let kind = match s.kind {
                    SegKind::Frame if snap.on_line => SnapKind::OnLine,
                    SegKind::Guide if snap.guides => SnapKind::OnGuide,
                    _ => continue,
                };
                consider(&mut best, closest_on_segment(&ray, s.a, s.b), kind);
            }
        }
        best.map(|b| b.1)
    }
}
