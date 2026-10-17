//! Free loads on floor load areas: a free load listing a load area
//! ([`keystone_core::FreeLoad::load_areas`]) is carried to the frames along
//! its sides with the load area's own distribution (RFEM: free loads on load
//! transfer surfaces).
//!
//! The load on the area is taken as point forces at quadrature points
//! ([`keystone_core::FreeLoad::load_area_forces`]: degree-5 rules on
//! subdivided triangles for surfaces, 3-point Gauss on pieces of lines; the
//! part over openings is left out). Each force goes where a point load at
//! that place goes under the method:
//! * *one-way*: along the span to the two sides the strip through the point
//!   reaches, shared by the lever rule (the strip spans between them);
//! * *two-way*: to the side whose bisector region holds the point (its
//!   nearest side line), at the foot of the perpendicular;
//! * *tributary*: to the nearest point of the nearest frame (or of the
//!   nearest side stretch when no side has a frame).
//!
//! A stretch without a frame passes its share to the joints at its ends by
//! the lever rule. A concentrated free load becomes point loads on the
//! frames (exact); lines and surfaces are spread linearly onto evenly spaced
//! nodes along each frame and written as piecewise linear distributed loads
//! (the totals and the first moments of the deposits are exact; the shape is
//! within a node spacing). Free moments are not carried (a load area has no
//! stiffness): they are reported and left out.

use super::distribute::AreaDistribution;
use super::geometry::*;
use super::layout::Layout;
use super::openings;
use keystone_core::{Distribution, FrameId, FrameLoad, FrameLoadKind, FreeShape, GeneratedBy, JointId, JointLoad, LoadAreaId, LoadDirection, Model, PatternId};
use std::collections::BTreeMap;

/// Where a point force on the area goes: (side, side coordinate, share).
pub fn receivers_at(layout: &Layout, method: Distribution, sites: &[(usize, usize)], p: V2) -> Vec<(usize, f64, f64)> {
    match method {
        Distribution::OneWay { angle } => {
            let (sn, cs) = angle.to_radians().sin_cos();
            let w = [cs, sn];
            // Crossings of the line through p along the span with the sides.
            // (parameter along the span, side, crossing point)
            type Crossing = Option<(f64, usize, V2)>;
            let (mut behind, mut ahead): (Crossing, Crossing) = (None, None);
            for (k, side) in layout.sides.iter().enumerate() {
                let d = sub2(side.b, side.a);
                let den = cross2(w, d);
                if den.abs() <= 1e-12 * side.length {
                    continue;
                }
                let ap = sub2(side.a, p);
                let t = cross2(ap, d) / den;
                let u = cross2(ap, w) / den;
                if !(-1e-12..=1.0 + 1e-12).contains(&u) {
                    continue;
                }
                let hit = lerp2(side.a, side.b, u.clamp(0.0, 1.0));
                if t <= 0.0 && behind.is_none_or(|b| t > b.0) {
                    behind = Some((t, k, hit));
                }
                if t >= 0.0 && ahead.is_none_or(|a| t < a.0) {
                    ahead = Some((t, k, hit));
                }
            }
            match (behind, ahead) {
                (Some((t1, k1, h1)), Some((t2, k2, h2))) if t2 - t1 > 0.0 => {
                    let (d1, d2) = (-t1, t2);
                    vec![(k1, layout.sides[k1].s(h1), d2 / (d1 + d2)), (k2, layout.sides[k2].s(h2), d1 / (d1 + d2))]
                }
                (Some((_, k, h)), _) | (None, Some((_, k, h))) => vec![(k, layout.sides[k].s(h), 1.0)],
                _ => Vec::new(),
            }
        }
        Distribution::TwoWay if layout.convex => {
            let k = (0..layout.sides.len()).min_by(|&a, &b| layout.sides[a].t(p).total_cmp(&layout.sides[b].t(p))).unwrap_or(0);
            let side = &layout.sides[k];
            vec![(k, side.s(p).clamp(0.0, side.length), 1.0)]
        }
        _ => {
            let mut best: Option<(f64, usize, f64)> = None;
            for &(k, i) in sites {
                let side = &layout.sides[k];
                let st = &side.stretches[i];
                let (t, d) = segment_foot(p, side.point(st.s0), side.point(st.s1));
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, k, st.s0 + t * (st.s1 - st.s0)));
                }
            }
            best.map(|(_, k, s)| vec![(k, s, 1.0)]).unwrap_or_default()
        }
    }
}

