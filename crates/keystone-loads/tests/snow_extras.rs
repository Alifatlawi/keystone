//! Snow extras: snow that varies inside floor load areas (linear pressures
//! and free loads carried to the beams), snow overhanging the edge of a
//! roof and forces on snow guards (EN 1991-1-3 6.3, 6.4), and snow on
//! dome roofs (ASCE 7-22 7.4.2, 7.6.4). Values against hand calculations
//! and published examples; base reactions equal to the snow of every
//! arrangement.

use keystone_core::snow::*;
use keystone_core::*;
use keystone_loads::snow::{self, Shape};
use keystone_solver::{AnalysisResults, CaseResult};

const EAVE: f64 = 3.0;
const LENGTH: f64 = 6.0;

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs {b}");
}

fn en(sk: f64) -> SnowCode {
    SnowCode::En1991_1_3(En1991Snow { sk, ..Default::default() })
}

fn definition(code: SnowCode, roof: SnowRoof) -> SnowLoads {
    SnowLoads { roofs: vec![roof], ..SnowLoads::new(code) }
}

fn reaction(results: &AnalysisResults, case: CaseId) -> [f64; 6] {
    match &results.cases[&case] {
        CaseResult::Static(s) => s.base_reaction,
        other => panic!("not static: {other:?}"),
    }
}

/// Generates, analyses and checks Σ Fz = the snow of each arrangement.
fn check_reactions(m: &mut Model, def: &SnowLoads) -> (snow::SnowOutcome, snow::Applied, AnalysisResults) {
    let (out, applied) = snow::generate(m, def).unwrap();
    let results = keystone_solver::analyze(m).unwrap();
    for (k, &case) in applied.cases.iter().enumerate() {
        close(reaction(&results, case)[2], out.pattern_total(k), 1e-6, &format!("Σ Fz of {}", m.cases[case].name));
    }
    (out, applied, results)
}

/// ∫ q·u du of a profile's pieces (the first moment across the ridge per metre along it).
fn first_moment(p: &snow::Profile) -> f64 {
    p.pieces.iter().map(|p| p.width() * (p.q[0] * (2.0 * p.u[0] + p.u[1]) + p.q[1] * (p.u[0] + 2.0 * p.u[1])) / 6.0).sum()
}

/// A roof with eaves along X (0 ≤ x ≤ LENGTH) on four columns: joints at
/// the given (y, z) lines, beams along X on every line, rafters along Y at
/// both ends, columns under the first and last lines; one floor load area
/// per strip between lines, spanning along Y (one-way: the lever rule keeps
/// the first moment across the ridge, so Σ y·FZ of the reactions is the
/// profile's).
fn load_area_roof(lines: &[(f64, f64)]) -> (Model, SnowRoof) {
    let mut m = templates::blank(1, LENGTH, 1, 1.0, 1, EAVE);
    let beam = m.sections.find("BEAM").unwrap();
    let col = m.sections.find("COL").unwrap();
    let mut js = Vec::new();
    for &(y, z) in lines {
        let a = m.add_joint([0.0, y, z]);
        let b = m.add_joint([LENGTH, y, z]);
        m.add_frame(a, b, beam);
        js.push((a, b));
    }
    for &(a, b) in [js[0], js[js.len() - 1]].iter() {
        for j in [a, b] {
            let p = m.joints[j].position;
            let base = m.add_joint([p[0], p[1], 0.0]);
            m.joints[base].restraint = restraint::FIXED;
            m.add_frame(base, j, col);
        }
    }
    let mut roof = SnowRoof { name: "R1".into(), ridge: RidgeAxis::X, ..Default::default() };
    for w in js.windows(2) {
        let ((a0, b0), (a1, b1)) = (w[0], w[1]);
        m.add_frame(a0, a1, beam);
        m.add_frame(b0, b1, beam);
        roof.load_areas.push(m.add_load_area(vec![a0, b0, b1, a1], Distribution::OneWay { angle: 90.0 }, vec![]));
    }
    (m, roof)
}

