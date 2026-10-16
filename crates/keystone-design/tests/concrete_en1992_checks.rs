//! EN 1992-1-1 concrete design against hand calculations.
//!
//! Unless stated otherwise: C30/37 (fck = 30 MPa), B500 bars (fyk = fywk =
//! 500 MPa), recommended NDPs (γc = 1.5, γs = 1.15, αcc = 1.0), so
//! fcd = 20 MPa, fyd = fywd = 434.783 MPa, εyd = 2.174‰. Units in the
//! comments: N, mm, MPa, kN·m.

use keystone_core::{AnalysisOptions, FrameLoadKind, FrameSection, LoadDirection, Model, PatternType, ResultSource, SectionShape, restraint, templates};
use keystone_design::CheckStatus;
use keystone_design::concrete::{ColumnSection, SectionLaw};
use keystone_design::concrete::aci318::{BeamBars, BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings, ConcreteMaterial, ConcreteMemberKind, Confinement};
use keystone_design::concrete::en1992::*;
use keystone_design::common::trace::{CheckTrace, TraceStep};
use std::f64::consts::PI;

fn close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs().max(1e-12), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

fn c30() -> (Ec2Material, Ec2Ndp) {
    let ndp = Ec2Ndp::default();
    (Ec2Material::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, &ndp), ndp)
}

/// Every placeholder of every formula is an input and every input is used.
fn assert_resolved(t: &CheckTrace) {
    for step in t.steps() {
        if let TraceStep::Value { expression, inputs, .. } = step {
            let filled = keystone_design::common::trace::substitute(expression, inputs, |_| "#".into());
            assert!(!filled.contains('{') && !filled.contains('}'), "{expression}");
            for i in inputs {
                assert!(expression.contains(&format!("{{{}}}", i.symbol)), "{} in {expression}", i.symbol);
            }
        }
    }
}

fn trace_value(t: &CheckTrace, symbol: &str) -> f64 {
    t.steps()
        .filter_map(|s| match s {
            TraceStep::Value { symbol: sy, value, .. } if sy == symbol => Some(*value),
            _ => None,
        })
        .last()
        .unwrap_or_else(|| panic!("no {symbol} in the trace"))
}

// ---- bending ---------------------------------------------------------------------------------

#[test]
fn bending_singly_reinforced_c30() {
    // b = 300, h = 500, d = 450, MEd = 150 kN·m.
    // μ = 150e6/(300·450²·1.0·20) = 0.123457 ≤ μlim = 0.8·0.45·(1 − 0.8·0.45/2) = 0.2952
    // x = 450·(1 − √(1 − 2·0.123457))/0.8 = 74.359, z = 450 − 0.4·74.359 = 420.256
    // As = 150e6/(434.783·420.256) = 820.93 mm²
    // As,min = max(0.26·2.8965/500, 0.0013)·300·450 = 203.33 mm² (fctm = 0.30·30^(2/3) = 2.8965)
    let (m, ndp) = c30();
    let d = design_flexure(0.3, 0.5, 0.45, 0.05, 150.0e3, &m, &ndp);
    assert!(!d.doubly && d.failure.is_none());
    close(d.mu, 0.123_456_8, 1e-6, "μ");
    close(d.mu_lim, 0.2952, 1e-9, "μlim");
    close(d.x, 0.074_359_4, 1e-5, "x");
    close(d.z, 0.420_256_2, 1e-6, "z");
    close(d.as_required, 820.928e-6, 1e-5, "As");
    close(d.as_min, 203.332e-6, 1e-5, "As,min");
    // As,max = 0.04·300·500 = 6000 mm².
    close(d.as_max, 6000.0e-6, 1e-12, "As,max");
}

#[test]
fn bending_minimum_steel_governs() {
    // MEd = 20 kN·m: μ = 0.016461, z = 446.265, As = 20e6/(434.783·446.265) = 103.08 mm² < As,min = 203.33.
    let (m, ndp) = c30();
    let d = design_flexure(0.3, 0.5, 0.45, 0.05, 20.0e3, &m, &ndp);
    close(d.as_strength, 103.078e-6, 1e-4, "As for strength");
    assert!(d.min_governs);
    close(d.as_required, 203.332e-6, 1e-5, "As,req = As,min");
}

