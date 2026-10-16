//! EN 1991-1-4:2005 + A1:2010 external pressures on roofs (7.2.3 flat,
//! 7.2.4 monopitch, 7.2.5 duopitch), recommended values of cpe,10.
//!
//! In short (paraphrased): the roof is divided into zones measured from
//! the upwind edge with e = min(b, 2h) (b crosswind): F at the upwind
//! corners (e/4 × e/10), G between them (e/10 deep), H and I behind, and for
//! duopitch roofs with the wind normal to the ridge J (e/10 behind the ridge)
//! and I on the downwind face. The pressure is we = qp(ze)·cpe (5.1) with
//! ze = h, the highest point of the roof (h + hp for flat roofs with
//! parapets, 7.2.3(3)); the internal pressure wi = qp(zi)·cpi (5.2) acts at
//! the same time (7.2.9(1)), with zi = ze here. The structural factor cs·cd
//! multiplies the external pressures (5.5) but not the internal ones (5.6).
//! Where a table gives two values (positive and negative), the cases with
//! all positive and all negative values of a face are considered; for
//! duopitch roofs at θ = 0° the four combinations of the two faces (Table
//! 7.4a NOTE 1). Linear interpolation between values of the same sign
//! (NOTE 2; the 0.0 entries are for interpolation). Roofs with |α| < 5° are
//! flat roofs (7.2.3(1), Table 7.4a NOTE 2).
//!
//! Source: BS EN 1991-1-4:2005+A1:2010 (with AC:2010), Tables 7.2, 7.3a,
//! 7.3b, 7.4a, 7.4b and Figures 7.6–7.8, read from the published text; see
//! `docs/research/verified-facts.md`. A National Annex may change zones and
//! values (A1 made them NDPs): the recommended values are used.

use super::profile;
use crate::snow::roof::{RoofGeometry, Shape, Side};
use crate::trace::{TraceSection, TraceUnit};
use crate::wind::common::roof::{Signed, Zone, clip, locate, side_normal};
use crate::wind::common::{WindDirectionResult, WindStoreys};
use keystone_core::wind::{En1991Wind, RoofOptions};

/// Pitch angles of Tables 7.3 and 7.4 (positive pitches only).
const ALPHA: [f64; 6] = [5.0, 15.0, 30.0, 45.0, 60.0, 75.0];

/// A table cell: one value, or the negative and the positive value.
type Cell = &'static [f64];

/// Table 7.3a, θ = 0°: F, G, H.
const MONO_0: [[Cell; 6]; 3] = [
    [&[-1.7, 0.0], &[-0.9, 0.2], &[-0.5, 0.7], &[-0.0, 0.7], &[0.7], &[0.8]],
    [&[-1.2, 0.0], &[-0.8, 0.2], &[-0.5, 0.7], &[-0.0, 0.7], &[0.7], &[0.8]],
    [&[-0.6, 0.0], &[-0.3, 0.2], &[-0.2, 0.4], &[-0.0, 0.6], &[0.7], &[0.8]],
];
/// Table 7.3a, θ = 180°: F, G, H.
const MONO_180: [[Cell; 6]; 3] = [
    [&[-2.3], &[-2.5], &[-1.1], &[-0.6], &[-0.5], &[-0.5]],
    [&[-1.3], &[-1.3], &[-0.8], &[-0.5], &[-0.5], &[-0.5]],
    [&[-0.8], &[-0.9], &[-0.8], &[-0.7], &[-0.5], &[-0.5]],
];
/// Table 7.3b, θ = 90°: Fup, Flow, G, H, I.
const MONO_90: [[Cell; 6]; 5] = [
    [&[-2.1], &[-2.4], &[-2.1], &[-1.5], &[-1.2], &[-1.2]],
    [&[-2.1], &[-1.6], &[-1.3], &[-1.3], &[-1.2], &[-1.2]],
    [&[-1.8], &[-1.9], &[-1.5], &[-1.4], &[-1.2], &[-1.2]],
    [&[-0.6], &[-0.8], &[-1.0], &[-1.0], &[-1.0], &[-1.0]],
    [&[-0.5], &[-0.7], &[-0.8], &[-0.9], &[-0.7], &[-0.5]],
];
/// Table 7.4a, θ = 0°, positive pitches: F, G, H, I, J.
const DUO_0: [[Cell; 6]; 5] = [
    [&[-1.7, 0.0], &[-0.9, 0.2], &[-0.5, 0.7], &[-0.0, 0.7], &[0.7], &[0.8]],
    [&[-1.2, 0.0], &[-0.8, 0.2], &[-0.5, 0.7], &[-0.0, 0.7], &[0.7], &[0.8]],
    [&[-0.6, 0.0], &[-0.3, 0.2], &[-0.2, 0.4], &[-0.0, 0.6], &[0.7], &[0.8]],
    [&[-0.6], &[-0.4, 0.0], &[-0.4, 0.0], &[-0.2, 0.0], &[-0.2], &[-0.2]],
    [&[-0.6, 0.2], &[-1.0, 0.0], &[-0.5, 0.0], &[-0.3, 0.0], &[-0.3], &[-0.3]],
];
/// Table 7.4b, θ = 90°, positive pitches: F, G, H, I.
const DUO_90: [[Cell; 6]; 4] = [
    [&[-1.6], &[-1.3], &[-1.1], &[-1.1], &[-1.1], &[-1.1]],
    [&[-1.3], &[-1.3], &[-1.4], &[-1.4], &[-1.2], &[-1.2]],
    [&[-0.7], &[-0.6], &[-0.8], &[-0.9], &[-0.8], &[-0.8]],
    [&[-0.6], &[-0.5], &[-0.5], &[-0.5], &[-0.5], &[-0.5]],
];
/// Table 7.2 cpe,10, F, G, H for sharp eaves and parapets hp/h = 0.025, 0.05, 0.10 (I: ±0.2).
const FLAT: [(f64, [f64; 3]); 4] = [(0.0, [-1.8, -1.2, -0.7]), (0.025, [-1.6, -1.1, -0.7]), (0.05, [-1.4, -0.9, -0.7]), (0.10, [-1.2, -0.8, -0.7])];

