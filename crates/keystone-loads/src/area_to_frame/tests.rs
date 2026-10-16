//! Hand-calculation tests of the distribution methods (unit pressure unless
//! stated): rectangle one-way and two-way, split and partial beams, sides
//! without a beam, an L-shaped cell by tributary areas, sloped roofs, cells
//! and the stale check.

use super::*;
use keystone_core::*;

const Z: f64 = 3.0;

/// A model with a beam along every side of the polygon `pts` (level `z`).
fn floor_at(pts: &[[f64; 2]], z: f64) -> (Model, Vec<JointId>, Vec<FrameId>) {
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let beam = m.sections.find("BEAM").unwrap();
    let joints: Vec<JointId> = pts.iter().map(|p| m.add_joint([p[0], p[1], z])).collect();
    let n = joints.len();
    let frames = (0..n).map(|k| m.add_frame(joints[k], joints[(k + 1) % n], beam)).collect();
    (m, joints, frames)
}

fn floor(pts: &[[f64; 2]]) -> (Model, Vec<JointId>, Vec<FrameId>) {
    floor_at(pts, Z)
}

fn live(m: &Model) -> PatternId {
    m.patterns.find("LIVE").unwrap()
}

fn area(m: &mut Model, joints: Vec<JointId>, d: Distribution, p: f64) -> LoadAreaId {
    let pattern = live(m);
    m.add_load_area(joints, d, vec![LoadAreaLoad { pattern, value: p, direction: LoadDirection::Gravity, projected: false }])
}

/// Load per unit pressure carried by a frame (m²).
fn frame_total(d: &AreaDistribution, m: &Model, f: FrameId) -> f64 {
    let len = m.frame_length(f);
    d.frames.get(&f).map(|p| p.iter().map(|r| 0.5 * (r.w0 + r.w1) * (r.r1 - r.r0) * len).sum()).unwrap_or(0.0)
}

/// Line load (per unit pressure) on a frame at relative position `r`.
fn w_at(d: &AreaDistribution, f: FrameId, r: f64) -> f64 {
    d.frames[&f].iter().filter(|p| p.r0 - 1e-12 <= r && r <= p.r1 + 1e-12).map(|p| p.w0 + (p.w1 - p.w0) * (r - p.r0) / (p.r1 - p.r0)).fold(0.0, f64::max)
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * b.abs().max(1.0)
}

const RECT: [[f64; 2]; 4] = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]];

