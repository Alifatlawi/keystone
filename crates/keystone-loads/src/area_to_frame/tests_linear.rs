//! Hand-calculation tests of non-uniform (linear) pressures on load areas:
//! one-way and two-way side loads, beam reactions and midspan moments,
//! totals (= ∫p dA) and first moments with every method, with and without
//! openings.

use super::*;
use keystone_core::*;

const Z: f64 = 3.0;

fn floor(pts: &[[f64; 2]]) -> (Model, Vec<JointId>, Vec<FrameId>) {
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let beam = m.sections.find("BEAM").unwrap();
    let joints: Vec<JointId> = pts.iter().map(|p| m.add_joint([p[0], p[1], Z])).collect();
    let n = joints.len();
    let frames = (0..n).map(|k| m.add_frame(joints[k], joints[(k + 1) % n], beam)).collect();
    (m, joints, frames)
}

fn linear_area(m: &mut Model, joints: Vec<JointId>, d: Distribution, field: LinearPressure) -> LoadAreaId {
    let pattern = m.patterns.find("LIVE").unwrap();
    m.add_load_area(joints, d, vec![LoadAreaLoad::varying(pattern, field, LoadDirection::Gravity)])
}

fn dist_of(m: &Model, id: LoadAreaId) -> AreaDistribution {
    let a = &m.load_areas[id];
    distribute::distribute_field(m, a, a.loads[0].linear.as_ref()).unwrap()
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * b.abs().max(1.0)
}

/// A frame's line load as (x0, x1, w0, w1) along it, m from joint i.
fn parts(d: &AreaDistribution, m: &Model, f: FrameId) -> Vec<(f64, f64, f64, f64)> {
    let len = m.frame_length(f);
    d.frames.get(&f).map(|p| p.iter().map(|r| (r.r0 * len, r.r1 * len, r.w0, r.w1)).collect()).unwrap_or_default()
}

/// Total, the reactions at i and j of a simple span, and the bending moment at `x`.
fn beam(d: &AreaDistribution, m: &Model, f: FrameId, x: f64) -> (f64, f64, f64, f64) {
    let len = m.frame_length(f);
    let ps = parts(d, m, f);
    let total: f64 = ps.iter().map(|&(a, b, w0, w1)| 0.5 * (w0 + w1) * (b - a)).sum();
    // ∫ s·q ds (Simpson, exact for the linear × linear integrand).
    let first: f64 = ps.iter().map(|&(a, b, w0, w1)| (b - a) / 6.0 * (a * w0 + 4.0 * 0.5 * (a + b) * 0.5 * (w0 + w1) + b * w1)).sum();
    let rj = first / len;
    let ri = total - rj;
    let mut left = 0.0;
    for &(a, b, w0, w1) in &ps {
        if a >= x {
            continue;
        }
        let e = b.min(x);
        let we = w0 + (w1 - w0) * (e - a) / (b - a);
        let g = |s: f64, w: f64| w * (x - s);
        let (sm, wm) = (0.5 * (a + e), 0.5 * (w0 + we));
        left += (e - a) / 6.0 * (g(a, w0) + 4.0 * g(sm, wm) + g(e, we));
    }
    (total, ri, rj, ri * x - left)
}

const RECT: [[f64; 2]; 4] = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]];

#[test]
fn one_way_pressure_along_the_span() {
    // 6 × 5 m spanning along X, p = 2 at x = 0 to 8 at x = 6 (p = 2 + x).
    // A strip is a simple span: the end at x = 0 gets c·(2pA + pB)/6 =
    // 6·(4 + 8)/6 = 12, the end at x = 6 gets 6·(2 + 16)/6 = 18 per metre.
    // Totals 60 + 90 = 150 = 5 (mean) × 30 m²; moment about x = 0:
    // 90·6 = 540 = 5·∫(2 + x)·x dx over 0…6.
    let (mut m, j, f) = floor(&RECT);
    let id = linear_area(&mut m, j, Distribution::OneWay { angle: 0.0 }, LinearPressure::along_axis(0, 0.0, 2.0, 6.0, 8.0));
    let d = dist_of(&m, id);
    assert!(!d.frames.contains_key(&f[0]) && !d.frames.contains_key(&f[2]));
    let (t3, ..) = beam(&d, &m, f[3], 2.5);
    let (t1, ..) = beam(&d, &m, f[1], 2.5);
    assert!(close(t3, 60.0, 1e-12) && close(t1, 90.0, 1e-12), "{t3} {t1}");
    for (k, w) in [(1, 18.0), (3, 12.0)] {
        assert_eq!(d.frames[&f[k]].len(), 1, "uniform along the beam: one piece");
        assert!(parts(&d, &m, f[k]).iter().all(|p| close(p.2, w, 1e-12) && close(p.3, w, 1e-12)));
    }
    assert!(close(d.total(), 150.0, 1e-12));
}