fn cell(c: Cell) -> Signed {
    match c {
        [v] => Signed::of(*v),
        [n, p] => Signed { neg: Some(*n), pos: Some(*p) },
        _ => unreachable!(),
    }
}

/// A zone's cell at pitch α (5° … 75°), interpolated by the sign rule.
fn at_pitch(row: &[Cell; 6], alpha: f64) -> Signed {
    let (i, t) = locate(&ALPHA, alpha);
    if t == 0.0 { cell(row[i]) } else { Signed::lerp(cell(row[i]), cell(row[i + 1]), t) }
}

/// The value of a cell in the case with all negative (`positive` false) or
/// all positive values of a face; a cell with one sign gives that value.
fn pick(s: Signed, positive: bool) -> f64 {
    if positive { s.pos.or(s.neg).unwrap_or(0.0) } else { s.neg.or(s.pos).unwrap_or(0.0) }
}

fn two_valued(s: &[Signed]) -> bool {
    s.iter().any(|c| c.neg.is_some() && c.pos.is_some() && c.neg != c.pos)
}

/// Flat roof F, G, H for hp/h (Table 7.2, NOTE 1 interpolation). Below
/// 0.025 the sharp-eaves values and above 0.10 the 0.10 values are used
/// (the table gives no rule there; both are on the safe side of the range).
pub fn flat_fgh(hp_h: f64) -> [f64; 3] {
    if hp_h <= 0.0 {
        return FLAT[0].1;
    }
    if hp_h < FLAT[1].0 {
        return FLAT[0].1;
    }
    if hp_h >= FLAT[3].0 {
        return FLAT[3].1;
    }
    let grid = [FLAT[1].0, FLAT[2].0, FLAT[3].0];
    let (i, t) = locate(&grid, hp_h);
    let (a, b) = (FLAT[i + 1].1, FLAT[(i + 2).min(3)].1);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// What a roof needs for its pressures.
pub struct Context<'a> {
    g: &'a RoofGeometry,
    storeys: &'a WindStoreys,
    /// Height of the roof above the ground h: the highest point (roof level for flat roofs), m.
    pub h: f64,
    /// Reference height ze (h, or h + hp for flat roofs with a parapet), m.
    pub ze: f64,
    /// qp(ze), Pa.
    pub qp: f64,
    /// Parapet height over h for flat roofs.
    pub hp_h: f64,
    flat: bool,
    /// The roof options (parapet, friction).
    opts: RoofOptions,
}

impl<'a> Context<'a> {
    pub fn new(p: &En1991Wind, g: &'a RoofGeometry, storeys: &'a WindStoreys, opts: &RoofOptions, tr: &mut TraceSection) -> Result<Self, String> {
        let l = TraceUnit::Length;
        let n = TraceUnit::Dimensionless;
        let steepest = g.sides.iter().map(|s| s.pitch).fold(0.0, f64::max);
        if steepest > 75.0 {
            return Err(format!("a slope of {steepest:.1}° is steeper than the 75° of Tables 7.3 and 7.4"));
        }
        let flat = g.shape == Shape::Flat || steepest < 5.0;
        tr.note(format!(
            "{} roof, ridge along {}, plan {:.3} × {:.3} m; {}{}.",
            g.shape.label(),
            ["Y", "X"][g.axis.across()],
            g.u[1] - g.u[0],
            g.along[1] - g.along[0],
            g.sides.iter().map(|s| format!("{} α = {:.2}°", s.name, s.pitch)).collect::<Vec<_>>().join(", "),
            if flat && g.shape != Shape::Flat { " — below 5°: flat roof values (7.2.3(1), Table 7.4a NOTE 2)" } else { "" }
        ));
        let top = g.sides.iter().map(|s| s.z_ridge).fold(f64::NEG_INFINITY, f64::max);
        let h = tr.value("Fig. 7.6–7.8", "Height of the roof's highest point above the ground", "h", "{zt} − {zb}", &[("zt", top, l), ("zb", storeys.base, l)], top - storeys.base, l);
        let hp = if flat { opts.parapet.max(0.0) } else { 0.0 };
        let ze = if hp > 0.0 {
            tr.input("7.2.3(3)", "Parapet height", "hp", hp, l);
            tr.value("7.2.3(3)", "Reference height of a flat roof with parapets", "ze", "{h} + {hp}", &[("h", h, l), ("hp", hp, l)], h + hp, l)
        } else {
            tr.value("7.2.3(3), 7.2.4(2), 7.2.5(2)", "Reference height", "ze", "{h}", &[("h", h, l)], h, l)
        };
        let pz = profile::profile(p, ze);
        let qp = tr.value("4.8", "Peak velocity pressure at ze", "qp(ze)", "(1 + 7·{Iv})·0.5·{ρ}·({vm})²", &[("Iv", pz.iv, n), ("ρ", p.rho, n), ("vm", pz.vm, TraceUnit::Velocity)], pz.qp, TraceUnit::Pressure);
        let hp_h = if hp > 0.0 { tr.value("Table 7.2", "Parapet ratio", "hp/h", "{hp}/{h}", &[("hp", hp, l), ("h", h, l)], hp / h, n) } else { 0.0 };
        if hp > 0.0 && hp_h < 0.025 {
            tr.note("hp/h below 0.025: Table 7.2 gives no values; the sharp-eaves values are used (on the safe side).");
        } else if hp_h > 0.10 {
            tr.note("hp/h above 0.10: Table 7.2 gives no values; the hp/h = 0.10 values are used.");
        }
        if hp > 0.0 {
            tr.note("e and hp/h use h to the roof level, without the parapet (Figure 7.6 does not say; SCI/SBE MSB03 Appendix A does so). The parapet itself (7.4, Table 7.9) is not loaded.");
        }
        tr.note("Pressures per 5.1/5.2: we = cs·cd·qp(ze)·cpe,10 (cs·cd on the external pressure, 5.5), wi = qp(zi)·cpi with zi = ze (7.2.9(7)); net = we − wi, positive towards the surface. cpe,10 (loaded areas of 10 m² or more) is used for the structure.");
        Ok(Self { g, storeys, h, ze, qp, hp_h, flat, opts: opts.clone() })
    }

