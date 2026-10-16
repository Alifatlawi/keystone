//! ASCE 7-22 snow on continuous members (7.5), sawtooth (7.6.3) and curved
//! roofs (7.4.2, 7.6.2), drifts at parapets and projections (7.8) and
//! sliding snow (7.9) against the worked examples of the ASCE "Snow Loads:
//! Guide to the Snow Load Provisions of ASCE 7-22" (O'Rourke), with base
//! reactions equal to the snow of every arrangement.

use keystone_core::snow::*;
use keystone_core::*;
use keystone_loads::snow::{self, Shape};
use keystone_solver::CaseResult;

const PSF: f64 = snow::asce7::PSF;
const FT: f64 = snow::asce7::FOOT;
const L: f64 = 6.0;

fn model() -> (Model, ShellSectionId) {
    let mut m = templates::blank(1, 1.0, 1, 1.0, 1, 1.0);
    let conc = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", conc, ShellKind::Shell, 0.1));
    (m, shell)
}

/// Shell areas from plane polygons, every corner supported.
fn shells(m: &mut Model, shell: ShellSectionId, polys: &[Vec<[f64; 3]>]) -> Vec<AreaId> {
    let mut out = Vec::new();
    for poly in polys {
        let joints: Vec<JointId> = poly
            .iter()
            .map(|&p| {
                let j = m.joint_at_or_add(p, 1e-9);
                m.joints[j].restraint = restraint::FIXED;
                j
            })
            .collect();
        out.push(m.add_area(joints, shell));
    }
    out
}

/// A roof with a constant cross-section along X (0 ≤ x ≤ L); vertical steps get no area.
fn section_roof(points: &[(f64, f64)]) -> (Model, SnowRoof) {
    let (mut m, shell) = model();
    let polys: Vec<Vec<[f64; 3]>> = points
        .windows(2)
        .filter(|w| (w[1].0 - w[0].0).abs() > 1e-9)
        .map(|w| vec![[0.0, w[0].0, w[0].1], [L, w[0].0, w[0].1], [L, w[1].0, w[1].1], [0.0, w[1].0, w[1].1]])
        .collect();
    let areas = shells(&mut m, shell, &polys);
    (m, SnowRoof { name: "R1".into(), areas, ..Default::default() })
}

/// A flat rectangle of shells from (0, 0) to (x, y) at height z.
fn flat(x: f64, y: f64, z: f64) -> (Model, SnowRoof) {
    let (mut m, shell) = model();
    let areas = shells(&mut m, shell, &[vec![[0.0, 0.0, z], [x, 0.0, z], [x, y, z], [0.0, y, z]]]);
    (m, SnowRoof { name: "R1".into(), areas, ..Default::default() })
}

fn asce(pg_psf: f64, ce: f64, ct: f64) -> Asce7Snow {
    Asce7Snow { pg: pg_psf * PSF, ce, ct, w2: 0.55, minimum: false, rain_on_snow: false, ..Default::default() }
}

fn definition(p: Asce7Snow, roof: SnowRoof) -> SnowLoads {
    SnowLoads { roofs: vec![roof], ..SnowLoads::new(SnowCode::Asce7_22(p)) }
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs {b}");
}

/// Generates, analyses and checks Σ Fz = the snow of each arrangement.
fn check_reactions(m: &mut Model, def: &SnowLoads) -> (snow::SnowOutcome, snow::Applied) {
    let (out, applied) = snow::generate(m, def).unwrap();
    let results = keystone_solver::analyze(m).unwrap();
    for (k, &case) in applied.cases.iter().enumerate() {
        let fz = match &results.cases[&case] {
            CaseResult::Static(s) => s.base_reaction[2],
            other => panic!("not static: {other:?}"),
        };
        close(fz, out.pattern_total(k), 1e-6, &format!("Σ Fz of {}", m.cases[case].name));
    }
    (out, applied)
}

