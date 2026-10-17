//! Seismic loads the engineer works out by hand, for codes the program does
//! not implement (SBC 301, ECP 201, UBC 97, …):
//!
//! * a base shear coefficient: V = C·W, distributed over the height as
//!   Fx = Cvx·V with Cvx = wx·hx^k / Σ wi·hi^k (the form of ASCE 7-22
//!   12.8-12/12.8-13; k = 1 is the inverted triangle of EN 1998-1 4.11 and
//!   most other codes);
//! * storey forces typed per storey: Fx, Fy and a moment Mz per direction,
//!   at the centre of mass or at a given plan point.
//!
//! Both use the storeys and masses of the other generators (W from the mass
//! source) and the same accidental eccentricity: Mt = ±e·Fx with
//! e = ratio·L (L the plan dimension perpendicular to the forces).

use super::common::{Direction, DirectionResult, StoreyForce, Storeys, TraceSection, TraceUnit, distribution, storey_forces};
use keystone_core::GRAVITY;
use keystone_core::seismic::{UserCoefficient, UserStoreyForces};

const NOTE: &str = "Values given by the user (worked out by hand from the governing code); the program applies them as given and does not check them against any code.";

/// V = C·W with the height exponent k, per direction.
pub fn coefficient(p: &UserCoefficient, storeys: &Storeys, directions: &[Direction], ratio: f64) -> Result<(TraceSection, Vec<DirectionResult>), String> {
    let mut g = TraceSection::new("User coefficient: parameters");
    g.note(NOTE);
    let n = TraceUnit::Dimensionless;
    let mut out = Vec::new();
    for &d in directions {
        let i = d.index();
        let dl = d.label();
        let (c, k) = (p.c[i], p.k[i]);
        if !(c >= 0.0 && c.is_finite()) {
            return Err(format!("The base shear coefficient C in {dl} must not be negative."));
        }
        if !(0.0..=4.0).contains(&k) {
            return Err(format!("The height exponent k in {dl} must be between 0 and 4."));
        }
        let mut tr = TraceSection::new(format!("User coefficient: equivalent static forces, direction {dl}"));
        let c = tr.input("user", "Base shear coefficient", "C", c, n);
        let w = storeys.mass(d) * GRAVITY;
        tr.value("mass source", "Seismic weight (mass source × g)", "W", "Σ{wx}", &[("wx", w, TraceUnit::Force)], w, TraceUnit::Force);
        let v = tr.value("user", "Base shear", "V", "{C}·{W}", &[("C", c, n), ("W", w, TraceUnit::Force)], c * w, TraceUnit::Force);
        let k = tr.input("user", "Height exponent", "k", k, n);
        tr.note("Fx = Cvx·V with Cvx = wx·hx^k / Σ wi·hi^k; s = hx^k below.");
        let shape: Vec<f64> = storeys.storeys.iter().map(|s| if s.height > 0.0 { s.height.powf(k) } else { 0.0 }).collect();
        let (forces, overturning) = storey_forces(storeys, d, &shape, v, ratio, None, ("Cvx", "e = r·L"), &mut tr);
        if ratio > 0.0 {
            tr.note(format!("Accidental torsion: centre of mass displaced ±{:.1} % of the plan dimension perpendicular to {dl}.", ratio * 100.0));
        }
        out.push(DirectionResult { direction: d, period: 0.0, coefficient: c, weight: w, base_shear: v, exponent: Some(k), forces, overturning, trace: tr, governing: "", minimum: false });
    }
    Ok((g, out))
}