/// EN 1991-1-3 5.3.6 drift at a taller part (the hand values of
/// `snow_roofs::en_drift_at_a_taller_part`: b1 = 10, b2 = 10, h = 3 m, sk =
/// 1 kN/m² → μw = 3.33, ls = 6 m) on a flat roof of two floor load areas,
/// 0–5 m and 5–10 m from the wall. Before: refused ("load areas carry
/// uniform loads only"). Now the first load area, inside the drift, gets a
/// linear pressure (exact) and the second, where the drift ends at 6 m, two
/// free rectangles listing it. Σ FZ and Σ y·FZ of the reactions equal the
/// profile's.
#[test]
fn en_drift_varies_inside_load_areas() {
    let sk = 1.0e3;
    let (mut m, mut roof) = load_area_roof(&[(0.0, EAVE), (5.0, EAVE), (10.0, EAVE)]);
    roof.step = Some(RoofStep { at_end: false, h: 3.0, b1: 10.0, ..Default::default() });
    let (out, applied, results) = check_reactions(&mut m, &definition(en(sk), roof.clone()));
    let mu_w = 20.0 / 6.0;
    let p = &out.patterns[1].profiles[0];
    close(p.pieces[0].coef[0], mu_w, 1e-12, "μ2 = μw at the wall");
    let drift = applied.patterns[1];
    let first = &m.load_areas[roof.load_areas[0]];
    let lin: Vec<&LoadAreaLoad> = first.loads.iter().filter(|l| l.pattern == drift).collect();
    assert_eq!(lin.len(), 1);
    assert!(lin[0].projected && lin[0].linear.is_some());
    // μ at 0 and 5 m: μw and μw + (0.8 − μw)·5/6.
    close(lin[0].pressure_at([3.0, 0.0, EAVE]), mu_w * sk, 1e-12, "q at the wall");
    close(lin[0].pressure_at([3.0, 5.0, EAVE]), (mu_w + (0.8 - mu_w) * 5.0 / 6.0) * sk, 1e-12, "q at 5 m");
    let second = roof.load_areas[1];
    assert!(m.load_areas[second].loads.iter().all(|l| l.pattern != drift), "the second load area carries free loads");
    let free: Vec<&FreeLoad> = m.free_loads.iter().filter(|l| l.pattern == drift).collect();
    assert_eq!(free.len(), 2, "{free:#?}");
    assert!(free.iter().all(|l| l.load_areas == vec![second] && l.areas.is_empty() && l.projected));
    assert!(free.iter().any(|l| l.shape == FreeShape::Rectangle { from: [0.0, 6.0], to: [LENGTH, 10.0] }));
    // The moment about X of the reactions (Σ y·FZ) is the profile's.
    let my = first_moment(p) * LENGTH;
    close(reaction(&results, applied.cases[1])[3], my, 1e-6, "Σ y·FZ of the drift");
    // The undrifted case is uniform: one ordinary load per load area, as before.
    assert!(m.load_areas.values().all(|a| a.loads.iter().filter(|l| l.pattern == applied.patterns[0]).all(|l| l.linear.is_none())));
}

/// ASCE 7-22 7.6.1 unbalanced load on a 10 m gable at 15° with one floor
/// load area per slope: the surcharge ends inside the leeward load area
/// (before: refused), which takes ps + surcharge and ps as free rectangles;
/// the windward one 0.3·ps uniform. Σ FZ and Σ y·FZ equal the profile's.
#[test]
fn asce_unbalanced_surcharge_inside_a_load_area() {
    let w = 5.0;
    let zr = EAVE + w * 15f64.to_radians().tan();
    let (mut m, roof) = load_area_roof(&[(0.0, EAVE), (w, zr), (2.0 * w, EAVE)]);
    let p = Asce7Snow { pg: 30.0 * snow::asce7::PSF, minimum: false, rain_on_snow: false, ..Default::default() };
    let (out, applied, results) = check_reactions(&mut m, &definition(SnowCode::Asce7_22(p), roof.clone()));
    assert_eq!(out.roofs[0].geometry.shape, Shape::Duopitch);
    let ub = &out.patterns[1].profiles[0];
    assert_eq!(ub.pieces.len(), 3);
    let free: Vec<&FreeLoad> = m.free_loads.iter().filter(|l| l.pattern == applied.patterns[1]).collect();
    assert_eq!(free.len(), 2);
    assert!(free.iter().all(|l| l.load_areas == vec![roof.load_areas[1]]));
    for (k, &case) in applied.cases.iter().enumerate() {
        let my = first_moment(&out.patterns[k].profiles[0]) * LENGTH;
        close(reaction(&results, case)[3], my, 1e-6, &format!("Σ y·FZ of {}", m.cases[case].name));
    }
}

