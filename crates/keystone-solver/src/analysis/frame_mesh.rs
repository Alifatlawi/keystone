//! Analysis-time meshing of frame objects.
//!
//! A frame object of the model is one member from joint i to joint j. Other
//! parts of the model may connect to it part way along: slab mesh joints on an
//! edge beam, a support under a continuous beam, a joint carrying a load. At
//! analysis time each object is split internally at such joints into analysis
//! elements ("pieces"), so the member is connected there, while the model keeps
//! a single object. Results are reported per object again (see
//! [`ObjectStations`]).
//!
//! A joint splits a frame when it lies strictly between the frame's ends, on its
//! axis (within the model's merge tolerance), and is used by something else:
//! an area, the end of another frame, the interior of another frame, a
//! restraint, spring, mass, diaphragm, joint load or imposed displacement.

use keystone_core::*;
use std::collections::{HashMap, HashSet};

/// One analysis element of a frame object, covering the relative positions
/// `t0..t1` of the object (0 at joint i, 1 at joint j).
#[derive(Debug, Clone, Copy)]
pub(super) struct Piece {
    pub element: usize,
    pub t0: f64,
    pub t1: f64,
}

/// Output stations of a frame object and how they map onto its pieces.
#[derive(Debug, Clone, Default)]
pub(super) struct ObjectStations {
    /// Stations along the object, measured from joint i (strictly increasing).
    pub xs: Vec<f64>,
    /// Consecutive runs of stations: (analysis element, local positions).
    pub runs: Vec<(usize, Vec<f64>)>,
}

/// Interior joints of every frame that must split it, sorted along the frame,
/// with their relative position (0..1) on the frame. Frames without interior
/// joints are absent.
pub(super) fn interior_joints(model: &Model) -> HashMap<FrameId, Vec<(JointId, f64)>> {
    let tol = model.merge_tolerance();
    let joints: Vec<(JointId, [f64; 3])> = model
        .joints
        .iter()
        .map(|(id, j)| (id, j.position))
        .collect();
    if joints.is_empty() || model.frames.is_empty() {
        return HashMap::new();
    }
    let grid = JointGrid::new(&joints, tol);

    // Joints lying inside each frame's span (any use).
    let mut lying: Vec<(FrameId, Vec<(JointId, f64)>)> = Vec::new();
    let mut interior_count: HashMap<JointId, usize> = HashMap::new();
    for (fid, frame) in model.frames.iter() {
        let a = model.joints[frame.joint_i].position;
        let b = model.joints[frame.joint_j].position;
        let ab = sub(b, a);
        let len2 = dot(ab, ab);
        if len2 <= 0.0 {
            continue;
        }
        let len = len2.sqrt();
        let mut hits = Vec::new();
        grid.for_each_near_segment(a, b, tol, |k| {
            let (jid, p) = joints[k];
            if jid == frame.joint_i || jid == frame.joint_j {
                return;
            }
            let t = dot(ab, sub(p, a)) / len2;
            if t * len <= tol || (1.0 - t) * len <= tol {
                return;
            }
            let foot = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
            if distance(foot, p) <= tol {
                hits.push((jid, t));
            }
        });
        if !hits.is_empty() {
            for &(j, _) in &hits {
                *interior_count.entry(j).or_default() += 1;
            }
            lying.push((fid, hits));
        }
    }
    if lying.is_empty() {
        return HashMap::new();
    }

    // Joints that something else uses.
    let mut used: HashSet<JointId> = HashSet::new();
    for f in model.frames.values() {
        used.insert(f.joint_i);
        used.insert(f.joint_j);
    }
    for a in model.areas.values() {
        used.extend(a.joints.iter().copied());
    }
    for (id, j) in model.joints.iter() {
        let any = |v: &[f64; 6]| v.iter().any(|&x| x != 0.0);
        if j.restraint.iter().any(|&r| r) || any(&j.spring) || any(&j.mass) || j.diaphragm.is_some()
        {
            used.insert(id);
        }
    }
    used.extend(model.joint_loads.iter().map(|l| l.joint));
    used.extend(model.joint_displacements.iter().map(|l| l.joint));
    used.extend(
        interior_count
            .iter()
            .filter(|&(_, &n)| n >= 2)
            .map(|(&j, _)| j),
    );

    let mut out = HashMap::new();
    for (fid, mut hits) in lying {
        hits.retain(|(j, _)| used.contains(j));
        if hits.is_empty() {
            continue;
        }
        hits.sort_by(|x, y| x.1.total_cmp(&y.1));
        let len = model.frame_length(fid);
        // Coincident joints would make a zero-length piece: keep the first.
        let mut kept: Vec<(JointId, f64)> = Vec::with_capacity(hits.len());
        for h in hits {
            if kept.last().is_none_or(|last| (h.1 - last.1) * len > tol) {
                kept.push(h);
            }
        }
        out.insert(fid, kept);
    }
    out
}