/// Guide Example G5-2: purlins continuous over four spans of 23, 27, 27
/// and 23 ft, 5 ft apart, ps = 18.5 psf: full 92.5 lb/ft, half 46.3 lb/ft;
/// Cases 1, 2 and 3 of 7.5.1 (here every combination: 2 + 2 + 3; the guide
/// draws 1, 2, 3A, 3B and leaves the rest to symmetry). The supports are
/// the ends of the purlin pieces.
#[test]
fn asce_partial_loads_on_continuous_purlins_g5_2() {
    let (mut m, _) = model();
    let beam = m.sections.find("BEAM").unwrap();
    let xs = [0.0, 23.0, 50.0, 77.0, 100.0].map(|v| v * FT);
    let mut frames = Vec::new();
    for row in 0..3 {
        let y = 5.0 * FT * row as f64;
        for w in xs.windows(2) {
            let f = m.add_frame_between([w[0], y, 4.0], [w[1], y, 4.0], beam);
            for j in [m.frames[f].joint_i, m.frames[f].joint_j] {
                m.joints[j].restraint = restraint::FIXED;
            }
            frames.push(f);
        }
    }
    let roof = SnowRoof { name: "R1".into(), frames: frames.clone(), frame_width: 5.0 * FT, ridge: RidgeAxis::X, partial: Some(PartialLoading { along_x: true, supports: Vec::new() }), ..Default::default() };
    let (out, applied) = check_reactions(&mut m, &definition(asce(18.5 / 0.7, 1.0, 1.0), roof));
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-P1a", "S-P1b", "S-P2a", "S-P2b", "S-P3-1", "S-P3-2", "S-P3-3"]);
    let w = |pattern: PatternId, f: FrameId| -> f64 {
        m.frame_loads
            .iter()
            .filter(|l| l.pattern == pattern && l.frame == f)
            .map(|l| match l.kind {
                FrameLoadKind::Distributed { value_start, .. } => value_start,
                _ => 0.0,
            })
            .sum()
    };
    // The middle row (frames 4…7).
    let plf = PSF * FT;
    close(w(applied.patterns[1], frames[4]) / plf, 92.5, 1e-9, "case 1: full first span");
    close(w(applied.patterns[1], frames[5]) / plf, 46.25, 1e-9, "case 1: half elsewhere");
    close(w(applied.patterns[5], frames[5]) / plf, 92.5, 1e-9, "case 3, spans 1 and 2");
    close(w(applied.patterns[5], frames[6]) / plf, 46.25, 1e-9, "case 3, span 3");
    assert!(out.trace_lines().iter().any(|l| l.contains("Partial loads (7.5.1): 4 spans")));
    // A gable roof between 1/2 on 12 and 7 on 12 with members across the ridge: not required.
    let t = 15f64.to_radians().tan();
    let (model, mut roof) = section_roof(&[(0.0, 3.0), (5.0, 3.0 + 5.0 * t), (10.0, 3.0)]);
    roof.partial = Some(PartialLoading { along_x: false, supports: vec![5.0] });
    let out = snow::compute(&model, &definition(Asce7Snow { unbalanced: false, ..asce(30.0, 1.0, 1.0) }, roof)).unwrap();
    assert_eq!(out.patterns.len(), 1);
    assert!(out.trace_lines().iter().any(|l| l.contains("not required (the unbalanced loads of 7.6.1 cover them)")));
}

/// Guide Example G9-1: snow sliding off a 4 on 12 shingled residence roof
/// (W = 18 ft, pg = 30 psf, Ce = 1.0, Ct = 1.2: pf = 25.2 psf) onto a 12 ft
/// wide garage: 0.4·25.2·18 = 181 lb/ft over 15 ft, reduced to 12/15 for
/// the 12 ft garage: 12.1 psf on top of ps = 25.2 psf, 37.3 psf in all.
#[test]
fn asce_sliding_snow_g9_1() {
    let (mut m, shell) = model();
    let (g0, g1) = (12.0 * FT, 48.0 * FT);
    let ridge = 30.0 * FT;
    let (ze, zr) = (5.0, 5.0 + 6.0 * FT);
    let garage = shells(&mut m, shell, &[vec![[0.0, 0.0, 3.0], [8.0, 0.0, 3.0], [8.0, g0, 3.0], [0.0, g0, 3.0]]]);
    let house = shells(&mut m, shell, &[vec![[0.0, g0, ze], [8.0, g0, ze], [8.0, ridge, zr], [0.0, ridge, zr]], vec![[0.0, ridge, zr], [8.0, ridge, zr], [8.0, g1, ze], [0.0, g1, ze]]]);
    let lower = SnowRoof {
        name: "Garage".into(),
        areas: garage,
        ridge: RidgeAxis::X,
        step: Some(RoofStep { at_end: true, h: 2.0, b1: 36.0 * FT, mu_s: 0.0, upper_roof: Some("House".into()) }),
        ..Default::default()
    };
    let upper = SnowRoof { name: "House".into(), areas: house, ..Default::default() };
    let p = Asce7Snow { unbalanced: false, ..asce(30.0, 1.0, 1.2) };
    let def = SnowLoads { roofs: vec![lower, upper], ..SnowLoads::new(SnowCode::Asce7_22(p)) };
    let (out, applied) = check_reactions(&mut m, &def);
    let k = applied.patterns.iter().position(|&p| m.patterns[p].name == "S-Garage-SL").unwrap();
    let pieces = &out.patterns[k].profiles[0].pieces;
    let strip = pieces.iter().find(|p| p.what.contains("sliding")).unwrap();
    close(strip.q[0] / PSF - 25.2, 0.4 * 25.2 * 18.0 / 15.0, 1e-9, "sliding surcharge");
    assert!((strip.q[0] / PSF - 37.3).abs() < 0.05, "published 37.3 psf: {}", strip.q[0] / PSF);
    close(strip.width(), g0, 1e-9, "the whole 12 ft garage");
    assert!(out.trace_lines().iter().any(|l| l.contains("narrower than 15 ft")));
}

