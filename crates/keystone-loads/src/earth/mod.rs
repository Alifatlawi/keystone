//! Earth and water pressure on walls: soil pressure at rest or active
//! (EN 1997-1 9.5, Rankine, Coulomb) or with a given coefficient, the
//! surcharge on the ground, groundwater below the water table and fluid in
//! tanks, as area loads normal to the walls.
//!
//! Below the ground level G and with the water table at W (global Z):
//!
//! * effective vertical stress σ'v(z) = γ·(G − max(z, W)) + γ'·(W − z) for
//!   z < W (γ' the submerged unit weight below the water table);
//! * soil pressure normal to the wall K·σ'v(z), plus K·q from a uniform
//!   surcharge q on the ground (EN 1997-1 9.5.1, 9.5.2; Rankine; Coulomb:
//!   see [`coefficients`]);
//! * water pressure γw·(W − z) below the water table (EN 1997-1 9.6), or
//!   γw·(level − z) of a fluid in a tank.
//!
//! The soil and surcharge pressures are piecewise linear in Z and are
//! written as [`AreaLoadKind::ZProfile`] loads; water pressures as
//! [`AreaLoadKind::Hydrostatic`] loads. Both act along local 3 of each wall
//! with the sign that makes them point away from the soil or fluid. Each
//! kind of pressure goes to its own pattern ([`PressureKind`]), because the
//! load factors differ. The analysis interpolates the pressure between the
//! mesh nodes, so kinks at the ground level and the water table are exact
//! when a mesh line lies there.

pub mod coefficients;
mod generate;

pub use generate::{Applied, apply, remove};

use crate::trace::{TraceSection, TraceUnit};
use keystone_core::earth::{EarthPressureLoads, PressureKind, PressureSide, WallSet};
use keystone_core::{AreaId, AreaLoadKind, LoadDirection, Model, z_profile_value};

/// A wall of a set: the sign of its loads along local 3 (−1 when the soil
/// or fluid is on its +3 side, so the pressure points along −3) and its
/// range of Z.
#[derive(Debug, Clone, PartialEq)]
pub struct Wall {
    pub area: AreaId,
    pub sign: f64,
    pub z: [f64; 2],
}

/// The resultant of a pressure profile per unit width of wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resultant {
    /// Force per unit width (N/m).
    pub force: f64,
    /// Moment about the bottom of the walls per unit width (N·m/m).
    pub moment: f64,
}

impl Resultant {
    /// Height of the resultant above the bottom of the walls (m).
    pub fn height(&self) -> f64 {
        if self.force.abs() > 0.0 { self.moment / self.force } else { 0.0 }
    }
}

/// What one set of walls gets.
#[derive(Debug, Clone, PartialEq)]
pub struct SetResult {
    pub name: String,
    pub walls: Vec<Wall>,
    /// Bottom and top of the set's walls (global Z).
    pub z: [f64; 2],
    /// Coefficient of the soil pressure normal to the wall.
    pub k: Option<f64>,
    pub ground: Option<f64>,
    pub water: Option<f64>,
    /// Pressure profiles over the walls' height (Z, magnitude), from the
    /// top down, by kind of pressure.
    pub profiles: Vec<(PressureKind, Vec<[f64; 2]>)>,
    pub trace: TraceSection,
}

impl SetResult {
    /// The resultant of one kind of pressure (or of all with `None`).
    pub fn resultant(&self, kind: Option<PressureKind>) -> Resultant {
        let mut r = Resultant { force: 0.0, moment: 0.0 };
        for (k, pts) in &self.profiles {
            if kind.is_none_or(|x| x == *k) {
                let s = resultant(&clip_profile(pts, self.z[0], self.z[1]), self.z[0]);
                r.force += s.force;
                r.moment += s.moment;
            }
        }
        r
    }

    /// Total pressure at height `z` (the sum of the profiles).
    pub fn total_at(&self, z: f64) -> f64 {
        self.profiles.iter().map(|(_, p)| z_profile_value(p, z)).sum()
    }
}

/// One generated pattern's loads.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternLoads {
    pub kind: PressureKind,
    pub name: String,
    pub loads: Vec<(AreaId, AreaLoadKind)>,
}

