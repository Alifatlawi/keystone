//! Points of interest, lines in areas and the regions areas are cut into.

use super::*;

// ---------------------------------------------------------------------------
// Spatial index of points.

pub(super) struct PointGrid {
    cell: f64,
    map: HashMap<[i64; 3], Vec<usize>>,
}

impl PointGrid {
    pub(super) fn new(cell: f64) -> Self {
        Self { cell: cell.max(1e-12), map: HashMap::new() }
    }
    fn key(&self, p: P3) -> [i64; 3] {
        p.map(|c| (c / self.cell).floor() as i64)
    }
    pub(super) fn insert(&mut self, k: usize, p: P3) {
        let key = self.key(p);
        self.map.entry(key).or_default().push(k);
    }
    /// Every index whose cell overlaps the box (a superset of the points in it).
    pub(super) fn in_box(&self, lo: P3, hi: P3, mut f: impl FnMut(usize)) {
        let (a, b) = (self.key(lo), self.key(hi));
        let cells = (0..3).map(|i| (b[i] - a[i] + 1).max(1) as f64).product::<f64>();
        if cells > self.map.len() as f64 {
            for v in self.map.values() {
                v.iter().for_each(|&k| f(k));
            }
            return;
        }
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if let Some(v) = self.map.get(&[x, y, z]) {
                        v.iter().for_each(|&k| f(k));
                    }
                }
            }
        }
    }
}

/// Points of interest shared by all areas, merged within the tolerance.
pub(super) struct Pool {
    pub(super) pos: Vec<P3>,
    /// Model joint (node index) at the point, if any.
    pub(super) joint: Vec<Option<usize>>,
    pub(super) grid: PointGrid,
    pub(super) tol: f64,
}

impl Pool {
    pub(super) fn find(&self, p: P3) -> Option<usize> {
        let t = self.tol;
        let mut best: Option<(f64, usize)> = None;
        self.grid.in_box([p[0] - t, p[1] - t, p[2] - t], [p[0] + t, p[1] + t, p[2] + t], |k| {
            let d = dist3(self.pos[k], p);
            if d <= t && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, k));
            }
        });
        best.map(|(_, k)| k)
    }

    pub(super) fn add(&mut self, p: P3, joint: Option<usize>, joint_pos: Option<P3>) -> usize {
        if let Some(k) = self.find(p) {
            if self.joint[k].is_none() && joint.is_some() {
                self.joint[k] = joint;
                self.pos[k] = joint_pos.unwrap_or(p);
            }
            return k;
        }
        let k = self.pos.len();
        self.pos.push(joint_pos.unwrap_or(p));
        self.joint.push(joint);
        self.grid.insert(k, p);
        k
    }
}

/// The relative position of `p` on segment a–b when it lies on it strictly
/// between the ends (within `tol`).
pub(super) fn on_segment(p: P3, a: P3, b: P3, tol: f64) -> Option<f64> {
    let ab = sub3(b, a);
    let l2 = dot3(ab, ab);
    if l2 <= 0.0 {
        return None;
    }
    let t = dot3(sub3(p, a), ab) / l2;
    let l = l2.sqrt();
    if t * l <= tol || (1.0 - t) * l <= tol {
        return None;
    }
    (dist3(p, lerp3(a, b, t)) <= tol).then_some(t)
}

