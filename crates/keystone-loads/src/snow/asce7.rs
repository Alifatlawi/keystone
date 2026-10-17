//! ASCE 7-22 Chapter 7 snow loads on roofs (strength level; the importance
//! factor Is of ASCE 7-16 is gone, pg is mapped per risk category).
//!
//! * Flat roof snow load pf = 0.7·Ce·Ct·pg (Eq. 7.3-1); sloped roof
//!   ps = Cs·pf (Eq. 7.4-1) with Cs from Figure 7.4-1: curve (a) for
//!   Ct ≤ 1.1, (b) for 1.1 < Ct < 1.2, (c) for Ct ≥ 1.2 (7.4.4), the
//!   slippery-surface lines of (b), (c) for unobstructed slippery roofs.
//! * Minimum snow load (7.3.3) on monoslope, hip and gable roofs with slopes
//!   below 15°: pm = pg, at most pm,max of Table 7.3-4 (25, 30, 35, 40 psf
//!   for risk categories I–IV); a separate uniform load case.
//! * Rain-on-snow surcharge (7.10): 8 psf on the balanced load where
//!   0 < pg ≤ pm,max and the slope in degrees is less than W/50 (W in ft).
//! * Unbalanced loads on gable roofs (7.6.1), not required for slopes above
//!   7 on 12 or below 1/2 on 12: with W ≤ 20 ft and simply supported prismatic
//!   members from ridge to eave, pg on the leeward side and nothing windward;
//!   otherwise 0.3·ps windward and ps plus a surcharge hd·γ/√S over
//!   8·hd·√S/3 from the ridge leeward, hd by Eq. 7.6-1 with lu = W.
//! * Domes (7.4.2, 7.6.4): balanced as curved roofs along every meridian;
//!   unbalanced the curved-roof load of 7.6.2 on the downwind 90° sector,
//!   tapering to zero over 22.5° each side, per wind direction.
//! * Drift height (Eq. 7.6-1): hd = 1.5·√(pg^0.74·lu^0.70·W2^1.7/γ) (ft, psf,
//!   pcf), snow density γ = 0.13·pg + 14 ≤ 30 pcf (Eq. 7.7-1).
//! * Drifts on a lower roof at a taller part (7.7.1): leeward (lu = upper
//!   roof length, hd at most 60 % of the lower roof length; w = 4hd, or
//!   4hd²/hc ≤ 8hc with the height hc when hd > hc) and windward (0.75·hd with
//!   lu = lower roof length, w = 8·0.75·hd), checked independently, as own
//!   patterns on top of the balanced load; none when hc/hb < 0.2.
//!
//! The equations of Chapter 7 are in US units; inputs and results are SI
//! and converted here.

use super::profile::{Patch, Piece, Profile};
use super::roof::{RoofGeometry, Shape, Side};
use super::{SnowPattern, TraceSection, TraceUnit};
use keystone_core::snow::{Asce7Snow, SnowRoof};

/// 1 lb/ft² in Pa.
pub const PSF: f64 = 47.880_258_980_335_84;
/// 1 ft in m.
pub const FOOT: f64 = 0.3048;
/// 1 lb/ft³ in N/m³.
pub const PCF: f64 = 4.448_221_615_260_5 / (0.3048 * 0.3048 * 0.3048);

/// pm,max of Table 7.3-4 by risk category (psf).
pub fn pm_max_psf(risk_category: u8) -> f64 {
    match risk_category {
        1 => 25.0,
        2 => 30.0,
        3 => 35.0,
        _ => 40.0,
    }
}

/// Snow density γ (pcf) of Eq. 7.7-1 for pg in psf.
pub fn density_pcf(pg_psf: f64) -> f64 {
    (0.13 * pg_psf + 14.0).min(30.0)
}

/// Drift height hd (ft) of Eq. 7.6-1: pg in psf, lu in ft, γ in pcf.
pub fn drift_height_ft(pg_psf: f64, lu_ft: f64, w2: f64, gamma_pcf: f64) -> f64 {
    1.5 * (pg_psf.powf(0.74) * lu_ft.powf(0.70) * w2.powf(1.7) / gamma_pcf).sqrt()
}

/// Figure 7.4-1 curve: (θ up to which Cs = 1, label).
fn curve(ct: f64, slippery: bool) -> (f64, &'static str) {
    if ct <= 1.1 {
        (30.0, "Fig. 7.4-1(a), Ct ≤ 1.1")
    } else if ct < 1.2 {
        if slippery { (10.0, "Fig. 7.4-1(b), unobstructed slippery surface") } else { (37.5, "Fig. 7.4-1(b), all other surfaces") }
    } else if slippery {
        (15.0, "Fig. 7.4-1(c), unobstructed slippery surface")
    } else {
        (45.0, "Fig. 7.4-1(c), all other surfaces")
    }
}

/// Roof slope factor Cs of Figure 7.4-1 for a slope θ (degrees).
pub fn cs(theta: f64, ct: f64, slippery: bool) -> f64 {
    let (flat_to, _) = curve(ct, slippery);
    if theta <= flat_to {
        1.0
    } else if theta < 70.0 {
        (70.0 - theta) / (70.0 - flat_to)
    } else {
        0.0
    }
}

/// Ct of Table 7.3-3 (heated structures with unventilated roofs) for the
/// roof's thermal resistance R (h·ft²·°F/Btu) and pg (psf), interpolated
/// linearly (footnote a); 1.2 above R = 50 (footnote b).
pub fn ct_unventilated(r_roof: f64, pg_psf: f64) -> f64 {
    const PG: [f64; 7] = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0];
    const R: [f64; 4] = [20.0, 30.0, 40.0, 50.0];
    const T: [[f64; 7]; 4] = [
        [1.20, 1.11, 1.05, 1.01, 1.00, 1.00, 1.00],
        [1.20, 1.17, 1.14, 1.13, 1.12, 1.11, 1.10],
        [1.20, 1.19, 1.17, 1.16, 1.16, 1.15, 1.15],
        [1.20, 1.20, 1.19, 1.19, 1.19, 1.18, 1.18],
    ];
    if r_roof > 50.0 {
        return 1.2;
    }
    let locate = |xs: &[f64], x: f64| -> (usize, f64) {
        let x = x.clamp(xs[0], xs[xs.len() - 1]);
        let i = xs.windows(2).position(|w| x <= w[1]).unwrap_or(xs.len() - 2);
        (i, (x - xs[i]) / (xs[i + 1] - xs[i]))
    };
    let (i, ti) = locate(&R, r_roof);
    let (j, tj) = locate(&PG, pg_psf);
    let row = |r: usize| T[r][j] + (T[r][j + 1] - T[r][j]) * tj;
    row(i) + (row(i + 1) - row(i)) * ti
}

/// Exposure factor Ce of Table 7.3-1: rows (surface roughness) × columns
/// (fully exposed, partially exposed, sheltered); `None` where not applicable.
pub const EXPOSURE: [(&str, [Option<f64>; 3]); 5] = [
    ("B", [Some(0.9), Some(1.0), Some(1.2)]),
    ("C", [Some(0.9), Some(1.0), Some(1.1)]),
    ("D", [Some(0.8), Some(0.9), Some(1.0)]),
    ("Above the tree line, windswept mountains", [Some(0.7), Some(0.8), None]),
    ("Alaska, no trees within 2 mi", [Some(0.7), Some(0.8), None]),
];