#[test]
fn bending_doubly_reinforced_c30() {
    // MEd = 450 kN·m: μ = 450e6/(300·450²·20) = 0.370370 > μlim = 0.2952.
    // x = 0.45·450 = 202.5, Mlim = 0.2952·300·450²·20 = 358.668 kN·m
    // ε's = 3.5‰·(202.5 − 50)/202.5 = 2.6358‰ > εyd → σ's = 434.783, less η·fcd (d' = 50 < λx = 162): 414.783
    // A's = (450 − 358.668)e6/(414.783·(450 − 50)) = 550.48 mm²
    // As = (20·300·0.8·202.5 + 550.48·414.783)/434.783 = 2760.76 mm²
    let (m, ndp) = c30();
    let d = design_flexure(0.3, 0.5, 0.45, 0.05, 450.0e3, &m, &ndp);
    assert!(d.doubly && d.failure.is_none(), "{d:?}");
    close(d.x, 0.2025, 1e-12, "x at the limit");
    close(d.fs_compression, 434.7826e6, 1e-6, "σ's");
    close(d.as_compression, 550.481e-6, 1e-5, "A's");
    close(d.as_required, 2760.76e-6, 1e-5, "As");
    // The designed section carries exactly MEd.
    let c = check_flexure(0.3, 0.5, 0.45, d.as_required, 0.05, d.as_compression, 450.0e3, &m, &ndp);
    close(c.ratio, 1.0, 1e-4, "MEd/MRd of the designed steel");
}

#[test]
fn bending_high_strength_concrete_with_alpha_cc_085() {
    // C60/75 with αcc = 0.85 (a common National Annex value): fcd = 0.85·60/1.5 = 34 MPa,
    // λ = 0.8 − 10/400 = 0.775, η = 1 − 10/200 = 0.95, εcu3 = 2.6 + 35·0.3⁴ = 2.8835‰, xu/d ≤ 0.35.
    // MEd = 250 kN·m: μ = 250e6/(300·450²·0.95·34) = 0.127406 ≤ μlim = 0.775·0.35·(1 − 0.775·0.35/2) = 0.234462
    // x = 450·(1 − √(1 − 2·0.127406))/0.775 = 79.408 (x/d = 0.1765), z = 450 − 0.775·79.408/2 = 419.230
    // As = 250e6/(434.783·419.230) = 1371.56 mm²
    let ndp = Ec2Ndp { alpha_cc: 0.85, ..Default::default() };
    let m = Ec2Material::new(60.0e6, 39.0e9, 500.0e6, 500.0e6, &ndp);
    close(m.fcd, 34.0e6, 1e-12, "fcd");
    close(m.lambda, 0.775, 1e-12, "λ");
    close(m.eta, 0.95, 1e-12, "η");
    close(m.eps_cu3, 2.8835e-3, 1e-9, "εcu3");
    let d = design_flexure(0.3, 0.5, 0.45, 0.05, 250.0e3, &m, &ndp);
    close(d.mu_lim, 0.234_461_7, 1e-6, "μlim with xu/d = 0.35");
    close(d.x, 0.079_407_7, 1e-5, "x");
    close(d.as_required, 1371.56e-6, 1e-5, "As");
}

// ---- shear -----------------------------------------------------------------------------------