#[test]
fn rectangle_two_way_trapezoids_and_triangles() {
    // 6 × 5 m: long sides get trapezoids with peak p·5/2 = 2.5 over the
    // middle 1 m (45° ramps of 2.5 m), short sides triangles with peak 2.5.
    // Long side: 2.5·(6 − 2.5) = 8.75 m²; short side 5·2.5/2 = 6.25 m²;
    // 2·8.75 + 2·6.25 = 30 = 6·5.
    let (mut m, j, f) = floor(&RECT);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert!(close(frame_total(&d, &m, f[0]), 8.75, 1e-12) && close(frame_total(&d, &m, f[2]), 8.75, 1e-12));
    assert!(close(frame_total(&d, &m, f[1]), 6.25, 1e-12) && close(frame_total(&d, &m, f[3]), 6.25, 1e-12));
    assert!(close(d.total(), 30.0, 1e-12));
    // Shapes: three pieces on a long side, two on a short one.
    let long = &d.frames[&f[0]];
    assert_eq!(long.len(), 3, "{long:?}");
    assert!(close(long[0].r1 * 6.0, 2.5, 1e-12) && close(long[0].w1, 2.5, 1e-12) && long[0].w0.abs() < 1e-12);
    assert!(close(long[1].w0, 2.5, 1e-12) && close(long[1].w1, 2.5, 1e-12));
    let short = &d.frames[&f[1]];
    assert_eq!(short.len(), 2);
    assert!(close(w_at(&d, f[1], 0.5), 2.5, 1e-12) && w_at(&d, f[1], 0.0).abs() < 1e-12);
    // The tributary map covers the area.
    let mapped: f64 = d.regions.iter().map(|r| geometry::area_centroid(&r.polygon.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>()).0).sum();
    assert!(close(mapped, 30.0, 1e-9));
    // A square: four triangles with peak L/2.
    let (mut m, j, f) = floor(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    for k in 0..4 {
        assert!(close(frame_total(&d, &m, f[k]), 4.0, 1e-12) && close(w_at(&d, f[k], 0.5), 2.0, 1e-12));
    }
}

#[test]
fn rectangle_one_way_both_directions() {
    // Span along X: the beams parallel to Y (x = 0 and 6) carry p·6/2 = 3
    // over 5 m each; the X beams nothing. Span along Y: X beams carry
    // p·5/2 = 2.5 over 6 m.
    let (mut m, j, f) = floor(&RECT);
    let id = area(&mut m, j.clone(), Distribution::OneWay { angle: 0.0 }, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(!d.frames.contains_key(&f[0]) && !d.frames.contains_key(&f[2]));
    for k in [1, 3] {
        assert_eq!(d.frames[&f[k]].len(), 1);
        assert!(close(w_at(&d, f[k], 0.0), 3.0, 1e-12) && close(w_at(&d, f[k], 1.0), 3.0, 1e-12));
    }
    assert!(close(d.total(), 30.0, 1e-12));
    m.load_areas[id].distribution = Distribution::OneWay { angle: 90.0 };
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(frame_total(&d, &m, f[0]), 15.0, 1e-12) && close(w_at(&d, f[2], 0.3), 2.5, 1e-12));
    assert!(!d.frames.contains_key(&f[1]) && !d.frames.contains_key(&f[3]));
    // A skewed span (30°): every side gets load, totals still exact.
    m.load_areas[id].distribution = Distribution::OneWay { angle: 30.0 };
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(d.total(), 30.0, 1e-12));
}

#[test]
fn split_beams_and_member_sets_get_their_share() {
    // The first long side is two frames (split at x = 2): the trapezoid is
    // cut at the joint and written in each frame's coordinates.
    let (mut m, j, f) = floor(&RECT);
    let at = m.add_joint([2.0, 0.0, Z]);
    let mid = keystone_core::edit::mesh::split_frame(&mut m, f[0], at, 2.0 / 6.0);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    let (a, b) = (frame_total(&d, &m, f[0]), frame_total(&d, &m, mid));
    // 0..2 m of the ramp: 2·2/2 = 2 m²; the rest 8.75 − 2 = 6.75 m².
    assert!(close(a, 2.0, 1e-12) && close(b, 6.75, 1e-12), "{a} {b}");
    assert!(close(w_at(&d, f[0], 1.0), 2.0, 1e-12) && close(w_at(&d, mid, 0.0), 2.0, 1e-12));
    assert!(close(d.total(), 30.0, 1e-12));
    // A frame running the other way (joint i at x = 6) gets mirrored coordinates.
    let (mut m, j, f) = floor(&RECT);
    let fr = m.frames[f[0]].clone();
    m.frames[f[0]].joint_i = fr.joint_j;
    m.frames[f[0]].joint_j = fr.joint_i;
    let id = area(&mut m, j, Distribution::OneWay { angle: 30.0 }, 1.0);
    let d1 = distribute(&m, &m.load_areas[id]).unwrap();
    let (m2, j2, _) = floor(&RECT);
    let mut m2 = m2;
    let id2 = area(&mut m2, j2, Distribution::OneWay { angle: 30.0 }, 1.0);
    let d2 = distribute(&m2, &m2.load_areas[id2]).unwrap();
    for r in [0.1, 0.4, 0.8] {
        assert!(close(w_at(&d1, f[0], r), w_at(&d2, f[0], 1.0 - r), 1e-12));
    }
}

