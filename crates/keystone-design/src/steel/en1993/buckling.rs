//! Buckling resistance of members, EN 1993-1-1 6.3: flexural, torsional and
//! torsional-flexural buckling (6.3.1), lateral-torsional buckling (6.3.2)
//! and bending with axial compression by the Annex B (Method 2) interaction
//! factors (6.3.3).
//!
//! Moment-diagram factors chosen here:
//!
//! * C1 for Mcr (ends free to warp and to rotate laterally, k = kw = 1):
//!   - linear diagrams (end moments M and ψ·M, no load in the span) take the
//!     published values of NCCI SN003b-EN-EU, Table 3.1, interpolated linearly
//!     in ψ (1.00, 1.14, 1.31, 1.52, 1.77, 2.05, 2.33, 2.57, 2.55 for
//!     ψ = +1 … −1 in steps of 0.25;
//!     <https://www.steelconstruction.info/images/0/0f/SN003b.pdf>). SN003b
//!     computes them with the torsion parameter set to zero, which it states
//!     is conservative. Linear interpolation over the 0.25 steps reads at most
//!     about 0.005 above the smooth curve where it is convex (ψ ≥ −0.25).
//!   - other diagrams use C1 = 1/√A1, A1 = (Mmax² + 5·M¼² + 10·M½² + 5·M¾²)/(21·Mmax²),
//!     a quarter-point expression of the type proposed by López, Yong & Serna
//!     (2006). It gives 1.124 for a simply supported span under uniform load
//!     (SN003b Table 3.2: 1.127) but reads up to about 3 % above Table 3.1
//!     for linear diagrams with ψ between −0.25 and −0.75. It is therefore
//!     multiplied by min(1, C1,SN003(ψ)/C1,qp(chord)), where the chord is the
//!     linear diagram between the same end moments, so a diagram that is
//!     nearly linear never gets more than the published linear value.
//! * kc for 6.3.2.3(2) is taken from Table 6.6 for linear diagrams,
//!   kc = 1/(1.33 − 0.33ψ), and as kc = 1/√C1 otherwise.
//! * Cmy, Cmz and CmLT follow Table B.3, using the uniform-load expressions
//!   whenever the diagram is not linear; those are never smaller than the
//!   concentrated-load ones, so this is conservative.

use crate::steel::en1993::params::{Ec3Params, HollowSectionProcess, LtbMethod};
use crate::steel::aisc360::interaction::interpolate;
use crate::steel::section::{SteelSection, SteelShape};
use serde::Serialize;
use std::f64::consts::PI;

/// Buckling curves and their imperfection factors α (Tables 6.1 and 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BucklingCurve {
    A0,
    A,
    B,
    C,
    D,
}

impl BucklingCurve {
    pub fn alpha(self) -> f64 {
        match self {
            Self::A0 => 0.13,
            Self::A => 0.21,
            Self::B => 0.34,
            Self::C => 0.49,
            Self::D => 0.76,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::A0 => "a0",
            Self::A => "a",
            Self::B => "b",
            Self::C => "c",
            Self::D => "d",
        }
    }
}

/// Reduction factor for flexural buckling and for the general LTB case
/// (6.49 / 6.56): χ = 1/(Φ + √(Φ² − λ̄²)) ≤ 1 with Φ = 0.5[1 + α(λ̄ − 0.2) + λ̄²].
pub fn reduction_factor(lambda: f64, alpha: f64) -> f64 {
    if !(lambda > 0.0) {
        return 1.0;
    }
    if lambda.is_infinite() {
        return 0.0;
    }
    let phi = 0.5 * (1.0 + alpha * (lambda - 0.2) + lambda * lambda);
    (1.0 / (phi + (phi * phi - lambda * lambda).max(0.0).sqrt())).min(1.0)
}

