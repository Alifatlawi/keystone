//! ASCE 7-22 roof pressures for the MWFRS, directional procedure (Figure
//! 27.3-1, roof pressure coefficients Cp; Equation 27.3-1).
//!
//! In short (paraphrased): the roof pressure is p = qh·Kd·G·Cp − qi·Kd·(GCpi)
//! (27.3-1) with qh at the mean roof height h. With the wind normal to the
//! ridge and θ ≥ 10°, the windward slope takes Cp from θ and h/L (where the
//! figure lists two values the roof is designed for both) and the leeward
//! slope a single value; for θ < 10° and for wind parallel to the ridge,
//! Cp depends on the horizontal distance from the windward edge (0 to h/2,
//! h/2 to h, h to 2h, beyond 2h), with a second value −0.18 for every band.
//! A monoslope roof is entirely a windward or a leeward surface. Linear
//! interpolation in θ and h/L is permitted between values of the same sign;
//! where no value of the same sign is given, 0.0 is assumed (the 0.0
//! entries of the figure are there for that).
//!
//! Sources: see `docs/research/verified-facts.md` (ASCE 7-22 wind roof
//! pressures). The −1.3 value may be reduced with the area it acts on (note
//! of the figure); the reduction is not applied (conservative).

use super::tables;
use crate::snow::roof::{RoofGeometry, Shape, Side};
use crate::trace::{TraceSection, TraceUnit};
use crate::wind::common::WindDirectionResult;
use crate::wind::common::WindStoreys;
use crate::wind::common::roof::{Signed, Zone, locate, side_normal};
use keystone_core::wind::{Asce7Wind, RoofOptions};

/// Roof slopes θ (degrees) of the windward table.
const THETA: [f64; 7] = [10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 45.0];
/// h/L of the tables.
const HL: [f64; 3] = [0.25, 0.5, 1.0];
/// Windward Cp, first value, rows h/L ≤ 0.25, 0.5, ≥ 1.0 over THETA (θ ≥ 60°: 0.01θ).
const WINDWARD_1: [[f64; 7]; 3] = [
    [-0.7, -0.5, -0.3, -0.2, -0.2, 0.0, 0.0],
    [-0.9, -0.7, -0.4, -0.3, -0.2, -0.2, 0.0],
    [-1.3, -1.0, -0.7, -0.5, -0.3, -0.2, 0.0],
];
/// Windward Cp, second value.
const WINDWARD_2: [[f64; 7]; 3] = [
    [-0.18, 0.0, 0.2, 0.3, 0.3, 0.4, 0.4],
    [-0.18, -0.18, 0.0, 0.2, 0.2, 0.3, 0.4],
    [-0.18, -0.18, -0.18, 0.0, 0.2, 0.2, 0.3],
];
/// Leeward Cp for θ = 10°, 15°, ≥ 20°.
const LEEWARD: [[f64; 3]; 3] = [[-0.3, -0.5, -0.6], [-0.5, -0.5, -0.6], [-0.7, -0.6, -0.6]];
/// Second value of every distance band (θ < 10° and wind parallel to the ridge).
pub const BAND_SECOND: f64 = -0.18;

fn interp_row(row: &[f64], grid: &[f64], x: f64) -> Signed {
    let (i, t) = locate(grid, x);
    if t == 0.0 {
        return Signed::of(row[i]);
    }
    Signed::lerp(Signed::of(row[i]), Signed::of(row[i + 1]), t)
}

fn interp_table<const N: usize>(table: &[[f64; N]; 3], grid: &[f64], x: f64, hl: f64) -> Signed {
    let rows: Vec<Signed> = table.iter().map(|r| interp_row(r, grid, x)).collect();
    let (i, t) = locate(&HL, hl);
    if t == 0.0 { rows[i] } else { Signed::lerp(rows[i], rows[i + 1], t) }
}

/// The windward Cp values for θ ≥ 10° (most negative first; one value
/// where the figure gives one).
pub fn windward(theta: f64, hl: f64) -> Vec<f64> {
    let mut v: Vec<f64> = if theta >= 60.0 {
        // 0.01θ, and 0.8 for slopes over 80° (figure note).
        vec![(0.01 * theta).min(0.8)]
    } else if theta > 45.0 {
        // Between 45° and 60° (0.01θ = 0.6 at 60°, one value).
        let t = (theta - 45.0) / 15.0;
        let at60 = Signed::of(0.6);
        [WINDWARD_1, WINDWARD_2]
            .iter()
            .flat_map(|tab| Signed::lerp(interp_table(tab, &THETA, 45.0, hl), at60, t).values().collect::<Vec<_>>())
            .collect()
    } else {
        [WINDWARD_1, WINDWARD_2].iter().flat_map(|tab| interp_table(tab, &THETA, theta, hl).values().collect::<Vec<_>>()).collect()
    };
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    if v.len() > 2 {
        v = vec![v[0], v[v.len() - 1]];
    }
    v
}

