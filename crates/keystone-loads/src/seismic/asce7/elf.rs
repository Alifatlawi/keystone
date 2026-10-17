//! ASCE 7-22 equivalent lateral force procedure (Section 12.8).
//!
//! In short (paraphrased): the base shear is V = Cs·W (12.8-1); Cs is
//! SDS/(R/Ie) (12.8-3), capped by the long-period branches (12.8-4 for
//! T ≤ TL, 12.8-5 beyond) and bounded below by 0.044·SDS·Ie but not less than
//! 0.01 (12.8-6) and, where S1 ≥ 0.6 g, by 0.5·S1/(R/Ie) (12.8-7). The period
//! is the approximate Ta = Ct·hn^x (12.8-8, Table 12.8-2); a calculated period
//! may be used but not above Cu·Ta (Table 12.8-1). The base shear is spread
//! over the height with Cvx = wx·hx^k / Σ wi·hi^k (12.8-12, 12.8-13), k from
//! the period, and accidental torsion displaces the centre of mass by 5 % of
//! the plan dimension perpendicular to the forces (12.8.4.2).
//!
//! 12.8.1.1 offers two methods: the above is Method 2; Method 1 takes
//! Cs = Sa/(R/Ie) (12.8-2) from the multi-period design spectrum at T (the
//! largest Sa where T is below its period), without the 12.8-4/12.8-5
//! limits but with the same lower bounds (text read on ASCE AMPLIFY,
//! 12.8.1.1 and 11.4.5.1). 12.8.1.3 caps SDS for Cs and Ev; Eq. 12.8-2 has no
//! SDS, so with Method 1 the cap reaches only 12.8-6. The 75 % strength
//! criterion of Table 12.3-1 Type 1 is checked where the elements' lateral
//! strengths are given.

use super::tables;
use crate::seismic::common::period::governing_mode;
use crate::seismic::common::{Direction, DirectionResult, Storeys, TraceSection, TraceUnit, distribution, storey_forces};
use keystone_core::seismic::{Asce7Elf, Asce7PeriodSystem, CsMethod, MultiPeriodSpectrum, PeriodSource, RiskCategory};
use keystone_solver::AnalysisResults;
use serde::Serialize;

/// Approximate fundamental period Ta = Ct·hn^x (12.8-8) for hn in metres.
pub fn approximate_period(system: keystone_core::seismic::Asce7PeriodSystem, hn: f64) -> f64 {
    let (ct_ft, x, _) = tables::period_coefficients(system);
    ct_ft * (hn / tables::FOOT).powf(x)
}

/// The period used for the base shear from the approximate period `ta`, the
/// coefficient `cu` and a calculated period: the calculated period, not more
/// than Cu·Ta; Ta itself where the calculated period is shorter (using Ta is
/// always permitted). Returns (T, explanation).
pub fn period_used(ta: f64, cu: f64, calculated: Option<f64>) -> (f64, &'static str) {
    match calculated {
        None => (ta, "T = Ta (approximate period)"),
        Some(tc) if tc > cu * ta => (cu * ta, "calculated period exceeds Cu·Ta: T = Cu·Ta"),
        Some(tc) if tc < ta => (ta, "calculated period below Ta: T = Ta (permitted directly)"),
        Some(tc) => (tc, "Ta ≤ calculated period ≤ Cu·Ta: T = calculated period"),
    }
}

/// The parts of the seismic response coefficient.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ResponseCoefficient {
    /// SDS/(R/Ie), 12.8-3.
    pub short_period: f64,
    /// Upper limit from 12.8-4 (T ≤ TL) or 12.8-5 (T > TL).
    pub upper: f64,
    /// Lower limit 0.044·SDS·Ie ≥ 0.01, 12.8-6.
    pub lower: f64,
    /// Lower limit 0.5·S1/(R/Ie) where S1 ≥ 0.6 g (12.8-7), else 0.
    pub lower_s1: f64,
    pub cs: f64,
    /// Equation that governs.
    pub governing: &'static str,
}

/// Seismic response coefficient Cs with all its limits (12.8.1.1).
pub fn response_coefficient(sds: f64, sd1: f64, s1: f64, tl: f64, r: f64, ie: f64, t: f64) -> ResponseCoefficient {
    let ri = r / ie;
    let short_period = sds / ri;
    let upper = if t <= tl { sd1 / (t * ri) } else { sd1 * tl / (t * t * ri) };
    let lower = (0.044 * sds * ie).max(0.01);
    let lower_s1 = if s1 >= 0.6 { 0.5 * s1 / ri } else { 0.0 };
    let capped = short_period.min(upper);
    let cs = capped.max(lower).max(lower_s1);
    let governing = if cs == lower_s1 && lower_s1 > capped.max(lower) {
        "12.8-7"
    } else if cs == lower && lower > capped {
        "12.8-6"
    } else if upper < short_period {
        if t <= tl { "12.8-4" } else { "12.8-5" }
    } else {
        "12.8-3"
    };
    ResponseCoefficient { short_period, upper, lower, lower_s1, cs, governing }
}