/// Thermal factors of Table 7.3-2 (other rows than the heated unventilated roofs of Table 7.3-3).
pub const THERMAL: [(&str, f64); 3] = [
    ("Unheated, open air, kept just above freezing, or cold ventilated roof meeting the energy code", 1.2),
    ("Freezer building", 1.3),
    ("Continuously heated greenhouse with roof R < 2.0", 0.85),
];

/// The roof slope as rise over run of a side.
fn rise(side: &Side) -> f64 {
    side.slope()
}

/// One arrangement of one roof besides the balanced load (the other roofs
/// keep their balanced load in it).
struct Extra {
    case: String,
    title: String,
    clause: String,
    profile: Profile,
}

/// The balanced load of a roof and the sloped-roof load ps without the
/// rain-on-snow surcharge (the base of drifts, sliding and partial loads).
struct RoofLoads {
    balanced: Profile,
    ps: Profile,
    /// The minimum load of 7.3.3 applies (monoslope, hip and gable roofs below 15°).
    minimum: bool,
}

/// A dome's load as a profile turning about the axis: `pts` are (plan
/// radius, load) knots, linear between them, with an optional step
/// (radius, load added inside it: rain-on-snow); drawn on both halves of
/// the section through the centre (`both`) or on the +u half only (an
/// unbalanced load, downwind to the right).
#[allow(clippy::too_many_arguments)]
fn radial_profile(centre: [f64; 2], pts: &[(f64, f64)], step: Option<(f64, f64)>, pg: f64, what: &str, clause: &str, both: bool, downwind: Option<f64>) -> Profile {
    let mut knots: Vec<(f64, f64, f64)> = pts.iter().map(|&(r, q)| (r, q, q)).collect();
    if let Some((rs, add)) = step {
        // Insert the step radius, then add the surcharge inside it.
        if let Some(w) = knots.windows(2).position(|w| w[0].0 < rs && rs < w[1].0) {
            let (a, b) = (knots[w], knots[w + 1]);
            let q = a.2 + (b.1 - a.2) * (rs - a.0) / (b.0 - a.0);
            knots.insert(w + 1, (rs, q, q));
        }
        for k in &mut knots {
            if k.0 < rs - 1e-12 {
                k.1 += add;
                k.2 += add;
            } else if (k.0 - rs).abs() <= 1e-12 {
                k.1 += add;
            }
        }
    }
    let u0 = centre[0];
    let mut pieces = Vec::new();
    for w in knots.windows(2) {
        let ((r0, _, q0), (r1, q1, _)) = (w[0], w[1]);
        if r1 - r0 <= 0.0 {
            continue;
        }
        pieces.push(Piece { u: [u0 + r0, u0 + r1], q: [q0, q1], coef: [q0 / pg, q1 / pg], what: what.into(), clause: clause.into() });
        if both {
            pieces.push(Piece { u: [u0 - r1, u0 - r0], q: [q1, q0], coef: [q1 / pg, q0 / pg], what: what.into(), clause: clause.into() });
        }
    }
    let mut p = Profile::new(pieces);
    p.radial = Some(super::profile::Radial { centre, u0, downwind, on_plan: 0.0 });
    p
}

/// Every load value of a profile (pieces and patches), for comparisons.
fn values(p: &Profile) -> Vec<f64> {
    p.pieces.iter().flat_map(|x| x.q).chain(p.patches.iter().flat_map(|x| x.q)).collect()
}

