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
//! * μ2(α) for pitched (duopitch) roofs and the slopes of multi-span roofs:
//!   0.8, 0.8·(60° − α)/30°, 0;
//! * μ3(ᾱ) at the valleys of multi-span roofs: 0.8 + 0.8·ᾱ/30° up to 30°,
//!   1.6 between 30° and 60° (μ2 of the 2003 table);
//! * μ4 = 0.2 + 10·h/b for cylindrical roofs where the slope β ≤ 60°, 0
//!   where β > 60°, at most the NDP upper value (recommended 2.0) (μ3 of
//!   the 2003 text);
//! * not below 0.8 where snow fences, other obstructions or a parapet at the
//!   lower edge keep the snow from sliding off (5.3.2(2), 5.3.3(2)).
//!
//! Arrangements:
//! * monopitch roofs (5.3.2, Figure 5.1): one arrangement for undrifted and
//!   drifted snow (5.3.2(3));
//! * pitched roofs (5.3.3, Figure 5.2): case (i) undrifted μ2(α1), μ2(α2);
//!   cases (ii) and (iii) drifted with 0.5·μ2 on one slope (5.3.3(4));
//! * multi-span roofs (5.3.4, Figure 5.3 of A1): case (i) μ2 of each
//!   slope; case (ii) every valley drifted, μ3(ᾱ) at the valley (ᾱ the mean
//!   pitch of its two slopes) falling linearly to the load just beyond the
//!   ridge on either side (the figure: μ2 of the outer slope beyond the
//!   ridge), the outer slopes keeping μ2. Valleys with a side steeper than
//!   60° (and the vertical faces of sawtooth roofs) need special
//!   consideration (5.3.4(4), National Annex) and are refused;
//! * cylindrical roofs (5.3.5, Figure 5.5 of A1): case (i) 0.8 over ls,
//!   the plan width where β ≤ 60°; case (ii) triangles 0.5·μ4 and μ4 over
//!   the two halves of ls, peaking at ls/4 and 3ls/4, generated for wind
//!   from either side; only without snow fences (NOTE 2: National Annex);
//! * hipped roofs: case (i) μ2 of each of the four slopes (the slopes of a
//!   pitched roof, 5.3.3); EN 1991-1-3 gives no drifted arrangement for
//!   hipped roofs, none is generated (stated in the trace);
//! * roofs abutting taller construction works (5.3.6, Figure 5.6): drift at
//!   the step, μ2 = μs + μw at the wall falling linearly to μ1 = 0.8 at ls,
//!   μw = (b1 + b2)/2h ≤ γh/sk with γ = 2 kN/m³ within the recommended
//!   0.8 ≤ μw ≤ 4, ls = 2h within the recommended 5 m ≤ ls ≤ 15 m,
//!   truncated at the end of a lower roof shorter than ls (NOTE 3). The lower
//!   roof is flat; μs (sliding from an upper roof steeper than 15°) is an
//!   input; with the upper roof given, 50 % of its adjacent slope's load is
//!   shown as the amount μs has to carry (5.3.6(1)) — how it is spread is
//!   not stated in the code;
//! * drifting at projections and obstructions (6.2, Figure 6.1), local
//!   effects on quasi-horizontal (flat) roofs: μ1 = 0.8, μ2 = γh/sk within
//!   0.8 ≤ μ2 ≤ 2.0, ls = 2h within 5 m ≤ ls ≤ 15 m, γ = 2 kN/m³; one
//!   pattern per parapet (the drift on the roof side) and two per projection
//!   (the drifts at its two faces normal to X, and to Y), each drift
//!   truncated where the roof ends.
//!
//! * snow overhanging the edge of a roof (6.3) and forces on snow guards
//!   (6.4) as line loads in the undrifted arrangement ([`super::edges`]).
//!
//! sk is the National Annex value for the site (Annex C maps are not built
//! in); Ce and Ct are inputs with the recommended values offered.
//! Exceptional snow loads and exceptional drifts (Annexes A, B) are not
//! generated.

use super::profile::{Patch, Piece, Profile};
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

