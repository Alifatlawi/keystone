//! Snow loads on a duopitch roof (and its variants) modelled with shell
//! areas, floor load areas or rafters: the shape coefficients against hand
//! values, the loads written into the model, and base reactions equal to
//! the snow on the plan area.
//!
//! The roof: eaves along X at Y = 0 and Y = 2·w (z = 3 m), ridge at Y = w,
//! 6 m long (X = 0…6), pitch α on both sides, four columns fixed at the base.

use keystone_core::snow::*;
use keystone_core::*;
use keystone_loads::snow::{self, Shape};
use keystone_solver::{AnalysisResults, CaseResult};

const EAVE: f64 = 3.0;
const LENGTH: f64 = 6.0;

/// What carries the snow in the test roof.
#[derive(Clone, Copy, PartialEq)]
enum Carrier {
    Shells,
    LoadAreas,
    Rafters,
}

struct Roof {
    model: Model,
    roof: SnowRoof,
}

/// A duopitch roof of half-width `w` and pitches `alpha` (degrees), slopes
/// to −Y and +Y; `alpha[1] = None` gives a monopitch roof (high at Y = w,
/// only the −Y slope).
fn build(w: f64, alpha: [Option<f64>; 2], carrier: Carrier) -> Roof {
    let mut m = templates::blank(1, LENGTH, 2, w, 1, EAVE);
    let beam = m.sections.find("BEAM").unwrap();
    let col = m.sections.find("COL").unwrap();
    let conc = m.materials.find("CONC").unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", conc, ShellKind::Shell, 0.1));
    let a0 = alpha[0].unwrap();
    let zr = EAVE + w * a0.to_radians().tan();
    let ys: Vec<f64> = if alpha[1].is_some() { vec![0.0, w, 2.0 * w] } else { vec![0.0, w] };
    let z_at = |k: usize| match (k, alpha[1]) {
        (1, _) => zr,
        (2, Some(a1)) => zr - w * a1.to_radians().tan(),
        _ => EAVE,
    };
    let mut line = Vec::new();
    for (k, &y) in ys.iter().enumerate() {
        let a = m.add_joint([0.0, y, z_at(k)]);
        let b = m.add_joint([LENGTH, y, z_at(k)]);
        line.push((a, b));
        // Purlin / eave beam / ridge beam along X.
        m.add_frame(a, b, beam);
    }
    for &(a, b) in [line[0], line[line.len() - 1]].iter() {
        for j in [a, b] {
            let p = m.joints[j].position;
            let base = m.add_joint([p[0], p[1], 0.0]);
            m.joints[base].restraint = restraint::FIXED;
            m.add_frame(base, j, col);
        }
    }
    let mut r = SnowRoof { name: "R1".into(), ..Default::default() };
    for k in 0..ys.len() - 1 {
        let (a0j, b0j) = line[k];
        let (a1j, b1j) = line[k + 1];
        let ra = m.add_frame(a0j, a1j, beam);
        let rb = m.add_frame(b0j, b1j, beam);
        match carrier {
            Carrier::Shells => r.areas.push(m.add_area(vec![a0j, b0j, b1j, a1j], shell)),
            Carrier::LoadAreas => r.load_areas.push(m.add_load_area(vec![a0j, b0j, b1j, a1j], Distribution::TwoWay, vec![])),
            Carrier::Rafters => {
                r.frames.extend([ra, rb]);
                r.frame_width = LENGTH / 2.0;
            }
        }
    }
    Roof { model: m, roof: r }
}

fn en(sk: f64) -> SnowCode {
    SnowCode::En1991_1_3(En1991Snow { sk, ..Default::default() })
}

fn definition(code: SnowCode, roof: SnowRoof) -> SnowLoads {
    SnowLoads { roofs: vec![roof], ..SnowLoads::new(code) }
}

fn base_fz(results: &AnalysisResults, case: CaseId) -> f64 {
    match &results.cases[&case] {
        CaseResult::Static(s) => s.base_reaction[2],
        other => panic!("not static: {other:?}"),
    }
}

/// Uniform load of each side (per plan area) in a pattern's profile.
fn side_loads(out: &snow::SnowOutcome, k: usize) -> Vec<f64> {
    out.patterns[k].profiles[0].pieces.iter().map(|p| {
        assert!(p.is_uniform());
        p.q[0]
    }).collect()
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs {b}");
}

/// Generates, analyses and checks Σ Fz = snow on the plan area for every case.
fn check_reactions(m: &mut Model, def: &SnowLoads) -> (snow::SnowOutcome, snow::Applied) {
    let (out, applied) = snow::generate(m, def).unwrap();
    let results = keystone_solver::analyze(m).unwrap();
    for (k, &case) in applied.cases.iter().enumerate() {
        let total = out.pattern_total(k);
        close(base_fz(&results, case), total, 1e-6, &format!("Σ Fz of {}", m.cases[case].name));
    }
    (out, applied)
}