/// Method 1 of 12.8.1.1: Cs = Sa/(R/Ie) (12.8-2), no upper limit (12.8-4
/// and 12.8-5 limit Eq. 12.8-3 only), bounded below by 12.8-6 and, where
/// S1 ≥ 0.6 g, 12.8-7 (both methods). `sa` is the Sa used (the largest Sa
/// below its period, see [`multi_period_sa`]); `sds` the SDS of 12.8-6.
pub fn response_coefficient_method1(sa: f64, sds: f64, s1: f64, r: f64, ie: f64) -> ResponseCoefficient {
    let ri = r / ie;
    let short_period = sa / ri;
    let lower = (0.044 * sds * ie).max(0.01);
    let lower_s1 = if s1 >= 0.6 { 0.5 * s1 / ri } else { 0.0 };
    let cs = short_period.max(lower).max(lower_s1);
    let governing = if cs == lower_s1 && lower_s1 > short_period.max(lower) {
        "12.8-7"
    } else if cs == lower && lower > short_period {
        "12.8-6"
    } else {
        "12.8-2"
    };
    ResponseCoefficient { short_period, upper: short_period, lower, lower_s1, cs, governing }
}

/// Sa of a multi-period spectrum at the period T.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MultiPeriodSa {
    /// Sa at T by 11.4.5.1 items 2 and 3 (g).
    pub at_t: f64,
    /// The largest Sa of the spectrum and its (first) period.
    pub peak: f64,
    pub t_peak: f64,
    /// The Sa used in 12.8-2: the largest Sa where T is below its period (12.8.1.1).
    pub used: f64,
}

/// Checks a multi-period spectrum: at least two points, periods strictly
/// increasing and not negative, accelerations not negative.
pub fn check_spectrum(s: &MultiPeriodSpectrum) -> Result<(), String> {
    if s.points.len() < 2 {
        return Err("Method 1 (12.8-2) needs the multi-period spectrum: give at least two (T, Sa) points (11.4.5.1 lists T = 0 to 10 s).".into());
    }
    if s.points.windows(2).any(|w| !(w[1][0] > w[0][0])) {
        return Err("The periods of the multi-period spectrum must increase.".into());
    }
    if s.points.iter().any(|p| !(p[0] >= 0.0 && p[1] >= 0.0 && p[0].is_finite() && p[1].is_finite())) {
        return Err("The periods and accelerations of the multi-period spectrum must not be negative.".into());
    }
    Ok(())
}

/// Sa(T) of a multi-period spectrum (design values; MCER values × 2/3,
/// 11.4.5.1 item 1): linear interpolation between the points (item 2);
/// beyond the last point only when it is at 10 s, Sa(10)·10/T for T ≤ TL
/// and Sa(10)·10·TL/T² for T > TL (item 3). `Err` for T beyond a spectrum
/// that ends before 10 s.
pub fn multi_period_sa(s: &MultiPeriodSpectrum, t: f64, tl: f64) -> Result<MultiPeriodSa, String> {
    check_spectrum(s)?;
    let f = if s.mcer { 2.0 / 3.0 } else { 1.0 };
    let pts: Vec<[f64; 2]> = s.points.iter().map(|p| [p[0], f * p[1]]).collect();
    let (mut peak, mut t_peak) = (pts[0][1], pts[0][0]);
    for p in &pts {
        if p[1] > peak {
            (peak, t_peak) = (p[1], p[0]);
        }
    }
    let last = pts[pts.len() - 1];
    let at_t = if t <= pts[0][0] {
        pts[0][1]
    } else if t <= last[0] {
        let k = pts.windows(2).position(|w| t <= w[1][0]).unwrap_or(pts.len() - 2);
        let (a, b) = (pts[k], pts[k + 1]);
        a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0])
    } else if (last[0] - 10.0).abs() < 1e-9 {
        if t <= tl { last[1] * 10.0 / t } else { last[1] * 10.0 * tl / (t * t) }
    } else {
        return Err(format!(
            "T = {t:.3} s is beyond the multi-period spectrum, which ends at {:.3} s: give its values up to 10 s (11.4.5.1 extends it beyond 10 s from Sa at 10 s).",
            last[0]
        ));
    };
    let used = if t < t_peak { peak } else { at_t };
    Ok(MultiPeriodSa { at_t, peak, t_peak, used })
}

/// One storey and direction of the 75 % strength criterion of Table
/// 12.3-1 Type 1.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StrengthShare {
    pub storey: String,
    pub direction: Direction,
    /// Σ strength of the elements resisting the direction at the storey (N).
    pub total: f64,
    /// Σ strength at or on the + side and at or on the − side of the
    /// centre of mass (perpendicular to the direction) (N).
    pub plus: f64,
    pub minus: f64,
    /// max(plus, minus)/total.
    pub share: f64,
    /// More than 75 % on one side: a Type 1 torsional irregularity.
    pub irregular: bool,
}