/// EN 1991-1-3 6.2 drift at a parapet (SBE SS3 Appendix A 3.4: h = 1.25 m,
/// sk = 0.65 kN/m² → μ2 = 3.8 → 2.0, ls = 2.5 → 5 m) on a flat 6 × 10 m
/// roof of two floor load areas (y 0–5 and 5–10 m). A parapet on the +Y
/// edge: the drift covers the second load area exactly and varies across
/// it (a linear pressure, before refused). A parapet on the +X edge: the
/// drift (x 1–6 m) covers both load areas in part (free loads on them).
/// Totals 0.8·sk·60 m² plus ½·1.2·sk·5 m times the parapet length.
#[test]
fn en_parapet_drifts_on_load_areas() {
    let sk = 0.65e3;
    for (edge, length) in [(RoofEdge::MaxY, LENGTH), (RoofEdge::MaxX, 10.0)] {
        let (mut m, mut roof) = load_area_roof(&[(0.0, EAVE), (5.0, EAVE), (10.0, EAVE)]);
        roof.obstructions = vec![Obstruction { kind: ObstructionKind::Parapet(edge), h: 1.25 }];
        let (out, applied, _) = check_reactions(&mut m, &definition(en(sk), roof.clone()));
        close(out.pattern_total(1), 0.8 * sk * 60.0 + 0.5 * 1.2 * sk * 5.0 * length, 1e-9, "total");
        let drift = applied.patterns[1];
        let linear = m.load_areas.values().flat_map(|a| &a.loads).filter(|l| l.pattern == drift && l.linear.is_some()).count();
        let free: Vec<&FreeLoad> = m.free_loads.iter().filter(|l| l.pattern == drift).collect();
        if edge == RoofEdge::MaxY {
            assert_eq!((linear, free.len()), (1, 0));
            let l = m.load_areas[roof.load_areas[1]].loads.iter().find(|l| l.pattern == drift && l.linear.is_some()).unwrap();
            close(l.pressure_at([0.0, 10.0, EAVE]), 1.2 * sk, 1e-12, "(μ2 − μ1)·sk at the parapet");
            close(l.pressure_at([0.0, 5.0, EAVE]), 0.0, 1e-12, "zero at ls");
        } else {
            assert_eq!((linear, free.len()), (0, 2));
            assert!(free.iter().all(|l| l.load_areas.len() == 1 && l.areas.is_empty() && l.projected));
        }
    }
}

/// What carries the snow of a gable roof.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Carrier {
    Shells,
    LoadAreas,
    Rafters,
    Purlins,
}

/// A gable roof, eaves along X at Y = 0 and Y = 2w (z = EAVE), ridge at
/// Y = w, 0 ≤ x ≤ LENGTH, pitch `alpha`; beams along X at the eaves and the
/// ridge (and every metre for purlins), rafters at x = 0 and LENGTH,
/// columns fixed at the base under the eaves' ends.
fn gable(w: f64, alpha: f64, carrier: Carrier) -> (Model, SnowRoof) {
    let mut m = templates::blank(1, LENGTH, 1, 1.0, 1, EAVE);
    let beam = m.sections.find("BEAM").unwrap();
    let col = m.sections.find("COL").unwrap();
    let conc = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", conc, ShellKind::Shell, 0.1));
    let t = alpha.to_radians().tan();
    let z = |y: f64| EAVE + t * (w - (y - w).abs());
    let ys: Vec<f64> = if carrier == Carrier::Purlins { (0..=(2.0 * w).round() as usize).map(|k| k as f64).collect() } else { vec![0.0, w, 2.0 * w] };
    let mut line = Vec::new();
    let mut purlins = Vec::new();
    for &y in &ys {
        let a = m.add_joint([0.0, y, z(y)]);
        let b = m.add_joint([LENGTH, y, z(y)]);
        purlins.push(m.add_frame(a, b, beam));
        line.push((a, b));
    }
    for &(a, b) in [line[0], line[line.len() - 1]].iter() {
        for j in [a, b] {
            let p = m.joints[j].position;
            let base = m.add_joint([p[0], p[1], 0.0]);
            m.joints[base].restraint = restraint::FIXED;
            m.add_frame(base, j, col);
        }
    }
    let mut roof = SnowRoof { name: "R1".into(), ridge: RidgeAxis::X, ..Default::default() };
    for k in 0..line.len() - 1 {
        let ((a0, b0), (a1, b1)) = (line[k], line[k + 1]);
        let ra = m.add_frame(a0, a1, beam);
        let rb = m.add_frame(b0, b1, beam);
        match carrier {
            Carrier::Shells => roof.areas.push(m.add_area(vec![a0, b0, b1, a1], shell)),
            Carrier::LoadAreas => roof.load_areas.push(m.add_load_area(vec![a0, b0, b1, a1], Distribution::OneWay { angle: 90.0 }, vec![])),
            Carrier::Rafters => {
                roof.frames.extend([ra, rb]);
                roof.frame_width = LENGTH / 2.0;
            }
            Carrier::Purlins => {}
        }
    }
    if carrier == Carrier::Purlins {
        roof.frames = purlins;
        roof.frame_width = 1.0;
    }
    (m, roof)
}

