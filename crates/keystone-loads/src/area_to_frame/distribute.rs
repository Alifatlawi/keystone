//! From side loads to loads on frames and joints: the line load along each
//! side is cut at the stretch ends and handed to the frame of each stretch
//! (in that frame's relative coordinates); the load of a stretch without a
//! frame goes to the joints at its ends by the lever rule.

use super::geometry::*;
use super::layout::{Layout, Stretch};
use super::methods::{self, Field, Piece, SideLoads};
use super::openings;
use keystone_core::{
    Distribution, FrameId, FrameLoad, FrameLoadKind, GeneratedBy, JointId, JointLoad, LinearPressure, LoadArea, LoadAreaId, LoadDirection,
    Model,
};
use std::collections::BTreeMap;

/// A linear piece of line load on a frame: `w0` at relative position `r0`
/// to `w1` at `r1` (0 = joint i, 1 = joint j), per unit pressure (m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelPiece {
    pub r0: f64,
    pub r1: f64,
    pub w0: f64,
    pub w1: f64,
}

/// Who carries a part of the area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Receiver {
    Frame(FrameId),
    /// A stretch of a side without a frame: the joints at its ends.
    Joints(JointId, JointId),
}

/// A region of the area and who carries its load (the tributary map).
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub polygon: Vec<V3>,
    pub receiver: Receiver,
}

/// The distribution of one load area for a unit pressure.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaDistribution {
    pub layout: Layout,
    /// The method used (a concave two-way area is distributed by tributary areas).
    pub method: Distribution,
    /// Line loads on frames per unit pressure, in frame coordinates.
    pub frames: BTreeMap<FrameId, Vec<RelPiece>>,
    /// Point loads on joints per unit pressure (m²).
    pub joints: BTreeMap<JointId, f64>,
    pub regions: Vec<Region>,
    pub warnings: Vec<String>,
    /// Lengths of the frames that receive load, m.
    pub frame_lengths: BTreeMap<FrameId, f64>,
}

impl AreaDistribution {
    /// Sum of everything distributed per unit pressure (equals the area).
    pub fn total(&self) -> f64 {
        let frames: f64 = self
            .frames
            .iter()
            .map(|(f, pieces)| {
                let len = self.frame_lengths.get(f).copied().unwrap_or(0.0);
                pieces.iter().map(|p| 0.5 * (p.w0 + p.w1) * (p.r1 - p.r0) * len).sum::<f64>()
            })
            .sum();
        frames + self.joints.values().sum::<f64>()
    }
}

fn joint_name(model: &Model, j: JointId) -> &str {
    model.joints.get(j).map(|x| x.name.as_str()).unwrap_or("?")
}

/// The pressure field of a linear load in the plane coordinates of `layout`.
pub fn plane_field(layout: &Layout, linear: &LinearPressure) -> Option<Field> {
    let (c, g) = linear.affine()?;
    let pl = &layout.plane;
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    Some(Field { c: c + dot(g, pl.origin), g: [dot(g, pl.e1), dot(g, pl.e2)] })
}

/// Distributes `area` for a unit pressure.
pub fn distribute(model: &Model, area: &LoadArea) -> Result<AreaDistribution, String> {
    distribute_field(model, area, None)
}