/// Lines lying in the area and used joints inside it.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_features(
    model: &Model,
    w: &mut AreaWork,
    index: &HashMap<JointId, usize>,
    positions: &[P3],
    joints_grid: &PointGrid,
    pool: &mut Pool,
    tol: f64,
) {
    let poly = w.poly.clone();
    let plane = w.plane;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &w.corners3 {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] - tol);
            hi[i] = hi[i].max(p[i] + tol);
        }
    }
    let in_box = |p: P3| (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i]);
    let in_plane = |p: P3| plane.height(p).abs() <= tol;
    // Segments in 2D (start, end).
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let add_segment2 = |a2: P2, b2: P2, segs: &mut Vec<(P2, P2)>| {
        let d = sub2(b2, a2);
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if len <= tol {
            return;
        }
        for (t0, t1) in clip_line(a2, d, &poly, tol) {
            let (s, e) = (t0.max(0.0), t1.min(1.0));
            if (e - s) * len <= tol {
                continue;
            }
            let m = lerp2(a2, b2, 0.5 * (s + e));
            if boundary_distance(m, &poly) <= tol {
                continue;
            }
            segs.push((lerp2(a2, b2, s), lerp2(a2, b2, e)));
        }
    };
    let add_segment = |a: P3, b: P3, segs: &mut Vec<(P2, P2)>| {
        if in_plane(a) && in_plane(b) {
            add_segment2(plane.to2(a), plane.to2(b), segs);
        }
    };
    for f in model.frames.values() {
        let (Some(&i), Some(&j)) = (index.get(&f.joint_i), index.get(&f.joint_j)) else { continue };
        let (a, b) = (positions[i], positions[j]);
        let overlaps = (0..3).all(|k| a[k].min(b[k]) <= hi[k] && a[k].max(b[k]) >= lo[k]);
        if overlaps {
            add_segment(a, b, &mut segs);
        }
    }
    for (aid, other) in model.areas.iter() {
        if aid == w.id {
            continue;
        }
        let n = other.joints.len();
        for k in 0..n {
            let (Some(&i), Some(&j)) = (index.get(&other.joints[k]), index.get(&other.joints[(k + 1) % n])) else { continue };
            let (a, b) = (positions[i], positions[j]);
            if in_box(a) || in_box(b) || (0..3).all(|c| a[c].min(b[c]) <= hi[c] && a[c].max(b[c]) >= lo[c]) {
                add_segment(a, b, &mut segs);
            }
        }
    }
    if let MeshMethod::Auto { .. } = w.mesh.method {
        let g = &model.grid;
        for (axis, values) in [(0usize, &g.x), (1, &g.y), (2, &g.z)] {
            let (c1, c2) = (plane.e1[axis], plane.e2[axis]);
            let l2 = c1 * c1 + c2 * c2;
            if l2 < 1e-6 {
                continue; // the area is parallel to these grid planes
            }
            for &x in values {
                let c = x - plane.origin[axis];
                let p0 = [c * c1 / l2, c * c2 / l2];
                let d = [-c2, c1];
                for (t0, t1) in clip_line(p0, d, &poly, tol) {
                    let m = [p0[0] + d[0] * 0.5 * (t0 + t1), p0[1] + d[1] * 0.5 * (t0 + t1)];
                    if boundary_distance(m, &poly) <= tol {
                        continue;
                    }
                    segs.push(([p0[0] + d[0] * t0, p0[1] + d[1] * t0], [p0[0] + d[0] * t1, p0[1] + d[1] * t1]));
                }
            }
        }
    }
    // Edges of the openings cutting the area (already known to lie in its plane).
    for o in &w.openings {
        let n = o.len();
        for k in 0..n {
            add_segment2(o[k], o[(k + 1) % n], &mut segs);
        }
    }
    let segs = merge_collinear(segs, tol);

    // Used joints inside the area (and on the lines).
    let mut inner: Vec<(usize, P2)> = Vec::new();
    joints_grid.in_box(lo, hi, |j| {
        let p = positions[j];
        if !in_plane(p) {
            return;
        }
        let q = plane.to2(p);
        if inside(q, &poly) && boundary_distance(q, &poly) > tol {
            inner.push((j, q));
        }
    });
    inner.sort_unstable_by_key(|x| x.0);

    // Split the lines at their crossings and at joints lying on them.
    let to3 = |q: P2| -> P3 {
        // Points on the boundary are placed on the 3D edge exactly.
        let n = poly.len();
        for k in 0..n {
            let (d, t) = point_segment(q, poly[k], poly[(k + 1) % n]);
            if d <= tol {
                return lerp3(w.corners3[k], w.corners3[(k + 1) % n], t);
            }
        }
        plane.to3(q)
    };
    for (i, &(a, b)) in segs.iter().enumerate() {
        let len = dist2(a, b);
        let mut ts: Vec<(f64, Option<usize>)> = vec![(0.0, None), (1.0, None)];
        for (j, &(c, d)) in segs.iter().enumerate() {
            if i == j {
                continue;
            }
            if let Some((t, u)) = segment_intersection(a, b, c, d) {
                let ulen = dist2(c, d);
                if t * len > tol && (1.0 - t) * len > tol && u * ulen >= -tol && (1.0 - u) * ulen >= -tol {
                    ts.push((t, None));
                }
            }
            for e in [c, d] {
                let (dd, t) = point_segment(e, a, b);
                if dd <= tol && t * len > tol && (1.0 - t) * len > tol {
                    ts.push((t, None));
                }
            }
        }
        for &(j, q) in &inner {
            let (dd, t) = point_segment(q, a, b);
            if dd <= tol && t * len > tol && (1.0 - t) * len > tol {
                ts.push((t, Some(j)));
            }
        }
        ts.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut ids: Vec<usize> = Vec::new();
        for (t, j) in ts {
            let q = lerp2(a, b, t);
            let id = match j {
                Some(j) => pool.add(positions[j], Some(j), Some(positions[j])),
                None => {
                    let p = to3(q);
                    match inner.iter().find(|(_, x)| dist2(*x, q) <= tol) {
                        Some(&(j, _)) => pool.add(positions[j], Some(j), Some(positions[j])),
                        None => pool.add(p, None, None),
                    }
                }
            };
            if ids.last() != Some(&id) {
                ids.push(id);
            }
        }
        if ids.len() >= 2 {
            w.lines.push(ids);
        }
    }
    let on_lines: HashSet<usize> = w.lines.iter().flatten().copied().collect();
    for (j, _) in inner {
        let id = pool.add(positions[j], Some(j), Some(positions[j]));
        if !on_lines.contains(&id) {
            w.interior.push(id);
        }
    }
}

