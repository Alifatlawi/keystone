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
use keystone_core::seismic::{En1998Distribution, En1998Lf, En1998PeriodSystem, PeriodSource};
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

/// Expression 4.9 of EN 1998-1 4.3.3.2.2(5): T1 = 2·√d, d in metres.
pub fn top_displacement_period(d: f64) -> f64 {
    2.0 * d.sqrt()
}

/// The top displacement d of 4.3.3.2.2(5) per direction [X, Y] (m), and
/// whether it was found by the static analysis (else given by the user).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopDisplacement {
    pub d: [f64; 2],
    pub analysed: bool,
}

/// `top`: the top displacements for [`En1998PeriodSystem::TopDisplacement`].
pub fn compute(
    p: &En1998Lf,
    storeys: &Storeys,
    directions: &[Direction],
    ratio: f64,
    results: Option<&AnalysisResults>,
    top: Option<TopDisplacement>,
) -> Result<(TraceSection, Vec<DirectionResult>), String> {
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
    let walls = p.system == En1998PeriodSystem::ShearWalls;
    let by_top = matches!(p.system, En1998PeriodSystem::TopDisplacement { .. });
    let t_common = if walls {
        g.note("4.3.3.2.2(4): concrete or masonry shear walls, Ct = 0.075/√Ac (4.7) with Ac = Σ Ai·(0.2 + (lwi/H)²) (4.8, AC:2009), lwi/H ≤ 0.9, per direction from the walls of the first storey.");
        None
    } else if by_top {
        let how = match top {
            Some(t) if t.analysed => "found by a linear static analysis of the model with the storey weights (mass source × g, the masses of the seismic action) applied horizontally at the storey joints in the direction considered; d is the mass-weighted mean displacement of the top storey's joints",
            Some(_) => "given by the user",
            None => "not available",
        };
        g.note(format!("4.3.3.2.2(5): T1 = 2·√d (4.9), d = lateral elastic displacement of the top of the building (m) due to the gravity loads applied in the horizontal direction; d {how}."));
        None
    } else {
        let ct = tables::period_coefficient(p.system);
        g.note(format!("4.3.3.2.2(3), {}: Ct = {ct}.", tables::system_label(p.system)));
        Some(g.value("4.6", "Approximate fundamental period", "T1,approx", "{Ct}·{H}^(3/4)", &[("Ct", ct, n), ("H", h, TraceUnit::Length)], approximate_period(p.system, h), TraceUnit::Time))
    };
    if h > 40.0 && !by_top {
        g.note("Expression 4.6 is meant for buildings up to 40 m high: use a period from modal analysis.");
    }
    let n_storeys = storeys.storeys.len();
    g.note(format!("{n_storeys} storey(s) above the base."));
    let spectrum = design_spectrum(p);

    if let Some(df) = &p.delta {
        g.note(format!(
            "Accidental torsion by the δ factor (4.3.3.2.4{}): the lateral forces of the element are multiplied by δ = 1 + {}·x/Le (4.12); no torsional moments are applied.",
            if df.planar { "(2), planar model: 0.6 → 1.2 with the doubled eccentricity" } else { "(1)" },
            if df.planar { "1.2" } else { "0.6" }
        ));
    }
    let mut out = Vec::new();
    for &d in directions {
        let dl = d.label();
        let mut tr = TraceSection::new(format!("EN 1998-1 lateral forces, direction {dl}"));
        let t_approx = match t_common {
            Some(t) => t,
            None if by_top => {
                let dt = top.map(|t| t.d[d.index()]).ok_or_else(|| format!("Direction {dl}: T1 = 2·√d (4.9) needs the top displacement d."))?;
                if !(dt > 0.0) {
                    return Err(format!("Direction {dl}: the top displacement d of 4.3.3.2.2(5) must be positive (got {dt} m)."));
                }
                let dt = tr.input("4.3.3.2.2(5)", "Lateral elastic displacement of the top under the gravity loads applied horizontally", "d", dt, TraceUnit::Length);
                tr.value("4.9", "Approximate fundamental period", "T1,approx", "2·√{d}", &[("d", dt, TraceUnit::Length)], top_displacement_period(dt), TraceUnit::Time)
            }
            None => {
                let mine: Vec<(f64, f64)> = p.walls.iter().filter(|w| w.direction == d.index()).map(|w| (w.area, w.length)).collect();
                if mine.is_empty() || mine.iter().any(|w| !(w.0 > 0.0 && w.1 > 0.0)) {
                    return Err(format!("Direction {dl}: give the shear walls resisting it (area and length, both positive) for Ct = 0.075/√Ac (4.7, 4.8)."));
                }
                for (k, w) in mine.iter().enumerate() {
                    tr.input("4.8", &format!("Wall {} area", k + 1), &format!("A{}", k + 1), w.0, TraceUnit::Area);
                    tr.value("4.8", &format!("Wall {} length over height (≤ 0.9)", k + 1), &format!("lw{}/H", k + 1), "min({lw}/{H}, 0.9)", &[("lw", w.1, TraceUnit::Length), ("H", h, TraceUnit::Length)], (w.1 / h).min(0.9), n);
                }
                let (ac, ct) = tables::wall_coefficient(&mine, h);
                tr.value("4.8", "Total effective area of the shear walls in the first storey", "Ac", "Σ Ai·(0.2 + (lwi/H)²)", &[], ac, TraceUnit::Area);
                let ct = tr.value("4.7", "Period coefficient for shear walls", "Ct", "0.075/√{Ac}", &[("Ac", ac, TraceUnit::Area)], ct, n);
                tr.value("4.6", "Approximate fundamental period", "T1,approx", "{Ct}·{H}^(3/4)", &[("Ct", ct, n), ("H", h, TraceUnit::Length)], ct * h.powf(0.75), TraceUnit::Time)
            }
        };
        let mut governing = None;
        let approx_clause = if by_top { "4.9" } else { "4.6" };
        let t1 = match p.period {
            PeriodSource::Approximate => tr.input(approx_clause, "Fundamental period (approximate)", "T1", t_approx, TraceUnit::Time),
            PeriodSource::User { tx, ty } => tr.input("4.3.3.2.2(2)", "Fundamental period (given)", "T1", if d == Direction::X { tx } else { ty }, TraceUnit::Time),
            PeriodSource::Modal { case } => match results.and_then(|r| governing_mode(r, case, d)) {
                Some(m) => {
                    tr.note(format!("Mode {} has the largest effective mass in {dl} ({:.1} %).", m.mode, 100.0 * m.mass_ratio));
                    governing = Some((case, m.mode));
                    tr.input("4.3.3.2.2(2)", "Fundamental period (modal analysis)", "T1", m.period, TraceUnit::Time)
                }
                None => {
                    tr.note("No modal results for the chosen modal case: run the analysis first. The approximate period is used.");
                    tr.input(approx_clause, "Fundamental period (approximate)", "T1", t_approx, TraceUnit::Time)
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
        let fb = match &p.delta {
            None => fb,
            Some(df) => {
                let (x, le) = (df.x[d.index()], df.le[d.index()]);
                if !(le > 0.0 && x >= 0.0) {
                    return Err(format!("δ factor, direction {dl}: Le must be positive and x not negative."));
                }
                let k = if df.planar { 1.2 } else { 0.6 };
                tr.input("4.3.3.2.4", "Distance of the element from the centre of mass, perpendicular to the action", "x", x, TraceUnit::Length);
                tr.input("4.3.3.2.4", "Distance between the two outermost lateral load resisting elements", "Le", le, TraceUnit::Length);
                if x > 0.5 * le + 1e-9 {
                    tr.note("x exceeds Le/2: the element lies outside the outermost elements; check x and Le.");
                }
                let clause = if df.planar { "4.3.3.2.4(2)" } else { "4.12" };
                let delta = tr.value(clause, "Accidental torsion factor", "δ", &format!("1 + {k}·{{x}}/{{Le}}"), &[("x", x, TraceUnit::Length), ("Le", le, TraceUnit::Length)], 1.0 + k * x / le, n);
                tr.value("4.3.3.2.4", "Lateral force of the element, including accidental torsion", "δ·Fb", "{δ}·{Fb}", &[("δ", delta, n), ("Fb", fb, TraceUnit::Force)], delta * fb, TraceUnit::Force)
            }
        };
        let (forces, overturning) = storey_forces(storeys, d, &shape, fb, ratio, None, (clause, "4.3.3.3.3"), &mut tr);
        if ratio > 0.0 {
            tr.note(format!("Accidental eccentricity eai = ±{:.2}·Li (4.3); torsional moments Mai = eai·Fi about the vertical axis (4.3.3.3.3).", ratio));
        }
        out.push(DirectionResult { direction: d, period: t1, coefficient: sd * lambda, weight: w, base_shear: fb, exponent: None, forces, overturning, trace: tr, governing: "", minimum: false });
    }
    Ok((g, out))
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
    fn top_displacement_expression_4_9() {
        // 4.9 is the one-degree-of-freedom period 2π·√(m/k) = 2π·√(d/g)
        // with d = m·g/k, rounded: 2π/√9.81 = 2.006.
        let d = 0.0625;
        assert!((top_displacement_period(d) - 0.5).abs() < 1e-12);
        let exact = 2.0 * std::f64::consts::PI * (d / keystone_core::GRAVITY).sqrt();
        assert!((exact / top_displacement_period(d) - 1.003).abs() < 1e-3);
    }

    #[test]
    fn approximate_period_expression_4_6() {
        use keystone_core::seismic::En1998PeriodSystem as S;
        assert!((approximate_period(S::ConcreteFrameOrSteelEbf, 19.0) - 0.075 * 19f64.powf(0.75)).abs() < 1e-12);
        assert!((approximate_period(S::Other, 16.0) - 0.05 * 8.0).abs() < 1e-12);
    }
}
