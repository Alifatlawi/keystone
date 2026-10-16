//! Column slenderness (EN 1992-1-1 5.8.3), geometric imperfections (5.2),
//! the minimum eccentricity (6.1(4)) and second-order moments by the
//! nominal-curvature method (5.8.8).
//!
//! Sign convention of the end moments: rm = M01/M02 is positive when both
//! end moments give tension on the same side (single curvature), as in
//! 5.8.3.1(1). With the analysis sign convention (internal moment diagram),
//! single curvature means both end moments have the same sign.

use super::params::{Ec2Material, Ec2Ndp};
use crate::concrete::aci318::trace::Rec;
use crate::common::trace::{Comparison, TraceUnit as U};
use serde::Serialize;

/// Balanced relative axial force nbal of 5.8.8.3(3).
pub const N_BAL: f64 = 0.4;
/// Curvature-distribution factor c of 5.8.8.2(4) for a constant cross-section.
pub const CURVATURE_C: f64 = 10.0;

/// Geometry of one bending axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ec2AxisInput {
    /// "M3" (bending about local 3) or "M2".
    pub axis: &'static str,
    /// Effective length l0, m.
    pub l0: f64,
    /// Member length l (for αh of 5.2(5)), m.
    pub length: f64,
    /// Second moment of area of the gross section about the axis, m⁴, and the area, m².
    pub ig: f64,
    pub ac: f64,
    /// Section dimension in the bending direction (e0 = h/30), m.
    pub h: f64,
    /// Radius of gyration of the reinforcement about the axis, is (5.8.8.3(2)), m.
    pub i_s: f64,
}

/// Slenderness and second-order evaluation about one axis for one result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2Slenderness {
    pub axis: &'static str,
    pub l0: f64,
    pub i: f64,
    pub lambda: f64,
    /// Relative axial force n = NEd/(Ac·fcd) and mechanical reinforcement ratio ω.
    pub n: f64,
    pub omega: f64,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub rm: f64,
    pub lambda_lim: f64,
    /// λ > λlim under compression: second-order effects are considered.
    pub slender: bool,
    /// Imperfection eccentricity ei = θi·l0/2 (5.2(7)) and whether it acts about this axis.
    pub theta_i: f64,
    pub e_i: f64,
    pub imperfection: bool,
    /// First-order end moments including the imperfection: |M02| and M01 (signed, rm convention), N·m.
    pub m01: f64,
    pub m02: f64,
    /// Equivalent first-order moment M0e (5.8.8.2(2)), N·m.
    pub m0e: f64,
    /// Minimum eccentricity e0 (6.1(4)) and NEd·e0 (applied with the imperfection).
    pub e0: f64,
    pub m_min: f64,
    /// Nominal-curvature terms (slender columns only): Kr, Kφ, d, 1/r, e2 and M2.
    pub kr: f64,
    pub k_phi: f64,
    pub d: f64,
    pub curvature: f64,
    pub e2: f64,
    pub m2: f64,
    /// Member design moment: slender max(M02, M0e + M2, NEd·e0), otherwise NEd·e0
    /// (station moments plus the imperfection are compared with it), N·m.
    pub m_ed: f64,
    /// NEd of the result, N.
    pub n_ed: f64,
}