/// The (side, stretch) pairs that may receive load under the tributary
/// method: stretches with a frame, or all of them when none has one.
pub fn tributary_sites(layout: &Layout) -> Vec<(usize, usize)> {
    let any = layout.sides.iter().any(|s| s.stretches.iter().any(|t| t.frame.is_some()));
    layout
        .sides
        .iter()
        .enumerate()
        .flat_map(|(k, s)| s.stretches.iter().enumerate().filter(move |(_, t)| t.frame.is_some() || !any).map(move |(i, _)| (k, i)))
        .collect()
}

/// The global directions a force along unit `u` is written in, with the
/// factor of each (gravity when it points straight down).
fn components(u: [f64; 3]) -> Vec<(LoadDirection, f64)> {
    if u[0].abs() <= 1e-12 && u[1].abs() <= 1e-12 && u[2] < 0.0 {
        return vec![(LoadDirection::Gravity, 1.0)];
    }
    [LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ].into_iter().zip(u).filter(|(_, c)| c.abs() > 1e-12).collect()
}

/// What the free loads on one load area give.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeOnArea {
    pub frame_loads: Vec<FrameLoad>,
    pub joint_loads: Vec<JointLoad>,
    pub warnings: Vec<String>,
    /// Per pattern: the resultant of the free loads on the area and of what
    /// was distributed (N, global vectors).
    pub totals: Vec<(PatternId, [f64; 3], [f64; 3])>,
}