    /// Internal pressure on the roof for the two cpi values (Pa, positive outward).
    pub fn internal(&self, opts: &RoofOptions, tr: &mut TraceSection) -> [f64; 2] {
        if !opts.internal {
            return [0.0, 0.0];
        }
        let n = TraceUnit::Dimensionless;
        let pr = TraceUnit::Pressure;
        tr.note("7.2.9(6) NOTE 2: where μ cannot be estimated, cpi is the more onerous of +0.2 and −0.3; both are generated.");
        let a = tr.value("5.2", "Internal pressure, positive cpi", "wi+", "{qp}·{cpi}", &[("qp", self.qp, pr), ("cpi", opts.cpi[0], n)], self.qp * opts.cpi[0], pr);
        let b = tr.value("5.2", "Internal pressure, negative cpi", "wi−", "{qp}·{cpi}", &[("qp", self.qp, pr), ("cpi", opts.cpi[1], n)], self.qp * opts.cpi[1], pr);
        [a, b]
    }

    /// The external roof zones for wind along `dr.direction` towards `sign`,
    /// one list per case (most suction first).
    pub fn variants(&self, dr: &WindDirectionResult, sign: f64, tr: &mut TraceSection) -> Result<Vec<Vec<Zone>>, String> {
        let g = self.g;
        let d = dr.direction;
        let l = TraceUnit::Length;
        let towards = format!("wind towards {}{}", if sign < 0.0 { "−" } else { "+" }, d.label());
        let b = self.storeys.crosswind(d);
        let e = tr.value("Fig. 7.6–7.8", &format!("Zone size ({towards})"), "e", "min({b}, 2·{h})", &[("b", b, l), ("h", self.h, l)], b.min(2.0 * self.h), l);
        let q = dr.factor * self.qp;
        let along_wind = d.index();
        let normal = along_wind == g.axis.across();
        // Wind axis (w) and crosswind axis (c) ranges in plan.
        let (w, c) = if normal { (g.u, g.along) } else { (g.along, g.u) };
        let plus = sign > 0.0;
        // A rectangle at distance x0…x1 from the upwind edge and c0…c1 across.
        let rect = |x: [f64; 2], cc: [f64; 2]| -> ([f64; 2], [f64; 2]) {
            let x1 = x[1].min(w[1] - w[0]);
            let ws = if plus { [w[0] + x[0], w[0] + x1] } else { [w[1] - x1, w[1] - x[0]] };
            if normal { (ws, cc) } else { (cc, ws) }
        };
        let width = c[1] - c[0];
        let f = (0.25 * e).min(0.5 * width);
        let mk = |name: &str, x: [f64; 2], cc: [f64; 2], cp: f64| -> Option<Zone> {
            if x[0] >= (w[1] - w[0]) - 1e-9 || x[1] - x[0] <= 1e-9 || cc[1] - cc[0] <= 1e-9 {
                return None;
            }
            let (u, v) = rect(x, cc);
            Some(Zone::rect(name, u, v, cp, q * cp))
        };
        // F at both crosswind edges and G between, e/10 deep, plus what follows.
        let edge = |fv: [f64; 2], gv: f64| -> Vec<Option<Zone>> {
            vec![
                mk("F", [0.0, 0.1 * e], [c[0], c[0] + f], fv[0]),
                mk("F", [0.0, 0.1 * e], [c[1] - f, c[1]], fv[1]),
                mk("G", [0.0, 0.1 * e], [c[0] + f, c[1] - f], gv),
            ]
        };
        let windward_side = |s: &Side| side_normal(g.axis, s)[along_wind] * sign < 0.0;
        let mut out: Vec<Vec<Zone>> = Vec::new();
        if self.flat {
            let [cf, cg, ch] = flat_fgh(self.hp_h);
            tr.note(format!("{towards}: flat roof (7.2.3, Figure 7.6): F {cf:.3}, G {cg:.3}, H {ch:.3}, I +0.2 and −0.2 (both considered, Table 7.2 NOTE 3)."));
            for ci in [-0.2, 0.2] {
                let mut z = edge([cf, cf], cg);
                z.push(mk("H", [0.1 * e, 0.5 * e], c, ch));
                z.push(mk("I", [0.5 * e, f64::INFINITY], c, ci));
                out.push(z.into_iter().flatten().collect());
            }
        } else if g.shape == Shape::Hip {
            out = self.hip_zones(dr, sign, e, q, &towards, tr)?;
        } else if g.shape == Shape::Monopitch {
            let s = &g.sides[0];
            let a = s.pitch;
            if normal {
                let windward = windward_side(s);
                let (tab, theta) = if windward { (&MONO_0, "0°") } else { (&MONO_180, "180°") };
                let cells: Vec<Signed> = tab.iter().map(|r| at_pitch(r, a)).collect();
                let cases: &[bool] = if two_valued(&cells) { &[false, true] } else { &[false] };
                for &positive in cases {
                    let v: Vec<f64> = cells.iter().map(|c| pick(*c, positive)).collect();
                    tr.note(format!(
                        "{towards}: monopitch, θ = {theta} (Table 7.3a), α = {a:.2}°{}: F {:.3}, G {:.3}, H {:.3}.",
                        if cases.len() > 1 { if positive { ", positive values" } else { ", negative values" } } else { "" },
                        v[0],
                        v[1],
                        v[2]
                    ));
                    let mut z = edge([v[0], v[0]], v[1]);
                    z.push(mk("H", [0.1 * e, f64::INFINITY], c, v[2]));
                    out.push(z.into_iter().flatten().collect());
                }
            } else {
                let v: Vec<f64> = MONO_90.iter().map(|r| pick(at_pitch(r, a), false)).collect();
                tr.note(format!(
                    "{towards}: monopitch, θ = 90° (Table 7.3b), α = {a:.2}°: Fup {:.3}, Flow {:.3}, G {:.3}, H {:.3}, I {:.3}.",
                    v[0], v[1], v[2], v[3], v[4]
                ));
                // The high edge of the slope is at u[1] when it rises towards +u.
                let (low, high) = if s.high_at_end { (v[1], v[0]) } else { (v[0], v[1]) };
                let mut z = vec![
                    mk(if s.high_at_end { "Flow" } else { "Fup" }, [0.0, 0.1 * e], [c[0], c[0] + f], low),
                    mk(if s.high_at_end { "Fup" } else { "Flow" }, [0.0, 0.1 * e], [c[1] - f, c[1]], high),
                    mk("G", [0.0, 0.1 * e], [c[0] + f, c[1] - f], v[2]),
                ];
                z.push(mk("H", [0.1 * e, 0.5 * e], c, v[3]));
                z.push(mk("I", [0.5 * e, f64::INFINITY], c, v[4]));
                out.push(z.into_iter().flatten().collect());
            }
        } else if normal {
            // Duopitch, θ = 0°: upwind face F, G, H; downwind face J, I.
            let up = g.sides.iter().find(|s| windward_side(s)).unwrap_or(&g.sides[0]);
            let down = g.sides.iter().find(|s| !windward_side(s)).unwrap_or(&g.sides[1]);
            let cu: Vec<Signed> = DUO_0[..3].iter().map(|r| at_pitch(r, up.pitch)).collect();
            let cd: Vec<Signed> = DUO_0[3..].iter().map(|r| at_pitch(r, down.pitch)).collect();
            let up_cases: &[bool] = if two_valued(&cu) { &[false, true] } else { &[false] };
            let down_cases: &[bool] = if two_valued(&cd) { &[false, true] } else { &[false] };
            let ridge = g.ridge().unwrap_or(0.5 * (w[0] + w[1]));
            // Distances from the upwind edge to the ridge and the end.
            let to_ridge = if plus { ridge - w[0] } else { w[1] - ridge };
            for &pu in up_cases {
                for &pd in down_cases {
                    let vu: Vec<f64> = cu.iter().map(|c| pick(*c, pu)).collect();
                    let vd: Vec<f64> = cd.iter().map(|c| pick(*c, pd)).collect();
                    tr.note(format!(
                        "{towards}: duopitch, θ = 0° (Table 7.4a), upwind α = {:.2}°{}: F {:.3}, G {:.3}, H {:.3}; downwind α = {:.2}°{}: I {:.3}, J {:.3}.",
                        up.pitch,
                        if up_cases.len() > 1 { if pu { " (largest)" } else { " (smallest)" } } else { "" },
                        vu[0],
                        vu[1],
                        vu[2],
                        down.pitch,
                        if down_cases.len() > 1 { if pd { " (largest)" } else { " (smallest)" } } else { "" },
                        vd[0],
                        vd[1]
                    ));
                    let mut z = vec![
                        mk("F", [0.0, (0.1 * e).min(to_ridge)], [c[0], c[0] + f], vu[0]),
                        mk("F", [0.0, (0.1 * e).min(to_ridge)], [c[1] - f, c[1]], vu[0]),
                        mk("G", [0.0, (0.1 * e).min(to_ridge)], [c[0] + f, c[1] - f], vu[1]),
                        mk("H", [(0.1 * e).min(to_ridge), to_ridge], c, vu[2]),
                        mk("J", [to_ridge, to_ridge + 0.1 * e], c, vd[1]),
                        mk("I", [to_ridge + 0.1 * e, f64::INFINITY], c, vd[0]),
                    ];
                    z.retain(|x| x.is_some());
                    out.push(z.into_iter().flatten().collect());
                }
            }
            if out.len() > 1 {
                tr.note("Table 7.4a NOTE 1: the largest or smallest values of F, G, H are combined with the largest or smallest values of I, J; no mixing of signs on one face.");
            }
        } else {
            // Duopitch, θ = 90°: F, G, H, I on each face by its own pitch.
            let mut z = Vec::new();
            for s in &g.sides {
                let v: Vec<f64> = DUO_90.iter().map(|r| pick(at_pitch(r, s.pitch), false)).collect();
                tr.note(format!("{towards}: duopitch, θ = 90° (Table 7.4b), {} α = {:.2}°: F {:.3}, G {:.3}, H {:.3}, I {:.3}.", s.name, s.pitch, v[0], v[1], v[2], v[3]));
                // Crosswind is u here: F at the eave of this face, G towards the ridge.
                let eave_low = !s.high_at_end; // the eave is at u[0] when the face rises towards +u
                let fs = f.min(s.u[1] - s.u[0]);
                let (fr, gr) = if eave_low { ([s.u[0], s.u[0] + fs], [s.u[0] + fs, s.u[1]]) } else { ([s.u[1] - fs, s.u[1]], [s.u[0], s.u[1] - fs]) };
                z.push(mk("F", [0.0, 0.1 * e], fr, v[0]));
                z.push(mk("G", [0.0, 0.1 * e], gr, v[1]));
                z.push(mk("H", [0.1 * e, 0.5 * e], s.u, v[2]));
                z.push(mk("I", [0.5 * e, f64::INFINITY], s.u, v[3]));
            }
            out.push(z.into_iter().flatten().collect());
        }
        // Friction on the roof surfaces parallel to the wind (7.5).
        if let Some(cfr) = self.opts.friction {
            if let Some(f) = self.friction_zone(dr, sign, cfr, &towards, tr) {
                for v in &mut out {
                    v.push(f.clone());
                }
            }
        }
        if self.opts.parapet > 0.0 && self.flat {
            self.parapet_pressures(dr, &towards, tr);
        }
        Ok(out)
    }

