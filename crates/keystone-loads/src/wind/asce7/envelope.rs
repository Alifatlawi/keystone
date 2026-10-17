//! ASCE 7-22 envelope procedure for the MWFRS of low-rise buildings
//! (Chapter 28, Part 1), as storey forces with torsional moments.
//!
//! In short (paraphrased): p = qh·Kd·[(GCpf) − (GCpi)] (Eq. 28.3-1) with qh
//! at the mean roof height h (the eave height for θ ≤ 10°). Figure 28.3-1
//! gives (GCpf) for Load Case 1 (wind across the ridge: windward wall 1,
//! windward roof 2, leeward roof 3, leeward wall 4) and Load Case 2 (wind
//! along the ridge: end walls 5 and 6), with end zones 1E–4E of width 2a
//! (5E, 6E of width a) at the end nearest the windward corner; every corner
//! is evaluated in turn (28.3.2.1). Figure 28.3-2 gives the torsional Load
//! Cases 3 and 4: the coefficients of Cases 1 and 2 on the half of the
//! building at the windward corner and the "T" values on the other half
//! (28.3.2.2), not required for one-storey buildings with h ≤ 30 ft and
//! one- or two-storey light-frame or flexible-diaphragm buildings (28.3.2).
//! a = min(0.1·least dimension, 0.4·h) ≥ max(0.04·least dimension, 3 ft),
//! at most 0.8·h for θ ≤ 7° and a least dimension over 300 ft.
//!
//! Here: the wall pressures of each storey's tributary height give its
//! force along the wind and, from the end zones (and the T zones), its
//! torsional moment about the middle of the face; the internal pressure
//! cancels between the windward and leeward walls. The roof (a gable with
//! the given θ, or flat) adds its horizontal component on the top storey in
//! Case 1 — zone 2 negative applies over min(0.5·L, 2.5·he) from the
//! windward eave and zone 3 beyond (28.3.2.1) — and the gable triangles of
//! the end walls in Case 2. 28.3.3: the total horizontal shear is not taken
//! below that of the walls alone. Parapets (28.3.4): +1.5 / −1.0 on the top
//! storey. The minimum of 28.3.6 (16 psf on walls, 8 psf on the roof's
//! vertical projection) is its own case. For a flat roof the wall values of
//! both cases are equal and Case 1 (end zones 2a) governs; it is used for
//! both directions.
//!
//! With roof objects the roof zones go onto them as pressures ([`roof_zones`],
//! placed as in 28.3.2.1 and the figures), and the storey forces leave out
//! the roof's horizontal part.

use super::tables;
use crate::seismic::Direction;
use crate::trace::{TraceSection, TraceUnit};
use crate::snow::roof::{RoofGeometry, Shape};
use crate::wind::common::roof::Zone;
use crate::wind::common::{WindDirectionResult, WindStoreyForce, WindStoreys, shears};
use keystone_core::wind::{Asce7Envelope, Asce7Wind};

/// Roof angles of Load Case 1 (degrees).
const THETA: [f64; 5] = [5.0, 20.0, 30.0, 45.0, 90.0];
/// Load Case 1, zones 1, 2, 3, 4, 1E, 2E, 3E, 4E at θ = 0–5, 20, 30–45 (twice), 90.
const LC1: [[f64; 8]; 5] = [
    [0.40, -0.69, -0.37, -0.29, 0.61, -1.07, -0.53, -0.43],
    [0.53, -0.69, -0.48, -0.43, 0.80, -1.07, -0.69, -0.64],
    [0.56, 0.21, -0.43, -0.37, 0.69, 0.27, -0.53, -0.48],
    [0.56, 0.21, -0.43, -0.37, 0.69, 0.27, -0.53, -0.48],
    [0.56, 0.56, -0.37, -0.37, 0.69, 0.69, -0.48, -0.48],
];
/// Load Case 2 (θ = 0–90°): zones 1, 2, 3, 4, 5, 6, 1E, 2E, 3E, 4E, 5E, 6E.
pub const LC2: [f64; 12] = [-0.45, -0.69, -0.37, -0.45, 0.40, -0.29, -0.48, -1.07, -0.53, -0.48, 0.61, -0.43];
/// Load Case 3 (Figure 28.3-2): zones 1T, 2T, 3T, 4T by θ as for Case 1.
const LC3: [[f64; 4]; 5] = [
    [0.10, -0.17, -0.09, -0.07],
    [0.13, -0.17, -0.12, -0.11],
    [0.14, 0.05, -0.11, -0.09],
    [0.14, 0.05, -0.11, -0.09],
    [0.14, 0.14, -0.09, -0.09],
];
/// Load Case 4 (Figure 28.3-2): zones 5T, 6T.
pub const LC4: [f64; 2] = [0.10, -0.07];
/// Minimum roof pressure on the roof's vertical projection (28.3.6), 8 psf.
pub const MINIMUM_ROOF_PRESSURE: f64 = 8.0 * tables::PSF;