#[test]
fn one_way_pressure_along_the_beams() {
    // Same floor, p = 2 + y (2 at y = 0, 7 at y = 5): each beam carries
    // q(y) = 6/2·p = 3·(2 + y), 6 to 21 kN/m; 67.5 each, 135 = 4.5 × 30.
    let (mut m, j, f) = floor(&RECT);
    let id = linear_area(&mut m, j, Distribution::OneWay { angle: 0.0 }, LinearPressure::along_axis(1, 0.0, 2.0, 5.0, 7.0));
    let d = dist_of(&m, id);
    // f[1] runs from y = 0 to 5, f[3] from y = 5 to 0.
    let p1 = parts(&d, &m, f[1]);
    let p3 = parts(&d, &m, f[3]);
    assert!(p1.len() == 1 && close(p1[0].2, 6.0, 1e-12) && close(p1[0].3, 21.0, 1e-12), "{p1:?}");
    assert!(p3.len() == 1 && close(p3[0].2, 21.0, 1e-12) && close(p3[0].3, 6.0, 1e-12), "{p3:?}");
    let (t, ri, rj, mid) = beam(&d, &m, f[1], 2.5);
    // Trapezoid 6…21 over 5 m: R_i = 5·(2·6 + 21)/6 = 27.5, R_j = 5·(6 + 2·21)/6 = 40,
    // M(2.5) = 27.5·2.5 − (2.5²/6)·(2·6 + 13.5) = 68.75 − 26.5625 = 42.1875.
    assert!(close(t, 67.5, 1e-12) && close(ri, 27.5, 1e-12) && close(rj, 40.0, 1e-12), "{t} {ri} {rj}");
    assert!(close(mid, 42.1875, 1e-12), "{mid}");
}

#[test]
fn two_way_square_with_pressure_rising_across() {
    // 4 × 4 m square, two-way (four triangles), p = x (0 at x = 0, 4 at x = 4).
    // A point of a side region loads the side at the foot of its
    // perpendicular: q(s) = h(s)·p(mid-height), h = min(s, 4 − s).
    //   x = 4 side: q = h·(4 − h/2), total 2∫₀²(4h − h²/2)dh = 40/3, peak 6;
    //   x = 0 side: q = h·h/2,       total 2∫₀² h²/2 dh      = 8/3;
    //   y = 0 and y = 4: q = h·x,    total ∫₀²x²dx + ∫₂⁴(4 − x)x dx = 8/3 + 16/3 = 8.
    // Sum 40/3 + 8/3 + 16 = 32 = ∫p dA = 2·16.
    // Simple-span values: x = 4 beam R = 20/3 each end, M(2) = 40/3 − ∫₀²q(y)(2 − y)dy
    // = 40/3 − 14/3 = 26/3; y = 0 beam R_j = ∫x·q dx/4 = (56/3)/4 = 14/3,
    // R_i = 10/3, M(2) = 2·10/3 − ∫₀² x²(2 − x)dx = 20/3 − 4/3 = 16/3.
    let (mut m, j, f) = floor(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    let id = linear_area(&mut m, j, Distribution::TwoWay, LinearPressure::along_axis(0, 0.0, 0.0, 4.0, 4.0));
    let d = dist_of(&m, id);
    let tol = 1e-12;
    let (t0, ri0, rj0, m0) = beam(&d, &m, f[0], 2.0);
    let (t1, ri1, rj1, m1) = beam(&d, &m, f[1], 2.0);
    let (t2, ..) = beam(&d, &m, f[2], 2.0);
    let (t3, ..) = beam(&d, &m, f[3], 2.0);
    assert!(close(t1, 40.0 / 3.0, tol) && close(t3, 8.0 / 3.0, tol) && close(t0, 8.0, tol) && close(t2, 8.0, tol), "{t0} {t1} {t2} {t3}");
    assert!(close(ri1, 20.0 / 3.0, tol) && close(rj1, 20.0 / 3.0, tol) && close(m1, 26.0 / 3.0, tol), "{ri1} {rj1} {m1}");
    assert!(close(ri0, 10.0 / 3.0, tol) && close(rj0, 14.0 / 3.0, tol) && close(m0, 16.0 / 3.0, tol), "{ri0} {rj0} {m0}");
    assert!(close(d.total(), 32.0, tol));
    // The parabola is written as statically equivalent linear parts: the
    // largest deviation from q is about 1 % of the peak.
    let q1 = |y: f64| {
        let h = y.min(4.0 - y);
        h * (4.0 - h / 2.0)
    };
    for &(a, b, w0, w1) in &parts(&d, &m, f[1]) {
        for s in [a, 0.5 * (a + b), b] {
            let w = w0 + (w1 - w0) * (s - a) / (b - a);
            assert!((w - q1(s)).abs() <= 0.012 * 6.0, "at {s}: {w} vs {}", q1(s));
        }
    }
}

/// ∫ g over a polygon (fan of triangles, edge-midpoint rule: exact for quadratics).
fn integrate(poly: &[[f64; 2]], g: impl Fn([f64; 2]) -> f64) -> f64 {
    let mut s = 0.0;
    for k in 1..poly.len() - 1 {
        let (a, b, c) = (poly[0], poly[k], poly[k + 1]);
        let area = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]));
        let mid = |p: [f64; 2], q: [f64; 2]| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        s += area / 3.0 * (g(mid(a, b)) + g(mid(b, c)) + g(mid(c, a)));
    }
    s
}

