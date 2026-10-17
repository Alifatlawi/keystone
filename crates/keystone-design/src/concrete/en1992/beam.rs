//! Rectangular beam sections to EN 1992-1-1: bending (6.1 with the
//! rectangular stress block of 3.1.7(3)), shear (6.2.2, 6.2.3, variable strut
//! inclination), torsion (6.3) and the detailing limits of 9.2.1.1 and 9.2.2.
//! All quantities SI: N, m, Pa; areas in m², Asw/s in m²/m.

use super::params::{ES, Ec2Material, Ec2Ndp};
pub use crate::concrete::aci318::beam::CompressionFlange;
use crate::concrete::aci318::trace::Rec;
use crate::common::trace::{Comparison, TraceUnit as U};
use serde::Serialize;

/// Required flexural reinforcement for one moment demand.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2FlexureDesign {
    /// |MEd|, N·m.
    pub m_ed: f64,
    /// Depths of the tension and compression steel from the compression face, m.
    pub d: f64,
    pub d_prime: f64,
    /// Relative moment μ = MEd/(b·d²·η·fcd) and its value at the xu/d limit.
    pub mu: f64,
    pub mu_lim: f64,
    /// Neutral-axis depth and lever arm of the design, m.
    pub x: f64,
    pub z: f64,
    pub as_strength: f64,
    /// 9.2.1.1(1) minimum and 9.2.1.1(3) maximum, m².
    pub as_min: f64,
    pub as_max: f64,
    pub as_required: f64,
    /// Compression steel of a doubly reinforced design and its stress.
    pub as_compression: f64,
    pub fs_compression: f64,
    pub doubly: bool,
    pub min_governs: bool,
    pub failure: Option<String>,
}