/// A row of Load Case 1 (or 3) coefficients at roof angle θ, interpolated linearly (Note 2).
fn row<const N: usize>(table: &[[f64; N]; 5], theta: f64) -> [f64; N] {
    if theta <= THETA[0] {
        return table[0];
    }
    if theta >= THETA[4] {
        return table[4];
    }
    let i = THETA.windows(2).position(|w| theta <= w[1]).unwrap();
    let t = (theta - THETA[i]) / (THETA[i + 1] - THETA[i]);
    std::array::from_fn(|k| table[i][k] + (table[i + 1][k] - table[i][k]) * t)
}

/// Load Case 1 coefficients (1, 2, 3, 4, 1E, 2E, 3E, 4E) at θ.
pub fn lc1(theta: f64) -> [f64; 8] {
    row(&LC1, theta)
}

/// Load Case 3 "T" coefficients (1T, 2T, 3T, 4T) at θ.
pub fn lc3(theta: f64) -> [f64; 4] {
    row(&LC3, theta)
}

/// Dimension a of Figure 28.3-1 (m).
pub fn end_zone(least: f64, h: f64, theta: f64) -> f64 {
    let mut a = (0.1 * least).min(0.4 * h).max((0.04 * least).max(3.0 * tables::FOOT));
    if theta <= 7.0 && least > 90.0 {
        a = a.min(0.8 * h);
    }
    a
}

/// One strip of a building face across the wind: its width, the lateral
/// position of its middle from the middle of the face (positive towards
/// the windward corner) and its coefficients.
struct Strip {
    width: f64,
    centre: f64,
    /// Windward and leeward wall GCpf.
    wall: [f64; 2],
    /// Windward and leeward roof GCpf (Case 1 and 3 only).
    roof: [f64; 2],
}

/// The values of the procedure the roof pressures need.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvelopeParams {
    /// Roof angle θ (degrees) and mean roof height h (m).
    pub theta: f64,
    pub h: f64,
    /// Eave height he (m).
    pub he: f64,
    /// Velocity pressure at h, qh, and qh·Kd (Pa).
    pub qh: f64,
    pub q: f64,
    /// End zone dimension a (m).
    pub a: f64,
    /// Internal pressure coefficient magnitude GCpi.
    pub gcpi: f64,
    pub ridge_along_x: bool,
    pub torsion: bool,
}