/// Distributes `area` for a unit pressure (`linear` = None) or for the
/// linear pressure field `linear` (the result is then in force per length,
/// not per unit pressure). Linear fields give quadratic side loads, written
/// as statically equivalent linear parts ([`methods::Piece::linear_parts`]).
pub fn distribute_field(model: &Model, area: &LoadArea, linear: Option<&LinearPressure>) -> Result<AreaDistribution, String> {
    let layout = Layout::new(model, area)?;
    let field = match linear {
        None => None,
        Some(l) => Some(plane_field(&layout, l).ok_or("the three points of a linear load lie in a line")?),
    };
    let field = field.as_ref();
    let mut warnings = Vec::new();
    let all_supported = layout.sides.iter().all(|s| s.is_supported());
    let any_supported = layout.sides.iter().any(|s| s.stretches.iter().any(|t| t.frame.is_some()));
    let mut method = area.distribution;
    if method == Distribution::TwoWay && !layout.convex {
        warnings.push("the area is concave and two-way distribution needs a convex panel, so it is distributed by tributary areas; split it into convex panels or choose one-way to control the distribution".into());
        method = Distribution::Tributary;
    }
    let excluded = openings::excluded(model, &layout);
    let two_way = |layout: &Layout| {
        let mut loads = methods::two_way(layout, field);
        if !excluded.triangles.is_empty() {
            let faces: Vec<Vec<V2>> = (0..layout.sides.len()).map(|k| methods::bisector_face(layout, k)).collect();
            subtract(&mut loads, openings::two_way_minus(layout, &faces, &excluded, field), layout);
        }
        loads
    };
    let side_loads: SideLoads = match method {
        Distribution::OneWay { angle } => {
            let (s, c) = angle.to_radians().sin_cos();
            let mut loads = methods::one_way(&layout, [c, s], field);
            if !excluded.triangles.is_empty() {
                subtract(&mut loads, openings::one_way_minus(&layout, [c, s], &excluded, field), &layout);
            }
            loads
        }
        Distribution::TwoWay => two_way(&layout),
        Distribution::Tributary if layout.convex && all_supported => two_way(&layout),
        Distribution::Tributary => {
            let sites: Vec<(usize, usize)> = layout
                .sides
                .iter()
                .enumerate()
                .flat_map(|(k, s)| s.stretches.iter().enumerate().map(move |(i, t)| (k, i, t.frame.is_some())))
                .filter(|&(_, _, has)| has || !any_supported)
                .map(|(k, i, _)| (k, i))
                .collect();
            methods::tributary(&layout, &sites, &excluded.triangles, field)
        }
    };
    if !excluded.triangles.is_empty() {
        warnings.push(format!(
            "opening(s) {} cover {:.3} m² ({:.1} % of the area): only the remaining {:.3} m² are distributed",
            excluded.names.join(", "),
            excluded.area,
            100.0 * excluded.area / layout.area,
            layout.area - excluded.area
        ));
    }
    if !any_supported {
        warnings.push("no frame lies along its sides, so all of its load goes to the corner joints; draw beams along its sides or check that it lies on the beams".into());
    }
    let mut frames: BTreeMap<FrameId, Vec<RelPiece>> = BTreeMap::new();
    let mut joints: BTreeMap<JointId, f64> = BTreeMap::new();
    for (k, side) in layout.sides.iter().enumerate() {
        for st in &side.stretches {
            let pieces: Vec<Piece> = side_loads.pieces[k].iter().filter_map(|p| p.clipped(st.s0, st.s1)).collect();
            let total: f64 = pieces.iter().map(Piece::integral).sum();
            match st.frame {
                Some(f) => {
                    let out = frames.entry(f.frame).or_default();
                    for p in pieces.iter().flat_map(|p| p.linear_parts(p.parts_needed())) {
                        let (r0, r1) = (f.relative(p.s0), f.relative(p.s1));
                        out.push(if r0 <= r1 { RelPiece { r0, r1, w0: p.q0, w1: p.q1 } } else { RelPiece { r0: r1, r1: r0, w0: p.q1, w1: p.q0 } });
                    }
                }
                None => {
                    if total.abs() <= 1e-12 * layout.area {
                        continue;
                    }
                    let (f0, f1) = lever(st, &pieces);
                    *joints.entry(st.j0).or_default() += f0;
                    *joints.entry(st.j1).or_default() += f1;
                    let len = st.s1 - st.s0;
                    let (a, b) = (joint_name(model, st.j0), joint_name(model, st.j1));
                    warnings.push(format!(
                        "{len:.3} m of the side between joint '{a}' and joint '{b}' has no frame, so its load ({:.1} % of the total) goes to these joints as point loads; add a beam along that side if there is one",
                        100.0 * total / layout.area
                    ));
                }
            }
        }
    }
    for pieces in frames.values_mut() {
        *pieces = merge(std::mem::take(pieces));
    }
    frames.retain(|_, p| !p.is_empty());
    let regions = side_loads
        .regions
        .into_iter()
        .filter_map(|r| {
            let side = &layout.sides[r.side];
            let st = side.stretches.iter().find(|t| t.s0 <= r.s && r.s <= t.s1).or(side.stretches.last())?;
            let receiver = match st.frame {
                Some(f) => Receiver::Frame(f.frame),
                None => Receiver::Joints(st.j0, st.j1),
            };
            Some(Region { polygon: r.polygon.iter().map(|p| layout.plane.to_3d(*p)).collect(), receiver })
        })
        .collect();
    warnings.extend(inner_frames(model, &layout));
    warnings.extend(shells_overlapping(model, &layout));
    let frame_lengths = frames.keys().map(|&f| (f, model.frame_length(f))).collect();
    Ok(AreaDistribution { layout, method, frames, joints, regions, warnings, frame_lengths })
}