/// The 75 % strength criterion of Table 12.3-1 Type 1 ("more than 75 % of
/// any story's lateral strength below the diaphragm is provided at or on
/// one side of the center of mass"), per storey and direction with
/// strengths given; an element exactly at the centre of mass counts for
/// both sides ("at or on"). `Err` for strengths that are not positive or
/// storey names that do not exist.
pub fn strength_shares(p: &Asce7Elf, storeys: &Storeys) -> Result<Vec<StrengthShare>, String> {
    let names: Vec<&str> = storeys.storeys.iter().map(|s| s.name.as_str()).collect();
    for e in &p.strength {
        if !(e.strength > 0.0) || e.direction > 1 || !e.position.is_finite() {
            return Err("Lateral strength of the elements (Type 1, Table 12.3-1): every strength must be positive, the direction X or Y.".into());
        }
        if let Some(n) = &e.storey {
            if !names.contains(&n.as_str()) {
                return Err(format!("Lateral strength: there is no storey '{n}' (storeys: {}).", names.join(", ")));
            }
        }
    }
    let mut out = Vec::new();
    for d in Direction::ALL {
        let i = d.index();
        for st in &storeys.storeys {
            let mine: Vec<_> = p.strength.iter().filter(|e| e.direction == i && e.storey.as_ref().is_none_or(|n| *n == st.name)).collect();
            if mine.is_empty() {
                continue;
            }
            let cm = st.centre_of_mass[i][d.perpendicular()];
            let tol = 1e-6;
            let total: f64 = mine.iter().map(|e| e.strength).sum();
            let plus: f64 = mine.iter().filter(|e| e.position >= cm - tol).map(|e| e.strength).sum();
            let minus: f64 = mine.iter().filter(|e| e.position <= cm + tol).map(|e| e.strength).sum();
            let share = plus.max(minus) / total;
            out.push(StrengthShare { storey: st.name.clone(), direction: d, total, plus, minus, share, irregular: share > 0.75 + 1e-12 });
        }
    }
    Ok(out)
}

/// Records the strength criterion in the trace; true when a storey is irregular by it.
fn strength_traced(p: &Asce7Elf, storeys: &Storeys, g: &mut TraceSection) -> Result<bool, String> {
    if p.strength.is_empty() {
        g.note("Table 12.3-1 Type 1, first criterion (more than 75 % of a storey's lateral strength at or on one side of the centre of mass): not checked — the lateral strength of the seismic force-resisting elements is not given. The second criterion (TIR > 1.2) is shown by the irregularity indicators after an analysis of the generated cases.");
        return Ok(false);
    }
    let shares = strength_shares(p, storeys)?;
    let n = TraceUnit::Dimensionless;
    g.note("Table 12.3-1 Type 1, first criterion: share of the storey's lateral strength (the total strength of the seismic-resisting elements sharing the storey shear in the direction) at or on one side of the centre of mass; more than 75 % is a Type 1 torsional irregularity.");
    let mut irregular = Vec::new();
    for s in &shares {
        let f = TraceUnit::Force;
        g.value(
            "Table 12.3-1",
            &format!("Storey {}, direction {}: largest share of the lateral strength on one side of the centre of mass", s.storey, s.direction.label()),
            &format!("η{}{}", s.storey, s.direction.label()),
            "max({R+}, {R−})/{ΣR}",
            &[("R+", s.plus, f), ("R−", s.minus, f), ("ΣR", s.total, f)],
            s.share,
            n,
        );
        if s.irregular {
            irregular.push(format!("{} in {}", s.storey, s.direction.label()));
        }
    }
    let mut unchecked = Vec::new();
    for d in Direction::ALL {
        for st in &storeys.storeys {
            if !shares.iter().any(|s| s.direction == d && s.storey == st.name) {
                unchecked.push(format!("{} in {}", st.name, d.label()));
            }
        }
    }
    if !unchecked.is_empty() {
        g.note(format!("No strengths given for storey {}: not checked there.", unchecked.join(", ")));
    }
    if irregular.is_empty() {
        g.note("No storey has more than 75 % of its lateral strength on one side of the centre of mass.");
    } else {
        g.note(format!(
            "Type 1 torsional irregularity by the strength criterion at storey {} (Table 12.3-1): accidental torsion is included in design in SDC C–F and amplified by Ax (12.8.4.2.1, 12.8.4.3), 100 % + 30 % is required in SDC D–F (12.5.4), and 12.8.1.3 does not apply.",
            irregular.join(", ")
        ));
    }
    Ok(!irregular.is_empty())
}