/// EN 1991-1-3 6.3 by hand: a gable at 30° (μ2 = 0.8), sk = 1.5 kN/m² →
/// s = 1.2 kN/m², d = s/γ = 0.4 m, k = min(3/d, d·γ) = min(7.5, 1.2) =
/// 1.2, se = k·s²/γ = 1.2·1.44/3 = 0.576 kN/m at both eaves, in the
/// undrifted arrangement only. On shells, load areas, rafters (point loads
/// at their eave ends, 3 m tributary) and purlins (the eave purlins):
/// Σ FZ = 1.2·60 + 2·0.576·6 kN.
#[test]
fn en_overhanging_snow_by_hand() {
    let sk = 1.5e3;
    for carrier in [Carrier::Shells, Carrier::LoadAreas, Carrier::Rafters, Carrier::Purlins] {
        let (mut m, mut roof) = gable(5.0, 30.0, carrier);
        roof.overhang = vec![RoofEdge::MinY, RoofEdge::MaxY];
        let (out, applied, _) = check_reactions(&mut m, &definition(en(sk), roof));
        let lines = &out.patterns[0].profiles[0].lines;
        assert_eq!(lines.len(), 2, "{carrier:?}");
        for l in lines {
            close(l.q, 576.0, 1e-12, "se");
            close(l.length(), LENGTH, 1e-12, "along the eave");
        }
        close(out.pattern_total(0), 1.2e3 * 60.0 + 2.0 * 576.0 * LENGTH, 1e-12, "total (i)");
        assert!(out.patterns[1..].iter().all(|p| p.profiles[0].lines.is_empty()), "drifted cases: no overhang");
        match carrier {
            Carrier::Rafters => {
                let points = m.frame_loads.iter().filter(|l| l.pattern == applied.patterns[0] && matches!(l.kind, FrameLoadKind::Point { .. })).count();
                assert_eq!(points, 4, "the four rafter ends at the eaves");
            }
            Carrier::Shells | Carrier::LoadAreas => {
                let free = m.free_loads.iter().filter(|l| l.pattern == applied.patterns[0]).count();
                assert_eq!(free, 2);
            }
            Carrier::Purlins => {}
        }
        let trace = out.trace_lines();
        assert!(trace.iter().any(|l| l.contains("k = min(3/d, d·γ)") && l.contains("= 1.2")), "{trace:#?}");
        assert!(trace.iter().any(|l| l.contains("recommends the rule for sites above 800 m")), "{trace:#?}");
    }
    // A National Annex value of k.
    let (m, mut roof) = gable(5.0, 30.0, Carrier::Shells);
    roof.overhang = vec![RoofEdge::MinY];
    let code = SnowCode::En1991_1_3(En1991Snow { sk, overhang_k: Some(2.0), altitude: 900.0, ..Default::default() });
    let out = snow::compute(&m, &definition(code, roof)).unwrap();
    close(out.patterns[0].profiles[0].lines[0].q, 2.0 * 1.44e3 / 3.0, 1e-12, "se with k = 2");
    // A verge is no eave.
    let (m, mut roof) = gable(5.0, 30.0, Carrier::Shells);
    roof.overhang = vec![RoofEdge::MinX];
    let e = snow::compute(&m, &definition(en(sk), roof)).unwrap_err();
    assert!(e.contains("not an eave"), "{e}");
}

