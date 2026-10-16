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
    assert!(lines.iter().any(|l| l.contains("μ2(α1) = 0.8") && l.contains("[5.3.3, Table 5.2]")), "{lines:#?}");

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

/// EN 1991-1-3 5.3.6: a flat lower roof 10 m wide against a part 3 m
/// taller (b1 = 10 m), sk = 1 kN/m²: μw = (10 + 10)/(2·3) = 3.33 ≤ γh/sk =
/// 6, ls = 2h = 6 m, μ2 = μs + μw; the load falls linearly to μ1 = 0.8 at
/// 6 m from the wall. Rafters carry it exactly; the shell spanning the
/// change gets free rectangular loads (one per piece of the profile).
#[test]
fn en_drift_at_a_taller_part() {
    let sk = 1.0e3;
    let Roof { mut model, mut roof } = build(5.0, [Some(0.0), Some(0.0)], Carrier::Rafters);
    roof.ridge = RidgeAxis::X;
    roof.step = Some(RoofStep { at_end: false, h: 3.0, b1: 10.0, mu_s: 0.0, ..Default::default() });
    let def = definition(en(sk), roof.clone());
    let (out, applied) = check_reactions(&mut model, &def);
    assert_eq!(out.patterns.len(), 2);
    let p = &out.patterns[1].profiles[0];
    let mu_w = 20.0 / 6.0;
    close(p.pieces[0].coef[0], mu_w, 1e-12, "μ2 = μw at the wall");
    close(p.pieces[0].coef[1], 0.8, 1e-12, "μ1 at ls");
    close(p.pieces[0].u[1] - p.pieces[0].u[0], 6.0, 1e-12, "ls = 2h");
    close(out.pattern_total(1), sk * LENGTH * (0.5 * (mu_w + 0.8) * 6.0 + 0.8 * 4.0), 1e-12, "drift total");
    assert_eq!(model.patterns[applied.patterns[1]].name, "S-drift");
    // The rafter from 5 to 10 m has the end of the drift at 6 m.
    assert!(model.frame_loads.iter().filter(|l| l.pattern == applied.patterns[1]).count() >= 5);

    // Shells: the change of slope at 6 m falls inside the +Y area, which
    // gets two free rectangles (5–6 m linear, 6–10 m uniform).
    let Roof { model: mut shells, roof: mut sr } = build(5.0, [Some(0.0), Some(0.0)], Carrier::Shells);
    sr.ridge = RidgeAxis::X;
    sr.step = roof.step.clone();
    let plus_y = sr.areas[1];
    let (_, applied) = check_reactions(&mut shells, &definition(en(sk), sr));
    let free: Vec<&FreeLoad> = shells.free_loads.iter().filter(|l| l.pattern == applied.patterns[1]).collect();
    assert_eq!(free.len(), 2, "{free:#?}");
    assert!(free.iter().all(|l| l.projected && l.areas == vec![plus_y] && l.plane == FreePlane::XY));
    assert!(free.iter().any(|l| l.shape == FreeShape::Rectangle { from: [0.0, 6.0], to: [LENGTH, 10.0] }));
    assert_eq!(applied.free_loads, 2);
    // Removing the snow loads deletes them.
    assert_eq!(snow::remove(&mut shells).0, 2);
    assert!(shells.free_loads.is_empty());

    // The Dlubal KB 001611 geometry with recommended values: b1 = 10,
    // b2 = 5, h = 3, sk = 0.85: μw = 2.50, ls = 6, μs = 0.67 given → μ2 =
    // 3.17; b2 < ls truncates the drift at the end of the lower roof.
    let Roof { model: half, mut roof } = build(5.0, [Some(0.0), None], Carrier::Rafters);
    roof.ridge = RidgeAxis::X;
    roof.step = Some(RoofStep { at_end: true, h: 3.0, b1: 10.0, mu_s: 0.67, ..Default::default() });
    let out = snow::compute(&half, &definition(en(850.0), roof)).unwrap();
    let p = &out.patterns[1].profiles[0].pieces;
    assert_eq!(p.len(), 1, "truncated: drift over the whole lower roof");
    close(p[0].coef[1], 3.17, 1e-12, "μ2 at the wall (+Y edge)");
    close(p[0].coef[0], 3.17 + (0.8 - 3.17) * 5.0 / 6.0, 1e-12, "interpolated at the far end (NOTE 3)");
    let lines = out.trace_lines();
    assert!(lines.iter().any(|l| l.starts_with("Shape coefficient due to wind drift: μw = (b1 + b2)/(2·h) = (10 m + 5 m)/(2·3 m) = 2.5")), "{lines:#?}");
}