/// The approximate period of a direction by 12.8.2.1, recorded in `tr`.
/// `Err` where the chosen formula does not apply or lacks inputs.
fn approximate(p: &Asce7Elf, storeys: &Storeys, d: Direction, hn: f64, tr: &mut TraceSection) -> Result<f64, String> {
    let n = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    match p.system {
        Asce7PeriodSystem::StoreyCount => {
            let count = storeys.storeys.len();
            let mean = hn / count.max(1) as f64;
            if count > 12 {
                return Err(format!("Ta = 0.1N (12.8-9) is for structures of at most 12 storeys above the base; this one has {count}."));
            }
            if mean < 3.0 - 1e-9 {
                return Err(format!("Ta = 0.1N (12.8-9) needs an average storey height of at least 10 ft (3 m in the SI text); this one has {mean:.3} m."));
            }
            tr.note("12.8.2.1: Ta = 0.1N is permitted for structures not exceeding 12 storeys above the base whose seismic force-resisting systems consist entirely of concrete or steel moment-resisting frames, with an average storey height of at least 10 ft. The storeys and their height are checked; the frame system is the user's statement.");
            tr.value("12.8.2.1", "Average storey height (at least 10 ft)", "hn/N", "{hn}/{N}", &[("hn", hn, l), ("N", count as f64, n)], mean, l);
            Ok(tr.value("12.8-9", "Approximate fundamental period", "Ta", "0.1·{N}", &[("N", count as f64, n)], 0.1 * count as f64, TraceUnit::Time))
        }
        Asce7PeriodSystem::ShearWalls => {
            let ab = p.walls.base_area;
            let walls: Vec<_> = p.walls.walls.iter().filter(|w| w.direction == d.index()).collect();
            if !(ab > 0.0) || walls.is_empty() || walls.iter().any(|w| !(w.area > 0.0 && w.length > 0.0)) {
                return Err(format!(
                    "Direction {}: give the base area AB and the shear walls effective in this direction (web area Ai and length Di, both positive) for Cw (12.8-11).",
                    d.label()
                ));
            }
            if hn > tables::SHEAR_WALL_HEIGHT_LIMIT + 1e-9 {
                return Err(format!("Ta = Cq·hn/√Cw (12.8-10) is for shear wall structures not over 120 ft (36.6 m); hn = {hn:.2} m."));
            }
            tr.input("12.8.2.1", "Area of the base of the structure", "AB", ab, TraceUnit::Area);
            let mut parts = Vec::new();
            for (k, w) in walls.iter().enumerate() {
                let i = k + 1;
                tr.value(
                    "12.8-11",
                    &format!("Wall {i}: Ai/[1 + 0.83·(hn/Di)²]"),
                    &format!("c{i}"),
                    "{Ai}/[1 + 0.83·({hn}/{Di})²]",
                    &[("Ai", w.area, TraceUnit::Area), ("hn", hn, l), ("Di", w.length, l)],
                    w.area / (1.0 + 0.83 * (hn / w.length).powi(2)),
                    TraceUnit::Area,
                );
                parts.push((w.area, w.length));
            }
            let cw = tr.value("12.8-11", "Shear wall coefficient", "Cw", "(100/{AB})·Σ ci", &[("AB", ab, TraceUnit::Area)], tables::shear_wall_coefficient(hn, ab, &parts), n);
            Ok(tr.value(
                "12.8-10",
                "Approximate fundamental period (Cq = 0.0019 for hn in ft)",
                "Ta",
                "0.0019·{hn[ft]}/√{Cw}",
                &[("hn[ft]", hn / tables::FOOT, n), ("Cw", cw, n)],
                tables::shear_wall_period(hn, cw),
                TraceUnit::Time,
            ))
        }
        system => {
            let (ct_ft, x, ct_m) = tables::period_coefficients(system);
            tr.note(format!("Table 12.8-2, {}: Ct = {ct_ft:.4} for hn in ft ({ct_m:.4} for hn in m), x = {x}", tables::system_label(system)));
            Ok(tr.value(
                "12.8-8",
                "Approximate fundamental period",
                "Ta",
                "{Ct}·{hn[ft]}^{x}",
                &[("Ct", ct_ft, n), ("hn[ft]", hn / tables::FOOT, n), ("x", x, n)],
                approximate_period(system, hn),
                TraceUnit::Time,
            ))
        }
    }
}

/// SDS for Cs under 12.8.1.3: 1.0, but not less than 70 % of SDS (and not
/// more than SDS).
pub fn capped_sds(sds: f64) -> f64 {
    sds.min(1.0_f64.max(0.7 * sds))
}

