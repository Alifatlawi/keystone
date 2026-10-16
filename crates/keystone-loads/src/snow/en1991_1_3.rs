//! EN 1991-1-3:2003 (+AC:2009, +A1:2015) snow loads on roofs, persistent and
//! transient design situations: s = μi·Ce·Ct·sk (5.2(3)a, Eq. 5.1). The
//! load acts vertically on the horizontal projection of the roof (5.2(4)).
//!
//! Shape coefficients, Table 5.2 as amended by A1:2015 (5.3.1(3)); with the
//! recommended μ1(0°) = 0.8 the values equal the 2003 table, only the names
//! and figure numbers moved:
//! * μ1(α) for monopitch (and flat) roofs: μ1(0°) for 0° ≤ α ≤ 30°,
//!   μ1(0°)·(60° − α)/30° for 30° < α < 60°, 0 for α ≥ 60°; μ1(0°) is a
//!   nationally determined parameter (recommended 0.8, at least 0.8);
//! * μ2(α) for pitched (duopitch) roofs: 0.8, 0.8·(60° − α)/30°, 0;
//! * not below 0.8 where snow fences, other obstructions or a parapet at the
//!   lower edge keep the snow from sliding off (5.3.2(2), 5.3.3(2)).
//!
//! Arrangements:
//! * monopitch roofs (5.3.2, Figure 5.1): one arrangement for undrifted and
//!   drifted snow (5.3.2(3));
//! * pitched roofs (5.3.3, Figure 5.2): case (i) undrifted μ2(α1), μ2(α2);
//!   cases (ii) and (iii) drifted with 0.5·μ2 on one slope (5.3.3(4));
//! * roofs abutting taller construction works (5.3.6, Figure 5.6): drift at
//!   the step, μ2 = μs + μw at the wall falling linearly to μ1 = 0.8 at ls,
//!   μw = (b1 + b2)/2h ≤ γh/sk with γ = 2 kN/m³ within the recommended
//!   0.8 ≤ μw ≤ 4, ls = 2h within the recommended 5 m ≤ ls ≤ 15 m,
//!   truncated at the end of a lower roof shorter than ls (NOTE 3). The lower
//!   roof is flat; μs (sliding from an upper roof steeper than 15°) is an input.
//!
//! sk is the National Annex value for the site (Annex C maps are not built
//! in); Ce and Ct are inputs with the recommended values offered.
//! Exceptional snow loads and exceptional drifts (Annexes A, B) are not
//! generated.

use super::profile::{Piece, Profile};
use super::roof::{RoofGeometry, Shape};
use super::{SnowPattern, TraceSection, TraceUnit};
use keystone_core::snow::{En1991Snow, RoofStep, SnowRoof};

/// μ1(α) of Table 5.2 (A1:2015) for monopitch roofs, with the NDP μ1(0°).
pub fn mu1(alpha: f64, mu1_0: f64) -> f64 {
    if alpha <= 30.0 {
        mu1_0
    } else if alpha < 60.0 {
        mu1_0 * (60.0 - alpha) / 30.0
    } else {
        0.0
    }
}

/// μ2(α) of Table 5.2 (A1:2015) for pitched roofs (μ1 of the 2003 table).
pub fn mu2(alpha: f64) -> f64 {
    mu1(alpha, 0.8)
}

/// Unit weight of snow for drifts at a step (5.3.6(1), "may be taken as").
pub const GAMMA_DRIFT: f64 = 2.0e3;

/// The recommended exposure coefficients of Table 5.1 with their topography.
pub const EXPOSURE: [(&str, f64, &str); 3] = [
    ("Windswept", 0.8, "flat unobstructed areas exposed on all sides without, or little shelter afforded by terrain, higher construction works or trees"),
    ("Normal", 1.0, "areas where there is no significant removal of snow by wind on construction work, because of terrain, other construction works or trees"),
    ("Sheltered", 1.2, "areas in which the construction work being considered is considerably lower than the surrounding terrain or surrounded by high trees and/or surrounded by higher construction works"),
];

/// Drift at a step (5.3.6): μw, ls and μ2 at the wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepDrift {
    pub mu_w: f64,
    pub ls: f64,
    pub mu2: f64,
}