/// Storey forces as given, per direction.
pub fn forces(p: &UserStoreyForces, storeys: &Storeys, directions: &[Direction], ratio: f64) -> Result<(TraceSection, Vec<DirectionResult>), String> {
    let mut g = TraceSection::new("User storey forces: parameters");
    g.note(NOTE);
    let names: Vec<&str> = storeys.storeys.iter().map(|s| s.name.as_str()).collect();
    for (k, r) in p.rows.iter().enumerate() {
        if !names.contains(&r.storey.as_str()) {
            return Err(format!("Storey forces: '{}' is not one of the storeys found ({}).", r.storey, names.join(", ")));
        }
        if p.rows[..k].iter().any(|o| o.storey == r.storey) {
            return Err(format!("Storey forces: storey '{}' is given twice.", r.storey));
        }
        if r.force.iter().chain(&r.moment).chain(r.point.iter().flatten()).any(|v| !v.is_finite()) {
            return Err(format!("Storey forces: the values of storey '{}' must be numbers.", r.storey));
        }
    }
    let (f_u, m_u, l_u) = (TraceUnit::Force, TraceUnit::Moment, TraceUnit::Length);
    let mut out = Vec::new();
    for &d in directions {
        let i = d.index();
        let dl = d.label();
        let mut tr = TraceSection::new(format!("User storey forces, direction {dl}"));
        let given: Vec<f64> = storeys.storeys.iter().map(|s| p.rows.iter().find(|r| r.storey == s.name).map_or(0.0, |r| r.force[i])).collect();
        let h: Vec<f64> = storeys.storeys.iter().map(|s| s.height).collect();
        let (shear, otm) = distribution::shears_and_moments(&given, &h);
        let v: f64 = given.iter().sum();
        let w = storeys.mass(d) * GRAVITY;
        let mut forces = Vec::new();
        for (k, st) in storeys.storeys.iter().enumerate() {
            let n = &st.name;
            let row = p.rows.iter().find(|r| r.storey == *n);
            let f = tr.input("user", &format!("Storey {n} force F{dl}"), &format!("F{n}"), given[k], f_u);
            let mut moment = row.map_or(0.0, |r| r.moment[i]);
            if moment != 0.0 {
                tr.input("user", &format!("Storey {n} moment Mz with the {dl} forces"), &format!("Mz{n}"), moment, m_u);
            }
            if let Some(pt) = row.and_then(|r| r.point) {
                // The force at the point = the force at the centre of mass + its moment about it.
                let cm = st.centre_of_mass[i];
                let offset = match d {
                    // Fx at y: Mz = −(y − yCM)·Fx.
                    Direction::X => tr.value(
                        "",
                        &format!("Storey {n} moment of Fx applied at y = {} instead of the centre of mass", pt[1]),
                        &format!("ΔMz{n}"),
                        "−({y}−{yCM})·{F}",
                        &[("y", pt[1], l_u), ("yCM", cm[1], l_u), ("F", f, f_u)],
                        -(pt[1] - cm[1]) * f,
                        m_u,
                    ),
                    // Fy at x: Mz = (x − xCM)·Fy.
                    Direction::Y => tr.value(
                        "",
                        &format!("Storey {n} moment of Fy applied at x = {} instead of the centre of mass", pt[0]),
                        &format!("ΔMz{n}"),
                        "({x}−{xCM})·{F}",
                        &[("x", pt[0], l_u), ("xCM", cm[0], l_u), ("F", f, f_u)],
                        (pt[0] - cm[0]) * f,
                        m_u,
                    ),
                };
                moment += offset;
            }
            let dimension = st.extent[d.perpendicular()];
            let e = ratio * dimension;
            if ratio > 0.0 {
                tr.value(
                    "e = r·L",
                    &format!("Storey {n} accidental torsion"),
                    &format!("Mt{n}"),
                    "{F}·{r}·{L}",
                    &[("F", f, f_u), ("r", ratio, TraceUnit::Dimensionless), ("L", dimension, l_u)],
                    f * e,
                    m_u,
                );
            }
            forces.push(StoreyForce {
                storey: k,
                name: n.clone(),
                weight: st.weight(d),
                height: st.height,
                product: f,
                factor: if v != 0.0 { f / v } else { 0.0 },
                force: f,
                shear: shear[k],
                overturning: otm[k],
                dimension,
                eccentricity: e,
                torsion: f * e,
                amplification: 1.0,
                moment,
            });
        }
        let v = tr.value("", "Base shear", "V", "Σ{F}", &[("F", v, f_u)], v, f_u);
        tr.value("mass source", "Seismic weight (mass source × g)", "W", "Σ{wx}", &[("wx", w, f_u)], w, f_u);
        let c = if w > 0.0 { v / w } else { 0.0 };
        tr.value("", "Base shear over weight", "V/W", "{V}/{W}", &[("V", v, f_u), ("W", w, f_u)], c, TraceUnit::Dimensionless);
        tr.note("Each force is shared by the storey's joints in proportion to their mass (its resultant acts at the centre of mass); moments are applied as for accidental torsion.");
        let overturning = distribution::base_overturning(&given, &h);
        out.push(DirectionResult { direction: d, period: 0.0, coefficient: c, weight: w, base_shear: v, exponent: None, forces, overturning, trace: tr, governing: "", minimum: false });
    }
    Ok((g, out))
}