#[test]
fn shear_minimum_links_govern() {
    // bw = 300, d = 450, Asl = 603 mm² (3Ø16), NEd = 0, VEd = 100 kN.
    // k = 1 + √(200/450) = 1.6667, ρl = 603/(300·450) = 0.004467
    // VRd,c = 0.12·1.6667·(100·0.004467·30)^(1/3)·300·450 = 64.13 kN ≥ vmin·bw·d = 0.4125·135000 = 55.68 kN
    // VEd > VRd,c → links: z = 405, ν1 = 0.6·(1 − 30/250) = 0.528,
    // VRd,max(cot θ = 2.5) = 300·405·0.528·20/(2.5 + 0.4) = 442.43 kN ≥ VEd → cot θ = 2.5
    // Asw/s = 100e3/(405·434.783·2.5) = 0.2272 mm²/mm < ρw,min·bw = 0.08·√30/500·300 = 0.2629 → minimum governs.
    let (m, ndp) = c30();
    let s = design_shear(100.0e3, 0.0, 0.15, 0.3, 0.45, 603.0e-6, true, None, &m, &ndp);
    close(s.k, 1.666_667, 1e-6, "k");
    close(s.v_rd_c, 64.1306e3, 1e-5, "VRd,c");
    assert!(s.needs_links);
    close(s.cot_theta, 2.5, 1e-12, "cot θ");
    close(s.v_rd_max, 442.4276e3, 1e-6, "VRd,max");
    close(s.asw_s_strength, 0.227_160e-3, 1e-5, "Asw/s");
    close(s.asw_s_min, 0.262_907e-3, 1e-5, "Asw,min/s");
    close(s.asw_s_required, 0.262_907e-3, 1e-5, "Asw/s to provide");
    close(s.s_max, 0.3375, 1e-12, "sl,max = 0.75·d");
}

#[test]
fn shear_with_a_steeper_strut() {
    // VEd = 600 kN > VRd,max(2.5) = 442.43 kN: q = 300·405·0.528·20/600e3 = 2.1384,
    // cot θ = (2.1384 + √(2.1384² − 4))/2 = 1.44760; Asw/s = 600e3/(405·434.783·1.44760) = 2.35383 mm²/mm.
    let (m, ndp) = c30();
    let s = design_shear(600.0e3, 0.0, 0.15, 0.3, 0.45, 603.0e-6, true, None, &m, &ndp);
    close(s.cot_theta, 1.447_603, 1e-6, "cot θ");
    close(s.v_rd_max, 600.0e3, 1e-9, "VRd,max = VEd");
    close(s.asw_s_required, 2.353_828e-3, 1e-6, "Asw/s");
    assert!(s.failure.is_none());
    // Beyond VRd,max at cot θ = 1 (= 641.5 kN) the section is too small.
    let s = design_shear(700.0e3, 0.0, 0.15, 0.3, 0.45, 603.0e-6, true, None, &m, &ndp);
    assert!(s.failure.is_some());
}

// ---- columns: interaction points ---------------------------------------------------------------

/// 400 × 400 column, 3Ø20 in each of the two faces normal to local 2 (y = ±150), cover to centre 50.
fn column_400() -> ColumnSection {
    let (m, _) = c30();
    let aci = ConcreteMaterial::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, 1.0);
    ColumnSection::rectangular(0.4, 0.4, 0.05, 3, 2, PI * 0.01 * 0.01, aci, Confinement::Tied).with_law(SectionLaw::Ec2(m))
}

#[test]
fn column_point_with_the_neutral_axis_in_the_section() {
    // x = 200 (pivot B, εcu2 = 3.5‰ at the top). Parabola-rectangle, fck ≤ 50:
    // C = (17/21)·fcd·b·x = 0.809524·20·400·200 = 1295.238 kN at 99/238·x = 83.193 from the top
    // (arm to the centroid 116.807 → 151.293 kN·m).
    // Top layer (As = 942.48, at 50): ε = 3.5‰·150/200 = 2.625‰ → fyd, less fcd (ε > εc2): 414.783 MPa
    // Bottom layer (at 350): ε = −2.625‰ → −434.783 MPa
    // NRd = 1295.238 + 942.48·414.783 − 942.48·434.783 = 1276.389 kN
    // MRd = 151.293 + 942.48·(414.783 + 434.783)·0.150 = 271.397 kN·m
    let s = column_400();
    let p = s.point(0.0, 0.2);
    close(p.pn, 1276.3885e3, 1e-6, "NRd");
    close(p.mn3, 271.39697e3, 1e-6, "MRd3");
    assert!(p.mn2.abs() < 1e-6);
    close(p.eps_t, 2.625e-3, 1e-9, "εs bottom");
}