/// The leeward Cp for θ ≥ 10°.
pub fn leeward(theta: f64, hl: f64) -> f64 {
    let s = interp_table(&LEEWARD, &[10.0, 15.0, 20.0], theta, hl);
    s.neg.or(s.pos).unwrap_or(0.0)
}

/// Distance bands from the windward edge for θ < 10° and wind parallel to
/// the ridge: (start, end, first Cp) in units of h, the last band open.
pub fn bands(hl: f64) -> Vec<(f64, f64, f64)> {
    let low = [(0.0, 0.5, -0.9), (0.5, 1.0, -0.9), (1.0, 2.0, -0.5), (2.0, f64::INFINITY, -0.3)];
    let high = |x: f64| if x < 0.5 { -1.3 } else { -0.7 };
    if hl <= 0.5 {
        return low.to_vec();
    }
    if hl >= 1.0 {
        return vec![(0.0, 0.5, -1.3), (0.5, f64::INFINITY, -0.7)];
    }
    let t = (hl - 0.5) / 0.5;
    low.iter().map(|&(a, b, c)| (a, b, c + (high(a) - c) * t)).collect()
}

/// What a roof needs for its pressures.
pub struct Context<'a> {
    p: &'a Asce7Wind,
    g: &'a RoofGeometry,
    storeys: &'a WindStoreys,
    /// Mean roof height above the ground h (m).
    pub h: f64,
    /// Velocity pressure at h (Pa).
    pub qh: f64,
}

impl<'a> Context<'a> {
    pub fn new(p: &'a Asce7Wind, g: &'a RoofGeometry, storeys: &'a WindStoreys, opts: &RoofOptions, tr: &mut TraceSection) -> Self {
        let n = TraceUnit::Dimensionless;
        let l = TraceUnit::Length;
        tr.note(format!(
            "{} roof, ridge along {}, plan {:.3} × {:.3} m; {}.",
            g.shape.label(),
            ["Y", "X"][g.axis.across()],
            g.u[1] - g.u[0],
            g.along[1] - g.along[0],
            g.sides.iter().map(|s| format!("{} θ = {:.2}°", s.name, s.pitch)).collect::<Vec<_>>().join(", ")
        ));
        let eave = g.sides.iter().map(|s| s.z_eave).fold(f64::INFINITY, f64::min);
        let top = g.sides.iter().map(|s| s.z_ridge).fold(f64::NEG_INFINITY, f64::max);
        let steepest = g.sides.iter().map(|s| s.pitch).fold(0.0, f64::max);
        let h = if steepest <= 10.0 {
            tr.value("Fig. 27.3-1", "Mean roof height: the eave height for θ ≤ 10° (figure notation)", "h", "{ze} − {zb}", &[("ze", eave, l), ("zb", storeys.base, l)], eave - storeys.base, l)
        } else {
            tr.value(
                "26.2",
                "Mean roof height (mean of eave and highest point, above the ground)",
                "h",
                "({ze} + {zt})/2 − {zb}",
                &[("ze", eave, l), ("zt", top, l), ("zb", storeys.base, l)],
                0.5 * (eave + top) - storeys.base,
                l,
            )
        };
        let ke = p.ke.unwrap_or_else(|| tables::ground_elevation_factor(p.ground_elevation));
        let kh = tr.value("Table 26.10-1", "Velocity pressure exposure coefficient at h", "Kh", "Kz({h})", &[("h", h, l)], tables::kz(p.exposure, h), n);
        let qh = tr.value(
            "26.10-1",
            "Velocity pressure at the mean roof height",
            "qh",
            "0.613·{Kh}·{Kzt}·{Ke}·({V})²",
            &[("Kh", kh, n), ("Kzt", p.kzt, n), ("Ke", ke, n), ("V", p.v, TraceUnit::Velocity)],
            tables::velocity_pressure(kh, p.kzt, ke, p.v),
            TraceUnit::Pressure,
        );
        tr.note("27.3-1: roof pressure p = qh·Kd·G·Cp − qh·Kd·(GCpi); positive towards the surface, acting normal to it. The −1.3 value is not reduced for large areas (Figure 27.3-1 note, conservative).");
        if opts.internal {
            tr.note(format!("Internal pressure GCpi = ±{} (Table 26.13-1, {}), qi = qh.", tables::gcpi(p.enclosure), p.enclosure.label().to_lowercase()));
        }
        Self { p, g, storeys, h, qh }
    }

