//! Automatic wind loads on the main wind force resisting system of
//! buildings, as storey forces.
//!
//! * [`common`]: storeys with tributary walls and loaded widths, storey
//!   forces, and the patterns (code load cases) made from them;
//! * [`asce7`]: ASCE 7-22 directional procedure (Chapters 26 and 27);
//! * [`en1991_1_4`]: EN 1991-1-4 wall pressures (Sections 4, 5 and 7.2.2);
//! * [`generate`]: writes the forces into the model as generated Wind
//!   patterns and linear static cases.
//!
//! [`compute`] evaluates a [`WindLoads`] definition without changing the
//! model (the dialog's preview); [`generate()`] computes and writes it (one
//! undo step when called through the session command).

pub mod asce7;
pub mod common;
pub mod en1991_1_4;
pub mod generate;

pub use crate::seismic::Direction;
pub use crate::trace::{TraceSection, TraceStep, TraceUnit};
pub use common::roof::{RoofLoads, Zone};
pub use common::{ForceSet, RoofCase, WindDirectionResult, WindPattern, WindStorey, WindStoreyForce, WindStoreys};
pub use crate::snow::roof::{RoofGeometry, Shape};
pub use generate::{Applied, apply, remove};
pub use keystone_core::wind::*;

use keystone_core::Model;
use serde::Serialize;

/// Storeys, parameters, forces and patterns of a definition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindOutcome {
    /// "ASCE 7-22" or "EN 1991-1-4".
    pub code: &'static str,
    pub storeys: WindStoreys,
    /// Storey table (levels, tributary walls, widths) as a trace section.
    pub storey_trace: TraceSection,
    /// Code parameters.
    pub parameters: TraceSection,
    /// Forces per wind direction (only directions that are generated).
    pub directions: Vec<WindDirectionResult>,
    /// The patterns to generate (without the prefix).
    pub patterns: Vec<WindPattern>,
    /// The roofs with roof pressures (empty without roofs).
    pub roofs: Vec<WindRoofOutcome>,
    /// The roof loads of each pattern (same order as `patterns`; empty
    /// without roofs and for the patterns of the walls only).
    pub roof_loads: Vec<RoofLoads>,
}

/// One roof of the outcome: its geometry, trace and the zones of each pattern.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindRoofOutcome {
    pub name: String,
    pub geometry: RoofGeometry,
    pub trace: TraceSection,
    /// Zones with net pressures per pattern (same order as the outcome's
    /// patterns; empty for patterns without roof pressures).
    pub zones: Vec<Vec<Zone>>,
}

impl WindOutcome {
    /// Every trace section in reading order.
    pub fn trace(&self) -> Vec<&TraceSection> {
        let mut v = vec![&self.storey_trace, &self.parameters];
        v.extend(self.directions.iter().map(|d| &d.trace));
        v.extend(self.roofs.iter().map(|r| &r.trace));
        v
    }

    /// The trace as text lines (SI units), for logs and the calculation package.
    pub fn trace_lines(&self) -> Vec<String> {
        let sections: Vec<TraceSection> = self.trace().into_iter().cloned().collect();
        crate::trace::render_lines(&sections, &crate::trace::fmt_si)
    }

    pub fn direction(&self, d: Direction) -> Option<&WindDirectionResult> {
        self.directions.iter().find(|r| r.direction == d)
    }
}

/// The wind directions of a definition the model can carry (active UX / UY).
pub fn directions(model: &Model, def: &WindLoads) -> Vec<Direction> {
    Direction::ALL.into_iter().filter(|d| def.directions[d.index()] && model.options.active_dofs[d.index()]).collect()
}