/// Parameters, per-roof traces and the patterns (load arrangements).
pub fn compute(p: &Asce7Snow, roofs: &[(&SnowRoof, &RoofGeometry)]) -> Result<(TraceSection, Vec<TraceSection>, Vec<SnowPattern>), String> {
    if !(1..=4).contains(&p.risk_category) {
        return Err("The risk category must be I to IV.".into());
    }
    let needs_w2 = roofs.iter().any(|(r, g)| r.step.is_some() || !r.obstructions.is_empty() || (p.unbalanced && g.shape == Shape::Duopitch));
    if needs_w2 && !(p.w2 > 0.0 && p.w2 <= 1.0) {
        return Err("W2 (Figure 7.6-1) must be between 0 and 1.".into());
    }
    let d = TraceUnit::Dimensionless;
    let pr = TraceUnit::Pressure;
    let l = TraceUnit::Length;
    let mut par = TraceSection::new("ASCE 7-22 parameters");
    let pg = par.input("7.2, Hazard Tool", "Ground snow load (risk category)", "pg", p.pg, pr);
    par.note(format!("Risk category {}; pg is a strength-level value for it (no importance factor in ASCE 7-22).", ["I", "II", "III", "IV"][p.risk_category as usize - 1]));
    let ce = par.input("7.3.1, Table 7.3-1", "Exposure factor", "Ce", p.ce, d);
    let ct = par.input("7.3.2, Tables 7.3-2, 7.3-3", "Thermal factor", "Ct", p.ct, d);
    let pf = par.value("7.3, Eq. 7.3-1", "Flat roof snow load", "pf", "0.7·{Ce}·{Ct}·{pg}", &[("Ce", ce, d), ("Ct", ct, d), ("pg", pg, pr)], 0.7 * ce * ct * pg, pr);
    let pg_psf = pg / PSF;
    let pm_max = pm_max_psf(p.risk_category) * PSF;
    let pm = par.value("7.3.3, Table 7.3-4", "Minimum snow load (low-slope roofs)", "pm", "min({pg}, {pm,max})", &[("pg", pg, pr), ("pm,max", pm_max, pr)], pg.min(pm_max), pr);
    let gamma_pcf = density_pcf(pg_psf);
    par.value("7.7.1, Eq. 7.7-1", "Snow density (pcf, pg in psf)", "γ", "0.13·{pg} + 14 ≤ 30", &[("pg", pg_psf, d)], gamma_pcf, d);
    par.note(format!("γ = {:.2} pcf = {:.3} kN/m³.", gamma_pcf, gamma_pcf * PCF / 1e3));
    if needs_w2 {
        par.input("7.6.1, Fig. 7.6-1", "Winter wind parameter", "W2", p.w2, d);
    }
    let gamma_si = gamma_pcf * PCF;
    let gk = gamma_si / 1e3;
    let hd = |lu_m: f64, tr: &mut TraceSection, what: &str| -> f64 {
        let lu_ft = lu_m / FOOT;
        let h_ft = drift_height_ft(pg_psf, lu_ft, p.w2, gamma_pcf);
        tr.value("7.6.1, Eq. 7.6-1", what, "hd", "1.5·√({pg}^0.74·{lu}^0.70·{W2}^1.7/{γ}) (ft, psf, pcf)", &[
            ("pg", pg_psf, d),
            ("lu", lu_ft, d),
            ("W2", p.w2, d),
            ("γ", gamma_pcf, d),
        ], h_ft * FOOT, l)
    };
    let ros_applies = p.rain_on_snow && pg > 0.0 && pg <= pm_max;

    let mut traces = Vec::new();
    let mut loads: Vec<RoofLoads> = Vec::new();
    for (roof, g) in roofs {
        let mut tr = TraceSection::new(format!("Roof {}: {}", roof.name, g.shape.label().to_lowercase()));
        let slippery = roof.slippery && !roof.obstructed;
        let (flat_to, label) = curve(ct, slippery);
        tr.note(format!("Slope factor from {label} (7.4.1, 7.4.4)."));
        if !roof.overhang.is_empty() || !roof.guards.is_empty() {
            tr.note("Snow overhanging the edges and snow guards are EN 1991-1-3 rules (6.3, 6.4); ASCE 7-22 has none: ignored.");
        }
        let folded = g.shape == Shape::MultiSpan;
        if folded {
            tr.note("Multiple folded plate, sawtooth and barrel vault roofs: Cs = 1.0, no reduction for slope, ps = pf (7.4.3).");
        }
        // Cs, ps and the balanced load (with rain-on-snow) of one plane slope of horizontal run `w`.
        let slope_loads = |tr: &mut TraceSection, name: &str, sym: &str, theta: f64, w: f64| -> (f64, f64) {
            let theta = tr.input("", &format!("Roof slope, {name}"), sym, theta, d);
            let c = if folded {
                tr.value("7.4.3", &format!("Slope factor, {name}"), &format!("Cs({sym})"), "1.0", &[], 1.0, d)
            } else {
                tr.value("7.4.1, Fig. 7.4-1", &format!("Slope factor, {name}"), &format!("Cs({sym})"), "Fig. 7.4-1", &[("θ", theta, d)], cs(theta, ct, slippery), d)
            };
            let ps = tr.value("7.4, Eq. 7.4-1", &format!("Sloped roof snow load, {name}"), &format!("ps({sym})"), "{Cs}·{pf}", &[("Cs", c, d), ("pf", pf, pr)], c * pf, pr);
            let w_ft = w / FOOT;
            if ros_applies && theta < w_ft / 50.0 {
                tr.note(format!("Rain-on-snow (7.10): pg ≤ pm,max and θ = {:.2}° < W/50 = {:.2}° with W = {:.1} ft: 8 psf added to the balanced load.", theta, w_ft / 50.0, w_ft));
                (ps, ps + 8.0 * PSF)
            } else {
                (ps, ps)
            }
        };
        let (balanced, ps) = match g.shape {
            Shape::Dome => {
                let dm = g.dome.as_ref().ok_or_else(|| format!("roof '{}': no sphere found", roof.name))?;
                let rb = tr.input("7.4.2", "Plan radius of the dome at the eaves", "rb", dm.radius, l);
                let sphere = tr.input("7.4.2", "Radius of the dome's sphere", "R", dm.sphere, l);
                tr.value("7.4.2", "Rise of the dome (crown above the eaves)", "h", "", &[], dm.z_crown() - dm.z_eave, l);
                let eave = tr.value("7.4.2, Fig. 7.4-2", "Slope at the eaves", "θe", "asin({rb}/{R})", &[("rb", rb, l), ("R", sphere, l)], dm.slope_at(rb), d);
                let case = if eave < 30.0 { 1 } else if eave <= 70.0 { 2 } else { 3 };
                tr.note(format!(
                    "Dome: balanced load as for curved roofs along every meridian (7.4.2; the ASCE snow load guide: \"balanced loads for domes are the same as the corresponding balanced loads for curved roofs\"), Figure 7.4-2 Case {case} (slope at the eaves {}).",
                    ["< 30°", "30° to 70°", "> 70°"][case - 1]
                ));
                let mut knots: Vec<f64> = vec![0.0, flat_to.min(30.0), 30.0, 70.0, eave].into_iter().filter(|&x| x <= eave + 1e-9).collect();
                knots.sort_by(f64::total_cmp);
                knots.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                let pts: Vec<(f64, f64)> = knots.iter().map(|&x| (if x >= eave - 1e-9 { dm.radius } else { dm.radius_at(x) }, pf * cs(x, ct, slippery))).collect();
                let w_ft = dm.radius / FOOT;
                let ros = if ros_applies {
                    let lim = w_ft / 50.0;
                    let r = dm.radius_at(lim);
                    tr.note(format!("Rain-on-snow (7.10): 8 psf where the slope is below W/50 = {lim:.2}° (W = {w_ft:.1} ft, eave to crown), within {r:.3} m of the axis."));
                    Some((r, 8.0 * PSF))
                } else {
                    None
                };
                tr.note("Balanced load: Cs from the curve of Figure 7.4-1 at the crown, the end of the Cs = 1 part, the 30° and 70° points and the eaves, linear in the plan radius between them; free of snow beyond 70° (7.4.2).");
                let centre = dm.centre;
                let ps = radial_profile(centre, &pts, None, pg, "pf·Cs(θ) (Fig. 7.4-2)", "7.4.2, Fig. 7.4-2", true, None);
                let bal = radial_profile(centre, &pts, ros, pg, "pf·Cs(θ) (Fig. 7.4-2, + rain-on-snow)", "7.4.2, Fig. 7.4-2", true, None);
                (bal, ps)
            }
            Shape::Flat | Shape::Monopitch | Shape::Duopitch | Shape::MultiSpan => {
                let mut b = Vec::new();
                let mut s = Vec::new();
                for (k, side) in g.sides.iter().enumerate() {
                    let sym = if g.sides.len() > 1 { format!("θ{}", k + 1) } else { "θ".into() };
                    let (ps, bal) = slope_loads(&mut tr, &side.name, &sym, side.pitch, side.width());
                    b.push(Piece::uniform(side.u, bal, bal / pg, "Cs·pf (+ rain-on-snow)", "7.4, Eq. 7.4-1"));
                    s.push(Piece::uniform(side.u, ps, ps / pg, "ps", "7.4, Eq. 7.4-1"));
                }
                (Profile::new(b), Profile::new(s))
            }
            Shape::Hip => {
                let mut b = Vec::new();
                let mut s = Vec::new();
                let h = g.hip.as_ref().unwrap();
                for (k, f) in g.faces().iter().enumerate() {
                    // Horizontal run from eave to ridge of the face.
                    let run = match f.side {
                        Some(i) => g.sides[i].width(),
                        None => if k == 2 { h.ridge_v[0] - g.along[0] } else { g.along[1] - h.ridge_v[1] },
                    };
                    let (ps, bal) = slope_loads(&mut tr, &f.name, &format!("θ{}", k + 1), f.pitch, run);
                    let patch = |q: f64, what: &str| Patch { poly: f.poly.clone(), q: [q; 2], at: [g.u[0], g.u[1]], axis: 0, coef: [q / pg; 2], what: what.into(), clause: "7.4, Eq. 7.4-1".into() };
                    b.push(patch(bal, "Cs·pf (+ rain-on-snow)"));
                    s.push(patch(ps, "ps"));
                }
                (Profile::default().with_patches(b), Profile::default().with_patches(s))
            }
            Shape::Curved => {
                let arc = g.arc.ok_or_else(|| format!("roof '{}': no circle found", roof.name))?;
                let uc = arc.centre[0];
                if !(uc > g.u[0] + g.tol && uc < g.u[1] - g.tol) {
                    return Err(format!("roof '{}': the crown of the curved roof is not inside it; Figure 7.4-2 needs a roof with its crown", roof.name));
                }
                let mut pieces = Vec::new();
                for (k, eave_u) in [g.u[0], g.u[1]].into_iter().enumerate() {
                    let side_name = if k == 0 { format!("−{} half", g.axis.u_name()) } else { format!("+{} half", g.axis.u_name()) };
                    let dir = if k == 0 { -1.0 } else { 1.0 };
                    let eave = tr.value("7.4.2, Fig. 7.4-2", &format!("Slope at the eaves, {side_name}"), &format!("θe{}", k + 1), "", &[], arc.slope_at(eave_u), d);
                    let case = if eave < 30.0 { 1 } else if eave <= 70.0 { 2 } else { 3 };
                    tr.note(format!("{side_name}: Figure 7.4-2 Case {case} (slope at the eaves {}).", ["< 30°", "30° to 70°", "> 70°"][case - 1]));
                    let mut knots: Vec<f64> = vec![0.0, flat_to.min(30.0), 30.0, 70.0, eave].into_iter().filter(|&s| s <= eave + 1e-9).collect();
                    knots.sort_by(f64::total_cmp);
                    knots.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                    let u_at = |s: f64| if s >= eave - 1e-9 { eave_u } else { uc + dir * arc.radius * s.to_radians().sin() };
                    for w in knots.windows(2) {
                        let (qa, qb) = (pf * cs(w[0], ct, slippery), pf * cs(w[1], ct, slippery));
                        let (ua, ub) = (u_at(w[0]), u_at(w[1]));
                        let (lo, hi, q0, q1) = if ua <= ub { (ua, ub, qa, qb) } else { (ub, ua, qb, qa) };
                        pieces.push(Piece { u: [lo, hi], q: [q0, q1], coef: [q0 / pg, q1 / pg], what: "pf·Cs(θ) (Fig. 7.4-2)".into(), clause: "7.4.2, Fig. 7.4-2".into() });
                    }
                }
                tr.note("Balanced load (Figure 7.4-2): Cs from the curve of Figure 7.4-1 at the crown, the end of the Cs = 1 part, the 30° and 70° points and the eaves, linear between them; free of snow beyond 70° (7.4.2).");
                let ps = Profile::new(pieces);
                let mut bal = ps.clone();
                let w = 0.5 * (g.u[1] - g.u[0]);
                let w_ft = w / FOOT;
                if ros_applies {
                    let lim = w_ft / 50.0;
                    let r = arc.range_within(lim);
                    tr.note(format!("Rain-on-snow (7.10): 8 psf where the slope is below W/50 = {lim:.2}° (W = {w_ft:.1} ft, eave to crown), {} = {:.3}…{:.3} m.", g.axis.u_name(), r[0], r[1]));
                    bal = bal.with_patches(vec![Patch::rect(r, g.along, 8.0 * PSF, 8.0 * PSF / pg, "rain-on-snow surcharge", "7.10")]);
                }
                (bal, ps)
            }
        };
        let low_slope = match g.shape {
            Shape::Hip => g.faces().iter().all(|f| f.pitch < 15.0),
            Shape::Curved | Shape::Dome => false,
            _ => g.sides.iter().all(|s| s.pitch < 15.0),
        };
        let minimum = low_slope && matches!(g.shape, Shape::Flat | Shape::Monopitch | Shape::Duopitch | Shape::Hip);
        if matches!(g.shape, Shape::MultiSpan | Shape::Curved | Shape::Dome) {
            tr.note("The minimum snow load (7.3.3) is for monoslope, hip and gable roofs: not applied to this roof.");
        }
        loads.push(RoofLoads { balanced, ps, minimum });
        traces.push(tr);
    }
    let balanced = |r: usize| loads[r].balanced.clone();
    let mut patterns = vec![SnowPattern {
        suffix: String::new(),
        title: "Balanced".into(),
        clause: "7.3, 7.4 (7.10)".into(),
        profiles: (0..roofs.len()).map(balanced).collect(),
    }];

    // Minimum snow load: a separate uniform case on low-slope roofs.
    if p.minimum {
        let governs = loads.iter().any(|r| r.minimum && values(&r.balanced).iter().any(|&b| pm > b));
        if governs {
            let profiles = (0..roofs.len())
                .map(|r| {
                    if loads[r].minimum {
                        let g = roofs[r].1;
                        Profile::new(vec![Piece::uniform(g.u, pm, pm / pg, "pm = min(pg, pm,max)", "7.3.3")])
                    } else {
                        balanced(r)
                    }
                })
                .collect();
            patterns.push(SnowPattern { suffix: "-MIN".into(), title: "Minimum snow load (low-slope roofs)".into(), clause: "7.3.3".into(), profiles });
        } else {
            par.note("Minimum snow load (7.3.3): pm does not exceed the balanced load on any low-slope roof, no own pattern.");
        }
    }

    let named = roofs.len() > 1;
    for (r, (roof, g)) in roofs.iter().enumerate() {
        let mut extras: Vec<Extra> = Vec::new();
        let tr = &mut traces[r];
        let ps_profile = loads[r].ps.clone();
        // Unbalanced loads on gable roofs.
        if p.unbalanced && g.shape == Shape::Duopitch {
            for (windward, leeward) in [(0usize, 1usize), (1, 0)] {
                let (sw, sl) = (&g.sides[windward], &g.sides[leeward]);
                let slope = rise(sl);
                let wind = format!("wind from the {}", sw.name);
                if slope > 7.0 / 12.0 || slope < 0.5 / 12.0 {
                    tr.note(format!("Unbalanced load, {wind}: the leeward slope {:.2}° is outside 1/2 on 12 … 7 on 12, not required (7.6.1).", sl.pitch));
                    continue;
                }
                let w = tr.input("7.6.1", &format!("Eave to ridge distance of the windward side ({wind})"), "W", sw.width(), l);
                let ps_w = loads[r].balanced.pieces[windward].q[0];
                let ps_l = loads[r].balanced.pieces[leeward].q[0];
                let ridge = g.sides[0].u[1];
                let mut pieces = Vec::new();
                if w <= 20.0 * FOOT && roof.simple_rafters {
                    tr.note(format!("Unbalanced load, {wind}: W ≤ 20 ft with simply supported prismatic members from ridge to eave: the windward side unloaded, pg on the leeward side (7.6.1)."));
                    pieces.push(Piece::uniform(sl.u, pg, 1.0, "pg", "7.6.1"));
                } else {
                    let s_run = 1.0 / slope;
                    let h = hd(w, tr, &format!("Drift height for the unbalanced load, lu = W ({wind})"));
                    let h_ft = h / FOOT;
                    let sur = tr.value("7.6.1", "Unbalanced surcharge", "pud", "{hd}·{γ}/√{S} (ft, pcf)", &[("hd", h_ft, d), ("γ", gamma_pcf, d), ("S", s_run, d)], h_ft * gamma_pcf / s_run.sqrt() * PSF, pr);
                    let ext = tr.value("7.6.1", "Extent of the surcharge from the ridge", "xud", "8·{hd}·√{S}/3", &[("hd", h, l), ("S", s_run, d)], 8.0 * h * s_run.sqrt() / 3.0, l);
                    let ext = if ext > sl.width() {
                        tr.note(format!("The surcharge reaches the eave ({:.3} m > {:.3} m): it ends there.", ext, sl.width()));
                        sl.width()
                    } else {
                        ext
                    };
                    pieces.push(Piece::uniform(sw.u, 0.3 * ps_w, 0.3 * ps_w / pg, "0.3·ps", "7.6.1"));
                    let (sur_u, rest_u) = if leeward == 1 { ([ridge, ridge + ext], [ridge + ext, sl.u[1]]) } else { ([ridge - ext, ridge], [sl.u[0], ridge - ext]) };
                    pieces.push(Piece::uniform(sur_u, ps_l + sur, (ps_l + sur) / pg, "ps + hd·γ/√S", "7.6.1"));
                    pieces.push(Piece::uniform(rest_u, ps_l, ps_l / pg, "ps", "7.6.1"));
                }
                extras.push(Extra { case: format!("UB{}", windward + 1), title: format!("Unbalanced, {wind}#"), clause: "7.6.1".into(), profile: Profile::new(pieces) });
            }
        }
        if p.unbalanced && g.shape == Shape::Hip {
            tr.note("Unbalanced loads on hipped roofs: 7.6.1 names hip roofs but Figure 7.6-2 and the commentary show gable roofs only; no unbalanced arrangement is generated for this roof — add it by hand.");
        }
        // Folded plate, sawtooth and multi-span roofs (7.6.3).
        if p.unbalanced && g.shape == Shape::MultiSpan {
            let steepest = g.sides.iter().map(|s| s.pitch).fold(0.0, f64::max);
            let limit = (0.375f64 / 12.0).atan().to_degrees();
            if steepest <= limit {
                tr.note(format!("Unbalanced load (7.6.3): no slope exceeds 3/8 in. on 12 ({limit:.2}°), not required."));
            } else {
                let q_ridge = tr.value("7.6.3", "Unbalanced load at the ridges", "pr", "0.5·{pf}", &[("pf", pf, pr)], 0.5 * pf, pr);
                let q_full = tr.value("7.6.3", "Unbalanced load at the valleys", "pv", "2·{pf}/{Ce}", &[("pf", pf, pr), ("Ce", ce, d)], 2.0 * pf / ce, pr);
                let mut in_valley = vec![false; g.sides.len()];
                let mut pieces = Vec::new();
                for v in &g.valleys {
                    for (k, side) in v.sides.iter().enumerate() {
                        let Some(s) = *side else { continue };
                        in_valley[s] = true;
                        let side = &g.sides[s];
                        let rise_m = v.z_ridges[k] - v.z;
                        let cap = q_ridge + gamma_si * rise_m;
                        let qv = if cap < q_full {
                            tr.value("7.6.3", &format!("Valley load limited by the snow above the ridge ({}): {} = {:.3} m", side.name, g.axis.u_name(), v.u), "pv", "{pr} + {γ}·{Δz} (γ in kN/m³)", &[("pr", q_ridge, pr), ("γ", gk, d), ("Δz", rise_m, l)], cap, pr)
                        } else {
                            q_full
                        };
                        // The valley is at the low end of the slope.
                        let (q, at_low) = if side.high_at_end { ([qv, q_ridge], true) } else { ([q_ridge, qv], false) };
                        let _ = at_low;
                        pieces.push(Piece { u: side.u, q, coef: [q[0] / pg, q[1] / pg], what: "0.5·pf at the ridge to 2·pf/Ce at the valley".into(), clause: "7.6.3, Fig. 7.6-3".into() });
                    }
                }
                for (k, &inv) in in_valley.iter().enumerate() {
                    if !inv {
                        let s = &g.sides[k];
                        pieces.push(Piece::uniform(s.u, pf, pf / pg, "pf (slope to an outer eave, no valley)", "7.6.3"));
                    }
                }
                tr.note("Unbalanced load (7.6.3, Figure 7.6-3): every valley at once, linear from 0.5·pf at the ridge to 2·pf/Ce at the valley, the snow surface above the valley not above the snow at the ridge (depths with γ of Eq. 7.7-1). Slopes that end at an outer eave are no part of a valley and keep pf (the figure shows no load for them). 7.6.3 still cites 7.4.4 for Cs = 1; in ASCE 7-22 that rule is 7.4.3.");
                extras.push(Extra { case: "UB".into(), title: "Unbalanced, snow in the valleys#".into(), clause: "7.6.3".into(), profile: Profile::new(pieces) });
            }
        }
        // Curved roofs (7.6.2).
        if p.unbalanced && g.shape == Shape::Curved {
            let arc = g.arc.unwrap();
            let uc = arc.centre[0];
            let crown = g.sides.iter().map(|s| s.z_ridge).fold(f64::NEG_INFINITY, f64::max);
            for (k, eave_u) in [g.u[1], g.u[0]].into_iter().enumerate() {
                // Leeward half towards `eave_u`.
                let dir = if eave_u > uc { 1.0 } else { -1.0 };
                let half = if dir > 0.0 { format!("+{}", g.axis.u_name()) } else { format!("−{}", g.axis.u_name()) };
                let eave = arc.slope_at(eave_u);
                let u_at = |s: f64| if s >= eave - 1e-9 { eave_u } else { uc + dir * arc.radius * s.to_radians().sin() };
                let z_at = |u: f64| arc.centre[1] + (arc.radius * arc.radius - (u - uc).powi(2)).max(0.0).sqrt();
                let end_u = if eave > 70.0 { u_at(70.0) } else { eave_u };
                let secant = ((crown - z_at(end_u)) / (end_u - uc).abs()).atan().to_degrees();
                let sec = tr.value("7.6.2", &format!("Slope of the line from the eaves (or the 70° point) to the crown, leeward {half} half"), "θsec", "", &[], secant, d);
                if !(10.0..=60.0).contains(&sec) {
                    tr.note(format!("Unbalanced load with the leeward {half} half: the line slope {sec:.2}° is below 10° or above 60°, not taken into account (7.6.2)."));
                    continue;
                }
                let slippery = roof.slippery && !roof.obstructed;
                let cs30 = cs(30.0, ct, slippery);
                let cse = cs(eave, ct, slippery);
                let mut knots: Vec<(f64, f64)> = vec![(0.0, 0.5 * pf)];
                if eave < 30.0 {
                    knots.push((eave, 2.0 * pf * cse / ce));
                } else {
                    knots.push((30.0, 2.0 * pf * cs30 / ce));
                    if eave <= 70.0 {
                        knots.push((eave, 2.0 * pf * cse / ce));
                    } else {
                        knots.push((70.0, 0.0));
                    }
                }
                let mut pieces = Vec::new();
                for w in knots.windows(2) {
                    let (ua, ub) = (u_at(w[0].0), u_at(w[1].0));
                    let (lo, hi, q0, q1) = if ua <= ub { (ua, ub, w[0].1, w[1].1) } else { (ub, ua, w[1].1, w[0].1) };
                    pieces.push(Piece { u: [lo, hi], q: [q0, q1], coef: [q0 / pg, q1 / pg], what: "0.5·pf at the crown to 2·pf·Cs/Ce".into(), clause: "7.6.2, Fig. 7.4-2".into() });
                }
                tr.note(format!(
                    "Unbalanced load, leeward {half} half (Figure 7.4-2): 0.5·pf at the crown rising linearly to 2·pf·Cs/Ce ({}), windward half free of snow. The alternate distribution where another roof abuts is not generated.",
                    if eave < 30.0 { "Cs at the eaves" } else if eave <= 70.0 { "Cs of 30° at the 30° point, Cs at the eaves at the eaves" } else { "Cs of 30° at the 30° point, zero at the 70° point" }
                ));
                extras.push(Extra { case: format!("UB{}", k + 1), title: format!("Unbalanced, wind towards {half}#"), clause: "7.6.2".into(), profile: Profile::new(pieces) });
            }
        }
        // Domes (7.6.4).
        if p.unbalanced && g.shape == Shape::Dome {
            let dm = g.dome.as_ref().unwrap();
            let eave = dm.slope_at(dm.radius);
            let end_r = if eave > 70.0 { dm.radius_at(70.0) } else { dm.radius };
            let secant = ((dm.z_crown() - dm.z_at(end_r)) / end_r).atan().to_degrees();
            let sec = tr.value("7.6.2", "Slope of the line from the eaves (or the 70° point) to the crown", "θsec", "", &[], secant, d);
            if !(10.0..=60.0).contains(&sec) {
                tr.note(format!("Unbalanced loads on the dome: the line slope {sec:.2}° is below 10° or above 60°, not taken into account (7.6.2, 7.6.4)."));
            } else {
                let slippery = roof.slippery && !roof.obstructed;
                let cs30 = cs(30.0, ct, slippery);
                let cse = cs(eave, ct, slippery);
                let mut knots: Vec<(f64, f64)> = vec![(0.0, 0.5 * pf)];
                if eave < 30.0 {
                    knots.push((dm.radius, 2.0 * pf * cse / ce));
                } else {
                    knots.push((dm.radius_at(30.0), 2.0 * pf * cs30 / ce));
                    if eave <= 70.0 {
                        knots.push((dm.radius, 2.0 * pf * cse / ce));
                    } else {
                        knots.push((dm.radius_at(70.0), 0.0));
                    }
                }
                let n = roof.dome_directions.clamp(1, 16) as usize;
                for k in 0..n {
                    let az = 360.0 * k as f64 / n as f64;
                    let prof = radial_profile(dm.centre, &knots, None, pg, "0.5·pf at the crown to 2·pf·Cs/Ce (downwind sector)", "7.6.4, 7.6.2, Fig. 7.4-2", false, Some(az));
                    extras.push(Extra { case: format!("UB{}", k + 1), title: format!("Unbalanced, wind towards {}°#", crate::trace::fmt_sig(az)), clause: "7.6.4".into(), profile: prof });
                }
                tr.note(format!(
                    "Unbalanced loads on the dome (7.6.4): the curved-roof load of 7.6.2 (0.5·pf at the crown rising linearly to 2·pf·Cs/Ce, {}) on the downwind 90° sector, falling linearly to zero over 22.5° on each side, no snow on the 225° upwind sector; {n} wind direction(s) every {}° from +X.",
                    if eave < 30.0 { "Cs at the eaves" } else if eave <= 70.0 { "Cs of 30° at the 30° point, Cs at the eaves at the eaves" } else { "Cs of 30° at the 30° point, zero at the 70° point" },
                    crate::trace::fmt_sig(360.0 / n as f64)
                ));
            }
        }
        let flat_base = |what: &str| Profile::new(vec![Piece::uniform(g.u, pf, pf / pg, what.to_string(), "7.4")]);
        // Drifts at a taller part.
        if let Some(st) = &roof.step {
            if g.shape != Shape::Flat {
                return Err(format!("roof '{}': the drift at a taller part (7.7) needs a flat lower roof", roof.name));
            }
            if !(st.h > 0.0 && st.b1 > 0.0) {
                return Err(format!("roof '{}': the step needs h > 0 and an upper roof length b1 > 0", roof.name));
            }
            // The flat lower roof: ps = pf (Cs = 1), without rain-on-snow (7.10).
            let ps = pf;
            let b2 = g.u[1] - g.u[0];
            let h_step = tr.input("7.7.1", "Height of the step", "h", st.h, l);
            let hb = tr.value("7.7.1", "Height of the balanced snow", "hb", "{ps}/{γ} (γ in kN/m³)", &[("ps", ps, pr), ("γ", gk, d)], ps / gamma_si, l);
            let hc = tr.value("7.7.1", "Clear height above the balanced snow", "hc", "{h} − {hb}", &[("h", h_step, l), ("hb", hb, l)], h_step - hb, l);
            let (wall, dir) = if st.at_end { (g.u[1], -1.0) } else { (g.u[0], 1.0) };
            if hc / hb < 0.2 {
                tr.note("hc/hb < 0.2: drift loads are not required (7.7.1).");
            } else {
                let drift = |name: &str, height: f64, w: f64, tr: &mut TraceSection| -> Vec<Piece> {
                    let pd = height * gamma_si;
                    tr.value("7.7.1", &format!("{name} drift load at the wall"), "pd", "{hd}·{γ} (γ in kN/m³)", &[("hd", height, l), ("γ", gk, d)], pd, pr);
                    let reach = w.min(b2);
                    if w > b2 {
                        tr.note(format!("{name} drift: w = {w:.3} m exceeds the lower roof ({b2:.3} m): the drift tapers linearly to zero at the far end of the lower roof (7.7.1)."));
                    }
                    let end = wall + dir * reach;
                    let mut pieces = Vec::new();
                    let tri = |a: f64, b: f64, qa: f64, qb: f64| Piece { u: [a, b], q: [qa, qb], coef: [qa / pg, qb / pg], what: "ps + pd (triangle)".into(), clause: "7.7.1".into() };
                    if dir > 0.0 {
                        pieces.push(tri(wall, end, ps + pd, ps));
                        pieces.push(Piece::uniform([end, g.u[1]], ps, ps / pg, "ps", "7.7.1"));
                    } else {
                        pieces.push(Piece::uniform([g.u[0], end], ps, ps / pg, "ps", "7.7.1"));
                        pieces.push(tri(end, wall, ps, ps + pd));
                    }
                    pieces
                };
                // Leeward drift: lu = upper roof length.
                let mut hl = hd(st.b1, tr, "Leeward drift height, lu = upper roof length");
                if hl > 0.6 * b2 {
                    tr.note("hd need not exceed 60 % of the lower roof length (7.7.1).");
                    hl = 0.6 * b2;
                }
                let (height, w) = if hl <= hc {
                    (hl, tr.value("7.7.1", "Leeward drift width", "w", "4·{hd}", &[("hd", hl, l)], 4.0 * hl, l))
                } else {
                    let w = tr.value("7.7.1", "Leeward drift width (hd > hc)", "w", "4·{hd}²/{hc} ≤ 8·{hc}", &[("hd", hl, l), ("hc", hc, l)], (4.0 * hl * hl / hc).min(8.0 * hc), l);
                    (hc, w)
                };
                let leeward = drift("Leeward", height, w, tr);
                // Windward drift: lu = lower roof length, 0.75·hd, w = 8·(0.75·hd).
                let hw = 0.75 * hd(b2, tr, "Windward drift height (before 0.75), lu = lower roof length");
                let hw = tr.value("7.7.1", "Windward drift height", "hdw", "0.75·hd", &[], hw, l);
                let hw = if hw > hc {
                    tr.note("The windward drift height exceeds hc: it is taken as hc with w = 8·hc, as the ASCE Snow Loads guide for ASCE 7-22 (O'Rourke, Example G8-2) reads 7.7.1 (the text itself is not explicit; ASCE Standards Exchange).");
                    hc
                } else {
                    hw
                };
                let ww = tr.value("7.7.1", "Windward drift width", "w", "8·{hdw}", &[("hdw", hw, l)], 8.0 * hw, l);
                let windward = drift("Windward", hw, ww, tr);
                for (case, title, pieces) in [("DL", "Leeward drift at the taller part", leeward), ("DW", "Windward drift at the taller part", windward)] {
                    extras.push(Extra { case: case.into(), title: format!("{title}#"), clause: "7.7.1".into(), profile: Profile::new(pieces) });
                }
            }
            // Sliding snow from the upper roof (7.9).
            if let Some(up) = &st.upper_roof {
                let Some((uroof, ug)) = roofs.iter().find(|(x, _)| &x.name == up) else {
                    return Err(format!("roof '{}': the upper roof '{up}' is not a roof of this definition", roof.name));
                };
                match super::en1991_1_3::adjacent_slope(g, st.at_end, ug) {
                    None => tr.note(format!("Sliding snow (7.9): no slope of '{up}' falls towards the step (its ridge must run along it): none.")),
                    Some(k) => {
                        let s = &ug.sides[k];
                        let slip = uroof.slippery && !uroof.obstructed;
                        let limit = if slip { (0.25f64 / 12.0).atan().to_degrees() } else { (2.0f64 / 12.0).atan().to_degrees() };
                        if s.pitch <= limit {
                            tr.note(format!(
                                "Sliding snow (7.9): the slope of '{up}' next to the step is {:.2}°, not above {} ({limit:.2}°): none.",
                                s.pitch,
                                if slip { "1/4 on 12 (slippery)" } else { "2 on 12 (other surfaces)" }
                            ));
                        } else {
                            let w_up = tr.input("7.9", &format!("Eave to ridge distance of the upper roof '{up}'"), "W", s.width(), l);
                            let total = tr.value("7.9", "Sliding load per unit length of eave", "Ssl", "0.4·{pf}·{W}", &[("pf", pf, pr), ("W", w_up, l)], 0.4 * pf * w_up, TraceUnit::LineLoad);
                            let spread = 15.0 * FOOT;
                            let reach = spread.min(b2);
                            if b2 < spread {
                                tr.note(format!("The lower roof ({b2:.3} m) is narrower than 15 ft: the sliding load is reduced proportionally (7.9)."));
                            }
                            let q = tr.value("7.9", "Sliding load, uniform over 15 ft from the upper roof eave", "psl", "{Ssl}/15 ft", &[("Ssl", total, TraceUnit::LineLoad)], total / spread, pr);
                            if uroof.obstructed {
                                tr.note(format!("'{up}' has snow guards or fences: 7.9 makes no exception for them; the sliding load is generated."));
                            }
                            tr.note("Sliding snow (7.9): superimposed on the balanced load (pf of this definition on the upper roof), not combined with drifts, unbalanced, partial or rain-on-snow loads; not reduced for blocking by snow already on the lower roof (on the safe side).");
                            let end = wall + dir * reach;
                            let (strip, rest) = if dir > 0.0 { ([wall, end], [end, g.u[1]]) } else { ([end, wall], [g.u[0], end]) };
                            let profile = Profile::new(vec![
                                Piece::uniform(strip, ps + q, (ps + q) / pg, "ps + sliding 0.4·pf·W/15 ft", "7.9"),
                                Piece::uniform(rest, ps, ps / pg, "ps", "7.9"),
                            ]);
                            extras.push(Extra { case: "SL".into(), title: format!("Sliding snow from roof {up}#"), clause: "7.9".into(), profile });
                        }
                    }
                }
            }
        }
        // Drifts at parapets and projections (7.8).
        if !roof.obstructions.is_empty() {
            if g.shape != Shape::Flat {
                return Err(format!("roof '{}': drifts at parapets and projections (7.8) are generated on flat roofs only; the roof is {}", roof.name, g.shape.label().to_lowercase()));
            }
            let ps = pf;
            let hb = tr.value("7.7.1", "Height of the balanced snow", "hb", "{ps}/{γ} (γ in kN/m³)", &[("ps", ps, pr), ("γ", gk, d)], ps / gamma_si, l);
            for (k, ob) in roof.obstructions.iter().enumerate() {
                if !(ob.h > 0.0) {
                    return Err(format!("roof '{}': obstruction {} needs a height h > 0", roof.name, k + 1));
                }
                let groups = super::drift_faces(g, k, ob).map_err(|e| format!("roof '{}': {e}", roof.name))?;
                let h = tr.input("7.8", &format!("Height of obstruction {}", k + 1), &format!("h{}", k + 1), ob.h, l);
                let hc = tr.value("7.1.2", "Clear height from the top of the balanced snow to the top of it", "hc", "{h} − {hb}", &[("h", h, l), ("hb", hb, l)], h - hb, l);
                if hc / hb < 0.2 {
                    tr.note(format!("Obstruction {}: hc/hb < 0.2, no drift (7.7.1).", k + 1));
                    continue;
                }
                let projection = matches!(ob.kind, keystone_core::snow::ObstructionKind::Projection { .. });
                for (tag, title, faces) in groups {
                    // lu: the roof upwind of a parapet; for a projection the greater of the roof lengths up- and downwind.
                    let lu_proj = faces.iter().map(|f| f.room).fold(0.0, f64::max);
                    let mut patches = Vec::new();
                    for f in &faces {
                        let side = f.span[1] - f.span[0];
                        if projection && side < 15.0 * FOOT {
                            tr.note(format!("{}: the side is {:.3} m, less than 15 ft: no drift (7.8 exception).", f.name, side));
                            continue;
                        }
                        let lu = if projection { lu_proj } else { f.room };
                        let full = hd(lu, tr, &format!("Drift height with lu = {:.3} m ({})", lu, f.name));
                        let mut height = tr.value("7.8", "Drift height at the obstruction", "hdw", "0.75·hd", &[], 0.75 * full, l);
                        if height > hc {
                            tr.note("The drift height exceeds hc: it is taken as hc with w = 8·hc (ASCE Snow Loads guide for ASCE 7-22, Example G8-2).");
                            height = hc;
                        }
                        let w = tr.value("7.7.1", "Drift width", "w", "8·{hdw}", &[("hdw", height, l)], 8.0 * height, l);
                        let pd = tr.value("7.7.1", "Drift load at the obstruction", "pd", "{hdw}·{γ} (γ in kN/m³)", &[("hdw", height, l), ("γ", gk, d)], height * gamma_si, pr);
                        let len = w.min(f.room);
                        if w > f.room {
                            tr.note(format!("{}: w = {w:.3} m exceeds the roof beyond it ({:.3} m): the drift tapers linearly to zero at the far end (7.7.1).", f.name, f.room));
                        }
                        patches.push(f.patch(len, [pd, 0.0], [pd / pg, 0.0], "drift pd (windward drift method)", "7.8, 7.7.1"));
                    }
                    if patches.is_empty() {
                        continue;
                    }
                    extras.push(Extra { case: tag, title: format!("{title}#"), clause: "7.8".into(), profile: flat_base("ps").with_patches(patches) });
                }
            }
            if roof.obstructions.iter().any(|o| matches!(o.kind, keystone_core::snow::ObstructionKind::Projection { .. })) {
                tr.note("Projections: the drifts at the two faces across one wind direction form one pattern; the exception for a clear gap of 2 ft under the projection (7.8) is not checked; the roof under it keeps its load (on the safe side).");
            }
        }
        // Partial loads on continuous members (7.5).
        if let Some(pl) = &roof.partial {
            partial_loads(roof, g, pl, &ps_profile, pg, tr, &mut extras)?;
        }
        for x in extras {
            let mut profiles: Vec<Profile> = (0..roofs.len()).map(balanced).collect();
            profiles[r] = x.profile;
            let of_roof = if named { format!(", roof {}", roof.name) } else { String::new() };
            patterns.push(SnowPattern {
                suffix: if named { format!("-{}-{}", roof.name, x.case) } else { format!("-{}", x.case) },
                title: x.title.replace('#', &of_roof),
                clause: x.clause,
                profiles,
            });
        }
    }
    Ok((par, traces, patterns))
}

