//! Automatic seismic loads by the equivalent lateral force methods.
//!
//! * [`common`]: storeys and seismic masses from the mass source, periods
//!   and mode shapes from modal results, vertical distribution, accidental
//!   torsion, calculation traces and irregularity indicators;
//! * [`asce7`]: ASCE 7-22 equivalent lateral force procedure (12.8);
//! * [`en1998`]: EN 1998-1 lateral force method (4.3.3.2);
//! * [`user`]: a base shear coefficient or storey forces given by the user;
//! * [`generate`]: writes the forces into the model as generated Quake
//!   patterns and linear static cases, and records the base shear (and the
//!   torsion pattern) of each direction for response spectrum cases.
//!
//! [`compute`] evaluates a [`SeismicLoads`] definition without changing the
//! model (the dialog's preview); [`generate()`] computes and writes it (one
//! undo step when called through the session command).

pub mod asce7;
pub mod common;
pub mod en1998;
pub mod generate;
pub mod user;

pub use common::irregularity::{Indicators, StoreyIndicator, indicators};
pub use common::{Direction, DirectionResult, Storey, StoreyForce, Storeys, TraceSection, TraceStep, TraceUnit};
pub use generate::{Applied, apply, remove};
pub use keystone_core::seismic::*;

use keystone_core::{GRAVITY, Model};
use keystone_solver::AnalysisResults;
use serde::Serialize;

/// Storeys, parameters and forces of a definition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeismicOutcome {
    /// "ASCE 7-22" or "EN 1998-1".
    pub code: &'static str,
    pub storeys: Storeys,
    /// Storey table (levels, masses, centres of mass) as a trace section.
    pub storey_trace: TraceSection,
    /// Code parameters and period basis.
    pub parameters: TraceSection,
    /// Forces per direction (only directions that are generated).
    pub directions: Vec<DirectionResult>,
    /// Ax per storey and direction applied to the accidental torsion
    /// (ASCE 7-22 12.8.4.3); empty when not amplified.
    pub ax: Vec<[f64; 2]>,
}

impl SeismicOutcome {
    /// Every trace section in reading order.
    pub fn trace(&self) -> Vec<&TraceSection> {
        let mut v = vec![&self.storey_trace, &self.parameters];
        v.extend(self.directions.iter().map(|d| &d.trace));
        v
    }

    /// The trace as text lines (SI units), for logs and the calculation package.
    pub fn trace_lines(&self) -> Vec<String> {
        let sections: Vec<TraceSection> = self.trace().into_iter().cloned().collect();
        common::trace::render_lines(&sections, &common::trace::fmt_si)
    }

    pub fn direction(&self, d: Direction) -> Option<&DirectionResult> {
        self.directions.iter().find(|r| r.direction == d)
    }
}

/// The directions of a definition the model can carry (active UX / UY).
pub fn directions(model: &Model, def: &SeismicLoads) -> Vec<Direction> {
    Direction::ALL.into_iter().filter(|d| def.directions[d.index()] && model.options.active_dofs[d.index()]).collect()
}