/// The frame and joint loads of the free loads acting on load area `id`.
pub fn free_loads(model: &Model, id: LoadAreaId, dist: &AreaDistribution) -> FreeOnArea {
    let mut out = FreeOnArea::default();
    if !model.free_loads.iter().any(|l| l.load_areas.contains(&id)) {
        return out;
    }
    let layout = &dist.layout;
    let sites = tributary_sites(layout);
    let excluded = openings::excluded(model, layout);
    let generated = Some(GeneratedBy::LoadArea(id));
    let in_opening = |p: V2| excluded.triangles.iter().any(|t| contains(t.as_ref(), p) && boundary_distance(t.as_ref(), p) > layout.tol);
    for (k, l) in model.free_loads.iter().enumerate().filter(|(_, l)| l.load_areas.contains(&id) && model.patterns.contains(l.pattern)) {
        let name = format!("free load {} ({})", k + 1, l.type_label().to_lowercase());
        if l.is_moment() {
            out.warnings.push(format!("{name} is a moment: a floor load area has no stiffness to carry it, so it is left out; apply it to a shell area or as joint loads"));
            continue;
        }
        if let Some(p) = l.problem() {
            out.warnings.push(format!("{name} is ignored: {p}"));
            continue;
        }
        let forces: Vec<(V2, [f64; 3])> =
            l.load_area_forces(model, id).into_iter().map(|(p, f)| (layout.plane.to_2d(p), f)).filter(|(p, _)| !in_opening(*p)).collect();
        if forces.is_empty() {
            out.warnings.push(format!("{name} lists this area but its projection misses it (or falls in an opening)"));
            continue;
        }
        let total: [f64; 3] = std::array::from_fn(|c| forces.iter().map(|(_, f)| f[c]).sum());
        let mag = (total[0] * total[0] + total[1] * total[1] + total[2] * total[2]).sqrt();
        let gross: f64 = forces.iter().map(|(_, f)| (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt()).sum();
        if gross <= 0.0 {
            continue;
        }
        // One direction for the whole load (the area is plane).
        let u = forces.iter().map(|(_, f)| *f).find(|f| f.iter().any(|c| *c != 0.0)).map(|f| {
            let n = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
            f.map(|c| c / n)
        });
        let Some(u) = u else { continue };
        let point = matches!(l.shape, FreeShape::Point { .. });
        // Deposits per frame on evenly spaced nodes (lines, surfaces) or point forces.
        let mut nodes: BTreeMap<FrameId, Vec<f64>> = BTreeMap::new();
        let mut points: Vec<(FrameId, f64, f64)> = Vec::new();
        let mut joints: BTreeMap<JointId, f64> = BTreeMap::new();
        let span = layout.size.max(1e-9);
        let node_count = |len: f64| ((len / (span / 40.0)).round() as usize).clamp(4, 40);
        let mut lost = 0.0;
        for (p, f) in &forces {
            let value = f[0] * u[0] + f[1] * u[1] + f[2] * u[2];
            let receivers = receivers_at(layout, dist.method, &sites, *p);
            if receivers.is_empty() {
                lost += value.abs();
            }
            for (side_k, s, share) in receivers {
                let side = &layout.sides[side_k];
                let Some(st) = side.stretches.iter().find(|t| t.s0 - layout.tol <= s && s <= t.s1 + layout.tol).or(side.stretches.last()) else { continue };
                let v = value * share;
                match st.frame {
                    Some(fr) => {
                        let r = fr.relative(s.clamp(st.s0, st.s1));
                        if point {
                            points.push((fr.frame, r, v));
                        } else {
                            let m = node_count(fr.length());
                            let dep = nodes.entry(fr.frame).or_insert_with(|| vec![0.0; m + 1]);
                            let x = r * m as f64;
                            let i0 = (x.floor() as usize).min(m - 1);
                            let frac = x - i0 as f64;
                            dep[i0] += v * (1.0 - frac);
                            dep[i0 + 1] += v * frac;
                        }
                    }
                    None => {
                        let len = st.s1 - st.s0;
                        let t = if len > 0.0 { ((s - st.s0) / len).clamp(0.0, 1.0) } else { 0.5 };
                        *joints.entry(st.j0).or_default() += v * (1.0 - t);
                        *joints.entry(st.j1).or_default() += v * t;
                    }
                }
            }
        }
        if lost > 1e-9 * gross {
            out.warnings.push(format!("part of {name} found no supporting side and is left out"));
        }
        let comps = components(u);
        for (frame, r, v) in points {
            for &(dir, c) in &comps {
                let kind = FrameLoadKind::Point { direction: dir, at: r, value: v * c };
                out.frame_loads.push(FrameLoad { generated, ..FrameLoad::new(l.pattern, frame, kind) });
            }
        }
        for (frame, dep) in nodes {
            let m = dep.len() - 1;
            let len = model.frame_length(frame).max(1e-12);
            let h = len / m as f64;
            let q: Vec<f64> = dep.iter().enumerate().map(|(i, f)| f / if i == 0 || i == m { 0.5 * h } else { h }).collect();
            for i in 0..m {
                if q[i] == 0.0 && q[i + 1] == 0.0 {
                    continue;
                }
                let (r0, r1) = (i as f64 / m as f64, (i + 1) as f64 / m as f64);
                for &(dir, c) in &comps {
                    let kind = FrameLoadKind::Distributed { direction: dir, start: r0, end: r1, value_start: q[i] * c, value_end: q[i + 1] * c };
                    out.frame_loads.push(FrameLoad { generated, ..FrameLoad::new(l.pattern, frame, kind) });
                }
            }
        }
        for (joint, v) in joints {
            if v != 0.0 {
                let values = [u[0] * v, u[1] * v, u[2] * v, 0.0, 0.0, 0.0];
                out.joint_loads.push(JointLoad { generated, ..JointLoad::new(l.pattern, joint, values) });
            }
        }
        let carried = total.map(|c| c * if gross > 0.0 { 1.0 - lost / gross } else { 1.0 });
        match out.totals.iter_mut().find(|t| t.0 == l.pattern) {
            Some(t) => {
                for c in 0..3 {
                    t.1[c] += total[c];
                    t.2[c] += carried[c];
                }
            }
            None => out.totals.push((l.pattern, total, carried)),
        }
        let _ = mag;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area_to_frame::{distribute, update};
    use keystone_core::{FreeLoad, FreePlane, FreeShape, PatternType};

    /// A 6 m × 4 m floor load area on four beams at Z = 3 (corners on
    /// column joints), distributed `method`.
    fn floor(method: Distribution) -> (Model, LoadAreaId, PatternId, [FrameId; 4]) {
        let mut m = keystone_core::Model::new("floor");
        let mat = m.materials.insert(keystone_core::Material::steel("S", 355e6, 490e6));
        let sec = m.sections.insert(keystone_core::FrameSection::new("B", mat, keystone_core::SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let c = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 3.0], [0.0, 4.0, 3.0]].map(|p| m.add_joint(p));
        let beams = [m.add_frame(c[0], c[1], sec), m.add_frame(c[1], c[2], sec), m.add_frame(c[2], c[3], sec), m.add_frame(c[3], c[0], sec)];
        let p = m.add_pattern("Q", PatternType::Live, 0.0);
        let la = m.add_load_area(c.to_vec(), method, Vec::new());
        (m, la, p, beams)
    }

    /// Σ of the generated loads (vector) and their moment about the origin.
    fn resultant(m: &Model) -> ([f64; 3], [f64; 3]) {
        let (mut f, mut mo) = ([0.0; 3], [0.0; 3]);
        let mut add = |p: [f64; 3], v: [f64; 3]| {
            for c in 0..3 {
                f[c] += v[c];
            }
            mo[0] += p[1] * v[2] - p[2] * v[1];
            mo[1] += p[2] * v[0] - p[0] * v[2];
            mo[2] += p[0] * v[1] - p[1] * v[0];
        };
        let unit = |d: LoadDirection| d.global_vector().unwrap();
        for l in m.frame_loads.iter() {
            let (a, b) = m.frame_endpoints(l.frame);
            let at = |r: f64| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * r);
            let len = m.frame_length(l.frame);
            match l.kind {
                FrameLoadKind::Point { direction, at: r, value } => add(at(r), unit(direction).map(|c| c * value)),
                FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                    // Exact for linear pieces: the trapezoid's resultant at its centroid.
                    let w = 0.5 * (value_start + value_end) * (end - start) * len;
                    if w != 0.0 {
                        let x = start + (end - start) * (value_start + 2.0 * value_end) / (3.0 * (value_start + value_end));
                        add(at(x), unit(direction).map(|c| c * w));
                    }
                }
                _ => {}
            }
        }
        for l in m.joint_loads.iter() {
            add(m.joints[l.joint].position, [l.values[0], l.values[1], l.values[2]]);
        }
        (f, mo)
    }

    #[test]
    fn point_load_on_a_two_way_floor() {
        let (mut m, la, p, beams) = floor(Distribution::TwoWay);
        // 10 kN at (1, 1.5): nearest side is y = 0 (t = 1.5 > x = 1? no: x = 1 is nearer).
        let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [1.0, 1.5] }, [10.0e3, 0.0], LoadDirection::Gravity);
        l.load_areas = vec![la];
        m.free_loads.push(l);
        update(&mut m);
        let pts: Vec<&FrameLoad> = m.frame_loads.iter().collect();
        assert_eq!(pts.len(), 1);
        // The side x = 0 is beam 4 (joint 4 → joint 1, from y = 4 to y = 0): at y = 1.5 → r = 2.5/4.
        assert_eq!(pts[0].frame, beams[3]);
        assert!(matches!(pts[0].kind, FrameLoadKind::Point { direction: LoadDirection::Gravity, at, value } if (at - 0.625).abs() < 1e-12 && value == 10.0e3));
        let (f, mo) = resultant(&m);
        assert!((f[2] + 10.0e3).abs() < 1e-6);
        // The force moved to the beam: its moment about X equals that of the load (y = 1.5).
        assert!((mo[0] + 10.0e3 * 1.5).abs() < 1e-6, "{mo:?}");
    }

    #[test]
    fn one_way_lever_rule_and_surface_totals() {
        let (mut m, la, p, beams) = floor(Distribution::OneWay { angle: 0.0 });
        // A point at x = 1.5 on a span along X of 6 m: 3/4 to x = 0, 1/4 to x = 6.
        let mut pt = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [1.5, 2.0] }, [8.0e3, 0.0], LoadDirection::Gravity);
        pt.load_areas = vec![la];
        m.free_loads.push(pt);
        update(&mut m);
        let on = |f: FrameId| -> f64 {
            m.frame_loads.iter().filter(|l| l.frame == f).map(|l| match l.kind {
                FrameLoadKind::Point { value, .. } => value,
                _ => 0.0,
            }).sum()
        };
        assert!((on(beams[3]) - 6.0e3).abs() < 1e-6 && (on(beams[1]) - 2.0e3).abs() < 1e-6);
        // A rotated rectangle of 5 kN/m² over part of the floor: the total and its moments are kept.
        m.free_loads.clear();
        let mut r = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 1.0], to: [3.0, 2.0] }, [5.0e3, 0.0], LoadDirection::Gravity);
        r.rotation = 30.0;
        r.load_areas = vec![la];
        m.free_loads.push(r);
        update(&mut m);
        let (f, mo) = resultant(&m);
        let w = 5.0e3 * 2.0;
        assert!((f[2] + w).abs() < 1e-6 * w, "{f:?}");
        // The rectangle's centroid (2, 1.5) stays where it is under the rotation;
        // the lever rule keeps the moment about Y (along the span) exactly.
        assert!((mo[1] - w * 2.0).abs() < 1e-6 * w, "{mo:?}");
        // Across the span the force moves along the beams it reaches: still exact for the
        // deposits' first moments.
        assert!((mo[0] + w * 1.5).abs() < 1e-3 * w, "{mo:?}");
        let _ = distribute;
    }
}