#[test]
fn side_without_beam_goes_to_corner_joints() {
    // Two-way, the short side at x = 0 has no beam: its triangle (6.25 m²)
    // goes to its corner joints by the lever rule, 3.125 each.
    let (mut m, j, f) = floor(&RECT);
    m.delete_frames(&[f[3]].into());
    let id = area(&mut m, j.clone(), Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(d.joints[&j[0]], 3.125, 1e-12) && close(d.joints[&j[3]], 3.125, 1e-12));
    assert!(d.warnings.iter().any(|w| w.contains("has no frame")), "{:?}", d.warnings);
    assert!(close(d.total(), 30.0, 1e-12));
    // One-way along X: that side's strip ends carry 3·5 = 15 m², 7.5 each.
    m.load_areas[id].distribution = Distribution::OneWay { angle: 0.0 };
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(d.joints[&j[0]], 7.5, 1e-12) && close(d.joints[&j[3]], 7.5, 1e-12));
    // Tributary: the remaining beams carry everything, no point loads.
    m.load_areas[id].distribution = Distribution::Tributary;
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(d.joints.is_empty());
    assert!(close(d.total(), 30.0, 1e-9));
    // Nearest beam: the opposite short beam keeps its triangle (6.25), the
    // long beams share the rest, (30 − 6.25)/2 = 11.875 each (sampled).
    let (t0, t1, t2) = (frame_total(&d, &m, f[0]), frame_total(&d, &m, f[1]), frame_total(&d, &m, f[2]));
    assert!(close(t1, 6.25, 0.002) && close(t0, 11.875, 0.002) && close(t0, t2, 1e-9), "{t0} {t1} {t2}");
    // Applied loads: totals per pattern match area × pressure exactly.
    let g = compute(&m);
    let t = &g.reports[0].totals[0];
    assert!(close(t.distributed, t.applied, 1e-9) && close(t.applied, 30.0, 1e-12));
}