/// Published example (JRC workshop "EN 1991-1-3 Snow loads", Formichi,
/// Brussels 2008, slides 49–52): Sweden zone 2, A = 300 m, sk = 0.790·2 +
/// 0.375 + 300/336 = 2.85 kN/m², Ce = Ct = 1; slopes of 40° and 30°:
/// μ(40°) = 0.53 → 1.51 kN/m², μ(30°) = 0.80 → 2.28 kN/m² (case (i)).
/// The roof there is multi-span; case (i) on each slope is the same rule
/// as on this duopitch roof. ψ = 0.70/0.50/0.20 (Sweden).
#[test]
fn en_jrc_worked_example_slopes() {
    let sk: f64 = 0.790 * 2.0 + 0.375 + 300.0 / 336.0;
    assert!((sk - 2.85e0).abs() < 0.005);
    let Roof { model, roof } = build(4.0, [Some(40.0), Some(30.0)], Carrier::Shells);
    // The slides carry sk = 2.85 and μ = 0.53 rounded: 0.53·2.85 = 1.51,
    // unrounded 0.5333·2.85 = 1.52.
    let code = SnowCode::En1991_1_3(En1991Snow { sk: 2.85e3, altitude: 300.0, nordic: true, ..Default::default() });
    let out = snow::compute(&model, &definition(code, roof)).unwrap();
    let l = side_loads(&out, 0);
    assert!((l[0] / 1e3 - 1.51).abs() <= 0.0101, "{}", l[0]);
    close(l[0], 0.8 * 20.0 / 30.0 * 2.85e3, 1e-12, "μ2(40°)·sk");
    assert!((l[1] / 1e3 - 2.28).abs() < 0.005, "{}", l[1]);
    assert!((out.patterns[0].profiles[0].pieces[0].coef[0] - 0.53).abs() < 0.005);
    assert!(out.parameters.steps.iter().any(|s| matches!(s, snow::TraceStep::Note(n) if n.contains("ψ0 = 0.70"))));
}

const PSF: f64 = snow::asce7::PSF;
const FT: f64 = snow::asce7::FOOT;

fn asce(pg_psf: f64, ce: f64, ct: f64) -> Asce7Snow {
    Asce7Snow { pg: pg_psf * PSF, ce, ct, ..Default::default() }
}