/// Flexural buckling curves about y-y and z-z, following the selection logic
/// of Table 6.2 for the section types Keystone models (all treated as rolled
/// or hot-finished / cold-formed as given by the parameters). Grades with
/// fy ≥ 460 MPa use the S460 column.
pub fn flexural_curves(
    sec: &SteelSection,
    process: HollowSectionProcess,
) -> (BucklingCurve, BucklingCurve) {
    use BucklingCurve::*;
    let s460 = sec.fy >= 460.0e6;
    match sec.shape {
        SteelShape::I { d, bf, tf, .. } => {
            let deep = d / bf > 1.2;
            if deep && tf <= 0.040 {
                if s460 { (A0, A0) } else { (A, B) }
            } else if tf <= 0.100 {
                if s460 { (A, A) } else { (B, C) }
            } else if deep {
                // Deep rolled sections with tf > 100 mm are outside the table;
                // the most severe curve is used.
                (D, D)
            } else if s460 {
                (C, C)
            } else {
                (D, D)
            }
        }
        SteelShape::Tube { .. } | SteelShape::Pipe { .. } => match process {
            HollowSectionProcess::HotFinished => {
                if s460 {
                    (A0, A0)
                } else {
                    (A, A)
                }
            }
            HollowSectionProcess::ColdFormed => (C, C),
        },
        // Channels (U), solid sections (and the angles and tees the EN 1993
        // checks reject before they get here): curve c about both axes.
        SteelShape::Channel { .. }
        | SteelShape::Bar { .. }
        | SteelShape::Rod { .. }
        | SteelShape::Angle { .. }
        | SteelShape::Tee { .. }
        | SteelShape::DoubleAngle { .. } => (C, C),
    }
}

/// Lateral-torsional buckling curve and the method actually used: Table 6.4
/// for the general case (rolled I: a for h/b ≤ 2, b beyond; other sections d)
/// and Table 6.5 for the rolled-section method (rolled I: b for h/b ≤ 2, c
/// beyond). Sections outside 6.3.2.3 fall back to the general case.
pub fn ltb_curve(sec: &SteelSection, method: LtbMethod) -> (BucklingCurve, LtbMethod) {
    match (sec.shape, method) {
        (SteelShape::I { d, bf, .. }, LtbMethod::RolledSections) => (
            if d / bf <= 2.0 {
                BucklingCurve::B
            } else {
                BucklingCurve::C
            },
            LtbMethod::RolledSections,
        ),
        (SteelShape::I { d, bf, .. }, LtbMethod::General) => (
            if d / bf <= 2.0 {
                BucklingCurve::A
            } else {
                BucklingCurve::B
            },
            LtbMethod::General,
        ),
        _ => (BucklingCurve::D, LtbMethod::General),
    }
}

fn euler(e: f64, i: f64, l: f64) -> f64 {
    if l > 0.0 {
        PI * PI * e * i / (l * l)
    } else {
        f64::INFINITY
    }
}

/// Flexural, torsional and torsional-flexural buckling resistance (6.3.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlexuralBuckling {
    /// Buckling lengths about y-y, z-z and for torsion.
    pub lcr_y: f64,
    pub lcr_z: f64,
    pub lcr_t: f64,
    /// Elastic critical forces; `ncr_t` is the torsional (I) or
    /// torsional-flexural (channel) value, `None` for closed and solid sections.
    pub ncr_y: f64,
    pub ncr_z: f64,
    pub ncr_t: Option<f64>,
    pub curve_y: BucklingCurve,
    pub curve_z: BucklingCurve,
    /// Non-dimensional slendernesses λ̄ = √(A·fy/Ncr) (6.49), with Aeff for class 4.
    pub lambda_y: f64,
    pub lambda_z: f64,
    pub lambda_t: Option<f64>,
    pub chi_y: f64,
    pub chi_z: f64,
    /// Torsional / torsional-flexural reduction (curve of the z-z axis, 6.3.1.4(2)).
    pub chi_t: Option<f64>,
    /// Governing χ.
    pub chi: f64,
    /// A or Aeff.
    pub area: f64,
    /// Nb,Rd = χ·A·fy/γM1 (6.47).
    pub nb_rd: f64,
    pub mode: &'static str,
}