/// The low-rise conditions, parameters and storey forces per direction.
/// With `roof_objects` the roof's pressures are put on roof objects
/// ([`roof_zones`]), so the storey forces leave out the roof's horizontal
/// part (the roof loads carry it); where 28.3.3 governs, the top storey
/// carries minus that part, so the total equals the walls alone.
pub fn compute(
    p: &Asce7Wind,
    env: &Asce7Envelope,
    storeys: &WindStoreys,
    directions: &[Direction],
    parapet: f64,
    roof_objects: bool,
) -> Result<(TraceSection, Vec<WindDirectionResult>, EnvelopeParams), String> {
    let n = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let pr = TraceUnit::Pressure;
    let f_unit = TraceUnit::Force;
    if !(0.0..=45.0).contains(&env.roof_angle) {
        return Err("The roof angle θ of the envelope procedure must be 0° to 45°.".into());
    }
    let mut g = TraceSection::new("ASCE 7-22 envelope procedure (MWFRS, Chapter 28): parameters");
    let v = g.input("26.5.1", "Basic wind speed (Hazard Tool)", "V", p.v, TraceUnit::Velocity);
    g.note(format!("V = {:.1} mph; exposure {} (for the envelope procedure the exposure giving the highest loads for any direction, 26.7.4).", p.v / tables::MPH, p.exposure.label()));
    let kzt = g.input("26.8.2", "Topographic factor", "Kzt", p.kzt, n);
    let kd = g.input("Table 26.6-1", "Wind directionality factor", "Kd", p.kd, n);
    let ke = match p.ke {
        Some(ke) => g.input("26.9", "Ground elevation factor (given)", "Ke", ke, n),
        None => g.value("Table 26.9-1", "Ground elevation factor", "Ke", "e^(−0.0000362·{ze[ft]})", &[("ze[ft]", p.ground_elevation / tables::FOOT, n)], tables::ground_elevation_factor(p.ground_elevation), n),
    };
    let theta = g.input("Fig. 28.3-1", "Roof angle", "θ", env.roof_angle, n);
    let he = g.input("26.2", "Eave height (top level above the ground)", "he", storeys.height(), l);
    let ridge_axis = if env.ridge_along_x { 0 } else { 1 };
    // The roof rises over half the plan dimension across the ridge.
    let across = storeys.plan[1 - ridge_axis];
    let rise = if theta > 0.0 { g.value("", "Rise of the gable roof", "hr", "{B'}/2·tan({θ})", &[("B'", across, l), ("θ", theta, n)], 0.5 * across * theta.to_radians().tan(), l) } else { 0.0 };
    let h = if theta <= 10.0 {
        g.value("Fig. 28.3-1", "Mean roof height: the eave height for θ ≤ 10°", "h", "{he}", &[("he", he, l)], he, l)
    } else {
        g.value("26.2", "Mean roof height", "h", "{he} + {hr}/2", &[("he", he, l), ("hr", rise, l)], he + 0.5 * rise, l)
    };
    let least = storeys.plan[0].min(storeys.plan[1]);
    g.input("26.2", "Least horizontal dimension", "Lmin", least, l);
    if h > 60.0 * tables::FOOT + 1e-9 || h > least + 1e-9 {
        return Err(format!(
            "The envelope procedure is for low-rise buildings (26.2: h ≤ 60 ft and h ≤ the least horizontal dimension); here h = {:.2} m ({:.1} ft) and the least dimension is {:.2} m: use the directional procedure (28.1.3).",
            h,
            h / tables::FOOT,
            least
        ));
    }
    g.note("28.1.2: the building must be regular-shaped, without across-wind, vortex-shedding, galloping or flutter response or channeling or buffeting at its site, and without an arched, barrel or unusually shaped roof — not checked here; confirm before using the envelope procedure.");
    // Table 26.10-1, note: in Chapter 28, exposure B, Kz = 0.70 below 30 ft
    // (the expression gives less there).
    let kh = if p.exposure == keystone_core::wind::Exposure::B && h < 30.0 * tables::FOOT {
        g.value("Table 26.10-1, note", "Velocity pressure exposure coefficient at h (Chapter 28, exposure B, h < 30 ft)", "Kh", "0.70", &[], 0.70, n)
    } else {
        g.value("Table 26.10-1", "Velocity pressure exposure coefficient at h", "Kh", "Kz({h})", &[("h", h, l)], tables::kz(p.exposure, h), n)
    };
    let qh = g.value("26.10-1", "Velocity pressure at h", "qh", "0.613·{Kh}·{Kzt}·{Ke}·({V})²", &[("Kh", kh, n), ("Kzt", kzt, n), ("Ke", ke, n), ("V", v, TraceUnit::Velocity)], tables::velocity_pressure(kh, kzt, ke, v), pr);
    let q = g.value("28.3-1", "Pressure per unit GCpf", "qh·Kd", "{qh}·{Kd}", &[("qh", qh, pr), ("Kd", kd, n)], qh * kd, pr);
    let a = g.value("Fig. 28.3-1", "End zone dimension", "a", "min(0.1·{Lmin}, 0.4·{h}) ≥ max(0.04·{Lmin}, 3 ft)", &[("Lmin", least, l), ("h", h, l)], end_zone(least, h, theta), l);
    let gcpi = g.input("Table 26.13-1", &format!("Internal pressure coefficient ({})", p.enclosure.label().to_lowercase()), "GCpi", tables::gcpi(p.enclosure), n);
    g.note(format!("p = qh·Kd·[(GCpf) − (GCpi)] (28.3-1); the internal pressure ±{gcpi} cancels between the windward and leeward walls in the storey forces."));
    let c1 = lc1(theta);
    let t1 = lc3(theta);
    g.note(format!(
        "Figure 28.3-1, Load Case 1 at θ = {theta:.2}°: 1 {:.3}, 2 {:.3}, 3 {:.3}, 4 {:.3}, 1E {:.3}, 2E {:.3}, 3E {:.3}, 4E {:.3}; Load Case 2: 5 {:.2}, 6 {:.2}, 5E {:.2}, 6E {:.2} (sides 1/4 −0.45, 1E/4E −0.48: no net force along the wind).",
        c1[0], c1[1], c1[2], c1[3], c1[4], c1[5], c1[6], c1[7], LC2[4], LC2[5], LC2[10], LC2[11]
    ));
    if env.torsion {
        g.note(format!("Figure 28.3-2: 1T {:.3}, 2T {:.3}, 3T {:.3}, 4T {:.3}; 5T {:.2}, 6T {:.2} on the half away from the windward corner (Load Cases 3 and 4).", t1[0], t1[1], t1[2], t1[3], LC4[0], LC4[1]));
    } else {
        g.note("Torsional Load Cases 3 and 4 not generated (28.3.2 exception stated by the user: one-storey with h ≤ 30 ft, or one- or two-storey light-frame or flexible-diaphragm building).");
    }
    if p.minimum {
        g.input("28.3.6", "Minimum pressure on the wall area", "pmin,w", tables::MINIMUM_WALL_PRESSURE, pr);
        g.input("28.3.6", "Minimum pressure on the roof's vertical projection", "pmin,r", MINIMUM_ROOF_PRESSURE, pr);
    }

    let mut out = Vec::new();
    for &d in directions {
        let dl = d.label();
        let mut tr = TraceSection::new(format!("ASCE 7-22 envelope procedure, wind along {dl}: storey forces"));
        let b = tr.input("26.2", "Building dimension normal to the wind", "B", storeys.crosswind(d), l);
        let len = tr.input("26.2", "Building dimension parallel to the wind", "L", storeys.alongwind(d), l);
        // Case 1 when the wind crosses the ridge (or the roof is flat).
        let case1 = theta == 0.0 || d.index() != ridge_axis;
        let (basic, torsional): (Vec<Strip>, Vec<Strip>) = if case1 {
            tr.note(format!("Load Case 1 (wind across the ridge{}): end zones 1E–4E of width 2a = {:.3} m at the windward corner's end.", if theta == 0.0 { "; flat roof" } else { "" }, 2.0 * a));
            let e = Strip { width: 2.0 * a, centre: 0.5 * b - a, wall: [c1[4], c1[7]], roof: [c1[5], c1[6]] };
            let rest = Strip { width: b - 2.0 * a, centre: -a, wall: [c1[0], c1[3]], roof: [c1[1], c1[2]] };
            let near = 0.5 * b - 2.0 * a;
            let t = vec![
                Strip { width: 2.0 * a, centre: 0.5 * b - a, wall: [c1[4], c1[7]], roof: [c1[5], c1[6]] },
                Strip { width: near.max(0.0), centre: 0.5 * near, wall: [c1[0], c1[3]], roof: [c1[1], c1[2]] },
                Strip { width: 0.5 * b, centre: -0.25 * b, wall: [t1[0], t1[3]], roof: [t1[1], t1[2]] },
            ];
            (vec![e, rest], t)
        } else {
            tr.note(format!("Load Case 2 (wind along the ridge): end zones 5E, 6E of width a = {a:.3} m at the windward corner's side; the side walls (−0.45, 1E −0.48) give no force along the wind and their end zones balance across it."));
            let e = Strip { width: a, centre: 0.5 * b - 0.5 * a, wall: [LC2[10], LC2[11]], roof: [0.0; 2] };
            let rest = Strip { width: b - a, centre: -0.5 * a, wall: [LC2[4], LC2[5]], roof: [0.0; 2] };
            let near = 0.5 * b - a;
            let t = vec![
                Strip { width: a, centre: 0.5 * b - 0.5 * a, wall: [LC2[10], LC2[11]], roof: [0.0; 2] },
                Strip { width: near.max(0.0), centre: 0.5 * near, wall: [LC2[4], LC2[5]], roof: [0.0; 2] },
                Strip { width: 0.5 * b, centre: -0.25 * b, wall: [LC4[0], LC4[1]], roof: [0.0; 2] },
            ];
            (vec![e, rest], t)
        };
        if env.torsion && 0.5 * b < (if case1 { 2.0 } else { 1.0 }) * a {
            tr.note("The windward half is narrower than the end zone: the torsional case keeps the end zone and the T zones overlap it (approximation).");
        }
        // Roof horizontal component (Case 1, gable): windward slope zone 2 over x2, zone 3 beyond; leeward slope zone 3.
        let run = 0.5 * len;
        let x2 = (0.5 * len).min(2.5 * he).min(run);
        let tan = theta.to_radians().tan();
        let roof_term = |s: &Strip| -> f64 {
            if !case1 || theta == 0.0 {
                return 0.0;
            }
            let windward = if s.roof[0] < 0.0 { s.roof[0] * x2 + s.roof[1] * (run - x2) } else { s.roof[0] * run };
            (windward - s.roof[1] * run) * tan * s.width
        };
        // Gable triangle of the end walls (Case 2): its area over the strip.
        let gable_term = |s: &Strip| -> f64 {
            if case1 || theta == 0.0 {
                return 0.0;
            }
            let (y0, y1) = (s.centre - 0.5 * s.width, s.centre + 0.5 * s.width);
            // Height of the gable at y: rise·(1 − |y|/(B/2)); integrate piecewise.
            let hgt = |y: f64| (rise * (1.0 - y.abs() / (0.5 * b))).max(0.0);
            let mid = if y0 < 0.0 && y1 > 0.0 { vec![y0, 0.0, y1] } else { vec![y0, y1] };
            let area: f64 = mid.windows(2).map(|w| 0.5 * (hgt(w[0]) + hgt(w[1])) * (w[1] - w[0])).sum();
            (s.wall[0] - s.wall[1]) * area
        };
        if case1 && theta > 0.0 {
            tr.value("28.3.2.1", "Zone 2 (negative) extends from the windward eave over", "x2", "min(0.5·{L}, 2.5·{he})", &[("L", len, l), ("he", he, l)], x2, l);
        }
        let top = storeys.storeys.len().saturating_sub(1);
        let mut forces = Vec::new();
        let mut walls_sum = 0.0;
        let mut roof_sum = 0.0;
        for (i, st) in storeys.storeys.iter().enumerate() {
            let nm = &st.name;
            let dz = st.zone_height();
            // The storey's loaded width scales the strips of the building's face.
            let width = st.width[d.index()];
            let scale = if b > 0.0 { width / b } else { 0.0 };
            let sum = |strips: &[Strip], with_roof: bool| -> (f64, f64) {
                let mut f = 0.0;
                let mut m = 0.0;
                for s in strips {
                    let mut x = (s.wall[0] - s.wall[1]) * s.width * dz;
                    if with_roof && i == top {
                        x += roof_term(s) + gable_term(s);
                    }
                    f += x;
                    m += x * s.centre;
                }
                (q * f * scale, q * m * scale)
            };
            let (fw, _) = sum(&basic, false);
            let (fb, mb) = sum(&basic, true);
            let (ft, mt) = sum(&torsional, true);
            walls_sum += fw;
            roof_sum += fb - fw;
            let f = tr.value("28.3-1", &format!("Storey {nm} force (Δz = {dz:.3} m{})", if i == top && fb != fw { ", with the roof" } else { "" }), &format!("F{nm}"), "qh·Kd·Σ(GCpf,w − GCpf,l)·b·Δz", &[], fb, f_unit);
            let minimum = if p.minimum {
                let roof_proj = if i == top { if case1 { rise * width } else { 0.5 * rise * width } } else { 0.0 };
                tables::MINIMUM_WALL_PRESSURE * width * dz + MINIMUM_ROOF_PRESSURE * roof_proj
            } else {
                0.0
            };
            forces.push(WindStoreyForce {
                storey: i,
                name: nm.clone(),
                height: st.height,
                zone: st.zone,
                width,
                q_windward: qh,
                q_leeward: qh,
                p_windward: q * basic[1].wall[0],
                p_leeward: q * basic[1].wall[1],
                force: f,
                shear: 0.0,
                minimum,
                torsional_force: ft,
                torsion: mb,
                envelope_torsion: mt,
            });
        }
        let walls_only = walls_sum;
        if roof_sum < 0.0 {
            tr.note(format!(
                "28.3.3: with the roof the total ({:.2} kN) is below that of the walls alone ({:.2} kN): the roof's horizontal part is left out of the top storey.",
                (walls_only + roof_sum) / 1e3,
                walls_only / 1e3
            ));
            if let Some(t) = forces.last_mut() {
                let st = &storeys.storeys[top];
                let scale = if b > 0.0 { st.width[d.index()] / b } else { 0.0 };
                let dz = st.zone_height();
                let walls = |strips: &[Strip]| strips.iter().fold((0.0, 0.0), |(f, m), s| {
                    let x = (s.wall[0] - s.wall[1]) * s.width * dz;
                    (f + x, m + x * s.centre)
                });
                let (fw, mw) = walls(&basic);
                t.force = q * fw * scale;
                t.torsion = q * mw * scale;
                let (ftw, mtw) = walls(&torsional);
                t.torsional_force = q * ftw * scale;
                t.envelope_torsion = q * mtw * scale;
            }
        }
        if roof_objects && case1 && theta > 0.0 {
            // The roof objects carry the roof's pressures and so its horizontal part.
            if let Some(t) = forces.last_mut() {
                let st = &storeys.storeys[top];
                let scale = if b > 0.0 { st.width[d.index()] / b } else { 0.0 };
                let roof = |strips: &[Strip]| strips.iter().fold((0.0, 0.0), |(f, m), s| {
                    let x = roof_term(s);
                    (f + x, m + x * s.centre)
                });
                let (fr, mr) = roof(&basic);
                let (ftr, mtr) = roof(&torsional);
                t.force -= q * fr * scale;
                t.torsion -= q * mr * scale;
                t.torsional_force -= q * ftr * scale;
                t.envelope_torsion -= q * mtr * scale;
            }
            tr.note(if roof_sum < 0.0 {
                "Roof pressures act on the roof objects: their horizontal part (opposite to the wind here) is subtracted from the top storey force as well, so that with the roof loads the total equals the walls alone (28.3.3)."
            } else {
                "Roof pressures act on the roof objects: the roof's horizontal part is left out of the top storey force (the roof loads carry it)."
            });
        }
        if parapet > 0.0 {
            if let Some(t) = forces.last_mut() {
                let zp = he + parapet;
                let kp = tables::kz(p.exposure, zp);
                let qp = tr.value("26.10-1", "Velocity pressure at the top of the parapet", "qp", "0.613·Kz({z})·{Kzt}·{Ke}·({V})²", &[("z", zp, l), ("Kzt", kzt, n), ("Ke", ke, n), ("V", v, TraceUnit::Velocity)], tables::velocity_pressure(kp, kzt, ke, v), pr);
                let fp = tr.value("28.3.4", &format!("Parapet force on storey {} (GCpn +1.5 windward, −1.0 leeward)", t.name), "Fp", "{qp}·{Kd}·2.5·{hp}·{B}", &[("qp", qp, pr), ("Kd", kd, n), ("hp", parapet, l), ("B", t.width, l)], qp * kd * 2.5 * parapet * t.width, f_unit);
                t.force += fp;
                t.torsional_force += fp;
            }
        }
        let fs: Vec<f64> = forces.iter().map(|x| x.force).collect();
        for (x, s) in forces.iter_mut().zip(shears(&fs)) {
            x.shear = s;
        }
        let total: f64 = fs.iter().sum();
        let overturning: f64 = forces.iter().map(|x| x.force * x.height).sum();
        tr.input("", "Total storey force (base shear of the applied loads)", "ΣF", total, f_unit);
        let torsion: f64 = forces.iter().map(|x| x.torsion).sum();
        tr.input("Fig. 28.3-1", "Total torsional moment of the end zones (windward corner at the + side)", "ΣMt", torsion, TraceUnit::Moment);
        tr.note("Every corner is the windward corner in turn (28.3.2.1): the patterns take the wind in both senses with the end zones at either end (moment ±).");
        out.push(WindDirectionResult { direction: d, crosswind: b, alongwind: len, forces, base_shear: total, overturning, below: 0.0, factor: 1.0, trace: tr });
    }
    Ok((g, out, EnvelopeParams { theta, h, he, qh, q, a, gcpi, ridge_along_x: env.ridge_along_x, torsion: env.torsion }))
}