/// EN 1991-1-3 duopitch at 30°: μ1 = 0.8 on both sides (Table 5.2), s =
/// 0.8·Ce·Ct·sk; drifted cases (ii)/(iii) with 0.5·μ1 on one side (Fig. 5.3).
#[test]
fn en_duopitch_30_degrees_on_shells() {
    let sk = 1.5e3;
    let Roof { mut model, roof } = build(5.0, [Some(30.0), Some(30.0)], Carrier::Shells);
    let def = definition(en(sk), roof);
    let (out, applied) = check_reactions(&mut model, &def);
    let g = &out.roofs[0].geometry;
    assert_eq!(g.shape, Shape::Duopitch);
    assert_eq!(g.axis, snow::Axis::X);
    close(g.sides[0].pitch, 30.0, 1e-9, "α1");
    close(g.sides[1].pitch, 30.0, 1e-9, "α2");
    assert_eq!(out.patterns.len(), 3);
    let s = 0.8 * sk;
    assert_eq!(side_loads(&out, 0), vec![s, s]);
    assert_eq!(side_loads(&out, 1), vec![0.5 * s, s]);
    assert_eq!(side_loads(&out, 2), vec![s, 0.5 * s]);
    close(out.pattern_total(0), s * 10.0 * LENGTH, 1e-12, "total (i)");
    let names: Vec<&str> = applied.patterns.iter().map(|&p| model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-ii", "S-iii"]);
    for &p in &applied.patterns {
        assert_eq!(model.patterns[p].kind, PatternType::Snow);
        assert_eq!(model.patterns[p].category(), ActionCategory::Snow(SnowSite::Low));
    }
    // Projected uniform area loads, one per slope and pattern.
    assert_eq!(model.area_loads.len(), 6);
    assert!(model.area_loads.iter().all(|l| l.projected && matches!(l.kind, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, .. })));
    assert!(model.snow.as_ref().unwrap().is_generated_pattern(applied.patterns[1]));
    let lines = out.trace_lines();
    assert!(lines.iter().any(|l| l.contains("μ1(α1) = 0.8") && l.contains("[5.3.3, Table 5.2]")), "{lines:#?}");

    // Regenerating keeps the patterns and cases; a higher site changes ψ.
    let mut def2 = def.clone();
    def2.code = SnowCode::En1991_1_3(En1991Snow { sk, altitude: 1200.0, ..Default::default() });
    let (_, again) = snow::generate(&mut model, &def2).unwrap();
    assert_eq!(again.patterns, applied.patterns);
    assert_eq!(again.cases, applied.cases);
    assert_eq!(again.new_patterns, 0);
    assert_eq!(model.area_loads.len(), 6);
    assert_eq!(model.patterns[again.patterns[0]].category(), ActionCategory::Snow(SnowSite::High));
    // Remove deletes everything it made.
    let n = snow::remove(&mut model);
    assert_eq!(n, (3, 3));
    assert!(model.area_loads.is_empty() && model.snow.is_none());
}

/// 45°: μ1 = 0.8·(60 − 45)/30 = 0.4; 30°/45° unequal pitches.
#[test]
fn en_unequal_pitches_and_steep_slopes() {
    let sk = 1.0e3;
    let Roof { model, roof } = build(4.0, [Some(30.0), Some(45.0)], Carrier::Shells);
    let out = snow::compute(&model, &definition(en(sk), roof.clone())).unwrap();
    let g = &out.roofs[0].geometry;
    close(g.sides[1].pitch, 45.0, 1e-9, "α2");
    let l = side_loads(&out, 0);
    close(l[0], 0.8 * sk, 1e-12, "μ1(30°)");
    close(l[1], 0.4 * sk, 1e-12, "μ1(45°) = 0.4");
    let l = side_loads(&out, 2);
    close(l[1], 0.2 * sk, 1e-12, "0.5·μ1(45°)");
    // Snow fences keep μ1 at 0.8.
    let fenced = SnowRoof { obstructed: true, ..roof };
    let out = snow::compute(&model, &definition(en(sk), fenced)).unwrap();
    close(side_loads(&out, 0)[1], 0.8 * sk, 1e-12, "fenced 45°");
}

/// Monopitch at 70°: μ1 = 0 (α ≥ 60°); at 20° μ1 = 0.8 with Ce, Ct.
#[test]
fn en_monopitch() {
    let Roof { model, roof } = build(3.0, [Some(70.0), None], Carrier::Shells);
    let out = snow::compute(&model, &definition(en(2.0e3), roof)).unwrap();
    assert_eq!(out.roofs[0].geometry.shape, Shape::Monopitch);
    assert_eq!(out.patterns.len(), 1, "one arrangement for undrifted and drifted (5.3.2(3))");
    assert_eq!(side_loads(&out, 0), vec![0.0]);
    assert!(out.loads[0].areas.is_empty(), "no load where μ1 = 0");

    let Roof { mut model, roof } = build(3.0, [Some(20.0), None], Carrier::Shells);
    let code = SnowCode::En1991_1_3(En1991Snow { sk: 2.0e3, ce: 1.2, ct: 0.9, ..Default::default() });
    let (out, _) = check_reactions(&mut model, &definition(code, roof));
    close(side_loads(&out, 0)[0], 0.8 * 1.2 * 0.9 * 2.0e3, 1e-12, "μ1·Ce·Ct·sk");
}