/// The SDS used for Cs: the given value, or with 12.8.1.3 the capped one
/// after checking the conditions the model shows (storeys, ρ, risk
/// category; the period is checked per direction).
fn capped_sds_traced(p: &Asce7Elf, storeys: &Storeys, irregular: bool, g: &mut TraceSection) -> Result<f64, String> {
    if !p.sds_cap {
        return Ok(p.sds);
    }
    let count = storeys.storeys.len();
    let mut fails = Vec::new();
    if count > 5 {
        fails.push(format!("the structure has {count} storeys above the base (at most five)"));
    }
    if (p.rho - 1.0).abs() > 1e-9 {
        fails.push(format!("ρ = {} (must be 1.0)", p.rho));
    }
    if !matches!(p.risk, RiskCategory::I | RiskCategory::II) {
        fails.push(format!("risk category {} (I or II only)", p.risk.label()));
    }
    if p.r < 3.0 {
        fails.push(format!("R = {} (must be 3 or greater, a 7-22 addition)", p.r));
    }
    if irregular {
        fails.push("a Type 1 torsional irregularity by the 75 % strength criterion (no irregularity of 12.3.2 is allowed)".to_string());
    }
    if !fails.is_empty() {
        return Err(format!("The capped SDS of 12.8.1.3 does not apply: {}.", fails.join("; ")));
    }
    g.note(CAP_NOTE);
    Ok(g.value("12.8.1.3", "SDS used for Cs (capped)", "SDS,Cs", "min({SDS}, max(1.0, 0.7·{SDS}))", &[("SDS", p.sds, TraceUnit::Acceleration)], capped_sds(p.sds), TraceUnit::Acceleration))
}

/// What 12.8.1.3 requires, for the trace.
const CAP_NOTE: &str = "12.8.1.3: Cs may use SDS = 1.0, but not less than 70 % of SDS, where all of these hold: no irregularity (12.3.2); at most five storeys above the lower of the base or grade plane (mezzanines count); T ≤ 0.5 s; ρ may be taken as 1.0 (12.3.4.2); site class not E or F; risk category I or II; R ≥ 3. Storeys, ρ = 1.0, risk category, R and T are checked; regularity, the grade plane, the 12.3.4.2 conditions and the site class are the user's statement.";

/// Whether the governing equation of Cs is the minimum to which ASCE 7-22
/// 12.9.1.4.2 ties the scaling of drifts of a modal response spectrum
/// analysis ("where Cs is determined in accordance with Eq. 12.8-7", the
/// 0.5·S1/(R/Ie) bound where S1 ≥ 0.6 g; Eq. 12.8-6 in ASCE 7-16).
pub fn is_minimum(governing: &str) -> bool {
    governing == "12.8-7"
}

/// What 12.8.4.2.1 and 12.5 ask of a structure in seismic design category `sdc`.
pub fn torsion_rule(sdc: char) -> String {
    let design = match sdc {
        'A' => "SDC A: Chapter 12 seismic forces do not apply (11.7)".to_string(),
        'B' => "SDC B: accidental torsion is applied to find whether a horizontal irregularity exists, and included in design only with a Type 1 torsional irregularity with TIR > 1.4 (12.8.4.2.1); 100 % + 30 % is permitted, not required (12.5.2)".to_string(),
        'C' => "SDC C: accidental torsion is applied to find irregularities and included in design with a Type 1 torsional irregularity (12.8.4.2.1), then amplified by Ax (12.8.4.3); 100 % + 30 % (12.5.1.2) is required with a Type 5 irregularity (12.5.3)".to_string(),
        _ => format!("SDC {sdc}: accidental torsion is applied to find irregularities and included in design with a Type 1 torsional irregularity (12.8.4.2.1), then amplified by Ax (12.8.4.3); 100 % + 30 % (12.5.1.2) is required with a Type 1 or Type 5 irregularity, for columns or walls of intersecting systems with seismic axial load over 20 % of the axial design strength, and cantilever column systems (12.5.4)"),
    };
    format!("{design}. Generating the torsion always is on the safe side.")
}