/// Checks that a roof's geometry fits the envelope procedure's roof: flat
/// (θ = 0, 28.3.2.1) or a gable with equal slopes (the figures draw
/// gables), with the roof angle and ridge direction of the definition.
pub fn check_roof(par: &EnvelopeParams, g: &RoofGeometry) -> Result<(), String> {
    let pitch = match g.shape {
        Shape::Flat => 0.0,
        Shape::Duopitch => {
            let (s0, s1) = (&g.sides[0], &g.sides[1]);
            if !s0.high_at_end || s1.high_at_end {
                return Err("a troughed (valley) roof: Figures 28.3-1 and 28.3-2 draw gable roofs; use the directional procedure".into());
            }
            if (s0.pitch - s1.pitch).abs() > 0.5 {
                return Err(format!(
                    "the slopes have different pitches ({:.2}° and {:.2}°): Figures 28.3-1 and 28.3-2 draw gable roofs with one roof angle θ; use the directional procedure",
                    s0.pitch, s1.pitch
                ));
            }
            let along_x = g.axis.along() == 0;
            if along_x != par.ridge_along_x {
                return Err(format!("its ridge runs along {}, the envelope procedure's ridge along {}: set the ridge direction to match", ["X", "Y"][g.axis.along()], if par.ridge_along_x { "X" } else { "Y" }));
            }
            0.5 * (s0.pitch + s1.pitch)
        }
        other => {
            return Err(format!(
                "{} roof: Figures 28.3-1 and 28.3-2 cover gable roofs and, by 28.3.2.1, flat roofs; use the directional procedure (Chapter 27)",
                other.label().to_lowercase()
            ));
        }
    };
    if (pitch - par.theta).abs() > 0.5 {
        return Err(format!("its pitch is {pitch:.2}°, the roof angle θ of the envelope procedure {:.2}°: give the roof's θ", par.theta));
    }
    Ok(())
}