    /// Internal pressure on the roof for +GCpi and −GCpi (Pa, positive outward).
    pub fn internal(&self, opts: &RoofOptions, tr: &mut TraceSection) -> [f64; 2] {
        if !opts.internal {
            return [0.0, 0.0];
        }
        let n = TraceUnit::Dimensionless;
        let gcpi = tables::gcpi(self.p.enclosure);
        let pi = tr.value(
            "27.3-1",
            "Internal pressure on the roof",
            "pi",
            "{qh}·{Kd}·{GCpi}",
            &[("qh", self.qh, TraceUnit::Pressure), ("Kd", self.p.kd, n), ("GCpi", gcpi, n)],
            self.qh * self.p.kd * gcpi,
            TraceUnit::Pressure,
        );
        [pi, -pi]
    }

    /// The external roof zones for wind along `dr.direction` towards
    /// `sign`, one list per variant (most suction first).
    pub fn variants(&self, dr: &WindDirectionResult, sign: f64, tr: &mut TraceSection) -> Result<Vec<Vec<Zone>>, String> {
        let g = self.g;
        let d = dr.direction;
        let n = TraceUnit::Dimensionless;
        let towards = format!("wind towards {}{}", if sign < 0.0 { "−" } else { "+" }, d.label());
        let len = self.storeys.alongwind(d);
        if !(len > 0.0) {
            return Err(format!("the building has no length along {}", d.label()));
        }
        let hl = tr.value("Fig. 27.3-1", &format!("Ratio of mean roof height to building length along the wind ({towards})"), "h/L", "{h}/{L}", &[("h", self.h, TraceUnit::Length), ("L", len, TraceUnit::Length)], self.h / len, n);
        let q = self.qh * self.p.kd * dr.factor;
        tr.value("27.3-1", &format!("External roof pressure per unit Cp ({towards})"), "qh·Kd·G", "{qh}·{Kd}·{G}", &[("qh", self.qh, TraceUnit::Pressure), ("Kd", self.p.kd, n), ("G", dr.factor, n)], q, TraceUnit::Pressure);
        let normal_to_ridge = d.index() == g.axis.across();
        let steep: Vec<bool> = g.sides.iter().map(|s| s.pitch >= 10.0).collect();
        let zone = |name: String, u: [f64; 2], v: [f64; 2], cp: f64| Zone::rect(name, u, v, cp, q * cp);
        let mut out: Vec<Vec<Zone>> = Vec::new();
        if normal_to_ridge && steep.iter().all(|&s| s) && g.shape != Shape::Flat {
            // Slopes facing the wind are windward.
            let windward_side = |s: &Side| {
                let nrm = side_normal(g.axis, s);
                nrm[d.index()] * sign < 0.0
            };
            let mut per_side: Vec<(String, [f64; 2], Vec<f64>)> = Vec::new();
            for s in &g.sides {
                if windward_side(s) {
                    let v = windward(s.pitch, hl);
                    tr.note(format!(
                        "{towards}: {} is windward, θ = {:.2}°: Cp = {}.",
                        s.name,
                        s.pitch,
                        v.iter().map(|c| format!("{c:.3}")).collect::<Vec<_>>().join(" and ")
                    ));
                    per_side.push((format!("{} (windward)", s.name), s.u, v));
                } else {
                    let c = leeward(s.pitch, hl);
                    tr.note(format!("{towards}: {} is leeward, θ = {:.2}°: Cp = {c:.3}.", s.name, s.pitch));
                    per_side.push((format!("{} (leeward)", s.name), s.u, vec![c]));
                }
            }
            let nv = per_side.iter().map(|s| s.2.len()).max().unwrap_or(1);
            for k in 0..nv {
                out.push(per_side.iter().map(|(name, u, v)| zone(name.clone(), *u, g.along, v[k.min(v.len() - 1)])).collect());
            }
        } else {
            if normal_to_ridge && steep.iter().any(|&s| s) && g.shape != Shape::Flat {
                return Err("one slope is 10° or steeper and another flatter: Figure 27.3-1 gives no rule for such a roof; divide it into separate roofs".into());
            }
            // Distance bands from the windward edge.
            let (lo, hi) = if normal_to_ridge { (g.u[0], g.u[1]) } else { (g.along[0], g.along[1]) };
            let towards_plus = sign > 0.0;
            tr.note(format!(
                "{towards}: {} — Cp by the horizontal distance from the windward edge ({} = {:.3} m), second value −0.18 for every band.",
                if normal_to_ridge { "θ < 10°" } else { "wind parallel to the ridge" },
                ["X", "Y"][if normal_to_ridge { g.axis.across() } else { g.axis.along() }],
                if towards_plus { lo } else { hi }
            ));
            let mut first = Vec::new();
            let mut second = Vec::new();
            for (a, b, cp) in bands(hl) {
                let (x0, x1) = (a * self.h, (b * self.h).min(hi - lo));
                if x0 >= hi - lo {
                    break;
                }
                let span = if towards_plus { [lo + x0, lo + x1] } else { [hi - x1, hi - x0] };
                let name = if b.is_finite() { format!("{a}h to {b}h") } else { format!("beyond {a}h") };
                tr.note(format!("{towards}: band {name}: Cp = {cp:.3} or −0.18."));
                let (u, v) = if normal_to_ridge { (span, g.along) } else { (g.u, span) };
                first.push(zone(name.clone(), u, v, cp));
                second.push(zone(name, u, v, BAND_SECOND));
            }
            out.push(first);
            out.push(second);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windward_values_of_figure_27_3_1() {
        // Table points.
        assert_eq!(windward(10.0, 0.25), [-0.7, -0.18]);
        assert_eq!(windward(30.0, 1.0), [-0.3, 0.2]);
        assert_eq!(windward(45.0, 0.25), [0.0, 0.4]);
        assert!((windward(70.0, 0.5)[0] - 0.7).abs() < 1e-12);
        assert_eq!(windward(85.0, 0.5), [0.8]);
        // θ between: −0.5 … −0.3 and 0.0 … 0.2 at h/L ≤ 0.25.
        let v = windward(17.5, 0.25);
        assert!((v[0] + 0.4).abs() < 1e-12 && (v[1] - 0.1).abs() < 1e-12, "{v:?}");
        // h/L between 0.5 and 1.0 at θ = 10°: −0.9 … −1.3.
        let v = windward(10.0, 0.75);
        assert!((v[0] + 1.1).abs() < 1e-12 && (v[1] + 0.18).abs() < 1e-12);
        assert!((leeward(12.5, 0.25) + 0.4).abs() < 1e-12);
        // StructSuite ASCE 7-22 gable example (6:12, θ = 26.57°, h/L = 0.6875): −0.33 and +0.15.
        let v = windward(26.565, 0.6875);
        assert!((v[0] + 0.332).abs() < 1e-3 && (v[1] - 0.1485).abs() < 1e-3, "{v:?}");
        // ASCE Guide (7-10) Chapter 5 example, 4:12 (θ = 18.43°), h/L = 0.18: −0.36, +0.14, leeward −0.57.
        let v = windward(18.435, 0.18);
        assert!((v[0] + 0.363).abs() < 2e-3 && (v[1] - 0.137).abs() < 2e-3, "{v:?}");
        assert!((leeward(18.435, 0.18) + 0.569).abs() < 1e-3);
        assert_eq!(leeward(30.0, 1.0), -0.6);
    }

    #[test]
    fn opposite_signs_interpolate_through_zero() {
        // θ = 22°, h/L = 0.75: the second value is +0.08 at h/L = 0.5 and
        // −0.108 at 1.0; each sign is interpolated towards 0.0, so both a
        // negative and a positive value result.
        let s = Signed::lerp(Signed::of(0.08), Signed::of(-0.108), 0.5);
        assert!((s.pos.unwrap() - 0.04).abs() < 1e-12 && (s.neg.unwrap() + 0.054).abs() < 1e-12);
    }

    #[test]
    fn bands_by_h_over_l() {
        assert_eq!(bands(0.3)[2], (1.0, 2.0, -0.5));
        assert_eq!(bands(1.2), [(0.0, 0.5, -1.3), (0.5, f64::INFINITY, -0.7)]);
        let b = bands(0.75);
        assert!((b[0].2 + 1.1).abs() < 1e-12 && (b[1].2 + 0.8).abs() < 1e-12 && (b[3].2 + 0.5).abs() < 1e-12);
    }
}