/// EN 1991-1-3 6.4 by hand: a gable at 30°, sk = 1 kN/m², μ2 = 0.8: s =
/// 0.8 kN/m². Guards on the −Y slope at the eave and 2 m up it: b = 2 m and
/// 3 m (to the ridge at 5 m); Fs = s·b·sin 30° = 0.8 and 1.2 kN/m, along
/// the slope towards the −Y eave: Fs·cos 30° horizontally, Fs·sin 30°
/// down. Σ FY of the reactions = (0.8 + 1.2)·cos 30°·6 m, Σ FZ the snow
/// plus (0.8 + 1.2)·sin 30°·6 m.
#[test]
fn en_snow_guards_by_hand() {
    let sk = 1.0e3;
    let (c30, s30) = (30f64.to_radians().cos(), 0.5);
    for carrier in [Carrier::Shells, Carrier::LoadAreas, Carrier::Purlins] {
        let (mut m, mut roof) = gable(5.0, 30.0, carrier);
        roof.guards = vec![SnowGuard { edge: RoofEdge::MinY, offset: 0.0 }, SnowGuard { edge: RoofEdge::MinY, offset: 2.0 }];
        let (out, applied, results) = check_reactions(&mut m, &definition(en(sk), roof));
        let lines = &out.patterns[0].profiles[0].lines;
        let fs: Vec<f64> = lines.iter().map(|l| l.value).collect();
        assert_eq!(lines.len(), 2, "{carrier:?}");
        close(fs[0], 0.8e3, 1e-12, "Fs at the eave (b = 2 m)");
        close(fs[1], 1.2e3, 1e-12, "Fs 2 m up (b = 3 m to the ridge)");
        close(lines[0].q, 0.8e3 * s30, 1e-12, "vertical part");
        close(lines[0].h[0], -0.8e3 * c30, 1e-12, "horizontal part towards −Y");
        close(out.pattern_total(0), 0.8e3 * 60.0 + 2.0e3 * s30 * LENGTH, 1e-12, "total");
        close(reaction(&results, applied.cases[0])[1], 2.0e3 * c30 * LENGTH, 1e-6, "Σ FY");
    }
    // On a 45° slope μ2 = 0.4; a guard holds the snow: μ not below 0.8.
    let (m, mut roof) = gable(5.0, 45.0, Carrier::Shells);
    roof.guards = vec![SnowGuard { edge: RoofEdge::MaxY, offset: 0.0 }];
    let out = snow::compute(&m, &definition(en(sk), roof)).unwrap();
    let p = &out.patterns[0].profiles[0];
    close(p.pieces[0].coef[0], 0.4, 1e-12, "the −Y slope without a guard");
    close(p.pieces[1].coef[0], 0.8, 1e-12, "the +Y slope with the guard");
    close(p.lines[0].value, 0.8e3 * 5.0 * 45f64.to_radians().sin(), 1e-12, "Fs");
    close(p.lines[0].h[0], 0.8e3 * 5.0 * 0.5, 1e-12, "towards +Y");
    // A guard on the slope that falls the other way is refused; ASCE ignores them.
    let (m, mut roof) = gable(5.0, 30.0, Carrier::Shells);
    roof.guards = vec![SnowGuard { edge: RoofEdge::MinX, offset: 1.0 }];
    let e = snow::compute(&m, &definition(en(sk), roof.clone())).unwrap_err();
    assert!(e.contains("not on a slope that falls towards that edge"), "{e}");
    let out = snow::compute(&m, &definition(SnowCode::Asce7_22(Asce7Snow::default()), roof)).unwrap();
    assert!(out.patterns.iter().all(|p| p.profiles[0].lines.is_empty()));
    assert!(out.trace_lines().iter().any(|l| l.contains("EN 1991-1-3 rules (6.3, 6.4)")));
}