/// Adds the (negative) pieces of `minus` to `loads` and sums each side's
/// pieces into one piecewise linear load.
fn subtract(loads: &mut SideLoads, minus: SideLoads, layout: &Layout) {
    for (k, extra) in minus.pieces.into_iter().enumerate() {
        if extra.is_empty() {
            continue;
        }
        loads.pieces[k].extend(extra);
        loads.pieces[k] = openings::normalize(&loads.pieces[k], layout.sides[k].length);
    }
}

/// Lever rule: the load of a stretch without a frame as forces at its end
/// joints (a simple span between them). Exact for linear pieces (Simpson).
fn lever(st: &Stretch, pieces: &[Piece]) -> (f64, f64) {
    let len = st.s1 - st.s0;
    let (mut total, mut f1) = (0.0, 0.0);
    for p in pieces {
        let m = 0.5 * (p.s0 + p.s1);
        let g = |s: f64| p.at(s) * (s - st.s0) / len;
        total += p.integral();
        f1 += (p.s1 - p.s0) / 6.0 * (g(p.s0) + 4.0 * g(m) + g(p.s1));
    }
    (total - f1, f1)
}

/// Sorts pieces along the frame and joins neighbours that continue each
/// other linearly; drops empty ones.
fn merge(mut pieces: Vec<RelPiece>) -> Vec<RelPiece> {
    pieces.retain(|p| p.r1 - p.r0 > 1e-12 && (p.w0 != 0.0 || p.w1 != 0.0));
    pieces.sort_by(|a, b| a.r0.total_cmp(&b.r0));
    let mut out: Vec<RelPiece> = Vec::with_capacity(pieces.len());
    for p in pieces {
        if let Some(prev) = out.last_mut() {
            let scale = prev.w0.abs().max(prev.w1.abs()).max(p.w0.abs()).max(p.w1.abs()).max(1e-300);
            let slope_prev = (prev.w1 - prev.w0) / (prev.r1 - prev.r0);
            let slope = (p.w1 - p.w0) / (p.r1 - p.r0);
            if (prev.r1 - p.r0).abs() <= 1e-9 && (prev.w1 - p.w0).abs() <= 1e-9 * scale && (slope_prev - slope).abs() <= 1e-7 * scale {
                prev.r1 = p.r1;
                prev.w1 = p.w1;
                continue;
            }
        }
        out.push(p);
    }
    out
}

