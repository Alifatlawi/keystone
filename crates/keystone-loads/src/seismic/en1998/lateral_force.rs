//! EN 1998-1:2004 lateral force method of analysis (4.3.3.2).
//!
//! In short (paraphrased): the base shear in each horizontal direction is
//! Fb = Sd(T1)·m·λ (4.5), with Sd the design spectrum (3.2.2.5) at the
//! fundamental period T1 of the direction, m the mass above the foundation or
//! the top of a rigid basement, and λ = 0.85 when T1 ≤ 2·TC and the building
//! has more than two storeys. T1 may come from structural dynamics or, for
//! buildings up to 40 m, from T1 = Ct·H^(3/4) (4.6). The forces are
//! Fi = Fb·si·mi / Σ sj·mj (4.10) with si the fundamental-mode displacement,
//! or with si = zi, the height above the base (4.11). Accidental eccentricity
//! eai = ±0.05·Li (4.3) gives torsional moments Mai = eai·Fi (4.3.3.3.3).
//! The method applies to buildings regular in elevation with T1 ≤ min(4·TC,
//! 2 s) (4.3.3.2.1).

use super::tables;
use crate::seismic::common::period::{governing_mode, mode_shape};
use crate::seismic::common::{Direction, DirectionResult, Storeys, TraceSection, TraceUnit, storey_forces};
use keystone_core::seismic::{En1998Distribution, En1998Lf, PeriodSource};
use keystone_core::SpectrumKind;
use keystone_solver::AnalysisResults;

/// Approximate fundamental period T1 = Ct·H^(3/4) (4.6), H in metres.
pub fn approximate_period(system: keystone_core::seismic::En1998PeriodSystem, h: f64) -> f64 {
    tables::period_coefficient(system) * h.powf(0.75)
}

/// The design spectrum of the parameters (5 % damping, behaviour factor q).
pub fn design_spectrum(p: &En1998Lf) -> SpectrumKind {
    let mut e = keystone_core::Ec8Spectrum::new(p.agr, p.soil, p.spectrum_type, Some(p.q));
    e.gamma_i = p.gamma_i;
    SpectrumKind::Eurocode8(e)
}

/// Rayleigh estimate of the fundamental period, T1 = 2π·√(Σ mi·si² / Σ fi·si),
/// from storey masses (kg), forces (N) and the displacements (m) they cause.
pub fn rayleigh_period(masses: &[f64], forces: &[f64], displacements: &[f64]) -> f64 {
    let num: f64 = masses.iter().zip(displacements).map(|(m, s)| m * s * s).sum();
    let den: f64 = forces.iter().zip(displacements).map(|(f, s)| f * s).sum();
    2.0 * std::f64::consts::PI * (num / den).sqrt()
}