#[test]
fn column_point_with_the_whole_section_compressed() {
    // x = 500 > h (pivot C): εc2 at (1 − 2/3.5)·400 = 171.429 from the top, k = 2‰/(500 − 171.429) = 6.0870e-6 /mm,
    // top strain 3.0435‰, bottom 0.6087‰.
    // Concrete: fcd·b·[171.429 + 328.571·∫(2s − s²)ds over s = 0.30435..1] = 20·400·(171.429 + 328.571·0.583436) = 2905.032 kN,
    // its moment about the centroid (numerical integration of the same profile) 42.138 kN·m.
    // Top layer ε = 2.7391‰ → 434.783 − 20 = 414.783; bottom ε = 0.9130‰ → 182.609 − fcd·(1 − (1 − 0.45652)²) = 182.609 − 12.348 = 170.261
    // NRd = 2905.032 + 942.48·(414.783 + 170.261) = 3454.778 kN
    // MRd = 42.138 + 942.48·(414.783 − 170.261)·0.150 = 76.953 kN·m
    let s = column_400();
    let p = s.point(0.0, 0.5);
    close(p.pn, 3454.778e3, 1e-6, "NRd");
    close(p.mn3, 76.953_40e3, 1e-5, "MRd3");
    // Pure compression: NRd,0 = 20·(160000 − 1884.96) + 400·1884.96 = 3916.283 kN (bars at Es·εc2 = 400 MPa).
    close(s.po(), 3916.2831e3, 1e-7, "NRd,0");
    close(s.point(1.0, f64::INFINITY).pn, s.po(), 1e-9, "uniform εc2 state");
    close(s.phi_pnt(), 6.0 * PI * 1e-4 * 434.7826e6, 1e-6, "NRd,t");
}

// ---- columns: slenderness ----------------------------------------------------------------------

#[test]
fn slender_column_by_nominal_curvature() {
    // 300 × 300, 4Ø20 at the corners (As = 1256.6, is = 100), l0 = L = 6 m, NEd = 1000 kN,
    // M3 = 20 kN·m at both ends (single curvature, rm = 1), φef = 2.
    // i = 86.603, λ = 69.28; n = 1e6/(90000·20) = 0.5556, ω = 1256.6·434.783/(90000·20) = 0.30354
    // A = 1/1.4 = 0.71429, B = √(1 + 2ω) = 1.26770, C = 0.7 → λlim = 20·A·B·C/√n = 17.008 < λ: slender
    // αh = 2/√6 = 0.81650, θi = 0.0040825, ei = θi·6000/2 = 12.247 → M02 = M01 = 20 + 12.247 = 32.247, M0e = 32.247
    // nu = 1.30354, Kr = (1.30354 − 0.5556)/(1.30354 − 0.4) = 0.82784; β = 0.35 + 30/200 − 69.28/150 = 0.038120,
    // Kφ = 1 + 0.03812·2 = 1.07624; d = 150 + 100 = 250; 1/r = Kr·Kφ·2.17391‰/(0.45·250 mm) = 0.0172164 /m
    // e2 = 0.0172164·6²/10 = 61.979 mm, M2 = 61.979 kN·m, MEd = 32.247 + 61.979 = 94.227 kN·m
    // (NEd·e0 = 1000·20 mm = 20 kN·m does not govern).
    let (m, ndp) = c30();
    let input = Ec2AxisInput { axis: "M3", l0: 6.0, length: 6.0, ig: 0.3f64.powi(4) / 12.0, ac: 0.09, h: 0.3, i_s: 0.1 };
    let as_total = 4.0 * PI * 1e-4;
    let s = nominal_curvature(&input, 1000.0e3, 20.0e3, 20.0e3, false, false, true, as_total, 2.0, &m, &ndp);
    close(s.lambda, 69.282, 1e-5, "λ");
    close(s.lambda_lim, 17.008_02, 1e-6, "λlim");
    assert!(s.slender);
    close(s.e_i, 0.012_247_45, 1e-6, "ei");
    close(s.m02, 32.247_45e3, 1e-6, "M02");
    close(s.m0e, 32.247_45e3, 1e-6, "M0e");
    close(s.kr, 0.827_836_8, 1e-6, "Kr");
    close(s.k_phi, 1.076_239_6, 1e-6, "Kφ");
    close(s.curvature, 0.017_216_44, 1e-6, "1/r");
    close(s.e2, 0.061_979_18, 1e-6, "e2");
    close(s.m_ed, 94.226_63e3, 1e-6, "MEd");
    close(s.m_min, 20.0e3, 1e-9, "NEd·e0");

    // Double curvature, M3 = +20 / −10 kN·m: rm = −0.5, C = 2.2, λlim = 53.454 (still slender);
    // M02 = 32.247, M01 = −10 + 12.247 = 2.247, M0e = max(0.6·32.247 + 0.4·2.247, 0.4·32.247) = 20.247,
    // MEd = max(32.247, 20.247 + 61.979) = 82.227 kN·m.
    let s = nominal_curvature(&input, 1000.0e3, 20.0e3, -10.0e3, false, false, true, as_total, 2.0, &m, &ndp);
    close(s.rm, -0.5, 1e-12, "rm");
    close(s.lambda_lim, 53.453_78, 1e-6, "λlim");
    close(s.m0e, 20.247_45e3, 1e-6, "M0e");
    close(s.m_ed, 82.226_63e3, 1e-6, "MEd");
    // Without the imperfection about this axis only the second-order moment is added.
    let s = nominal_curvature(&input, 1000.0e3, 20.0e3, 20.0e3, false, false, false, as_total, 2.0, &m, &ndp);
    close(s.m_ed, 81.979_18e3, 1e-6, "MEd without ei");
}