    /// EN 1991-1-4 7.5: friction cfr·qp(ze) on the roof beyond min(2b, 4h)
    /// from the upwind edge (Figure 7.22), where the roof is parallel to the
    /// wind (flat, or wind along the ridge), unless the surfaces parallel to
    /// the wind are at most 4 × those perpendicular to it (5.3(4)).
    fn friction_zone(&self, dr: &WindDirectionResult, sign: f64, cfr: f64, towards: &str, tr: &mut TraceSection) -> Option<Zone> {
        let g = self.g;
        let d = dr.direction;
        let l = TraceUnit::Length;
        let n = TraceUnit::Dimensionless;
        let normal = d.index() == g.axis.across();
        if normal && !self.flat {
            tr.note(format!("{towards}: friction (7.5) acts on surfaces parallel to the wind; the slopes face the wind, none generated."));
            return None;
        }
        let b = self.storeys.crosswind(d);
        let len = self.storeys.alongwind(d);
        let hw = self.storeys.height();
        let roof_area: f64 = g.faces().iter().map(|f| keystone_core::polygon::signed_area(&f.poly).abs() / f.pitch.to_radians().cos()).sum();
        let apa = tr.value("5.3(4)", &format!("Surfaces parallel to the wind ({towards}): roof and two side walls"), "Apa", "{Aroof} + 2·{h}·{d}", &[("Aroof", roof_area, TraceUnit::Area), ("h", hw, l), ("d", len, l)], roof_area + 2.0 * hw * len, TraceUnit::Area);
        let ape = tr.value("5.3(4)", "Surfaces perpendicular to the wind: windward and leeward walls", "Ape", "2·{h}·{b}", &[("h", hw, l), ("b", b, l)], 2.0 * hw * b, TraceUnit::Area);
        if apa <= 4.0 * ape {
            tr.note(format!("{towards}: Apa ≤ 4·Ape, friction may be disregarded (5.3(4))."));
            return None;
        }
        let start = tr.value("7.5(3), Fig. 7.22", "Friction acts beyond", "xfr", "min(2·{b}, 4·{h})", &[("b", b, l), ("h", self.h, l)], (2.0 * b).min(4.0 * self.h), l);
        let (w, c) = if normal { (g.u, g.along) } else { (g.along, g.u) };
        if start >= w[1] - w[0] {
            tr.note(format!("{towards}: the roof is shorter than min(2b, 4h): no friction area."));
            return None;
        }
        let run = if sign > 0.0 { [w[0] + start, w[1]] } else { [w[0], w[1] - start] };
        let (u, v) = if normal { (run, c) } else { (c, run) };
        let t = tr.value("5.3(3), Eq. 5.7", &format!("Friction per area ({towards})"), "cfr·qp", "{cfr}·{qp}", &[("cfr", cfr, n), ("qp", self.qp, TraceUnit::Pressure)], cfr * self.qp, TraceUnit::Pressure);
        let mut wind = [0.0; 3];
        wind[d.index()] = sign;
        Some(Zone { name: "friction".into(), u, v, cp: cfr, p: 0.0, poly: None, friction: t, wind })
    }

