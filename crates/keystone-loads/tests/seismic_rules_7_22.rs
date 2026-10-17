//! Seismic rules added in the second Phase 8 seismic pass, each against
//! the code text and hand values:
//! * ASCE 7-22 12.8.1.1 Method 1, Cs = Sa/(R/Ie) (12.8-2), with the
//!   multi-period spectrum of 11.4.5.1 (interpolation, the largest Sa below
//!   its period, the 10/T and 10·TL/T² extension) and the lower bounds of
//!   both methods; Rudra and Ghosh (ICC Building Safety Journal, 2026):
//!   "at a period of 0.2 s the Cs value obtained from Method 2 is 90 % of
//!   the value obtained from Method 1" where the spectrum peaks at or
//!   before 0.2 s (SDS = 0.9 × the largest Sa over 0.2–5 s);
//! * 12.8.1.3 with Method 1 (the cap reaches 12.8-6 only) and with Ev
//!   (the combination generator's SDS);
//! * Table 12.3-1 Type 1, the 75 % strength criterion;
//! * EN 1998-1 4.3.3.2.2(5), T1 = 2·√d (4.9) with d from a static analysis
//!   of the storey weights applied horizontally (one-storey hand values).

use keystone_core::seismic::*;
use keystone_core::*;
use keystone_loads::seismic::asce7::elf::{self, multi_period_sa, response_coefficient, response_coefficient_method1};
use keystone_loads::seismic::{self, Direction, TraceStep};
use keystone_solver::CaseResult;

/// Columns at the corners of an `lx` × `ly` plan fixed at z = 0, with
/// joints at `levels` (height m, mass kg) sharing the mass equally.
fn stick(levels: &[(f64, f64)], lx: f64, ly: f64, d: f64, t: f64) -> (Model, SectionId) {
    let mut m = Model::new("stick");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: d, thickness: t }));
    let corners = [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]];
    for c in &corners {
        let mut below = m.add_joint([c[0], c[1], 0.0]);
        m.joints[below].restraint = restraint::FIXED;
        for &(h, mass) in levels {
            let j = m.add_joint([c[0], c[1], h]);
            let share = mass / 4.0;
            m.joints[j].mass = [share, share, share, 0.0, 0.0, 0.0];
            m.add_frame(below, j, col);
            below = j;
        }
    }
    m.options.mass_source = MassSource { element_self_mass: false, joint_mass: true, patterns: Vec::new(), ..Default::default() };
    (m, col)
}

fn uniform(n: usize, h: f64, mass: f64) -> Vec<(f64, f64)> {
    (1..=n).map(|k| (k as f64 * h, mass)).collect()
}

fn asce(p: Asce7Elf) -> SeismicLoads {
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = TorsionMode::None;
    def
}

/// A multi-period design spectrum peaking at 0.1 s (a CEUS-like shape):
/// the 22 periods of 11.4.5.1.
fn spectrum() -> MultiPeriodSpectrum {
    let t = [0.0, 0.01, 0.02, 0.03, 0.05, 0.075, 0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.5, 10.0];
    let sa = [0.40, 0.41, 0.45, 0.55, 0.80, 0.95, 1.00, 0.90, 0.80, 0.72, 0.65, 0.55, 0.47, 0.34, 0.26, 0.17, 0.12, 0.07, 0.05, 0.04, 0.022, 0.014];
    MultiPeriodSpectrum { points: t.iter().zip(sa).map(|(&t, s)| [t, s]).collect(), mcer: false }
}

#[test]
fn multi_period_spectrum_values_of_11_4_5_1() {
    let s = spectrum();
    // Item 2: linear interpolation between the listed periods.
    let v = multi_period_sa(&s, 0.35, 8.0).unwrap();
    assert!((v.at_t - 0.60).abs() < 1e-12, "{v:?}");
    assert_eq!((v.peak, v.t_peak), (1.0, 0.1));
    assert_eq!(v.used, v.at_t);
    // 12.8.1.1: T below the period of the largest Sa → the largest Sa.
    let v = multi_period_sa(&s, 0.05, 8.0).unwrap();
    assert_eq!((v.at_t, v.used), (0.80, 1.0));
    // Item 3: beyond 10 s, Sa(10)·10/T up to TL and Sa(10)·10·TL/T² beyond.
    assert!((multi_period_sa(&s, 12.0, 16.0).unwrap().at_t - 0.014 * 10.0 / 12.0).abs() < 1e-12);
    assert!((multi_period_sa(&s, 12.0, 8.0).unwrap().at_t - 0.014 * 10.0 * 8.0 / 144.0).abs() < 1e-12);
    // Item 1: MCER values × 2/3.
    let mcer = MultiPeriodSpectrum { mcer: true, ..s.clone() };
    assert!((multi_period_sa(&mcer, 0.35, 8.0).unwrap().at_t - 0.40).abs() < 1e-12);
    // A spectrum that stops before 10 s is not extended.
    let short = MultiPeriodSpectrum { points: s.points[..15].to_vec(), mcer: false };
    assert!(multi_period_sa(&short, 1.2, 8.0).unwrap_err().contains("10 s"));
    let bad = MultiPeriodSpectrum { points: vec![[0.2, 1.0], [0.1, 0.5]], mcer: false };
    assert!(multi_period_sa(&bad, 0.3, 8.0).unwrap_err().contains("increase"));
}