/// ASCE 7-22 7.5: the balanced load ps (without rain-on-snow, 7.10; not
/// pm, 7.3.3) on the spans of continuous members, full or half: Case 1
/// full on either exterior span and half elsewhere; Case 2 half on either
/// exterior span and full elsewhere; Case 3 full on any two adjacent spans
/// and half elsewhere (n − 1). A cantilever counts as a span.
fn partial_loads(roof: &SnowRoof, g: &RoofGeometry, pl: &keystone_core::snow::PartialLoading, ps: &Profile, pg: f64, tr: &mut TraceSection, extras: &mut Vec<Extra>) -> Result<(), String> {
    let global = if pl.along_x { 0 } else { 1 };
    let axis = if global == g.axis.across() { 0 } else { 1 };
    let name = ["X", "Y"][global];
    let range = if axis == 0 { g.u } else { g.along };
    if matches!(g.shape, Shape::Hip | Shape::Dome) {
        return Err(format!("roof '{}': partial loads (7.5) on {} roofs are not generated", roof.name, if g.shape == Shape::Hip { "hipped" } else { "dome" }));
    }
    if g.shape == Shape::Duopitch && axis == 0 && g.sides.iter().all(|s| (2.38..=30.3).contains(&s.pitch)) {
        tr.note(format!("Partial loads (7.5): members along {name} span perpendicular to the ridge of a gable roof with slopes between 1/2 on 12 and 7 on 12: not required (the unbalanced loads of 7.6.1 cover them)."));
        return Ok(());
    }
    let mut lines: Vec<f64> = pl.supports.clone();
    if lines.is_empty() {
        return Err(format!("roof '{}': partial loads (7.5) need the support lines of the continuous members along {name}: give them, or model the members as frames along {name}", roof.name));
    }
    lines.retain(|&x| x > range[0] + g.tol && x < range[1] - g.tol);
    let mut cuts = vec![range[0]];
    cuts.extend(lines);
    cuts.push(range[1]);
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= g.tol);
    let spans: Vec<[f64; 2]> = cuts.windows(2).map(|w| [w[0], w[1]]).collect();
    let n = spans.len();
    if n < 2 {
        tr.note(format!("Partial loads (7.5): one span along {name}, no partial load."));
        return Ok(());
    }
    tr.note(format!(
        "Partial loads (7.5.1): {n} spans along {name}: {}; full = ps, half = 0.5·ps (rain-on-snow and pm are not combined with partial loads, 7.10, 7.3.3).",
        spans.iter().map(|s| format!("{:.3}…{:.3} m", s[0], s[1])).collect::<Vec<_>>().join(", ")
    ));
    let mut layouts: Vec<(String, String, Vec<bool>)> = Vec::new();
    let full_only = |k: usize| (0..n).map(|i| i == k).collect::<Vec<bool>>();
    layouts.push(("P1a".into(), "Partial load, case 1: full on the first span".into(), full_only(0)));
    layouts.push(("P1b".into(), "Partial load, case 1: full on the last span".into(), full_only(n - 1)));
    layouts.push(("P2a".into(), "Partial load, case 2: half on the first span".into(), (0..n).map(|i| i != 0).collect()));
    layouts.push(("P2b".into(), "Partial load, case 2: half on the last span".into(), (0..n).map(|i| i != n - 1).collect()));
    for k in 0..n - 1 {
        layouts.push((format!("P3-{}", k + 1), format!("Partial load, case 3: full on spans {} and {}", k + 1, k + 2), (0..n).map(|i| i == k || i == k + 1).collect()));
    }
    let mut seen: Vec<Vec<bool>> = Vec::new();
    for (case, title, full) in layouts {
        if full.iter().all(|&f| f) || seen.contains(&full) {
            continue;
        }
        seen.push(full.clone());
        let mut patches = Vec::new();
        for (span, &f) in spans.iter().zip(&full) {
            let factor = if f { 1.0 } else { 0.5 };
            let what = if f { "ps (full)" } else { "0.5·ps (half)" };
            for piece in &ps.pieces {
                let (u, v) = if axis == 0 { ([piece.u[0].max(span[0]), piece.u[1].min(span[1])], g.along) } else { (piece.u, *span) };
                if u[1] - u[0] <= g.tol || v[1] - v[0] <= g.tol {
                    continue;
                }
                let q = [factor * piece.at(u[0]), factor * piece.at(u[1])];
                patches.push(Patch { poly: vec![[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]], q, at: u, axis: 0, coef: [q[0] / pg, q[1] / pg], what: what.into(), clause: "7.5.1, Fig. 7.5-1".into() });
            }
        }
        extras.push(Extra { case, title: format!("{title}#"), clause: "7.5".into(), profile: Profile::default().with_patches(patches) });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slope_factor_curves() {
        // (a) Ct ≤ 1.1: 1 up to 30°, 0 at 70°.
        assert_eq!(cs(30.0, 1.0, true), 1.0);
        assert!((cs(50.0, 1.0, false) - 0.5).abs() < 1e-12);
        assert_eq!(cs(70.0, 1.1, false), 0.0);
        // (b) 1.1 < Ct < 1.2.
        assert!((cs(40.0, 1.15, true) - 0.5).abs() < 1e-12);
        assert!((cs(53.75, 1.15, false) - 0.5).abs() < 1e-12);
        // (c) Ct ≥ 1.2.
        assert!((cs(42.5, 1.2, true) - 0.5).abs() < 1e-12);
        assert!((cs(57.5, 1.3, false) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn tables_and_drift_height() {
        assert_eq!(ct_unventilated(50.0, 39.0), 1.19);
        assert!((ct_unventilated(25.0, 15.0) - 0.5 * (1.155 + 1.185)).abs() < 1e-12);
        assert_eq!(ct_unventilated(60.0, 39.0), 1.2);
        assert!((density_pcf(39.0) - 19.07).abs() < 1e-12);
        assert_eq!(density_pcf(200.0), 30.0);
        // ICC / Fanella Ex. 4.7: pg = 39 psf, lu = 60 ft, W2 = 0.45 → hd = 2.83 ft.
        assert!((drift_height_ft(39.0, 60.0, 0.45, 19.07) - 2.833).abs() < 0.001);
        assert_eq!(pm_max_psf(2), 30.0);
    }
}
