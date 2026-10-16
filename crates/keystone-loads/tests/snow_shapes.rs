//! Snow on multi-span, curved and hipped roofs and drifts at parapets and
//! projections (EN 1991-1-3 5.3.4, 5.3.5, 5.3.3, 6.2): shape coefficients
//! against published and hand values, and base reactions equal to the
//! snow of every arrangement (the roofs' corners are supported).

use keystone_core::snow::*;
use keystone_core::*;
use keystone_loads::snow::{self, Shape};
use keystone_solver::CaseResult;

const L: f64 = 6.0;

struct Built {
    model: Model,
    roof: SnowRoof,
}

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

/// A roof with a constant cross-section along X (0 ≤ x ≤ L): one area per
/// straight piece between consecutive (y, z) points; vertical steps (two
/// points at one y) get no area.
fn section_roof(points: &[(f64, f64)]) -> Built {
    let (mut m, shell) = model();
    let polys: Vec<Vec<[f64; 3]>> = points
        .windows(2)
        .filter(|w| (w[1].0 - w[0].0).abs() > 1e-9)
        .map(|w| vec![[0.0, w[0].0, w[0].1], [L, w[0].0, w[0].1], [L, w[1].0, w[1].1], [0.0, w[1].0, w[1].1]])
        .collect();
    let areas = shells(&mut m, shell, &polys);
    Built { model: m, roof: SnowRoof { name: "R1".into(), areas, ..Default::default() } }
}

fn en(sk: f64) -> SnowCode {
    SnowCode::En1991_1_3(En1991Snow { sk, ..Default::default() })
}