/// Resultant and first moments (Σ F, Σ F·x, Σ F·y) of the generated loads (downward positive).
fn resultants(m: &Model, id: LoadAreaId) -> [f64; 3] {
    let a = &m.load_areas[id];
    let d = distribute(m, a).unwrap();
    let (fl, jl) = distribute::loads(id, a, &d, m);
    let mut out = [0.0; 3];
    for l in &fl {
        let FrameLoadKind::Distributed { start, end, value_start, value_end, .. } = l.kind else { continue };
        let (pi, pj) = m.frame_endpoints(l.frame);
        let len = m.frame_length(l.frame);
        let at = |r: f64| [pi[0] + r * (pj[0] - pi[0]), pi[1] + r * (pj[1] - pi[1])];
        let w = |r: f64| value_start + (value_end - value_start) * (r - start) / (end - start);
        let h = (end - start) * len / 6.0;
        let rm = 0.5 * (start + end);
        out[0] += h * (w(start) + 4.0 * w(rm) + w(end));
        for c in 0..2 {
            out[c + 1] += h * (w(start) * at(start)[c] + 4.0 * w(rm) * at(rm)[c] + w(end) * at(end)[c]);
        }
    }
    for l in &jl {
        let p = m.joints[l.joint].position;
        out[0] -= l.values[2];
        out[1] -= l.values[2] * p[0];
        out[2] -= l.values[2] * p[1];
    }
    out
}

#[test]
fn totals_and_moments_with_every_method() {
    // A convex pentagon under p = 2 + 0.5x − 0.3y (kN/m² × 1e3), every
    // method: the generated loads add up to ∫p dA. One-way strips are
    // simple spans, so their end forces keep the first moments ∫p·x dA and
    // ∫p·y dA too (two-way and tributary move load across to the beams).
    let poly = [[0.0, 0.0], [7.0, 0.0], [8.0, 4.0], [3.0, 6.0], [-1.0, 3.0]];
    let p = |q: [f64; 2]| 1e3 * (2.0 + 0.5 * q[0] - 0.3 * q[1]);
    let field = LinearPressure { points: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], values: [2e3, 2.5e3, 1.7e3] };
    let total = integrate(&poly, p);
    let mx = integrate(&poly, |q| p(q) * q[0]);
    let my = integrate(&poly, |q| p(q) * q[1]);
    for d in [Distribution::TwoWay, Distribution::OneWay { angle: 20.0 }, Distribution::OneWay { angle: 90.0 }, Distribution::Tributary] {
        let (mut m, j, _) = floor(&poly);
        let id = linear_area(&mut m, j, d, field);
        let r = resultants(&m, id);
        assert!(close(r[0], total, 1e-9), "{d:?}: {} vs {total}", r[0]);
        if matches!(d, Distribution::OneWay { .. }) {
            assert!(close(r[1], mx, 1e-9) && close(r[2], my, 1e-9), "{d:?}: {r:?} vs {mx} {my}");
        }
        // The report states the same total.
        let g = generate::compute(&m);
        let t = &g.reports[0].totals[0];
        assert!(close(t.applied, total, 1e-9) && close(t.distributed, total, 1e-9), "{d:?}: {t:?}");
    }
    // A side without a beam: its share goes to the end joints by the lever
    // rule (exact for the quadratic side load), so one-way keeps the moments.
    let (mut m, j, f) = floor(&poly);
    m.delete_frames(&[f[2]].into());
    let id = linear_area(&mut m, j, Distribution::OneWay { angle: 20.0 }, field);
    let r = resultants(&m, id);
    assert!(close(r[0], total, 1e-9) && close(r[1], mx, 1e-9) && close(r[2], my, 1e-9), "{r:?}");
}