/// μw, ls and μ2 = μs + μw of 5.3.6 with the recommended limits.
pub fn step_drift(step: &RoofStep, b2: f64, sk: f64, tr: &mut TraceSection) -> StepDrift {
    let d = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let h = tr.input("5.3.6", "Height difference to the taller part", "h", step.h, l);
    let b1 = tr.input("5.3.6", "Width of the upper roof", "b1", step.b1, l);
    let b2 = tr.input("5.3.6", "Width of the lower roof", "b2", b2, l);
    let raw = tr.value("5.3.6(1), Eq. 5.8", "Shape coefficient due to wind drift", "μw", "({b1} + {b2})/(2·{h})", &[("b1", b1, l), ("b2", b2, l), ("h", h, l)], (b1 + b2) / (2.0 * h), d);
    let cap = tr.value("5.3.6(1), Eq. 5.8", "Upper bound of μw", "γh/sk", "{γ}·{h}/{sk}", &[("γ", GAMMA_DRIFT, TraceUnit::Pressure), ("h", h, l), ("sk", sk, TraceUnit::Pressure)], GAMMA_DRIFT * h / sk, d);
    let mut mu_w = raw.min(cap);
    let limited = mu_w.clamp(0.8, 4.0);
    if limited != mu_w {
        tr.note("μw kept within the recommended range 0.8 ≤ μw ≤ 4 (5.3.6(1) NOTE 1).");
        mu_w = limited;
    }
    tr.value("5.3.6(1)", "Shape coefficient due to wind drift, used", "μw", "min({μw}, {γh/sk}) in 0.8…4", &[("μw", raw, d), ("γh/sk", cap, d)], mu_w, d);
    let ls_raw = 2.0 * h;
    let ls = ls_raw.clamp(5.0, 15.0);
    tr.value("5.3.6(1), Eq. 5.9", "Drift length", "ls", "2·{h}, within 5…15 m (NOTE 2)", &[("h", h, l)], ls, l);
    let mu_s = tr.input("5.3.6(1)", "Shape coefficient due to sliding from the upper roof (input; 0 for α ≤ 15°)", "μs", step.mu_s, d);
    let mu2 = tr.value("5.3.6(1), Eq. 5.7", "Shape coefficient at the step", "μ2", "{μs} + {μw}", &[("μs", mu_s, d), ("μw", mu_w, d)], mu_s + mu_w, d);
    if b2 < ls {
        tr.note("b2 < ls: the coefficient at the end of the lower roof is interpolated between μ2 and μ1 and the drift truncated there (5.3.6 NOTE 3).");
    }
    StepDrift { mu_w, ls, mu2 }
}