pub fn compute(p: &En1998Lf, storeys: &Storeys, directions: &[Direction], ratio: f64, results: Option<&AnalysisResults>) -> (TraceSection, Vec<DirectionResult>) {
    let mut g = TraceSection::new("EN 1998-1 lateral force method: parameters");
    let a = TraceUnit::Acceleration;
    let n = TraceUnit::Dimensionless;
    let agr = g.input("3.2.1", "Reference peak ground acceleration on type A ground", "agR", p.agr, a);
    let gi = g.input("4.2.5", "Importance factor", "γI", p.gamma_i, n);
    let ag = g.value("3.2.1(3)", "Design ground acceleration", "ag", "{γI}·{agR}", &[("γI", gi, n), ("agR", agr, a)], gi * agr, a);
    let (s, tb, tc, td) = SpectrumKind::ec8_parameters(p.soil, p.spectrum_type);
    g.note(format!(
        "Ground type {}, spectrum type {}: S = {s}, TB = {tb} s, TC = {tc} s, TD = {td} s (Tables 3.2/3.3).",
        p.soil.label(),
        p.spectrum_type
    ));
    g.input("3.2.2.5", "Behaviour factor", "q", p.q, n);
    let h = g.input("4.3.3.2.2", "Height of the building above the base", "H", storeys.height(), TraceUnit::Length);
    let ct = tables::period_coefficient(p.system);
    g.note(format!("4.3.3.2.2(3), {}: Ct = {ct}.", tables::system_label(p.system)));
    let t_approx = g.value("4.6", "Approximate fundamental period", "T1,approx", "{Ct}·{H}^(3/4)", &[("Ct", ct, n), ("H", h, TraceUnit::Length)], approximate_period(p.system, h), TraceUnit::Time);
    if h > 40.0 {
        g.note("Expression 4.6 is meant for buildings up to 40 m high: use a period from modal analysis.");
    }
    let n_storeys = storeys.storeys.len();
    g.note(format!("{n_storeys} storey(s) above the base."));
    let spectrum = design_spectrum(p);

    let mut out = Vec::new();
    for &d in directions {
        let dl = d.label();
        let mut tr = TraceSection::new(format!("EN 1998-1 lateral forces, direction {dl}"));
        let mut governing = None;
        let t1 = match p.period {
            PeriodSource::Approximate => tr.input("4.6", "Fundamental period (approximate)", "T1", t_approx, TraceUnit::Time),
            PeriodSource::User { tx, ty } => tr.input("4.3.3.2.2(2)", "Fundamental period (given)", "T1", if d == Direction::X { tx } else { ty }, TraceUnit::Time),
            PeriodSource::Modal { case } => match results.and_then(|r| governing_mode(r, case, d)) {
                Some(m) => {
                    tr.note(format!("Mode {} has the largest effective mass in {dl} ({:.1} %).", m.mode, 100.0 * m.mass_ratio));
                    governing = Some((case, m.mode));
                    tr.input("4.3.3.2.2(2)", "Fundamental period (modal analysis)", "T1", m.period, TraceUnit::Time)
                }
                None => {
                    tr.note("No modal results for the chosen modal case: run the analysis first. The approximate period is used.");
                    tr.input("4.6", "Fundamental period (approximate)", "T1", t_approx, TraceUnit::Time)
                }
            },
        };
        let limit = (4.0 * tc).min(2.0);
        if t1 > limit {
            tr.note(format!(
                "T1 = {t1:.3} s exceeds min(4·TC, 2 s) = {limit:.3} s: the lateral force method does not apply (4.3.3.2.1(2)); use modal response spectrum analysis."
            ));
        }
        let sd = tr.value("3.13–3.16", "Design spectrum ordinate", "Sd(T1)", "Sd({T1})", &[("T1", t1, TraceUnit::Time)], spectrum.sa(t1), a);
        if (sd - 0.2 * ag).abs() < 1e-12 && t1 > tc {
            tr.note("The lower bound β·ag (β = 0.2) governs the design spectrum.");
        }
        let lambda = tables::correction_factor(t1, tc, n_storeys);
        tr.value(
            "4.3.3.2.2(1)",
            if lambda < 1.0 { "Correction factor (T1 ≤ 2·TC and more than two storeys)" } else { "Correction factor" },
            "λ",
            "λ({T1}, {TC})",
            &[("T1", t1, TraceUnit::Time), ("TC", tc, TraceUnit::Time)],
            lambda,
            n,
        );
        let m = tr.value("4.3.3.2.2", "Mass above the base (mass source)", "m", "Σ{mi}", &[("mi", storeys.mass(d), TraceUnit::Mass)], storeys.mass(d), TraceUnit::Mass);
        let w = m * keystone_core::GRAVITY;
        let fb = tr.value(
            "4.5",
            "Seismic base shear",
            "Fb",
            "{Sd}·{m}·g·{λ}",
            &[("Sd", sd, a), ("m", m, TraceUnit::Mass), ("λ", lambda, n)],
            sd * w * lambda,
            TraceUnit::Force,
        );
        // Shape of the fundamental mode.
        let heights: Vec<f64> = storeys.storeys.iter().map(|s| s.height).collect();
        let (shape, clause) = match p.distribution {
            En1998Distribution::Heights => {
                tr.note("Fi = Fb·zi·mi / Σ zj·mj (4.11): s = zi, the height above the base.");
                (heights, "4.11")
            }
            En1998Distribution::ModeShape { case } => {
                let mode = governing.filter(|g| g.0 == case).map(|g| g.1).or_else(|| results.and_then(|r| governing_mode(r, case, d)).map(|m| m.mode));
                match mode.and_then(|mode| results.and_then(|r| mode_shape(r, case, mode, d, storeys)).map(|s| (mode, s))) {
                    Some((mode, s)) => {
                        tr.note(format!("Fi = Fb·si·mi / Σ sj·mj (4.10): s = displacement of the storey masses in mode {mode}, largest = 1."));
                        (s, "4.10")
                    }
                    None => {
                        tr.note("No mode shape available (run the analysis with the modal case): forces by heights (4.11).");
                        (heights, "4.11")
                    }
                }
            }
        };
        let (forces, overturning) = storey_forces(storeys, d, &shape, fb, ratio, (clause, "4.3.3.3.3"), &mut tr);
        if ratio > 0.0 {
            tr.note(format!("Accidental eccentricity eai = ±{:.2}·Li (4.3); torsional moments Mai = eai·Fi about the vertical axis (4.3.3.3.3).", ratio));
        }
        out.push(DirectionResult { direction: d, period: t1, coefficient: sd * lambda, weight: w, base_shear: fb, exponent: None, forces, overturning, trace: tr });
    }
    (g, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rayleigh_period_of_the_jrc_example() {
        // JRC report EUR 25204 (2012), "Eurocode 8: Seismic Design of Buildings -
        // Worked examples", Table 2.6.1 (P. Fajfar, M. Kreslin): storey masses,
        // triangular forces and the displacements they cause in X give
        // T1 = 0.91 s.
        let m = [408.0, 396.0, 396.0, 396.0, 396.0, 372.0].map(|t| t * 1e3);
        let f = [400.0, 700.0, 1000.0, 1300.0, 1600.0, 1900.0].map(|k| k * 1e3);
        let sx = [0.0175, 0.0346, 0.0530, 0.0715, 0.0891, 0.1051];
        assert!((rayleigh_period(&m, &f, &sx) - 0.91).abs() < 0.005);
        // The report prints 0.72 s for Y, but its tabulated Y displacements give
        // 0.68 s (the modal period of Table 2.5.1); the table is reproduced here.
        let sy = [0.0076, 0.0164, 0.0268, 0.0380, 0.0491, 0.0599];
        assert!((rayleigh_period(&m, &f, &sy) - 0.676).abs() < 0.005);
    }

    #[test]
    fn approximate_period_expression_4_6() {
        use keystone_core::seismic::En1998PeriodSystem as S;
        assert!((approximate_period(S::ConcreteFrameOrSteelEbf, 19.0) - 0.075 * 19f64.powf(0.75)).abs() < 1e-12);
        assert!((approximate_period(S::Other, 16.0) - 0.05 * 8.0).abs() < 1e-12);
    }
}