/// Merges collinear overlapping segments.
pub(super) fn merge_collinear(segs: Vec<(P2, P2)>, tol: f64) -> Vec<(P2, P2)> {
    let mut out: Vec<(P2, P2)> = Vec::new();
    'next: for (a, b) in segs {
        for o in out.iter_mut() {
            let (c, d) = *o;
            if point_segment(a, c, d).0 <= tol && point_segment(b, c, d).0 <= tol {
                continue 'next; // contained
            }
            // Collinear and overlapping: extend.
            let dir = sub2(d, c);
            let l = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
            let off = |p: P2| ((p[0] - c[0]) * dir[1] - (p[1] - c[1]) * dir[0]).abs() / l;
            if off(a) <= tol && off(b) <= tol {
                let t = |p: P2| ((p[0] - c[0]) * dir[0] + (p[1] - c[1]) * dir[1]) / (l * l);
                let (ta, tb) = (t(a).min(t(b)), t(a).max(t(b)));
                if tb * l >= -tol && ta * l <= l + tol {
                    let (t0, t1) = (ta.min(0.0), tb.max(1.0));
                    *o = (lerp2(c, d, t0), lerp2(c, d, t1));
                    continue 'next;
                }
            }
        }
        out.push((a, b));
    }
    out
}

/// The area's corners and every pool point lying on its edges, in order.
pub(super) fn boundary_loop(w: &AreaWork, pool: &Pool, grid: &PointGrid, tol: f64) -> Vec<usize> {
    let n = w.corners.len();
    let mut out = Vec::new();
    for k in 0..n {
        let (a, b) = (w.corners3[k], w.corners3[(k + 1) % n]);
        out.push(w.corners[k]);
        let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
        let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
        let mut on: Vec<(f64, usize)> = Vec::new();
        grid.in_box(lo, hi, |p| {
            if p == w.corners[k] || p == w.corners[(k + 1) % n] {
                return;
            }
            if let Some(t) = on_segment(pool.pos[p], a, b, tol) {
                on.push((t, p));
            }
        });
        on.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        on.dedup_by_key(|x| x.1);
        out.extend(on.into_iter().map(|x| x.1));
    }
    out
}