/// Evaluates a definition on the model: storeys from the mass source, the
/// code's base shear and storey forces with traces. `results` supplies modal
/// periods and mode shapes when the definition asks for them.
pub fn compute(model: &Model, def: &SeismicLoads, results: Option<&AnalysisResults>) -> Result<SeismicOutcome, String> {
    let masses = keystone_solver::joint_masses(model).map_err(|e| e.to_string())?;
    let storeys = common::storeys::storeys(model, &def.levels, def.base_elevation, &masses)?;
    let dirs = directions(model, def);
    if dirs.is_empty() {
        return Err("No direction to generate: choose X or Y (the analysis must have the direction active).".into());
    }
    if !(def.eccentricity >= 0.0 && def.eccentricity < 1.0) {
        return Err("The accidental eccentricity ratio must be between 0 and 1.".into());
    }
    let ratio = if def.torsion == TorsionMode::None { 0.0 } else { def.eccentricity };
    if def.orthogonal && !(dirs.len() == 2 && def.create_cases) {
        return Err("The orthogonal combination cases (100 % + 30 %) need both directions and the load cases.".into());
    }
    let mut ax_notes = Vec::new();
    let mut ax = Vec::new();
    let (parameters, directions) = match &def.code {
        SeismicCode::Asce7_22(p) => {
            if !(p.r > 0.0 && p.sds >= 0.0 && p.sd1 >= 0.0 && p.tl > 0.0) {
                return Err("R and TL must be positive and SDS, SD1 not negative.".into());
            }
            let sdc = asce7::tables::design_category(p.sds, p.sd1, p.s1, p.risk);
            ax = if p.amplify_torsion && ratio > 0.0 && sdc >= 'C' {
                torsion_amplification(model, def, &storeys, results, &mut ax_notes)
            } else {
                if p.amplify_torsion && ratio > 0.0 {
                    ax_notes.push(format!("12.8.4.3: the amplification Ax applies to seismic design categories C to F; SDC {sdc}: Ax = 1."));
                }
                Vec::new()
            };
            let (mut g, r) = asce7::elf::compute(p, &storeys, &dirs, ratio, &ax, results)?;
            for n in ax_notes.drain(..) {
                g.note(n);
            }
            (g, r)
        }
        SeismicCode::En1998_1(p) => {
            if !(p.q >= 1.0 && p.agr >= 0.0 && p.gamma_i > 0.0 && matches!(p.spectrum_type, 1 | 2)) {
                return Err("q must be at least 1, agR not negative, γI positive and the spectrum type 1 or 2.".into());
            }
            if p.delta.is_some() && def.torsion != TorsionMode::None {
                return Err("The δ factor (4.3.3.2.4) replaces the accidental torsional moments: set accidental torsion to None.".into());
            }
            let top = match p.system {
                En1998PeriodSystem::TopDisplacement { d: Some(d) } => Some(en1998::lateral_force::TopDisplacement { d, analysed: false }),
                En1998PeriodSystem::TopDisplacement { d: None } => {
                    Some(en1998::lateral_force::TopDisplacement { d: common::period::gravity_as_lateral(model, &storeys, &dirs)?, analysed: true })
                }
                _ => None,
            };
            en1998::lateral_force::compute(p, &storeys, &dirs, ratio, results, top)?
        }
        SeismicCode::UserCoefficient(p) => user::coefficient(p, &storeys, &dirs, ratio)?,
        SeismicCode::UserForces(p) => user::forces(p, &storeys, &dirs, ratio)?,
    };
    let mut st = TraceSection::new("Storeys and seismic mass (mass source)");
    for n in &storeys.notes {
        st.note(n.clone());
    }
    let (l, m_u) = (TraceUnit::Length, TraceUnit::Mass);
    st.input("", "Base elevation", "zbase", storeys.base, l);
    if storeys.mass_below > 0.0 {
        st.input("", "Mass at or below the base (carries no seismic load)", "mbase", storeys.mass_below, m_u);
    }
    for s in &storeys.storeys {
        let n = &s.name;
        st.input("", &format!("Storey {n} elevation"), &format!("z{n}"), s.elevation, l);
        st.input("", &format!("Storey {n} height above the base"), &format!("h{n}"), s.height, l);
        let m = s.mass[0].max(s.mass[1]);
        st.value("", &format!("Storey {n} seismic weight"), &format!("w{n}"), "{m}·g", &[("m", m, m_u)], m * GRAVITY, TraceUnit::Force);
        st.input("", &format!("Storey {n} centre of mass, x"), &format!("xCM{n}"), s.centre_of_mass[0][0], l);
        st.input("", &format!("Storey {n} centre of mass, y"), &format!("yCM{n}"), s.centre_of_mass[0][1], l);
        st.input("", &format!("Storey {n} plan dimension in x"), &format!("Lx{n}"), s.extent[0], l);
        st.input("", &format!("Storey {n} plan dimension in y"), &format!("Ly{n}"), s.extent[1], l);
        if s.diaphragm.is_some() {
            st.note(format!("Storey {n} is one rigid diaphragm: torsion is applied as a moment at the joint nearest the centre of mass."));
        }
    }
    Ok(SeismicOutcome { code: def.code.label(), storeys, storey_trace: st, parameters, directions, ax })
}