#[test]
fn method_1_coefficient_and_the_published_ratio() {
    let s = spectrum();
    // SDS of 7-22 (11.4.4): 90 % of the largest Sa over 0.2–5 s = 0.9·0.80 = 0.72 here.
    let (sds, sd1, s1, r, ie) = (0.72, 0.5, 0.3, 6.0, 1.0);
    // At T = 0.2 s Method 2 is 90 % of Method 1 (Rudra and Ghosh 2026).
    let m1 = response_coefficient_method1(multi_period_sa(&s, 0.2, 8.0).unwrap().used, sds, s1, r, ie);
    let m2 = response_coefficient(sds, sd1, s1, 8.0, r, ie, 0.2);
    assert_eq!(m1.governing, "12.8-2");
    assert!((m1.cs - 0.80 / 6.0).abs() < 1e-12);
    assert!((m2.cs / m1.cs - 0.9).abs() < 1e-12, "{} / {}", m2.cs, m1.cs);
    // No upper limit with Method 1 (12.8-4 applies to 12.8-3 only): at
    // T = 1.5 s Method 2 is limited to SD1/(T·R/Ie), Method 1 is Sa/(R/Ie).
    let m1 = response_coefficient_method1(multi_period_sa(&s, 1.5, 8.0).unwrap().used, sds, s1, r, ie);
    assert!((m1.short_period - 0.17 / 6.0).abs() < 1e-12);
    // ... here below the 12.8-6 floor 0.044·0.72, which governs.
    assert_eq!(m1.governing, "12.8-6");
    // The lower bounds apply to both methods: 0.044·SDS·Ie and, for S1 ≥ 0.6, 0.5·S1/(R/Ie).
    let low = response_coefficient_method1(0.05, 1.0, 0.3, 8.0, 1.0);
    assert_eq!(low.governing, "12.8-6");
    assert!((low.cs - 0.044).abs() < 1e-12);
    let low = response_coefficient_method1(0.05, 1.0, 0.8, 8.0, 1.0);
    assert_eq!(low.governing, "12.8-7");
    assert!((low.cs - 0.05).abs() < 1e-12);
}

#[test]
fn method_1_in_the_generator_with_the_cap() {
    // Three storeys of 3.5 m, "all other" systems: Ta = 0.02·(34.45 ft)^0.75 = 0.284 s.
    let (m, _) = stick(&uniform(3, 3.5, 100e3), 10.0, 8.0, 1.0, 0.05);
    let base = Asce7Elf { sds: 1.4, sd1: 0.8, s1: 0.5, r: 8.0, ie: Some(1.0), cs_method: CsMethod::MultiPeriod(MultiPeriodSpectrum { points: spectrum().points.iter().map(|p| [p[0], 1.5 * p[1]]).collect(), mcer: false }), ..Default::default() };
    let out = seismic::compute(&m, &asce(base.clone()), None).unwrap();
    let x = &out.directions[0];
    let ta = 0.02 * (10.5f64 / 0.3048).powf(0.75);
    assert!((x.period - ta).abs() < 1e-9);
    // Sa(0.284) between 0.25 s (1.08) and 0.3 s (0.975).
    let sa = 1.5 * (0.72 + (0.65 - 0.72) * (ta - 0.25) / 0.05);
    assert!((x.coefficient - sa / 8.0).abs() < 1e-12, "{} vs {}", x.coefficient, sa / 8.0);
    assert!((x.base_shear - x.coefficient * 300e3 * GRAVITY).abs() < 1e-6 * x.base_shear);
    assert!(x.trace.steps.iter().any(|s| matches!(s, TraceStep::Note(n) if n.contains("Method 2") && n.contains("would give"))));
    // 12.8.1.3: SDS for Cs capped at max(1.0, 0.7·1.4) = 1.0, but 12.8-2 has no SDS: Cs unchanged.
    let capped = seismic::compute(&m, &asce(Asce7Elf { sds_cap: true, ..base.clone() }), None).unwrap();
    assert_eq!(capped.directions[0].coefficient, x.coefficient);
    assert!(capped.parameters.steps.iter().any(|s| matches!(s, TraceStep::Note(n) if n.contains("Eq. 12.8-2 contains no SDS"))));
    // ... it reaches the lower bound 12.8-6: 0.044·1.0 instead of 0.044·1.4.
    assert!((capped.directions[0].trace.find("Cs,min").unwrap() - 0.044).abs() < 1e-12);
    // Method 2 for the same structure keeps its result (default).
    let two = seismic::compute(&m, &asce(Asce7Elf { cs_method: CsMethod::TwoPeriod, ..base }), None).unwrap();
    assert!((two.directions[0].coefficient - 1.4 / 8.0).abs() < 1e-12);
}

