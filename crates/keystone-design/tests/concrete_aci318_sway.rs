//! ACI 318-19 moment magnification of sway columns (6.6.4.6).
//!
//! The formulas against PCA *Notes on ACI 318-11*, Example 11-2, as worked
//! for ACI 318-19 in StructurePoint's "Slenderness Effects for Concrete
//! Columns in Sway Frame - Moment Magnification Method (ACI 318-19)" (2022):
//! first-storey exterior column 22 × 22 in, load combination 4
//! (1.2D + 1.6Lr + 0.8W); and the storey quantities on a portal frame
//! against the load-case results.

use keystone_core::*;
use keystone_design::EnvelopeSide;
use keystone_design::concrete::aci318::sway::{StoreyStability, delta_s_q, delta_s_sum_pc};
use keystone_design::concrete::aci318::*;

const IN: f64 = 0.0254;
const KIP: f64 = 4_448.221_615_26;
const KSI: f64 = KIP / (IN * IN);
const KIP_FT: f64 = KIP * 0.3048;

fn close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs().max(1e-12), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

#[test]
fn pca_example_11_2_sway_magnification() {
    // ΣPu = 1.2·17 895 + 1.6·270 = 21 906 kip; ΣPc = 12·3694.04 + 4·4540.86 + 8·5497.82
    // = 106 474.52 kip → δs = 1/(1 − 21 906/(0.75·106 474.52)) = 1.378 (published).
    let ds = delta_s_sum_pc(21_906.0 * KIP, 106_474.52 * KIP).unwrap();
    close(ds, 1.378, 3e-4, "δs");
    // Q = 22 605·0.45/(484.2·(15·12 − 20/2)) = 0.12 (published, rounded): sway frame.
    let q = 22_605.0 * 0.45 / (484.2 * 170.0);
    close(q, 0.1236, 1e-3, "Q");
    close(delta_s_q(q).unwrap(), 1.0 / (1.0 - q), 1e-12, "δs from Q");
    assert!(delta_s_q(1.2).is_none() && delta_s_sum_pc(1.0, 1.0).is_none());

    // Combination 4: Mns,top = 41.8, Ms,top = 13.7, Mns,bottom = 21.1, Ms,bottom = 110.4 ft-kip,
    // double curvature (opposite signs in the analysis convention), Pu = 722 kip.
    // M2 = 21.1 + 1.378·110.4 = 173.23, M1 = 41.8 + 1.378·13.7 = 60.68 ft-kip (published).
    // Along the length (6.6.4.6.4): Cm = 0.6 − 0.4·60.68/173.23 = 0.460 (published), with
    // k = 1.0 and EI = 0.4·Ec·Ig/(1 + βdns), βdns = 1.0: Pc = π²·0.4·4415·19 521/2/160² = 6646 kip,
    // δ = 0.460/(1 − 722/(0.75·6646)) = 0.538 → 1.0, Mc = 173.23 ft-kip (published Mc).
    let stability = StoreyStability {
        direction: "X",
        levels: [0.0, 4.0],
        columns: 24,
        sum_pu: 21_906.0 * KIP,
        sum_pc: 106_474.52 * KIP,
        vus: 0.0,
        delta_o: 0.0,
        lc: 0.0,
        q: None,
        delta_s: Some(ds),
        method: "6.6.4.6.2 (b)",
    };
    let ig = 22f64.powi(4) / 12.0 * IN.powi(4);
    let input = AxisInput { axis: "M3", klu: 1.693 * 160.0 * IN, ig, ag: 484.0 * IN * IN, h: 22.0 * IN, ec: 4415.0 * KSI, beta_dns: 1.0 };
    let m = magnify_sway(
        &input,
        160.0 * IN,
        722.0 * KIP,
        [(21.1 + 110.4) * KIP_FT, -(41.8 + 13.7) * KIP_FT],
        [110.4 * KIP_FT, -13.7 * KIP_FT],
        false,
        &stability,
    );
    assert!(m.slender, "kℓu/r = {}", m.klu_r);
    close(m.klu_r, 42.65, 2e-3, "kℓu/r (published 42.65)");
    let t = m.sway.as_ref().unwrap();
    close(t.magnified_ends[0] / KIP_FT, 173.23, 3e-4, "M2");
    close(-t.magnified_ends[1] / KIP_FT, 60.68, 3e-4, "M1");
    close(m.cm, 0.460, 2e-3, "Cm");
    close(m.pc / KIP, 6646.0, 1e-3, "Pc along the length (k = 1)");
    assert_eq!(m.delta, Some(1.0));
    close(m.mc / KIP_FT, 173.23, 3e-4, "Mc");
    // 6.2.5.3: 173.23/131.5 = 1.317 ≤ 1.4.
    close(t.second_to_first, 173.23 / 131.5, 3e-4, "second/first order");
}