/// Ax per storey and direction for an ASCE 7 definition that amplifies
/// accidental torsion (12.8.4.3): from the analysis of the generated cases
/// when they were generated with Ax = 1, else the factors the definition
/// stored at its last generation, else 1 (with a note saying what to do).
fn torsion_amplification(model: &Model, def: &SeismicLoads, storeys: &Storeys, results: Option<&AnalysisResults>, notes: &mut Vec<String>) -> Vec<[f64; 2]> {
    let n = storeys.storeys.len();
    let stored = |d: &SeismicLoads| match &d.code {
        SeismicCode::Asce7_22(p) => p.ax.clone(),
        _ => Vec::new(),
    };
    // The loads in the model were generated with Ax = 1 when their definition stored none.
    let generated = model.seismic.as_ref().filter(|s| s.torsion != TorsionMode::None && stored(s).is_empty() && !s.cases.is_empty());
    if let (Some(gen_def), Some(r)) = (generated, results) {
        match common::irregularity::amplification(model, gen_def, &storeys.storeys, r) {
            Ok(ax) => {
                notes.push("12.8.4.3: Ax = (δmax/1.2·δavg)², 1 ≤ Ax ≤ 3 (12.8-15), from the displacements of the generated cases analysed with Ax = 1 (the larger of the ±e cases at each level; the diaphragm taken as rigid, as 12.8.4.3 permits). Ax applies where a Type 1 torsional irregularity exists; where δmax/δavg ≤ 1.2, Ax = 1 anyway. Ax is kept with the definition; to update it, generate once without amplification, analyse, then amplify again.".into());
                return ax;
            }
            Err(e) => notes.push(format!("12.8.4.3: {e}")),
        }
    }
    let own = stored(def);
    if own.len() == n {
        notes.push("12.8.4.3: Ax as stored at the last generation (from an analysis with Ax = 1).".into());
        return own;
    }
    notes.push("12.8.4.3: Ax is not known yet (Ax = 1 used): generate the loads without amplification, run the analysis, then turn the amplification on and generate again.".into());
    Vec::new()
}

/// Computes the definition and writes it into the model.
pub fn generate(model: &mut Model, def: &SeismicLoads, results: Option<&AnalysisResults>) -> Result<(SeismicOutcome, Applied), String> {
    let outcome = compute(model, def, results)?;
    let applied = apply(model, def, &outcome);
    Ok((outcome, applied))
}

/// Seismic parameters the ASCE 7 combination generator needs: (SDS of the
/// vertical seismic load effect Ev = 0.2·SDS·D, ρ, Ω0) from an ASCE 7
/// definition of the model. With the capped SDS of 12.8.1.3 the SDS for Ev
/// is the capped one too: "the values of Cs and Ev are permitted to be
/// calculated using a value of SDS equal to 1.0, but not less than 70 % of
/// SDS" (the generator checked the conditions when it made the loads).
pub fn combination_hint(model: &Model) -> Option<(f64, f64, f64)> {
    match &model.seismic.as_ref()?.code {
        SeismicCode::Asce7_22(p) => Some((vertical_sds(p), p.rho, p.omega0)),
        _ => None,
    }
}

/// SDS for Ev = 0.2·SDS·D (12.4.2.2): capped by 12.8.1.3 when the
/// definition uses the capped SDS.
pub fn vertical_sds(p: &Asce7Elf) -> f64 {
    if p.sds_cap { asce7::elf::capped_sds(p.sds) } else { p.sds }
}

/// A note on the SDS of Ev for the combination wizard, when it is capped.
pub fn vertical_sds_note(model: &Model) -> Option<String> {
    match &model.seismic.as_ref()?.code {
        SeismicCode::Asce7_22(p) if p.sds_cap && vertical_sds(p) < p.sds => Some(format!(
            "Ev = 0.2·SDS·D with SDS = {:.3} g capped by ASCE 7-22 12.8.1.3 (SDS = {:.3} g; 1.0 but not less than 70 %), as the seismic loads use.",
            vertical_sds(p),
            p.sds
        )),
        _ => None,
    }
}