#[test]
fn partial_beam_along_a_side() {
    // The long side y = 0 has a beam from x = 0 to 4 only; x = 4..6 has
    // none. Two-way: the frame takes 0..4 of the trapezoid, joints at x = 4
    // and the corner x = 6 take the rest by the lever rule.
    let (mut m, j, f) = floor(&RECT);
    let x4 = m.add_joint([4.0, 0.0, Z]);
    m.frames[f[0]].joint_j = x4;
    let id = area(&mut m, j.clone(), Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    // On the frame (L = 4): ramp 0..2.5 (3.125) + flat 2.5..3.5 (2.5) +
    // down-ramp 3.5..4 from 2.5 to 2.0 (1.125) = 6.75 m².
    assert!(close(frame_total(&d, &m, f[0]), 6.75, 1e-12));
    // Stretch 4..6: q from 2 to 0, total 2 m²; centroid at 4 + 2/3:
    // joint at x = 4 gets 2·(1 − 1/3) = 4/3, the corner 2/3.
    assert!(close(d.joints[&x4], 4.0 / 3.0, 1e-12) && close(d.joints[&j[1]], 2.0 / 3.0, 1e-12));
    assert!(close(d.total(), 30.0, 1e-12));
}

/// L-shape symmetric about the line x = y, beams on all sides.
const ELL: [[f64; 2]; 6] = [[0.0, 0.0], [6.0, 0.0], [6.0, 3.0], [3.0, 3.0], [3.0, 6.0], [0.0, 6.0]];

#[test]
fn l_shaped_cell_by_tributary_areas() {
    let (mut m, j, f) = floor(&ELL);
    let id = area(&mut m, j.clone(), Distribution::Tributary, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    // Area 6·6 − 3·3 = 27, conserved exactly.
    assert!(close(d.layout.area, 27.0, 1e-12));
    assert!(close(d.total(), 27.0, 1e-9), "{}", d.total());
    // Mirror pairs about x = y: bottom (f0) ↔ left (f5), right end (f1) ↔
    // top end (f4), inner sides f2 ↔ f3.
    for (a, b) in [(0, 5), (1, 4), (2, 3)] {
        let (ta, tb) = (frame_total(&d, &m, f[a]), frame_total(&d, &m, f[b]));
        assert!(close(ta, tb, 1e-9), "{a}: {ta} vs {b}: {tb}");
    }
    // Ends of the legs (3 m wide): about the triangle 3·1.5/2 = 2.25 of a
    // two-way cell, within the sampling.
    assert!((frame_total(&d, &m, f[1]) - 2.25).abs() < 0.01, "{}", frame_total(&d, &m, f[1]));
    // Two-way falls back to tributary on a concave cell.
    m.load_areas[id].distribution = Distribution::TwoWay;
    let d2 = distribute(&m, &m.load_areas[id]).unwrap();
    assert_eq!(d2.method, Distribution::Tributary);
    assert!(d2.warnings.iter().any(|w| w.contains("concave")));
    // One-way on a concave cell is exact: along X, f1 (x = 6, 3 m) gets
    // p·6/2 over y = 0..3 = 9; f5 (x = 0, 6 m) gets 9 + p·3/2·3 = 13.5;
    // f3 (x = 3, y = 3..6) gets 4.5.
    m.load_areas[id].distribution = Distribution::OneWay { angle: 0.0 };
    let d3 = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(frame_total(&d3, &m, f[1]), 9.0, 1e-12));
    assert!(close(frame_total(&d3, &m, f[5]), 13.5, 1e-12));
    assert!(close(frame_total(&d3, &m, f[3]), 4.5, 1e-12));
    assert!(close(d3.total(), 27.0, 1e-12));
}

#[test]
fn irregular_convex_cell_by_angle_bisectors() {
    // A trapezoid: totals exact, all sides loaded, tributary equals two-way.
    let (mut m, j, f) = floor(&[[0.0, 0.0], [8.0, 0.0], [6.0, 4.0], [1.0, 4.0]]);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(d.total(), 26.0, 1e-12));
    assert!(f.iter().all(|x| frame_total(&d, &m, *x) > 0.0));
    m.load_areas[id].distribution = Distribution::Tributary;
    let t = distribute(&m, &m.load_areas[id]).unwrap();
    assert_eq!(t.frames, d.frames);
    // A triangle: regions meet at the incentre.
    let (mut m, j, _) = floor(&[[0.0, 0.0], [3.0, 0.0], [0.0, 4.0]]);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(d.total(), 6.0, 1e-12));
}

#[test]
fn sloped_roof_true_and_projected_area() {
    // A roof 6 m wide (in X), rising 3 m over 4 m in Y: true area 6·5 = 30,
    // plan area 24. Gravity per true area gives 30, projected (snow) 24.
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let beam = m.sections.find("BEAM").unwrap();
    let pts = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 6.0], [0.0, 4.0, 6.0]];
    let j: Vec<JointId> = pts.iter().map(|p| m.add_joint(*p)).collect();
    for k in 0..4 {
        m.add_frame(j[k], j[(k + 1) % 4], beam);
    }
    let pattern = live(&m);
    let load = |projected| LoadAreaLoad { pattern, value: 1.0, direction: LoadDirection::Gravity, projected };
    m.add_load_area(j.clone(), Distribution::OneWay { angle: 90.0 }, vec![load(false)]);
    m.add_load_area(j.clone(), Distribution::OneWay { angle: 90.0 }, vec![load(true)]);
    let g = compute(&m);
    assert!(close(g.reports[0].totals[0].distributed, 30.0, 1e-12));
    assert!(close(g.reports[1].totals[0].distributed, 24.0, 1e-12));
    // The span along the slope (local 2) loads the eaves and the ridge beams.
    let eaves = m.frame_between(j[0], j[1]).unwrap();
    let d = &g.distributions[&m.load_areas.first_id().unwrap()];
    assert!(close(frame_total(d, &m, eaves), 15.0, 1e-12));
    // Normal pressure (local 3) on the roof: resultant 30, with X = 0.
    let mut m2 = m.clone();
    m2.load_areas.retain(|_, _| false);
    m2.add_load_area(j, Distribution::TwoWay, vec![LoadAreaLoad { pattern, value: 1.0, direction: LoadDirection::Local3, projected: false }]);
    let g = compute(&m2);
    assert!(close(g.reports[0].totals[0].distributed, 30.0, 1e-12));
    assert!(g.frame_loads.iter().all(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::GlobalY | LoadDirection::GlobalZ, .. })));
}