/// Guide Example G6-5: a sawtooth greenhouse, pg = 35 psf, Ce = 1.0, Ct =
/// 0.85: pf = 20.8 psf (printed 21); spans of 20 ft rising 4 ft. Cs = 1
/// (7.4.3); unbalanced 0.5·pf = 10.4 psf (printed 11) at the high points
/// and 2·pf/Ce = 41.7 psf (printed 42) at the valleys; the snow-surface
/// limit 0.5·pf + γ·4 ft (γ = 18.55 pcf) = 84.6 psf does not govern. With
/// a rise of 1 ft (2.9°) it does: 10.4 + 18.55·1 = 29.0 psf.
#[test]
fn asce_sawtooth_g6_5() {
    for (rise, valley) in [(4.0, 2.0 * 0.7 * 35.0 * 0.85), (1.0, 0.35 * 35.0 * 0.85 + 18.55 * 1.0)] {
        let z = 4.0;
        let (s, r) = (20.0 * FT, rise * FT);
        let (mut model, roof) = section_roof(&[(0.0, z + r), (s, z), (s, z + r), (2.0 * s, z), (2.0 * s, z + r), (3.0 * s, z)]);
        let (out, _) = check_reactions(&mut model, &definition(asce(35.0, 1.0, 0.85), roof));
        assert_eq!(out.roofs[0].geometry.shape, Shape::MultiSpan);
        let pf = 0.7 * 35.0 * 0.85;
        assert!(out.patterns[0].profiles[0].pieces.iter().all(|p| (p.q[0] / PSF - pf).abs() < 1e-9), "Cs = 1");
        let ub = &out.patterns[1].profiles[0].pieces;
        close(ub[0].q[0] / PSF, 0.5 * pf, 1e-9, "0.5·pf at the high point");
        close(ub[0].q[1] / PSF, valley, 1e-6, "valley");
        assert_eq!(ub[2].q[0], ub[2].q[1], "the last slope ends at an outer eave: pf");
    }
}

/// Guide Example G6-4: a circular arc roof, span 80 ft, rise 15 ft (R =
/// 60.83 ft, eave slope 41.1°: Case 2 of Figure 7.4-2), pg = 22 psf, Ce =
/// 0.9, Ct = 1.16: pf = 16.1 psf; unbalanced 0.5·pf = 8 psf at the crown
/// and 2·pf·Cs(30°)/Ce = 36 psf at the 30° point. At the eave the guide
/// uses Cs* = 1 − (41 − 30)/40 = 0.73 (26 psf), the line of Figure
/// 7.4-1(a), although it names curve (b) for Ct = 1.16; here curve (b)
/// "all other surfaces" gives Cs* = (70 − 41.1)/32.5 = 0.889.
#[test]
fn asce_curved_roof_g6_4() {
    let r = 60.833_333 * FT;
    let half = 40.0 * FT;
    let crown = 6.0 + 15.0 * FT;
    let zc = crown - r;
    let n = 16;
    let pts: Vec<(f64, f64)> = (0..=n).map(|k| -half + 2.0 * half * k as f64 / n as f64).map(|u| (u, zc + (r * r - u * u).sqrt())).collect();
    let (mut model, roof) = section_roof(&pts);
    let (out, _) = check_reactions(&mut model, &definition(asce(22.0, 0.9, 1.16), roof));
    assert_eq!(out.roofs[0].geometry.shape, Shape::Curved);
    let pf: f64 = 0.7 * 0.9 * 1.16 * 22.0;
    assert!((pf - 16.1).abs() < 0.05);
    assert_eq!(out.patterns.len(), 3, "balanced and two unbalanced (secant within 10°…60°)");
    let ub = &out.patterns[1].profiles[0].pieces;
    close(ub[0].q[0] / PSF, 0.5 * pf, 1e-9, "crown");
    assert!((ub[0].q[1] / PSF - 36.0).abs() < 0.5, "30° point {}", ub[0].q[1] / PSF);
    close(ub[0].u[1], 0.5 * r, 1e-6, "the 30° point R·sin 30° from the crown");
    let eave = (40.0f64 / 60.833_333).asin().to_degrees();
    close(ub[1].q[1] / PSF, 2.0 * pf * (70.0 - eave) / 32.5 / 0.9, 1e-6, "eave, curve (b)");
    let bal = &out.patterns[0].profiles[0].pieces;
    close(bal[bal.len() - 1].q[1] / PSF, pf * (70.0 - eave) / 32.5, 1e-6, "balanced at the eave");
    assert!(out.trace_lines().iter().any(|l| l.contains("Case 2")));
}