/// What a definition gives on the model.
#[derive(Debug, Clone, PartialEq)]
pub struct EarthOutcome {
    pub sets: Vec<SetResult>,
    /// Only the kinds that load something, in [`PressureKind`] order.
    pub patterns: Vec<PatternLoads>,
    pub notes: Vec<String>,
}

impl EarthOutcome {
    pub fn trace(&self) -> Vec<&TraceSection> {
        self.sets.iter().map(|s| &s.trace).collect()
    }
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Newell normal (length = twice the polygon's area, right-hand rule of
/// the joint order, i.e. along local 3) and the corners' mean.
fn plane(points: &[V3]) -> (V3, V3) {
    let mut n = [0.0; 3];
    let mut c = [0.0; 3];
    for (k, a) in points.iter().enumerate() {
        let b = points[(k + 1) % points.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        for i in 0..3 {
            c[i] += a[i] / points.len() as f64;
        }
    }
    (n, c)
}

/// The profile clipped to [`lo`, `hi`] as a polyline from the top down
/// (both values kept at a step).
pub fn clip_profile(points: &[[f64; 2]], lo: f64, hi: f64) -> Vec<[f64; 2]> {
    let mut out = vec![[hi, z_profile_value(points, hi)]];
    out.extend(points.iter().copied().filter(|p| p[0] > lo && p[0] < hi));
    out.push([lo, z_profile_value(points, lo)]);
    out
}

/// Force and moment about `base` per unit width of a profile (exact for
/// the piecewise linear pressure).
pub fn resultant(points: &[[f64; 2]], base: f64) -> Resultant {
    let mut r = Resultant { force: 0.0, moment: 0.0 };
    for w in points.windows(2) {
        let ([za, va], [zb, vb]) = (w[0], w[1]);
        let len = za - zb;
        if len <= 0.0 {
            continue;
        }
        let (ya, yb) = (za - base, zb - base);
        r.force += 0.5 * (va + vb) * len;
        r.moment += len / 6.0 * (vb * (2.0 * yb + ya) + va * (yb + 2.0 * ya));
    }
    r
}

/// Evaluates `def` on the model: the pressure of each set and the loads of
/// each pattern. Errors name the set and the problem.
pub fn compute(model: &Model, def: &EarthPressureLoads) -> Result<EarthOutcome, String> {
    if def.sets.is_empty() {
        return Err("Add a set of walls: select the walls, then Add from selection".into());
    }
    let mut names: Vec<&str> = Vec::new();
    for s in &def.sets {
        if names.contains(&s.name.as_str()) {
            return Err(format!("Two sets are called '{}': give each set its own name", s.name));
        }
        names.push(&s.name);
    }
    for k in PressureKind::ALL {
        if def.spec(k).name.trim().is_empty() {
            return Err(format!("The {} pattern needs a name", k.label().to_lowercase()));
        }
    }
    let model_centre = {
        let n = model.joints.len().max(1) as f64;
        model.joints.values().fold([0.0; 3], |c, j| [c[0] + j.position[0] / n, c[1] + j.position[1] / n, c[2] + j.position[2] / n])
    };
    let mut out = EarthOutcome { sets: Vec::new(), patterns: Vec::new(), notes: Vec::new() };
    let mut loads: [Vec<(AreaId, AreaLoadKind)>; 4] = Default::default();
    for set in &def.sets {
        let r = set_result(model, def, set, model_centre)?;
        // Loads of the walls, by kind.
        for (kind, _) in &r.profiles {
            let slot = match (kind, def.surcharge_apart) {
                (PressureKind::Surcharge, false) => continue,
                _ => kind.index(),
            };
            for w in &r.walls {
                let top = match kind {
                    PressureKind::Earth | PressureKind::Surcharge => r.ground.unwrap_or(f64::NEG_INFINITY),
                    PressureKind::Groundwater | PressureKind::Fluid => r.water.unwrap_or(f64::NEG_INFINITY),
                };
                if w.z[0] >= top {
                    continue;
                }
                let load = match kind {
                    PressureKind::Groundwater | PressureKind::Fluid => {
                        AreaLoadKind::Hydrostatic { direction: LoadDirection::Local3, level: top, unit_weight: w.sign * set.gamma_w }
                    }
                    PressureKind::Earth | PressureKind::Surcharge => {
                        let mut points = load_points(&r, *kind, def.surcharge_apart);
                        for p in &mut points {
                            p[1] *= w.sign;
                        }
                        AreaLoadKind::ZProfile { direction: LoadDirection::Local3, points }
                    }
                };
                loads[slot].push((w.area, load));
            }
        }
        out.sets.push(r);
    }
    for kind in PressureKind::ALL {
        let l = std::mem::take(&mut loads[kind.index()]);
        if !l.is_empty() {
            out.patterns.push(PatternLoads { kind, name: def.spec(kind).name.trim().to_string(), loads: l });
        }
    }
    let soil = def.sets.iter().any(|s| s.soil.is_some());
    let us = model.standards.as_ref().is_some_and(|s| !matches!(s.region, keystone_core::model::standards::Region::Eurocode));
    if soil && us {
        out.notes.push(
            "ASCE 7-22 Chapter 2 factors lateral earth and groundwater pressure (H) differently from dead load: the combination wizard treats these patterns by \
             their category, so check the H factors of your combinations."
                .into(),
        );
    }
    if out.patterns.is_empty() {
        out.notes.push("Nothing to load: every wall lies above the ground and the water levels.".into());
    }
    Ok(out)
}

/// The soil (and, when merged, surcharge) profile written as the load:
/// from the ground level down to the bottom of the set's walls.
fn load_points(r: &SetResult, kind: PressureKind, surcharge_apart: bool) -> Vec<[f64; 2]> {
    let find = |k: PressureKind| r.profiles.iter().find(|(x, _)| *x == k).map(|(_, p)| p.clone()).unwrap_or_default();
    match kind {
        PressureKind::Surcharge => find(PressureKind::Surcharge),
        _ if surcharge_apart => find(PressureKind::Earth),
        _ => {
            // Soil + surcharge: the breakpoints of both, values summed.
            let (e, q) = (find(PressureKind::Earth), find(PressureKind::Surcharge));
            if q.is_empty() {
                return e;
            }
            let mut out: Vec<[f64; 2]> = Vec::new();
            for (k, p) in e.iter().enumerate() {
                if k == 0 {
                    // The ground: no pressure above it, soil + surcharge just below.
                    out.push([p[0], 0.0]);
                    out.push([p[0], p[1] + z_profile_value(&q, p[0])]);
                } else {
                    out.push([p[0], p[1] + z_profile_value(&q, p[0])]);
                }
            }
            out
        }
    }
}

/// The walls, coefficient, profiles and trace of one set.
fn set_result(model: &Model, def: &EarthPressureLoads, set: &WallSet, model_centre: V3) -> Result<SetResult, String> {
    let name = &set.name;
    let areas: Vec<AreaId> = set.areas.iter().copied().filter(|&a| model.areas.contains(a)).collect();
    if areas.is_empty() {
        return Err(format!("Set '{name}' has no walls: select its walls (areas) and use Set from selection"));
    }
    let mut geo = Vec::new();
    for &a in &areas {
        let pts: Vec<V3> = model.areas[a].joints.iter().map(|&j| model.joints[j].position).collect();
        let (n, c) = plane(&pts);
        let len = dot(n, n).sqrt();
        if !(len > 0.0) {
            return Err(format!("Set '{name}': area '{}' has no area", model.areas[a].name));
        }
        let n = [n[0] / len, n[1] / len, n[2] / len];
        let z = pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |z, p| [z[0].min(p[2]), z[1].max(p[2])]);
        geo.push((a, n, c, 0.5 * len, z));
    }
    if set.soil.is_some() {
        if let Some(&(a, ..)) = geo.iter().find(|g| g.1[2].abs() > std::f64::consts::FRAC_1_SQRT_2) {
            return Err(format!(
                "Set '{name}': area '{}' is closer to horizontal than vertical; earth pressure acts on walls",
                model.areas[a].name
            ));
        }
    }
    // The centre of the set's areas (weighted by area).
    let total: f64 = geo.iter().map(|g| g.3).sum();
    let centre = geo.iter().fold([0.0; 3], |c, g| [c[0] + g.2[0] * g.3 / total, c[1] + g.2[1] * g.3 / total, c[2] + g.2[2] * g.3 / total]);
    let size = geo.iter().map(|g| g.3.sqrt()).fold(0.0, f64::max).max(1e-9);
    let mut walls = Vec::new();
    for &(a, n, c, _, z) in &geo {
        // +1 when the soil or fluid is on the +3 side.
        let on_plus = match set.side {
            PressureSide::Positive3 => 1.0,
            PressureSide::Negative3 => -1.0,
            PressureSide::Inside | PressureSide::Outside => {
                let mut t = dot(n, sub(centre, c));
                if t.abs() <= 1e-6 * size {
                    t = dot(n, sub(model_centre, c));
                }
                if t.abs() <= 1e-6 * size {
                    return Err(format!(
                        "Set '{name}': cannot tell which side of area '{}' is {}; choose the +3 or −3 side",
                        model.areas[a].name,
                        if set.side == PressureSide::Inside { "inside" } else { "outside" }
                    ));
                }
                let inside = t.signum();
                if set.side == PressureSide::Inside { inside } else { -inside }
            }
        };
        walls.push(Wall { area: a, sign: -on_plus, z });
    }
    let zr = geo.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |r, g| [r[0].min(g.4[0]), r[1].max(g.4[1])]);
    let (lo, hi) = (zr[0], zr[1]);
    let l = TraceUnit::Length;
    let pr = TraceUnit::Pressure;
    let uw = TraceUnit::UnitWeight;
    let n = TraceUnit::Dimensionless;
    let mut tr = TraceSection::new(format!("Set {name}: {} wall(s), Z = {} … {} m", walls.len(), crate::trace::fmt_sig(lo), crate::trace::fmt_sig(hi)));
    if !(set.gamma_w > 0.0 && set.gamma_w.is_finite()) && set.water.is_some() {
        return Err(format!("Set '{name}': the unit weight of the water γw must be positive"));
    }
    if set.water.is_some_and(|w| !w.is_finite()) {
        return Err(format!("Set '{name}': the water level is not a number"));
    }
    let mut profiles: Vec<(PressureKind, Vec<[f64; 2]>)> = Vec::new();
    let mut k_out = None;
    let mut kinks: Vec<f64> = Vec::new();
    match &set.soil {
        Some(soil) => {
            coefficients::check(name, soil)?;
            let g = soil.ground;
            tr.input("", "Ground level", "G", g, l);
            tr.input("", "Unit weight of the soil", "γ", soil.gamma, uw);
            let k = coefficients::normal_coefficient(soil, &mut tr);
            k_out = Some(k);
            if g <= lo {
                tr.note("The ground is at or below the bottom of the walls: no soil pressure.");
            } else {
                kinks.push(g);
                // The water table within the soil (clipped to the ground).
                let wt = set.water.map(|w| w.min(g)).filter(|&w| w > lo);
                let mut pts = vec![[g, 0.0]];
                let sigma_w = match wt {
                    Some(w) => {
                        tr.input("", "Water table", "W", set.water.unwrap_or(w), l);
                        tr.input("", "Submerged unit weight below the water table", "γ'", soil.gamma_sub, uw);
                        let s = tr.value("", "Effective vertical stress at the water table", "σ'v(W)", "{γ}·({G} − {W})", &[("γ", soil.gamma, uw), ("G", g, l), ("W", w, l)], soil.gamma * (g - w), pr);
                        if w < g {
                            pts.push([w, k * s]);
                            kinks.push(w);
                        }
                        Some((w, s))
                    }
                    None => None,
                };
                let sigma_b = match sigma_w {
                    Some((w, s)) => tr.value(
                        "",
                        "Effective vertical stress at the bottom",
                        "σ'v(b)",
                        "{σ'v(W)} + {γ'}·({W} − {zb})",
                        &[("σ'v(W)", s, pr), ("γ'", soil.gamma_sub, uw), ("W", w, l), ("zb", lo, l)],
                        s + soil.gamma_sub * (w - lo),
                        pr,
                    ),
                    None => tr.value("", "Effective vertical stress at the bottom", "σ'v(b)", "{γ}·({G} − {zb})", &[("γ", soil.gamma, uw), ("G", g, l), ("zb", lo, l)], soil.gamma * (g - lo), pr),
                };
                let p_b = tr.value("EN 1997-1 9.5", "Soil pressure normal to the wall at the bottom", "σ'h(b)", "{K}·{σ'v(b)}", &[("K", k, n), ("σ'v(b)", sigma_b, pr)], k * sigma_b, pr);
                pts.push([lo, p_b]);
                profiles.push((PressureKind::Earth, pts));
                if soil.surcharge > 0.0 {
                    let q = tr.value("EN 1997-1 9.5", "Surcharge pressure (uniform below the ground)", "K·q", "{K}·{q}", &[("K", k, n), ("q", soil.surcharge, pr)], k * soil.surcharge, pr);
                    profiles.push((PressureKind::Surcharge, vec![[g, 0.0], [g, q], [lo, q]]));
                    if !def.surcharge_apart {
                        tr.note("The surcharge is added to the soil pressure pattern.");
                    }
                }
                if let Some(w) = set.water.filter(|&w| w > lo) {
                    let pw = tr.value(
                        "EN 1997-1 9.6",
                        "Water pressure at the bottom",
                        "u(b)",
                        "{γw}·({W} − {zb})",
                        &[("γw", set.gamma_w, uw), ("W", w, l), ("zb", lo, l)],
                        set.gamma_w * (w - lo),
                        pr,
                    );
                    profiles.push((PressureKind::Groundwater, vec![[w, 0.0], [lo, pw]]));
                }
            }
        }
        None => match set.water {
            Some(w) if w > lo => {
                tr.input("", "Fluid level", "h", w, l);
                let pw = tr.value("", "Fluid pressure at the bottom", "p(b)", "{γw}·({h} − {zb})", &[("γw", set.gamma_w, uw), ("h", w, l), ("zb", lo, l)], set.gamma_w * (w - lo), pr);
                profiles.push((PressureKind::Fluid, vec![[w, 0.0], [lo, pw]]));
            }
            Some(_) => tr.note("The fluid level is at or below the bottom of the walls: no pressure."),
            None => return Err(format!("Set '{name}' has neither soil nor a fluid level")),
        },
    }
    // Profiles over the walls' height, for the preview and the resultants.
    let mut r = SetResult { name: name.clone(), walls, z: [lo, hi], k: k_out, ground: set.soil.as_ref().map(|s| s.ground), water: set.water, profiles, trace: tr };
    let total = r.resultant(None);
    let lw = TraceUnit::LineLoad;
    for (kind, pts) in &r.profiles {
        let s = resultant(&clip_profile(pts, lo, hi), lo);
        r.trace.value("", &format!("{} resultant per metre of wall", kind.label()), &format!("R({})", short(*kind)), "", &[], s.force, lw);
        if s.force != 0.0 {
            r.trace.value("", "Height of the resultant above the bottom", &format!("e({})", short(*kind)), "", &[], s.height(), l);
        }
    }
    r.trace.value("", "Total resultant per metre of wall", "R", "", &[], total.force, lw);
    r.trace.value("", "Moment about the bottom per metre of wall", "M", "", &[], total.moment, TraceUnit::Moment);
    if kinks.iter().any(|&z| z > lo + 1e-9 && z < hi - 1e-9) {
        r.trace.note(
            "The analysis takes the pressure at the mesh nodes: put a mesh line (or an area edge) at the ground level and at the water table to place the kinks exactly.",
        );
    }
    Ok(r)
}

fn short(kind: PressureKind) -> &'static str {
    match kind {
        PressureKind::Earth => "E",
        PressureKind::Surcharge => "Q",
        PressureKind::Groundwater => "W",
        PressureKind::Fluid => "F",
    }
}