#[test]
fn vertical_seismic_effect_with_the_capped_sds() {
    let (mut m, _) = stick(&uniform(3, 3.5, 100e3), 10.0, 8.0, 1.0, 0.05);
    let p = Asce7Elf { sds: 1.5, sd1: 0.9, s1: 0.5, r: 8.0, ie: Some(1.0), ..Default::default() };
    seismic::generate(&mut m, &asce(p.clone()), None).unwrap();
    assert_eq!(seismic::combination_hint(&m).unwrap().0, 1.5);
    assert!(seismic::vertical_sds_note(&m).is_none());
    // 12.8.1.3: "the values of Cs and Ev are permitted to be calculated using
    // a value of SDS equal to 1.0, but not less than 70 % of SDS": 1.05.
    seismic::generate(&mut m, &asce(Asce7Elf { sds_cap: true, ..p }), None).unwrap();
    let (sds, _, _) = seismic::combination_hint(&m).unwrap();
    assert!((sds - 1.05).abs() < 1e-12);
    assert!(seismic::vertical_sds_note(&m).unwrap().contains("12.8.1.3"));
    // The combination generator's dead load factors 1.2 + 0.2·SDS and 0.9 − 0.2·SDS.
    use keystone_core::combination_settings::{Asce7Options, CombinationSettings};
    use keystone_loads::combinations as cg;
    let mut settings = CombinationSettings::asce7_lrfd();
    settings.asce7 = Asce7Options { lrfd: true, asd: false, sds, ..Default::default() };
    let dead = m.add_pattern("DEAD", PatternType::Dead, 1.0);
    let dc = m.cases.insert(LoadCase::new("DEAD".to_string(), LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: dead, factor: 1.0 }], use_pdelta: false }));
    let entries = cg::case_actions(&m, &settings);
    let g = cg::generate_for(&m, &settings, &entries);
    let factors: Vec<f64> = g.combos.iter().flat_map(|c| c.combo.items.iter().filter(|i| i.source == ResultSource::Case(dc)).map(|i| i.factor)).collect();
    assert!(factors.iter().any(|f| (f - (1.2 + 0.2 * 1.05)).abs() < 1e-12), "{factors:?}");
    assert!(factors.iter().any(|f| (f - (0.9 - 0.2 * 1.05)).abs() < 1e-12), "{factors:?}");
}

#[test]
fn type_1_strength_criterion() {
    // Plan 10 × 8 m, centre of mass at (5, 4). Along X: elements on the lines y = 0 and y = 8.
    let (m, _) = stick(&uniform(2, 3.5, 100e3), 10.0, 8.0, 1.0, 0.05);
    let el = |direction, position, strength: f64, storey: Option<&str>| LateralStrength { direction, position, strength, storey: storey.map(String::from) };
    let p = Asce7Elf {
        sds: 0.8,
        sd1: 0.4,
        s1: 0.3,
        r: 6.0,
        strength: vec![el(0, 0.0, 3.0e6, None), el(0, 8.0, 1.0e6, None), el(1, 0.0, 1.0e6, Some("L2")), el(1, 10.0, 1.0e6, Some("L2")), el(1, 5.0, 2.0e6, Some("L2"))],
        ..Default::default()
    };
    let st = seismic::common::storeys::storeys(&m, &LevelSource::Auto, None, &keystone_solver::joint_masses(&m).unwrap()).unwrap();
    let shares = elf::strength_shares(&p, &st).unwrap();
    // X: 3 of 4 MN on one side = 75 %: not more than 75 %, not irregular.
    let x1 = shares.iter().find(|s| s.direction == Direction::X).unwrap();
    assert!((x1.share - 0.75).abs() < 1e-12 && !x1.irregular);
    // Y at storey 2: the element at the centre of mass counts for both sides ("at or on"): (1 + 2)/4 = 75 %.
    let y2 = shares.iter().find(|s| s.direction == Direction::Y).unwrap();
    assert_eq!(y2.storey, "L2");
    assert!((y2.share - 0.75).abs() < 1e-12 && !y2.irregular);
    // 3.1 of 4.1 MN on one side: 75.6 % > 75 %: Type 1.
    let q = Asce7Elf { strength: vec![el(0, 0.0, 3.1e6, None), el(0, 8.0, 1.0e6, None)], ..p.clone() };
    let s = elf::strength_shares(&q, &st).unwrap();
    assert!(s.iter().all(|s| s.irregular) && s.len() == 2);
    let out = seismic::compute(&m, &asce(q.clone()), None).unwrap();
    assert!(out.parameters.steps.iter().any(|s| matches!(s, TraceStep::Note(n) if n.contains("Type 1 torsional irregularity by the strength criterion"))));
    // ... which rules out the capped SDS of 12.8.1.3.
    let e = seismic::compute(&m, &asce(Asce7Elf { sds_cap: true, sds: 1.5, ..q }), None).unwrap_err();
    assert!(e.contains("75 %"), "{e}");
    // Without strengths the trace says the criterion was not checked.
    let none = seismic::compute(&m, &asce(Asce7Elf { strength: Vec::new(), ..p.clone() }), None).unwrap();
    assert!(none.parameters.steps.iter().any(|s| matches!(s, TraceStep::Note(n) if n.contains("not checked"))));
    // Unknown storey names are refused.
    let bad = Asce7Elf { strength: vec![el(0, 0.0, 1.0, Some("roof"))], ..p };
    assert!(seismic::compute(&m, &asce(bad), None).unwrap_err().contains("no storey 'roof'"));
}