/// Spatial hash of joint positions for segment proximity queries.
struct JointGrid {
    cell: f64,
    cells: HashMap<[i64; 3], Vec<usize>>,
    count: usize,
}

impl JointGrid {
    fn new(joints: &[(JointId, [f64; 3])], tol: f64) -> Self {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (_, p) in joints {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let extent = distance(lo, hi);
        let n = joints.len() as f64;
        let cell = (extent / n.cbrt().max(1.0)).max(100.0 * tol).max(1e-9);
        let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (k, (_, p)) in joints.iter().enumerate() {
            cells.entry(Self::key(*p, cell)).or_default().push(k);
        }
        Self {
            cell,
            cells,
            count: joints.len(),
        }
    }

    fn key(p: [f64; 3], cell: f64) -> [i64; 3] {
        p.map(|c| (c / cell).floor() as i64)
    }

    /// Calls `f` with every joint whose cell overlaps the segment's bounding box
    /// grown by `tol` (a superset of the joints near the segment).
    fn for_each_near_segment(&self, a: [f64; 3], b: [f64; 3], tol: f64, mut f: impl FnMut(usize)) {
        let lo = Self::key(
            [
                a[0].min(b[0]) - tol,
                a[1].min(b[1]) - tol,
                a[2].min(b[2]) - tol,
            ],
            self.cell,
        );
        let hi = Self::key(
            [
                a[0].max(b[0]) + tol,
                a[1].max(b[1]) + tol,
                a[2].max(b[2]) + tol,
            ],
            self.cell,
        );
        let span = |k: usize| (hi[k] - lo[k] + 1) as f64;
        if span(0) * span(1) * span(2) > (self.count as f64).max(self.cells.len() as f64) {
            // Cheaper to look at every joint.
            for v in self.cells.values() {
                v.iter().for_each(|&k| f(k));
            }
            return;
        }
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    if let Some(v) = self.cells.get(&[x, y, z]) {
                        v.iter().for_each(|&k| f(k));
                    }
                }
            }
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A candidate station: object position, priority and, when known exactly, the
/// piece and local position.
type Candidate = (f64, u8, Option<(usize, f64)>);

/// Builds the output stations of one frame object of length `length`.
///
/// `n` evenly spaced stations over the whole object, plus the load
/// discontinuities `load_rel` (relative positions), the rigid zone ends
/// `rigid_x` (object coordinates) and every interior split joint. A station at a
/// split joint is evaluated at the start of the following piece, like a station
/// at a point load (the value just past it). Load positions are placed on their
/// piece exactly as the loads themselves are, so a point load always falls on
/// its station. `piece_lengths[k]` is the length of analysis element `pieces[k]`.
pub(super) fn object_stations(
    n: usize,
    length: f64,
    load_rel: &[f64],
    rigid_x: &[f64],
    pieces: &[Piece],
    piece_lengths: &[f64],
) -> ObjectStations {
    let l = length;
    // (object x, priority, exact piece position); on coincidence the highest
    // priority wins: joint > load > evenly spaced / rigid end.
    let mut cands: Vec<Candidate> = (0..n)
        .map(|k| (l * k as f64 / (n - 1) as f64, 0, None))
        .collect();
    cands.extend(rigid_x.iter().map(|&x| (x, 0, None)));
    cands.extend(load_rel.iter().map(|&r| {
        let r = r.clamp(0.0, 1.0);
        (r * l, 1, Some(locate_point(pieces, piece_lengths, r)))
    }));
    cands.extend(
        pieces
            .iter()
            .enumerate()
            .skip(1)
            .map(|(k, p)| (p.t0 * l, 2, Some((k, 0.0)))),
    );
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut kept: Vec<Candidate> = Vec::with_capacity(cands.len());
    for c in cands {
        match kept.last_mut() {
            Some(last) if (c.0 - last.0).abs() <= 1e-9 * l => {
                if c.1 > last.1 {
                    *last = c;
                }
            }
            _ => kept.push(c),
        }
    }

    let mut xs = Vec::with_capacity(kept.len());
    let mut runs: Vec<(usize, Vec<f64>)> = Vec::new();
    for (x, _, at) in kept {
        let (k, local) = at.unwrap_or_else(|| {
            if pieces.len() == 1 {
                return (0, x);
            }
            let k = pieces
                .iter()
                .rposition(|p| p.t0 * l <= x + 1e-9 * l)
                .unwrap_or(0);
            let (p, plen) = (pieces[k], piece_lengths[k]);
            (
                k,
                ((x - p.t0 * l) * plen / ((p.t1 - p.t0) * l)).clamp(0.0, plen),
            )
        });
        xs.push(x);
        let e = pieces[k].element;
        match runs.last_mut() {
            Some((last, v)) if *last == e => v.push(local),
            _ => runs.push((e, vec![local])),
        }
    }
    ObjectStations { xs, runs }
}

/// Converts a position on a piece (local coordinate) to object coordinates.
pub(super) fn to_object(piece: &Piece, piece_length: f64, object_length: f64, local: f64) -> f64 {
    if piece.t0 == 0.0 && piece.t1 == 1.0 {
        return local;
    }
    piece.t0 * object_length + local * (piece.t1 - piece.t0) * object_length / piece_length
}

/// A linearly varying load segment on one piece, in piece coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PieceSegment {
    pub piece: usize,
    pub a: f64,
    pub b: f64,
    pub wa: f64,
    pub wb: f64,
}