    /// EN 1991-1-4 7.4.1: the net pressures of a parapet (free-standing
    /// wall with return corners, Table 7.9, ze = h + hp) for its own design.
    fn parapet_pressures(&self, dr: &WindDirectionResult, towards: &str, tr: &mut TraceSection) {
        let n = TraceUnit::Dimensionless;
        let l = TraceUnit::Length;
        let hp = self.opts.parapet;
        let phi = self.opts.parapet_solidity.clamp(0.8, 1.0);
        let len = self.storeys.crosswind(dr.direction);
        // Table 7.9 with return corners: φ = 1: A 2.1, B 1.8, C 1.4, D 1.2; φ = 0.8: 1.2.
        let t = (phi - 0.8) / 0.2;
        let cp = [2.1, 1.8, 1.4, 1.2].map(|c: f64| 1.2 + (c - 1.2) * t);
        let bounds = [0.0, 0.3 * hp, 2.0 * hp, 4.0 * hp, f64::INFINITY];
        let mut total = 0.0;
        let mut parts = Vec::new();
        for (k, name) in ["A", "B", "C", "D"].iter().enumerate() {
            let (a, b) = (bounds[k].min(len), bounds[k + 1].min(len));
            if b <= a {
                continue;
            }
            let w = dr.factor * cp[k] * self.qp;
            total += w * hp * (b - a);
            parts.push(format!("{name} ({a:.2}…{b:.2} m) cp,net {:.2}, {:.3} kN/m²", cp[k], w / 1e3));
        }
        tr.input("7.4.1, Table 7.9", "Solidity ratio of the parapet", "φ", phi, n);
        tr.note(format!(
            "Parapet across the wind ({towards}, 7.4.1, Table 7.9 with return corners, zones from its free end, ze = h + hp): {}; net force on one {:.2} m long parapet from one end {:.2} kN (cs·cd·qp(ze)·cp,net·hp·l). For the parapet's own design; EN 1991-1-4 gives no rule adding it to the storey forces, so it is not applied.",
            parts.join(", "),
            len,
            total / 1e3
        ));
        let _ = l;
    }