/// Evaluates a definition on the model: storeys, the code's pressures and
/// storey forces with traces, and the patterns to generate.
pub fn compute(model: &Model, def: &WindLoads) -> Result<WindOutcome, String> {
    if let Some(p) = def.plan {
        if !(p[0] > 0.0 && p[1] > 0.0) {
            return Err("The plan dimensions must be positive.".into());
        }
    }
    let storeys = common::storeys::storeys(model, &def.levels, def.base_elevation, def.plan)?;
    let dirs = directions(model, def);
    if dirs.is_empty() {
        return Err("No direction to generate: choose X or Y (the analysis must have the direction active).".into());
    }
    for &d in &dirs {
        if storeys.storeys.iter().all(|s| s.width[d.index()] <= 0.0) {
            return Err(format!("Wind along {}: the building has no width across the wind; give the plan dimensions.", d.label()));
        }
    }
    let mut envelope = None;
    let (parameters, directions, patterns) = match &def.code {
        WindCode::Asce7_22(p) => {
            if !(p.v > 0.0 && p.kzt > 0.0 && p.kd > 0.0 && p.ke.is_none_or(|k| k > 0.0)) {
                return Err("V, Kzt, Kd and Ke must be positive.".into());
            }
            match p.gust {
                Asce7Gust::Given(g) if g <= 0.0 => return Err("The gust-effect factor must be positive.".into()),
                Asce7Gust::Flexible { n1, damping } if !(n1[0] > 0.0 && n1[1] > 0.0 && damping > 0.0) => {
                    return Err("The natural frequencies and the damping ratio must be positive.".into());
                }
                _ => {}
            }
            if !p.cases.iter().any(|&c| c) && !p.minimum {
                return Err("Choose at least one load case.".into());
            }
            if !(def.roof_options.parapet >= 0.0) {
                return Err("The parapet height must not be negative.".into());
            }
            match &p.procedure {
                Asce7Procedure::Directional => {
                    let (g, r) = asce7::mwfrs::compute(p, &storeys, &dirs, def.roof_options.parapet);
                    (g, r, common::asce7_patterns(&dirs, p.cases, p.minimum))
                }
                Asce7Procedure::Envelope(env) => {
                    let (g, r, par) = asce7::envelope::compute(p, env, &storeys, &dirs, def.roof_options.parapet, !def.roofs.is_empty())?;
                    envelope = Some(par);
                    (g, r, common::asce7_envelope_patterns(&dirs, env.torsion, p.minimum))
                }
            }
        }
        WindCode::En1991_1_4(p) => {
            if !(p.vb0 > 0.0 && p.cdir > 0.0 && p.cseason > 0.0 && p.co > 0.0 && p.rho > 0.0 && p.ki > 0.0) {
                return Err("vb,0, cdir, cseason, co, ρ and kI must be positive.".into());
            }
            match p.structural {
                StructuralFactor::Given(c) if c <= 0.0 => return Err("cs·cd must be positive.".into()),
                StructuralFactor::Detailed { n1, delta } if !(n1.iter().all(|&f| f > 0.0) && delta.iter().all(|&x| x > 0.0)) => {
                    return Err("The frequencies n1 and the logarithmic decrements δ must be positive.".into());
                }
                _ => {}
            }
            let (g, r) = en1991_1_4::walls::compute(p, &storeys, &dirs);
            (g, r, common::en1991_patterns(&dirs, p.torsion))
        }
    };
    if patterns.is_empty() {
        return Err("No pattern to generate: cases 3 and 4 need both directions.".into());
    }
    let mut st = TraceSection::new("Storeys and tributary walls");
    for n in &storeys.notes {
        st.note(n.clone());
    }
    let l = TraceUnit::Length;
    st.input("", "Base (ground) elevation", "zbase", storeys.base, l);
    st.input("", "Building plan dimension in x", "Lx", storeys.plan[0], l);
    st.input("", "Building plan dimension in y", "Ly", storeys.plan[1], l);
    for s in &storeys.storeys {
        let n = &s.name;
        st.input("", &format!("Storey {n} elevation"), &format!("z{n}"), s.elevation, l);
        st.input("", &format!("Storey {n} height above the ground"), &format!("h{n}"), s.height, l);
        st.note(format!(
            "Storey {n}: tributary wall {:.3}…{:.3} m above the ground, loaded widths {:.3} m (wind along X) and {:.3} m (wind along Y), {} joint(s){}.",
            s.zone[0],
            s.zone[1],
            s.width[0],
            s.width[1],
            s.joints.len(),
            if s.diaphragm.is_some() { ", one rigid diaphragm" } else { "" }
        ));
    }
    let (patterns, roofs, roof_loads) = if def.roofs.is_empty() {
        (patterns, Vec::new(), Vec::new())
    } else {
        roof_pressures(model, def, &storeys, &directions, patterns, envelope.as_ref())?
    };
    Ok(WindOutcome { code: def.code.label(), storeys, storey_trace: st, parameters, directions, patterns, roofs, roof_loads })
}