/// ASCE 7-22 flat roof: pg = 25 psf, Ce = Ct = 1: pf = 0.7·25 = 17.5 psf
/// (Eq. 7.3-1, no Is). Risk category II: pm = min(pg, 30) = 25 psf as its
/// own pattern (7.3.3). With rain-on-snow (pg ≤ 30 psf, θ = 0 < W/50) the
/// balanced load is 17.5 + 8 = 25.5 psf (7.10) and pm no longer governs.
#[test]
fn asce_flat_roof_minimum_and_rain_on_snow() {
    let Roof { mut model, roof } = build(5.0, [Some(0.0), Some(0.0)], Carrier::Shells);
    let p = Asce7Snow { rain_on_snow: false, ..asce(25.0, 1.0, 1.0) };
    let (out, applied) = check_reactions(&mut model, &definition(SnowCode::Asce7_22(p), roof.clone()));
    close(side_loads(&out, 0)[0] / PSF, 17.5, 1e-12, "pf");
    assert_eq!(out.patterns.len(), 2);
    close(side_loads(&out, 1)[0] / PSF, 25.0, 1e-12, "pm");
    let names: Vec<&str> = applied.patterns.iter().map(|&p| model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-MIN"]);
    assert_eq!(model.patterns[applied.patterns[0]].category(), ActionCategory::Snow(SnowSite::Low));

    let out = snow::compute(&model, &definition(SnowCode::Asce7_22(asce(25.0, 1.0, 1.0)), roof.clone())).unwrap();
    close(side_loads(&out, 0)[0] / PSF, 25.5, 1e-12, "pf + 8 psf rain-on-snow");
    assert_eq!(out.patterns.len(), 1, "pm = 25 < 25.5: no minimum pattern");
    // pg above pm,max: pm = 30 psf (risk category II), no rain-on-snow.
    let out = snow::compute(&model, &definition(SnowCode::Asce7_22(asce(50.0, 1.0, 1.0)), roof)).unwrap();
    close(side_loads(&out, 0)[0] / PSF, 35.0, 1e-12, "pf = 0.7·50");
    assert_eq!(out.patterns.len(), 1, "pm = 30 < 35");
}

/// Sloped roofs (Figure 7.4-1): a warm roof (Ct = 1.0, curve (a)) at 40°:
/// Cs = (70 − 40)/40 = 0.75, ps = 0.75·0.7·40 = 21 psf; a cold slippery
/// roof (Ct = 1.2, curve (c)) at 40°: Cs = (70 − 40)/55; above 7 on 12 no
/// unbalanced load (7.6.1); not low slope, so no minimum load.
#[test]
fn asce_sloped_roof_factor() {
    let Roof { mut model, roof } = build(4.0, [Some(40.0), Some(40.0)], Carrier::Shells);
    let (out, _) = check_reactions(&mut model, &definition(SnowCode::Asce7_22(asce(40.0, 1.0, 1.0)), roof.clone()));
    assert_eq!(side_loads(&out, 0).iter().map(|v| (v / PSF * 1e9).round() / 1e9).collect::<Vec<_>>(), vec![21.0, 21.0]);
    assert_eq!(out.patterns.len(), 1, "no unbalanced (> 7 on 12) and no minimum (≥ 15°)");
    let cold = SnowRoof { slippery: true, ..roof };
    let out = snow::compute(&model, &definition(SnowCode::Asce7_22(asce(40.0, 1.0, 1.2)), cold)).unwrap();
    close(side_loads(&out, 0)[0] / PSF, 30.0 / 55.0 * 0.7 * 1.2 * 40.0, 1e-12, "cold slippery");
}

/// Unbalanced gable load against the published example (ICC "Demystifying
/// Loads" 2024 IBC / ASCE 7-22 slides 60–63, Fanella Ex. 4.7): pg = 39 psf,
/// Ce = 1.2, Ct = 1.19 (R = 50, Table 7.3-3), metal (slippery) roof, W =
/// 60 ft each side, rise 8 ft (S = 7.5), W2 = 0.45. Published: pf = ps =
/// 39.0 psf (Cs = 1 on curve (b) below 10°), pm = 30 psf, windward 11.7
/// psf, leeward 39.0 + 19.5 = 58.5 psf over 20.5 ft from the ridge (with hd
/// rounded to 2.8 ft; unrounded hd = 2.833 ft gives 19.7 psf over 20.7 ft).
#[test]
fn asce_unbalanced_gable_published_example() {
    let w = 60.0 * FT;
    let theta = (8.0f64 / 60.0).atan().to_degrees();
    let Roof { mut model, mut roof } = build(w, [Some(theta), Some(theta)], Carrier::Rafters);
    roof.slippery = true;
    let p = Asce7Snow { w2: 0.45, ..asce(39.0, 1.2, 1.19) };
    let (out, applied) = check_reactions(&mut model, &definition(SnowCode::Asce7_22(p.clone()), roof));
    let ps = side_loads(&out, 0)[0] / PSF;
    assert!((ps - 39.0).abs() < 0.05, "ps {ps}");
    let names: Vec<&str> = applied.patterns.iter().map(|&p| model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-UB1", "S-UB2"], "pm = 30 < ps: no minimum pattern");
    let ub = &out.patterns[1].profiles[0].pieces;
    assert_eq!(ub.len(), 3);
    assert!((ub[0].q[0] / PSF - 11.7).abs() < 0.02, "windward {}", ub[0].q[0] / PSF);
    let hd = snow::asce7::drift_height_ft(39.0, 60.0, 0.45, 19.07);
    let sur = hd * 19.07 / 7.5f64.sqrt();
    let ext = 8.0 * hd * 7.5f64.sqrt() / 3.0;
    close(ub[1].q[0] / PSF, ps + sur, 1e-9, "leeward + surcharge");
    close(ub[1].width() / FT, ext, 1e-9, "surcharge extent");
    assert!((ub[1].q[0] / PSF - 58.5).abs() < 0.25 && (ext - 20.5).abs() < 0.25, "published 58.5 psf over 20.5 ft (hd rounded)");
    close(ub[1].u[0], w, 1e-9, "surcharge starts at the ridge");
    close(ub[2].q[0] / PSF, ps, 1e-9, "rest of the leeward side");
    // The mirror case puts the surcharge on the −Y side.
    let ub2 = &out.patterns[2].profiles[0].pieces;
    close(ub2[1].u[1], w, 1e-9, "mirror surcharge ends at the ridge");
    // Shells: the surcharge edge inside the leeward area becomes free loads.
    let Roof { model: mut shells, roof: sr } = build(w, [Some(theta), Some(theta)], Carrier::Shells);
    let (_, applied) = check_reactions(&mut shells, &definition(SnowCode::Asce7_22(p), sr));
    assert_eq!(applied.free_loads, 4, "surcharge and rest of the leeward side, two arrangements");
}

/// W ≤ 20 ft with simply supported prismatic rafters: pg on the leeward
/// side, the windward side unloaded (7.6.1).
#[test]
fn asce_narrow_gable_unbalanced() {
    let Roof { mut model, mut roof } = build(5.0, [Some(20.0), Some(20.0)], Carrier::Shells);
    roof.simple_rafters = true;
    let (out, _) = check_reactions(&mut model, &definition(SnowCode::Asce7_22(asce(30.0, 1.0, 1.0)), roof));
    assert_eq!(out.patterns.len(), 3);
    assert_eq!(side_loads(&out, 1), vec![30.0 * PSF]);
    assert_eq!(out.patterns[1].profiles[0].pieces[0].u[0], 5.0, "only the leeward side is loaded");
    assert_eq!(side_loads(&out, 2), vec![30.0 * PSF]);
}

/// Leeward and windward drifts on a lower roof (7.7.1), the lower roof of
/// the same published example: 51.5 ft wide, 14 ft step, upper roof 120 ft.
/// Published: leeward drift 107.8 psf at the wall (ps + pd) over w = 14.4
/// ft. hb = 38.98/19.07 = 2.04 ft, hc = 11.96 ft > hd = 3.61 ft (lu = 120
/// ft), w = 4hd; windward: 0.75·hd(lu = 51.5 ft) with w = 8·0.75·hd.
#[test]
fn asce_drifts_at_a_step() {
    let Roof { mut model, mut roof } = build(51.5 * FT / 2.0, [Some(0.0), Some(0.0)], Carrier::Rafters);
    roof.ridge = RidgeAxis::X;
    roof.step = Some(RoofStep { at_end: false, h: 14.0 * FT, b1: 120.0 * FT, mu_s: 0.0, ..Default::default() });
    let p = Asce7Snow { w2: 0.45, minimum: false, ..asce(39.0, 1.2, 1.19) };
    let (out, applied) = check_reactions(&mut model, &definition(SnowCode::Asce7_22(p), roof));
    let names: Vec<&str> = applied.patterns.iter().map(|&p| model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-DL", "S-DW"]);
    let lee = &out.patterns[1].profiles[0].pieces[0];
    let hd = snow::asce7::drift_height_ft(39.0, 120.0, 0.45, 19.07);
    assert!((hd - 3.61).abs() < 0.005, "hd {hd}");
    assert!((lee.q[0] / PSF - 107.8).abs() < 0.15, "leeward peak {}", lee.q[0] / PSF);
    assert!((lee.width() / FT - 14.4).abs() < 0.05, "w {}", lee.width() / FT);
    let ww = &out.patterns[2].profiles[0].pieces[0];
    let hw = 0.75 * snow::asce7::drift_height_ft(39.0, 51.5, 0.45, 19.07);
    close(ww.width() / FT, 8.0 * hw, 1e-9, "windward w = 8·0.75·hd");
    close((ww.q[0] - ww.q[1]) / PSF, hw * 19.07, 1e-9, "windward pd");
}

/// ASCE 7-22 7.6.1 unbalanced load on a 10 m gable at 15° with one shell
/// area per slope (refused before free loads): the leeward area carries the
/// surcharge next to the ridge and ps beyond it as two free rectangles, the
/// windward area 0.3·ps as an area load. Σ FZ and the moment about X equal
/// the profile's (the load sits where the profile puts it).
#[test]
fn asce_unbalanced_on_one_area_per_slope() {
    let w = 5.0;
    let Roof { mut model, roof } = build(w, [Some(15.0), Some(15.0)], Carrier::Shells);
    for a in roof.areas.clone() {
        model.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.7 }));
    }
    let p = Asce7Snow { minimum: false, rain_on_snow: false, ..asce(30.0, 1.0, 1.0) };
    let def = definition(SnowCode::Asce7_22(p), roof.clone());
    let (out, applied) = check_reactions(&mut model, &def);
    let names: Vec<&str> = applied.patterns.iter().map(|&p| model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["S", "S-UB1", "S-UB2"]);
    let ub = &out.patterns[1].profiles[0].pieces;
    assert_eq!(ub.len(), 3, "windward, surcharge, rest of leeward: {ub:#?}");
    assert!(ub[1].width() < w, "the surcharge ends inside the leeward area");
    let free: Vec<&FreeLoad> = model.free_loads.iter().filter(|l| l.pattern == applied.patterns[1]).collect();
    assert_eq!(free.len(), 2);
    assert!(free.iter().all(|l| l.areas == vec![roof.areas[1]]));
    assert!(free.iter().any(|l| (l.values[0] - ub[1].q[0]).abs() < 1e-9 && l.shape == FreeShape::Rectangle { from: [0.0, w], to: [LENGTH, w + ub[1].width()] }));
    assert_eq!(model.area_loads.iter().filter(|l| l.pattern == applied.patterns[1]).count(), 1, "windward area load");
    // Moment about X of the reactions = ∫ q·y over the plan.
    let results = keystone_solver::analyze(&model).unwrap();
    for (k, &case) in applied.cases.iter().enumerate() {
        let CaseResult::Static(s) = &results.cases[&case] else { panic!() };
        let my: f64 = out.patterns[k].profiles[0]
            .pieces
            .iter()
            .map(|p| p.width() * (p.q[0] * (2.0 * p.u[0] + p.u[1]) + p.q[1] * (p.u[0] + 2.0 * p.u[1])) / 6.0)
            .sum::<f64>()
            * LENGTH;
        close(s.base_reaction[3], my, 1e-6, &format!("Σ y·FZ of {}", model.cases[case].name));
    }
}