/// 6.3.1 buckling resistance for buckling lengths `lcr_y`, `lcr_z` and the
/// torsional length `lcr_t`. `area` is A (classes 1–3) or Aeff (class 4).
pub fn flexural_buckling(
    sec: &SteelSection,
    params: &Ec3Params,
    lcr_y: f64,
    lcr_z: f64,
    lcr_t: f64,
    area: f64,
) -> FlexuralBuckling {
    let p = &sec.props;
    let (e, g, fy) = (sec.e, sec.g, sec.fy);
    let (curve_y, curve_z) = flexural_curves(sec, params.hollow_process);
    let ncr_y = euler(e, p.i33, lcr_y);
    let ncr_z = euler(e, p.i22, lcr_z);
    let warping = euler(e, sec.cw, lcr_t);
    // 6.3.1.4: open sections. Doubly symmetric I: Ncr,T = (G·It + π²E·Iw/L²)/i0²
    // with i0² = iy² + iz². Channel (symmetric about y-y, shear centre offset
    // y0 = xo along the axis of symmetry): torsional-flexural interaction of
    // Ncr,y and Ncr,T with β = 1 − (y0/i0)².
    let ncr_t = match sec.shape {
        SteelShape::I { .. } => Some((g * p.torsion + warping) * p.area / (p.i33 + p.i22)),
        SteelShape::Channel { .. } => {
            let i0_sq = sec.xo * sec.xo + (p.i33 + p.i22) / p.area;
            let nt = (g * p.torsion + warping) / i0_sq;
            let beta = 1.0 - sec.xo * sec.xo / i0_sq;
            if nt.is_infinite() || ncr_y.is_infinite() {
                Some(nt.min(ncr_y))
            } else {
                let s = ncr_y + nt;
                Some(s / (2.0 * beta) * (1.0 - (1.0 - 4.0 * beta * ncr_y * nt / (s * s)).sqrt()))
            }
        }
        _ => None,
    };
    let slender = |ncr: f64| (area * fy / ncr).sqrt();
    let lambda_y = slender(ncr_y);
    let lambda_z = slender(ncr_z);
    let lambda_t = ncr_t.map(slender);
    let chi_y = reduction_factor(lambda_y, curve_y.alpha());
    let chi_z = reduction_factor(lambda_z, curve_z.alpha());
    let chi_t = lambda_t.map(|l| reduction_factor(l, curve_z.alpha()));
    let mut chi = chi_y;
    let mut mode = "6.3.1 flexural buckling y-y";
    if chi_z < chi {
        chi = chi_z;
        mode = "6.3.1 flexural buckling z-z";
    }
    if let Some(ct) = chi_t {
        if ct < chi {
            chi = ct;
            mode = match sec.shape {
                SteelShape::Channel { .. } => "6.3.1.4 torsional-flexural buckling",
                _ => "6.3.1.4 torsional buckling",
            };
        }
    }
    FlexuralBuckling {
        lcr_y,
        lcr_z,
        lcr_t,
        ncr_y,
        ncr_z,
        ncr_t,
        curve_y,
        curve_z,
        lambda_y,
        lambda_z,
        lambda_t,
        chi_y,
        chi_z,
        chi_t,
        chi,
        area,
        nb_rd: chi * area * fy / params.gamma_m1,
        mode,
    }
}

/// Moment diagram over one span [a, b] of a member, as used by C1, kc and Cm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MomentDiagram {
    /// End moments (signed).
    pub m_a: f64,
    pub m_b: f64,
    /// Moment where the diagram departs most from the straight line between
    /// the end moments; `None` when the diagram is linear (no transverse load).
    pub m_s: Option<f64>,
    /// Largest |M| in the span.
    pub m_max: f64,
    /// |M| at the quarter, mid and three-quarter points.
    pub quarter: [f64; 3],
}

impl MomentDiagram {
    /// Evaluates the diagram given at `stations` over [a, b].
    pub fn of(stations: &[f64], moments: &[f64], a: f64, b: f64) -> Self {
        let at = |x: f64| interpolate(stations, moments, x);
        let (m_a, m_b) = (at(a), at(b));
        let len = b - a;
        let mut pts: Vec<f64> = stations
            .iter()
            .copied()
            .filter(|&x| x > a && x < b)
            .collect();
        if len > 0.0 {
            pts.extend([0.25, 0.5, 0.75].map(|f| a + f * len));
        }
        let chord = |x: f64| {
            if len > 0.0 {
                m_a + (m_b - m_a) * (x - a) / len
            } else {
                m_a
            }
        };
        let mut m_max = m_a.abs().max(m_b.abs());
        let mut dev_max = 0.0;
        let mut m_s = 0.0;
        for &x in &pts {
            let m = at(x);
            m_max = m_max.max(m.abs());
            let dev = (m - chord(x)).abs();
            if dev > dev_max {
                dev_max = dev;
                m_s = m;
            }
        }
        let linear = dev_max <= 1e-6 * m_max.max(1e-6);
        let quarter = if len > 0.0 {
            [0.25, 0.5, 0.75].map(|f| at(a + f * len).abs())
        } else {
            [m_a.abs(); 3]
        };
        Self {
            m_a,
            m_b,
            m_s: if linear { None } else { Some(m_s) },
            m_max,
            quarter,
        }
    }