/// The roof zones of Figures 28.3-1 / 28.3-2 for wind along `d` blowing
/// towards `sign` (±1), with the windward corner at the + or − end
/// (`corner`, the sign of the end zones' torsional moment relative to the
/// wind, as in the storey forces) and for the basic (Load Case 1 or 2) or
/// the torsional (Load Case 3 or 4) case; external pressures qh·Kd·GCpf.
///
/// Load Case 1 (wind across the ridge; flat roofs in both directions, the
/// zone 2/3 boundary at mid-width, 28.3.2.1): zone 2 on the windward slope,
/// 3 on the leeward one, 2E/3E along the roof edge perpendicular to the
/// ridge nearest the windward corner, 2a wide; where (GCpf) of zone 2, 2E
/// (or 2T) is negative it applies over min(0.5·L, 2.5·he) from the
/// windward edge and zone 3/3E (3T) beyond, to the ridge (28.3.2.1). Load
/// Case 3: zones 2T/3T on the half away from the windward corner (Figure
/// 28.3-2; 28.3.2.2). Load Case 2 (wind along the ridge): zone 2 on the
/// slope on the windward corner's side, 3 on the other, 2E/3E at the
/// windward gable edge, 2a wide; Load Case 4 has no roof T zones (Figure
/// 28.3-2). The 2.5·he reduction is not applied in Load Case 2 (from
/// which edge it is measured there is not stated; zone 2 is kept, the more
/// negative value).
pub fn roof_zones(par: &EnvelopeParams, g: &RoofGeometry, storeys: &WindStoreys, d: Direction, sign: f64, corner: f64, torsional: bool) -> Vec<Zone> {
    let i = d.index();
    let c = 1 - i;
    let mut ext = [[0.0; 2]; 2];
    ext[g.axis.across()] = g.u;
    ext[g.axis.along()] = g.along;
    let (wl, wh) = (ext[i][0], ext[i][1]);
    let (cl, ch) = (ext[c][0], ext[c][1]);
    let (len, width) = (wh - wl, ch - cl);
    let q = par.q;
    // Ranges from distances: along the wind from the windward edge, across from the corner's end.
    let along = |x0: f64, x1: f64| -> [f64; 2] { if sign > 0.0 { [wl + x0, wl + x1] } else { [wh - x1, wh - x0] } };
    // The windward corner's side across the wind (the storey forces' sign convention).
    let sc = if d == Direction::X { -corner } else { corner };
    let across = |y0: f64, y1: f64| -> [f64; 2] { if sc > 0.0 { [ch - y1, ch - y0] } else { [cl + y0, cl + y1] } };
    let rect = |name: String, ra: [f64; 2], rc: [f64; 2], cp: f64| -> Option<Zone> {
        if ra[1] - ra[0] <= 1e-9 || rc[1] - rc[0] <= 1e-9 {
            return None;
        }
        let mut r = [[0.0; 2]; 2];
        r[i] = ra;
        r[c] = rc;
        Some(Zone::rect(name, r[g.axis.across()], r[g.axis.along()], cp, q * cp))
    };
    let e = (2.0 * par.a).min(width);
    let mut out = Vec::new();
    let case1 = g.shape == Shape::Flat || i == g.axis.across();
    if case1 {
        let c1 = lc1(par.theta);
        let t = lc3(par.theta);
        // Distance from the windward edge to the ridge (flat: mid-width).
        let xr = match g.ridge() {
            Some(r) if g.shape == Shape::Duopitch => if sign > 0.0 { r - wl } else { wh - r },
            _ => 0.5 * len,
        };
        let x2 = (0.5 * storeys.alongwind(d)).min(2.5 * par.he).min(xr);
        // (cross range, windward, leeward, labels)
        let mut strips: Vec<([f64; 2], f64, f64, &str)> = vec![(across(0.0, e), c1[5], c1[6], "E")];
        if torsional {
            strips.push((across(e, 0.5 * width), c1[1], c1[2], ""));
            strips.push((across((0.5 * width).max(e), width), t[1], t[2], "T"));
        } else {
            strips.push((across(e, width), c1[1], c1[2], ""));
        }
        for (rc, cw, cl3, tag) in strips {
            if cw < 0.0 {
                out.extend(rect(format!("2{tag} (windward, to {x2:.2} m)"), along(0.0, x2), rc, cw));
                out.extend(rect(format!("3{tag} (windward slope beyond 2.5·he / 0.5·L)"), along(x2, xr), rc, cl3));
            } else {
                out.extend(rect(format!("2{tag} (windward)"), along(0.0, xr), rc, cw));
            }
            out.extend(rect(format!("3{tag} (leeward)"), along(xr, len), rc, cl3));
        }
    } else {
        // Load Case 2/4: the slopes across the wind.
        let r = g.ridge().unwrap_or(0.5 * (cl + ch));
        let (near, far) = if sc > 0.0 { ([r, ch], [cl, r]) } else { ([cl, r], [r, ch]) };
        let ee = (2.0 * par.a).min(len);
        for (ra, z2, z3, tag) in [(along(0.0, ee), LC2[7], LC2[8], "E"), (along(ee, len), LC2[1], LC2[2], "")] {
            out.extend(rect(format!("2{tag} (slope on the windward corner's side)"), ra, near, z2));
            out.extend(rect(format!("3{tag} (other slope)"), ra, far, z3));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coefficients_of_figure_28_3_1() {
        // CED / Tekla Tedds example: θ = 18.4° interpolated between 5° and 20°.
        let c = lc1(18.43);
        let r = |x: f64| (x * 100.0).round() / 100.0;
        assert_eq!([r(c[0]), r(c[1]), r(c[2]), r(c[3]), r(c[4]), r(c[5]), r(c[6]), r(c[7])], [0.52, -0.69, -0.47, -0.42, 0.78, -1.07, -0.67, -0.62]);
        assert_eq!(lc1(0.0), LC1[0]);
        assert_eq!(lc1(40.0), LC1[2]);
        let t = lc3(18.43);
        assert_eq!([r(t[0]), r(t[1]), r(t[2]), r(t[3])], [0.13, -0.17, -0.12, -0.11]);
        // a: 200 × 250 ft, h = 36.6 ft: min(20, 14.65) = 14.65 ft.
        let ft = tables::FOOT;
        assert!((end_zone(200.0 * ft, 36.63 * ft, 18.4) / ft - 14.652).abs() < 1e-3);
        // Small building: the 3 ft floor.
        assert!((end_zone(20.0 * ft, 10.0 * ft, 0.0) / ft - 3.0).abs() < 1e-9);
        // θ ≤ 7° and least dimension over 300 ft: a ≤ 0.8·h.
        assert!((end_zone(400.0 * ft, 20.0 * ft, 0.0) / ft - 16.0).abs() < 1e-9);
    }
}
