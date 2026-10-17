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