    /// (Mh, ψ): the end moment of larger magnitude and the ratio of the other
    /// end moment to it (ψ = 1 when both ends are zero).
    pub fn end_ratio(&self) -> (f64, f64) {
        let (mh, other) = if self.m_a.abs() >= self.m_b.abs() {
            (self.m_a, self.m_b)
        } else {
            (self.m_b, self.m_a)
        };
        if mh == 0.0 {
            (0.0, 1.0)
        } else {
            (mh, other / mh)
        }
    }

    /// C1 for Mcr (see the module notes); 1.0 for a span without moment.
    pub fn c1(&self) -> f64 {
        self.c1_factor().value
    }

    /// C1 with the method used and the intermediate values, for traces.
    pub fn c1_factor(&self) -> C1Factor {
        let (_, psi) = self.end_ratio();
        let m = self.m_max;
        if !(m > 0.0) {
            return C1Factor {
                value: 1.0,
                method: C1Method::NoMoment,
                psi,
                quarter_point: 1.0,
                chord_quarter_point: 1.0,
                published: 1.0,
            };
        }
        let published = c1_linear_published(psi);
        let chord = [0.25, 0.5, 0.75].map(|f| (self.m_a + (self.m_b - self.m_a) * f).abs());
        let chord_max = self.m_a.abs().max(self.m_b.abs());
        let chord_qp = quarter_point_c1(chord_max, chord);
        if self.m_s.is_none() {
            return C1Factor {
                value: published,
                method: C1Method::PublishedLinear,
                psi,
                quarter_point: chord_qp,
                chord_quarter_point: chord_qp,
                published,
            };
        }
        let qp = quarter_point_c1(m, self.quarter);
        let factor = if chord_max > 0.0 {
            (published / chord_qp).min(1.0)
        } else {
            1.0
        };
        C1Factor {
            value: qp * factor,
            method: if factor < 1.0 {
                C1Method::QuarterPointCapped
            } else {
                C1Method::QuarterPoint
            },
            psi,
            quarter_point: qp,
            chord_quarter_point: chord_qp,
            published,
        }
    }

    /// Correction factor kc (6.3.2.3(2)): Table 6.6 for linear diagrams,
    /// 1/√C1 otherwise.
    pub fn kc(&self) -> f64 {
        match self.m_s {
            None => {
                let (_, psi) = self.end_ratio();
                1.0 / (1.33 - 0.33 * psi)
            }
            Some(_) => 1.0 / self.c1().sqrt(),
        }
    }

    /// Equivalent uniform moment factor Cm of Table B.3.
    pub fn cm(&self) -> f64 {
        let (mh, psi) = self.end_ratio();
        let cm = match self.m_s {
            None => 0.6 + 0.4 * psi,
            Some(ms) => {
                if mh != 0.0 && mh.abs() >= ms.abs() {
                    let a_s = ms / mh;
                    if a_s >= 0.0 {
                        0.2 + 0.8 * a_s
                    } else if psi >= 0.0 {
                        0.1 - 0.8 * a_s
                    } else {
                        0.1 * (1.0 - psi) - 0.8 * a_s
                    }
                } else {
                    let a_h = if ms != 0.0 { mh / ms } else { 0.0 };
                    if a_h >= 0.0 || psi >= 0.0 {
                        0.95 + 0.05 * a_h
                    } else {
                        0.95 + 0.05 * a_h * (1.0 + 2.0 * psi)
                    }
                }
            }
        };
        cm.clamp(0.4, 1.0)
    }
}

/// How C1 was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum C1Method {
    /// No moment in the segment: C1 = 1.
    NoMoment,
    /// Linear diagram: NCCI SN003b Table 3.1, interpolated in ψ.
    PublishedLinear,
    /// Quarter-point expression (not reduced: at or below the linear value).
    QuarterPoint,
    /// Quarter-point expression reduced by C1,SN003(ψ)/C1,qp(chord) < 1.
    QuarterPointCapped,
    /// Given in the design parameters.
    Specified,
}

/// C1 with its method and the values behind it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct C1Factor {
    pub value: f64,
    pub method: C1Method,
    /// End-moment ratio ψ of the segment.
    pub psi: f64,
    /// Quarter-point C1 of the actual diagram.
    pub quarter_point: f64,
    /// Quarter-point C1 of the linear diagram between the end moments.
    pub chord_quarter_point: f64,
    /// SN003b Table 3.1 value for ψ.
    pub published: f64,
}