/// One-bay portal: two 400 × 400 columns 4 m high (fixed bases), a stiff
/// 400 × 700 beam, 1000 kN on each column top (DEAD) and 100 kN lateral at
/// the left top (WIND); design combination 1.2·DEAD + 1.6·WIND.
fn portal(p_delta: bool) -> (Model, ResultSource, [FrameId; 2], [CaseId; 2]) {
    let mut m = Model::new("portal");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let conc = m.materials.insert(Material::concrete("C28", 28.0e6));
    let col = m.sections.insert(FrameSection::new("C400", conc, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let beam = m.sections.insert(FrameSection::new("B700", conc, SectionShape::Rectangle { depth: 0.7, width: 0.4 }));
    let j = [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [6.0, 0.0, 4.0], [6.0, 0.0, 0.0]].map(|p| m.add_joint(p));
    m.joints[j[0]].restraint = restraint::FIXED;
    m.joints[j[3]].restraint = restraint::FIXED;
    let c1 = m.add_frame(j[0], j[1], col);
    let c2 = m.add_frame(j[3], j[2], col);
    m.add_frame(j[1], j[2], beam);
    let (pd, cd) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    let (pw, cw) = m.add_pattern_with_case("WIND", PatternType::Wind, 0.0);
    m.add_joint_load(pd, j[1], [0.0, 0.0, -1000.0e3, 0.0, 0.0, 0.0]);
    m.add_joint_load(pd, j[2], [0.0, 0.0, -1000.0e3, 0.0, 0.0, 0.0]);
    m.add_joint_load(pw, j[1], [100.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    if p_delta {
        m.options.p_delta = Some(PDeltaOptions { loads: vec![PatternFactor { pattern: pd, factor: 1.2 }], ..Default::default() });
        for c in [cd, cw] {
            if let LoadCaseKind::LinearStatic { use_pdelta, .. } = &mut m.cases[c].kind {
                *use_pdelta = true;
            }
        }
    }
    let combo = m.add_combo("1.2D+1.6W", ComboType::LinearAdd, &[(ResultSource::Case(cd), 1.2), (ResultSource::Case(cw), 1.6)]);
    (m, ResultSource::Combo(combo), [c1, c2], [cd, cw])
}

fn sway_params(method: SwayMagnification) -> ConcreteDesignParams {
    ConcreteDesignParams { member_type: ConcreteMemberType::Column, sway: true, sway_magnification: method, k33: 2.0, k22: 2.0, ..Default::default() }
}

fn static_case(r: &keystone_solver::AnalysisResults, c: CaseId) -> &keystone_solver::StaticResult {
    match &r.cases[&c] {
        keystone_solver::CaseResult::Static(s) => s,
        _ => unreachable!(),
    }
}

#[test]
fn portal_storey_sums_and_magnified_moments() {
    let (m, combo, [c1, c2], [_, cw]) = portal(false);
    let r = keystone_solver::analyze(&m).unwrap();
    let params = sway_params(SwayMagnification::SumPc);
    let d = design_frame(&m, c1, &r, &[combo], &params);
    let col = d.column.as_ref().unwrap();
    let mag = &col.slenderness[0];
    let t = mag.sway.as_ref().expect("sway magnification");
    // ΣPu: both columns' compression; ΣPc: 2·π²·0.4·Ec·Ig/(2·4)² (βds = 0, k = 2).
    let (max, _) = r.envelope(combo).unwrap();
    let pu = |f: FrameId| max.frames[&f].forces.iter().map(|v| -v[0]).fold(0.0, f64::max);
    let sum_pu = pu(c1) + pu(c2);
    close(sum_pu, 2400.0e3, 1e-6, "ΣPu");
    let ec = m.materials.iter().next().unwrap().1.e;
    let pc = std::f64::consts::PI.powi(2) * 0.4 * ec * 0.4f64.powi(4) / 12.0 / 64.0;
    close(t.stability.sum_pc, 2.0 * pc, 1e-9, "ΣPc");
    let ds = 1.0 / (1.0 - sum_pu / (0.75 * 2.0 * pc));
    close(t.stability.delta_s.unwrap(), ds, 1e-9, "δs");
    assert_eq!(t.stability.direction, "X");
    // Ends: Mns + δs·Ms with Ms = 1.6·M(WIND).
    let wind = &static_case(&r, cw).frames[&c1];
    let total = &max.frames[&c1];
    let n = total.forces.len();
    for (k, idx) in [(0usize, 0usize), (1, n - 1)] {
        let ms = 1.6 * wind.forces[idx][5];
        close(t.ms_ends[k], ms, 1e-9, "Ms");
        close(t.magnified_ends[k], total.forces[idx][5] + (ds - 1.0) * ms, 1e-9, "Mns + δs·Ms");
    }
    // The base demand of the interaction diagram.
    let ia = col.interaction.as_ref().unwrap();
    let base = ia.demands.iter().find(|p| p.station == 0.0).unwrap();
    let expect = t.magnified_ends[0].abs().max(mag.mc);
    close(base.design[2].abs(), expect, 1e-9, "base design moment");
    assert!(d.trace.is_some());
    let text = format!("{:?}", d.trace.as_ref().unwrap());
    assert!(text.contains("Sway moment magnifier"), "trace");
    // Station trace through the dispatch keeps the same δs.
    let mut settings = keystone_design::DesignSettings::default();
    settings.concrete.defaults = params;
    let st = keystone_design::trace_concrete_frame_at(&m, c1, &r, combo, EnvelopeSide::Max, 0, settings.concrete_edition(), &settings.concrete).unwrap();
    assert!(format!("{st:?}").contains("Sway moment magnifier"));

    // Stability index: Vus = 1.6·100 kN, Δo = 1.6·(mean top drift of WIND), lc = 4 m.
    let q_params = sway_params(SwayMagnification::StabilityIndex);
    let dq = design_frame(&m, c1, &r, &[combo], &q_params);
    let tq = dq.column.as_ref().unwrap().slenderness[0].sway.clone().unwrap();
    let s = static_case(&r, cw);
    let drift = 1.6 * (s.displacements[&m.frames[c1].joint_j][0] + s.displacements[&m.frames[c2].joint_j][0]) / 2.0;
    close(tq.stability.vus, 160.0e3, 1e-9, "Vus");
    close(tq.stability.delta_o, drift, 1e-9, "Δo");
    let q = sum_pu * drift / (160.0e3 * 4.0);
    close(tq.stability.q.unwrap(), q, 1e-9, "Q");
    close(tq.stability.delta_s.unwrap(), 1.0 / (1.0 - q), 1e-9, "δs (a)");
    assert!(tq.stability.method.contains("(a)"));

    // The default (Off) leaves the analysis moments as they are.
    let off = design_frame(&m, c1, &r, &[combo], &ConcreteDesignParams { sway_magnification: SwayMagnification::Off, ..params });
    assert!(off.column.as_ref().unwrap().slenderness.is_empty());
}

#[test]
fn second_order_analysis_gives_delta_s_one() {
    let (m, combo, [c1, _], _) = portal(true);
    let r = keystone_solver::analyze(&m).unwrap();
    let d = design_frame(&m, c1, &r, &[combo], &sway_params(SwayMagnification::SumPc));
    let t = d.column.as_ref().unwrap().slenderness[0].sway.clone().unwrap();
    assert_eq!(t.stability.delta_s, Some(1.0));
    assert!(t.stability.method.contains("(c)"));
    let (max, _) = r.envelope(combo).unwrap();
    close(t.magnified_ends[0], max.frames[&c1].forces[0][5], 1e-12, "analysis moment kept");
}