/// Frames lying in the area's plane inside it (not on a side): they get
/// none of its load, which usually means the area should be split into
/// cells at them.
fn inner_frames(model: &Model, layout: &Layout) -> Vec<String> {
    let mut names = Vec::new();
    for (_, f) in model.frames.iter() {
        let (Some(a), Some(b)) = (model.joints.get(f.joint_i), model.joints.get(f.joint_j)) else { continue };
        let (pa, pb) = (a.position, b.position);
        if layout.plane.offset(pa).abs() > layout.tol || layout.plane.offset(pb).abs() > layout.tol {
            continue;
        }
        let m = layout.plane.to_2d([(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0, (pa[2] + pb[2]) / 2.0]);
        if contains(&layout.poly, m) && boundary_distance(&layout.poly, m) > layout.tol {
            names.push(f.name.clone());
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    let list = if names.len() > 5 { format!("{} and {} more", names[..5].join(", "), names.len() - 5) } else { names.join(", ") };
    vec![format!("frame(s) {list} lie inside the area and carry none of its load: split the area into cells at them")]
}

/// Shell areas in the same plane overlapping the load area: if they carry
/// the floor load too, it is counted twice.
fn shells_overlapping(model: &Model, layout: &Layout) -> Vec<String> {
    let mut names = Vec::new();
    for (_, a) in model.areas.iter() {
        let pts: Option<Vec<V3>> = a.joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect();
        let Some(pts) = pts else { continue };
        if pts.is_empty() || pts.iter().any(|p| layout.plane.offset(*p).abs() > layout.tol.max(1e-6 * layout.size)) {
            continue;
        }
        let c2: Vec<V2> = pts.iter().map(|p| layout.plane.to_2d(*p)).collect();
        let (_, c) = area_centroid(&c2);
        if contains(&layout.poly, c) {
            names.push(a.name.clone());
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    let list = if names.len() > 5 { format!("{} and {} more", names[..5].join(", "), names.len() - 5) } else { names.join(", ") };
    vec![format!(
        "shell area(s) {list} cover the load area: if they carry this floor load too (area loads or self weight), it is counted twice; load areas are for floors modelled without shells"
    )]
}

/// The frame and joint loads of `area` (id `id`) from its distribution.
pub fn loads(id: LoadAreaId, area: &LoadArea, dist: &AreaDistribution, model: &Model) -> (Vec<FrameLoad>, Vec<JointLoad>) {
    let n = dist.layout.plane.n;
    let generated = Some(GeneratedBy::LoadArea(id));
    let mut frame_loads = Vec::new();
    let mut joint_loads: BTreeMap<(keystone_core::PatternId, JointId), [f64; 6]> = BTreeMap::new();
    for l in &area.loads {
        // A linear load is distributed for its own field (per unit "value").
        let own;
        let (dist, value) = match &l.linear {
            None => (dist, l.value),
            Some(lin) => {
                if lin.values.iter().all(|v| *v == 0.0) {
                    continue;
                }
                match distribute_field(model, area, Some(lin)) {
                    Ok(d) => {
                        own = d;
                        (&own, 1.0)
                    }
                    Err(_) => continue,
                }
            }
        };
        if !model.patterns.contains(l.pattern) || value == 0.0 || !value.is_finite() {
            continue;
        }
        // (frame direction, factor on the pressure, unit vector for joint loads)
        let components: Vec<(LoadDirection, f64, [f64; 3])> = match l.direction {
            LoadDirection::Gravity => vec![(LoadDirection::Gravity, if l.projected { n[2].abs() } else { 1.0 }, [0.0, 0.0, -1.0])],
            LoadDirection::GlobalX => vec![(LoadDirection::GlobalX, if l.projected { n[0].abs() } else { 1.0 }, [1.0, 0.0, 0.0])],
            LoadDirection::GlobalY => vec![(LoadDirection::GlobalY, if l.projected { n[1].abs() } else { 1.0 }, [0.0, 1.0, 0.0])],
            LoadDirection::GlobalZ => vec![(LoadDirection::GlobalZ, if l.projected { n[2].abs() } else { 1.0 }, [0.0, 0.0, 1.0])],
            LoadDirection::Local3 => [LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ]
                .into_iter()
                .enumerate()
                .filter(|(c, _)| n[*c].abs() > 1e-12)
                .map(|(c, d)| {
                    let mut e = [0.0; 3];
                    e[c] = 1.0;
                    (d, n[c], e)
                })
                .collect(),
            LoadDirection::Local1 | LoadDirection::Local2 => continue,
        };
        for (direction, factor, unit) in components {
            let p = value * factor;
            if p == 0.0 {
                continue;
            }
            for (&frame, pieces) in &dist.frames {
                for r in pieces {
                    let kind = FrameLoadKind::Distributed { direction, start: r.r0, end: r.r1, value_start: p * r.w0, value_end: p * r.w1 };
                    frame_loads.push(FrameLoad { generated, ..FrameLoad::new(l.pattern, frame, kind) });
                }
            }
            for (&joint, &a) in &dist.joints {
                let v = joint_loads.entry((l.pattern, joint)).or_default();
                for c in 0..3 {
                    v[c] += p * a * unit[c];
                }
            }
        }
    }
    let joint_loads = joint_loads
        .into_iter()
        .filter(|(_, v)| v.iter().any(|x| *x != 0.0))
        .map(|((pattern, joint), values)| JointLoad { generated, ..JointLoad::new(pattern, joint, values) })
        .collect();
    (frame_loads, joint_loads)
}