fn definition(code: SnowCode, roof: SnowRoof) -> SnowLoads {
    SnowLoads { roofs: vec![roof], ..SnowLoads::new(code) }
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

/// JRC workshop "EN 1991-1-3 Snow loads – background and applications"
/// (Formichi, Brussels 2008), example (4), slides 49–52: a two-span roof,
/// slopes α1 = 40° (outer, left of each span) and α2 = 30°, sk = 2.85
/// kN/m², Ce = Ct = 1. Published: case (i) 1.51 / 2.28 kN/m² (μ 0.53 /
/// 0.80); case (ii) 4.56 kN/m² at the valley (ᾱ = 35°, μ = 1.60) falling to
/// 1.51 at the left ridge and 2.28 at the right one, the outer slopes 1.51
/// and 2.28. The A1:2015 names: μ2 for the slopes, μ3 at the valley.
#[test]
fn en_multi_span_jrc_example() {
    let (h, a, b) = (3.0, 3.0 / 40f64.to_radians().tan(), 3.0 / 30f64.to_radians().tan());
    let z = 4.0;
    let Built { mut model, roof } = section_roof(&[(0.0, z), (a, z + h), (a + b, z), (2.0 * a + b, z + h), (2.0 * a + 2.0 * b, z)]);
    let code = SnowCode::En1991_1_3(En1991Snow { sk: 2.85e3, nordic: true, ..Default::default() });
    let (out, _) = check_reactions(&mut model, &definition(code, roof));
    let g = &out.roofs[0].geometry;
    assert_eq!(g.shape, Shape::MultiSpan);
    assert_eq!(g.valleys.len(), 1);
    assert_eq!(out.patterns.len(), 2);
    let kn = |v: f64| v / 1e3;
    // Case (i): μ2 of each slope.
    let p0 = &out.patterns[0].profiles[0].pieces;
    assert!((kn(p0[0].q[0]) - 1.51).abs() <= 0.0101 && (kn(p0[1].q[0]) - 2.28).abs() < 0.005, "{p0:?}");
    // Case (ii).
    let p1 = &out.patterns[1].profiles[0].pieces;
    assert_eq!(p1.len(), 4);
    assert!((kn(p1[0].q[0]) - 1.51).abs() <= 0.0101 && p1[0].q[0] == p1[0].q[1], "outer left slope");
    close(p1[1].q[0], p1[0].q[0], 1e-12, "the drift starts at the outer slope's load at the ridge");
    close(kn(p1[1].q[1]), 4.56, 1e-12, "μ3(35°)·sk at the valley");
    close(kn(p1[2].q[0]), 4.56, 1e-12, "valley");
    close(kn(p1[2].q[1]), 2.28, 1e-12, "the right ridge: the outer slope's 2.28");
    close(kn(p1[3].q[0]), 2.28, 1e-12, "outer right slope");
    let lines = out.trace_lines();
    assert!(lines.iter().any(|l| l.contains("μ3(ᾱ1) = 1.6") && l.contains("[5.3.4, Table 5.2]")), "{lines:#?}");
}

/// A sawtooth roof (vertical steps between the spans) and a valley side
/// steeper than 60° are refused by 5.3.4(4).
#[test]
fn en_multi_span_refusals() {
    let Built { model, roof } = section_roof(&[(0.0, 6.0), (8.0, 4.0), (8.0, 6.0), (16.0, 4.0)]);
    let e = snow::compute(&model, &definition(en(1e3), roof)).unwrap_err();
    assert!(e.contains("5.3.4(4)") && e.contains("vertical step"), "{e}");
    let t = 65f64.to_radians().tan();
    let Built { model, roof } = section_roof(&[(0.0, 3.0), (5.0, 3.0 + 5.0 * t), (10.0, 3.0), (15.0, 3.0 + 5.0 * t), (20.0, 3.0)]);
    let e = snow::compute(&model, &definition(en(1e3), roof)).unwrap_err();
    assert!(e.contains("steeper than 60°"), "{e}");
}

/// A barrel (radius 10 m) drawn with 8 facets from 120° to 60°: b = 10 m,
/// h = 10 − 10·sin 60° = 1.340 m, every slope ≤ 30°, so ls = b. μ4 = 0.2 +
/// 10·h/b = 1.540 (A1:2015 Eq. 5.5); case (i) 0.8 over ls; case (ii)
/// triangles 0.5·μ4 and μ4 peaking at ls/4 and 3ls/4, for wind from either
/// side. Hand totals: (i) 0.8·sk·b·L; (ii) 0.5·(0.5μ4 + μ4)·sk·(ls/2)·L.
#[test]
fn en_cylindrical_roof() {
    let sk = 1.0e3;
    let pts: Vec<(f64, f64)> = (0..=8).map(|k| (120.0 - 7.5 * k as f64).to_radians()).map(|t| (10.0 + 10.0 * t.cos() - 5.0, 3.0 + 10.0 * t.sin())).collect();
    let Built { mut model, roof } = section_roof(&pts);
    let (out, applied) = check_reactions(&mut model, &definition(en(sk), roof.clone()));
    let g = &out.roofs[0].geometry;
    assert_eq!(g.shape, Shape::Curved);
    assert_eq!(out.patterns.len(), 3);
    let h = 10.0 - 10.0 * 60f64.to_radians().sin();
    let m4 = 0.2 + 10.0 * h / 10.0;
    close(out.pattern_total(0), 0.8 * sk * 10.0 * L, 1e-9, "(i)");
    close(out.pattern_total(1), 0.5 * 1.5 * m4 * sk * 5.0 * L, 1e-9, "(ii)");
    let peaks: Vec<f64> = out.patterns[1].profiles[0].pieces.iter().map(|p| p.coef[1]).collect();
    close(peaks[0], 0.5 * m4, 1e-9, "0.5·μ4 at ls/4");
    close(peaks[2], m4, 1e-9, "μ4 at 3ls/4");
    assert_eq!(model.patterns[applied.patterns[2]].name, "S-ii-r");
    // Facets crossing the peaks get free loads (one per piece).
    assert!(applied.free_loads > 0);
    // Steep eaves (from 160° to 20°): ls = 2·10·sin 60° = 17.32 m < b = 18.79 m; μ4 capped at 2.0.
    let pts: Vec<(f64, f64)> = (0..=14).map(|k| (160.0 - 10.0 * k as f64).to_radians()).map(|t| (10.0 * t.cos(), 3.0 + 10.0 * t.sin())).collect();
    let Built { model, roof: steep } = section_roof(&pts);
    let out = snow::compute(&model, &definition(en(sk), steep.clone())).unwrap();
    close(out.pattern_total(0), 0.8 * sk * 20.0 * 60f64.to_radians().sin() * L, 1e-9, "(i) over ls only");
    assert!(out.trace_lines().iter().any(|l| l.contains("μ4 = min(") && l.ends_with("= 2  [5.3.5(1), Eq. 5.5 (A1)]")), "{:#?}", out.trace_lines());
    // Snow fences on a cylindrical roof: National Annex rules, refused.
    let e = snow::compute(&model, &definition(en(sk), SnowRoof { obstructed: true, ..steep })).unwrap_err();
    assert!(e.contains("5.3.5(1) NOTE 2"), "{e}");
}

/// A hipped roof 12 × 6 m: main slopes 30° (μ2 = 0.8), hip ends 50° (μ2 =
/// 0.8·10/30 = 0.267); the total is sk·(0.8·A_main + 0.267·A_ends) with the
/// ends' plan triangles 2 × ½·6·(H/tan 50°).
#[test]
fn en_hipped_roof() {
    let (sk, ze) = (1.5e3, 3.0);
    let rise = 3.0 * 30f64.to_radians().tan();
    let run = rise / 50f64.to_radians().tan();
    let (x0, x1) = (run, 12.0 - run);
    let zr = ze + rise;
    let (mut m, shell) = model();
    let areas = shells(&mut m, shell, &[
        vec![[0.0, 0.0, ze], [12.0, 0.0, ze], [x1, 3.0, zr], [x0, 3.0, zr]],
        vec![[12.0, 6.0, ze], [0.0, 6.0, ze], [x0, 3.0, zr], [x1, 3.0, zr]],
        vec![[0.0, 6.0, ze], [0.0, 0.0, ze], [x0, 3.0, zr]],
        vec![[12.0, 0.0, ze], [12.0, 6.0, ze], [x1, 3.0, zr]],
    ]);
    let roof = SnowRoof { name: "H".into(), areas, ..Default::default() };
    let (out, applied) = check_reactions(&mut m, &definition(en(sk), roof));
    let g = &out.roofs[0].geometry;
    assert_eq!((g.shape, g.axis), (Shape::Hip, snow::Axis::X));
    assert_eq!(out.patterns.len(), 1, "no drifted arrangement for hipped roofs");
    let ends = 2.0 * 0.5 * 6.0 * run;
    close(out.pattern_total(0), sk * (0.8 * (72.0 - ends) + 0.8 * 10.0 / 30.0 * ends), 1e-9, "total");
    assert_eq!(applied.area_loads, 4, "each slope one uniform area load");
    assert!(out.trace_lines().iter().any(|l| l.contains("no drifted arrangement for hipped roofs")));
}

/// SBE "Single-Storey Steel Buildings, Part 3: Actions", Appendix A, 3.4
/// (sheet 6): drift at a parapet 1.25 m high, sk = 0.65 kN/m², γ = 2
/// kN/m³: μ2 = 2·1.25/0.65 = 3.8 → 2.0, s = 1.30 kN/m², ls = 2·1.25 =
/// 2.5 → 5 m (Eq. 6.1–6.3). Here on a flat roof 20 × 10 m with the parapet
/// along its +Y edge: μ1 = 0.8 everywhere plus the drift; total = 0.52·200
/// + ½·0.78·5·20 kN.
#[test]
fn en_parapet_drift_sbe_example() {
    let sk = 0.65e3;
    let (mut m, shell) = model();
    let areas = shells(&mut m, shell, &[vec![[0.0, 0.0, 5.0], [20.0, 0.0, 5.0], [20.0, 10.0, 5.0], [0.0, 10.0, 5.0]]]);
    let roof = SnowRoof { name: "R1".into(), areas, obstructions: vec![Obstruction { kind: ObstructionKind::Parapet(RoofEdge::MaxY), h: 1.25 }], ..Default::default() };
    let (out, applied) = check_reactions(&mut m, &definition(en(sk), roof));
    assert_eq!(out.patterns.len(), 2);
    let p = &out.patterns[1].profiles[0];
    assert_eq!(p.patches.len(), 1);
    close(p.patches[0].coef[0], 2.0, 1e-12, "μ2 capped at 2.0");
    close(p.patches[0].q[0] + 0.8 * sk, 1.30e3, 1e-12, "1.30 kN/m² at the parapet");
    close(out.pattern_total(1), 0.52e3 * 200.0 + 0.5 * 0.78e3 * 5.0 * 20.0, 1e-9, "total");
    assert_eq!(m.patterns[applied.patterns[1]].name, "S-par+Y");
    let lines = out.trace_lines();
    assert!(lines.iter().any(|l| l.contains("μ2 = γ·h/sk") && l.contains("3.846")), "{lines:#?}");
    assert!(lines.iter().any(|l| l.contains("ls = 2·h, within 5…15 m") && l.contains("= 5 m")), "{lines:#?}");
}

/// A projection 2 × 2 m in the middle of a flat 20 × 20 m roof, 1 m high,
/// sk = 1 kN/m²: μ2 = 2.0, ls = 5 m on each side; one pattern for the faces
/// normal to X and one for Y, each adding 2 × ½·1.2·5·2 kN. Purlins along
/// X every 2 m carry it exactly (tributary 2 m).
#[test]
fn en_projection_drifts_on_shells_and_purlins() {
    let sk = 1.0e3;
    let (mut m, shell) = model();
    let areas = shells(&mut m, shell, &[vec![[0.0, 0.0, 4.0], [20.0, 0.0, 4.0], [20.0, 20.0, 4.0], [0.0, 20.0, 4.0]]]);
    let ob = Obstruction { kind: ObstructionKind::Projection { from: [9.0, 9.0], to: [11.0, 11.0] }, h: 1.0 };
    let roof = SnowRoof { name: "R1".into(), areas, obstructions: vec![ob.clone()], ..Default::default() };
    let (out, applied) = check_reactions(&mut m, &definition(en(sk), roof));
    assert_eq!(out.patterns.len(), 3);
    for k in [1, 2] {
        close(out.pattern_total(k), 0.8 * sk * 400.0 + 2.0 * 0.5 * 1.2 * sk * 5.0 * 2.0, 1e-9, "base + two drifts");
    }
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-proj1X", "S-proj1Y"]);

    // Purlins along X at y = 1, 3, …, 19 (2 m apart), each supported at both ends.
    let (mut m, _) = model();
    let beam = m.sections.find("BEAM").unwrap();
    let mut frames = Vec::new();
    for k in 0..10 {
        let y = 1.0 + 2.0 * k as f64;
        let f = m.add_frame_between([0.0, y, 4.0], [20.0, y, 4.0], beam);
        for j in [m.frames[f].joint_i, m.frames[f].joint_j] {
            m.joints[j].restraint = restraint::FIXED;
        }
        frames.push(f);
    }
    let roof = SnowRoof { name: "R1".into(), frames, frame_width: 2.0, ridge: RidgeAxis::X, obstructions: vec![ob], ..Default::default() };
    let (out, _) = check_reactions(&mut m, &definition(en(sk), roof));
    // The purlins span y = 1…19: the roof found is 20 × 18 m.
    close(out.pattern_total(1), 0.8 * sk * 360.0 + 12.0e3, 1e-9, "purlins");
}

/// A projection outside the roof and an obstruction on a sloped roof are refused.
#[test]
fn en_obstruction_refusals() {
    let (mut m, shell) = model();
    let areas = shells(&mut m, shell, &[vec![[0.0, 0.0, 4.0], [10.0, 0.0, 4.0], [10.0, 10.0, 4.0], [0.0, 10.0, 4.0]]]);
    let ob = Obstruction { kind: ObstructionKind::Projection { from: [9.0, 9.0], to: [12.0, 11.0] }, h: 1.0 };
    let roof = SnowRoof { name: "R1".into(), areas, obstructions: vec![ob], ..Default::default() };
    let e = snow::compute(&m, &definition(en(1e3), roof)).unwrap_err();
    assert!(e.contains("not inside the roof's plan"), "{e}");
    let Built { model, mut roof } = section_roof(&[(0.0, 3.0), (5.0, 5.0), (10.0, 3.0)]);
    roof.obstructions = vec![Obstruction::default()];
    let e = snow::compute(&model, &definition(en(1e3), roof)).unwrap_err();
    assert!(e.contains("quasi-horizontal"), "{e}");
}