/// Cuts an area into regions along its lines that cross from boundary to boundary.
pub(super) fn cut_regions(wi: usize, w: &AreaWork, boundary: Vec<usize>, pool: &Pool, tol: f64) -> Vec<Region> {
    let p2 = |id: usize| w.plane.to2(pool.pos[id]);
    let mut loops: Vec<Vec<usize>> = vec![boundary];
    let mut pending: Vec<Vec<usize>> = w.lines.clone();
    let on_loop = |loops: &Vec<Vec<usize>>, id: usize| loops.iter().any(|l| l.contains(&id));
    loop {
        let mut progress = false;
        // Split pending polylines at vertices now on a loop.
        let mut pieces: Vec<Vec<usize>> = Vec::new();
        for line in pending.drain(..) {
            let mut cur = vec![line[0]];
            for &v in &line[1..] {
                cur.push(v);
                if on_loop(&loops, v) && cur.len() >= 2 {
                    pieces.push(std::mem::replace(&mut cur, vec![v]));
                }
            }
            if cur.len() >= 2 {
                pieces.push(cur);
            }
        }
        for piece in pieces {
            let (s, e) = (piece[0], piece[piece.len() - 1]);
            let mid = lerp2(p2(piece[0]), p2(piece[1]), 0.5);
            let target = loops.iter().position(|l| {
                let poly: Vec<P2> = l.iter().map(|&i| p2(i)).collect();
                l.contains(&s) && l.contains(&e) && inside(mid, &poly) && boundary_distance(mid, &poly) > tol
            });
            match target {
                Some(t) if s != e => {
                    let l = loops.swap_remove(t);
                    let (i0, i1) = (l.iter().position(|&x| x == s).unwrap(), l.iter().position(|&x| x == e).unwrap());
                    let walk = |from: usize, to: usize| -> Vec<usize> {
                        let mut v = Vec::new();
                        let mut i = from;
                        loop {
                            v.push(l[i]);
                            if i == to {
                                break;
                            }
                            i = (i + 1) % l.len();
                        }
                        v
                    };
                    let inner: Vec<usize> = piece[1..piece.len() - 1].to_vec();
                    let mut a = walk(i0, i1);
                    a.extend(inner.iter().rev());
                    let mut b = walk(i1, i0);
                    b.extend(inner.iter());
                    loops.push(a);
                    loops.push(b);
                    progress = true;
                }
                _ => pending.push(piece),
            }
        }
        if !progress {
            break;
        }
    }
    let polys: Vec<Vec<P2>> = loops.iter().map(|l| l.iter().map(|&i| p2(i)).collect()).collect();
    let mut regions: Vec<Region> = loops
        .into_iter()
        .map(|boundary| Region { area: wi, boundary, constraints: Vec::new(), interior: Vec::new(), holes: Vec::new(), mapped: None })
        .collect();
    let containing = |q: P2| -> usize { polys.iter().position(|p| inside(q, p)).unwrap_or(0) };
    for piece in pending {
        let mid = lerp2(p2(piece[0]), p2(piece[1]), 0.5);
        regions[containing(mid)].constraints.push(piece);
    }
    for &id in &w.interior {
        regions[containing(p2(id))].interior.push(id);
    }
    // Mapped candidates: four corners, convex, nothing inside.
    for r in regions.iter_mut() {
        if !r.constraints.is_empty() || !r.interior.is_empty() {
            continue;
        }
        let poly: Vec<P2> = r.boundary.iter().map(|&i| p2(i)).collect();
        let angles = interior_angles(&poly);
        let corners: Vec<usize> = (0..poly.len()).filter(|&k| (angles[k] - std::f64::consts::PI).abs() > 10f64.to_radians()).collect();
        if corners.len() == 4 && corners.iter().all(|&k| angles[k] < std::f64::consts::PI) && angles.iter().all(|&a| a < std::f64::consts::PI + 1e-9) {
            r.mapped = Some([corners[0], corners[1], corners[2], corners[3]]);
        }
    }
    regions
}