/// Published examples of EN 1991-1-3 6.3 with the recommended k = 3/d ≤
/// d·γ (where the cap governs, se = s³/γ):
/// * Politechnika Wrocław, "Obciążenie śniegiem – przykłady", Example 6:
///   sk = 3.552 kN/m² (zone 5, A = 1000 m), 45° (μ = 0.4), Ce = Ct = 1:
///   s = 1.421 kN/m², d = 0.474 m, k = 1.421, se = 0.956 kN/m;
/// * the same, Example 7: sk = 0.7, 30° (μ = 0.8), Ce = 1.2: s = 0.672,
///   k = 0.672, se = 0.101 kN/m;
/// * SPECBUD, "Przykłady obliczeń obciążenia śniegiem dachów wg PN-EN
///   1991-1-3": sk = 1.2, 5.7° (μ = 0.8): s = 0.96, se = 0.29 kN/m
///   (0.96³/3 = 0.295, given as 0.29).
#[test]
fn en_overhanging_snow_published_examples() {
    for (sk, alpha, ce, altitude, se) in [(3.552e3, 45.0, 1.0, 1000.0, 0.956e3), (0.7e3, 30.0, 1.2, 0.0, 0.101e3), (1.2e3, 5.7, 1.0, 0.0, 0.29e3)] {
        let (m, mut roof) = gable(5.0, alpha, Carrier::Shells);
        roof.overhang = vec![RoofEdge::MinY];
        let code = SnowCode::En1991_1_3(En1991Snow { sk, ce, altitude, ..Default::default() });
        let out = snow::compute(&m, &definition(code, roof)).unwrap();
        let l = &out.patterns[0].profiles[0].lines[0];
        // The published values have three or two decimals in kN/m.
        let unit = if se < 0.5e3 && se != 0.101e3 { 5.0 } else { 0.5 };
        assert!((l.q - se).abs() <= unit, "se for sk = {sk}, α = {alpha}°: {} vs {se}", l.q);
    }
}

/// A dome of shell facets: a spherical cap of sphere radius `sphere` and
/// eave plan radius `rb` about (cx, cy), eaves at z = EAVE, `rings` rings
/// of facets between the crown and the eaves and `segments` round it;
/// triangles at the crown, quads (planar trapezoids) below; the eave ring
/// fixed. Floor load areas instead of shells with `load_areas`.
fn dome(sphere: f64, rb: f64, rings: usize, segments: usize, load_areas: bool) -> (Model, SnowRoof) {
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("DOME", conc, ShellKind::Shell, 0.12));
    let (cx, cy) = (4.0, 3.0);
    let theta_e = (rb / sphere).asin();
    let zc = EAVE - sphere * theta_e.cos();
    let point = |i: usize, k: usize| {
        let th = theta_e * i as f64 / rings as f64;
        let ph = std::f64::consts::TAU * k as f64 / segments as f64;
        [cx + sphere * th.sin() * ph.cos(), cy + sphere * th.sin() * ph.sin(), zc + sphere * th.cos()]
    };
    let crown = m.add_joint(point(0, 0));
    let mut rings_j = vec![vec![crown; segments]];
    for i in 1..=rings {
        rings_j.push((0..segments).map(|k| m.add_joint(point(i, k))).collect());
    }
    for &j in &rings_j[rings] {
        m.joints[j].restraint = restraint::FIXED;
    }
    let mut roof = SnowRoof { name: "D".into(), ..Default::default() };
    for i in 0..rings {
        for k in 0..segments {
            let k1 = (k + 1) % segments;
            let mut js = vec![rings_j[i + 1][k], rings_j[i + 1][k1]];
            if i == 0 {
                js.push(crown);
            } else {
                js.extend([rings_j[i][k1], rings_j[i][k]]);
            }
            if load_areas {
                // Ribs and rings carry the load areas.
                for w in 0..js.len() {
                    let (a, b) = (js[w], js[(w + 1) % js.len()]);
                    if !m.frames.values().any(|f| (f.joint_i == a && f.joint_j == b) || (f.joint_i == b && f.joint_j == a)) {
                        m.add_frame(a, b, beam);
                    }
                }
                roof.load_areas.push(m.add_load_area(js, Distribution::TwoWay, vec![]));
            } else {
                roof.areas.push(m.add_area(js, shell));
            }
        }
    }
    (m, roof)
}

/// Plan area of the faceted dome: the regular polygon of the eave ring.
fn polygon_area(rb: f64, segments: usize) -> f64 {
    0.5 * segments as f64 * rb * rb * (std::f64::consts::TAU / segments as f64).sin()
}