/// Slenderness and moments about one axis.
///
/// * λ = l0/i, λlim = 20·A·B·C/√n (5.8.3.1(1)) with A = 1/(1 + 0.2·φef),
///   B = √(1 + 2ω), C = 1.7 − rm (rm = 1 for sway members and for moments
///   mainly from transverse load or imperfections).
/// * Imperfection (5.2(5), (7)): θi = θ0·αh·αm, αh = 2/√l within [2/3, 1],
///   αm = 1 (isolated member), ei = θi·l0/2, added to both end moments in
///   the direction of the larger one when `imperfection` is set.
/// * Nominal curvature (5.8.8.3): 1/r = Kr·Kφ·εyd/(0.45·d), d = h/2 + is,
///   Kr = (nu − n)/(nu − nbal) ≤ 1 with nu = 1 + ω, nbal = 0.4,
///   Kφ = 1 + β·φef ≥ 1, β = 0.35 + fck/200 − λ/150; e2 = (1/r)·l0²/10,
///   M2 = NEd·e2, M0e = max(0.6·M02 + 0.4·M01, 0.4·M02) for braced members
///   without transverse load (M02 otherwise), MEd = max(M02, M0e + M2).
#[allow(clippy::too_many_arguments)]
pub fn nominal_curvature(
    input: &Ec2AxisInput,
    n_ed: f64,
    m_i: f64,
    m_j: f64,
    transverse: bool,
    sway: bool,
    imperfection: bool,
    as_total: f64,
    creep: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
) -> Ec2Slenderness {
    nominal_curvature_traced(input, n_ed, m_i, m_j, transverse, sway, imperfection, as_total, creep, mat, ndp, &mut Rec::off())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn nominal_curvature_traced(
    input: &Ec2AxisInput,
    n_ed: f64,
    m_i: f64,
    m_j: f64,
    transverse: bool,
    sway: bool,
    imperfection: bool,
    as_total: f64,
    creep: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2Slenderness {
    let ac = input.ac;
    let l0 = input.l0;
    let ig = tr.given(ec2!("5.8.3.2"), "Second moment of area of the gross section", "I", input.ig, U::Inertia);
    let i = tr.value(ec2!("5.8.3.2(1)"), "Radius of gyration", "i", "√({I}/{Ac})", &[("I", ig, U::Inertia), ("Ac", ac, U::Area)], (ig / ac).sqrt(), U::Length);
    let lambda = tr.value(ec2!("5.8.3.2(1)"), "Slenderness ratio", "λ", "{l0}/{i}", &[("l0", l0, U::Length), ("i", i, U::Length)], l0 / i, U::Dimensionless);
    let ned = tr.given(ec2!("5.8.3.1"), "Design axial compression of the result", "NEd", n_ed, U::Force);
    let n = tr.value(
        ec2!("5.8.3.1(1)"),
        "Relative axial force",
        "n",
        "{NEd}/({Ac}·{fcd})",
        &[("NEd", ned, U::Force), ("Ac", ac, U::Area), ("fcd", mat.fcd, U::Stress)],
        ned / (ac * mat.fcd),
        U::Dimensionless,
    );
    let omega = tr.value(
        ec2!("5.8.3.1(1)"),
        "Mechanical reinforcement ratio",
        "ω",
        "{As}·{fyd}/({Ac}·{fcd})",
        &[("As", as_total, U::Area), ("fyd", mat.fyd, U::Stress), ("Ac", ac, U::Area), ("fcd", mat.fcd, U::Stress)],
        as_total * mat.fyd / (ac * mat.fcd),
        U::Dimensionless,
    );
    let a = tr.value(ec2!("5.8.3.1(1)"), "Creep factor A", "A", "1/(1 + 0.2·{φef})", &[("φef", creep, U::Dimensionless)], 1.0 / (1.0 + 0.2 * creep), U::Dimensionless);
    let b = tr.value(ec2!("5.8.3.1(1)"), "Reinforcement factor B", "B", "√(1 + 2·{ω})", &[("ω", omega, U::Dimensionless)], (1.0 + 2.0 * omega).sqrt(), U::Dimensionless);
    // First-order end moments: |M1| ≤ |M2|, single curvature when both have the same sign.
    let (m1_abs, m2_abs) = if m_i.abs() <= m_j.abs() { (m_i.abs(), m_j.abs()) } else { (m_j.abs(), m_i.abs()) };
    let single = m_i * m_j >= 0.0;
    let rm = if sway || transverse || m2_abs <= 0.0 {
        tr.note(|| {
            if sway {
                "unbraced (sway) member: rm = 1.0 (5.8.3.1(1))".into()
            } else if transverse {
                "first-order moments mainly from transverse load: rm = 1.0 (5.8.3.1(1))".into()
            } else {
                "no first-order end moments: rm = 1.0 (5.8.3.1(1))".into()
            }
        });
        tr.given(ec2!("5.8.3.1(1)"), "Moment ratio", "rm", 1.0, U::Dimensionless)
    } else if single {
        tr.value(
            ec2!("5.8.3.1(1)"),
            "Moment ratio, tension on the same side (positive)",
            "rm",
            "{M01}/{M02}",
            &[("M01", m1_abs, U::Moment), ("M02", m2_abs, U::Moment)],
            m1_abs / m2_abs,
            U::Dimensionless,
        )
    } else {
        tr.value(
            ec2!("5.8.3.1(1)"),
            "Moment ratio, double curvature (negative)",
            "rm",
            "−{M01}/{M02}",
            &[("M01", m1_abs, U::Moment), ("M02", m2_abs, U::Moment)],
            -m1_abs / m2_abs,
            U::Dimensionless,
        )
    };
    let c = tr.value(ec2!("5.8.3.1(1)"), "Moment-ratio factor C", "C", "1.7 − {rm}", &[("rm", rm, U::Dimensionless)], 1.7 - rm, U::Dimensionless);
    let lambda_lim = if n > 0.0 {
        tr.value(
            ec2!("5.8.3.1(1)"),
            "Slenderness limit",
            "λlim",
            "{k}·{A}·{B}·{C}/√{n}",
            &[("k", ndp.lambda_lim, U::Dimensionless), ("A", a, U::Dimensionless), ("B", b, U::Dimensionless), ("C", c, U::Dimensionless), ("n", n, U::Dimensionless)],
            ndp.lambda_lim * a * b * c / n.sqrt(),
            U::Dimensionless,
        )
    } else {
        tr.note(|| "no axial compression: second-order effects do not apply".into());
        f64::INFINITY
    };
    let slender = n > 0.0 && lambda > lambda_lim;
    if n > 0.0 {
        if slender {
            tr.note(|| format!("λ = {lambda:.1} > λlim = {lambda_lim:.1}: second-order effects are considered by the nominal-curvature method (5.8.8)"));
        } else {
            tr.check(ec2!("5.8.3.1(1)"), "Second-order effects may be ignored", "λ", lambda, Comparison::LessOrEqual, lambda_lim);
        }
    }
    // Imperfection.
    let alpha_h = tr.value(
        ec2!("5.2(5)"),
        "Reduction factor for the length (l in m), within [2/3, 1]",
        "αh",
        "2/√{l}",
        &[("l", input.length, U::Length)],
        (2.0 / input.length.max(1e-9).sqrt()).clamp(2.0 / 3.0, 1.0),
        U::Dimensionless,
    );
    let theta_i = tr.value(
        ec2!("5.2(5)"),
        "Inclination (isolated member, αm = 1)",
        "θi",
        "{θ0}·{αh}",
        &[("θ0", ndp.theta_0, U::Dimensionless), ("αh", alpha_h, U::Dimensionless)],
        ndp.theta_0 * alpha_h,
        U::Dimensionless,
    );
    let e_i = tr.value(ec2!("5.2(7)"), "Imperfection eccentricity", "ei", "{θi}·{l0}/2", &[("θi", theta_i, U::Dimensionless), ("l0", l0, U::Length)], theta_i * l0 / 2.0, U::Length);
    let n_pos = ned.max(0.0);
    let dm = if imperfection {
        tr.note(|| "the imperfection acts about this axis (5.8.9(2): one direction at a time)".into());
        tr.value(ec2!("5.2(7)"), "Imperfection moment", "NEd·ei", "{NEd}·{ei}", &[("NEd", n_pos, U::Force), ("ei", e_i, U::Length)], n_pos * e_i, U::Moment)
    } else {
        tr.note(|| "the imperfection acts about the other axis in this case (5.8.9(2))".into());
        0.0
    };
    let m02 = tr.value(
        ec2!("5.8.8.2"),
        "Larger first-order end moment with the imperfection",
        "M02",
        "{|M|max} + {ΔMi}",
        &[("|M|max", m2_abs, U::Moment), ("ΔMi", dm, U::Moment)],
        m2_abs + dm,
        U::Moment,
    );
    let s = if single { 1.0 } else { -1.0 };
    let m01 = tr.value(
        ec2!("5.8.8.2"),
        "Smaller first-order end moment with the imperfection (negative in double curvature)",
        "M01",
        "±{|M|min} + {ΔMi}",
        &[("|M|min", m1_abs, U::Moment), ("ΔMi", dm, U::Moment)],
        s * m1_abs + dm,
        U::Moment,
    );
    let e0 = tr.value(ec2!("6.1(4)"), "Minimum eccentricity", "e0", "max({h}/30, 20 mm)", &[("h", input.h, U::Length)], (input.h / 30.0).max(0.020), U::Length);
    let m_min = if imperfection {
        tr.value(ec2!("6.1(4)"), "Minimum moment", "NEd·e0", "{NEd}·{e0}", &[("NEd", n_pos, U::Force), ("e0", e0, U::Length)], n_pos * e0, U::Moment)
    } else {
        0.0
    };
    let mut out = Ec2Slenderness {
        axis: input.axis,
        l0,
        i,
        lambda,
        n,
        omega,
        a,
        b,
        c,
        rm,
        lambda_lim,
        slender,
        theta_i,
        e_i,
        imperfection,
        m01,
        m02,
        m0e: m02,
        e0,
        m_min,
        kr: 1.0,
        k_phi: 1.0,
        d: 0.0,
        curvature: 0.0,
        e2: 0.0,
        m2: 0.0,
        m_ed: m_min,
        n_ed: ned,
    };
    if !slender {
        return out;
    }
    let nu = tr.value(ec2!("5.8.8.3(3)"), "Relative axial resistance", "nu", "1 + {ω}", &[("ω", omega, U::Dimensionless)], 1.0 + omega, U::Dimensionless);
    out.kr = tr.value(
        ec2!("5.8.8.3(3)"),
        "Correction factor for the axial load, between 0 and 1",
        "Kr",
        "({nu} − {n})/({nu} − {nbal})",
        &[("nu", nu, U::Dimensionless), ("n", n, U::Dimensionless), ("nbal", N_BAL, U::Dimensionless)],
        ((nu - n) / (nu - N_BAL)).clamp(0.0, 1.0),
        U::Dimensionless,
    );
    let beta = tr.value(
        ec2!("5.8.8.3(4)"),
        "Creep coefficient β (fck in MPa)",
        "β",
        "0.35 + {fck}/200 − {λ}/150",
        &[("fck", mat.fck, U::Stress), ("λ", lambda, U::Dimensionless)],
        0.35 + mat.fck_mpa() / 200.0 - lambda / 150.0,
        U::Dimensionless,
    );
    out.k_phi = tr.value(
        ec2!("5.8.8.3(4)"),
        "Factor for creep, at least 1",
        "Kφ",
        "max(1 + {β}·{φef}, 1)",
        &[("β", beta, U::Dimensionless), ("φef", creep, U::Dimensionless)],
        (1.0 + beta * creep).max(1.0),
        U::Dimensionless,
    );
    out.d = tr.value(
        ec2!("5.8.8.3(2)"),
        "Effective depth h/2 + is",
        "d",
        "{h}/2 + {is}",
        &[("h", input.h, U::Length), ("is", input.i_s, U::Length)],
        input.h / 2.0 + input.i_s,
        U::Length,
    );
    let eps_yd = tr.value(ec2!("5.8.8.3(1)"), "Design yield strain", "εyd", "{fyd}/{Es}", &[("fyd", mat.fyd, U::Stress), ("Es", super::params::ES, U::Stress)], mat.eps_yd(), U::Dimensionless);
    out.curvature = tr.value(
        ec2!("5.8.8.3(1)"),
        "Curvature 1/r (1/m)",
        "1/r",
        "{Kr}·{Kφ}·{εyd}/(0.45·{d})",
        &[("Kr", out.kr, U::Dimensionless), ("Kφ", out.k_phi, U::Dimensionless), ("εyd", eps_yd, U::Dimensionless), ("d", out.d, U::Length)],
        out.kr * out.k_phi * eps_yd / (0.45 * out.d),
        U::Dimensionless,
    );
    out.e2 = tr.value(
        ec2!("5.8.8.2(3)"),
        "Second-order deflection (c = 10)",
        "e2",
        "{1/r}·{l0}²/10",
        &[("1/r", out.curvature, U::Dimensionless), ("l0", l0, U::Length)],
        out.curvature * l0 * l0 / CURVATURE_C,
        U::Length,
    );
    out.m2 = tr.value(ec2!("5.8.8.2(3)"), "Nominal second-order moment", "M2", "{NEd}·{e2}", &[("NEd", n_pos, U::Force), ("e2", out.e2, U::Length)], n_pos * out.e2, U::Moment);
    out.m0e = if sway || transverse {
        tr.note(|| "no equivalent moment (unbraced member or transverse load): M0e = M02".into());
        tr.given(ec2!("5.8.8.2(2)"), "Equivalent first-order moment", "M0e", m02, U::Moment)
    } else {
        tr.value(
            ec2!("5.8.8.2(2)"),
            "Equivalent first-order moment",
            "M0e",
            "max(0.6·{M02} + 0.4·{M01}, 0.4·{M02})",
            &[("M02", m02, U::Moment), ("M01", m01, U::Moment)],
            (0.6 * m02 + 0.4 * m01).max(0.4 * m02),
            U::Moment,
        )
    };
    out.m_ed = tr.value(
        ec2!("5.8.8.2(1)"),
        "Design moment of the member",
        "MEd",
        "max({M02}, {M0e} + {M2}, {NEd·e0})",
        &[("M02", m02, U::Moment), ("M0e", out.m0e, U::Moment), ("M2", out.m2, U::Moment), ("NEd·e0", m_min, U::Moment)],
        m02.max(out.m0e + out.m2).max(m_min),
        U::Moment,
    );
    out
}