    /// EN 1991-1-4 7.2.6 hipped roofs (Figure 7.9, Table 7.5): zones F, G,
    /// H on the windward slope, L and M on the hip ends (or the main slopes
    /// for wind along the ridge), K, J and I (N) downwind; cpe,10 by the
    /// pitch of the windward slope (NOTE 3). Zone K behind the ridge is
    /// drawn without a dimension; it is taken e/20 wide, as the figure
    /// draws it and as the published Tedds calculation (Sachpazis 2014)
    /// gives its area.
    fn hip_zones(&self, dr: &WindDirectionResult, sign: f64, e: f64, q: f64, towards: &str, tr: &mut TraceSection) -> Result<Vec<Vec<Zone>>, String> {
        let g = self.g;
        let h = g.hip.as_ref().ok_or("no hip")?;
        let plus = sign > 0.0;
        let normal = dr.direction.index() == g.axis.across();
        let (u0, u1, v0, v1) = (g.u[0], g.u[1], g.along[0], g.along[1]);
        // Local frame: x along the wind from the upwind edge, y across it.
        let to_local = |p: [f64; 2]| -> [f64; 2] {
            if normal {
                [if plus { p[0] - u0 } else { u1 - p[0] }, p[1] - v0]
            } else {
                [if plus { p[1] - v0 } else { v1 - p[1] }, p[0] - u0]
            }
        };
        let to_roof = |p: [f64; 2]| -> [f64; 2] {
            if normal {
                [if plus { u0 + p[0] } else { u1 - p[0] }, v0 + p[1]]
            } else {
                [u0 + p[1], if plus { v0 + p[0] } else { v1 - p[0] }]
            }
        };
        let faces = g.faces();
        let local = |k: usize| -> Vec<[f64; 2]> { faces[k].poly.iter().map(|&p| to_local(p)).collect() };
        let (depth, width) = if normal { (u1 - u0, v1 - v0) } else { (v1 - v0, u1 - u0) };
        // Half-plane helpers: keep x ≤ c, x ≥ c, and the side of the line through `p` along `dir` that holds `q`.
        let below = |poly: &[[f64; 2]], c: f64| clip(poly, 1.0, 0.0, c);
        let above = |poly: &[[f64; 2]], c: f64| clip(poly, -1.0, 0.0, -c);
        let y_below = |poly: &[[f64; 2]], c: f64| clip(poly, 0.0, 1.0, c);
        let y_above = |poly: &[[f64; 2]], c: f64| clip(poly, 0.0, -1.0, -c);
        let side = |poly: &[[f64; 2]], p: [f64; 2], dir: [f64; 2], q: [f64; 2], keep: bool| {
            // n = (dir.y, −dir.x); the side of q is where n·(x − p) has q's sign.
            let nrm = [dir[1], -dir[0]];
            let s = nrm[0] * (q[0] - p[0]) + nrm[1] * (q[1] - p[1]);
            let (a, b) = if (s > 0.0) == keep { (-nrm[0], -nrm[1]) } else { (nrm[0], nrm[1]) };
            clip(poly, a, b, a * p[0] + b * p[1])
        };
        let mut named: Vec<(&str, Vec<[f64; 2]>)> = Vec::new();
        let (windward_face, pitch) = if normal {
            let wf = if plus { 0 } else { 1 };
            let lf = 1 - wf;
            let (wpoly, lpoly) = (local(wf), local(lf));
            // Ridge in local coordinates.
            let rx = if plus { h.ridge - u0 } else { u1 - h.ridge };
            let (r0, r1) = (h.ridge_v[0] - v0, h.ridge_v[1] - v0);
            let (e10, e4) = (0.1 * e, 0.25 * e);
            let strip = below(&wpoly, e10);
            named.push(("F", y_below(&strip, e4)));
            named.push(("F", y_above(&strip, width - e4)));
            named.push(("G", y_above(&y_below(&strip, width - e4), e4)));
            named.push(("H", above(&wpoly, e10)));
            // Hip ends: L along the windward hip, M the rest.
            for (k, corner, ridge_end, eave_pt) in [(2usize, [0.0, 0.0], [rx, r0], [e10, 0.0]), (3, [0.0, width], [rx, r1], [e10, width])] {
                let poly = local(k);
                let dir = [ridge_end[0] - corner[0], ridge_end[1] - corner[1]];
                named.push(("L", side(&poly, eave_pt, dir, corner, true)));
                named.push(("M", side(&poly, eave_pt, dir, corner, false)));
            }
            // Leeward slope: K behind the ridge, J along the leeward hips, I the rest.
            let kx = rx + 0.05 * e;
            named.push(("K", below(&lpoly, kx)));
            let rest = above(&lpoly, kx);
            let j_low = ([depth, 0.0], [rx - depth, r0], [depth, e10]);
            let j_high = ([depth, width], [rx - depth, r1 - width], [depth, width - e10]);
            let j0 = side(&rest, j_low.2, j_low.1, j_low.0, true);
            let not_j0 = side(&rest, j_low.2, j_low.1, j_low.0, false);
            let j1 = side(&not_j0, j_high.2, j_high.1, j_high.0, true);
            let i = side(&not_j0, j_high.2, j_high.1, j_high.0, false);
            named.push(("J", j0));
            named.push(("J", j1));
            named.push(("I", i));
            (wf, faces[wf].pitch)
        } else {
            let (up, down) = if plus { (2usize, 3usize) } else { (3, 2) };
            let (xr0, xr1) = if plus { (h.ridge_v[0] - v0, h.ridge_v[1] - v0) } else { (v1 - h.ridge_v[1], v1 - h.ridge_v[0]) };
            let ry = h.ridge - u0;
            let (e10, e4, e2) = (0.1 * e, 0.25 * e, 0.5 * e);
            let upoly = local(up);
            let strip = below(&upoly, e10);
            named.push(("F", y_below(&strip, e4)));
            named.push(("F", y_above(&strip, width - e4)));
            named.push(("G", y_above(&y_below(&strip, width - e4), e4)));
            named.push(("H", above(&upoly, e10)));
            for (k, corner, eave_pt) in [(0usize, [0.0, 0.0], [e10, 0.0]), (1, [0.0, width], [e10, width])] {
                let poly = local(k);
                let dir = [xr0 - corner[0], ry - corner[1]];
                named.push(("L", side(&poly, eave_pt, dir, corner, true)));
                let rest = side(&poly, eave_pt, dir, corner, false);
                named.push(("M", below(&rest, e2)));
                named.push(("N", above(&rest, e2)));
            }
            let dpoly = local(down);
            let dir0 = [xr1 - depth, ry];
            let dir1 = [xr1 - depth, ry - width];
            let j0 = side(&dpoly, [depth, e10], dir0, [depth, 0.0], true);
            let rest = side(&dpoly, [depth, e10], dir0, [depth, 0.0], false);
            let j1 = side(&rest, [depth, width - e10], dir1, [depth, width], true);
            let i = side(&rest, [depth, width - e10], dir1, [depth, width], false);
            named.push(("J", j0));
            named.push(("J", j1));
            named.push(("I", i));
            (up, faces[up].pitch)
        };
        let _ = windward_face;
        if pitch < 5.0 {
            return Err("a hipped roof flatter than 5° (Table 7.5 starts at 5°)".into());
        }
        let col = |z: &str| ["F", "G", "H", "I", "J", "K", "L", "M", "N"].iter().position(|x| *x == z).unwrap();
        let cells: Vec<Signed> = HIP.iter().map(|r| at_pitch(r, pitch)).collect();
        let cases: &[bool] = if two_valued(&cells[..3]) { &[false, true] } else { &[false] };
        let mut out = Vec::new();
        for &positive in cases {
            let vals: Vec<f64> = cells.iter().map(|c| pick(*c, positive)).collect();
            tr.note(format!(
                "{towards}: hipped roof, θ = {} (Table 7.5), pitch of the windward slope {pitch:.2}° (NOTE 3){}: F {:.3}, G {:.3}, H {:.3}, I {:.3}, J {:.3}, K {:.3}, L {:.3}, M {:.3}, N {:.3}.",
                if normal { "0°" } else { "90°" },
                if cases.len() > 1 { if positive { ", positive values" } else { ", negative values" } } else { "" },
                vals[0], vals[1], vals[2], vals[3], vals[4], vals[5], vals[6], vals[7], vals[8]
            ));
            let zones: Vec<Zone> = named
                .iter()
                .filter(|(_, p)| p.len() >= 3 && keystone_core::polygon::signed_area(p).abs() > 1e-9 * depth * width)
                .map(|(name, p)| {
                    let cp = vals[col(name)];
                    Zone::polygon(*name, p.iter().map(|&x| to_roof(x)).collect(), cp, q * cp)
                })
                .collect();
            out.push(zones);
        }
        if normal {
            tr.note("Zone K behind the ridge is not dimensioned in Figure 7.9: taken e/20 wide (as drawn; the Tedds calculation of Sachpazis (2014) gives the same areas).");
        }
        Ok(out)
    }
}