/// The same roof on floor load areas (carried to the eave, ridge beams and
/// rafters) and on rafters with their tributary width.
#[test]
fn en_on_load_areas_and_rafters() {
    let sk = 1.2e3;
    for carrier in [Carrier::LoadAreas, Carrier::Rafters] {
        let Roof { mut model, roof } = build(5.0, [Some(30.0), Some(30.0)], carrier);
        let (out, applied) = check_reactions(&mut model, &definition(en(sk), roof));
        assert_eq!(applied.cases.len(), 3);
        if carrier == Carrier::LoadAreas {
            assert_eq!(applied.load_area_loads, 6);
            assert!(model.load_areas.values().all(|a| a.loads.iter().all(|l| l.projected)));
        } else {
            // Rafters: 0.8·sk·3 m per horizontal metre, projected.
            assert_eq!(applied.frame_loads, 12);
            let l = model.frame_loads.iter().find(|l| l.pattern == applied.patterns[0]).unwrap();
            assert!(l.projected);
            let FrameLoadKind::Distributed { value_start, value_end, start, end, .. } = l.kind else { panic!() };
            close(value_start, 0.8 * sk * 3.0, 1e-12, "w");
            assert_eq!((value_start, start, end), (value_end, 0.0, 1.0));
        }
        close(out.pattern_total(1), 0.75 * 0.8 * sk * 10.0 * LENGTH, 1e-12, "total (ii)");
    }
}

/// A flat roof on shells: μ1(0°) = 0.8; the definition survives deleting a
/// roof area, and the file round trip keeps it.
#[test]
fn en_flat_roof_and_file_round_trip() {
    let Roof { mut model, mut roof } = build(5.0, [Some(0.0), Some(0.0)], Carrier::Shells);
    roof.ridge = RidgeAxis::Auto;
    let (out, _) = check_reactions(&mut model, &definition(en(1.0e3), roof));
    assert_eq!(out.roofs[0].geometry.shape, Shape::Flat);
    assert_eq!(out.patterns.len(), 1);
    let text = serde_json::to_string(&model).unwrap();
    let back: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(back, model);
    let first = model.snow.as_ref().unwrap().roofs[0].areas[0];
    model.delete_areas(&[first].into());
    assert_eq!(model.snow.as_ref().unwrap().roofs[0].areas.len(), 1);
}

/// Objects off the roof planes and frames that are neither rafters nor
/// purlins are refused with their names.
#[test]
fn refuses_what_it_cannot_load() {
    let Roof { mut model, mut roof } = build(5.0, [Some(30.0), Some(30.0)], Carrier::Shells);
    let col = model.frames.iter().find(|(_, f)| model.joints[f.joint_i].position[2] == 0.0).unwrap().0;
    roof.frames.push(col);
    let e = snow::compute(&model, &definition(en(1.0e3), roof.clone())).unwrap_err();
    assert!(e.contains("is not on the duopitch"), "{e}");
    roof.frames.clear();
    // A frame across the roof at an angle in plan (a hip rafter) is refused.
    let beam = model.sections.find("BEAM").unwrap();
    let ends = [[0.0, 0.0, EAVE], [3.0, 5.0, EAVE + 5.0 * 30f64.to_radians().tan()]];
    let hip = model.add_frame_between(ends[0], ends[1], beam);
    roof.frames.push(hip);
    roof.frame_width = 1.0;
    let e = snow::compute(&model, &definition(en(1.0e3), roof.clone())).unwrap_err();
    assert!(e.contains("neither along nor across the ridge"), "{e}");
    roof.frames.clear();
    roof.areas.clear();
    let e = snow::compute(&model, &definition(en(1.0e3), roof)).unwrap_err();
    assert!(e.contains("nothing to load"), "{e}");
}

/// The generated arrangements are alternatives in the combinations: no
/// combination adds two of them, and each one leads somewhere.
#[test]
fn arrangements_are_alternatives_in_combinations() {
    use keystone_core::combination_settings::{CombinationCode, CombinationSettings};
    use keystone_loads::combinations::{case_actions, generate_for};
    let Roof { mut model, roof } = build(5.0, [Some(30.0), Some(30.0)], Carrier::Shells);
    let (_, applied) = snow::generate(&mut model, &definition(en(1.0e3), roof)).unwrap();
    for code in [CombinationCode::En1990, CombinationCode::Asce7] {
        let settings = CombinationSettings::new(code);
        let entries = case_actions(&model, &settings);
        assert!(entries.iter().filter(|e| applied.cases.contains(&e.case)).all(|e| e.group.as_deref() == Some(snow::SNOW_GROUP)));
        let generated = generate_for(&model, &settings, &entries);
        let snow_in = |c: &Combination| c.items.iter().filter(|i| matches!(i.source, ResultSource::Case(k) if applied.cases.contains(&k))).count();
        assert!(generated.combinations().iter().all(|c| snow_in(c) <= 1));
        for &case in &applied.cases {
            assert!(generated.combinations().iter().any(|c| c.items.iter().any(|i| i.source == ResultSource::Case(case))));
        }
    }
}