#[test]
fn generated_loads_are_marked_and_stale_checked() {
    let (mut m, j, f) = floor(&RECT);
    let id = area(&mut m, j.clone(), Distribution::TwoWay, 2.0e3);
    m.add_frame_load(live(&m), f[0], FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e3));
    assert!(is_stale(&m));
    let (g, a) = update(&mut m);
    assert!(a.changed && a.frame_loads == 10 && g.messages().is_empty());
    assert!(m.frame_loads.iter().filter(|l| l.generated == Some(GeneratedBy::LoadArea(id))).count() == 10);
    assert_eq!(m.frame_loads.iter().filter(|l| l.generated.is_none()).count(), 1, "the user's load stays");
    assert!(!is_stale(&m));
    let (_, a) = update(&mut m);
    assert!(!a.changed, "nothing to do the second time");
    // Moving a corner makes the loads stale.
    m.joints[j[2]].position = [7.0, 5.0, Z];
    assert!(is_stale(&m));
    update(&mut m);
    assert!(!is_stale(&m));
    // Deleting the load area removes its loads; deleting a pattern its loads.
    m.delete_load_areas(&[id].into());
    assert!(m.frame_loads.iter().all(|l| l.generated.is_none()) && !is_stale(&m));
}

#[test]
fn shells_and_inner_frames_are_reported() {
    let (mut m, j, _) = floor(&RECT);
    let beam = m.sections.find("BEAM").unwrap();
    let a = m.add_joint([3.0, 0.0, Z]);
    let b = m.add_joint([3.0, 5.0, Z]);
    let inner = m.add_frame(a, b, beam);
    let id = area(&mut m, j.clone(), Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(d.warnings.iter().any(|w| w.contains("lie inside")), "{:?}", d.warnings);
    m.delete_frames(&[inner].into());
    let shell = m.shell_sections.insert(ShellSection::new("SLAB", m.materials.first_id().unwrap(), ShellKind::Shell, 0.2));
    m.add_area(j, shell);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(d.warnings.iter().any(|w| w.contains("counted twice")), "{:?}", d.warnings);
}

#[test]
fn cells_from_a_beam_grid() {
    // Two bays by one, plus a secondary beam framing into the middle of the
    // long girders of the first bay (T-junctions, girders not split).
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let beam = m.sections.find("BEAM").unwrap();
    let p = |m: &mut Model, x: f64, y: f64| m.joint_at_or_add([x, y, Z], 1e-9);
    let (a, b, c) = (p(&mut m, 0.0, 0.0), p(&mut m, 6.0, 0.0), p(&mut m, 12.0, 0.0));
    let (d, e, g) = (p(&mut m, 0.0, 5.0), p(&mut m, 6.0, 5.0), p(&mut m, 12.0, 5.0));
    for (i, k) in [(a, b), (b, c), (d, e), (e, g), (a, d), (b, e), (c, g)] {
        m.add_frame(i, k, beam);
    }
    let all: std::collections::BTreeSet<FrameId> = m.frames.ids().collect();
    let (cells, msgs) = cells_of_frames(&m, &all);
    assert_eq!(cells.len(), 2, "{msgs:?}");
    // A secondary beam at x = 3 between the girders (which are not split).
    let s1 = p(&mut m, 3.0, 0.0);
    let s2 = p(&mut m, 3.0, 5.0);
    m.add_frame(s1, s2, beam);
    let all: std::collections::BTreeSet<FrameId> = m.frames.ids().collect();
    let (cells, msgs) = cells_of_frames(&m, &all);
    assert_eq!(cells.len(), 3, "{msgs:?}");
    let cell = cell_at(&m, [1.0, 1.0, Z], [0.0, 0.0, 1.0]).unwrap();
    let mut sorted = cell.clone();
    sorted.sort();
    let mut want = vec![a, s1, s2, d];
    want.sort();
    assert_eq!(sorted, want);
    // The girder a–b carries the cells on both sides of the secondary beam.
    let pattern = live(&m);
    for c in &cells {
        m.add_load_area(c.clone(), Distribution::OneWay { angle: 0.0 }, vec![LoadAreaLoad { pattern, value: 1.0, direction: LoadDirection::Gravity, projected: false }]);
    }
    let g = compute(&m);
    assert!(g.messages().is_empty(), "{:?}", g.messages());
    let girder = m.frame_between(a, b).unwrap();
    // Span along X: girders get nothing, the cross beams p·span/2.
    assert!(g.frame_loads.iter().all(|l| l.frame != girder));
    let secondary = m.frame_between(s1, s2).unwrap();
    let on_secondary: f64 = g.frame_loads.iter().filter(|l| l.frame == secondary).map(|l| match l.kind {
        FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => 0.5 * (value_start + value_end) * (end - start) * 5.0,
        _ => 0.0,
    }).sum();
    // 3/2 from each side over 5 m.
    assert!(close(on_secondary, 15.0, 1e-12), "{on_secondary}");
    // No cell where there are no frames; a crossing without a joint is refused.
    assert!(cell_at(&m, [20.0, 1.0, Z], [0.0, 0.0, 1.0]).is_err());
    let x1 = p(&mut m, 9.0, -1.0);
    let x2 = p(&mut m, 9.0, 6.0);
    m.add_frame(x1, x2, beam);
    let err = cell_at(&m, [10.0, 1.0, Z], [0.0, 0.0, 1.0]).unwrap_err();
    assert!(err.contains("without a joint"), "{err}");
}

#[test]
fn sloped_cells_from_rafters_and_purlins() {
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let beam = m.sections.find("BEAM").unwrap();
    // Rafters at x = 0, 4, 8 from y = 0 (z = 3) to y = 4 (z = 5); purlins
    // along X at the eaves and the ridge.
    let mut eave = Vec::new();
    let mut ridge = Vec::new();
    for x in [0.0, 4.0, 8.0] {
        let a = m.add_joint([x, 0.0, 3.0]);
        let b = m.add_joint([x, 4.0, 5.0]);
        m.add_frame(a, b, beam);
        eave.push(a);
        ridge.push(b);
    }
    for k in 0..2 {
        m.add_frame(eave[k], eave[k + 1], beam);
        m.add_frame(ridge[k], ridge[k + 1], beam);
    }
    let all: std::collections::BTreeSet<FrameId> = m.frames.ids().collect();
    let (cells, msgs) = cells_of_frames(&m, &all);
    assert_eq!(cells.len(), 2, "{msgs:?}");
}

/// Adds an opening with the given plan corners at level `Z`.
fn opening(m: &mut Model, pts: &[[f64; 2]]) -> OpeningId {
    let joints = pts.iter().map(|p| m.add_joint([p[0], p[1], Z])).collect();
    m.add_opening(joints)
}

#[test]
fn openings_are_left_out_of_the_distributed_area() {
    // 6 × 5 m with a central 2 × 2 m opening: 26 m² are distributed by
    // every method, symmetric sides share alike, and a warning names it.
    for d in [Distribution::TwoWay, Distribution::OneWay { angle: 0.0 }, Distribution::OneWay { angle: 90.0 }, Distribution::Tributary] {
        let (mut m, j, f) = floor(&RECT);
        opening(&mut m, &[[2.0, 1.5], [4.0, 1.5], [4.0, 3.5], [2.0, 3.5]]);
        let id = area(&mut m, j.clone(), d, 1.0);
        let dist = distribute(&m, &m.load_areas[id]).unwrap();
        assert!(close(dist.total(), 26.0, 1e-9), "{d:?}: {}", dist.total());
        assert!(dist.warnings.iter().any(|w| w.contains("opening(s) 1") && w.contains("26.000")), "{d:?}: {:?}", dist.warnings);
        let tol = if d == Distribution::Tributary { 2e-2 } else { 1e-9 };
        assert!(close(frame_total(&dist, &m, f[0]), frame_total(&dist, &m, f[2]), tol), "{d:?}");
        assert!(close(frame_total(&dist, &m, f[1]), frame_total(&dist, &m, f[3]), tol), "{d:?}");
        for pieces in dist.frames.values() {
            assert!(pieces.iter().all(|p| p.w0 >= -1e-9 && p.w1 >= -1e-9), "{d:?}: negative load {pieces:?}");
        }
        // The generated loads add up to the net area times the pressure.
        let (fl, jl) = distribute::loads(id, &m.load_areas[id], &dist, &m);
        let frames: f64 = fl
            .iter()
            .map(|l| match l.kind {
                FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => {
                    0.5 * (value_start + value_end) * (end - start) * m.frame_length(l.frame)
                }
                _ => 0.0,
            })
            .sum();
        let sum = frames + jl.iter().map(|l| -l.values[2]).sum::<f64>();
        assert!(close(sum, 26.0, 1e-9), "{d:?}: {sum}");
    }
    // One-way along X: strips through the opening lose its 2 m, half at each end.
    let (mut m, j, f) = floor(&RECT);
    opening(&mut m, &[[2.0, 1.5], [4.0, 1.5], [4.0, 3.5], [2.0, 3.5]]);
    let id = area(&mut m, j, Distribution::OneWay { angle: 0.0 }, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(w_at(&d, f[1], 0.1), 3.0, 1e-9) && close(w_at(&d, f[1], 0.5), 2.0, 1e-9));
    // Off centre: the lever rule. Opening at x ∈ [0.5, 1.5]: the end at
    // x = 0 loses 1 − (1.5² − 0.5²)/12 = 5/6, the far end 1/6.
    let (mut m, j, f) = floor(&RECT);
    opening(&mut m, &[[0.5, 1.5], [1.5, 1.5], [1.5, 3.5], [0.5, 3.5]]);
    let id = area(&mut m, j, Distribution::OneWay { angle: 0.0 }, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(w_at(&d, f[3], 0.5), 3.0 - 5.0 / 6.0, 1e-9), "{}", w_at(&d, f[3], 0.5));
    assert!(close(w_at(&d, f[1], 0.5), 3.0 - 1.0 / 6.0, 1e-9), "{}", w_at(&d, f[1], 0.5));
    assert!(close(d.total(), 28.0, 1e-9));
    // Two-way: the long side under the opening loses the chord of the
    // opening across its bisector region: at x = 3 the region reaches
    // y = 2.5 and the opening covers y ∈ [1.5, 2.5], so 2.5 − 1 = 1.5.
    let (mut m, j, f) = floor(&RECT);
    opening(&mut m, &[[2.0, 1.5], [4.0, 1.5], [4.0, 3.5], [2.0, 3.5]]);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(close(w_at(&d, f[0], 0.5), 1.5, 1e-9), "{}", w_at(&d, f[0], 0.5));
    // An opening elsewhere (another level) changes nothing.
    let (mut m, j, _) = floor(&RECT);
    let o: Vec<JointId> = [[2.0, 1.5], [4.0, 1.5], [4.0, 3.5]].iter().map(|p| m.add_joint([p[0], p[1], Z + 3.0])).collect();
    m.add_opening(o);
    let id = area(&mut m, j, Distribution::TwoWay, 1.0);
    let d = distribute(&m, &m.load_areas[id]).unwrap();
    assert!(d.warnings.is_empty() && close(d.total(), 30.0, 1e-12));
}