/// NCCI SN003b-EN-EU "Elastic critical moment for lateral torsional
/// buckling", Table 3.1: C1 for end moments M and ψ·M, k = 1
/// (<https://www.steelconstruction.info/images/0/0f/SN003b.pdf>).
pub const SN003_C1_LINEAR: [(f64, f64); 9] = [
    (1.00, 1.00),
    (0.75, 1.14),
    (0.50, 1.31),
    (0.25, 1.52),
    (0.00, 1.77),
    (-0.25, 2.05),
    (-0.50, 2.33),
    (-0.75, 2.57),
    (-1.00, 2.55),
];

/// C1 for a linear moment diagram with end-moment ratio ψ (clamped to
/// [−1, 1]), interpolated linearly in [`SN003_C1_LINEAR`].
pub fn c1_linear_published(psi: f64) -> f64 {
    let psi = if psi.is_finite() { psi.clamp(-1.0, 1.0) } else { 1.0 };
    for w in SN003_C1_LINEAR.windows(2) {
        let ((p0, c0), (p1, c1)) = (w[0], w[1]);
        if psi <= p0 && psi >= p1 {
            return c0 + (c1 - c0) * (p0 - psi) / (p0 - p1);
        }
    }
    1.0
}

/// C1 = 1/√A1, A1 = (Mmax² + 5M¼² + 10M½² + 5M¾²)/(21Mmax²).
fn quarter_point_c1(m_max: f64, [q1, q2, q3]: [f64; 3]) -> f64 {
    if !(m_max > 0.0) {
        return 1.0;
    }
    let m = m_max;
    let a1 = (m * m + 5.0 * q1 * q1 + 10.0 * q2 * q2 + 5.0 * q3 * q3) / (21.0 * m * m);
    1.0 / a1.sqrt()
}

/// Elastic critical moment of a doubly symmetric section loaded through the
/// shear centre, with free warping and lateral rotation at the restraints:
/// Mcr = C1·(π²·E·Iz/L²)·√(Iw/Iz + L²·G·It/(π²·E·Iz)).
pub fn mcr(e: f64, g: f64, iz: f64, it: f64, iw: f64, l: f64, c1: f64) -> f64 {
    if !(l > 0.0) {
        return f64::INFINITY;
    }
    let pz = PI * PI * e * iz / (l * l);
    c1 * pz * (iw / iz + g * it / pz).sqrt()
}

/// Lateral-torsional buckling resistance of one restraint segment (6.3.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LateralTorsional {
    /// Segment length between lateral-torsional restraints and Lcr = kz·length.
    pub length: f64,
    pub lcr: f64,
    pub c1: f64,
    pub kc: f64,
    /// False for sections that cannot buckle laterally (CHS, round bars,
    /// bending about the weaker axis, Lcr = 0): χLT = 1.
    pub susceptible: bool,
    pub mcr: f64,
    /// Wy used: Wpl,y, Wel,y or Weff,y according to the class in bending.
    pub w_y: f64,
    pub lambda_lt: f64,
    pub curve: BucklingCurve,
    pub method: LtbMethod,
    pub chi_lt: f64,
    /// Modification factor f (6.58); 1 for the general case.
    pub f: f64,
    /// χLT,mod = χLT/f (≤ 1, ≤ 1/λ̄²LT); equals χLT for the general case.
    pub chi_lt_mod: f64,
    /// Mb,Rd = χLT,mod·Wy·fy/γM1 (6.55).
    pub mb_rd: f64,
}