/// ASCE 7-22 dome by hand, Figure 7.4-2 Case 1: sphere R = 20 m, eaves at
/// rb = 8 m (θe = asin 0.4 = 23.58° < 30°): with Ct = 1 (curve (a), Cs = 1
/// up to 30°) the balanced load is pf = 0.7·Ce·Ct·pg everywhere on the
/// plan (7.4.2; as for curved roofs). Line from the eaves to the crown:
/// rise 20 − √(400 − 64) = 1.670 m over 8 m = 11.79° (within 10°…60°), so
/// the unbalanced load of 7.6.4 applies: 0.5·pf at the crown rising
/// linearly to 2·pf·Cs/Ce = 2·pf at the eaves on the downwind 90°, tapering
/// to zero over 22.5° each side. Over the circle: ∫(0.5 + 1.5·r/rb)·pf·r dr
/// × 112.5° = 0.75·pf·rb²·1.9635. Base reactions equal the loads placed on
/// the facets (each facet keeps the resultant and first moments of the
/// code's load over its plan).
#[test]
fn asce_dome_case_1_by_hand() {
    let (sphere, rb, segs) = (20.0, 8.0, 48);
    let (mut m, roof) = dome(sphere, rb, 6, segs, false);
    let pg = 30.0 * snow::asce7::PSF;
    let p = Asce7Snow { pg, rain_on_snow: false, ..Default::default() };
    let pf = 0.7 * pg;
    let (out, applied, results) = check_reactions(&mut m, &definition(SnowCode::Asce7_22(p), roof.clone()));
    let g = &out.roofs[0].geometry;
    assert_eq!(g.shape, Shape::Dome);
    let dm = g.dome.as_ref().unwrap();
    close(dm.sphere, sphere, 1e-9, "sphere radius");
    close(dm.radius, rb, 1e-9, "eave radius");
    close(dm.centre[0], 4.0, 1e-9, "centre X");
    // Balanced: pf on the whole faceted plan, uniform on every facet.
    close(out.pattern_total(0), pf * polygon_area(rb, segs), 1e-6, "balanced total");
    assert!(m.area_loads.iter().filter(|l| l.pattern == applied.patterns[0]).all(|l| matches!(l.kind, AreaLoadKind::Uniform { value, .. } if (value - pf).abs() < 1e-6 * pf)));
    // Four wind directions: UB1…UB4 towards 0°, 90°, 180°, 270°.
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-UB1", "S-UB2", "S-UB3", "S-UB4"]);
    let ub = &out.patterns[1].profiles[0];
    close(ub.radial_at(0.0), 0.5 * pf, 1e-12, "0.5·pf at the crown");
    close(ub.radial_at(rb), 2.0 * pf, 1e-12, "2·pf·Cs/Ce at the eaves");
    let circle = 0.75 * pf * rb * rb * 112.5f64.to_radians();
    close(ub.radial_circle_total(rb), circle, 1e-12, "over the circle");
    // The faceted plan is a little smaller than the circle.
    assert!((out.pattern_total(1) - circle).abs() < 0.01 * circle, "{} vs {circle}", out.pattern_total(1));
    // UB1 (wind towards +X): the load's centre lies downwind of the axis by
    // ∫Q·r² dr·∫F·cos φ dφ / total = pf·rb³·13/24 · 2(cos 45° − cos 67.5°)/(π/8) / total.
    let (a, t) = (std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_8);
    let ecc = pf * rb.powi(3) * 13.0 / 24.0 * 2.0 * (a.cos() - (a + t).cos()) / t / circle;
    let r = reaction(&results, applied.cases[1]);
    let x_bar = -r[4] / r[2];
    close(x_bar - 4.0, ecc, 0.02, "eccentricity of the unbalanced load");
    let r3 = reaction(&results, applied.cases[3]);
    close(-r3[4] / r3[2] - 4.0, -ecc, 0.02, "UB3 towards −X");
    let trace = out.trace_lines();
    assert!(trace.iter().any(|l| l.contains("θe = asin(rb/R)") && l.contains("23.58")), "{trace:#?}");
    assert!(trace.iter().any(|l| l.contains("θsec") && l.contains("11.79")), "{trace:#?}");
    // EN 1991-1-3 has no dome rule; frames cannot carry a dome's snow.
    let e = snow::compute(&m, &definition(en(1e3), roof.clone())).unwrap_err();
    assert!(e.contains("no shape coefficients for domes"), "{e}");
}