#[test]
fn openings_under_a_linear_pressure() {
    // 6 × 5 m with a 2 × 2 m opening at x ∈ [2, 4], y ∈ [1.5, 3.5], p = 2 + x:
    // ∫p over the net area = 150 − 2·2·(2 + 3) = 130 for every method.
    for d in [Distribution::TwoWay, Distribution::OneWay { angle: 0.0 }, Distribution::OneWay { angle: 90.0 }, Distribution::Tributary] {
        let (mut m, j, _) = floor(&RECT);
        let o: Vec<JointId> = [[2.0, 1.5], [4.0, 1.5], [4.0, 3.5], [2.0, 3.5]].iter().map(|p| m.add_joint([p[0], p[1], Z])).collect();
        m.add_opening(o);
        let id = linear_area(&mut m, j, d, LinearPressure::along_axis(0, 0.0, 2.0, 6.0, 8.0));
        let r = resultants(&m, id);
        assert!(close(r[0], 130.0, 1e-9), "{d:?}: {}", r[0]);
    }
}

#[test]
fn a_constant_field_equals_the_uniform_load() {
    // Every point at 3.5: the same beam totals as a uniform 3.5.
    for d in [Distribution::TwoWay, Distribution::OneWay { angle: 30.0 }, Distribution::Tributary] {
        let (mut m, j, f) = floor(&[[0.0, 0.0], [6.0, 0.0], [7.0, 4.0], [1.0, 5.0]]);
        let field = LinearPressure { points: [[0.0, 0.0, Z], [5.0, 0.0, Z], [0.0, 5.0, Z]], values: [3.5; 3] };
        let lin = linear_area(&mut m, j.clone(), d, field);
        let uni = area_uniform(&mut m, j, d, 3.5);
        let (dl, du) = (dist_of(&m, lin), distribute(&m, &m.load_areas[uni]).unwrap());
        for &fr in &f {
            let tl = beam(&dl, &m, fr, 0.0).0;
            let tu = 3.5 * beam(&du, &m, fr, 0.0).0;
            assert!(close(tl, tu, 1e-9), "{d:?}: {tl} vs {tu}");
        }
    }
}

fn area_uniform(m: &mut Model, joints: Vec<JointId>, d: Distribution, p: f64) -> LoadAreaId {
    let pattern = m.patterns.find("LIVE").unwrap();
    m.add_load_area(joints, d, vec![LoadAreaLoad::uniform(pattern, p, LoadDirection::Gravity)])
}

#[test]
fn quadratic_pieces_clip_integrate_and_split() {
    use methods::Piece;
    // q(s) = s² on [0, 2]: q0 = 0, q(1) = 1, q1 = 4, bubble 1 − 2 = −1.
    let p = Piece::quad(0.0, 0.0, 1.0, 2.0, 4.0);
    assert!(close(p.integral(), 8.0 / 3.0, 1e-12) && close(p.moment(), 4.0, 1e-12));
    assert!(close(p.at(1.5), 2.25, 1e-12));
    let c = p.clipped(1.0, 2.0).unwrap();
    assert!(close(c.integral(), 7.0 / 3.0, 1e-12), "{}", c.integral());
    // Statically equivalent parts keep force and moment.
    let parts = p.linear_parts(4);
    let f: f64 = parts.iter().map(Piece::integral).sum();
    let mo: f64 = parts.iter().map(|x| x.moment() + x.integral() * x.s0).sum();
    assert!(close(f, 8.0 / 3.0, 1e-12) && close(mo, 4.0, 1e-12), "{f} {mo}");
    // A linear piece is left alone.
    assert_eq!(Piece::new(0.0, 1.0, 2.0, 3.0).linear_parts(8).len(), 1);
}