// ---- end to end --------------------------------------------------------------------------------

/// Simply supported 8 m beam, 300 × 600 mm (d = 540), factored 40 kN/m; concrete fck = 28 MPa.
fn concrete_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle { depth: 0.6, width: 0.3 };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(dead, frame, FrameLoadKind::uniform(LoadDirection::Gravity, 40.0e3));
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

fn b500() -> ConcreteDesignParams {
    // Bar centres given as axis distances (60 mm unless a test sets them), as the hand values assume.
    ConcreteDesignParams { fy: 500.0e6, fyt: 500.0e6, nominal_cover: None, ..Default::default() }
}

#[test]
fn beam_design_end_to_end() {
    let (m, source) = concrete_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let mut settings = ConcreteDesignSettings { defaults: b500(), ..Default::default() };
    let d = &design_model(&m, &results, &[source], &settings)[0];
    assert_eq!(d.kind, Some(ConcreteMemberKind::Beam));
    assert_eq!(d.status, CheckStatus::Pass, "{d:#?}");
    assert!(d.ratio.is_none(), "design mode reports steel, not a ratio");
    let beam = d.beam.as_ref().unwrap();
    // Midspan MEd = 320 kN·m, fcd = 28/1.5 = 18.667: μ = 320e6/(300·540²·18.667) = 0.195963,
    // x = 148.641, z = 480.544, As = 320e6/(434.783·480.544) = 1531.60 mm².
    close(beam.stations[8].as_bottom, 1531.60e-6, 1e-5, "As at midspan");
    // x = 2 m: MEd = 240 kN·m → As = 1110.95 mm².
    close(beam.stations[4].as_bottom, 1110.95e-6, 1e-5, "As at x = 2 m");
    // Support: VEd = 160 kN, MEd = 0 so ρl = 0 and VRd,c = vmin·bw·d = 0.37786·300·540 = 61.21 kN < VEd;
    // Asw/s = 160e3/(486·434.783·2.5) = 0.30288 mm²/mm > ρw,min·bw = 0.08·√28/500·300 = 0.25399.
    close(beam.stations[0].asw_s, 0.302_881e-3, 1e-5, "Asw/s at the support");
    let g = d.governing.as_ref().unwrap();
    assert_eq!(g.item, "bottom flexure (+M3)");
    let t = d.trace.as_ref().unwrap();
    assert!(t.title.starts_with("EN 1992-1-1"));
    assert_resolved(t);
    close(trace_value(t, "As,req"), 1531.60e-6, 1e-5, "traced As,req");
    assert!(t.all_passed());

    // Check mode: 4Ø25 bottom, no top bars, links 2 legs Ø10 at 150.
    // Midspan: x = 1963.50·434.783/(18.667·300·0.8) = 190.557 (εs = 6.42‰ ≥ εyd),
    // MRd = 1963.50·434.783·(540 − 0.4·190.557) = 395.924 kN·m → MEd/MRd = 320/395.924 = 0.80824.
    // Support: Asw/s = 2·78.54/150 = 1.0472, ρl = 1963.5/(300·540): cot θ = √(300·0.5328·18.667/(1.0472·434.783) − 1) = 2.3565,
    // VRd,s = VRd,max = 521.44 kN → VEd/VRd = 160/521.44 = 0.30684.
    settings.defaults.beam_mode = BeamMode::Check;
    settings.defaults.beam_bars = BeamBars { top_count: 0, bottom_count: 4, bottom_diameter: 0.025, stirrup_legs: 2, stirrup_spacing: 0.15, ..Default::default() };
    let d = &design_model(&m, &results, &[source], &settings)[0];
    assert_eq!(d.status, CheckStatus::Pass);
    close(d.ratio.unwrap(), 0.808_236, 1e-5, "governing utilisation");
    let beam = d.beam.as_ref().unwrap();
    let support = beam.stations[0].shear_check.as_ref().unwrap();
    close(support.value.ratio, 0.306_840, 1e-5, "VEd/VRd at the support");
    close(support.value.cot_theta, 2.356_517, 1e-6, "cot θ of the check");
    assert_eq!(d.governing.as_ref().unwrap().item, "bottom flexure (+M3)");
    let t = d.trace.as_ref().unwrap();
    assert_resolved(t);
    close(trace_value(t, "MEd/MRd"), 0.808_236, 1e-5, "traced ratio");
    // Two bars only: overstressed.
    settings.defaults.beam_bars.bottom_count = 2;
    let d = &design_model(&m, &results, &[source], &settings)[0];
    assert_eq!(d.status, CheckStatus::Overstressed);
    assert!(d.ratio.unwrap() > 1.0);
    // Traces at every station resolve.
    for k in [0, 3, 8, 16] {
        let t = trace_frame_at(&m, d.frame, &results, source, keystone_design::EnvelopeSide::Max, k, &settings.defaults, &settings.ec2).unwrap();
        assert_resolved(&t);
    }
}