/// μ3(ᾱ) of Table 5.2 (A1:2015) at the valley of a multi-span roof (μ2 of
/// the 2003 table); `None` for ᾱ ≥ 60° (no value given).
pub fn mu3(alpha: f64) -> Option<f64> {
    if alpha <= 30.0 {
        Some(0.8 + 0.8 * alpha / 30.0)
    } else if alpha < 60.0 {
        Some(1.6)
    } else {
        None
    }
}

/// μ4 of a cylindrical roof (5.3.5, Eq. 5.5 as amended by A1:2015) for the
/// rise h and the width b, at most `max`.
pub fn mu4(h: f64, b: f64, max: f64) -> f64 {
    (0.2 + 10.0 * h / b).min(max)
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

/// One drifted arrangement of one roof (the other roofs undrifted).
struct Drifted {
    case: String,
    title: String,
    clause: String,
    profile: Profile,
}

/// Parameters, per-roof traces and the patterns (load arrangements).
pub fn compute(p: &En1991Snow, roofs: &[(&SnowRoof, &RoofGeometry)]) -> Result<(TraceSection, Vec<TraceSection>, Vec<SnowPattern>), String> {
    if p.mu1_0 < 0.8 {
        return Err("μ1(0°) must be at least 0.8 (Table 5.2 as amended by A1:2015).".into());
    }
    let mut par = TraceSection::new("EN 1991-1-3 parameters");
    let d = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let pr = TraceUnit::Pressure;
    let sk = par.input("4.1 / National Annex", "Characteristic ground snow load", "sk", p.sk, pr);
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

    let mut traces = Vec::new();
    let mut undrifted: Vec<Profile> = Vec::new();
    let mut drifted: Vec<Vec<Drifted>> = Vec::new();
    for (r, (roof, g)) in roofs.iter().enumerate() {
        let mut tr = TraceSection::new(format!("Roof {}: {}", roof.name, g.shape.label().to_lowercase()));
        let mut own: Vec<Drifted> = Vec::new();
        // Shape coefficient of each slope.
        let pitched = matches!(g.shape, Shape::Duopitch | Shape::MultiSpan | Shape::Hip);
        let (name, clause) = match g.shape {
            Shape::Duopitch => ("μ2", "5.3.3, Table 5.2"),
            Shape::MultiSpan => ("μ2", "5.3.4, Table 5.2"),
            Shape::Hip => ("μ2", "5.3.3, Table 5.2 (each slope)"),
            _ => ("μ1", "5.3.2, Table 5.2"),
        };
        let slope_mu = |tr: &mut TraceSection, label: &str, sym: &str, alpha: f64, fences: bool| -> f64 {
            let a = tr.input("", &format!("Pitch, {label}"), sym, alpha, d);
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
            let m = if fences && m < 0.8 {
                tr.note("Snow fences, other obstructions or a parapet at the lower edge: the coefficient is not reduced below 0.8 (5.3.2(2), 5.3.3(2)).");
                tr.value(if pitched { "5.3.3(2)" } else { "5.3.2(2)" }, "Shape coefficient, snow kept from sliding", &msym, "0.8", &[], 0.8, d)
            } else {
                m
            };
            tr.value("5.2(3), Eq. 5.1", &format!("Roof snow load, {label}"), &format!("s({sym})"), &format!("{{{name}}}·{{Ce}}·{{Ct}}·{{sk}}"), &[
                (name, m, d),
                ("Ce", ce, d),
                ("Ct", ct, d),
                ("sk", sk, pr),
            ], m * base, pr);
            m
        };
        // Faces with a snow guard keep μ ≥ 0.8 like roofs with snow fences.
        let guarded = if roof.guards.is_empty() { vec![false; g.faces().len()] } else { super::edges::guarded_faces(g, &roof.guards).map_err(|e| format!("roof '{}': {e}", roof.name))? };
        let fences = |k: usize| roof.obstructed || guarded.get(k).copied().unwrap_or(false);
        let side_piece = |k: usize, mu: f64, factor: f64, what: &str, clause: &str| {
            let s = &g.sides[k];
            Piece::uniform(s.u, factor * mu * base, factor * mu, what.to_string(), clause.to_string())
        };
        let mut profile = match g.shape {
            Shape::Flat | Shape::Monopitch | Shape::Duopitch => {
                let mut mu = Vec::new();
                for (k, s) in g.sides.iter().enumerate() {
                    let sym = if g.sides.len() > 1 { format!("α{}", k + 1) } else { "α".into() };
                    mu.push(slope_mu(&mut tr, &s.name, &sym, s.pitch, fences(k)));
                }
                if g.shape == Shape::Duopitch {
                    tr.note("Drifted cases (ii) and (iii): 0.5·μ2 on one slope and μ2 on the other (5.3.3(4), Figure 5.2).");
                    for (case, half) in [("ii", 0usize), ("iii", 1usize)] {
                        let pieces = (0..2)
                            .map(|k| {
                                let f = if k == half { 0.5 } else { 1.0 };
                                let what = if k == half { "0.5·μ2·Ce·Ct·sk" } else { "μ2·Ce·Ct·sk" };
                                side_piece(k, mu[k], f, what, &format!("5.3.3, Fig. 5.2 ({case})"))
                            })
                            .collect();
                        own.push(Drifted { case: case.into(), title: format!("Drifted ({case})#: half on the {}", g.sides[half].name), clause: format!("5.3.3 case ({case})"), profile: Profile::new(pieces) });
                    }
                } else {
                    tr.note("Monopitch and flat roofs: the same arrangement for undrifted and drifted snow (5.3.2(3), Figure 5.1).");
                }
                let (what, clause) = if g.shape == Shape::Duopitch { ("μ2·Ce·Ct·sk", "5.3.3, Fig. 5.2 (i)") } else { ("μ1·Ce·Ct·sk", "5.3.2, Fig. 5.1") };
                Profile::new((0..g.sides.len()).map(|k| side_piece(k, mu[k], 1.0, what, clause)).collect())
            }
            Shape::MultiSpan => {
                if roof.obstructed {
                    tr.note("Snow fences: 5.3.4 gives no lower limit for multi-span roofs; the coefficients are not raised.");
                }
                let mut mu = Vec::new();
                for (k, s) in g.sides.iter().enumerate() {
                    mu.push(slope_mu(&mut tr, &s.name, &format!("α{}", k + 1), s.pitch, false));
                }
                // Each valley: μ3(ᾱ) at the valley, the load beyond each ridge at the ridge.
                let mut valley_pieces: Vec<Piece> = Vec::new();
                let mut in_valley = vec![false; g.sides.len()];
                for (vk, v) in g.valleys.iter().enumerate() {
                    let (Some(a), Some(b)) = (v.sides[0], v.sides[1]) else {
                        return Err(format!(
                            "roof '{}': the valley at {} = {:.3} m lies at the foot of a vertical step (a sawtooth roof): 5.3.4(4) asks for special consideration where a side of a valley is steeper than 60° (National Annex); not generated",
                            roof.name,
                            g.axis.u_name(),
                            v.u
                        ));
                    };
                    let (aa, ab) = (g.sides[a].pitch, g.sides[b].pitch);
                    if aa > 60.0 || ab > 60.0 {
                        return Err(format!(
                            "roof '{}': a side of the valley at {} = {:.3} m is steeper than 60°: 5.3.4(4) asks for special consideration (National Annex); not generated",
                            roof.name,
                            g.axis.u_name(),
                            v.u
                        ));
                    }
                    let sym = format!("ᾱ{}", vk + 1);
                    let mean = tr.value("5.3.4, Fig. 5.3", &format!("Mean pitch of the valley at {} = {:.3} m", g.axis.u_name(), v.u), &sym, "({α1} + {α2})/2", &[("α1", aa, d), ("α2", ab, d)], 0.5 * (aa + ab), d);
                    let m3 = mu3(mean).unwrap_or(1.6);
                    let m3 = if mean <= 30.0 {
                        tr.value("5.3.4, Table 5.2", "Shape coefficient at the valley (0° ≤ ᾱ ≤ 30°)", &format!("μ3({sym})"), "0.8 + 0.8·{ᾱ}/30", &[("ᾱ", mean, d)], m3, d)
                    } else {
                        tr.value("5.3.4, Table 5.2", "Shape coefficient at the valley (30° < ᾱ < 60°)", &format!("μ3({sym})"), "1.6", &[], m3, d)
                    };
                    // At each ridge: the load just beyond it (an outer slope's μ2), else this slope's μ2.
                    for (side, toward_lower) in [(a, true), (b, false)] {
                        in_valley[side] = true;
                        let s = &g.sides[side];
                        let beyond = if toward_lower { side.checked_sub(1) } else { Some(side + 1).filter(|&k| k < g.sides.len()) };
                        let outer = beyond.filter(|&k| !g.valleys.iter().any(|w| w.sides.contains(&Some(k))));
                        let at_ridge = outer.map_or(mu[side], |k| mu[k]);
                        let (q, c) = if toward_lower { ([at_ridge * base, m3 * base], [at_ridge, m3]) } else { ([m3 * base, at_ridge * base], [m3, at_ridge]) };
                        valley_pieces.push(Piece { u: s.u, q, coef: c, what: "μ2 at the ridge to μ3(ᾱ) at the valley, ·Ce·Ct·sk".into(), clause: "5.3.4, Fig. 5.3 (ii)".into() });
                    }
                }
                let mut pieces = valley_pieces;
                for (k, &inv) in in_valley.iter().enumerate() {
                    if !inv {
                        pieces.push(side_piece(k, mu[k], 1.0, "μ2·Ce·Ct·sk", "5.3.4, Fig. 5.3 (ii)"));
                    }
                }
                tr.note("Drifted case (ii): every valley drifted at once (the drifts end at the ridges and do not overlap); at a ridge the drift starts from the load just beyond it, as Figure 5.3 draws it (5.3.4(3)).");
                own.push(Drifted { case: "ii".into(), title: "Drifted (ii)#: snow in the valleys".into(), clause: "5.3.4 case (ii)".into(), profile: Profile::new(pieces) });
                Profile::new((0..g.sides.len()).map(|k| side_piece(k, mu[k], 1.0, "μ2·Ce·Ct·sk", "5.3.4, Fig. 5.3 (i)")).collect())
            }
            Shape::Curved => {
                if roof.obstructed {
                    return Err(format!("roof '{}': snow fences on cylindrical roofs follow rules of the National Annex (5.3.5(1) NOTE 2); not generated", roof.name));
                }
                let arc = g.arc.ok_or_else(|| format!("roof '{}': no circle found", roof.name))?;
                let ends: Vec<f64> = vec![g.sides[0].z_ends()[0], g.sides[g.sides.len() - 1].z_ends()[1]];
                if (ends[0] - ends[1]).abs() > g.tol {
                    return Err(format!("roof '{}': the eaves of the cylindrical roof are at different heights ({:.3} and {:.3} m); Figure 5.5 is for a symmetric roof", roof.name, ends[0], ends[1]));
                }
                let crown = g.sides.iter().map(|s| s.z_ridge).fold(f64::NEG_INFINITY, f64::max);
                let h = tr.value("5.3.5, Fig. 5.5", "Rise of the roof above the eaves", "h", "{zc} − {ze}", &[("zc", crown, l), ("ze", ends[0], l)], crown - ends[0], l);
                let b = tr.value("5.3.5, Fig. 5.5", "Width of the roof", "b", "{u1} − {u0}", &[("u1", g.u[1], l), ("u0", g.u[0], l)], g.u[1] - g.u[0], l);
                tr.input("", "Radius of the roof", "r", arc.radius, l);
                let raw = 0.2 + 10.0 * h / b;
                let max = tr.input("5.3.5(1) NOTE 1 (A1)", "Upper value of μ4 (National Annex, recommended 2.0)", "μ4,max", p.mu4_max, d);
                let m4 = tr.value("5.3.5(1), Eq. 5.5 (A1)", "Shape coefficient for β ≤ 60°", "μ4", "min(0.2 + 10·{h}/{b}, {μ4,max})", &[("h", h, l), ("b", b, l), ("μ4,max", max, d)], raw.min(max), d);
                let w = arc.range_within(60.0);
                let ls = [w[0].max(g.u[0]), w[1].min(g.u[1])];
                let lsw = tr.value("5.3.5, Fig. 5.5", "Plan width where the slope β ≤ 60°", "ls", "", &[], ls[1] - ls[0], l);
                if lsw <= g.tol {
                    return Err(format!("roof '{}': no part of the cylindrical roof is flatter than 60°", roof.name));
                }
                tr.note(format!("β > 60° (Eq. 5.4): μ4 = 0 outside {} = {:.3}…{:.3} m.", g.axis.u_name(), ls[0], ls[1]));
                let quarter = 0.25 * lsw;
                let tri = |a: f64, peak: f64, what: &str| {
                    vec![
                        Piece { u: [a, a + quarter], q: [0.0, peak * base], coef: [0.0, peak], what: what.into(), clause: "5.3.5, Fig. 5.5 (ii)".into() },
                        Piece { u: [a + quarter, a + 2.0 * quarter], q: [peak * base, 0.0], coef: [peak, 0.0], what: what.into(), clause: "5.3.5, Fig. 5.5 (ii)".into() },
                    ]
                };
                let low = format!("−{}", g.axis.u_name());
                let high = format!("+{}", g.axis.u_name());
                for (case, more, first, second) in [("ii", &high, 0.5 * m4, m4), ("ii-r", &low, m4, 0.5 * m4)] {
                    let mut pieces = tri(ls[0], first, if first < m4 { "0.5·μ4·Ce·Ct·sk" } else { "μ4·Ce·Ct·sk" });
                    pieces.extend(tri(ls[0] + 2.0 * quarter, second, if second < m4 { "0.5·μ4·Ce·Ct·sk" } else { "μ4·Ce·Ct·sk" }));
                    own.push(Drifted { case: case.into(), title: format!("Drifted (ii)#: μ4 on the {more} side"), clause: "5.3.5 case (ii)".into(), profile: Profile::new(pieces) });
                }
                tr.note("Drifted case (ii) for wind from either side: triangles 0.5·μ4 and μ4 over the two halves of ls (Figure 5.5 as amended by A1:2015).");
                tr.value("5.3.5, Fig. 5.5 (i)", "Undrifted roof snow load over ls", "s(i)", "0.8·{Ce}·{Ct}·{sk}", &[("Ce", ce, d), ("Ct", ct, d), ("sk", sk, pr)], 0.8 * base, pr);
                Profile::new(vec![Piece::uniform(ls, 0.8 * base, 0.8, "0.8·Ce·Ct·sk", "5.3.5, Fig. 5.5 (i)")])
            }
            Shape::Dome => {
                return Err(format!(
                    "roof '{}': EN 1991-1-3 gives no shape coefficients for domes (Section 5 covers monopitch, pitched, multi-span and cylindrical roofs; 5.3.1(2): special consideration); not generated",
                    roof.name
                ));
            }
            Shape::Hip => {
                let mut patches = Vec::new();
                for (k, f) in g.faces().iter().enumerate() {
                    let m = slope_mu(&mut tr, &f.name, &format!("α{}", k + 1), f.pitch, fences(k));
                    patches.push(Patch { poly: f.poly.clone(), q: [m * base; 2], at: [g.u[0], g.u[1]], axis: 0, coef: [m; 2], what: "μ2·Ce·Ct·sk".into(), clause: "5.3.3, Table 5.2".into() });
                }
                tr.note("Hipped roof: μ2 of each slope (5.3.3). EN 1991-1-3 gives no drifted arrangement for hipped roofs; none is generated (check the National Annex).");
                Profile::default().with_patches(patches)
            }
        };
        // Snow overhanging the edges and forces on snow guards (6.3, 6.4).
        profile.lines = super::edges::en_edge_loads(roof, g, &profile, p.overhang_k, p.altitude, &mut tr)?;
        // Drift at a taller part.
        if let Some(st) = &roof.step {
            if g.shape != Shape::Flat {
                return Err(format!("roof '{}': the drift at a taller part (5.3.6) needs a flat lower roof", roof.name));
            }
            if !(st.h > 0.0 && st.b1 >= 0.0 && st.mu_s >= 0.0) {
                return Err(format!("roof '{}': the step needs h > 0, b1 ≥ 0 and μs ≥ 0", roof.name));
            }
            if let Some(up) = &st.upper_roof {
                upper_slope_note(roofs, r, up, base, mu1_0, &mut tr)?;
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
            own.push(Drifted { case: "drift".into(), title: "Drifted at the taller part#".into(), clause: "5.3.6 case (ii)".into(), profile: Profile::new(pieces) });
        }
        // Drifts at parapets and projections (6.2).
        if !roof.obstructions.is_empty() {
            if g.shape != Shape::Flat {
                return Err(format!("roof '{}': drifting at projections and obstructions (6.2) is given for quasi-horizontal roofs; the roof is {}", roof.name, g.shape.label().to_lowercase()));
            }
            let mu1_obs = tr.value("6.2(2), Eq. 6.1", "Shape coefficient away from obstructions", "μ1", "0.8", &[], 0.8, d);
            for (k, ob) in roof.obstructions.iter().enumerate() {
                if !(ob.h > 0.0) {
                    return Err(format!("roof '{}': obstruction {} needs a height h > 0", roof.name, k + 1));
                }
                let faces = super::drift_faces(g, k, ob).map_err(|e| format!("roof '{}': {e}", roof.name))?;
                let h = tr.input("6.2", &format!("Height of obstruction {}", k + 1), &format!("h{}", k + 1), ob.h, l);
                let raw = tr.value("6.2(2), Eq. 6.1", "Shape coefficient at the obstruction", "μ2", "{γ}·{h}/{sk}", &[("γ", GAMMA_DRIFT, pr), ("h", h, l), ("sk", sk, pr)], GAMMA_DRIFT * h / sk, d);
                let m2 = raw.clamp(0.8, 2.0);
                if m2 != raw {
                    tr.note("μ2 kept within 0.8 ≤ μ2 ≤ 2.0 (Eq. 6.2).");
                }
                let ls = tr.value("6.2(2), Eq. 6.3", "Drift length", "ls", "2·{h}, within 5…15 m", &[("h", h, l)], (2.0 * h).clamp(5.0, 15.0), l);
                for (tag, title, fs) in faces {
                    let mut patches = Vec::new();
                    for f in &fs {
                        let len = ls.min(f.room);
                        let extra = |x: f64| (m2 - mu1_obs) * (1.0 - x / ls);
                        if len < ls {
                            tr.note(format!("{}: the roof ends {:.3} m from it, before ls; the drift is cut there.", f.name, f.room));
                        }
                        let (c0, c1) = (extra(0.0), extra(len));
                        patches.push(f.patch(len, [c0 * base, c1 * base], [mu1_obs + c0, mu1_obs + c1], "drift (μ2 − μ1)·Ce·Ct·sk over ls", "6.2, Fig. 6.1"));
                    }
                    let base_profile = Profile::new(vec![Piece::uniform(g.u, mu1_obs * base, mu1_obs, "μ1·Ce·Ct·sk", "6.2, Fig. 6.1")]).with_patches(patches);
                    own.push(Drifted { case: tag, title: format!("{title}#"), clause: "6.2".into(), profile: base_profile });
                }
            }
            tr.note("Drifts at obstructions (6.2) are local effects: μ1 = 0.8 on the whole roof with μ2 at the obstruction falling linearly to μ1 over ls; under a projection the roof keeps its load (on the safe side).");
        }
        if roof.partial.is_some() {
            tr.note("Partial loads are an ASCE 7-22 rule (7.5); EN 1991-1-3 has none: ignored.");
        }
        traces.push(tr);
        undrifted.push(profile);
        drifted.push(own);
    }

    let mut patterns = vec![SnowPattern {
        suffix: String::new(),
        title: "Undrifted".into(),
        clause: if roofs.iter().any(|(_, g)| !matches!(g.shape, Shape::Flat | Shape::Monopitch | Shape::Duopitch)) {
            "5.3 case (i)".into()
        } else {
            "5.3.2 / 5.3.3 case (i)".into()
        },
        profiles: undrifted.clone(),
    }];
    let named = roofs.len() > 1;
    for (r, (roof, _)) in roofs.iter().enumerate() {
        for dr in &drifted[r] {
            let mut profiles = undrifted.clone();
            profiles[r] = dr.profile.clone();
            let of_roof = if named { format!(", roof {}", roof.name) } else { String::new() };
            patterns.push(SnowPattern {
                suffix: if named { format!("-{}-{}", roof.name, dr.case) } else { format!("-{}", dr.case) },
                title: dr.title.replace('#', &of_roof),
                clause: dr.clause.clone(),
                profiles,
            });
        }
    }
    Ok((par, traces, patterns))
}

/// With the upper roof of a step given: 50 % of the snow on its slope next
/// to the step (5.3.6(1), "μs … is determined from an additional load
/// amounting to 50 % of the maximum total snow load on the adjacent slope
/// of the upper roof calculated according to 5.3.3"). Shown for the
/// engineer's μs; the spreading of that load is not stated in the code.
fn upper_slope_note(roofs: &[(&SnowRoof, &RoofGeometry)], r: usize, up: &str, base: f64, mu1_0: f64, tr: &mut TraceSection) -> Result<(), String> {
    let (roof, g) = roofs[r];
    let Some((_, ug)) = roofs.iter().find(|(x, _)| x.name == up) else {
        return Err(format!("roof '{}': the upper roof '{up}' is not a roof of this definition", roof.name));
    };
    let step = roof.step.as_ref().unwrap();
    let Some(side) = adjacent_slope(g, step.at_end, ug) else {
        tr.note(format!("Upper roof '{up}': no slope of it falls towards the step (its ridge does not run along the step); no sliding snow."));
        return Ok(());
    };
    let s = &ug.sides[side];
    if s.pitch <= 15.0 {
        tr.note(format!("Upper roof '{up}': the slope next to the step is {:.2}° ≤ 15°: μs = 0 (5.3.6(1)).", s.pitch));
        return Ok(());
    }
    let mu = if ug.shape == Shape::Monopitch || ug.shape == Shape::Flat { mu1(s.pitch, mu1_0) } else { mu2(s.pitch) };
    let total = tr.value(
        "5.3.6(1)",
        &format!("Half the undrifted load on the adjacent slope of '{up}', per metre of step (for μs)"),
        "0.5·Ss",
        "0.5·{μ}·Ce·Ct·sk·{W}",
        &[("μ", mu, TraceUnit::Dimensionless), ("W", s.width(), TraceUnit::Length)],
        0.5 * mu * base * s.width(),
        TraceUnit::LineLoad,
    );
    tr.note(format!("μs is given by the engineer: 5.3.6(1) does not say how the {:.3} kN/m are spread on the lower roof.", total / 1e3));
    Ok(())
}

/// The slope of an upper roof that falls towards a lower roof's step: the
/// lower roof's edge at the high (`at_end`) or low end of its `u`.
pub fn adjacent_slope(lower: &RoofGeometry, at_end: bool, upper: &RoofGeometry) -> Option<usize> {
    if upper.axis != lower.axis {
        return None;
    }
    // A step at the lower roof's high end has the upper roof beyond it: its
    // first slope must fall towards −u (rise towards +u); at the low end its
    // last slope must fall towards +u.
    if at_end {
        let first = &upper.sides[0];
        (first.pitch > 0.0 && first.high_at_end).then_some(0)
    } else {
        let k = upper.sides.len() - 1;
        let last = &upper.sides[k];
        (last.pitch > 0.0 && !last.high_at_end).then_some(k)
    }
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
        // μ3: 0.8 + 0.8·15/30 = 1.2 at 15°, 1.6 from 30° to 60°.
        assert!((mu3(15.0).unwrap() - 1.2).abs() < 1e-12);
        assert_eq!(mu3(35.0), Some(1.6));
        assert_eq!(mu3(60.0), None);
        // μ4 = 0.2 + 10·h/b ≤ 2.0 (h/b = 0.18 reaches the cap).
        assert!((mu4(1.0, 10.0, 2.0) - 1.2).abs() < 1e-12);
        assert_eq!(mu4(3.0, 10.0, 2.0), 2.0);
    }
}
