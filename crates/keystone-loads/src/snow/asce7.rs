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

use super::profile::{Piece, Profile};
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

/// Parameters, per-roof traces and the patterns (load arrangements).
pub fn compute(p: &Asce7Snow, roofs: &[(&SnowRoof, &RoofGeometry)]) -> Result<(TraceSection, Vec<TraceSection>, Vec<SnowPattern>), String> {
    if !(1..=4).contains(&p.risk_category) {
        return Err("The risk category must be I to IV.".into());
    }
    let needs_w2 = roofs.iter().any(|(r, g)| r.step.is_some() || (p.unbalanced && g.shape == Shape::Duopitch));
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

    struct RoofLoads {
        balanced: Vec<f64>,
        low_slope: bool,
    }
    let mut traces = Vec::new();
    let mut loads = Vec::new();
    for (roof, g) in roofs {
        if !matches!(g.shape, Shape::Flat | Shape::Monopitch | Shape::Duopitch) {
            return Err(format!("roof '{}': {} roofs are not generated for ASCE 7-22 yet", roof.name, g.shape.label().to_lowercase()));
        }
        let mut tr = TraceSection::new(format!("Roof {}: {}", roof.name, g.shape.label().to_lowercase()));
        let slippery = roof.slippery && !roof.obstructed;
        let (_, label) = curve(ct, slippery);
        tr.note(format!("Slope factor from {label} (7.4.1, 7.4.4)."));
        let mut balanced = Vec::new();
        for (k, s) in g.sides.iter().enumerate() {
            let sym = if g.sides.len() > 1 { format!("θ{}", k + 1) } else { "θ".into() };
            let theta = tr.input("", &format!("Roof slope, {}", s.name), &sym, s.pitch, d);
            let c = tr.value("7.4.1, Fig. 7.4-1", &format!("Slope factor, {}", s.name), &format!("Cs({sym})"), "Fig. 7.4-1", &[("θ", theta, d)], cs(theta, ct, slippery), d);
            let ps = tr.value("7.4, Eq. 7.4-1", &format!("Sloped roof snow load, {}", s.name), &format!("ps({sym})"), "{Cs}·{pf}", &[("Cs", c, d), ("pf", pf, pr)], c * pf, pr);
            let w_ft = s.width() / FOOT;
            let ros = ros_applies && theta < w_ft / 50.0;
            let b = if ros {
                tr.note(format!("Rain-on-snow (7.10): pg ≤ pm,max and θ = {:.2}° < W/50 = {:.2}° with W = {:.1} ft: 8 psf added to the balanced load.", theta, w_ft / 50.0, w_ft));
                ps + 8.0 * PSF
            } else {
                ps
            };
            balanced.push(b);
        }
        let low_slope = g.sides.iter().all(|s| s.pitch < 15.0);
        loads.push(RoofLoads { balanced, low_slope });
        traces.push(tr);
    }
    let balanced = |r: usize| {
        let g = roofs[r].1;
        Profile::new(g.sides.iter().zip(&loads[r].balanced).map(|(s, &b)| Piece::uniform(s.u, b, b / pg, "Cs·pf (+ rain-on-snow)", "7.4, Eq. 7.4-1")).collect())
    };
    let mut patterns = vec![SnowPattern {
        suffix: String::new(),
        title: "Balanced".into(),
        clause: "7.3, 7.4 (7.10)".into(),
        profiles: (0..roofs.len()).map(balanced).collect(),
    }];

    // Minimum snow load: a separate uniform case on low-slope roofs.
    if p.minimum {
        let governs = loads.iter().any(|r| r.low_slope && r.balanced.iter().any(|&b| pm > b));
        if governs {
            let profiles = (0..roofs.len())
                .map(|r| {
                    if loads[r].low_slope {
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
    let tag = |roof: &SnowRoof, case: &str| if named { format!("-{}-{case}", roof.name) } else { format!("-{case}") };
    let of_roof = |roof: &SnowRoof| if named { format!(", roof {}", roof.name) } else { String::new() };
    for (r, (roof, g)) in roofs.iter().enumerate() {
        let tr = &mut traces[r];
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
                let ps_w = loads[r].balanced[windward];
                let ps_l = loads[r].balanced[leeward];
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
                let mut profiles: Vec<Profile> = (0..roofs.len()).map(balanced).collect();
                profiles[r] = Profile::new(pieces);
                patterns.push(SnowPattern {
                    suffix: tag(roof, &format!("UB{}", windward + 1)),
                    title: format!("Unbalanced, {wind}{}", of_roof(roof)),
                    clause: "7.6.1".into(),
                    profiles,
                });
            }
        }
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
            let gamma_si = gamma_pcf * PCF;
            let gk = gamma_si / 1e3;
            let b2 = g.u[1] - g.u[0];
            let h_step = tr.input("7.7.1", "Height of the step", "h", st.h, l);
            let hb = tr.value("7.7.1", "Height of the balanced snow", "hb", "{ps}/{γ} (γ in kN/m³)", &[("ps", ps, pr), ("γ", gk, d)], ps / gamma_si, l);
            let hc = tr.value("7.7.1", "Clear height above the balanced snow", "hc", "{h} − {hb}", &[("h", h_step, l), ("hb", hb, l)], h_step - hb, l);
            if hc / hb < 0.2 {
                tr.note("hc/hb < 0.2: drift loads are not required (7.7.1).");
            } else {
                let drift = |name: &str, height: f64, w: f64, tr: &mut TraceSection| -> Option<Vec<Piece>> {
                    let pd = height * gamma_si;
                    tr.value("7.7.1", &format!("{name} drift load at the wall"), "pd", "{hd}·{γ} (γ in kN/m³)", &[("hd", height, l), ("γ", gk, d)], pd, pr);
                    if w > b2 {
                        tr.note(format!("{name} drift: w = {w:.3} m exceeds the lower roof ({b2:.3} m); its treatment at the far edge is not confirmed for ASCE 7-22 here, the drift is not generated."));
                        return None;
                    }
                    let (wall, dir) = if st.at_end { (g.u[1], -1.0) } else { (g.u[0], 1.0) };
                    let end = wall + dir * w;
                    let mut pieces = Vec::new();
                    let tri = |a: f64, b: f64, qa: f64, qb: f64| Piece { u: [a, b], q: [qa, qb], coef: [qa / pg, qb / pg], what: "ps + pd (triangle)".into(), clause: "7.7.1".into() };
                    if dir > 0.0 {
                        pieces.push(tri(wall, end, ps + pd, ps));
                        pieces.push(Piece::uniform([end, g.u[1]], ps, ps / pg, "ps", "7.7.1"));
                    } else {
                        pieces.push(Piece::uniform([g.u[0], end], ps, ps / pg, "ps", "7.7.1"));
                        pieces.push(tri(end, wall, ps, ps + pd));
                    }
                    Some(pieces)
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
                let ww = tr.value("7.7.1", "Windward drift width", "w", "8·{hdw}", &[("hdw", hw, l)], 8.0 * hw, l);
                if hw > hc {
                    tr.note("The windward drift height exceeds hc; ASCE 7-22 does not say whether hc caps it, the full height is used.");
                }
                let windward = drift("Windward", hw, ww, tr);
                for (case, title, pieces) in [("DL", "Leeward drift at the taller part", leeward), ("DW", "Windward drift at the taller part", windward)] {
                    if let Some(pieces) = pieces {
                        let mut profiles: Vec<Profile> = (0..roofs.len()).map(balanced).collect();
                        profiles[r] = Profile::new(pieces);
                        patterns.push(SnowPattern { suffix: tag(roof, case), title: format!("{title}{}", of_roof(roof)), clause: "7.7.1".into(), profiles });
                    }
                }
            }
            if st.mu_s > 0.0 {
                tr.note("Sliding snow (7.9) is not generated for ASCE 7-22.");
            }
        }
    }
    Ok((par, traces, patterns))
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