/// Guide Example G8-1: a parapet 5.2 ft high, pg = 30 psf, ps = 21 psf, W2
/// = 0.55, γ = 17.9 pcf (printed 18): hb = 1.17 ft, hc = 4.03 ft; lu =
/// 220 ft: 0.75·hd = 3.72 ft (printed 3.71) < hc, pd = 66.6 psf (printed
/// 66.8 with γ = 18), w = 8·0.75·hd = 29.7 ft.
#[test]
fn asce_parapet_drift_g8_1() {
    let (mut m, mut roof) = flat(100.0 * FT, 220.0 * FT, 6.0);
    roof.obstructions = vec![Obstruction { kind: ObstructionKind::Parapet(RoofEdge::MaxY), h: 5.2 * FT }];
    let (out, applied) = check_reactions(&mut m, &definition(asce(30.0, 1.0, 1.0), roof));
    assert_eq!(m.patterns[applied.patterns[1]].name, "S-par+Y");
    let patch = &out.patterns[1].profiles[0].patches[0];
    let hd = 0.75 * snow::asce7::drift_height_ft(30.0, 220.0, 0.55, 17.9);
    assert!((hd - 3.71).abs() < 0.015, "{hd}");
    close(patch.q[0] / PSF, hd * 17.9, 1e-9, "pd");
    close((patch.at[0] - patch.at[1]).abs() / FT, 8.0 * hd, 1e-9, "w");
    assert!((8.0 * hd - 29.7).abs() < 0.1);
}

/// Guide Example G8-2: a rooftop unit 4 ft high, 12 × 20 ft in plan, on
/// the G8-1 roof: hc = 4.0 − 1.17 = 2.83 ft; its 12 ft sides are shorter
/// than 15 ft (no drift there); across the 20 ft sides lu = 160 ft gives
/// 0.75·hd = 3.33 ft > hc, so the drift is hc high and 8·hc wide (22.6 ft;
/// printed 22.4 with hc = 2.8), 21 + 2.83·17.9 = 71.6 psf at the unit
/// (printed 72).
#[test]
fn asce_projection_drift_g8_2() {
    let (mut m, mut roof) = flat(100.0 * FT, 200.0 * FT, 6.0);
    let (x0, y0) = (40.0 * FT, 160.0 * FT);
    roof.obstructions = vec![Obstruction { kind: ObstructionKind::Projection { from: [x0, y0 - 12.0 * FT], to: [x0 + 20.0 * FT, y0] }, h: 4.0 * FT }];
    let (out, applied) = check_reactions(&mut m, &definition(asce(30.0, 1.0, 1.0), roof));
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-proj1Y"], "no drift at the 12 ft faces normal to X");
    let patches = &out.patterns[1].profiles[0].patches;
    assert_eq!(patches.len(), 2);
    let hc = 4.0 - 21.0 / 17.9;
    for p in patches {
        close(p.q[0] / PSF, hc * 17.9, 1e-9, "pd = hc·γ");
        close((p.at[1] - p.at[0]).abs() / FT, 8.0 * hc, 1e-9, "w = 8·hc");
    }
    assert!(((21.0 + hc * 17.9) - 72.0).abs() < 0.5);
}
