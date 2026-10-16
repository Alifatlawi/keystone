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
pub use common::{ForceSet, WindDirectionResult, WindPattern, WindStorey, WindStoreyForce, WindStoreys};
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
}

impl WindOutcome {
    /// Every trace section in reading order.
    pub fn trace(&self) -> Vec<&TraceSection> {
        let mut v = vec![&self.storey_trace, &self.parameters];
        v.extend(self.directions.iter().map(|d| &d.trace));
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
            let (g, r) = asce7::mwfrs::compute(p, &storeys, &dirs);
            (g, r, common::asce7_patterns(&dirs, p.cases, p.minimum))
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
    Ok(WindOutcome { code: def.code.label(), storeys, storey_trace: st, parameters, directions, patterns })
}

/// Computes the definition and writes it into the model.
pub fn generate(model: &mut Model, def: &WindLoads) -> Result<(WindOutcome, Applied), String> {
    let outcome = compute(model, def)?;
    let applied = apply(model, def, &outcome);
    Ok((outcome, applied))
}
