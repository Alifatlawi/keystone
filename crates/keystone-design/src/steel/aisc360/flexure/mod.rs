//! Flexure (AISC 360 chapter F): the bending axis and moment sense, the
//! limit-state bookkeeping shared by the shapes, and the dispatch to
//! [`i_shapes`] (F2 to F6), [`tubes`] (F7, F8) and [`bars`] (F11); angles
//! and tees are in [`crate::steel::aisc360::angles`]. AISC 360-16 and 360-22
//! share F1 to F5 and F8 to F10; F6.2(c), F7 and F11 branch on the edition
//! (see [`crate::steel::aisc360::edition`]).

use crate::steel::aisc360::edition::Spec;
use crate::steel::aisc360::params::DesignMethod;
use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::classify::{Classification, ElementSlenderness};
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;
use super::*;

mod bars;
mod i_shapes;
mod tubes;

use bars::*;
use i_shapes::*;
use tubes::*;

use TraceUnit as U;

/// Local axis about which a member bends. For single angles the flexural
/// checks use the principal axes: `Axis33` stands for the major principal
/// axis w and `Axis22` for the minor principal axis z (see [`crate::steel::aisc360::angles`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BendingAxis {
    /// Bending about local 3 (moment M3).
    Axis33,
    /// Bending about local 2 (moment M2).
    Axis22,
}

/// Sign information of the moment for shapes whose flexural strength depends
/// on which side is in compression (tees, double angles, single angles).
/// Positive moments follow the analysis convention (positive M3 compresses
/// the +2 face); for single angles they are the principal moments Mw, Mz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MomentSense {
    /// Sign of the moment at the point: `Some(true)` positive, `Some(false)`
    /// negative, `None` unknown or zero (the weaker sense governs).
    pub at_point: Option<bool>,
    /// The unbraced segment has positive / negative moment somewhere.
    pub segment_positive: bool,
    pub segment_negative: bool,
}

impl MomentSense {
    /// Nothing known: both senses are checked and the weaker governs.
    pub const UNKNOWN: MomentSense = MomentSense { at_point: None, segment_positive: true, segment_negative: true };

    /// Sense of a moment diagram on the segment `[a, b]` (`stations`,
    /// `moments`) at the moment `at` of the point. Values within a small
    /// fraction of the largest moment of the diagram count as zero.
    pub fn of_segment(stations: &[f64], moments: &[f64], a: f64, b: f64, at: f64) -> Self {
        let scale = moments.iter().fold(at.abs(), |m, v| m.max(v.abs()));
        let tol = 1e-9 * scale.max(1e-300);
        let ends = [
            crate::steel::aisc360::interaction::interpolate(stations, moments, a),
            crate::steel::aisc360::interaction::interpolate(stations, moments, b),
        ];
        let inside = stations.iter().zip(moments).filter(|(x, _)| **x > a && **x < b).map(|(_, m)| *m);
        let (mut pos, mut neg) = (false, false);
        for m in ends.into_iter().chain(inside) {
            pos |= m > tol;
            neg |= m < -tol;
        }
        let at_point = if at > tol {
            Some(true)
        } else if at < -tol {
            Some(false)
        } else {
            None
        };
        Self { at_point, segment_positive: pos || at_point == Some(true), segment_negative: neg || at_point == Some(false) }
    }