/// 6.3.2 for a segment of length `length` with moment factors `c1` and `kc`.
pub fn lateral_torsional(
    sec: &SteelSection,
    params: &Ec3Params,
    w_y: f64,
    length: f64,
    c1: f64,
    kc: f64,
) -> LateralTorsional {
    let p = &sec.props;
    let fy = sec.fy;
    let lcr = params.kz * length;
    let (curve, method) = ltb_curve(sec, params.ltb_method);
    let can_twist = matches!(
        sec.shape,
        SteelShape::I { .. }
            | SteelShape::Channel { .. }
            | SteelShape::Tube { .. }
            | SteelShape::Bar { .. }
    );
    let susceptible = can_twist && p.i33 > p.i22 && lcr > 0.0;
    let mcr = if susceptible {
        mcr(sec.e, sec.g, p.i22, p.torsion, sec.cw, lcr, c1)
    } else {
        f64::INFINITY
    };
    let lambda_lt = (w_y * fy / mcr).sqrt();
    let alpha = curve.alpha();
    let (chi_lt, f, chi_lt_mod) = match method {
        LtbMethod::General => {
            // 6.3.2.2(4): below λ̄LT,0 (the 6.3.2.3 NDP) LTB may be ignored.
            let chi = if lambda_lt <= params.lambda_lt_0 {
                1.0
            } else {
                reduction_factor(lambda_lt, alpha)
            };
            (chi, 1.0, chi)
        }
        LtbMethod::RolledSections => {
            // (6.57): Φ = 0.5[1 + αLT(λ̄ − λ̄0) + βλ̄²], χ = 1/(Φ + √(Φ² − βλ̄²)),
            // χ ≤ 1 and ≤ 1/λ̄².
            let (l0, beta) = (params.lambda_lt_0, params.beta_lt);
            let l = lambda_lt;
            let cap = if l > 0.0 {
                1.0 / (l * l)
            } else {
                f64::INFINITY
            };
            let chi = if l <= l0 {
                1.0
            } else {
                let phi = 0.5 * (1.0 + alpha * (l - l0) + beta * l * l);
                (1.0 / (phi + (phi * phi - beta * l * l).max(0.0).sqrt()))
                    .min(1.0)
                    .min(cap)
            };
            // (6.58): f = 1 − 0.5(1 − kc)[1 − 2(λ̄ − 0.8)²] ≤ 1.
            let f = if params.ltb_f_modification {
                (1.0 - 0.5 * (1.0 - kc) * (1.0 - 2.0 * (l - 0.8).powi(2))).min(1.0)
            } else {
                1.0
            };
            (chi, f, (chi / f).min(1.0).min(cap))
        }
    };
    LateralTorsional {
        length,
        lcr,
        c1,
        kc,
        susceptible,
        mcr,
        w_y,
        lambda_lt,
        curve,
        method,
        chi_lt,
        f,
        chi_lt_mod,
        mb_rd: chi_lt_mod * w_y * fy / params.gamma_m1,
    }
}

/// Input of the Annex B interaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnnexBInput {
    /// Class 1 or 2 (plastic) properties.
    pub plastic: bool,
    /// Member susceptible to torsional deformations (open section free to
    /// twist): Table B.2; otherwise Table B.1.
    pub susceptible: bool,
    /// Hollow section: the RHS form of kzz (class 1–2).
    pub hollow: bool,
    pub lambda_y: f64,
    pub lambda_z: f64,
    pub chi_y: f64,
    pub chi_z: f64,
    pub chi_lt: f64,
    pub n_ed: f64,
    pub my_ed: f64,
    pub mz_ed: f64,
    pub n_rk: f64,
    pub my_rk: f64,
    pub mz_rk: f64,
    pub gamma_m1: f64,
    pub cmy: f64,
    pub cmz: f64,
    pub cmlt: f64,
}

/// 6.3.3 member interaction with the Annex B factors.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BeamColumnInteraction {
    /// "B.1" (not susceptible to torsional deformations) or "B.2".
    pub table: &'static str,
    pub n_ed: f64,
    pub my_ed: f64,
    pub mz_ed: f64,
    pub n_rk: f64,
    pub my_rk: f64,
    pub mz_rk: f64,
    pub chi_y: f64,
    pub chi_z: f64,
    pub chi_lt: f64,
    pub cmy: f64,
    pub cmz: f64,
    pub cmlt: f64,
    pub kyy: f64,
    pub kyz: f64,
    pub kzy: f64,
    pub kzz: f64,
    /// Left-hand sides of (6.61) and (6.62).
    pub eq_6_61: f64,
    pub eq_6_62: f64,
}

