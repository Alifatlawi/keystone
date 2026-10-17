//! What every seismic code shares: storeys and masses, periods from modal
//! results, the distribution of the base shear, accidental torsion, traces
//! and the irregularity indicators.

pub mod distribution;
pub mod irregularity;
pub mod period;
pub mod storeys;
pub use crate::trace;

pub use distribution::StoreyForce;
pub use storeys::{Direction, Storey, StoreyJoint, Storeys};
pub use trace::{TraceSection, TraceStep, TraceUnit, TraceValue};

use serde::Serialize;

/// The equivalent lateral forces of one direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DirectionResult {
    pub direction: Direction,
    /// Period used for the base shear (s).
    pub period: f64,
    /// Base shear over seismic weight, V/W (Cs for ASCE 7, Sd(T1)·λ for EN 1998).
    pub coefficient: f64,
    /// Seismic weight W (N).
    pub weight: f64,
    /// Base shear V (N).
    pub base_shear: f64,
    /// Distribution exponent k (ASCE 7) where it applies.
    pub exponent: Option<f64>,
    /// Storey forces bottom-up.
    pub forces: Vec<StoreyForce>,
    /// Overturning moment at the base Σ Fx·hx (N·m).
    pub overturning: f64,
    pub trace: TraceSection,
    /// Equation setting the coefficient (ASCE 7-22), "" where none applies.
    pub governing: &'static str,
    /// The coefficient is the code's minimum, so ASCE 7-22 12.9.1.4.2
    /// scales the drifts of a response spectrum analysis.
    pub minimum: bool,
}

/// Storey forces of a direction from the distribution shape `shape`
/// (bottom-up), with the accidental eccentricity `ratio`·L, recorded in
/// `trace` (one line per storey with the clause references given). `ax`
/// amplifies each storey's accidental torsional moment (ASCE 7-22 Ax of
/// 12.8.4.3; `None` for 1).
#[allow(clippy::too_many_arguments)]
pub fn storey_forces(
    storeys: &Storeys,
    d: Direction,
    shape: &[f64],
    base_shear: f64,
    ratio: f64,
    ax: Option<&[f64]>,
    clauses: (&str, &str),
    trace: &mut TraceSection,
) -> (Vec<StoreyForce>, f64) {
    let w: Vec<f64> = storeys.storeys.iter().map(|s| s.weight(d)).collect();
    let h: Vec<f64> = storeys.storeys.iter().map(|s| s.height).collect();
    let split = distribution::distribute(&w, shape, base_shear);
    let forces: Vec<f64> = split.iter().map(|x| x.1).collect();
    let (shear, otm) = distribution::shears_and_moments(&forces, &h);
    let total: f64 = w.iter().zip(shape).map(|(w, s)| w * s).sum();
    let mut out = Vec::new();
    for (i, st) in storeys.storeys.iter().enumerate() {
        let dimension = st.extent[d.perpendicular()];
        let e = ratio * dimension;
        let f = forces[i];
        trace.value(
            clauses.0,
            &format!("Storey {} force", st.name),
            &format!("F{}", st.name),
            "{V}·{w}·{s}/{Σws}",
            &[
                ("V", base_shear, TraceUnit::Force),
                ("w", w[i], TraceUnit::Force),
                ("s", shape[i], TraceUnit::Dimensionless),
                ("Σws", total, TraceUnit::Dimensionless),
            ],
            f,
            TraceUnit::Force,
        );
        let a = ax.and_then(|a| a.get(i).copied()).unwrap_or(1.0);
        if ratio > 0.0 && a != 1.0 {
            trace.value(
                "12.8.4.3",
                &format!("Storey {} accidental torsion, amplified", st.name),
                &format!("Mt{}", st.name),
                "{Ax}·{F}·{r}·{L}",
                &[("Ax", a, TraceUnit::Dimensionless), ("F", f, TraceUnit::Force), ("r", ratio, TraceUnit::Dimensionless), ("L", dimension, TraceUnit::Length)],
                a * f * e,
                TraceUnit::Moment,
            );
        } else if ratio > 0.0 {
            trace.value(
                clauses.1,
                &format!("Storey {} accidental torsion", st.name),
                &format!("Mt{}", st.name),
                "{F}·{r}·{L}",
                &[("F", f, TraceUnit::Force), ("r", ratio, TraceUnit::Dimensionless), ("L", dimension, TraceUnit::Length)],
                f * e,
                TraceUnit::Moment,
            );
        }
        out.push(StoreyForce {
            storey: i,
            name: st.name.clone(),
            weight: w[i],
            height: h[i],
            product: w[i] * shape[i],
            factor: split[i].0,
            force: f,
            shear: shear[i],
            overturning: otm[i],
            dimension,
            eccentricity: e,
            torsion: a * f * e,
            amplification: a,
            moment: 0.0,
        });
    }
    (out, distribution::base_overturning(&forces, &h))
}