/// Cuts an area with openings into the faces of the plane graph of its
/// boundary and lines; faces inside an opening are dropped (see the module
/// documentation).
pub(super) fn cut_regions_with_openings(wi: usize, w: &AreaWork, boundary: &[usize], pool: &Pool, tol: f64) -> Result<Vec<Region>, String> {
    let mut local: HashMap<usize, usize> = HashMap::new();
    let mut ids: Vec<usize> = Vec::new();
    let mut id = |p: usize, ids: &mut Vec<usize>| *local.entry(p).or_insert_with(|| {
        ids.push(p);
        ids.len() - 1
    });
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let nb = boundary.len();
    for k in 0..nb {
        edges.push((id(boundary[k], &mut ids), id(boundary[(k + 1) % nb], &mut ids)));
    }
    for line in &w.lines {
        for s in line.windows(2) {
            edges.push((id(s[0], &mut ids), id(s[1], &mut ids)));
        }
    }
    for &p in &w.interior {
        id(p, &mut ids);
    }
    let pts: Vec<P2> = ids.iter().map(|&p| w.plane.to2(pool.pos[p])).collect();
    let graph = super::planar::faces(&pts, &edges);
    let in_opening = |q: P2| w.openings.iter().any(|o| inside(q, o) && boundary_distance(q, o) > tol);
    let mut regions: Vec<Region> = Vec::new();
    let mut shapes: Vec<&super::planar::Face> = Vec::new();
    for face in &graph.faces {
        let q = super::planar::interior_point(&pts, face);
        if in_opening(q) {
            continue;
        }
        let to_pool = |l: &[usize]| -> Vec<usize> { l.iter().map(|&i| ids[i]).collect() };
        let boundary = to_pool(&face.outer);
        let distinct: HashSet<usize> = boundary.iter().copied().chain(face.holes.iter().flatten().map(|&i| ids[i])).collect();
        if distinct.len() != boundary.len() + face.holes.iter().map(Vec::len).sum::<usize>() {
            return Err("an opening touches the edge of the area, a line or another opening at a single point; \
                        move it clear or let the outlines overlap along an edge"
                .into());
        }
        regions.push(Region { area: wi, boundary, constraints: Vec::new(), interior: Vec::new(), holes: face.holes.iter().map(|h| to_pool(h)).collect(), mapped: None });
        shapes.push(face);
    }
    if regions.is_empty() {
        return Err("the openings cover the whole area".into());
    }
    let containing = |q: P2| shapes.iter().position(|f| super::planar::face_contains(&pts, f, q));
    for &(a, b) in &graph.loose {
        let mid = lerp2(pts[a], pts[b], 0.5);
        if in_opening(mid) {
            continue;
        }
        if let Some(r) = containing(mid) {
            regions[r].constraints.push(vec![ids[a], ids[b]]);
        }
    }
    let on_edges: HashSet<usize> = edges.iter().flat_map(|&(a, b)| [ids[a], ids[b]]).collect();
    for &p in &w.interior {
        let q = w.plane.to2(pool.pos[p]);
        if on_edges.contains(&p) || in_opening(q) {
            continue;
        }
        if let Some(r) = containing(q) {
            regions[r].interior.push(p);
        }
    }
    // Mapped candidates: four corners, convex, nothing inside.
    for r in regions.iter_mut() {
        if !r.constraints.is_empty() || !r.interior.is_empty() || !r.holes.is_empty() {
            continue;
        }
        let poly: Vec<P2> = r.boundary.iter().map(|&i| w.plane.to2(pool.pos[i])).collect();
        let angles = interior_angles(&poly);
        let corners: Vec<usize> = (0..poly.len()).filter(|&k| (angles[k] - std::f64::consts::PI).abs() > 10f64.to_radians()).collect();
        if corners.len() == 4 && corners.iter().all(|&k| angles[k] < std::f64::consts::PI) && angles.iter().all(|&a| a < std::f64::consts::PI + 1e-9) {
            r.mapped = Some([corners[0], corners[1], corners[2], corners[3]]);
        }
    }
    Ok(regions)
}