    /// The same segment information with the point taken as `positive`.
    pub(crate) fn with_point(self, positive: bool) -> Self {
        Self {
            at_point: Some(positive),
            segment_positive: self.segment_positive || positive,
            segment_negative: self.segment_negative || !positive,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlexureStrength {
    pub axis: BendingAxis,
    /// Plastic moment Fy·Z (before any 1.6·My cap).
    pub mp: f64,
    /// Unbraced length and Cb used for lateral-torsional buckling.
    pub lb: f64,
    pub cb: f64,
    /// Limiting unbraced lengths (None where LTB does not apply).
    pub lp: Option<f64>,
    pub lr: Option<f64>,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    /// Governing limit state and equation.
    pub equation: &'static str,
}

/// Candidate limit-state values; the smallest governs. Each carries the
/// trace symbol under which it was recorded.
pub(crate) struct Limits(Vec<(f64, &'static str, &'static str)>);

impl Limits {
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }
    pub(crate) fn add(&mut self, value: f64, eq: &'static str, symbol: &'static str) {
        self.0.push((value, eq, symbol));
    }
    fn governing(&self) -> (f64, &'static str) {
        self.0
            .iter()
            .map(|&(v, eq, _)| (v, eq))
            .fold((f64::INFINITY, ""), |a, b| if b.0 < a.0 { b } else { a })
    }
}

/// Coefficient k of Eq. F6-4, Fcr = k·E/(b/tf)², for slender flanges in
/// minor-axis bending: 0.69 in AISC 360-16, 0.70 in AISC 360-22 (F6.2(c)).
pub(crate) fn f6_4_coefficient(spec: Spec) -> f64 {
    match spec {
        Spec::V16 => 0.69,
        Spec::V22 => 0.70,
    }
}

/// Linear transition used by the inelastic LTB branches:
/// Cb·[Mmax − (Mmax − Mlow)·(Lb − Lp)/(Lr − Lp)].
fn ltb_linear(cb: f64, m_max: f64, m_low: f64, lb: f64, lp: f64, lr: f64) -> f64 {
    cb * (m_max - (m_max - m_low) * (lb - lp) / (lr - lp))
}

/// Linear interpolation between λp and λr used by the local-buckling branches.
fn lb_linear(m_max: f64, m_low: f64, lambda: f64, lp: f64, lr: f64) -> f64 {
    m_max - (m_max - m_low) * (lambda - lp) / (lr - lp)
}

/// Nominal flexural strength about `axis` for unbraced length `lb` and
/// moment-gradient factor `cb`.
pub fn flexure(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
) -> Result<FlexureStrength, String> {
    flexure_with(sec, class, axis, lb, cb, method, MomentSense::UNKNOWN, &mut Tr::off())
}

/// [`flexure`] for a known sense of the moment (tees, double angles and
/// single angles depend on which side is in compression; other shapes
/// ignore `sense`).
#[allow(clippy::too_many_arguments)]
pub fn flexure_for(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    sense: MomentSense,
) -> Result<FlexureStrength, String> {
    flexure_with(sec, class, axis, lb, cb, method, sense, &mut Tr::off())
}

/// [`flexure`] that also records the calculation in `trace`.
#[allow(clippy::too_many_arguments)]
pub fn flexure_traced(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    trace: &mut TraceSection,
) -> Result<FlexureStrength, String> {
    flexure_with(sec, class, axis, lb, cb, method, MomentSense::UNKNOWN, &mut Tr::on(trace))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn flexure_with(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    sense: MomentSense,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let mut out = match (sec.shape, axis) {
        (SteelShape::I { .. } | SteelShape::Channel { .. }, BendingAxis::Axis33) => {
            major_i(sec, class, lb, cb, tr)?
        }
        (SteelShape::I { .. } | SteelShape::Channel { .. }, BendingAxis::Axis22) => {
            minor_i(sec, class, tr)
        }
        (SteelShape::Tube { .. }, _) => tube(sec, class, axis, lb, cb, tr)?,
        (SteelShape::Pipe { .. }, _) => pipe(sec, class, tr)?,
        (SteelShape::Bar { .. } | SteelShape::Rod { .. }, _) => solid(sec, axis, lb, cb, tr),
        (SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. }, _) => {
            crate::steel::aisc360::angles::flexure(sec, class, axis, lb, cb, sense, tr)?
        }
    };
    out.axis = axis;
    out.lb = lb;
    out.cb = cb;
    out.phi = 0.90;
    out.omega = 1.67;
    out.available = available_traced(
        tr,
        method,
        "F1",
        "Available flexural strength",
        "Mc",
        "Mn",
        out.nominal,
        ("φb", 0.90),
        ("Ωb", 1.67),
        U::Moment,
    );
    Ok(out)
}

pub(crate) fn result(
    mp: f64,
    lp: Option<f64>,
    lr: Option<f64>,
    limits: &Limits,
    tr: &mut Tr,
) -> FlexureStrength {
    let (nominal, equation) = limits.governing();
    if tr.is_on() {
        let candidates: Vec<(&str, f64)> = limits.0.iter().map(|&(v, _, s)| (s, v)).collect();
        min_traced(
            tr,
            "F1",
            "Nominal flexural strength",
            "Mn",
            &candidates,
            nominal,
            U::Moment,
        );
        tr.note(|| format!("The smallest limit state governs: {equation}."));
    }
    FlexureStrength {
        axis: BendingAxis::Axis33,
        mp,
        lb: 0.0,
        cb: 1.0,
        lp,
        lr,
        nominal,
        phi: 0.90,
        omega: 1.67,
        available: 0.0,
        equation,
    }
}

const E_FY: [(&str, TraceUnit); 2] = [("E", U::Stress), ("Fy", U::Stress)];

/// Records the yielding limit state `Mn,Y = {Mp}` (or a capped plastic moment).
pub(crate) fn yielding(tr: &mut Tr, clause: &str, mp_symbol: &str, value: f64) -> f64 {
    if !tr.is_on() {
        return value;
    }
    tr.value(
        clause,
        "Nominal strength for yielding",
        "Mn,Y",
        &format!("{{{mp_symbol}}}"),
        &[(mp_symbol, value, U::Moment)],
        value,
        U::Moment,
    )
}

fn flange_inputs(flange: &ElementSlenderness) -> [(&'static str, f64, TraceUnit); 3] {
    [
        ("λf", flange.ratio, U::Dimensionless),
        ("λp,f", flange.lambda_p.unwrap_or(0.0), U::Dimensionless),
        ("λr,f", flange.lambda_r, U::Dimensionless),
    ]
}

/// Notes which lateral-torsional buckling range `lb` falls into.
pub(crate) fn ltb_range_note(tr: &mut Tr, lb: f64, lp: f64, lr: f64, inelastic: &str, elastic: &str) {
    tr.note(|| {
        if lb <= lp {
            "Lb does not exceed Lp: lateral-torsional buckling does not reduce the strength."
                .to_string()
        } else if lb <= lr {
            format!("Lp < Lb ≤ Lr: lateral-torsional buckling is inelastic ({inelastic}).")
        } else {
            format!("Lb exceeds Lr: lateral-torsional buckling is elastic ({elastic}).")
        }
    });
}