/// Flexural reinforcement of a rectangular section b × h with the tension
/// steel at depth `d` and the compression steel at `d_prime`.
///
/// Rectangular stress block η·fcd over λ·x with εcu3 (3.1.7(3)), steel at
/// fyd. Singly reinforced while x ≤ (xu/d)max·d (5.6.3(2)):
/// μ = MEd/(b·d²·η·fcd), x = d·(1 − √(1 − 2μ))/λ, z = d − λx/2, As = MEd/(fyd·z).
/// Beyond, x is held at the limit and the excess moment is carried by
/// compression steel at σ's = min(Es·εcu3·(x − d')/x, fyd) less the
/// displaced η·fcd: A's = (MEd − Mlim)/(σ's,net·(d − d')),
/// As = (η·fcd·b·λx + A's·σ's,net)/fyd. Minimum (9.2.1.1(1)):
/// As,min = max(0.26·fctm/fyk, 0.0013)·b·d; maximum As,max = 0.04·Ac (9.2.1.1(3)).
#[allow(clippy::too_many_arguments)]
pub fn design_flexure(b: f64, h: f64, d: f64, d_prime: f64, m_ed: f64, mat: &Ec2Material, ndp: &Ec2Ndp) -> Ec2FlexureDesign {
    design_flexure_traced(b, h, d, d_prime, m_ed, mat, ndp, &mut Rec::off())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn design_flexure_traced(
    b: f64,
    h: f64,
    d: f64,
    d_prime: f64,
    m_ed: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2FlexureDesign {
    design_flexure_bt_traced(b, b, h, d, d_prime, m_ed, mat, ndp, tr)
}

/// [`design_flexure_traced`] with the width bt of As,min (9.2.1.1(1)) given
/// separately: the mean width of the tension zone of a T-beam with the
/// flange in tension.
#[allow(clippy::too_many_arguments)]
pub(crate) fn design_flexure_bt_traced(
    b: f64,
    bt: f64,
    h: f64,
    d: f64,
    d_prime: f64,
    m_ed: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2FlexureDesign {
    let m_ed = m_ed.abs();
    let as_min = tr.value(
        ec2!("9.2.1.1(1)"),
        "Minimum longitudinal tension reinforcement",
        "As,min",
        "max({k1}·{fctm}/{fyk}, {k2})·{bt}·{d}",
        &[
            ("k1", ndp.as_min_fctm, U::Dimensionless),
            ("fctm", mat.fctm, U::Stress),
            ("fyk", mat.fyk, U::Stress),
            ("k2", ndp.as_min_floor, U::Dimensionless),
            ("bt", bt, U::Length),
            ("d", d, U::Length),
        ],
        (ndp.as_min_fctm * mat.fctm / mat.fyk).max(ndp.as_min_floor) * bt * d,
        U::Area,
    );
    let as_max = tr.value(
        ec2!("9.2.1.1(3)"),
        "Maximum tension or compression reinforcement",
        "As,max",
        "{k}·{Ac}",
        &[("k", ndp.as_max, U::Dimensionless), ("Ac", b * h, U::Area)],
        ndp.as_max * b * h,
        U::Area,
    );
    let mut out = Ec2FlexureDesign {
        m_ed,
        d,
        d_prime,
        mu: 0.0,
        mu_lim: 0.0,
        x: 0.0,
        z: 0.0,
        as_strength: 0.0,
        as_min,
        as_max,
        as_required: 0.0,
        as_compression: 0.0,
        fs_compression: 0.0,
        doubly: false,
        min_governs: false,
        failure: None,
    };
    if m_ed <= 0.0 {
        tr.note(|| "no moment of this sign: no flexural steel is required for strength".into());
        return out;
    }
    tr.note(|| {
        "rectangular stress block η·fcd over λ·x with εcu3 at the compression face (3.1.7(3)); \
         reinforcement at fyd (horizontal top branch, 3.2.7(2) b)"
            .into()
    });
    let (lambda, eta, fcd, fyd) = (mat.lambda, mat.eta, mat.fcd, mat.fyd);
    let xu_d = tr.given(
        ec2!("5.6.3(2)"),
        "Largest neutral-axis depth ratio (no redistribution)",
        "(xu/d)max",
        mat.xu_d_max(ndp),
        U::Dimensionless,
    );
    let mu = tr.value(
        ec2!("3.1.7(3)"),
        "Relative design moment",
        "μ",
        "{MEd}/({b}·{d}²·{η}·{fcd})",
        &[
            ("MEd", m_ed, U::Moment),
            ("b", b, U::Length),
            ("d", d, U::Length),
            ("η", eta, U::Dimensionless),
            ("fcd", fcd, U::Stress),
        ],
        m_ed / (b * d * d * eta * fcd),
        U::Dimensionless,
    );
    let mu_lim = tr.value(
        ec2!("5.6.3(2)"),
        "Relative moment at the neutral-axis limit",
        "μlim",
        "{λ}·{(xu/d)max}·(1 − {λ}·{(xu/d)max}/2)",
        &[("λ", lambda, U::Dimensionless), ("(xu/d)max", xu_d, U::Dimensionless)],
        lambda * xu_d * (1.0 - lambda * xu_d / 2.0),
        U::Dimensionless,
    );
    out.mu = mu;
    out.mu_lim = mu_lim;
    if mu <= mu_lim {
        tr.note(|| "μ ≤ μlim: singly reinforced".into());
        out.x = tr.value(
            ec2!("3.1.7(3)"),
            "Neutral-axis depth from MEd = η·fcd·b·λx·(d − λx/2)",
            "x",
            "{d}·(1 − √(1 − 2·{μ}))/{λ}",
            &[("d", d, U::Length), ("μ", mu, U::Dimensionless), ("λ", lambda, U::Dimensionless)],
            d * (1.0 - (1.0 - 2.0 * mu).sqrt()) / lambda,
            U::Length,
        );
        out.z = tr.value(
            ec2!("6.1"),
            "Lever arm",
            "z",
            "{d} − {λ}·{x}/2",
            &[("d", d, U::Length), ("λ", lambda, U::Dimensionless), ("x", out.x, U::Length)],
            d - lambda * out.x / 2.0,
            U::Length,
        );
        let eps_s = tr.value(
            ec2!("6.1(2)"),
            "Strain in the tension steel",
            "εs",
            "{εcu3}·({d} − {x})/{x}",
            &[("εcu3", mat.eps_cu3, U::Dimensionless), ("d", d, U::Length), ("x", out.x, U::Length)],
            mat.eps_cu3 * (d - out.x) / out.x,
            U::Dimensionless,
        );
        tr.check(ec2!("3.2.7"), "The tension steel yields (εs ≥ εyd)", "εs", eps_s, Comparison::GreaterOrEqual, mat.eps_yd());
        out.as_strength = tr.value(
            ec2!("6.1"),
            "Tension steel for strength",
            "As",
            "{MEd}/({fyd}·{z})",
            &[("MEd", m_ed, U::Moment), ("fyd", fyd, U::Stress), ("z", out.z, U::Length)],
            m_ed / (fyd * out.z),
            U::Area,
        );
    } else {
        tr.note(|| "μ > μlim: compression steel is added with x at the limit".into());
        out.doubly = true;
        out.x = tr.value(
            ec2!("5.6.3(2)"),
            "Neutral-axis depth at the limit",
            "x",
            "{(xu/d)max}·{d}",
            &[("(xu/d)max", xu_d, U::Dimensionless), ("d", d, U::Length)],
            xu_d * d,
            U::Length,
        );
        let m_lim = tr.value(
            ec2!("3.1.7(3)"),
            "Moment of the concrete block at the limit",
            "Mlim",
            "{μlim}·{b}·{d}²·{η}·{fcd}",
            &[
                ("μlim", mu_lim, U::Dimensionless),
                ("b", b, U::Length),
                ("d", d, U::Length),
                ("η", eta, U::Dimensionless),
                ("fcd", fcd, U::Stress),
            ],
            mu_lim * b * d * d * eta * fcd,
            U::Moment,
        );
        let eps_sc = tr.value(
            ec2!("6.1(2)"),
            "Strain in the compression steel",
            "ε's",
            "{εcu3}·({x} − {d'})/{x}",
            &[("εcu3", mat.eps_cu3, U::Dimensionless), ("x", out.x, U::Length), ("d'", d_prime, U::Length)],
            mat.eps_cu3 * (out.x - d_prime) / out.x,
            U::Dimensionless,
        );
        let fs_c = tr.value(
            ec2!("3.2.7"),
            "Compression steel stress, at most fyd",
            "σ's",
            "min({Es}·{ε's}, {fyd})",
            &[("Es", ES, U::Stress), ("ε's", eps_sc, U::Dimensionless), ("fyd", fyd, U::Stress)],
            (ES * eps_sc).min(fyd),
            U::Stress,
        );
        let in_block = d_prime <= lambda * out.x;
        let net = if in_block {
            tr.value(
                ec2!("3.1.7(3)"),
                "Compression steel stress less the displaced concrete",
                "σ's,net",
                "{σ's} − {η}·{fcd}",
                &[("σ's", fs_c, U::Stress), ("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress)],
                fs_c - eta * fcd,
                U::Stress,
            )
        } else {
            tr.note(|| "the compression steel lies below the stress block: no concrete is displaced".into());
            tr.given(ec2!("3.2.7"), "Compression steel stress", "σ's,net", fs_c, U::Stress)
        };
        tr.check(ec2!("6.1"), "Compression steel is effective", "σ's,net", net, Comparison::Greater, 0.0);
        tr.check(ec2!("6.1"), "Compression steel lies above the tension steel", "d'", d_prime, Comparison::Less, d);
        let block = eta * fcd * b * lambda * out.x;
        if !(net > 0.0) || d_prime >= d {
            out.failure = Some(format!(
                "compression steel at d' = {:.0} mm is ineffective (x = {:.0} mm); section too small for MEd = {:.1} kN·m",
                d_prime * 1e3,
                out.x * 1e3,
                m_ed / 1e3
            ));
            out.as_strength = tr.value(
                ec2!("6.1"),
                "Tension steel balancing the concrete block only",
                "As",
                "{η}·{fcd}·{b}·{λ}·{x}/{fyd}",
                &[
                    ("η", eta, U::Dimensionless),
                    ("fcd", fcd, U::Stress),
                    ("b", b, U::Length),
                    ("λ", lambda, U::Dimensionless),
                    ("x", out.x, U::Length),
                    ("fyd", fyd, U::Stress),
                ],
                block / fyd,
                U::Area,
            );
        } else {
            out.z = d - lambda * out.x / 2.0;
            out.as_compression = tr.value(
                ec2!("6.1"),
                "Compression steel",
                "A's",
                "({MEd} − {Mlim})/({σ's,net}·({d} − {d'}))",
                &[
                    ("MEd", m_ed, U::Moment),
                    ("Mlim", m_lim, U::Moment),
                    ("σ's,net", net, U::Stress),
                    ("d", d, U::Length),
                    ("d'", d_prime, U::Length),
                ],
                (m_ed - m_lim) / (net * (d - d_prime)),
                U::Area,
            );
            out.fs_compression = fs_c;
            out.as_strength = tr.value(
                ec2!("6.1"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "({η}·{fcd}·{b}·{λ}·{x} + {A's}·{σ's,net})/{fyd}",
                &[
                    ("η", eta, U::Dimensionless),
                    ("fcd", fcd, U::Stress),
                    ("b", b, U::Length),
                    ("λ", lambda, U::Dimensionless),
                    ("x", out.x, U::Length),
                    ("A's", out.as_compression, U::Area),
                    ("σ's,net", net, U::Stress),
                    ("fyd", fyd, U::Stress),
                ],
                (block + out.as_compression * net) / fyd,
                U::Area,
            );
        }
    }
    out.min_governs = as_min > out.as_strength;
    out.as_required = tr.value(
        ec2!("9.2.1.1"),
        "Tension steel to provide",
        "As,req",
        "max({As}, {As,min})",
        &[("As", out.as_strength, U::Area), ("As,min", as_min, U::Area)],
        out.as_strength.max(as_min),
        U::Area,
    );
    if out.min_governs {
        tr.note(|| "the minimum steel governs".into());
    }
    tr.check(ec2!("9.2.1.1(3)"), "Tension steel within the maximum", "As,req", out.as_required, Comparison::LessOrEqual, as_max);
    if out.doubly && out.failure.is_none() {
        tr.check(ec2!("9.2.1.1(3)"), "Compression steel within the maximum", "A's", out.as_compression, Comparison::LessOrEqual, as_max);
    }
    if out.failure.is_none() && (out.as_required > as_max || out.as_compression > as_max) {
        out.failure = Some(format!(
            "required steel {:.0} mm² (tension) / {:.0} mm² (compression) exceeds As,max = {:.0} mm² (9.2.1.1(3)); section too small",
            out.as_required * 1e6,
            out.as_compression * 1e6,
            as_max * 1e6
        ));
    }
    out
}

/// Bending reinforcement of a T- or L-beam with the flange in compression:
/// web `bw`, effective flange width beff and thickness hf (5.3.2.1),
/// overall depth `h`.
///
/// Rectangular stress block η·fcd over the part of the section within λ·x of
/// the compression face (3.1.7(3)), x ≤ (xu/d)max·d (5.6.3(2)):
/// * MEd ≤ η·fcd·beff·hf·(d − hf/2): λx ≤ hf, a rectangle of width beff;
/// * otherwise the overhangs carry Ff = η·fcd·(beff − bw)·hf at d − hf/2, the
///   web the rest: μw = (MEd − Ff·(d − hf/2))/(bw·d²·η·fcd),
///   λx = d·(1 − √(1 − 2μw)), As = (Ff + η·fcd·bw·λx)/fyd;
/// * beyond the moment at the xu/d limit compression steel as for rectangles;
/// * As,min with bt = bw (9.2.1.1(1): flange in compression, the web only);
///   As,max on the web area bw·h (flanges not counted, on the safe side).
#[allow(clippy::too_many_arguments)]
pub fn design_flexure_tee(bw: f64, flange: CompressionFlange, h: f64, d: f64, d_prime: f64, m_ed: f64, mat: &Ec2Material, ndp: &Ec2Ndp) -> Ec2FlexureDesign {
    design_flexure_tee_traced(bw, flange, h, d, d_prime, m_ed, mat, ndp, &mut Rec::off())
}

/// [`design_flexure_tee`] recording its steps in `tr`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn design_flexure_tee_traced(
    bw: f64,
    flange: CompressionFlange,
    h: f64,
    d: f64,
    d_prime: f64,
    m_ed: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2FlexureDesign {
    let m_ed = m_ed.abs();
    let (be, hf) = (flange.width, flange.thickness);
    let (lambda, eta, fcd, fyd) = (mat.lambda, mat.eta, mat.fcd, mat.fyd);
    tr.note(|| "flange in compression: bt = bw for As,min (9.2.1.1(1))".into());
    let as_min = tr.value(
        ec2!("9.2.1.1(1)"),
        "Minimum longitudinal tension reinforcement",
        "As,min",
        "max({k1}·{fctm}/{fyk}, {k2})·{bt}·{d}",
        &[
            ("k1", ndp.as_min_fctm, U::Dimensionless),
            ("fctm", mat.fctm, U::Stress),
            ("fyk", mat.fyk, U::Stress),
            ("k2", ndp.as_min_floor, U::Dimensionless),
            ("bt", bw, U::Length),
            ("d", d, U::Length),
        ],
        (ndp.as_min_fctm * mat.fctm / mat.fyk).max(ndp.as_min_floor) * bw * d,
        U::Area,
    );
    let as_max = tr.value(
        ec2!("9.2.1.1(3)"),
        "Maximum tension or compression reinforcement (web area)",
        "As,max",
        "{k}·{bw}·{h}",
        &[("k", ndp.as_max, U::Dimensionless), ("bw", bw, U::Length), ("h", h, U::Length)],
        ndp.as_max * bw * h,
        U::Area,
    );
    let mut out = Ec2FlexureDesign {
        m_ed,
        d,
        d_prime,
        mu: 0.0,
        mu_lim: 0.0,
        x: 0.0,
        z: 0.0,
        as_strength: 0.0,
        as_min,
        as_max,
        as_required: 0.0,
        as_compression: 0.0,
        fs_compression: 0.0,
        doubly: false,
        min_governs: false,
        failure: None,
    };
    if m_ed <= 0.0 {
        tr.note(|| "no moment of this sign: no flexural steel is required for strength".into());
        return out;
    }
    tr.note(|| {
        "rectangular stress block η·fcd over the part of the T within λ·x of the top face (3.1.7(3)); reinforcement at fyd (3.2.7(2) b)"
            .into()
    });
    let xu_d = tr.given(ec2!("5.6.3(2)"), "Largest neutral-axis depth ratio (no redistribution)", "(xu/d)max", mat.xu_d_max(ndp), U::Dimensionless);
    let x_lim = xu_d * d;
    let block = |a: f64| {
        let (area, y) = flange.zone(bw, a);
        (eta * fcd * area, y)
    };
    let (f_lim, y_lim) = block(lambda * x_lim);
    let m_lim = tr.value(
        ec2!("5.6.3(2)"),
        "Moment of the concrete block at the xu/d limit (λ·x over the T)",
        "Mlim",
        "{Fc,lim}·({d} − {ȳlim})",
        &[("Fc,lim", f_lim, U::Force), ("d", d, U::Length), ("ȳlim", y_lim, U::Length)],
        f_lim * (d - y_lim),
        U::Moment,
    );
    out.mu = m_ed / (be * d * d * eta * fcd);
    out.mu_lim = m_lim / (be * d * d * eta * fcd);
    if m_ed <= m_lim {
        let m_f = tr.value(
            ec2!("6.1"),
            "Moment with the whole flange compressed (λx = hf)",
            "Mf",
            "{η}·{fcd}·{beff}·{hf}·({d} − {hf}/2)",
            &[("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress), ("beff", be, U::Length), ("hf", hf, U::Length), ("d", d, U::Length)],
            eta * fcd * be * hf * (d - hf / 2.0),
            U::Moment,
        );
        if m_ed <= m_f {
            tr.note(|| "MEd ≤ Mf: λx ≤ hf, the section acts as a rectangle of width beff".into());
            let mu = tr.value(
                ec2!("3.1.7(3)"),
                "Relative design moment",
                "μ",
                "{MEd}/({beff}·{d}²·{η}·{fcd})",
                &[("MEd", m_ed, U::Moment), ("beff", be, U::Length), ("d", d, U::Length), ("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress)],
                m_ed / (be * d * d * eta * fcd),
                U::Dimensionless,
            );
            out.x = tr.value(
                ec2!("3.1.7(3)"),
                "Neutral-axis depth",
                "x",
                "{d}·(1 − √(1 − 2·{μ}))/{λ}",
                &[("d", d, U::Length), ("μ", mu, U::Dimensionless), ("λ", lambda, U::Dimensionless)],
                d * (1.0 - (1.0 - 2.0 * mu).sqrt()) / lambda,
                U::Length,
            );
            out.z = tr.value(ec2!("6.1"), "Lever arm", "z", "{d} − {λ}·{x}/2", &[("d", d, U::Length), ("λ", lambda, U::Dimensionless), ("x", out.x, U::Length)], d - lambda * out.x / 2.0, U::Length);
            out.as_strength = tr.value(ec2!("6.1"), "Tension steel for strength", "As", "{MEd}/({fyd}·{z})", &[("MEd", m_ed, U::Moment), ("fyd", fyd, U::Stress), ("z", out.z, U::Length)], m_ed / (fyd * out.z), U::Area);
        } else {
            tr.note(|| "MEd > Mf: λx > hf, T-section behaviour (overhangs and web)".into());
            let ff = tr.value(
                ec2!("6.1"),
                "Compression force of the flange overhangs",
                "Ff",
                "{η}·{fcd}·({beff} − {bw})·{hf}",
                &[("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress), ("beff", be, U::Length), ("bw", bw, U::Length), ("hf", hf, U::Length)],
                eta * fcd * (be - bw) * hf,
                U::Force,
            );
            let mu_w = tr.value(
                ec2!("3.1.7(3)"),
                "Relative moment of the web",
                "μw",
                "({MEd} − {Ff}·({d} − {hf}/2))/({bw}·{d}²·{η}·{fcd})",
                &[("MEd", m_ed, U::Moment), ("Ff", ff, U::Force), ("d", d, U::Length), ("hf", hf, U::Length), ("bw", bw, U::Length), ("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress)],
                (m_ed - ff * (d - hf / 2.0)) / (bw * d * d * eta * fcd),
                U::Dimensionless,
            );
            let a = tr.value(ec2!("3.1.7(3)"), "Depth of the stress block", "λx", "{d}·(1 − √(1 − 2·{μw}))", &[("d", d, U::Length), ("μw", mu_w, U::Dimensionless)], d * (1.0 - (1.0 - 2.0 * mu_w).sqrt()), U::Length);
            out.x = tr.value(ec2!("3.1.7(3)"), "Neutral-axis depth", "x", "{λx}/{λ}", &[("λx", a, U::Length), ("λ", lambda, U::Dimensionless)], a / lambda, U::Length);
            out.as_strength = tr.value(
                ec2!("6.1"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "({Ff} + {η}·{fcd}·{bw}·{λx})/{fyd}",
                &[("Ff", ff, U::Force), ("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress), ("bw", bw, U::Length), ("λx", a, U::Length), ("fyd", fyd, U::Stress)],
                (ff + eta * fcd * bw * a) / fyd,
                U::Area,
            );
            out.z = m_ed / (fyd * out.as_strength);
        }
        let eps_s = tr.value(
            ec2!("6.1(2)"),
            "Strain in the tension steel",
            "εs",
            "{εcu3}·({d} − {x})/{x}",
            &[("εcu3", mat.eps_cu3, U::Dimensionless), ("d", d, U::Length), ("x", out.x, U::Length)],
            mat.eps_cu3 * (d - out.x) / out.x,
            U::Dimensionless,
        );
        tr.check(ec2!("3.2.7"), "The tension steel yields (εs ≥ εyd)", "εs", eps_s, Comparison::GreaterOrEqual, mat.eps_yd());
    } else {
        tr.note(|| "MEd > Mlim: compression steel is added with x at the limit".into());
        out.doubly = true;
        out.x = tr.value(ec2!("5.6.3(2)"), "Neutral-axis depth at the limit", "x", "{(xu/d)max}·{d}", &[("(xu/d)max", xu_d, U::Dimensionless), ("d", d, U::Length)], x_lim, U::Length);
        let eps_sc = tr.value(
            ec2!("6.1(2)"),
            "Strain in the compression steel",
            "ε's",
            "{εcu3}·({x} − {d'})/{x}",
            &[("εcu3", mat.eps_cu3, U::Dimensionless), ("x", out.x, U::Length), ("d'", d_prime, U::Length)],
            mat.eps_cu3 * (out.x - d_prime) / out.x,
            U::Dimensionless,
        );
        let fs_c = tr.value(ec2!("3.2.7"), "Compression steel stress, at most fyd", "σ's", "min({Es}·{ε's}, {fyd})", &[("Es", ES, U::Stress), ("ε's", eps_sc, U::Dimensionless), ("fyd", fyd, U::Stress)], (ES * eps_sc).min(fyd), U::Stress);
        let net = if d_prime <= lambda * out.x {
            tr.value(ec2!("3.1.7(3)"), "Compression steel stress less the displaced concrete", "σ's,net", "{σ's} − {η}·{fcd}", &[("σ's", fs_c, U::Stress), ("η", eta, U::Dimensionless), ("fcd", fcd, U::Stress)], fs_c - eta * fcd, U::Stress)
        } else {
            tr.given(ec2!("3.2.7"), "Compression steel stress", "σ's,net", fs_c, U::Stress)
        };
        tr.check(ec2!("6.1"), "Compression steel is effective", "σ's,net", net, Comparison::Greater, 0.0);
        tr.check(ec2!("6.1"), "Compression steel lies above the tension steel", "d'", d_prime, Comparison::Less, d);
        if !(net > 0.0) || d_prime >= d {
            out.failure = Some(format!(
                "compression steel at d' = {:.0} mm is ineffective (x = {:.0} mm); section too small for MEd = {:.1} kN·m",
                d_prime * 1e3,
                out.x * 1e3,
                m_ed / 1e3
            ));
            out.as_strength = f_lim / fyd;
        } else {
            out.as_compression = tr.value(
                ec2!("6.1"),
                "Compression steel",
                "A's",
                "({MEd} − {Mlim})/({σ's,net}·({d} − {d'}))",
                &[("MEd", m_ed, U::Moment), ("Mlim", m_lim, U::Moment), ("σ's,net", net, U::Stress), ("d", d, U::Length), ("d'", d_prime, U::Length)],
                (m_ed - m_lim) / (net * (d - d_prime)),
                U::Area,
            );
            out.fs_compression = fs_c;
            out.as_strength = tr.value(
                ec2!("6.1"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "({Fc,lim} + {A's}·{σ's,net})/{fyd}",
                &[("Fc,lim", f_lim, U::Force), ("A's", out.as_compression, U::Area), ("σ's,net", net, U::Stress), ("fyd", fyd, U::Stress)],
                (f_lim + out.as_compression * net) / fyd,
                U::Area,
            );
            out.z = d - y_lim;
        }
    }
    out.min_governs = as_min > out.as_strength;
    out.as_required = tr.value(ec2!("9.2.1.1"), "Tension steel to provide", "As,req", "max({As}, {As,min})", &[("As", out.as_strength, U::Area), ("As,min", as_min, U::Area)], out.as_strength.max(as_min), U::Area);
    if out.min_governs {
        tr.note(|| "the minimum steel governs".into());
    }
    tr.check(ec2!("9.2.1.1(3)"), "Tension steel within the maximum", "As,req", out.as_required, Comparison::LessOrEqual, as_max);
    if out.failure.is_none() && (out.as_required > as_max || out.as_compression > as_max) {
        out.failure = Some(format!(
            "required steel {:.0} mm² (tension) / {:.0} mm² (compression) exceeds As,max = {:.0} mm² (9.2.1.1(3)); section too small",
            out.as_required * 1e6,
            out.as_compression * 1e6,
            as_max * 1e6
        ));
    }
    out
}

/// Mean width bt of the tension zone of a T-section of web `bw`, depth `h`,
/// flange `be` × `hf` at the top, with the flange in tension (hogging): the
/// part of the gross section above its centroidal axis (9.2.1.1(1)), area
/// divided by height.
pub fn tension_zone_width(bw: f64, h: f64, be: f64, hf: f64) -> f64 {
    let (af, aw) = (be * hf, bw * (h - hf));
    let y = (af * hf / 2.0 + aw * (hf + (h - hf) / 2.0)) / (af + aw);
    if y <= hf { be } else { (be * hf + bw * (y - hf)) / y }
}

/// Moment resistance of a rectangular section with given steel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2FlexureCheck {
    pub m_ed: f64,
    pub d: f64,
    pub d_prime: f64,
    /// Provided tension and compression steel, m².
    pub as_tension: f64,
    pub as_compression: f64,
    /// Neutral-axis depth from force equilibrium, m.
    pub x: f64,
    /// Strain in the tension steel and the stresses in both layers (compression +).
    pub eps_s: f64,
    pub sigma_s: f64,
    pub sigma_sc: f64,
    pub m_rd: f64,
    pub ratio: f64,
    /// The provided tension steel is below As,min (9.2.1.1(1)).
    pub below_min: bool,
}

/// Strain-compatibility moment resistance of a rectangular section b × h
/// with tension steel `as_t` at depth `d` and compression steel `as_c` at
/// `d_prime` (rectangular block, εcu3; steel elastic–plastic at fyd;
/// compression steel inside the block displaces η·fcd). Returns
/// (x, εs, σs, σ's, MRd).
pub fn rect_moment_resistance(b: f64, h: f64, d: f64, as_t: f64, d_prime: f64, as_c: f64, mat: &Ec2Material) -> (f64, f64, f64, f64, f64) {
    moment_resistance(b, None, h, d, as_t, d_prime, as_c, mat)
}

/// [`rect_moment_resistance`] of a T- or L-section: web `b` and the flange
/// (if any) at the compression face; the block η·fcd acts on the part of
/// the section within λ·x of that face.
#[allow(clippy::too_many_arguments)]
pub fn moment_resistance(b: f64, flange: Option<CompressionFlange>, h: f64, d: f64, as_t: f64, d_prime: f64, as_c: f64, mat: &Ec2Material) -> (f64, f64, f64, f64, f64) {
    let steel = |eps: f64| (ES * eps).clamp(-mat.fyd, mat.fyd);
    let block = |a: f64| match flange {
        None => (mat.eta * mat.fcd * b * a, a / 2.0),
        Some(fl) => {
            let (area, y) = fl.zone(b, a);
            (mat.eta * mat.fcd * area, y)
        }
    };
    let state = |x: f64| {
        let a = (mat.lambda * x).min(h);
        let cc = block(a).0;
        let eps_c = mat.eps_cu3 * (x - d_prime) / x;
        let displaced = if d_prime <= a { mat.eta * mat.fcd } else { 0.0 };
        let fs_c = steel(eps_c) - displaced;
        let eps_t = mat.eps_cu3 * (d - x) / x;
        let fs = steel(eps_t);
        (a, cc, fs_c, eps_t, fs, cc + as_c * fs_c - as_t * fs)
    };
    let (mut lo, mut hi) = (1.0e-9 * h, 10.0 * h);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if state(mid).5 > 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let x = 0.5 * (lo + hi);
    let (a, cc, fs_c, eps_t, fs, _) = state(x);
    let arm = match flange {
        None => d - a / 2.0,
        Some(_) => d - block(a).1,
    };
    let m_rd = cc * arm + as_c * fs_c * (d - d_prime);
    (x, eps_t, fs, fs_c, m_rd)
}

/// Bending check of given steel (`as_t` on the tension face).
#[allow(clippy::too_many_arguments)]
pub fn check_flexure(b: f64, h: f64, d: f64, as_t: f64, d_prime: f64, as_c: f64, m_ed: f64, mat: &Ec2Material, ndp: &Ec2Ndp) -> Ec2FlexureCheck {
    check_flexure_traced(b, h, d, as_t, d_prime, as_c, m_ed, mat, ndp, &mut Rec::off())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_flexure_traced(
    b: f64,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    m_ed: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2FlexureCheck {
    check_flexure_flanged_traced(b, None, b, h, d, as_t, d_prime, as_c, m_ed, mat, ndp, tr)
}

/// [`check_flexure_traced`] of a T- or L-beam: web `b`, the flange at the
/// compression face (`None` when it is in tension) and the width `bt` of
/// As,min (9.2.1.1(1)).
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_flexure_flanged_traced(
    b: f64,
    flange: Option<CompressionFlange>,
    bt: f64,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    m_ed: f64,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2FlexureCheck {
    let m_ed = m_ed.abs();
    let (x, eps_s, sigma_s, sigma_sc_net, m_rd) = moment_resistance(b, flange, h, d, as_t, d_prime, as_c, mat);
    tr.given("", "Provided tension steel", "As,prov", as_t, U::Area);
    tr.given("", "Provided compression-face steel", "A's,prov", as_c, U::Area);
    tr.note(|| {
        "neutral axis from force equilibrium η·fcd·b·λx + A's·σ's = As·σs, strains from εcu3 at the \
         compression face (6.1(2), 3.1.7(3))"
            .into()
    });
    let x = tr.given(ec2!("6.1"), "Neutral-axis depth (force equilibrium)", "x", x, U::Length);
    tr.value(
        ec2!("6.1(2)"),
        "Strain in the tension steel",
        "εs",
        "{εcu3}·({d} − {x})/{x}",
        &[("εcu3", mat.eps_cu3, U::Dimensionless), ("d", d, U::Length), ("x", x, U::Length)],
        eps_s,
        U::Dimensionless,
    );
    tr.given(ec2!("3.2.7"), "Tension steel stress, at most fyd", "σs", sigma_s, U::Stress);
    let a = (mat.lambda * x).min(h);
    tr.given(ec2!("3.2.7"), "Compression steel stress less displaced concrete", "σ's,net", sigma_sc_net, U::Stress);
    let m_rd = match flange {
        None => tr.value(
            ec2!("6.1"),
            "Moment resistance (moments about the tension steel)",
            "MRd",
            "{η}·{fcd}·{b}·{λx}·({d} − {λx}/2) + {A's,prov}·{σ's,net}·({d} − {d'})",
            &[
                ("η", mat.eta, U::Dimensionless),
                ("fcd", mat.fcd, U::Stress),
                ("b", b, U::Length),
                ("λx", a, U::Length),
                ("d", d, U::Length),
                ("A's,prov", as_c, U::Area),
                ("σ's,net", sigma_sc_net, U::Stress),
                ("d'", d_prime, U::Length),
            ],
            m_rd,
            U::Moment,
        ),
        Some(fl) => {
            let (area, y) = fl.zone(b, a);
            if a > fl.thickness {
                tr.note(|| "λx > hf: the block covers the flange and part of the web (T-section behaviour)".into());
            } else {
                tr.note(|| "λx ≤ hf: the block lies within the flange (rectangular behaviour with b = beff)".into());
            }
            let acc = tr.given(ec2!("3.1.7(3)"), "Area of the compression zone within λx", "Acc", area, U::Area);
            let y = tr.given(ec2!("3.1.7(3)"), "Depth of its centroid below the compression face", "ȳ", y, U::Length);
            tr.value(
                ec2!("6.1"),
                "Moment resistance (moments about the tension steel)",
                "MRd",
                "{η}·{fcd}·{Acc}·({d} − {ȳ}) + {A's,prov}·{σ's,net}·({d} − {d'})",
                &[
                    ("η", mat.eta, U::Dimensionless),
                    ("fcd", mat.fcd, U::Stress),
                    ("Acc", acc, U::Area),
                    ("d", d, U::Length),
                    ("ȳ", y, U::Length),
                    ("A's,prov", as_c, U::Area),
                    ("σ's,net", sigma_sc_net, U::Stress),
                    ("d'", d_prime, U::Length),
                ],
                m_rd,
                U::Moment,
            )
        }
    };
    let ratio = tr.value(
        ec2!("6.1"),
        "Bending utilisation",
        "MEd/MRd",
        "{MEd}/{MRd}",
        &[("MEd", m_ed, U::Moment), ("MRd", m_rd, U::Moment)],
        if m_rd > 0.0 { m_ed / m_rd } else { f64::INFINITY },
        U::Dimensionless,
    );
    tr.check(ec2!("6.1"), "Bending resistance", "MEd/MRd", ratio, Comparison::LessOrEqual, 1.0);
    let as_min = (ndp.as_min_fctm * mat.fctm / mat.fyk).max(ndp.as_min_floor) * bt * d;
    let below_min = m_ed > 0.0 && as_t < as_min;
    if below_min {
        tr.note(|| format!("the provided tension steel is below As,min = {:.0} mm² (9.2.1.1(1))", as_min * 1e6));
    }
    if as_t > ndp.as_max * b * h || as_c > ndp.as_max * b * h {
        tr.note(|| format!("provided steel exceeds As,max = {:.0} mm² (9.2.1.1(3))", ndp.as_max * b * h * 1e6));
    }
    Ec2FlexureCheck {
        m_ed,
        d,
        d_prime,
        as_tension: as_t,
        as_compression: as_c,
        x,
        eps_s,
        sigma_s,
        sigma_sc: sigma_sc_net,
        m_rd,
        ratio,
        below_min,
    }
}

/// Shear design of one section.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2ShearDesign {
    /// |VEd| and NEd (compression positive), N.
    pub v_ed: f64,
    pub n_ed: f64,
    pub bw: f64,
    pub d: f64,
    /// Inner lever arm z = 0.9·d (6.2.3(1)).
    pub z: f64,
    /// σcp = NEd/Ac (compression +), capped at 0.2·fcd for VRd,c.
    pub sigma_cp: f64,
    pub rho_l: f64,
    pub k: f64,
    /// Shear resistance without shear reinforcement (6.2.2(1)), N.
    pub v_rd_c: f64,
    /// ν1 and αcw of 6.2.3(3).
    pub nu1: f64,
    pub alpha_cw: f64,
    /// Strut inclination used (cot θ) and VRd,max at that inclination, N.
    pub cot_theta: f64,
    pub v_rd_max: f64,
    /// Shear links Asw/s (all legs, vertical) for strength, minimum and to provide, m²/m.
    pub asw_s_strength: f64,
    pub asw_s_min: f64,
    pub asw_s_required: f64,
    /// VEd > VRd,c: shear reinforcement is required for strength.
    pub needs_links: bool,
    /// Largest longitudinal link spacing (9.2.2(6)), m (beams).
    pub s_max: f64,
    pub failure: Option<String>,
}

/// Shear design with vertical links (α = 90°).
///
/// VRd,c = [CRd,c·k·(100·ρl·fck)^(1/3) + k1·σcp]·bw·d ≥ (vmin + k1·σcp)·bw·d
/// with k = 1 + √(200/d) ≤ 2, ρl ≤ 0.02, vmin = 0.035·k^1.5·√fck (MPa, mm;
/// 6.2.2(1)). When VEd > VRd,c, cot θ is the largest value in the NDP range
/// with VEd ≤ VRd,max = αcw·bw·z·ν1·fcd/(cot θ + tan θ) (6.9), and
/// Asw/s = VEd/(z·fywd·cot θ) (6.8). Beams always get at least
/// ρw,min·bw (9.2.2(5)); `cot_cap` lowers the largest cot θ (torsion, 6.3.2(2)).
/// αcw = 1 (the recommended value for non-prestressed structures).
#[allow(clippy::too_many_arguments)]
pub fn design_shear(v_ed: f64, n_ed: f64, ac: f64, bw: f64, d: f64, asl: f64, beam: bool, cot_cap: Option<f64>, mat: &Ec2Material, ndp: &Ec2Ndp) -> Ec2ShearDesign {
    design_shear_traced(v_ed, n_ed, ac, bw, d, asl, beam, cot_cap, mat, ndp, &mut Rec::off())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn design_shear_traced(
    v_ed: f64,
    n_ed: f64,
    ac: f64,
    bw: f64,
    d: f64,
    asl: f64,
    beam: bool,
    cot_cap: Option<f64>,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2ShearDesign {
    let v_ed = v_ed.abs();
    let fck = mat.fck;
    let fck_mpa = mat.fck_mpa();
    let d_mm = d * 1e3;
    tr.note(|| "6.2.2(1) is written in MPa and mm: fck, σcp and the stresses below in MPa".into());
    let k = tr.value(
        ec2!("6.2.2(1)"),
        "Size factor, at most 2.0 (d in mm)",
        "k",
        "min(1 + √(200/{d}), 2.0)",
        &[("d", d, U::Length)],
        (1.0 + (200.0 / d_mm).sqrt()).min(2.0),
        U::Dimensionless,
    );
    let rho_l = tr.value(
        ec2!("6.2.2(1)"),
        "Tension reinforcement ratio, at most 0.02",
        "ρl",
        "min({Asl}/({bw}·{d}), 0.02)",
        &[("Asl", asl, U::Area), ("bw", bw, U::Length), ("d", d, U::Length)],
        (asl / (bw * d)).clamp(0.0, 0.02),
        U::Dimensionless,
    );
    let sigma_cp = tr.value(
        ec2!("6.2.2(1)"),
        "Axial stress (compression +), less than 0.2·fcd",
        "σcp",
        "min({NEd}/{Ac}, 0.2·{fcd})",
        &[("NEd", n_ed, U::Force), ("Ac", ac, U::Area), ("fcd", mat.fcd, U::Stress)],
        (n_ed / ac).min(0.2 * mat.fcd),
        U::Stress,
    );
    let crd_c = tr.value(
        ec2!("6.2.2(1)"),
        "Coefficient CRd,c",
        "CRd,c",
        "{a}/{γc}",
        &[("a", ndp.crd_c, U::Dimensionless), ("γc", mat.gamma_c, U::Dimensionless)],
        ndp.crd_c / mat.gamma_c,
        U::Dimensionless,
    );
    let v_min = tr.value(
        ec2!("6.2.2(1)"),
        "Minimum shear stress (MPa)",
        "vmin",
        "0.035·{k}^1.5·√{fck}",
        &[("k", k, U::Dimensionless), ("fck", fck, U::Stress)],
        0.035 * k.powf(1.5) * fck_mpa.sqrt() * 1.0e6,
        U::Stress,
    );
    let k1 = ndp.k1;
    let v_rd_c_a = tr.value(
        ec2!("6.2.2(1) (6.2.a)"),
        "Shear resistance without shear reinforcement",
        "VRd,c,a",
        "({CRd,c}·{k}·(100·{ρl}·{fck})^(1/3) + {k1}·{σcp})·{bw}·{d}",
        &[
            ("CRd,c", crd_c, U::Dimensionless),
            ("k", k, U::Dimensionless),
            ("ρl", rho_l, U::Dimensionless),
            ("fck", fck, U::Stress),
            ("k1", k1, U::Dimensionless),
            ("σcp", sigma_cp, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        (crd_c * k * (100.0 * rho_l * fck_mpa).cbrt() * 1.0e6 + k1 * sigma_cp) * bw * d,
        U::Force,
    );
    let v_rd_c_b = tr.value(
        ec2!("6.2.2(1) (6.2.b)"),
        "Lower bound of VRd,c",
        "VRd,c,b",
        "({vmin} + {k1}·{σcp})·{bw}·{d}",
        &[
            ("vmin", v_min, U::Stress),
            ("k1", k1, U::Dimensionless),
            ("σcp", sigma_cp, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        (v_min + k1 * sigma_cp) * bw * d,
        U::Force,
    );
    let v_rd_c = tr.value(
        ec2!("6.2.2(1)"),
        "Design shear resistance of the concrete (not negative)",
        "VRd,c",
        "max({VRd,c,a}, {VRd,c,b}, 0)",
        &[("VRd,c,a", v_rd_c_a, U::Force), ("VRd,c,b", v_rd_c_b, U::Force)],
        v_rd_c_a.max(v_rd_c_b).max(0.0),
        U::Force,
    );
    let z = tr.value(ec2!("6.2.3(1)"), "Inner lever arm", "z", "0.9·{d}", &[("d", d, U::Length)], 0.9 * d, U::Length);
    let nu1 = tr.value(
        ec2!("6.2.3(3)"),
        "Strength reduction factor for concrete cracked in shear (ν1 = ν, fck in MPa)",
        "ν1",
        "{a}·(1 − {fck}/250)",
        &[("a", ndp.nu_coefficient, U::Dimensionless), ("fck", fck, U::Stress)],
        mat.nu(ndp),
        U::Dimensionless,
    );
    let alpha_cw = tr.given(
        ec2!("6.2.3(3)"),
        "Coefficient for the stress state of the compression chord (non-prestressed)",
        "αcw",
        1.0,
        U::Dimensionless,
    );
    let fywd = tr.value(
        ec2!("3.2.7"),
        "Design yield strength of the links",
        "fywd",
        "{fywk}/{γs}",
        &[("fywk", mat.fywk, U::Stress), ("γs", mat.gamma_s, U::Dimensionless)],
        mat.fywd,
        U::Stress,
    );
    let cot_max = cot_cap.map_or(ndp.cot_theta_max, |c| c.min(ndp.cot_theta_max)).max(ndp.cot_theta_min);
    let strut = alpha_cw * bw * z * nu1 * mat.fcd;
    let v_max_at = |c: f64| strut / (c + 1.0 / c);
    let needs_links = v_ed > v_rd_c;
    let mut failure = None;
    let cot_theta = if v_ed <= v_max_at(cot_max) {
        cot_max
    } else {
        let q = strut / v_ed;
        let c = if q >= 2.0 { 0.5 * (q + (q * q - 4.0).sqrt()) } else { 0.0 };
        if c >= ndp.cot_theta_min { c.min(cot_max) } else { ndp.cot_theta_min }
    };
    if cot_cap.is_some_and(|c| c < ndp.cot_theta_max) {
        tr.note(|| format!("cot θ limited to {cot_max:.3} by the torsion interaction (6.3.2(2), (4))"));
    }
    let cot_theta = if v_ed <= v_max_at(cot_max) {
        tr.given(ec2!("6.2.3(2)"), "Strut inclination (largest permitted)", "cot θ", cot_theta, U::Dimensionless)
    } else {
        tr.value(
            ec2!("6.2.3(2)"),
            "Strut inclination: largest cot θ with VEd ≤ VRd,max",
            "cot θ",
            "max(q/2 + √(q²/4 − 1), {cotθmin}) with q = {αcw}·{bw}·{z}·{ν1}·{fcd}/{VEd}",
            &[
                ("cotθmin", ndp.cot_theta_min, U::Dimensionless),
                ("αcw", alpha_cw, U::Dimensionless),
                ("bw", bw, U::Length),
                ("z", z, U::Length),
                ("ν1", nu1, U::Dimensionless),
                ("fcd", mat.fcd, U::Stress),
                ("VEd", v_ed, U::Force),
            ],
            cot_theta,
            U::Dimensionless,
        )
    };
    let v_rd_max = tr.value(
        ec2!("6.2.3(3) (6.9)"),
        "Largest shear limited by crushing of the struts",
        "VRd,max",
        "{αcw}·{bw}·{z}·{ν1}·{fcd}/({cot θ} + 1/{cot θ})",
        &[
            ("αcw", alpha_cw, U::Dimensionless),
            ("bw", bw, U::Length),
            ("z", z, U::Length),
            ("ν1", nu1, U::Dimensionless),
            ("fcd", mat.fcd, U::Stress),
            ("cot θ", cot_theta, U::Dimensionless),
        ],
        v_max_at(cot_theta),
        U::Force,
    );
    if needs_links {
        tr.check(ec2!("6.2.3(3)"), "Strut crushing", "VEd", v_ed, Comparison::LessOrEqual, v_rd_max);
    } else {
        let limit = tr.value(
            ec2!("6.2.2(6)"),
            "Upper limit of the shear of a member without shear reinforcement",
            "VEd,max",
            "0.5·{bw}·{d}·{ν}·{fcd}",
            &[("bw", bw, U::Length), ("d", d, U::Length), ("ν", mat.nu(ndp), U::Dimensionless), ("fcd", mat.fcd, U::Stress)],
            0.5 * bw * d * mat.nu(ndp) * mat.fcd,
            U::Force,
        );
        tr.check(ec2!("6.2.2(6)"), "Shear within the limit for members without shear reinforcement", "VEd", v_ed, Comparison::LessOrEqual, limit);
    }
    if v_ed > v_rd_max {
        failure = Some(format!(
            "VEd = {:.1} kN exceeds VRd,max = {:.1} kN at cot θ = {:.2} (6.2.3(3)); section too small",
            v_ed / 1e3,
            v_rd_max / 1e3,
            cot_theta
        ));
    }
    let asw_s_strength = if needs_links {
        tr.note(|| "VEd > VRd,c: shear reinforcement is required (6.2.1(5))".into());
        tr.value(
            ec2!("6.2.3(3) (6.8)"),
            "Shear links for strength (vertical)",
            "Asw/s",
            "{VEd}/({z}·{fywd}·{cot θ})",
            &[("VEd", v_ed, U::Force), ("z", z, U::Length), ("fywd", fywd, U::Stress), ("cot θ", cot_theta, U::Dimensionless)],
            v_ed / (z * fywd * cot_theta),
            U::AreaPerLength,
        )
    } else {
        tr.check(ec2!("6.2.1(4)"), "No shear reinforcement required for strength", "VEd", v_ed, Comparison::LessOrEqual, v_rd_c);
        0.0
    };
    let asw_s_min = if beam || needs_links {
        tr.value(
            ec2!("9.2.2(5)"),
            "Minimum shear reinforcement ρw,min·bw (fck, fyk in MPa)",
            "Asw,min/s",
            "{a}·√{fck}/{fyk}·{bw}",
            &[("a", ndp.rho_w_min, U::Dimensionless), ("fck", fck, U::Stress), ("fyk", mat.fywk, U::Stress), ("bw", bw, U::Length)],
            ndp.rho_w_min * fck_mpa.sqrt() / (mat.fywk / 1.0e6) * bw,
            U::AreaPerLength,
        )
    } else {
        tr.note(|| "column without calculated shear reinforcement: transverse ties per 9.5.3".into());
        0.0
    };
    let asw_s_required = tr.value(
        ec2!("9.2.2"),
        "Shear links to provide",
        "Asw/s,req",
        "max({Asw/s}, {Asw,min/s})",
        &[("Asw/s", asw_s_strength, U::AreaPerLength), ("Asw,min/s", asw_s_min, U::AreaPerLength)],
        asw_s_strength.max(asw_s_min),
        U::AreaPerLength,
    );
    let s_max = if beam {
        let s = tr.value(ec2!("9.2.2(6)"), "Largest longitudinal spacing of the links (α = 90°)", "sl,max", "0.75·{d}", &[("d", d, U::Length)], 0.75 * d, U::Length);
        if needs_links {
            tr.value(
                ec2!("6.2.3(7)"),
                "Additional tensile force in the longitudinal steel",
                "ΔFtd",
                "0.5·{VEd}·{cot θ}",
                &[("VEd", v_ed, U::Force), ("cot θ", cot_theta, U::Dimensionless)],
                0.5 * v_ed * cot_theta,
                U::Force,
            );
        }
        s
    } else {
        0.0
    };
    Ec2ShearDesign {
        v_ed,
        n_ed,
        bw,
        d,
        z,
        sigma_cp,
        rho_l,
        k,
        v_rd_c,
        nu1,
        alpha_cw,
        cot_theta,
        v_rd_max,
        asw_s_strength,
        asw_s_min,
        asw_s_required,
        needs_links,
        s_max,
        failure,
    }
}

/// Resistance of the provided links.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2ShearCheck {
    pub v_ed: f64,
    /// Provided Asw/s (all legs), m²/m.
    pub asw_s: f64,
    /// cot θ maximising the resistance within the NDP limits.
    pub cot_theta: f64,
    pub v_rd_s: f64,
    pub v_rd_max: f64,
    /// max(VRd,c, min(VRd,s, VRd,max)), N.
    pub v_rd: f64,
    pub ratio: f64,
    /// Combined link demand for shear and torsion over the provided outer leg (6.3.2), if torsion is required.
    pub torsion_ratio: Option<f64>,
    pub below_min: bool,
}

/// Shear check of the provided links: cot θ = √(αcw·bw·z·ν1·fcd/(Asw/s·z·fywd) − 1)
/// (where VRd,s = VRd,max) clamped to the NDP range; VRd = max(VRd,c,
/// min(VRd,s, VRd,max)). With torsion, the outer leg must carry
/// Asw/s/n (shear, per leg) + Ast/s (torsion) (6.3.2(3), links of the same θ).
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_shear_traced(
    design: &Ec2ShearDesign,
    torsion: Option<&Ec2TorsionDesign>,
    asw_s: f64,
    leg_s: f64,
    legs: u32,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2ShearCheck {
    let (bw, z) = (design.bw, design.z);
    tr.given("", "Provided shear links (all legs)", "Asw/s,prov", asw_s, U::AreaPerLength);
    let strut = design.alpha_cw * bw * z * design.nu1 * mat.fcd;
    let tie = asw_s * z * mat.fywd;
    let cot = if tie > 0.0 { (strut / tie - 1.0).max(0.0).sqrt() } else { ndp.cot_theta_max };
    let cot = cot.clamp(ndp.cot_theta_min, ndp.cot_theta_max);
    let cot = tr.value(
        ec2!("6.2.3(2)"),
        "Strut inclination giving the largest resistance (VRd,s = VRd,max), within the limits",
        "cot θ",
        "clamp(√({αcw}·{bw}·{ν1}·{fcd}/({Asw/s,prov}·{fywd}) − 1), {cotθmin}, {cotθmax})",
        &[
            ("αcw", design.alpha_cw, U::Dimensionless),
            ("bw", bw, U::Length),
            ("ν1", design.nu1, U::Dimensionless),
            ("fcd", mat.fcd, U::Stress),
            ("Asw/s,prov", asw_s, U::AreaPerLength),
            ("fywd", mat.fywd, U::Stress),
            ("cotθmin", ndp.cot_theta_min, U::Dimensionless),
            ("cotθmax", ndp.cot_theta_max, U::Dimensionless),
        ],
        cot,
        U::Dimensionless,
    );
    let v_rd_s = tr.value(
        ec2!("6.2.3(3) (6.8)"),
        "Resistance of the links",
        "VRd,s",
        "{Asw/s,prov}·{z}·{fywd}·{cot θ}",
        &[("Asw/s,prov", asw_s, U::AreaPerLength), ("z", z, U::Length), ("fywd", mat.fywd, U::Stress), ("cot θ", cot, U::Dimensionless)],
        tie * cot,
        U::Force,
    );
    let v_rd_max = tr.value(
        ec2!("6.2.3(3) (6.9)"),
        "Strut crushing at this inclination",
        "VRd,max",
        "{αcw}·{bw}·{z}·{ν1}·{fcd}/({cot θ} + 1/{cot θ})",
        &[
            ("αcw", design.alpha_cw, U::Dimensionless),
            ("bw", bw, U::Length),
            ("z", z, U::Length),
            ("ν1", design.nu1, U::Dimensionless),
            ("fcd", mat.fcd, U::Stress),
            ("cot θ", cot, U::Dimensionless),
        ],
        strut / (cot + 1.0 / cot),
        U::Force,
    );
    let v_rd = tr.value(
        ec2!("6.2.1"),
        "Shear resistance",
        "VRd",
        "max({VRd,c}, min({VRd,s}, {VRd,max}))",
        &[("VRd,c", design.v_rd_c, U::Force), ("VRd,s", v_rd_s, U::Force), ("VRd,max", v_rd_max, U::Force)],
        design.v_rd_c.max(v_rd_s.min(v_rd_max)),
        U::Force,
    );
    let ratio = tr.value(
        ec2!("6.2.1"),
        "Shear utilisation",
        "VEd/VRd",
        "{VEd}/{VRd}",
        &[("VEd", design.v_ed, U::Force), ("VRd", v_rd, U::Force)],
        if v_rd > 0.0 { design.v_ed / v_rd } else { f64::INFINITY },
        U::Dimensionless,
    );
    tr.check(ec2!("6.2.1"), "Shear resistance", "VEd/VRd", ratio, Comparison::LessOrEqual, 1.0);
    let below_min = asw_s < design.asw_s_min;
    if below_min {
        tr.note(|| format!("the provided links are below the minimum Asw,min/s = {:.0} mm²/m (9.2.2(5))", design.asw_s_min * 1e6));
    }
    let torsion_ratio = torsion.filter(|t| t.required).map(|t| {
        let legs = legs.max(1) as f64;
        let demand = tr.value(
            ec2!("6.3.2(3)"),
            "Link demand on the outer leg: shear per leg plus torsion (same θ)",
            "Asw/s,leg",
            "{Asw/s}/{n} + {Ast/s}",
            &[
                ("Asw/s", design.asw_s_strength, U::AreaPerLength),
                ("n", legs, U::Dimensionless),
                ("Ast/s", t.ast_s, U::AreaPerLength),
            ],
            design.asw_s_strength / legs + t.ast_s,
            U::AreaPerLength,
        );
        let r = tr.value(
            ec2!("6.3.2(3)"),
            "Link utilisation for shear and torsion",
            "ratio,T",
            "{Asw/s,leg}/{Aleg/s}",
            &[("Asw/s,leg", demand, U::AreaPerLength), ("Aleg/s", leg_s, U::AreaPerLength)],
            if leg_s > 0.0 { demand / leg_s } else { f64::INFINITY },
            U::Dimensionless,
        );
        tr.check(ec2!("6.3.2(3)"), "Closed links for shear and torsion", "ratio,T", r, Comparison::LessOrEqual, 1.0);
        tr.note(|| "the longitudinal torsion steel ΣAsl is reported, not checked against the provided bars".into());
        r
    });
    Ec2ShearCheck {
        v_ed: design.v_ed,
        asw_s,
        cot_theta: cot,
        v_rd_s,
        v_rd_max,
        v_rd,
        ratio,
        torsion_ratio,
        below_min,
    }
}

/// Torsion of a solid rectangular section (6.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2TorsionDesign {
    /// |TEd|, N·m.
    pub t_ed: f64,
    /// Equivalent thin-walled section: wall thickness, enclosed area and its perimeter.
    pub tef: f64,
    pub ak: f64,
    pub uk: f64,
    /// Torsional cracking moment TRd,c = 2·Ak·tef·fctd (6.3.2(5)).
    pub t_rd_c: f64,
    /// TEd/TRd,c + VEd/VRd,c > 1: torsion reinforcement is required (6.31).
    pub required: bool,
    /// Strut inclination of the torsion design (also used for the shear links).
    pub cot_theta: f64,
    /// TRd,max (6.30) and the interaction TEd/TRd,max + VEd/VRd,max (6.29).
    pub t_rd_max: f64,
    pub interaction: f64,
    /// Closed links per leg Ast/s (m²/m) and longitudinal torsion steel ΣAsl (m²).
    pub ast_s: f64,
    pub asl: f64,
    pub failure: Option<String>,
}

/// The largest cot θ ≤ `cot_shear` satisfying TEd/TRd,max + VEd/VRd,max ≤ 1
/// (both resistances vary as sin θ·cos θ), at least cot θmin.
pub(crate) fn torsion_cot_theta(t_ed: f64, v_ed: f64, a_t: f64, a_v: f64, cot_shear: f64, ndp: &Ec2Ndp) -> f64 {
    let k = t_ed.abs() / a_t + v_ed.abs() / a_v;
    if k <= 0.0 || (cot_shear + 1.0 / cot_shear) * k <= 1.0 {
        return cot_shear;
    }
    let q = 1.0 / k;
    let c = if q >= 2.0 { 0.5 * (q + (q * q - 4.0).sqrt()) } else { 0.0 };
    c.max(ndp.cot_theta_min).min(cot_shear)
}

/// Torsion check and design of a solid rectangular beam b × h (6.3).
///
/// Thin-walled section (6.3.2(1)): tef = A/u, at least twice the edge
/// distance of the longitudinal bars; Ak = (b − tef)(h − tef),
/// uk = 2(b + h − 2tef). Torsion is neglected below 6.31:
/// TEd/TRd,c + VEd/VRd,c ≤ 1 with TRd,c = 2·Ak·tef·fctd. Otherwise:
/// TRd,max = 2·ν·αcw·fcd·Ak·tef·sin θ·cos θ (6.30), 6.29 interaction,
/// Ast/s = TEd/(2·Ak·fywd·cot θ) per leg and ΣAsl = TEd·uk·cot θ/(2·Ak·fyd) (6.28).
#[allow(clippy::too_many_arguments)]
pub fn design_torsion(t_ed: f64, b: f64, h: f64, edge: f64, shear: &Ec2ShearDesign, mat: &Ec2Material, ndp: &Ec2Ndp) -> Ec2TorsionDesign {
    design_torsion_traced(t_ed, b, h, edge, shear, mat, ndp, &mut Rec::off())
}

/// Thin-walled section of 6.3.2(1): (tef, Ak, uk).
pub(crate) fn thin_wall(b: f64, h: f64, edge: f64) -> (f64, f64, f64) {
    let tef = (b * h / (2.0 * (b + h))).max(2.0 * edge).min(0.45 * b.min(h));
    (tef, (b - tef) * (h - tef), 2.0 * (b + h - 2.0 * tef))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn design_torsion_traced(
    t_ed: f64,
    b: f64,
    h: f64,
    edge: f64,
    shear: &Ec2ShearDesign,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    tr: &mut Rec,
) -> Ec2TorsionDesign {
    let t_ed = t_ed.abs();
    let (tef_v, ak_v, uk_v) = thin_wall(b, h, edge);
    let tef = tr.value(
        ec2!("6.3.2(1)"),
        "Effective wall thickness: A/u, at least twice the edge distance of the bars",
        "tef",
        "max({b}·{h}/(2·({b} + {h})), 2·{c})",
        &[("b", b, U::Length), ("h", h, U::Length), ("c", edge, U::Length)],
        tef_v,
        U::Length,
    );
    if tef_v < (b * h / (2.0 * (b + h))).max(2.0 * edge) {
        tr.note(|| "tef is limited to 0.45 of the smaller side so that the equivalent wall closes".into());
    }
    let ak = tr.value(
        ec2!("6.3.2(1)"),
        "Area enclosed by the centre line of the wall",
        "Ak",
        "({b} − {tef})·({h} − {tef})",
        &[("b", b, U::Length), ("h", h, U::Length), ("tef", tef, U::Length)],
        ak_v,
        U::Area,
    );
    let uk = tr.value(
        ec2!("6.3.2(3)"),
        "Perimeter of the area Ak",
        "uk",
        "2·({b} + {h} − 2·{tef})",
        &[("b", b, U::Length), ("h", h, U::Length), ("tef", tef, U::Length)],
        uk_v,
        U::Length,
    );
    let fctd = tr.value(
        ec2!("3.1.6(2)"),
        "Design tensile strength",
        "fctd",
        "{αct}·{fctk,0.05}/{γc}",
        &[("αct", mat.alpha_ct, U::Dimensionless), ("fctk,0.05", mat.fctk005, U::Stress), ("γc", mat.gamma_c, U::Dimensionless)],
        mat.fctd,
        U::Stress,
    );
    let t_rd_c = tr.value(
        ec2!("6.3.2(5)"),
        "Torsional cracking moment (τt = fctd)",
        "TRd,c",
        "2·{Ak}·{tef}·{fctd}",
        &[("Ak", ak, U::Area), ("tef", tef, U::Length), ("fctd", fctd, U::Stress)],
        2.0 * ak * tef * fctd,
        U::Moment,
    );
    let mut out = Ec2TorsionDesign {
        t_ed,
        tef,
        ak,
        uk,
        t_rd_c,
        required: false,
        cot_theta: shear.cot_theta,
        t_rd_max: 0.0,
        interaction: 0.0,
        ast_s: 0.0,
        asl: 0.0,
        failure: None,
    };
    if t_ed <= 0.0 {
        tr.note(|| "no torsion at this point".into());
        return out;
    }
    let crack = tr.value(
        ec2!("6.3.2(5) (6.31)"),
        "Cracking interaction",
        "TEd/TRd,c + VEd/VRd,c",
        "{TEd}/{TRd,c} + {VEd}/{VRd,c}",
        &[("TEd", t_ed, U::Moment), ("TRd,c", t_rd_c, U::Moment), ("VEd", shear.v_ed, U::Force), ("VRd,c", shear.v_rd_c, U::Force)],
        t_ed / t_rd_c + if shear.v_rd_c > 0.0 { shear.v_ed / shear.v_rd_c } else { f64::INFINITY },
        U::Dimensionless,
    );
    out.required = crack > 1.0;
    if !out.required {
        tr.check(ec2!("6.3.2(5)"), "Only minimum reinforcement is required", "TEd/TRd,c + VEd/VRd,c", crack, Comparison::LessOrEqual, 1.0);
        return out;
    }
    tr.note(|| "6.31 is exceeded: torsion reinforcement is designed (6.3.2)".into());
    let cot = tr.given(ec2!("6.3.2(2)"), "Strut inclination (as for shear)", "cot θ", shear.cot_theta, U::Dimensionless);
    let nu = mat.nu(ndp);
    let sc = cot / (1.0 + cot * cot);
    out.t_rd_max = tr.value(
        ec2!("6.3.2(4) (6.30)"),
        "Largest torsion limited by strut crushing",
        "TRd,max",
        "2·{ν}·{αcw}·{fcd}·{Ak}·{tef}·{cot θ}/(1 + {cot θ}²)",
        &[
            ("ν", nu, U::Dimensionless),
            ("αcw", shear.alpha_cw, U::Dimensionless),
            ("fcd", mat.fcd, U::Stress),
            ("Ak", ak, U::Area),
            ("tef", tef, U::Length),
            ("cot θ", cot, U::Dimensionless),
        ],
        2.0 * nu * shear.alpha_cw * mat.fcd * ak * tef * sc,
        U::Moment,
    );
    out.interaction = tr.value(
        ec2!("6.3.2(4) (6.29)"),
        "Torsion and shear crushing interaction",
        "TEd/TRd,max + VEd/VRd,max",
        "{TEd}/{TRd,max} + {VEd}/{VRd,max}",
        &[("TEd", t_ed, U::Moment), ("TRd,max", out.t_rd_max, U::Moment), ("VEd", shear.v_ed, U::Force), ("VRd,max", shear.v_rd_max, U::Force)],
        t_ed / out.t_rd_max + shear.v_ed / shear.v_rd_max,
        U::Dimensionless,
    );
    tr.check(ec2!("6.3.2(4)"), "Strut crushing under torsion and shear", "TEd/TRd,max + VEd/VRd,max", out.interaction, Comparison::LessOrEqual, 1.0);
    if out.interaction > 1.0 + 1e-9 {
        out.failure = Some(format!(
            "torsion and shear crushing interaction {:.2} > 1.0 (6.29); section too small",
            out.interaction
        ));
    }
    out.ast_s = tr.value(
        ec2!("6.3.2(3) (6.28)"),
        "Closed links per leg for torsion",
        "Ast/s",
        "{TEd}/(2·{Ak}·{fywd}·{cot θ})",
        &[("TEd", t_ed, U::Moment), ("Ak", ak, U::Area), ("fywd", mat.fywd, U::Stress), ("cot θ", cot, U::Dimensionless)],
        t_ed / (2.0 * ak * mat.fywd * cot),
        U::AreaPerLength,
    );
    out.asl = tr.value(
        ec2!("6.3.2(3) (6.28)"),
        "Longitudinal torsion steel (distributed round uk)",
        "ΣAsl",
        "{TEd}·{uk}·{cot θ}/(2·{Ak}·{fyd})",
        &[("TEd", t_ed, U::Moment), ("uk", uk, U::Length), ("cot θ", cot, U::Dimensionless), ("Ak", ak, U::Area), ("fyd", mat.fyd, U::Stress)],
        t_ed * uk * cot / (2.0 * ak * mat.fyd),
        U::Area,
    );
    tr.value(
        ec2!("9.2.3(3)"),
        "Largest spacing of the torsion links",
        "st,max",
        "min({uk}/8, {b}, {h})",
        &[("uk", uk, U::Length), ("b", b, U::Length), ("h", h, U::Length)],
        (uk / 8.0).min(b).min(h),
        U::Length,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mat() -> (Ec2Material, Ec2Ndp) {
        let ndp = Ec2Ndp::default();
        (Ec2Material::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, &ndp), ndp)
    }

    #[test]
    fn capacity_of_the_designed_steel_equals_the_demand() {
        let (m, ndp) = mat();
        for med in [80.0e3, 150.0e3, 300.0e3] {
            let d = design_flexure(0.3, 0.5, 0.45, 0.05, med, &m, &ndp);
            assert!(!d.doubly);
            let c = check_flexure(0.3, 0.5, 0.45, d.as_strength, 0.05, 0.0, med, &m, &ndp);
            assert!((c.ratio - 1.0).abs() < 1e-6, "{med}: {}", c.ratio);
        }
    }

    #[test]
    fn torsion_theta_satisfies_the_interaction() {
        let ndp = Ec2Ndp::default();
        let c = torsion_cot_theta(20.0e3, 200.0e3, 120.0e3, 900.0e3, 2.5, &ndp);
        let k: f64 = 20.0 / 120.0 + 200.0 / 900.0;
        assert!(((c + 1.0 / c) * k - 1.0).abs() < 1e-9 && (1.0..2.5).contains(&c));
        assert_eq!(torsion_cot_theta(1.0, 1.0, 1e9, 1e9, 2.5, &ndp), 2.5);
    }
}
