//! Column slenderness (EN 1992-1-1 5.8.3), geometric imperfections (5.2),
//! the minimum eccentricity (6.1(4)) and second-order moments by the
//! nominal-curvature method (5.8.8).
//!
//! Sign convention of the end moments: rm = M01/M02 is positive when both
//! end moments give tension on the same side (single curvature), as in
//! 5.8.3.1(1). With the analysis sign convention (internal moment diagram),
//! single curvature means both end moments have the same sign.

use super::params::{Ec2Material, Ec2Ndp, SecondOrderMethod};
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
    /// Nominal-stiffness terms (slender columns designed by 5.8.7).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<NominalStiffness>,
}

/// Terms of the nominal-stiffness method (EN 1992-1-1 5.8.7).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NominalStiffness {
    /// Geometric reinforcement ratio rho = As/Ac.
    pub rho: f64,
    /// k1 = sqrt(fck/20), k2 = n*lambda/170 <= 0.20 (5.23, 5.24), Kc (5.22) and Ks.
    pub k1: f64,
    pub k2: f64,
    pub kc: f64,
    pub ks: f64,
    /// Ecd = Ecm/gamma_cE (5.20), Pa.
    pub ecd: f64,
    /// Second moments of area of the concrete and of the reinforcement about the centroid, m^4.
    pub ic: f64,
    pub is: f64,
    /// Nominal stiffness EI (5.21), N m2, and the buckling load NB = pi^2 EI/l0^2, N.
    pub ei: f64,
    pub nb: f64,
    /// beta = pi^2/c0 (5.29) with c0, or 1 (5.30).
    pub beta: f64,
    pub c0: Option<f64>,
    /// First-order moment M0Ed that is magnified and the magnified moment (5.28), N m.
    pub m0ed: f64,
    pub magnified: f64,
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
    second_order_traced(input, n_ed, m_i, m_j, transverse, sway, imperfection, as_total, creep, mat, ndp, SecondOrderMethod::NominalCurvature, tr)
}

/// Slenderness and moments about one axis with the second-order moments of
/// the nominal-stiffness method (5.8.7) instead of nominal curvature:
///
/// * EI = Kc·Ecd·Ic + Ks·Es·Is (5.21), Ecd = Ecm/γcE (5.20), Ks = 1 and
///   Kc = k1·k2/(1 + φef) (5.22) with k1 = √(fck/20) (5.23) and
///   k2 = n·λ/170 ≤ 0.20 (5.24), for ρ = As/Ac ≥ 0.002 (5.8.7.2(2));
///   below that the method does not apply and nominal curvature is used;
/// * NB = π²·EI/l0²; MEd = M0Ed·(1 + β/(NB/NEd − 1)) (5.28) with
///   β = π²/c0 (5.29), c0 = 8 for the equivalent constant moment M0e of
///   braced members without transverse load (5.8.7.3(2), 5.8.8.2(2));
///   otherwise β = 1 and M0Ed = M02, i.e. MEd = M02/(1 − NEd/NB) (5.30);
/// * the member moment is max(M02, MEd, NEd·e0); NEd ≥ NB is unstable.
#[allow(clippy::too_many_arguments)]
pub fn nominal_stiffness(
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
    second_order_traced(input, n_ed, m_i, m_j, transverse, sway, imperfection, as_total, creep, mat, ndp, SecondOrderMethod::NominalStiffness, &mut Rec::off())
}