/// Parameters, per-roof traces and the patterns (load arrangements).
pub fn compute(p: &En1991Snow, roofs: &[(&SnowRoof, &RoofGeometry)]) -> Result<(TraceSection, Vec<TraceSection>, Vec<SnowPattern>), String> {
    if p.mu1_0 < 0.8 {
        return Err("μ1(0°) must be at least 0.8 (Table 5.2 as amended by A1:2015).".into());
    }
    let mut par = TraceSection::new("EN 1991-1-3 parameters");
    let d = TraceUnit::Dimensionless;
    let sk = par.input("4.1 / National Annex", "Characteristic ground snow load", "sk", p.sk, TraceUnit::Pressure);
    let ce = par.input("5.2(7), Table 5.1", "Exposure coefficient", "Ce", p.ce, d);
    let ct = par.input("5.2(8)", "Thermal coefficient", "Ct", p.ct, d);
    let mu1_0 = par.input("Table 5.2 NOTE (A1)", "Shape coefficient of a monopitch roof at 0°", "μ1(0°)", p.mu1_0, d);
    par.note(format!(
        "Site for the combination factors (EN 1990 Table A1.1, EN 1991-1-3 Table 4.1): {}.",
        match p.site() {
            keystone_core::SnowSite::High => "altitude above 1000 m or Finland, Iceland, Norway, Sweden (ψ0 = 0.70, ψ1 = 0.50, ψ2 = 0.20)",
            keystone_core::SnowSite::Low => "altitude 1000 m or less (ψ0 = 0.50, ψ1 = 0.20, ψ2 = 0)",
        }
    ));
    par.note("Persistent and transient design situations; exceptional snow loads and exceptional drifts (Annexes A, B) are not generated.");
    let base = ce * ct * sk;

    struct RoofCoefs {
        mu: Vec<f64>,
        /// Drift at a step: (pieces of the drifted profile).
        step: Option<Vec<Piece>>,
    }
    let mut traces = Vec::new();
    let mut coefs = Vec::new();
    for (roof, g) in roofs {
        let mut tr = TraceSection::new(format!("Roof {}: {}", roof.name, g.shape.label().to_lowercase()));
        let pitched = g.shape == Shape::Duopitch;
        let (name, clause) = if pitched { ("μ2", "5.3.3, Table 5.2") } else { ("μ1", "5.3.2, Table 5.2") };
        let mut mu = Vec::new();
        for (k, s) in g.sides.iter().enumerate() {
            let sym = if g.sides.len() > 1 { format!("α{}", k + 1) } else { "α".into() };
            let a = tr.input("", &format!("Pitch, {}", s.name), &sym, s.pitch, d);
            let msym = format!("{name}({sym})");
            let top = if pitched { 0.8 } else { mu1_0 };
            let m = if a <= 30.0 {
                tr.value(clause, "Snow load shape coefficient (0° ≤ α ≤ 30°)", &msym, if pitched { "0.8" } else { "{μ1(0°)}" }, &[("μ1(0°)", mu1_0, d)], top, d)
            } else if a < 60.0 {
                let expr = if pitched { "0.8·(60 − {α})/30" } else { "{μ1(0°)}·(60 − {α})/30" };
                tr.value(clause, "Snow load shape coefficient (30° < α < 60°)", &msym, expr, &[("μ1(0°)", mu1_0, d), ("α", a, d)], top * (60.0 - a) / 30.0, d)
            } else {
                tr.value(clause, "Snow load shape coefficient (α ≥ 60°)", &msym, "0", &[], 0.0, d)
            };
            let m = if roof.obstructed && m < 0.8 {
                tr.note("Snow fences, other obstructions or a parapet at the lower edge: the coefficient is not reduced below 0.8 (5.3.2(2), 5.3.3(2)).");
                tr.value(if pitched { "5.3.3(2)" } else { "5.3.2(2)" }, "Shape coefficient, snow kept from sliding", &msym, "0.8", &[], 0.8, d)
            } else {
                m
            };
            tr.value("5.2(3), Eq. 5.1", &format!("Roof snow load, {}", s.name), &format!("s({sym})"), &format!("{{{name}}}·{{Ce}}·{{Ct}}·{{sk}}"), &[
                (name, m, d),
                ("Ce", ce, d),
                ("Ct", ct, d),
                ("sk", sk, TraceUnit::Pressure),
            ], m * base, TraceUnit::Pressure);
            mu.push(m);
        }
        if pitched {
            tr.note("Drifted cases (ii) and (iii): 0.5·μ2 on one slope and μ2 on the other (5.3.3(4), Figure 5.2).");
        } else {
            tr.note("Monopitch and flat roofs: the same arrangement for undrifted and drifted snow (5.3.2(3), Figure 5.1).");
        }
        let step = match &roof.step {
            None => None,
            Some(st) => {
                if g.shape != Shape::Flat {
                    return Err(format!("roof '{}': the drift at a taller part (5.3.6) needs a flat lower roof", roof.name));
                }
                if !(st.h > 0.0 && st.b1 >= 0.0 && st.mu_s >= 0.0) {
                    return Err(format!("roof '{}': the step needs h > 0, b1 ≥ 0 and μs ≥ 0", roof.name));
                }
                let b2 = g.u[1] - g.u[0];
                let dr = step_drift(st, b2, sk, &mut tr);
                let mu1_step = 0.8;
                tr.value("5.3.6(1), Eq. 5.6", "Shape coefficient of the lower roof", "μ1", "0.8", &[], mu1_step, d);
                // Distance x from the wall; μ falls linearly from μ2 to μ1 over ls.
                let mu_at = |x: f64| if x >= dr.ls { mu1_step } else { dr.mu2 + (mu1_step - dr.mu2) * x / dr.ls };
                let (wall, dir) = if st.at_end { (g.u[1], -1.0) } else { (g.u[0], 1.0) };
                let reach = dr.ls.min(b2);
                let u_of = |x: f64| wall + dir * x;
                let mut pieces = Vec::new();
                let (m0, m1) = (mu_at(0.0), mu_at(reach));
                let (ua, ub) = (u_of(0.0), u_of(reach));
                let drift = |ua: f64, ub: f64, ma: f64, mb: f64| Piece {
                    u: [ua, ub],
                    q: [ma * base, mb * base],
                    coef: [ma, mb],
                    what: "(μs + μw to μ1)·Ce·Ct·sk".into(),
                    clause: "5.3.6, Fig. 5.6 (ii)".into(),
                };
                if ua <= ub { pieces.push(drift(ua, ub, m0, m1)) } else { pieces.push(drift(ub, ua, m1, m0)) }
                if reach < b2 {
                    let (a, b) = if st.at_end { (g.u[0], u_of(reach)) } else { (u_of(reach), g.u[1]) };
                    pieces.push(Piece::uniform([a, b], mu1_step * base, mu1_step, "μ1·Ce·Ct·sk", "5.3.6, Fig. 5.6 (ii)"));
                }
                tr.note(format!(
                    "Drifted arrangement at the taller part ({} edge): μ = {:.3} at the wall, {:.3} at {:.3} m.",
                    if st.at_end { format!("+{}", g.axis.u_name()) } else { format!("−{}", g.axis.u_name()) },
                    m0,
                    m1,
                    reach
                ));
                Some(pieces)
            }
        };
        traces.push(tr);
        coefs.push(RoofCoefs { mu, step });
    }

    // Arrangements: (i) everywhere, then the drifted cases roof by roof.
    let side_piece = |g: &RoofGeometry, k: usize, mu: f64, factor: f64, what: &str, clause: &str| {
        let s = &g.sides[k];
        Piece::uniform(s.u, factor * mu * base, factor * mu, what.to_string(), clause.to_string())
    };
    let undrifted = |r: usize| {
        let g = roofs[r].1;
        let (what, clause) = if g.shape == Shape::Duopitch { ("μ2·Ce·Ct·sk", "5.3.3, Fig. 5.2 (i)") } else { ("μ1·Ce·Ct·sk", "5.3.2, Fig. 5.1") };
        Profile::new((0..g.sides.len()).map(|k| side_piece(g, k, coefs[r].mu[k], 1.0, what, clause)).collect())
    };
    let mut patterns = vec![SnowPattern {
        suffix: String::new(),
        title: "Undrifted".into(),
        clause: "5.3.2 / 5.3.3 case (i)".into(),
        profiles: (0..roofs.len()).map(undrifted).collect(),
    }];
    let named = roofs.len() > 1;
    let tag = |roof: &SnowRoof, case: &str| if named { format!("-{}-{case}", roof.name) } else { format!("-{case}") };
    let of_roof = |roof: &SnowRoof| if named { format!(", roof {}", roof.name) } else { String::new() };
    for (r, (roof, g)) in roofs.iter().enumerate() {
        if g.shape == Shape::Duopitch {
            for (case, half) in [("ii", 0usize), ("iii", 1usize)] {
                let mut profiles: Vec<Profile> = (0..roofs.len()).map(undrifted).collect();
                profiles[r] = Profile::new(
                    (0..2)
                        .map(|k| {
                            let f = if k == half { 0.5 } else { 1.0 };
                            let what = if k == half { "0.5·μ2·Ce·Ct·sk" } else { "μ2·Ce·Ct·sk" };
                            side_piece(g, k, coefs[r].mu[k], f, what, &format!("5.3.3, Fig. 5.2 ({case})"))
                        })
                        .collect(),
                );
                patterns.push(SnowPattern {
                    suffix: tag(roof, case),
                    title: format!("Drifted ({case}){}: half on the {}", of_roof(roof), g.sides[half].name),
                    clause: format!("5.3.3 case ({case})"),
                    profiles,
                });
            }
        }
        if let Some(pieces) = &coefs[r].step {
            let mut profiles: Vec<Profile> = (0..roofs.len()).map(undrifted).collect();
            profiles[r] = Profile::new(pieces.clone());
            patterns.push(SnowPattern {
                suffix: tag(roof, "drift"),
                title: format!("Drifted at the taller part{}", of_roof(roof)),
                clause: "5.3.6 case (ii)".into(),
                profiles,
            });
        }
    }
    Ok((par, traces, patterns))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_5_2() {
        assert_eq!(mu2(0.0), 0.8);
        assert_eq!(mu2(30.0), 0.8);
        assert!((mu2(45.0) - 0.4).abs() < 1e-12);
        assert_eq!(mu2(60.0), 0.0);
        assert_eq!(mu2(70.0), 0.0);
        assert_eq!(mu1(10.0, 1.0), 1.0);
        assert!((mu1(45.0, 1.0) - 0.5).abs() < 1e-12);
    }
}