/// Pinned–pinned 6 m column, 400 × 400 mm, fck = 28 MPa, compression P and single-curvature end moments.
fn pinned_column(p: f64, m_bottom: f64, m_top: f64) -> (Model, ResultSource) {
    let mut m = Model::new("column");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let conc = m.materials.insert(keystone_core::Material::concrete("C28", 28.0e6));
    let sec = m.sections.insert(FrameSection::new("C400", conc, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 6.0]);
    m.joints[base].restraint = restraint::PINNED;
    m.joints[top].restraint = [true, true, false, false, false, false];
    m.add_frame(base, top, sec);
    let (pat, case) = m.add_pattern_with_case("ULT", PatternType::Dead, 0.0);
    m.add_joint_load(pat, top, [0.0, 0.0, -p, 0.0, -m_top, 0.0]);
    m.add_joint_load(pat, base, [0.0, 0.0, 0.0, 0.0, m_bottom, 0.0]);
    (m, ResultSource::Case(case))
}

#[test]
fn column_check_and_design_end_to_end() {
    let (m, source) = pinned_column(1500.0e3, 60.0e3, 40.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let ndp = Ec2Ndp::default();
    let params = ConcreteDesignParams {
        column_mode: ColumnMode::Check,
        column_layout: Some(ColumnLayout::Rectangular { bars_along_3: 3, bars_along_2: 3 }),
        bar_diameter: 0.025,
        cover_side: 0.05,
        ..b500()
    };
    let d = design_frame(&m, frame, &results, &[source], &params, &ndp);
    assert_eq!(d.kind, Some(ConcreteMemberKind::Column));
    let col = d.column.as_ref().unwrap();
    assert_eq!(col.bar_count, 8);
    // λ = 6000/(400/√12) = 51.96; n = 1.5e6/(160000·18.667) = 0.5022; the column is slender about local 3.
    let s3 = col.slenderness.iter().find(|s| s.axis == "M3").unwrap();
    close(s3.lambda, 51.9615, 1e-5, "λ");
    assert!(s3.slender && s3.m2 > 0.0);
    // The governing ratio is the radial ratio of the governing design actions.
    let g = d.governing.as_ref().unwrap();
    let mat = d.material.unwrap();
    let aci = ConcreteMaterial::new(mat.fck, mat.ecm, 500.0e6, 500.0e6, 1.0);
    let section = ColumnSection::rectangular(0.4, 0.4, 0.05, 3, 3, PI * 0.025f64.powi(2) / 4.0, aci, Confinement::Tied).with_law(SectionLaw::Ec2(mat));
    let direct = section.surface().ratio(g.design[0], g.design[1], g.design[2]);
    close(d.ratio.unwrap(), direct.ratio, 1e-12, "ratio");
    assert!(d.ratio.unwrap() > 0.2 && d.ratio.unwrap() < 1.0, "{}", d.ratio.unwrap());
    // Every station is designed for at least the member moment with second order (about 3).
    assert!(g.design[2].abs() >= s3.m_ed * (1.0 - 1e-12));
    let t = d.trace.as_ref().unwrap();
    assert_resolved(t);
    assert!(t.all_passed());
    close(trace_value(t, "ratio"), d.ratio.unwrap(), 1e-9, "traced ratio");

    // Design mode: the smallest As in [As,min, As,max] with ratio ≤ 1.
    let design = ConcreteDesignParams { column_mode: ColumnMode::Design, ..params };
    let d = design_frame(&m, frame, &results, &[source], &design, &ndp);
    let col = d.column.as_ref().unwrap();
    assert_eq!(d.status, CheckStatus::Pass);
    // As,min = max(0.10·1500e3/434.78, 0.002·160000) = 345.0 mm².
    close(col.as_min, 345.0e-6, 1e-3, "As,min");
    assert!(col.as_total >= col.as_min && col.as_total <= col.as_max);
    assert!(col.ratio <= 1.0 && (col.ratio > 0.995 || col.as_total <= col.as_min * 1.0001), "ratio {}", col.ratio);
    let t = trace_frame_at(&m, frame, &results, source, keystone_design::EnvelopeSide::Max, 2, &design, &ndp).unwrap();
    assert_resolved(&t);

    // Overloaded: 4 % is not enough.
    let (m2, source2) = pinned_column(7000.0e3, 60.0e3, 40.0e3);
    let results2 = keystone_solver::analyze(&m2).unwrap();
    let d = design_frame(&m2, frame, &results2, &[source2], &design, &ndp);
    assert_eq!(d.status, CheckStatus::Overstressed);
    close(d.column.as_ref().unwrap().rho, 0.04, 1e-6, "As,max/Ac");
}

#[test]
fn ndps_round_trip_and_validate() {
    let mut s = ConcreteDesignSettings::default();
    s.ec2.gamma_c = 1.5;
    s.ec2.alpha_cc = 0.85;
    s.ec2.cot_theta_max = 2.0;
    let json = serde_json::to_string(&s).unwrap();
    let back: ConcreteDesignSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    let old: ConcreteDesignSettings = serde_json::from_str(r#"{"defaults": {"fy": 420e6}}"#).unwrap();
    assert_eq!(old.ec2, Ec2Ndp::default(), "settings written before EN 1992-1-1 load with the recommended NDPs");
    let bad = Ec2Ndp { cot_theta_max: 0.5, ..Default::default() };
    assert!(bad.validate().is_err());
}