/// ASCE 7-22 dome, Figure 7.4-2 Case 2: R = 10 m, eaves at 50° (rb =
/// 10·sin 50° = 7.660 m), Ct = 1: balanced pf up to the 30° point (r = 5
/// m), then linear to Cs(50°)·pf = 0.5·pf at the eaves; unbalanced 0.5·pf at
/// the crown, 2·pf at the 30° point, 2·pf·Cs(50°)/Ce = pf at the eaves
/// (Ce = 1). Eight wind directions. The same dome on floor load areas
/// (ribs and rings carry them): base reactions equal the snow.
#[test]
fn asce_dome_case_2_and_load_areas() {
    let (sphere, segs) = (10.0, 32);
    let rb = sphere * 50f64.to_radians().sin();
    let pg = 40.0 * snow::asce7::PSF;
    let pf = 0.7 * pg;
    for load_areas in [false, true] {
        let (mut m, mut roof) = dome(sphere, rb, 6, segs, load_areas);
        roof.dome_directions = 8;
        let p = Asce7Snow { pg, rain_on_snow: false, ..Default::default() };
        let (out, applied, _) = check_reactions(&mut m, &definition(SnowCode::Asce7_22(p), roof));
        assert_eq!(applied.patterns.len(), 9, "balanced and eight directions");
        let bal = &out.patterns[0].profiles[0];
        close(bal.radial_at(0.0), pf, 1e-12, "pf at the crown");
        close(bal.radial_at(5.0), pf, 1e-9, "pf at the 30° point");
        close(bal.radial_at(rb), 0.5 * pf, 1e-9, "Cs(50°)·pf at the eaves");
        let ub = &out.patterns[3].profiles[0];
        assert_eq!(ub.radial.as_ref().unwrap().downwind, Some(90.0), "UB3 towards 90°");
        close(ub.radial_at(5.0), 2.0 * pf, 1e-9, "2·pf at the 30° point");
        close(ub.radial_at(rb), pf, 1e-9, "2·pf·Cs(50°)/Ce at the eaves");
        // Balanced over the circle: pf·π·5² + the ring 5…rb falling linearly to 0.5·pf.
        let ring = {
            let (r0, r1) = (5.0, rb);
            std::f64::consts::TAU * (r1 - r0) * (pf * (2.0 * r0 + r1) + 0.5 * pf * (r0 + 2.0 * r1)) / 6.0
        };
        let circle = pf * std::f64::consts::PI * 25.0 + ring;
        close(bal.radial_circle_total(rb), circle, 1e-12, "balanced over the circle");
        assert!((out.pattern_total(0) - circle).abs() < 0.015 * circle, "{} vs {circle}", out.pattern_total(0));
        if load_areas {
            assert!(m.load_areas.values().any(|a| a.loads.iter().any(|l| l.linear.is_some())));
        }
    }
}

/// A shallow dome (eave-to-crown line below 10°) gets no unbalanced load
/// (7.6.2 via 7.6.4); a cone is no dome.
#[test]
fn asce_dome_limits() {
    let (m, roof) = dome(40.0, 8.0, 4, 24, false);
    let p = Asce7Snow { pg: 30.0 * snow::asce7::PSF, ..Default::default() };
    let out = snow::compute(&m, &definition(SnowCode::Asce7_22(p.clone()), roof)).unwrap();
    assert_eq!(out.patterns.len(), 1, "balanced only");
    assert!(out.trace_lines().iter().any(|l| l.contains("below 10° or above 60°")));
    // A cone: eave ring, a ring halfway up on the straight line and an apex.
    let (mut m, _) = dome(40.0, 8.0, 1, 12, false);
    let conc = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("C", conc, ShellKind::Shell, 0.1));
    let mut areas = Vec::new();
    let pt = |r: f64, k: usize, z: f64| {
        let ph = std::f64::consts::TAU * k as f64 / 12.0;
        [10.0 + r * ph.cos(), r * ph.sin(), z]
    };
    let apex = m.add_joint(pt(0.0, 0, 8.0));
    let mid: Vec<JointId> = (0..12).map(|k| m.add_joint(pt(3.0, k, 5.0))).collect();
    let low: Vec<JointId> = (0..12).map(|k| m.add_joint(pt(6.0, k, 2.0))).collect();
    for k in 0..12 {
        let k1 = (k + 1) % 12;
        areas.push(m.add_area(vec![mid[k], mid[k1], apex], shell));
        areas.push(m.add_area(vec![low[k], low[k1], mid[k1], mid[k]], shell));
    }
    let cone = SnowRoof { name: "C".into(), areas, ..Default::default() };
    assert!(snow::compute(&m, &definition(SnowCode::Asce7_22(p), cone)).is_err());
}