/// Table 7.5 (recommended values), cpe,10 for F, G, H, I, J, K, L, M, N over
/// the pitches 5°, 15°, 30°, 45°, 60°, 75°.
const HIP: [[Cell; 6]; 9] = [
    [&[-1.7, 0.0], &[-0.9, 0.2], &[-0.5, 0.5], &[-0.0, 0.7], &[0.7], &[0.8]],
    [&[-1.2, 0.0], &[-0.8, 0.2], &[-0.5, 0.7], &[-0.0, 0.7], &[0.7], &[0.8]],
    [&[-0.6, 0.0], &[-0.3, 0.2], &[-0.2, 0.4], &[-0.0, 0.6], &[0.7], &[0.8]],
    [&[-0.3], &[-0.5], &[-0.4], &[-0.3], &[-0.3], &[-0.3]],
    [&[-0.6], &[-1.0], &[-0.7], &[-0.6], &[-0.6], &[-0.6]],
    [&[-0.6], &[-1.2], &[-0.5], &[-0.3], &[-0.3], &[-0.3]],
    [&[-1.2], &[-1.4], &[-1.4], &[-1.3], &[-1.2], &[-1.2]],
    [&[-0.6], &[-0.6], &[-0.8], &[-0.8], &[-0.4], &[-0.4]],
    [&[-0.4], &[-0.3], &[-0.2], &[-0.2], &[-0.2], &[-0.2]],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_values_and_interpolation() {
        // Table 7.4b at 14° (SBE SSB03 Appendix B: −1.33, −1.3, −0.61, −0.51 → printed −1.3, −1.3, −0.6, −0.5).
        let v: Vec<f64> = DUO_90.iter().map(|r| pick(at_pitch(r, 14.0), false)).collect();
        assert!((v[0] + 1.33).abs() < 1e-12 && (v[1] + 1.3).abs() < 1e-12 && (v[2] + 0.61).abs() < 1e-12 && (v[3] + 0.51).abs() < 1e-12, "{v:?}");
        // Table 7.4a at 15°: F −0.9 / +0.2, I −0.4 / 0.0, J −1.0 / 0.0.
        let f = at_pitch(&DUO_0[0], 15.0);
        assert_eq!((pick(f, false), pick(f, true)), (-0.9, 0.2));
        let j = at_pitch(&DUO_0[4], 15.0);
        assert_eq!((pick(j, false), pick(j, true)), (-1.0, 0.0));
        // Between 5° and 15° the I zone has only a negative value at 5°: the positive case interpolates from 0.0.
        let i = at_pitch(&DUO_0[3], 10.0);
        assert!((pick(i, false) + 0.5).abs() < 1e-12 && pick(i, true).abs() < 1e-12);
        // Between 45° and 60° F has −0.0 / +0.7 then +0.7.
        let f = at_pitch(&DUO_0[0], 52.5);
        assert!((pick(f, true) - 0.7).abs() < 1e-12 && pick(f, false).abs() < 1e-12);
    }

    #[test]
    fn flat_roof_parapets() {
        assert_eq!(flat_fgh(0.0), [-1.8, -1.2, -0.7]);
        assert_eq!(flat_fgh(0.05), [-1.4, -0.9, -0.7]);
        // SBE MSB03 Appendix A: hp/h = 1.5/33.5 = 0.045 → −1.44, −0.94 (printed rounded −1.4, −0.9).
        let v = flat_fgh(1.5 / 33.5);
        assert!((v[0] + 1.442).abs() < 1e-3 && (v[1] + 0.942).abs() < 1e-3 && (v[2] + 0.7).abs() < 1e-12, "{v:?}");
        assert_eq!(flat_fgh(0.2), [-1.2, -0.8, -0.7]);
        assert_eq!(flat_fgh(0.01), [-1.8, -1.2, -0.7]);
    }
}