/// Patterns, roofs and the roof loads of each pattern.
type RoofParts = (Vec<WindPattern>, Vec<WindRoofOutcome>, Vec<RoofLoads>);

/// The roof zones of one roof for wind along a direction with a sign, per variant.
type Variants = Vec<Vec<Zone>>;

/// Roof pressures: the roofs' geometry, the code's zones for every wind
/// direction, sign and variant, the patterns with roof pressures and their
/// loads on the roofs' objects.
fn roof_pressures(
    model: &Model,
    def: &WindLoads,
    storeys: &WindStoreys,
    directions: &[WindDirectionResult],
    patterns: Vec<WindPattern>,
    envelope: Option<&asce7::envelope::EnvelopeParams>,
) -> Result<RoofParts, String> {
    let names: std::collections::BTreeSet<&str> = def.roofs.iter().map(|r| r.name.as_str()).collect();
    if names.len() != def.roofs.len() {
        return Err("Every roof needs its own name.".into());
    }
    let opts = &def.roof_options;
    let mut roofs = Vec::new();
    // variants[roof][direction index][sign index]
    let mut variants: Vec<[[Variants; 2]; 2]> = Vec::new();
    // Internal pressure magnitudes per roof [for +, for −] (Pa, acting outward on the roof when positive).
    let mut internal: Vec<[f64; 2]> = Vec::new();
    for r in &def.roofs {
        if r.is_empty() {
            return Err(format!("Roof '{}' has nothing to load: add its areas, floor load areas or frames.", r.name));
        }
        if !r.frames.is_empty() && !(r.frame_width > 0.0) {
            return Err(format!("Roof '{}': the tributary width of the frames must be positive.", r.name));
        }
        let g = common::roof::geometry(model, r)?;
        if let Some(par) = envelope {
            asce7::envelope::check_roof(par, &g).map_err(|e| format!("Roof '{}' (envelope procedure): {e}.", r.name))?;
            let mut tr = TraceSection::new(format!("Roof '{}': roof pressures, envelope procedure (Chapter 28)", r.name));
            let n = TraceUnit::Dimensionless;
            tr.note(format!(
                "{} roof, ridge along {}, plan {:.3} × {:.3} m. p = qh·Kd·[(GCpf) − (GCpi)] (28.3-1) with qh·Kd = {:.1} Pa, a = {:.3} m, he = {:.3} m; zones of Figure 28.3-1 (Load Cases 1 and 2) and Figure 28.3-2 (3 and 4) as the storey forces use them, every corner the windward corner in turn (28.3.2.1).",
                g.shape.label(),
                ["Y", "X"][g.axis.across()],
                g.u[1] - g.u[0],
                g.along[1] - g.along[0],
                par.q,
                par.a,
                par.he
            ));
            tr.note("28.3.2.1: zones 2E and 3E lie along the roof edge perpendicular to the ridge nearest the windward corner, 2a wide; for a flat roof the zone 2/3 boundary is at mid-width; a negative (GCpf) of zone 2 or 2E applies over min(0.5·L, 2.5·he) from the windward edge and zone 3 or 3E beyond, to the ridge. The same split is applied to 2T (Load Case 3), as in the storey forces (the text names zones 2 and 2E). In Load Case 2 (wind along the ridge) zone 2 is kept over its whole slope: from which edge the 2.5·he distance is measured there is not stated (the more negative value is kept).");
            if g.shape == Shape::Duopitch {
                tr.note("Load Cases 2 and 4 (wind along the ridge): zones 2/2E on one slope and 3/3E on the other give the roof a horizontal force across the wind direction; it acts through the roof loads (the storey forces of the walls have none across the wind).");
            }
            let mut per: [[Variants; 2]; 2] = Default::default();
            for dr in directions {
                let d = dr.direction;
                for (si, sign) in [1.0, -1.0].into_iter().enumerate() {
                    let mut v = Vec::new();
                    for torsional in if par.torsion { vec![false, true] } else { vec![false] } {
                        for corner in [1.0, -1.0] {
                            v.push(asce7::envelope::roof_zones(par, &g, storeys, d, sign, corner, torsional));
                        }
                    }
                    per[d.index()][si] = v;
                }
            }
            for (zi, z) in per[directions[0].direction.index()][0][0].iter().enumerate() {
                tr.value("Fig. 28.3-1", &format!("Zone {}, wind towards +{}, windward corner a", z.name, directions[0].direction.label()), &format!("p{}", zi + 1), "qh·Kd·{GCpf}", &[("GCpf", z.cp, n)], z.p, TraceUnit::Pressure);
            }
            let ints = if opts.internal {
                let pi = tr.value("28.3-1", "Internal pressure on the roof", "pi", "qh·Kd·{GCpi}", &[("GCpi", par.gcpi, n)], par.q * par.gcpi, TraceUnit::Pressure);
                [pi, -pi]
            } else {
                [0.0, 0.0]
            };
            variants.push(per);
            internal.push(ints);
            roofs.push(WindRoofOutcome { name: r.name.clone(), geometry: g, trace: tr, zones: Vec::new() });
            continue;
        }
        let supported = matches!((&def.code, g.shape), (_, Shape::Flat | Shape::Monopitch | Shape::Duopitch) | (WindCode::En1991_1_4(_), Shape::Hip));
        if !supported {
            let why = match (&def.code, g.shape) {
                (WindCode::En1991_1_4(_), Shape::MultiSpan) => {
                    "7.2.7 derives multispan roofs from the single spans with the factors of Figure 7.10, but which unit is a span in configurations c and d, where zones F, G, J lie for wind along the ridges, and how the factors apply there are not stated, and no published example applying them was found; not generated — divide the roof into its spans as separate roofs and apply the factors by hand"
                }
                (WindCode::En1991_1_4(_), Shape::Dome) => "domes (7.2.8, Figure 7.12) are not generated",
                (WindCode::En1991_1_4(_), _) => "vaulted roofs (7.2.8) are not generated",
                (WindCode::Asce7_22(_), Shape::Dome) => "domed roofs (Figure 27.3-2) are not generated",
                (WindCode::Asce7_22(_), Shape::Hip) => "Figure 27.3-1 gives no hip-roof coefficients for the directional procedure; use the envelope procedure (Chapter 28) for low-rise buildings",
                _ => "Figure 27.3-1 covers flat, monopitch and gable roofs (curved roofs: Figure 27.3-3 is not built in)",
            };
            return Err(format!("Roof '{}': {} roof: {why}.", r.name, g.shape.label().to_lowercase()));
        }
        let mut tr = TraceSection::new(format!("Roof '{}': roof pressures", r.name));
        let mut per: [[Variants; 2]; 2] = Default::default();
        let ints = match &def.code {
            WindCode::Asce7_22(p) => {
                let ctx = asce7::roof::Context::new(p, &g, storeys, opts, &mut tr);
                for dr in directions {
                    for (si, sign) in [1.0, -1.0].into_iter().enumerate() {
                        per[dr.direction.index()][si] = ctx.variants(dr, sign, &mut tr).map_err(|e| format!("Roof '{}': {e}", r.name))?;
                    }
                }
                ctx.internal(opts, &mut tr)
            }
            WindCode::En1991_1_4(p) => {
                let ctx = en1991_1_4::roof::Context::new(p, &g, storeys, opts, &mut tr).map_err(|e| format!("Roof '{}': {e}", r.name))?;
                for dr in directions {
                    for (si, sign) in [1.0, -1.0].into_iter().enumerate() {
                        per[dr.direction.index()][si] = ctx.variants(dr, sign, &mut tr).map_err(|e| format!("Roof '{}': {e}", r.name))?;
                    }
                }
                ctx.internal(opts, &mut tr)
            }
        };
        variants.push(per);
        internal.push(ints);
        roofs.push(WindRoofOutcome { name: r.name.clone(), geometry: g, trace: tr, zones: Vec::new() });
    }
    let count = |d: Direction, si: usize| variants.iter().map(|v| v[d.index()][si].len()).max().unwrap_or(0);
    let case = match &def.code {
        WindCode::Asce7_22(_) => "roof Cp of Fig. 27.3-1",
        WindCode::En1991_1_4(_) => "roof cpe,10 of 7.2.3–7.2.5",
    };
    let patterns = if envelope.is_some() { common::with_envelope_roof_patterns(patterns, opts.internal) } else { common::with_roof_patterns(patterns, &count, opts.internal, case) };
    let mut loads = Vec::new();
    for (k, pat) in patterns.iter().enumerate() {
        let mut out = RoofLoads::default();
        for (ri, (r, ro)) in def.roofs.iter().zip(roofs.iter_mut()).enumerate() {
            let Some(rc) = pat.roof else {
                ro.zones.push(Vec::new());
                continue;
            };
            let si = usize::from(rc.sign < 0.0);
            let vs = &variants[ri][rc.direction.index()][si];
            let Some(zones) = vs.get(rc.variant).or_else(|| vs.last()) else {
                ro.zones.push(Vec::new());
                continue;
            };
            let pi = match rc.internal {
                1 => internal[ri][0],
                -1 => internal[ri][1],
                _ => 0.0,
            };
            let net: Vec<Zone> = zones.iter().map(|z| if z.is_friction() { z.clone() } else { Zone { p: z.p - pi, ..z.clone() } }).collect();
            common::roof::place(model, r, &ro.geometry, &net, opts.fit, &mut out).map_err(|e| format!("{}{}: roof '{}': {e}", def.prefix, pat.suffix, r.name))?;
            ro.zones.push(net);
        }
        let _ = k;
        loads.push(out);
    }
    if def.roofs.len() > 1 {
        if let Some(r) = roofs.first_mut() {
            r.trace.note("Several roofs: variant k of every roof acts in the same pattern (a roof with fewer variants keeps its last one).");
        }
    }
    Ok((patterns, roofs, loads))
}

/// A generated wind case whose pattern carries roof pressures: it must not
/// be reversed (suction on a roof stays suction when the wind turns), so
/// the combination wizard uses it with one sign.
pub fn one_sign_case(model: &Model, case: keystone_core::CaseId) -> bool {
    let Some(w) = model.wind.as_ref() else { return false };
    if w.roofs.is_empty() || !w.cases.contains(&case) {
        return false;
    }
    let Some(c) = model.cases.get(case) else { return false };
    let keystone_core::LoadCaseKind::LinearStatic { loads, .. } = &c.kind else { return false };
    loads.iter().any(|pf| {
        model.area_loads.iter().any(|l| l.pattern == pf.pattern)
            || model.frame_loads.iter().any(|l| l.pattern == pf.pattern && l.generated.is_none())
            || model.load_areas.values().any(|a| a.loads.iter().any(|l| l.pattern == pf.pattern))
    })
}

/// Computes the definition and writes it into the model.
pub fn generate(model: &mut Model, def: &WindLoads) -> Result<(WindOutcome, Applied), String> {
    let outcome = compute(model, def)?;
    let applied = apply(model, def, &outcome);
    Ok((outcome, applied))
}