/// General inputs and the period basis (one trace section) and the forces
/// per direction. `ax` holds Ax per storey and direction (12.8.4.3), or
/// is empty.
pub fn compute(
    p: &Asce7Elf,
    storeys: &Storeys,
    directions: &[Direction],
    ratio: f64,
    ax: &[[f64; 2]],
    results: Option<&AnalysisResults>,
) -> Result<(TraceSection, Vec<DirectionResult>), String> {
    let mut g = TraceSection::new("ASCE 7-22 equivalent lateral force procedure: parameters");
    let a = TraceUnit::Acceleration;
    let n = TraceUnit::Dimensionless;
    g.input("11.4", "Design spectral acceleration, short periods", "SDS", p.sds, a);
    g.input("11.4", "Design spectral acceleration, 1 s", "SD1", p.sd1, a);
    g.input("11.4", "Mapped MCE spectral acceleration, 1 s", "S1", p.s1, a);
    g.input("11.4", "Long-period transition period", "TL", p.tl, TraceUnit::Time);
    g.input("Table 12.2-1", "Response modification coefficient", "R", p.r, n);
    g.input("Table 12.2-1", "Deflection amplification factor", "Cd", p.cd, n);
    g.input("Table 12.2-1", "Overstrength factor", "Ω0", p.omega0, n);
    g.input("12.3.4", "Redundancy factor", "ρ", p.rho, n);
    let ie = match p.ie {
        Some(ie) => g.input("11.5.1", "Importance factor (given)", "Ie", ie, n),
        None => {
            let ie = tables::importance_factor(p.risk);
            g.input("Table 1.5-2", &format!("Importance factor, risk category {}", p.risk.label()), "Ie", ie, n)
        }
    };
    let sdc = tables::design_category(p.sds, p.sd1, p.s1, p.risk);
    g.note(format!("Seismic design category {sdc} (Tables 11.6-1 and 11.6-2, risk category {}); for information.", p.risk.label()));
    g.note(torsion_rule(sdc));
    let hn = g.input("11.2", "Structural height (top level above the base)", "hn", storeys.height(), TraceUnit::Length);
    let per_direction = p.system == Asce7PeriodSystem::ShearWalls;
    let ta_common = if per_direction {
        g.note("12.8.2.1: masonry or concrete shear wall structure; Ta = Cq·hn/√Cw (12.8-10) per direction from the walls effective in it.");
        None
    } else {
        Some(approximate(p, storeys, Direction::X, hn, &mut g)?)
    };
    let cu = g.value("Table 12.8-1", "Coefficient for upper limit on calculated period", "Cu", "Cu({SD1})", &[("SD1", p.sd1, a)], tables::upper_limit_coefficient(p.sd1), n);
    if let Some(ta) = ta_common {
        g.value("12.8.2", "Upper limit on the period", "CuTa", "{Cu}·{Ta}", &[("Cu", cu, n), ("Ta", ta, TraceUnit::Time)], cu * ta, TraceUnit::Time);
    }
    let irregular = strength_traced(p, storeys, &mut g)?;
    let sds_cs = capped_sds_traced(p, storeys, irregular, &mut g)?;
    if let CsMethod::MultiPeriod(s) = &p.cs_method {
        check_spectrum(s)?;
        g.note(format!(
            "12.8.1.1 Method 1: Cs = Sa/(R/Ie) (12.8-2), Sa from the multi-period design response spectrum (11.4.5.1) or a site-specific one (Chapter 21) at the period T; where T is less than the period at which Sa is largest, the largest Sa. 12.8-4 and 12.8-5 limit Eq. 12.8-3 (Method 2) only; the lower bounds 12.8-6 and 12.8-7 apply to both methods. Method 1 is not permitted where Exception 2 of 11.4.5 applies (multi-period values not available from the USGS Seismic Design Geodatabase): the spectrum's source is your statement. {} points given{}.",
            s.points.len(),
            if s.mcer { " as MCER values: Sa = 2/3 of them (11.4.5.1 item 1)" } else { " as design values Sa" }
        ));
        if p.sds_cap {
            g.note("12.8.1.3 with Method 1: the text permits Cs to be calculated with SDS = 1.0 (not less than 70 % of SDS); Eq. 12.8-2 contains no SDS, so Sa is not reduced; the capped SDS enters the lower bound 12.8-6 only.");
        }
    }

    let mut out = Vec::new();
    for &d in directions {
        let dl = d.label();
        let mut tr = TraceSection::new(format!("ASCE 7-22 equivalent lateral forces, direction {dl}"));
        let ta = match ta_common {
            Some(t) => t,
            None => {
                let t = approximate(p, storeys, d, hn, &mut tr)?;
                tr.value("12.8.2", "Upper limit on the period", "CuTa", "{Cu}·{Ta}", &[("Cu", cu, n), ("Ta", t, TraceUnit::Time)], cu * t, TraceUnit::Time);
                t
            }
        };
        let calculated = match p.period {
            PeriodSource::Approximate => None,
            PeriodSource::User { tx, ty } => {
                let t = if d == Direction::X { tx } else { ty };
                Some(tr.input("12.8.2", "Calculated period (given)", "Tc", t, TraceUnit::Time))
            }
            PeriodSource::Modal { case } => match results.and_then(|r| governing_mode(r, case, d)) {
                Some(m) => {
                    tr.note(format!("Mode {} has the largest effective mass in {dl} ({:.1} %).", m.mode, 100.0 * m.mass_ratio));
                    Some(tr.input("12.8.2", "Calculated period (modal analysis)", "Tc", m.period, TraceUnit::Time))
                }
                None => {
                    tr.note("No modal results for the chosen modal case: run the analysis first. The approximate period is used.");
                    None
                }
            },
        };
        let (t, why) = period_used(ta, cu, calculated);
        tr.note(format!("12.8.2: {why}."));
        let t = tr.input("12.8.2", "Fundamental period used", "T", t, TraceUnit::Time);
        if p.sds_cap && t > 0.5 + 1e-12 {
            return Err(format!("The capped SDS of 12.8.1.3 needs T ≤ 0.5 s; direction {dl} has T = {t:.3} s."));
        }
        let sds = sds_cs;
        let two = response_coefficient(sds, p.sd1, p.s1, p.tl, p.r, ie, t);
        let c = match &p.cs_method {
            CsMethod::TwoPeriod => two,
            CsMethod::MultiPeriod(s) => {
                let m = multi_period_sa(s, t, p.tl)?;
                let tt = TraceUnit::Time;
                if s.mcer {
                    tr.value("11.4.5.1", "Design spectral acceleration at T (2/3 of the MCER spectrum, interpolated)", "Sa(T)", "2/3·SaM({T})", &[("T", t, tt)], m.at_t, a);
                } else {
                    tr.value("11.4.5.1", "Design spectral acceleration at T (interpolated)", "Sa(T)", "Sa({T})", &[("T", t, tt)], m.at_t, a);
                }
                tr.input("11.4.5.1", "Largest Sa of the spectrum", "Sa,max", m.peak, a);
                tr.input("11.4.5.1", "Period of the largest Sa", "TSa,max", m.t_peak, tt);
                if t < m.t_peak {
                    tr.note(format!("12.8.1.1: T = {t:.3} s is less than the period at which Sa is largest ({:.3} s): the largest Sa is used.", m.t_peak));
                }
                let sa = tr.input("12.8.1.1", "Sa used", "Sa", m.used, a);
                let c = response_coefficient_method1(sa, sds, p.s1, p.r, ie);
                tr.value("12.8-2", "Seismic response coefficient, Method 1", "Cs,1", "{Sa}/({R}/{Ie})", &[("Sa", sa, a), ("R", p.r, n), ("Ie", ie, n)], c.short_period, n);
                tr.value("12.8-6", "Lower limit (not less than 0.01)", "Cs,min", "0.044·{SDS}·{Ie}", &[("SDS", sds, a), ("Ie", ie, n)], c.lower, n);
                if p.s1 >= 0.6 {
                    tr.value("12.8-7", "Lower limit where S1 ≥ 0.6 g", "Cs,min,S1", "0.5·{S1}/({R}/{Ie})", &[("S1", p.s1, a), ("R", p.r, n), ("Ie", ie, n)], c.lower_s1, n);
                }
                tr.note(format!(
                    "Method 1: Eq. {} governs (no upper limit). For comparison, Method 2 (12.8-3 with 12.8-4/12.8-5 and the same lower bounds) would give Cs = {:.5}, governed by Eq. {}.",
                    c.governing, two.cs, two.governing
                ));
                c
            }
        };
        let ri = [("SDS", sds, a), ("R", p.r, n), ("Ie", ie, n)];
        if p.cs_method.is_two_period() {
            tr.value("12.8-3", "Seismic response coefficient", "Cs,2", "{SDS}/({R}/{Ie})", &ri, c.short_period, n);
            if t <= p.tl {
                tr.value("12.8-4", "Upper limit (T ≤ TL)", "Cs,max", "{SD1}/({T}·{R}/{Ie})", &[("SD1", p.sd1, a), ("T", t, TraceUnit::Time), ("R", p.r, n), ("Ie", ie, n)], c.upper, n);
            } else {
                tr.value(
                    "12.8-5",
                    "Upper limit (T > TL)",
                    "Cs,max",
                    "{SD1}·{TL}/({T}²·{R}/{Ie})",
                    &[("SD1", p.sd1, a), ("TL", p.tl, TraceUnit::Time), ("T", t, TraceUnit::Time), ("R", p.r, n), ("Ie", ie, n)],
                    c.upper,
                    n,
                );
            }
            tr.value("12.8-6", "Lower limit (not less than 0.01)", "Cs,min", "0.044·{SDS}·{Ie}", &[("SDS", sds, a), ("Ie", ie, n)], c.lower, n);
            if p.s1 >= 0.6 {
                tr.value("12.8-7", "Lower limit where S1 ≥ 0.6 g", "Cs,min,S1", "0.5·{S1}/({R}/{Ie})", &[("S1", p.s1, a), ("R", p.r, n), ("Ie", ie, n)], c.lower_s1, n);
            }
            tr.note(format!("Eq. {} governs.", c.governing));
        }
        let cs = tr.input("12.8.1.1", "Seismic response coefficient", "Cs", c.cs, n);
        let w = storeys.mass(d) * keystone_core::GRAVITY;
        tr.value("12.7.2", "Effective seismic weight (mass source × g)", "W", "Σ{wx}", &[("wx", w, TraceUnit::Force)], w, TraceUnit::Force);
        let v = tr.value("12.8-1", "Seismic base shear", "V", "{Cs}·{W}", &[("Cs", cs, n), ("W", w, TraceUnit::Force)], cs * w, TraceUnit::Force);
        let k = tr.value("12.8.3", "Distribution exponent (1 for T ≤ 0.5 s, 2 for T ≥ 2.5 s, linear between)", "k", "k({T})", &[("T", t, TraceUnit::Time)], distribution::asce_exponent(t), n);
        let shape: Vec<f64> = storeys.storeys.iter().map(|s| s.height.powf(k)).collect();
        tr.note("Fx = Cvx·V with Cvx = wx·hx^k / Σ wi·hi^k (12.8-12, 12.8-13); s = hx^k below.");
        let amp: Vec<f64> = ax.iter().map(|a| a[d.index()]).collect();
        let amp = (ratio > 0.0 && amp.len() == storeys.storeys.len()).then_some(amp);
        let (forces, overturning) = storey_forces(storeys, d, &shape, v, ratio, amp.as_deref(), ("12.8-12", "12.8.4.2"), &mut tr);
        if ratio > 0.0 {
            tr.note(format!("Accidental torsion: centre of mass displaced ±{:.0} % of the plan dimension perpendicular to {dl} (12.8.4.2).", ratio * 100.0));
        }
        out.push(DirectionResult { direction: d, period: t, coefficient: cs, weight: w, base_shear: v, exponent: Some(k), forces, overturning, trace: tr, governing: c.governing, minimum: is_minimum(c.governing) });
    }
    Ok((g, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cs_limits_each_govern() {
        // 12.8-3 governs at short periods.
        let c = response_coefficient(1.0, 0.6, 0.5, 8.0, 6.5, 1.25, 0.22);
        assert_eq!(c.governing, "12.8-3");
        assert!((c.cs - 1.0 / 5.2).abs() < 1e-12);
        // 12.8-4 governs at moderate periods.
        let c = response_coefficient(1.0, 0.6, 0.5, 8.0, 8.0, 1.0, 1.5);
        assert_eq!(c.governing, "12.8-4");
        assert!((c.cs - 0.6 / (1.5 * 8.0)).abs() < 1e-12);
        // 12.8-5 beyond TL.
        let c = response_coefficient(1.0, 0.6, 0.5, 4.0, 8.0, 1.0, 5.0);
        assert!((c.upper - 0.6 * 4.0 / (25.0 * 8.0)).abs() < 1e-12);
        // ... where the 0.044·SDS·Ie floor governs instead.
        assert_eq!(c.governing, "12.8-6");
        assert!((c.cs - 0.044).abs() < 1e-12);
        // 0.01 absolute floor.
        let c = response_coefficient(0.1, 0.05, 0.04, 8.0, 8.0, 1.0, 3.0);
        assert!((c.lower - 0.01).abs() < 1e-12 && (c.cs - 0.01).abs() < 1e-12);
        // 12.8-7 where S1 ≥ 0.6 g.
        let c = response_coefficient(1.5, 1.2, 1.4, 8.0, 8.0, 1.0, 4.0);
        assert_eq!(c.governing, "12.8-7");
        assert!((c.cs - 0.5 * 1.4 / 8.0).abs() < 1e-12);
        // ... but not for S1 just below 0.6 g.
        let c = response_coefficient(1.5, 1.2, 0.59, 8.0, 8.0, 1.0, 4.0);
        assert_eq!(c.lower_s1, 0.0);
    }

    #[test]
    fn period_bounds() {
        assert_eq!(period_used(1.0, 1.4, None).0, 1.0);
        assert!((period_used(1.0, 1.4, Some(2.0)).0 - 1.4).abs() < 1e-12);
        assert_eq!(period_used(1.0, 1.4, Some(1.2)).0, 1.2);
        assert_eq!(period_used(1.0, 1.4, Some(0.8)).0, 1.0);
    }

    #[test]
    fn approximate_period_table_12_8_2() {
        use keystone_core::seismic::Asce7PeriodSystem as S;
        // FEMA P-2192-V1 8.3.3.1: steel moment frame, hn = 67.5 ft: Ta = 0.028·67.5^0.8 = 0.81 s.
        assert!((approximate_period(S::SteelMomentFrame, 67.5 * 0.3048) - 0.81).abs() < 0.005);
        // FEMA P-2192-V1 7.4.1: all other systems, hn = 25 ft: Ta = 0.02·25^0.75 = 0.22 s.
        assert!((approximate_period(S::Other, 25.0 * 0.3048) - 0.2236).abs() < 1e-3);
        // Concrete moment frame, hn = 100 ft: 0.016·100^0.9 = 1.010 s.
        assert!((approximate_period(S::ConcreteMomentFrame, 30.48) - 0.016 * 100f64.powf(0.9)).abs() < 1e-12);
        assert!((approximate_period(S::SteelEbfBrbf, 30.48) - 0.03 * 100f64.powf(0.75)).abs() < 1e-12);
    }
}