/// [`nominal_curvature`] or [`nominal_stiffness`], recording the steps in `tr`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn second_order_traced(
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
    method: SecondOrderMethod,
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
        stiffness: None,
    };
    if !slender {
        return out;
    }
    if method == SecondOrderMethod::NominalStiffness {
        let rho = as_total / ac;
        if rho >= 0.002 {
            return nominal_stiffness_moments(out, input, rho, as_total, creep, transverse, sway, mat, ndp, tr);
        }
        tr.note(|| {
            format!(
                "ρ = As/Ac = {rho:.4} is below 0.002: expression (5.22) of the nominal-stiffness method does not apply \
                 (5.8.7.2(2)); the second-order moment is taken from the nominal-curvature method (5.8.8)"
            )
        });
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

/// The nominal-stiffness part of [`second_order_traced`] for a slender column.
#[allow(clippy::too_many_arguments)]
fn nominal_stiffness_moments(
    mut out: Ec2Slenderness,
    input: &Ec2AxisInput,
    rho: f64,
    as_total: f64,
    creep: f64,
    transverse: bool,
    sway: bool,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2Slenderness {
    use std::f64::consts::PI;
    let (lambda, n, l0, ned) = (out.lambda, out.n, out.l0, out.n_ed);
    tr.note(|| "second-order moments by the nominal-stiffness method (5.8.7)".into());
    let rho = tr.value(ec2!("5.8.7.2(2)"), "Geometric reinforcement ratio, at least 0.002", "ρ", "{As}/{Ac}", &[("As", as_total, U::Area), ("Ac", input.ac, U::Area)], rho, U::Dimensionless);
    let k1 = tr.value(ec2!("5.8.7.2(2) (5.23)"), "Factor for the concrete strength (fck in MPa)", "k1", "√({fck}/20)", &[("fck", mat.fck, U::Stress)], (mat.fck_mpa() / 20.0).sqrt(), U::Dimensionless);
    let k2 = tr.value(
        ec2!("5.8.7.2(2) (5.24)"),
        "Factor for the axial force and slenderness, at most 0.20",
        "k2",
        "min({n}·{λ}/170, 0.20)",
        &[("n", n, U::Dimensionless), ("λ", lambda, U::Dimensionless)],
        (n * lambda / 170.0).min(0.20),
        U::Dimensionless,
    );
    let kc = tr.value(
        ec2!("5.8.7.2(2) (5.22)"),
        "Factor for the effects of cracking and creep",
        "Kc",
        "{k1}·{k2}/(1 + {φef})",
        &[("k1", k1, U::Dimensionless), ("k2", k2, U::Dimensionless), ("φef", creep, U::Dimensionless)],
        k1 * k2 / (1.0 + creep),
        U::Dimensionless,
    );
    let ks = tr.given(ec2!("5.8.7.2(2) (5.22)"), "Factor for the contribution of the reinforcement", "Ks", 1.0, U::Dimensionless);
    let ecd = tr.value(ec2!("5.8.6(3) (5.20)"), "Design modulus of the concrete", "Ecd", "{Ecm}/{γcE}", &[("Ecm", mat.ecm, U::Stress), ("γcE", ndp.gamma_ce, U::Dimensionless)], mat.ecm / ndp.gamma_ce, U::Stress);
    let ic = tr.given(ec2!("5.8.7.2(1)"), "Second moment of area of the concrete section", "Ic", input.ig, U::Inertia);
    let is = tr.value(
        ec2!("5.8.7.2(1)"),
        "Second moment of area of the reinforcement about the centroid",
        "Is",
        "{As}·{is}²",
        &[("As", as_total, U::Area), ("is", input.i_s, U::Length)],
        as_total * input.i_s * input.i_s,
        U::Inertia,
    );
    let ei = kc * ecd * ic + ks * super::params::ES * is;
    let ieq = tr.value(
        ec2!("5.8.7.2(1) (5.21)"),
        "Nominal stiffness EI = Kc·Ecd·Ic + Ks·Es·Is, as Ecd·Ieq",
        "Ieq",
        "{Kc}·{Ic} + {Ks}·{Es}/{Ecd}·{Is}",
        &[("Kc", kc, U::Dimensionless), ("Ic", ic, U::Inertia), ("Ks", ks, U::Dimensionless), ("Es", super::params::ES, U::Stress), ("Ecd", ecd, U::Stress), ("Is", is, U::Inertia)],
        ei / ecd,
        U::Inertia,
    );
    let nb = tr.value(
        ec2!("5.8.7.3(1)"),
        "Buckling load based on the nominal stiffness",
        "NB",
        "π²·{Ecd}·{Ieq}/{l0}²",
        &[("Ecd", ecd, U::Stress), ("Ieq", ieq, U::Inertia), ("l0", l0, U::Length)],
        PI * PI * ei / (l0 * l0),
        U::Force,
    );
    let (beta, c0, m0ed) = if sway || transverse {
        tr.note(|| {
            if sway {
                "unbraced (sway) member: no equivalent constant moment; β = 1 (5.30) with M0Ed = M02".into()
            } else {
                "first-order moments mainly from transverse load: β = 1 (5.30) with M0Ed = M02".into()
            }
        });
        (1.0, None, tr.given(ec2!("5.8.7.3"), "First-order moment to magnify", "M0Ed", out.m02, U::Moment))
    } else {
        let m0e = tr.value(
            ec2!("5.8.7.3(2), 5.8.8.2(2)"),
            "Equivalent constant first-order moment",
            "M0e",
            "max(0.6·{M02} + 0.4·{M01}, 0.4·{M02})",
            &[("M02", out.m02, U::Moment), ("M01", out.m01, U::Moment)],
            (0.6 * out.m02 + 0.4 * out.m01).max(0.4 * out.m02),
            U::Moment,
        );
        out.m0e = m0e;
        let c0 = tr.given(ec2!("5.8.7.3(2)"), "Moment-distribution coefficient for a constant first-order moment", "c0", 8.0, U::Dimensionless);
        let beta = tr.value(ec2!("5.8.7.3(1) (5.29)"), "Factor for the moment distributions", "β", "π²/{c0}", &[("c0", c0, U::Dimensionless)], PI * PI / c0, U::Dimensionless);
        (beta, Some(c0), m0e)
    };
    let n_pos = ned.max(0.0);
    let stable = tr.check(ec2!("5.8.7.3(1)"), "Axial force below the buckling load of the nominal stiffness", "NEd", n_pos, Comparison::Less, nb);
    let magnified = if stable {
        tr.value(
            ec2!("5.8.7.3(1) (5.28)"),
            "Design moment with second-order effects",
            "MEd,2",
            "{M0Ed}·(1 + {β}/({NB}/{NEd} − 1))",
            &[("M0Ed", m0ed, U::Moment), ("β", beta, U::Dimensionless), ("NB", nb, U::Force), ("NEd", n_pos, U::Force)],
            m0ed * (1.0 + beta / (nb / n_pos - 1.0)),
            U::Moment,
        )
    } else {
        tr.note(|| "NEd ≥ NB: the column is unstable with the nominal stiffness".into());
        f64::INFINITY
    };
    out.m2 = magnified - m0ed;
    out.m_ed = if magnified.is_finite() {
        tr.value(
            ec2!("5.8.7.3, 6.1(4)"),
            "Design moment of the member",
            "MEd",
            "max({M02}, {MEd,2}, {NEd·e0})",
            &[("M02", out.m02, U::Moment), ("MEd,2", magnified, U::Moment), ("NEd·e0", out.m_min, U::Moment)],
            out.m02.max(magnified).max(out.m_min),
            U::Moment,
        )
    } else {
        f64::INFINITY
    };
    out.stiffness = Some(NominalStiffness { rho, k1, k2, kc, ks, ecd, ic, is, ei, nb, beta, c0, m0ed, magnified });
    out
}
