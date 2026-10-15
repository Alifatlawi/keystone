//! Column slenderness (ACI 318-19 6.2.5) and moment magnification for
//! non-sway frames (6.6.4.4, 6.6.4.5).
//!
//! Sign convention for the end-moment ratio: ACI 318-19 writes the limit as
//! 34 + 12·(M1/M2) with M1/M2 *negative* for single curvature and positive
//! for double curvature (the same physical limit as the older form
//! 34 − 12·(M1/M2) with the opposite sign convention). `m1_m2` below always
//! uses the ACI 318-19 convention.
//!
//! With the analysis sign convention (internal moment diagram), single
//! curvature means the moments at the two ends have the same sign.

use serde::Serialize;
use std::f64::consts::PI;

/// Signed end-moment ratio M1/M2 (ACI 318-19 convention) and the end
/// moments |M1| ≤ |M2| from the internal moments at ends i and j.
/// Without end moments the column is treated as in single curvature
/// (M1/M2 = −1, the conservative case).
pub fn end_moment_ratio(m_i: f64, m_j: f64) -> (f64, f64, f64) {
    let (a, b) = (m_i.abs(), m_j.abs());
    let (m1, m2) = if a <= b { (a, b) } else { (b, a) };
    if m2 <= 0.0 {
        return (0.0, 0.0, -1.0);
    }
    let single = m_i * m_j > 0.0;
    let ratio = if single { -m1 / m2 } else { m1 / m2 };
    (m1, m2, ratio)
}

/// Non-sway slenderness limit min(34 + 12·M1/M2, 40) (6.2.5.1 (b), (c)).
pub fn nonsway_limit(m1_m2: f64) -> f64 {
    (34.0 + 12.0 * m1_m2).min(40.0)
}

/// Cm = 0.6 − 0.4·M1/M2 (6.6.4.5.3 (a), ACI 318-19 sign convention) for
/// columns without transverse load between the supports; 1.0 otherwise (b).
pub fn cm_factor(m1_m2: f64, transverse_load: bool) -> f64 {
    if transverse_load {
        1.0
    } else {
        0.6 - 0.4 * m1_m2
    }
}

/// Critical buckling load Pc = π²·EI/(k·ℓu)² (6.6.4.4.2) with
/// EI = 0.4·Ec·Ig/(1 + βdns) (6.6.4.4.4 (a)). Returns (EI, Pc).
pub fn critical_load(ec: f64, ig: f64, beta_dns: f64, klu: f64) -> (f64, f64) {
    let ei = 0.4 * ec * ig / (1.0 + beta_dns);
    (ei, PI * PI * ei / (klu * klu))
}

/// δ = Cm/(1 − Pu/(0.75·Pc)) ≥ 1 (6.6.4.5.2). `None` when Pu ≥ 0.75·Pc
/// (the column is unstable under the factored load).
pub fn magnifier(pu: f64, pc: f64, cm: f64) -> Option<f64> {
    if pu <= 0.0 {
        return Some(1.0);
    }
    let denom = 1.0 - pu / (0.75 * pc);
    (denom > 0.0).then(|| (cm / denom).max(1.0))
}

/// Slenderness evaluation and moment magnification about one bending axis.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Magnification {
    /// "M3" (bending about local 3) or "M2".
    pub axis: &'static str,
    /// k·ℓu, radius of gyration r and k·ℓu/r.
    pub klu: f64,
    pub r: f64,
    pub klu_r: f64,
    /// Slenderness limit used (non-sway: 34 + 12·M1/M2 ≤ 40; sway: 22).
    pub limit: f64,
    /// Slenderness effects must be considered (k·ℓu/r above the limit).
    pub slender: bool,
    /// End moments |M1| ≤ |M2| and the signed ratio M1/M2.
    pub m1: f64,
    pub m2: f64,
    pub m1_m2: f64,
    pub cm: f64,
    pub ei: f64,
    pub pc: f64,
    /// Factored compression Pu, N.
    pub pu: f64,
    /// Minimum moment Pu·(15 mm + 0.03h) (6.6.4.5.4), N·m.
    pub m2_min: f64,
    /// Magnifier δ (1 when not slender), `None` if Pu ≥ 0.75·Pc.
    pub delta: Option<f64>,
    /// Magnified design moment Mc = δ·max(M2, M2,min) (0 when not slender), N·m.
    pub mc: f64,
}

/// Inputs describing one axis of a column for [`magnify_nonsway`].
#[derive(Debug, Clone, Copy)]
pub struct AxisInput {
    pub axis: &'static str,
    /// Effective length k·ℓu, m.
    pub klu: f64,
    /// Gross moment of inertia about the axis, m⁴.
    pub ig: f64,
    pub ag: f64,
    /// Section dimension in the direction of bending (h of 6.6.4.5.4), m.
    pub h: f64,
    pub ec: f64,
    pub beta_dns: f64,
}

/// Non-sway moment magnification for one axis given the factored axial
/// compression `pu`, the internal end moments and whether transverse load
/// acts between the supports.
pub fn magnify_nonsway(
    input: &AxisInput,
    pu: f64,
    m_i: f64,
    m_j: f64,
    transverse_load: bool,
) -> Magnification {
    let r = (input.ig / input.ag).sqrt();
    let klu_r = input.klu / r;
    let (m1, m2, m1_m2) = end_moment_ratio(m_i, m_j);
    let limit = nonsway_limit(m1_m2);
    let slender = klu_r > limit && pu > 0.0;
    let (ei, pc) = critical_load(input.ec, input.ig, input.beta_dns, input.klu);
    let m2_min = pu.max(0.0) * (0.015 + 0.03 * input.h);
    let mut cm = cm_factor(m1_m2, transverse_load);
    let (delta, mc) = if slender {
        if m2 < m2_min {
            // 6.6.4.5.4: design for M2,min; Cm taken as 1.0.
            cm = 1.0;
        }
        let delta = magnifier(pu, pc, cm);
        (delta, delta.map_or(f64::INFINITY, |d| d * m2.max(m2_min)))
    } else {
        (Some(1.0), 0.0)
    };
    Magnification {
        axis: input.axis,
        klu: input.klu,
        r,
        klu_r,
        limit,
        slender,
        m1,
        m2,
        m1_m2,
        cm,
        ei,
        pc,
        pu,
        m2_min,
        delta,
        mc,
    }
}