/// One storey on four cantilever pipe columns (no beams): d = m·g/k with
/// k = 4/(L³/(3EI) + L/(G·As)), T1 = 2·√d (4.9), against the modal period
/// 2π·√(m/k) = 2π·√(d/g) (4.9 is that with 2π/√g rounded to 2).
#[test]
fn en_period_from_the_top_displacement() {
    let (l, mass) = (4.0, 40.0e3);
    let (mut m, col) = stick(&[(l, mass)], 6.0, 5.0, 0.3, 0.01);
    let props = m.sections[col].properties();
    let e = 200.0e9;
    let g_mod = e / (2.0 * 1.3);
    let flex = l.powi(3) / (3.0 * e * props.i33) + if props.as2 > 0.0 { l / (g_mod * props.as2) } else { 0.0 };
    let k = 4.0 / flex;
    let d_hand = mass * GRAVITY / k;
    let p = En1998Lf { system: En1998PeriodSystem::TopDisplacement { d: None }, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::En1998_1(p));
    def.torsion = TorsionMode::None;
    let out = seismic::compute(&m, &def, None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    let d = x.trace.find("d").unwrap();
    assert!((d - d_hand).abs() < 1e-6 * d_hand, "d = {d}, hand {d_hand}");
    assert!((x.period - 2.0 * d_hand.sqrt()).abs() < 1e-6);
    let t_exact = 2.0 * std::f64::consts::PI * (mass / k).sqrt();
    assert!((t_exact / x.period - 1.003).abs() < 1e-3, "T exact {t_exact}, 4.9 {}", x.period);
    assert!(out.parameters.steps.iter().any(|s| matches!(s, TraceStep::Note(n) if n.contains("2·√d") && n.contains("linear static analysis"))));
    // The model's own cases are not touched by the run.
    assert!(m.cases.is_empty() && m.patterns.is_empty());
    // A given d.
    let mut given = def.clone();
    given.code = SeismicCode::En1998_1(En1998Lf { system: En1998PeriodSystem::TopDisplacement { d: Some([0.04, 0.09]) }, ..Default::default() });
    let out = seismic::compute(&m, &given, None).unwrap();
    assert!((out.direction(Direction::X).unwrap().period - 0.4).abs() < 1e-12);
    assert!((out.direction(Direction::Y).unwrap().period - 0.6).abs() < 1e-12);
    given.code = SeismicCode::En1998_1(En1998Lf { system: En1998PeriodSystem::TopDisplacement { d: Some([0.0, 0.09]) }, ..Default::default() });
    assert!(seismic::compute(&m, &given, None).unwrap_err().contains("positive"));
    // The analysed d equals that of a model case with the same loads.
    let (pat, case) = m.add_pattern_with_case("H", PatternType::Other, 0.0);
    let massive: Vec<(JointId, f64)> = m.joints.iter().filter(|(_, j)| j.mass[0] > 0.0).map(|(id, j)| (id, j.mass[0])).collect();
    for (j, mj) in massive {
        m.add_joint_load(pat, j, [mj * GRAVITY, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let r = keystone_solver::analyze(&m).unwrap();
    let CaseResult::Static(s) = &r.cases[&case] else { panic!() };
    let ux: f64 = s.displacements.iter().filter(|(id, _)| m.joints[**id].position[2] > 0.0).map(|(_, u)| u[0]).sum::<f64>() / 4.0;
    assert!((ux - d).abs() < 1e-9 * d);
}