/// Distributes a distributed load between relative positions `s..e` of the
/// object (values `ws..we`, `s <= e`) onto its pieces exactly: the load is cut at
/// the piece boundaries with linearly interpolated values.
pub(super) fn split_distributed(
    pieces: &[Piece],
    piece_lengths: &[f64],
    s: f64,
    e: f64,
    ws: f64,
    we: f64,
) -> Vec<PieceSegment> {
    let w_at = |r: f64| {
        if r == s {
            ws
        } else if r == e {
            we
        } else if e > s {
            ws + (we - ws) * (r - s) / (e - s)
        } else {
            ws
        }
    };
    let mut out = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        let (a, b) = (s.max(p.t0), e.min(p.t1));
        if b <= a {
            continue;
        }
        let len = piece_lengths[k];
        let local = |r: f64| {
            if p.t0 == 0.0 && p.t1 == 1.0 {
                r * len
            } else {
                (r - p.t0) / (p.t1 - p.t0) * len
            }
        };
        out.push(PieceSegment {
            piece: k,
            a: local(a),
            b: local(b),
            wa: w_at(a),
            wb: w_at(b),
        });
    }
    out
}

/// The piece carrying a point load at relative position `r` of the object and
/// the load's local position on it. A load exactly at a split joint goes to the
/// end of the preceding piece.
pub(super) fn locate_point(pieces: &[Piece], piece_lengths: &[f64], r: f64) -> (usize, f64) {
    let k = pieces
        .iter()
        .position(|p| r <= p.t1)
        .unwrap_or(pieces.len() - 1);
    let p = pieces[k];
    let len = piece_lengths[k];
    let x = if p.t0 == 0.0 && p.t1 == 1.0 {
        r * len
    } else {
        ((r - p.t0) / (p.t1 - p.t0) * len).clamp(0.0, len)
    };
    (k, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(ts: &[f64]) -> (Vec<Piece>, Vec<f64>) {
        let p: Vec<Piece> = ts
            .windows(2)
            .enumerate()
            .map(|(k, w)| Piece {
                element: k,
                t0: w[0],
                t1: w[1],
            })
            .collect();
        let l = p.iter().map(|p| (p.t1 - p.t0) * 10.0).collect();
        (p, l)
    }

    #[test]
    fn distributed_load_is_split_exactly() {
        let (p, l) = pieces(&[0.0, 0.25, 0.5, 1.0]);
        // Trapezoid from 0.1 to 0.8 of a 10 m member, 1 → 8.
        let segs = split_distributed(&p, &l, 0.1, 0.8, 1.0, 8.0);
        assert_eq!(segs.len(), 3);
        let total: f64 = segs.iter().map(|s| 0.5 * (s.wa + s.wb) * (s.b - s.a)).sum();
        assert!((total - 0.5 * 9.0 * 7.0).abs() < 1e-12, "{total}");
        assert!((segs[1].wa - 2.5).abs() < 1e-12, "{}", segs[1].wa);
        assert!((segs[0].wb - segs[1].wa).abs() < 1e-12 && (segs[1].wb - segs[2].wa).abs() < 1e-12);
    }

    #[test]
    fn point_load_location() {
        let (p, l) = pieces(&[0.0, 0.25, 0.5, 1.0]);
        assert_eq!(locate_point(&p, &l, 0.25), (0, 2.5));
        let (k, x) = locate_point(&p, &l, 0.7);
        assert_eq!(k, 2);
        assert!((x - 2.0).abs() < 1e-12);
    }

    #[test]
    fn stations_cover_object_with_joint_stations() {
        let (p, l) = pieces(&[0.0, 0.3, 1.0]);
        let st = object_stations(5, 10.0, &[], &[], &p, &l);
        assert_eq!(st.xs, vec![0.0, 2.5, 3.0, 5.0, 7.5, 10.0]);
        assert_eq!(st.runs.len(), 2);
        assert_eq!(st.runs[0].1, vec![0.0, 2.5]);
        assert_eq!(st.runs[1].0, 1);
        assert!((st.runs[1].1[0]).abs() < 1e-12 && (st.runs[1].1[3] - 7.0).abs() < 1e-12);
    }
}