/// Annex B (Method 2) interaction factors and the two checks (6.61), (6.62).
/// ΔMy = ΔMz = 0: the class 4 shapes supported are doubly symmetric.
pub fn annex_b(i: &AnnexBInput) -> BeamColumnInteraction {
    let ny = i.n_ed / (i.chi_y * i.n_rk / i.gamma_m1);
    let nz = i.n_ed / (i.chi_z * i.n_rk / i.gamma_m1);
    let (ly, lz) = (i.lambda_y, i.lambda_z);
    let (kyy, kzz, kyz, kzy_b1) = if i.plastic {
        // Table B.1, classes 1 and 2.
        let kyy = i.cmy * (1.0 + (ly - 0.2) * ny).min(1.0 + 0.8 * ny);
        let kzz = if i.hollow {
            i.cmz * (1.0 + (lz - 0.2) * nz).min(1.0 + 0.8 * nz)
        } else {
            i.cmz * (1.0 + (2.0 * lz - 0.6) * nz).min(1.0 + 1.4 * nz)
        };
        (kyy, kzz, 0.6 * kzz, 0.6 * kyy)
    } else {
        // Table B.1, classes 3 and 4.
        let kyy = i.cmy * (1.0 + 0.6 * ly * ny).min(1.0 + 0.6 * ny);
        let kzz = i.cmz * (1.0 + 0.6 * lz * nz).min(1.0 + 0.6 * nz);
        (kyy, kzz, kzz, 0.8 * kyy)
    };
    let (table, kzy, chi_lt) = if i.susceptible {
        // Table B.2: kzy for members susceptible to torsional deformations.
        let d = i.cmlt - 0.25;
        let kzy = if i.plastic {
            if lz < 0.4 {
                (0.6 + lz).min(1.0 - 0.1 * lz * nz / d)
            } else {
                (1.0 - 0.1 * lz * nz / d).max(1.0 - 0.1 * nz / d)
            }
        } else {
            (1.0 - 0.05 * lz * nz / d).max(1.0 - 0.05 * nz / d)
        };
        ("B.2", kzy, i.chi_lt)
    } else {
        ("B.1", kzy_b1, 1.0)
    };
    let my_term = i.my_ed / (chi_lt * i.my_rk / i.gamma_m1);
    let mz_term = i.mz_ed / (i.mz_rk / i.gamma_m1);
    BeamColumnInteraction {
        table,
        n_ed: i.n_ed,
        my_ed: i.my_ed,
        mz_ed: i.mz_ed,
        n_rk: i.n_rk,
        my_rk: i.my_rk,
        mz_rk: i.mz_rk,
        chi_y: i.chi_y,
        chi_z: i.chi_z,
        chi_lt,
        cmy: i.cmy,
        cmz: i.cmz,
        cmlt: i.cmlt,
        kyy,
        kyz,
        kzy,
        kzz,
        eq_6_61: ny + kyy * my_term + kyz * mz_term,
        eq_6_62: nz + kzy * my_term + kzz * mz_term,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(m_a: f64, m_b: f64) -> MomentDiagram {
        let xs: Vec<f64> = (0..=8).map(|k| k as f64).collect();
        let ms: Vec<f64> = xs.iter().map(|x| m_a + (m_b - m_a) * x / 8.0).collect();
        MomentDiagram::of(&xs, &ms, 0.0, 8.0)
    }

    /// C1 against NCCI SN003b-EN-EU (k = 1): Table 3.1 for end moments
    /// (ψ = 1 → 1.00, 0 → 1.77, −0.5 → 2.33, −1 → 2.55) and Table 3.2 for a
    /// simply supported span under uniform load (1.127).
    /// <https://www.steelconstruction.info/images/0/0f/SN003b.pdf>
    #[test]
    fn c1_matches_sn003_published_values() {
        for (psi, reference) in [(1.0, 1.00), (0.0, 1.77), (-0.5, 2.33), (-1.0, 2.55)] {
            let d = linear(10.0, 10.0 * psi);
            let f = d.c1_factor();
            assert_eq!(f.method, C1Method::PublishedLinear, "psi {psi}");
            assert!((f.value - reference).abs() < 1e-9, "psi {psi}: C1 {}", f.value);
        }
        // Mirrored and scaled diagrams give the same C1.
        assert!((linear(-4.0, 8.0).c1() - 2.33).abs() < 1e-9);
        // Interpolation between table rows.
        assert!((c1_linear_published(-0.125) - 1.91).abs() < 1e-12);
        let xs: Vec<f64> = (0..=16).map(|k| 0.5 * k as f64).collect();
        let ms: Vec<f64> = xs.iter().map(|x| x * (8.0 - x)).collect();
        let f = MomentDiagram::of(&xs, &ms, 0.0, 8.0).c1_factor();
        assert_eq!(f.method, C1Method::QuarterPoint);
        assert!(f.value <= 1.127 * 1.005, "uniform load C1 {}", f.value);
        assert!((f.value - 1.127).abs() < 0.005, "uniform load C1 {}", f.value);
    }

    /// Linear diagrams never exceed SN003b Table 3.1 (+0.5 %) anywhere in
    /// ψ ∈ [−1, 1], and a slightly curved diagram with the same end moments
    /// (quarter-point expression, capped) stays at or below the linear value.
    #[test]
    fn c1_stays_close_to_published_values() {
        for (psi, reference) in SN003_C1_LINEAR {
            let c1 = linear(10.0, 10.0 * psi).c1();
            assert!(
                c1 <= reference * 1.005,
                "psi {psi}: C1 {c1} exceeds the published value {reference}"
            );
            assert!((c1 - reference).abs() / reference < 0.005);
        }
        let xs: Vec<f64> = (0..=16).map(|i| 0.5 * i as f64).collect();
        let curved = |psi: f64, w: f64| {
            let ms: Vec<f64> = xs
                .iter()
                .map(|x| 10.0 + (10.0 * psi - 10.0) * x / 8.0 + w * x * (8.0 - x))
                .collect();
            MomentDiagram::of(&xs, &ms, 0.0, 8.0)
        };
        for k in 0..=40 {
            let psi = 1.0 - 0.05 * k as f64;
            let lin = linear(10.0, 10.0 * psi).c1();
            assert!(lin <= c1_linear_published(psi) + 1e-12);
            // A tiny span load must not jump above the linear value.
            let d = curved(psi, 1e-4);
            assert!(d.m_s.is_some());
            let c = d.c1();
            assert!(c <= lin * 1.001, "psi {psi}: nearly linear {c} vs linear {lin}");
        }
    }

    #[test]
    fn c1_kc_cm_for_standard_diagrams() {
        // Uniform: C1 = 1, kc = 1, Cm = 1.
        let u = linear(10.0, 10.0);
        assert!(u.m_s.is_none());
        assert!((u.c1() - 1.0).abs() < 1e-12);
        assert!((u.kc() - 1.0).abs() < 1e-12);
        assert!((u.cm() - 1.0).abs() < 1e-12);
        // ψ = 0: C1 = 1.77 (SN003b); the quarter-point value of the chord is
        // A1 = (1 + 5/16 + 10/4 + 5·9/16)/21 = 6.625/21 → 1.78040;
        // kc = 1/1.33 = 0.75188; Cm = 0.6.
        let t = linear(10.0, 0.0);
        assert!((t.c1() - 1.77).abs() < 1e-12);
        assert!((t.c1_factor().chord_quarter_point - (21.0f64 / 6.625).sqrt()).abs() < 1e-12);
        assert!((t.kc() - 1.0 / 1.33).abs() < 1e-12);
        assert!((t.cm() - 0.6).abs() < 1e-12);
        // ψ = −1: Cm = 0.6 − 0.4 = 0.2 → 0.4 floor; C1 = 2.55 (SN003b).
        let r = linear(10.0, -10.0);
        assert!((r.cm() - 0.4).abs() < 1e-12);
        assert!((r.c1() - 2.55).abs() < 1e-12);
        // Simply supported span under uniform load: Cm = 0.95, C1 = √(21/16.625) = 1.12390
        // (zero end moments: nothing to cap).
        let xs: Vec<f64> = (0..=16).map(|k| 0.5 * k as f64).collect();
        let ms: Vec<f64> = xs.iter().map(|x| x * (8.0 - x)).collect();
        let p = MomentDiagram::of(&xs, &ms, 0.0, 8.0);
        assert!((p.cm() - 0.95).abs() < 1e-12);
        assert!((p.c1() - (21.0f64 / 16.625).sqrt()).abs() < 1e-12);
        assert!((p.kc() - 1.0 / p.c1().sqrt()).abs() < 1e-12);
        // Propped-cantilever shape (−M at one end, uniform load): the chord's
        // quarter-point value (1.78040) is above 1.77, so the cap applies.
        let ms: Vec<f64> = xs
            .iter()
            .map(|x| -10.0 * (1.0 - x / 8.0) + 0.625 * x * (8.0 - x))
            .collect();
        let f = MomentDiagram::of(&xs, &ms, 0.0, 8.0).c1_factor();
        assert_eq!(f.method, C1Method::QuarterPointCapped);
        let cap = 1.77 / (21.0f64 / 6.625).sqrt();
        assert!((f.value - f.quarter_point * cap).abs() < 1e-12);
    }

    #[test]
    fn reduction_factor_plateau_and_limits() {
        assert_eq!(reduction_factor(0.0, 0.34), 1.0);
        assert!((reduction_factor(0.2, 0.34) - 1.0).abs() < 1e-12);
        assert_eq!(reduction_factor(f64::INFINITY, 0.34), 0.0);
        // λ̄ = 1, curve b: Φ = 0.5(1 + 0.34·0.8 + 1) = 1.136; χ = 1/(1.136 + √(1.136² − 1)) = 0.597023
        assert!((reduction_factor(1.0, 0.34) - 0.597_023).abs() < 1e-5);
    }
}
