//! Rectangular beam sections: flexural reinforcement (ACI 318-19 9.5, 9.6.1,
//! 22.2, 22.3), shear reinforcement (22.5, 9.6.3, 9.7.6.2) and torsion
//! (22.7, 9.6.4). All quantities SI: N, m, Pa; areas in m², Av/s in m²/m.

use super::params::{
    ConcreteMaterial, Confinement, EPS_CU, ES, PHI_SHEAR, PHI_TENSION, phi_from_strain,
};
use super::trace::Rec;
use crate::common::trace::{Comparison, TraceUnit as U};
use serde::Serialize;

/// Required flexural reinforcement for one moment demand.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlexureDesign {
    /// Moment demand |Mu|, N·m.
    pub mu: f64,
    /// Depth of the tension steel and of the compression steel from the compression face, m.
    pub d: f64,
    pub d_prime: f64,
    /// Tension steel needed for strength alone.
    pub as_strength: f64,
    /// Minimum flexural steel, 9.6.1.2.
    pub as_min: f64,
    /// Tension steel to provide (strength, minimum and the 4/3 rule of 9.6.1.3).
    pub as_required: f64,
    /// Compression steel (doubly reinforced design), m².
    pub as_compression: f64,
    /// Stress in the compression steel, Pa (0 for a singly reinforced design).
    pub fs_compression: f64,
    /// Strength reduction factor of the design.
    pub phi: f64,
    /// Neutral-axis depth and net tensile strain of the design (`None` without demand).
    pub c: f64,
    pub eps_t: Option<f64>,
    /// Compression steel was needed to keep the section tension-controlled.
    pub doubly: bool,
    /// The minimum of 9.6.1.2 (possibly capped by 9.6.1.3) set `as_required`.
    pub min_governs: bool,
    /// Why the section cannot be designed (too small), if so.
    pub failure: Option<String>,
}

/// Flexural reinforcement of a rectangular section of width `b` with the
/// tension steel at depth `d` and the compression steel at depth `d_prime`
/// (both measured from the compression face).
///
/// Method (ACI 318-19 22.2): rectangular stress block 0.85·f'c over
/// a = β1·c, εcu = 0.003. The section is designed tension-controlled, so
/// φ = 0.90 (Table 21.2.2) and the net tensile strain is at least εty + 0.003,
/// which also satisfies the 0.004 limit of 9.3.3.1.
///
/// * Singly reinforced while Mu ≤ φ·Mn,tc, where Mn,tc is the strength with
///   c at the tension-controlled limit c_tc = εcu·d/(εcu + εty + 0.003):
///   Mu/φ = 0.85·f'c·b·a·(d − a/2) → a = d − √(d² − 2·Mu/(φ·0.85·f'c·b)),
///   As = 0.85·f'c·b·a/fy.
/// * Otherwise doubly reinforced with c = c_tc: the excess
///   ΔMn = Mu/φ − Mn,tc is carried by a steel couple, the compression steel
///   working at f's = Es·εcu·(c − d')/c ≤ fy less the displaced concrete:
///   A's = ΔMn/((f's − 0.85·f'c)·(d − d')),
///   As = (0.85·f'c·b·a_tc + A's·(f's − 0.85·f'c))/fy.
/// * Minimum (9.6.1.2): As,min = max(0.25·√f'c, 1.4)/fy·b·d (MPa units);
///   with the 4/3 rule (9.6.1.3) the minimum need not exceed 4/3·As.
pub fn design_flexure(
    b: f64,
    d: f64,
    d_prime: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    four_thirds_rule: bool,
    rho_max: f64,
) -> FlexureDesign {
    design_flexure_traced(
        b,
        d,
        d_prime,
        mu,
        mat,
        four_thirds_rule,
        rho_max,
        &mut Rec::off(),
    )
}

/// [`design_flexure`] recording its steps in `tr`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn design_flexure_traced(
    b: f64,
    d: f64,
    d_prime: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    four_thirds_rule: bool,
    rho_max: f64,
    tr: &mut Rec,
) -> FlexureDesign {
    design_flexure_min_traced(b, b, d, d_prime, mu, mat, four_thirds_rule, rho_max, tr)
}

/// [`design_flexure_traced`] with the width `b_min` of As,min given
/// separately (9.6.1.2: the web, or min(bf, 2·bw) for a statically
/// determinate T-beam with the flange in tension).
#[allow(clippy::too_many_arguments)]
pub(crate) fn design_flexure_min_traced(
    b: f64,
    b_min: f64,
    d: f64,
    d_prime: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    four_thirds_rule: bool,
    rho_max: f64,
    tr: &mut Rec,
) -> FlexureDesign {
    let mu = mu.abs();
    let fc = mat.fc;
    let fy = mat.fy;
    let fc_mpa = fc / 1.0e6;
    let fy_mpa = fy / 1.0e6;
    let as_min = tr.value(
        aci!("9.6.1.2"),
        "Minimum flexural reinforcement (SI form, f'c and fy in MPa)",
        "As,min",
        "max(0.25·√{f'c}, 1.4)/{fy}·{b}·{d}",
        &[
            ("f'c", fc, U::Stress),
            ("fy", fy, U::Stress),
            ("b", b_min, U::Length),
            ("d", d, U::Length),
        ],
        (0.25 * fc_mpa.sqrt()).max(1.4) / fy_mpa * b_min * d,
        U::Area,
    );
    let mut out = FlexureDesign {
        mu,
        d,
        d_prime,
        as_strength: 0.0,
        as_min,
        as_required: 0.0,
        as_compression: 0.0,
        fs_compression: 0.0,
        phi: PHI_TENSION,
        c: 0.0,
        eps_t: None,
        doubly: false,
        min_governs: false,
        failure: None,
    };
    if mu <= 0.0 {
        tr.note(|| "no moment of this sign: no flexural steel is required for strength".into());
        return out;
    }
    let phi = PHI_TENSION;
    let eps_ty = mat.eps_ty();
    tr.note(|| {
        "the section is designed tension-controlled (εt ≥ εty + 0.003), so φ = 0.90 \
         (ACI 318-19 Table 21.2.2); stress block 0.85·f'c over a = β1·c, εcu = 0.003 (22.2.2)"
            .into()
    });
    let c_tc = tr.value(
        aci!("21.2.2"),
        "Neutral-axis depth at the tension-controlled limit",
        "c,tc",
        "{εcu}/({εcu} + {εty} + 0.003)·{d}",
        &[
            ("εcu", EPS_CU, U::Dimensionless),
            ("εty", eps_ty, U::Dimensionless),
            ("d", d, U::Length),
        ],
        EPS_CU / (EPS_CU + eps_ty + 0.003) * d,
        U::Length,
    );
    let a_tc = tr.value(
        aci!("22.2.2.4.1"),
        "Stress-block depth at the tension-controlled limit",
        "a,tc",
        "{β1}·{c,tc}",
        &[
            ("β1", mat.beta1, U::Dimensionless),
            ("c,tc", c_tc, U::Length),
        ],
        mat.beta1 * c_tc,
        U::Length,
    );
    let mn_tc = tr.value(
        aci!("22.2"),
        "Nominal moment of the concrete block at the tension-controlled limit",
        "Mn,tc",
        "0.85·{f'c}·{b}·{a,tc}·({d} − {a,tc}/2)",
        &[
            ("f'c", fc, U::Stress),
            ("b", b, U::Length),
            ("a,tc", a_tc, U::Length),
            ("d", d, U::Length),
        ],
        0.85 * fc * b * a_tc * (d - a_tc / 2.0),
        U::Moment,
    );
    let phi_mn_tc = tr.value(
        aci!("21.2.2"),
        "Largest moment of a singly reinforced tension-controlled section",
        "φMn,tc",
        "{φ}·{Mn,tc}",
        &[("φ", phi, U::Dimensionless), ("Mn,tc", mn_tc, U::Moment)],
        phi * mn_tc,
        U::Moment,
    );
    if mu <= phi_mn_tc {
        tr.note(|| "Mu ≤ φMn,tc: singly reinforced".into());
        let a = tr.value(
            aci!("22.2"),
            "Stress-block depth from Mu/φ = 0.85·f'c·b·a·(d − a/2)",
            "a",
            "{d} − √({d}² − 2·{Mu}/({φ}·0.85·{f'c}·{b}))",
            &[
                ("d", d, U::Length),
                ("Mu", mu, U::Moment),
                ("φ", phi, U::Dimensionless),
                ("f'c", fc, U::Stress),
                ("b", b, U::Length),
            ],
            d - (d * d - 2.0 * mu / (phi * 0.85 * fc * b)).sqrt(),
            U::Length,
        );
        out.as_strength = tr.value(
            aci!("22.2"),
            "Tension steel for strength (force equilibrium)",
            "As",
            "0.85·{f'c}·{b}·{a}/{fy}",
            &[
                ("f'c", fc, U::Stress),
                ("b", b, U::Length),
                ("a", a, U::Length),
                ("fy", fy, U::Stress),
            ],
            0.85 * fc * b * a / fy,
            U::Area,
        );
        out.c = tr.value(
            aci!("22.2.2.4.1"),
            "Neutral-axis depth",
            "c",
            "{a}/{β1}",
            &[("a", a, U::Length), ("β1", mat.beta1, U::Dimensionless)],
            a / mat.beta1,
            U::Length,
        );
        out.eps_t = Some(tr.value(
            aci!("22.2.1.2"),
            "Net tensile strain in the tension steel",
            "εt",
            "{εcu}·({d} − {c})/{c}",
            &[
                ("εcu", EPS_CU, U::Dimensionless),
                ("d", d, U::Length),
                ("c", out.c, U::Length),
            ],
            EPS_CU * (d - out.c) / out.c,
            U::Dimensionless,
        ));
    } else {
        tr.note(|| {
            "Mu > φMn,tc: doubly reinforced with c = c,tc; the excess moment is carried by \
             a couple of compression and additional tension steel"
                .into()
        });
        out.doubly = true;
        out.c = c_tc;
        out.eps_t = Some(tr.value(
            aci!("21.2.2"),
            "Net tensile strain at c = c,tc",
            "εt",
            "{εty} + 0.003",
            &[("εty", eps_ty, U::Dimensionless)],
            eps_ty + 0.003,
            U::Dimensionless,
        ));
        let fs_c = tr.value(
            aci!("22.2.1.2"),
            "Compression steel stress (strain compatibility, at most fy)",
            "f's",
            "min({Es}·{εcu}·({c,tc} − {d'})/{c,tc}, {fy})",
            &[
                ("Es", ES, U::Stress),
                ("εcu", EPS_CU, U::Dimensionless),
                ("c,tc", c_tc, U::Length),
                ("d'", d_prime, U::Length),
                ("fy", fy, U::Stress),
            ],
            (ES * EPS_CU * (c_tc - d_prime) / c_tc).min(fy),
            U::Stress,
        );
        let net = tr.value(
            aci!("22.2"),
            "Compression steel stress less the displaced concrete",
            "f's,net",
            "{f's} − 0.85·{f'c}",
            &[("f's", fs_c, U::Stress), ("f'c", fc, U::Stress)],
            fs_c - 0.85 * fc,
            U::Stress,
        );
        let effective = tr.check(
            aci!("22.2"),
            "Compression steel is effective",
            "f's,net",
            net,
            Comparison::Greater,
            0.0,
        );
        let inside = tr.check(
            aci!("22.2"),
            "Compression steel lies above the tension steel",
            "d'",
            d_prime,
            Comparison::Less,
            d,
        );
        let _ = (effective, inside);
        if !(net > 0.0) || d_prime >= d {
            out.failure = Some(format!(
                "compression steel at d' = {:.0} mm is ineffective (c = {:.0} mm); \
                 section too small for Mu = {:.1} kN·m",
                d_prime * 1e3,
                c_tc * 1e3,
                mu / 1e3
            ));
            out.as_strength = tr.value(
                aci!("22.2"),
                "Tension steel balancing the concrete block only",
                "As",
                "0.85·{f'c}·{b}·{a,tc}/{fy}",
                &[
                    ("f'c", fc, U::Stress),
                    ("b", b, U::Length),
                    ("a,tc", a_tc, U::Length),
                    ("fy", fy, U::Stress),
                ],
                0.85 * fc * b * a_tc / fy,
                U::Area,
            );
        } else {
            let dmn = tr.value(
                aci!("22.2"),
                "Moment carried by the steel couple",
                "ΔMn",
                "{Mu}/{φ} − {Mn,tc}",
                &[
                    ("Mu", mu, U::Moment),
                    ("φ", phi, U::Dimensionless),
                    ("Mn,tc", mn_tc, U::Moment),
                ],
                mu / phi - mn_tc,
                U::Moment,
            );
            out.as_compression = tr.value(
                aci!("22.2"),
                "Compression steel",
                "A's",
                "{ΔMn}/({f's,net}·({d} − {d'}))",
                &[
                    ("ΔMn", dmn, U::Moment),
                    ("f's,net", net, U::Stress),
                    ("d", d, U::Length),
                    ("d'", d_prime, U::Length),
                ],
                dmn / (net * (d - d_prime)),
                U::Area,
            );
            out.fs_compression = fs_c;
            out.as_strength = tr.value(
                aci!("22.2"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "(0.85·{f'c}·{b}·{a,tc} + {A's}·{f's,net})/{fy}",
                &[
                    ("f'c", fc, U::Stress),
                    ("b", b, U::Length),
                    ("a,tc", a_tc, U::Length),
                    ("A's", out.as_compression, U::Area),
                    ("f's,net", net, U::Stress),
                    ("fy", fy, U::Stress),
                ],
                (0.85 * fc * b * a_tc + out.as_compression * net) / fy,
                U::Area,
            );
        }
    }
    if let Some(eps_t) = out.eps_t {
        // The design is tension-controlled by construction; at the exact
        // limit the quadratic may land a rounding error below it.
        let limit = eps_ty + 0.003;
        let shown = if (eps_t - limit).abs() <= 1e-12 {
            eps_t.max(limit)
        } else {
            eps_t
        };
        tr.check(
            aci!("21.2.2"),
            "Tension-controlled section (εt ≥ εty + 0.003)",
            "εt",
            shown,
            Comparison::GreaterOrEqual,
            limit,
        );
        tr.value(
            aci!("Table 21.2.2"),
            "Strength reduction factor (tension-controlled branch)",
            "φ",
            "{φ}",
            &[("φ", out.phi, U::Dimensionless)],
            out.phi,
            U::Dimensionless,
        );
    }
    let floor = if four_thirds_rule {
        tr.value(
            aci!("9.6.1.3"),
            "Minimum steel, need not exceed 4/3 of the steel required by analysis",
            "As,floor",
            "min({As,min}, 4/3·{As})",
            &[
                ("As,min", as_min, U::Area),
                ("As", out.as_strength, U::Area),
            ],
            as_min.min(4.0 / 3.0 * out.as_strength),
            U::Area,
        )
    } else {
        tr.note(|| "the 4/3 option of 9.6.1.3 is not used: As,min applies in full".into());
        as_min
    };
    out.min_governs = floor > out.as_strength;
    out.as_required = tr.value(
        aci!("9.6.1"),
        "Tension steel to provide",
        "As,req",
        "max({As}, {As,floor})",
        &[
            ("As", out.as_strength, U::Area),
            ("As,floor", floor, U::Area),
        ],
        out.as_strength.max(floor),
        U::Area,
    );
    if out.min_governs {
        tr.note(|| "the minimum steel governs".into());
    }
    let as_max = tr.value(
        "Keystone design setting (practical limit, not a code clause)",
        "Largest accepted tension steel",
        "As,max",
        "{ρmax}·{b}·{d}",
        &[
            ("ρmax", rho_max, U::Dimensionless),
            ("b", b, U::Length),
            ("d", d, U::Length),
        ],
        rho_max * b * d,
        U::Area,
    );
    tr.check(
        "Keystone design setting (practical limit, not a code clause)",
        "Required steel within the largest accepted ratio",
        "As,req",
        out.as_required,
        Comparison::LessOrEqual,
        as_max,
    );
    if out.failure.is_none() && out.as_required > rho_max * b * d {
        out.failure = Some(format!(
            "required tension steel ratio {:.2} % exceeds the {:.2} % limit; section too small",
            100.0 * out.as_required / (b * d),
            100.0 * rho_max
        ));
    }
    out
}

/// Flexural reinforcement of a T- or L-beam with the flange in compression:
/// web width `bw`, effective flange width `be` and flange thickness `hf`
/// (ACI 318-19 6.3.2), tension steel at depth `d`, compression steel at `d_prime`.
///
/// Method (22.2, the flange-and-web split of the compression zone):
/// * stress block 0.85·f'c over the part of the section within a = β1·c;
///   tension-controlled design (φ = 0.90), c ≤ c,tc as for rectangles;
/// * a ≤ hf while Mu ≤ φ·0.85·f'c·be·hf·(d − hf/2): a rectangle of width be;
/// * otherwise the overhangs carry Cf = 0.85·f'c·(be − bw)·hf at d − hf/2 and
///   the web the rest: Mnw = Mu/φ − Cf·(d − hf/2),
///   a = d − √(d² − 2·Mnw/(0.85·f'c·bw)), As = (Cf + 0.85·f'c·bw·a)/fy;
/// * beyond φMn,tc (block of depth a,tc) compression steel as for rectangles;
/// * As,min (9.6.1.2) with the web width bw.
#[allow(clippy::too_many_arguments)]
pub fn design_flexure_tee(
    bw: f64,
    flange: CompressionFlange,
    d: f64,
    d_prime: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    four_thirds_rule: bool,
    rho_max: f64,
) -> FlexureDesign {
    design_flexure_tee_traced(bw, flange, d, d_prime, mu, mat, four_thirds_rule, rho_max, &mut Rec::off())
}

/// [`design_flexure_tee`] recording its steps in `tr`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn design_flexure_tee_traced(
    bw: f64,
    flange: CompressionFlange,
    d: f64,
    d_prime: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    four_thirds_rule: bool,
    rho_max: f64,
    tr: &mut Rec,
) -> FlexureDesign {
    let mu = mu.abs();
    let (fc, fy) = (mat.fc, mat.fy);
    let (be, hf) = (flange.width, flange.thickness);
    let as_min = tr.value(
        aci!("9.6.1.2"),
        "Minimum flexural reinforcement with the web width (SI form, f'c and fy in MPa)",
        "As,min",
        "max(0.25·√{f'c}, 1.4)/{fy}·{bw}·{d}",
        &[("f'c", fc, U::Stress), ("fy", fy, U::Stress), ("bw", bw, U::Length), ("d", d, U::Length)],
        (0.25 * (fc / 1.0e6).sqrt()).max(1.4) / (fy / 1.0e6) * bw * d,
        U::Area,
    );
    let mut out = FlexureDesign {
        mu,
        d,
        d_prime,
        as_strength: 0.0,
        as_min,
        as_required: 0.0,
        as_compression: 0.0,
        fs_compression: 0.0,
        phi: PHI_TENSION,
        c: 0.0,
        eps_t: None,
        doubly: false,
        min_governs: false,
        failure: None,
    };
    if mu <= 0.0 {
        tr.note(|| "no moment of this sign: no flexural steel is required for strength".into());
        return out;
    }
    let phi = PHI_TENSION;
    let eps_ty = mat.eps_ty();
    tr.note(|| {
        "flange in compression: the section is designed tension-controlled (εt ≥ εty + 0.003, φ = 0.90, \
         Table 21.2.2); stress block 0.85·f'c over the part of the T within a = β1·c (22.2.2)"
            .into()
    });
    let c_tc = tr.value(
        aci!("21.2.2"),
        "Neutral-axis depth at the tension-controlled limit",
        "c,tc",
        "{εcu}/({εcu} + {εty} + 0.003)·{d}",
        &[("εcu", EPS_CU, U::Dimensionless), ("εty", eps_ty, U::Dimensionless), ("d", d, U::Length)],
        EPS_CU / (EPS_CU + eps_ty + 0.003) * d,
        U::Length,
    );
    let a_tc = tr.value(
        aci!("22.2.2.4.1"),
        "Stress-block depth at the tension-controlled limit",
        "a,tc",
        "{β1}·{c,tc}",
        &[("β1", mat.beta1, U::Dimensionless), ("c,tc", c_tc, U::Length)],
        mat.beta1 * c_tc,
        U::Length,
    );
    // Force of the overhangs when the block reaches below the flange.
    let cf = 0.85 * fc * (be - bw) * hf;
    let (c_block_tc, mn_tc) = if a_tc <= hf {
        let c = 0.85 * fc * be * a_tc;
        let m = tr.value(
            aci!("22.2"),
            "Nominal moment of the block at the tension-controlled limit (a,tc ≤ hf)",
            "Mn,tc",
            "0.85·{f'c}·{be}·{a,tc}·({d} − {a,tc}/2)",
            &[("f'c", fc, U::Stress), ("be", be, U::Length), ("a,tc", a_tc, U::Length), ("d", d, U::Length)],
            c * (d - a_tc / 2.0),
            U::Moment,
        );
        (c, m)
    } else {
        let cw = 0.85 * fc * bw * a_tc;
        let m = tr.value(
            aci!("22.2"),
            "Nominal moment of the block at the tension-controlled limit (a,tc > hf)",
            "Mn,tc",
            "0.85·{f'c}·({be} − {bw})·{hf}·({d} − {hf}/2) + 0.85·{f'c}·{bw}·{a,tc}·({d} − {a,tc}/2)",
            &[
                ("f'c", fc, U::Stress),
                ("be", be, U::Length),
                ("bw", bw, U::Length),
                ("hf", hf, U::Length),
                ("d", d, U::Length),
                ("a,tc", a_tc, U::Length),
            ],
            cf * (d - hf / 2.0) + cw * (d - a_tc / 2.0),
            U::Moment,
        );
        (cf + cw, m)
    };
    let phi_mn_tc = tr.value(
        aci!("21.2.2"),
        "Largest moment of a singly reinforced tension-controlled section",
        "φMn,tc",
        "{φ}·{Mn,tc}",
        &[("φ", phi, U::Dimensionless), ("Mn,tc", mn_tc, U::Moment)],
        phi * mn_tc,
        U::Moment,
    );
    if mu <= phi_mn_tc {
        let phi_mnf = tr.value(
            aci!("22.2"),
            "Moment with the whole flange compressed (a = hf)",
            "φMn,f",
            "{φ}·0.85·{f'c}·{be}·{hf}·({d} − {hf}/2)",
            &[("φ", phi, U::Dimensionless), ("f'c", fc, U::Stress), ("be", be, U::Length), ("hf", hf, U::Length), ("d", d, U::Length)],
            phi * 0.85 * fc * be * hf * (d - hf / 2.0),
            U::Moment,
        );
        let a = if mu <= phi_mnf {
            tr.note(|| "Mu ≤ φMn,f: a ≤ hf, the section acts as a rectangle of width be".into());
            let a = tr.value(
                aci!("22.2"),
                "Stress-block depth from Mu/φ = 0.85·f'c·be·a·(d − a/2)",
                "a",
                "{d} − √({d}² − 2·{Mu}/({φ}·0.85·{f'c}·{be}))",
                &[("d", d, U::Length), ("Mu", mu, U::Moment), ("φ", phi, U::Dimensionless), ("f'c", fc, U::Stress), ("be", be, U::Length)],
                d - (d * d - 2.0 * mu / (phi * 0.85 * fc * be)).sqrt(),
                U::Length,
            );
            out.as_strength = tr.value(
                aci!("22.2"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "0.85·{f'c}·{be}·{a}/{fy}",
                &[("f'c", fc, U::Stress), ("be", be, U::Length), ("a", a, U::Length), ("fy", fy, U::Stress)],
                0.85 * fc * be * a / fy,
                U::Area,
            );
            a
        } else {
            tr.note(|| "Mu > φMn,f: a > hf, T-section behaviour (overhangs and web)".into());
            let cf = tr.value(
                aci!("22.2"),
                "Compression force of the flange overhangs",
                "Cf",
                "0.85·{f'c}·({be} − {bw})·{hf}",
                &[("f'c", fc, U::Stress), ("be", be, U::Length), ("bw", bw, U::Length), ("hf", hf, U::Length)],
                cf,
                U::Force,
            );
            let mnw = tr.value(
                aci!("22.2"),
                "Nominal moment left for the web",
                "Mnw",
                "{Mu}/{φ} − {Cf}·({d} − {hf}/2)",
                &[("Mu", mu, U::Moment), ("φ", phi, U::Dimensionless), ("Cf", cf, U::Force), ("d", d, U::Length), ("hf", hf, U::Length)],
                mu / phi - cf * (d - hf / 2.0),
                U::Moment,
            );
            let a = tr.value(
                aci!("22.2"),
                "Stress-block depth from Mnw = 0.85·f'c·bw·a·(d − a/2)",
                "a",
                "{d} − √({d}² − 2·{Mnw}/(0.85·{f'c}·{bw}))",
                &[("d", d, U::Length), ("Mnw", mnw, U::Moment), ("f'c", fc, U::Stress), ("bw", bw, U::Length)],
                d - (d * d - 2.0 * mnw / (0.85 * fc * bw)).sqrt(),
                U::Length,
            );
            out.as_strength = tr.value(
                aci!("22.2"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "({Cf} + 0.85·{f'c}·{bw}·{a})/{fy}",
                &[("Cf", cf, U::Force), ("f'c", fc, U::Stress), ("bw", bw, U::Length), ("a", a, U::Length), ("fy", fy, U::Stress)],
                (cf + 0.85 * fc * bw * a) / fy,
                U::Area,
            );
            a
        };
        out.c = tr.value(aci!("22.2.2.4.1"), "Neutral-axis depth", "c", "{a}/{β1}", &[("a", a, U::Length), ("β1", mat.beta1, U::Dimensionless)], a / mat.beta1, U::Length);
        out.eps_t = Some(tr.value(
            aci!("22.2.1.2"),
            "Net tensile strain in the tension steel",
            "εt",
            "{εcu}·({d} − {c})/{c}",
            &[("εcu", EPS_CU, U::Dimensionless), ("d", d, U::Length), ("c", out.c, U::Length)],
            EPS_CU * (d - out.c) / out.c,
            U::Dimensionless,
        ));
    } else {
        tr.note(|| "Mu > φMn,tc: doubly reinforced with c = c,tc; the excess moment is carried by a steel couple".into());
        out.doubly = true;
        out.c = c_tc;
        out.eps_t = Some(tr.value(aci!("21.2.2"), "Net tensile strain at c = c,tc", "εt", "{εty} + 0.003", &[("εty", eps_ty, U::Dimensionless)], eps_ty + 0.003, U::Dimensionless));
        let fs_c = tr.value(
            aci!("22.2.1.2"),
            "Compression steel stress (strain compatibility, at most fy)",
            "f's",
            "min({Es}·{εcu}·({c,tc} − {d'})/{c,tc}, {fy})",
            &[("Es", ES, U::Stress), ("εcu", EPS_CU, U::Dimensionless), ("c,tc", c_tc, U::Length), ("d'", d_prime, U::Length), ("fy", fy, U::Stress)],
            (ES * EPS_CU * (c_tc - d_prime) / c_tc).min(fy),
            U::Stress,
        );
        let net = tr.value(aci!("22.2"), "Compression steel stress less the displaced concrete", "f's,net", "{f's} − 0.85·{f'c}", &[("f's", fs_c, U::Stress), ("f'c", fc, U::Stress)], fs_c - 0.85 * fc, U::Stress);
        tr.check(aci!("22.2"), "Compression steel is effective", "f's,net", net, Comparison::Greater, 0.0);
        tr.check(aci!("22.2"), "Compression steel lies above the tension steel", "d'", d_prime, Comparison::Less, d);
        let block = tr.given(aci!("22.2"), "Compression force of the block at c,tc", "Cc,tc", c_block_tc, U::Force);
        if !(net > 0.0) || d_prime >= d {
            out.failure = Some(format!(
                "compression steel at d' = {:.0} mm is ineffective (c = {:.0} mm); section too small for Mu = {:.1} kN·m",
                d_prime * 1e3,
                c_tc * 1e3,
                mu / 1e3
            ));
            out.as_strength = tr.value(aci!("22.2"), "Tension steel balancing the concrete block only", "As", "{Cc,tc}/{fy}", &[("Cc,tc", block, U::Force), ("fy", fy, U::Stress)], block / fy, U::Area);
        } else {
            let dmn = tr.value(aci!("22.2"), "Moment carried by the steel couple", "ΔMn", "{Mu}/{φ} − {Mn,tc}", &[("Mu", mu, U::Moment), ("φ", phi, U::Dimensionless), ("Mn,tc", mn_tc, U::Moment)], mu / phi - mn_tc, U::Moment);
            out.as_compression = tr.value(
                aci!("22.2"),
                "Compression steel",
                "A's",
                "{ΔMn}/({f's,net}·({d} − {d'}))",
                &[("ΔMn", dmn, U::Moment), ("f's,net", net, U::Stress), ("d", d, U::Length), ("d'", d_prime, U::Length)],
                dmn / (net * (d - d_prime)),
                U::Area,
            );
            out.fs_compression = fs_c;
            out.as_strength = tr.value(
                aci!("22.2"),
                "Tension steel for strength (force equilibrium)",
                "As",
                "({Cc,tc} + {A's}·{f's,net})/{fy}",
                &[("Cc,tc", block, U::Force), ("A's", out.as_compression, U::Area), ("f's,net", net, U::Stress), ("fy", fy, U::Stress)],
                (block + out.as_compression * net) / fy,
                U::Area,
            );
        }
    }
    if let Some(eps_t) = out.eps_t {
        let limit = eps_ty + 0.003;
        let shown = if (eps_t - limit).abs() <= 1e-12 { eps_t.max(limit) } else { eps_t };
        tr.check(aci!("21.2.2"), "Tension-controlled section (εt ≥ εty + 0.003)", "εt", shown, Comparison::GreaterOrEqual, limit);
    }
    let floor = if four_thirds_rule {
        tr.value(
            aci!("9.6.1.3"),
            "Minimum steel, need not exceed 4/3 of the steel required by analysis",
            "As,floor",
            "min({As,min}, 4/3·{As})",
            &[("As,min", as_min, U::Area), ("As", out.as_strength, U::Area)],
            as_min.min(4.0 / 3.0 * out.as_strength),
            U::Area,
        )
    } else {
        tr.note(|| "the 4/3 option of 9.6.1.3 is not used: As,min applies in full".into());
        as_min
    };
    out.min_governs = floor > out.as_strength;
    out.as_required = tr.value(aci!("9.6.1"), "Tension steel to provide", "As,req", "max({As}, {As,floor})", &[("As", out.as_strength, U::Area), ("As,floor", floor, U::Area)], out.as_strength.max(floor), U::Area);
    if out.min_governs {
        tr.note(|| "the minimum steel governs".into());
    }
    let as_max = tr.value(
        "Keystone design setting (practical limit, not a code clause)",
        "Largest accepted tension steel (on the web)",
        "As,max",
        "{ρmax}·{bw}·{d}",
        &[("ρmax", rho_max, U::Dimensionless), ("bw", bw, U::Length), ("d", d, U::Length)],
        rho_max * bw * d,
        U::Area,
    );
    tr.check("Keystone design setting (practical limit, not a code clause)", "Required steel within the largest accepted ratio", "As,req", out.as_required, Comparison::LessOrEqual, as_max);
    if out.failure.is_none() && out.as_required > as_max {
        out.failure = Some(format!(
            "required tension steel ratio {:.2} % of bw·d exceeds the {:.2} % limit; section too small",
            100.0 * out.as_required / (bw * d),
            100.0 * rho_max
        ));
    }
    out
}

/// Nominal flexural strength of a given rectangular section.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FlexuralCapacity {
    pub c: f64,
    pub a: f64,
    /// Net tensile strain in the tension steel.
    pub eps_t: f64,
    /// Stress in the tension steel (tension positive) and the compression steel
    /// (compression positive), Pa.
    pub fs: f64,
    pub fs_compression: f64,
    pub mn: f64,
    pub phi: f64,
    pub phi_mn: f64,
}

/// Strength of a rectangular section b × h with tension steel `as_t` at
/// depth `d` and compression steel `as_c` at `d_prime`, by strain
/// compatibility (22.2): the neutral axis is found by bisection on force
/// equilibrium, steel is elastic–perfectly plastic, compression steel inside
/// the stress block displaces 0.85·f'c, φ follows the net tensile strain
/// (Table 21.2.2, "other" transverse reinforcement).
#[allow(clippy::too_many_arguments)]
pub fn rect_flexural_strength(
    b: f64,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    mat: &ConcreteMaterial,
) -> FlexuralCapacity {
    flexural_strength(b, None, h, d, as_t, d_prime, as_c, mat)
}

/// A flange at the compression face of a T- or L-beam (ACI 318-19 6.3.2):
/// the effective width (web included) and the flange thickness, m.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CompressionFlange {
    pub width: f64,
    pub thickness: f64,
}

impl CompressionFlange {
    /// Area of the compression zone of depth `a` below the flanged face and
    /// the distance of its centroid from that face, for a web of width `bw`.
    pub fn zone(&self, bw: f64, a: f64) -> (f64, f64) {
        let hf = self.thickness;
        if a <= hf {
            (self.width * a, a / 2.0)
        } else {
            let (af, aw) = (self.width * hf, bw * (a - hf));
            (af + aw, (af * hf / 2.0 + aw * (hf + (a - hf) / 2.0)) / (af + aw))
        }
    }
}

/// [`rect_flexural_strength`] of a T- or L-section: web `b`, the flange
/// (if any) at the compression face. The stress block 0.85·f'c acts on the
/// part of the section within a = β1·c of the compression face (22.2.2.4.1).
#[allow(clippy::too_many_arguments)]
pub fn flexural_strength(
    b: f64,
    flange: Option<CompressionFlange>,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    mat: &ConcreteMaterial,
) -> FlexuralCapacity {
    let fy = mat.fy;
    let steel = |eps: f64| (ES * eps).clamp(-fy, fy);
    // Compression force of the block of depth a and its centroid from the face.
    let block = |a: f64| match flange {
        None => (0.85 * mat.fc * a * b, a / 2.0),
        Some(fl) => {
            let (area, y) = fl.zone(b, a);
            (0.85 * mat.fc * area, y)
        }
    };
    let state = |c: f64| {
        let a = (mat.beta1 * c).min(h);
        let cc = block(a).0;
        let eps_c = EPS_CU * (c - d_prime) / c;
        let displaced = if d_prime <= a { 0.85 * mat.fc } else { 0.0 };
        let fs_c = steel(eps_c);
        let eps_t = EPS_CU * (d - c) / c;
        let fs = steel(eps_t);
        let net = cc + as_c * (fs_c - displaced) - as_t * fs;
        (a, cc, fs_c, displaced, eps_t, fs, net)
    };
    let (mut lo, mut hi) = (1.0e-9 * h, 10.0 * h);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if state(mid).6 > 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let c = 0.5 * (lo + hi);
    let (a, cc, fs_c, displaced, eps_t, fs, _) = state(c);
    // Moments about the tension steel.
    let arm = match flange {
        None => d - a / 2.0,
        Some(_) => d - block(a).1,
    };
    let mn = cc * arm + as_c * (fs_c - displaced) * (d - d_prime);
    let phi = phi_from_strain(eps_t, mat.eps_ty(), Confinement::Tied);
    FlexuralCapacity {
        c,
        a,
        eps_t,
        fs,
        fs_compression: fs_c,
        mn,
        phi,
        phi_mn: phi * mn,
    }
}

/// Shear reinforcement for one shear demand.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShearDesign {
    /// |Vu|, N, and the axial force Nu (compression positive), N.
    pub vu: f64,
    pub nu: f64,
    pub bw: f64,
    pub d: f64,
    /// Concrete contribution Vc, N (22.5.5.1 (a)).
    pub vc: f64,
    /// Steel contribution needed, Vs = Vu/φ − Vc ≥ 0, N.
    pub vs: f64,
    /// Av/s for strength, the minimum Av,min/s (9.6.3.4), and the value to
    /// provide, m²/m.
    pub av_s_strength: f64,
    pub av_s_min: f64,
    pub av_s_required: f64,
    /// Vu exceeds φ·0.083·λ·√f'c·bw·d, so Av,min is required (9.6.3.1).
    pub min_required: bool,
    /// Maximum stirrup spacing (9.7.6.2.2), m.
    pub s_max: f64,
    /// Upper limit φ(Vc + 0.66·√f'c·bw·d) on Vu (22.5.1.2), N.
    pub phi_vn_max: f64,
    pub failure: Option<String>,
}

/// Shear design of a section with web width `bw` and effective depth `d`.
///
/// Vc uses the expression of ACI 318-19 Table 22.5.5.1 (a), which does not
/// depend on ρw or on the member size:
/// Vc = (0.17·λ·√f'c + Nu/(6·Ag))·bw·d, with Nu/(6Ag) ≤ 0.05·f'c,
/// 0 ≤ Vc ≤ 0.42·λ·√f'c·bw·d (√f'c ≤ 8.3 MPa). That expression is valid
/// when at least Av,min is provided; it is used throughout, and Av,min is
/// provided wherever 9.6.3.1 requires it (Vu > φ·0.083·λ·√f'c·bw·d). Below
/// that threshold no shear reinforcement is reported; the size-effect
/// expression (c) is not evaluated.
///
/// Required steel: Av/s = (Vu/φ − Vc)/(fyt·d) with φ = 0.75 and
/// fyt ≤ 420 MPa (20.2.2.4).
pub fn design_shear(
    vu: f64,
    nu: f64,
    ag: f64,
    bw: f64,
    d: f64,
    mat: &ConcreteMaterial,
) -> ShearDesign {
    design_shear_traced(vu, nu, ag, bw, d, mat, &mut Rec::off())
}

/// [`design_shear`] recording its steps in `tr`.
pub(crate) fn design_shear_traced(
    vu: f64,
    nu: f64,
    ag: f64,
    bw: f64,
    d: f64,
    mat: &ConcreteMaterial,
    tr: &mut Rec,
) -> ShearDesign {
    let vu = vu.abs();
    let lambda = mat.lambda;
    let sqrt_fc = tr.value(
        aci!("22.5.3.1"),
        "√f'c for shear (SI form, in MPa), at most 8.3 MPa",
        "√f'c",
        "min(√{f'c}, 8.3 MPa)",
        &[("f'c", mat.fc, U::Stress)],
        mat.sqrt_fc_mpa_shear() * 1.0e6, // Pa
        U::Stress,
    );
    let fyt = tr.value(
        aci!("20.2.2.4"),
        "Transverse yield strength for shear, at most 420 MPa",
        "fyt",
        "min({fyt}, 420 MPa)",
        &[("fyt", mat.fyt, U::Stress)],
        mat.fyt_shear(),
        U::Stress,
    );
    let axial = tr.value(
        aci!("Table 22.5.5.1"),
        "Axial term, at most 0.05·f'c",
        "Nu/6Ag",
        "min({Nu}/(6·{Ag}), 0.05·{f'c})",
        &[
            ("Nu", nu, U::Force),
            ("Ag", ag, U::Area),
            ("f'c", mat.fc, U::Stress),
        ],
        (nu / (6.0 * ag)).min(0.05 * mat.fc),
        U::Stress,
    );
    tr.note(|| {
        "Vc by ACI 318-19 Table 22.5.5.1 (a), valid with at least Av,min; the size-effect \
         expression (c) is not used"
            .into()
    });
    let vc_raw = tr.value(
        aci!("Table 22.5.5.1 (a)"),
        "Concrete shear strength, expression (a)",
        "Vc,a",
        "(0.17·{λ}·{√f'c} + {Nu/6Ag})·{bw}·{d}",
        &[
            ("λ", lambda, U::Dimensionless),
            ("√f'c", sqrt_fc, U::Stress),
            ("Nu/6Ag", axial, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        (0.17 * lambda * sqrt_fc + axial) * bw * d,
        U::Force,
    );
    let vc_upper = tr.value(
        aci!("22.5.5.1.1"),
        "Upper limit on Vc",
        "Vc,max",
        "0.42·{λ}·{√f'c}·{bw}·{d}",
        &[
            ("λ", lambda, U::Dimensionless),
            ("√f'c", sqrt_fc, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        0.42 * lambda * sqrt_fc * bw * d,
        U::Force,
    );
    let vc = tr.value(
        aci!("22.5.5.1"),
        "Concrete shear strength, 0 ≤ Vc ≤ Vc,max",
        "Vc",
        "min(max({Vc,a}, 0), {Vc,max})",
        &[("Vc,a", vc_raw, U::Force), ("Vc,max", vc_upper, U::Force)],
        vc_raw.max(0.0).min(vc_upper),
        U::Force,
    );
    let phi = PHI_SHEAR;
    tr.value(
        aci!("21.2.1"),
        "Design concrete shear strength",
        "φVc",
        "{φ}·{Vc}",
        &[("φ", phi, U::Dimensionless), ("Vc", vc, U::Force)],
        phi * vc,
        U::Force,
    );
    let vs = tr.value(
        aci!("22.5.1.1"),
        "Shear to be carried by stirrups",
        "Vs",
        "max({Vu}/{φ} − {Vc}, 0)",
        &[
            ("Vu", vu, U::Force),
            ("φ", phi, U::Dimensionless),
            ("Vc", vc, U::Force),
        ],
        (vu / phi - vc).max(0.0),
        U::Force,
    );
    let av_s_strength = tr.value(
        aci!("22.5.8.5.3"),
        "Shear reinforcement for strength (vertical legs)",
        "Av/s",
        "{Vs}/({fyt}·{d})",
        &[
            ("Vs", vs, U::Force),
            ("fyt", fyt, U::Stress),
            ("d", d, U::Length),
        ],
        vs / (fyt * d),
        U::AreaPerLength,
    );
    let av_s_min = tr.value(
        aci!("9.6.3.4"),
        "Minimum shear reinforcement (SI form)",
        "Av,min/s",
        "max(0.062·{√f'c}, 0.35 MPa)·{bw}/{fyt}",
        &[
            ("√f'c", sqrt_fc, U::Stress),
            ("bw", bw, U::Length),
            ("fyt", fyt, U::Stress),
        ],
        (0.062 * sqrt_fc).max(0.35e6) * bw / fyt,
        U::AreaPerLength,
    );
    let v_threshold = tr.value(
        aci!("9.6.3.1"),
        "Shear above which Av,min is required",
        "Vu,min",
        "{φ}·0.083·{λ}·{√f'c}·{bw}·{d}",
        &[
            ("φ", phi, U::Dimensionless),
            ("λ", lambda, U::Dimensionless),
            ("√f'c", sqrt_fc, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        phi * 0.083 * lambda * sqrt_fc * bw * d,
        U::Force,
    );
    let min_required = vu > v_threshold;
    let av_s_required = if min_required {
        tr.note(|| "Vu > Vu,min: at least Av,min is provided (9.6.3.1)".into());
        tr.value(
            aci!("9.6.3"),
            "Shear reinforcement to provide",
            "Av/s,req",
            "max({Av/s}, {Av,min/s})",
            &[
                ("Av/s", av_s_strength, U::AreaPerLength),
                ("Av,min/s", av_s_min, U::AreaPerLength),
            ],
            av_s_strength.max(av_s_min),
            U::AreaPerLength,
        )
    } else {
        tr.note(|| "Vu ≤ Vu,min: Av,min is not required (9.6.3.1)".into());
        tr.value(
            aci!("9.6.3.1"),
            "Shear reinforcement to provide",
            "Av/s,req",
            "{Av/s}",
            &[("Av/s", av_s_strength, U::AreaPerLength)],
            av_s_strength,
            U::AreaPerLength,
        )
    };
    let vs_limit = tr.value(
        aci!("9.7.6.2.2"),
        "Stirrup force above which the spacing limits are halved",
        "Vs,lim",
        "0.33·{√f'c}·{bw}·{d}",
        &[
            ("√f'c", sqrt_fc, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        0.33 * sqrt_fc * bw * d,
        U::Force,
    );
    let s_max = if vs <= vs_limit {
        tr.value(
            aci!("9.7.6.2.2"),
            "Maximum stirrup spacing (Vs ≤ Vs,lim)",
            "s,max",
            "min({d}/2, 600 mm)",
            &[("d", d, U::Length)],
            (d / 2.0).min(0.6),
            U::Length,
        )
    } else {
        tr.value(
            aci!("9.7.6.2.2"),
            "Maximum stirrup spacing (Vs > Vs,lim)",
            "s,max",
            "min({d}/4, 300 mm)",
            &[("d", d, U::Length)],
            (d / 4.0).min(0.3),
            U::Length,
        )
    };
    let phi_vn_max = tr.value(
        aci!("22.5.1.2"),
        "Largest design shear of the section",
        "φVn,max",
        "{φ}·({Vc} + 0.66·{√f'c}·{bw}·{d})",
        &[
            ("φ", phi, U::Dimensionless),
            ("Vc", vc, U::Force),
            ("√f'c", sqrt_fc, U::Stress),
            ("bw", bw, U::Length),
            ("d", d, U::Length),
        ],
        phi * (vc + 0.66 * sqrt_fc * bw * d),
        U::Force,
    );
    tr.check(
        aci!("22.5.1.2"),
        "Cross-section limit for shear",
        "Vu",
        vu,
        Comparison::LessOrEqual,
        phi_vn_max,
    );
    let failure = (vu > phi_vn_max).then(|| {
        format!(
            "Vu = {:.1} kN exceeds φ(Vc + 0.66√f'c·bw·d) = {:.1} kN (22.5.1.2); section too small",
            vu / 1e3,
            phi_vn_max / 1e3
        )
    });
    ShearDesign {
        vu,
        nu,
        bw,
        d,
        vc,
        vs,
        av_s_strength,
        av_s_min,
        av_s_required,
        min_required,
        s_max,
        phi_vn_max,
        failure,
    }
}

/// Cracking-torsion threshold of a solid section (ACI 318-19 22.7.4.1 (a)
/// and (b)): Tth = 0.083·λ·√f'c·(Acp²/pcp)·√(1 + Nu/(0.33·Ag·λ·√f'c)),
/// Nu compression positive. Returns the nominal value; torsion may be
/// neglected when Tu < φ·Tth.
pub fn torsion_threshold(acp: f64, pcp: f64, nu: f64, ag: f64, mat: &ConcreteMaterial) -> f64 {
    torsion_threshold_traced(acp, pcp, nu, ag, mat, &mut Rec::off())
}

/// [`torsion_threshold`] recording its steps in `tr`.
pub(crate) fn torsion_threshold_traced(
    acp: f64,
    pcp: f64,
    nu: f64,
    ag: f64,
    mat: &ConcreteMaterial,
    tr: &mut Rec,
) -> f64 {
    let sqrt_fc = mat.sqrt_fc_mpa_shear() * 1.0e6;
    let axial = tr.value(
        aci!("22.7.4.1"),
        "Axial-force factor of the threshold (Nu compression positive)",
        "ξN",
        "√(1 + {Nu}/(0.33·{Ag}·{λ}·{√f'c}))",
        &[
            ("Nu", nu, U::Force),
            ("Ag", ag, U::Area),
            ("λ", mat.lambda, U::Dimensionless),
            ("√f'c", sqrt_fc, U::Stress),
        ],
        (1.0 + nu / (0.33 * ag * mat.lambda * sqrt_fc))
            .max(0.0)
            .sqrt(),
        U::Dimensionless,
    );
    tr.value(
        aci!("22.7.4.1"),
        "Threshold torsion of a solid section",
        "Tth",
        "0.083·{λ}·{√f'c}·{Acp}²/{pcp}·{ξN}",
        &[
            ("λ", mat.lambda, U::Dimensionless),
            ("√f'c", sqrt_fc, U::Stress),
            ("Acp", acp, U::Area),
            ("pcp", pcp, U::Length),
            ("ξN", axial, U::Dimensionless),
        ],
        0.083 * mat.lambda * sqrt_fc * acp * acp / pcp * axial,
        U::Moment,
    )
}

/// Torsion check and design of a solid rectangular beam.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TorsionDesign {
    /// |Tu|, N·m.
    pub tu: f64,
    /// φ·Tth, N·m.
    pub phi_tth: f64,
    /// Tu ≥ φ·Tth: torsion must be designed for.
    pub required: bool,
    /// Closed-stirrup area per leg per unit length At/s, m²/m (22.7.6.1, θ = 45°).
    pub at_s: f64,
    /// Longitudinal torsion steel Al, m² (22.7.6.1, 9.6.4.3).
    pub al: f64,
    /// Maximum closed-stirrup spacing min(ph/8, 300 mm) (9.7.6.3.3), m.
    pub s_max: f64,
    pub failure: Option<String>,
}

/// Torsion of a solid rectangular beam b × h. `x1`, `y1` are the
/// centreline dimensions of the closed stirrup; `shear` is the shear design
/// at the same point (for the combined cross-section limit).
///
/// Tth from [`torsion_threshold`] with Acp = b·h, pcp = 2(b + h). When
/// Tu ≥ φ·Tth the full design is done for equilibrium torsion (no
/// redistribution of 22.7.3), with θ = 45°:
/// Ao = 0.85·Aoh, At/s = Tu/(φ·2·Ao·fyt), Al = (At/s)·ph·fyt/fy, at least
/// 0.42·√f'c·Acp/fy − (At/s)·ph·fyt/fy with At/s ≥ 0.175·bw/fyt (9.6.4.3);
/// cross-section limit 22.7.7.1 (a):
/// √((Vu/(bw·d))² + (Tu·ph/(1.7·Aoh²))²) ≤ φ(Vc/(bw·d) + 0.66·√f'c).
#[allow(clippy::too_many_arguments)]
pub fn design_torsion_rect(
    tu: f64,
    b: f64,
    h: f64,
    x1: f64,
    y1: f64,
    nu: f64,
    shear: &ShearDesign,
    mat: &ConcreteMaterial,
) -> TorsionDesign {
    design_torsion_rect_traced(tu, b, h, x1, y1, nu, shear, mat, &mut Rec::off())
}

/// [`design_torsion_rect`] recording its steps in `tr`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn design_torsion_rect_traced(
    tu: f64,
    b: f64,
    h: f64,
    x1: f64,
    y1: f64,
    nu: f64,
    shear: &ShearDesign,
    mat: &ConcreteMaterial,
    tr: &mut Rec,
) -> TorsionDesign {
    let tu = tu.abs();
    let ag = b * h;
    let phi = PHI_SHEAR;
    let acp = tr.value(
        aci!("22.7.4.1"),
        "Area enclosed by the outside perimeter",
        "Acp",
        "{b}·{h}",
        &[("b", b, U::Length), ("h", h, U::Length)],
        ag,
        U::Area,
    );
    let pcp = tr.value(
        aci!("22.7.4.1"),
        "Outside perimeter",
        "pcp",
        "2·({b} + {h})",
        &[("b", b, U::Length), ("h", h, U::Length)],
        2.0 * (b + h),
        U::Length,
    );
    let tth = torsion_threshold_traced(acp, pcp, nu, ag, mat, tr);
    let phi_tth = tr.value(
        aci!("21.2.1"),
        "Design threshold torsion",
        "φTth",
        "{φ}·{Tth}",
        &[("φ", phi, U::Dimensionless), ("Tth", tth, U::Moment)],
        phi * tth,
        U::Moment,
    );
    let aoh = x1 * y1;
    let ph = 2.0 * (x1 + y1);
    let mut out = TorsionDesign {
        tu,
        phi_tth,
        required: tu >= phi * tth && tu > 0.0,
        at_s: 0.0,
        al: 0.0,
        s_max: (ph / 8.0).min(0.3),
        failure: None,
    };
    if !out.required {
        if tu > 0.0 {
            tr.check(
                aci!("22.7.4.1"),
                "Torsion below the threshold: it may be neglected",
                "Tu",
                tu,
                Comparison::Less,
                phi_tth,
            );
        } else {
            tr.note(|| "no torsion at this point".into());
        }
        return out;
    }
    tr.note(|| {
        "Tu ≥ φTth: torsion must be designed for (22.7.4.1); equilibrium torsion, \
         θ = 45° (22.7.6.1)"
            .into()
    });
    let fyt = mat.fyt_shear();
    let sqrt_fc = mat.sqrt_fc_mpa_shear() * 1.0e6;
    tr.value(
        aci!("22.7.6.1"),
        "Area enclosed by the closed-stirrup centreline",
        "Aoh",
        "{x1}·{y1}",
        &[("x1", x1, U::Length), ("y1", y1, U::Length)],
        aoh,
        U::Area,
    );
    tr.value(
        aci!("22.7.6.1"),
        "Perimeter of the closed-stirrup centreline",
        "ph",
        "2·({x1} + {y1})",
        &[("x1", x1, U::Length), ("y1", y1, U::Length)],
        ph,
        U::Length,
    );
    let ao = tr.value(
        aci!("22.7.6.1.1"),
        "Gross area enclosed by the shear flow path",
        "Ao",
        "0.85·{Aoh}",
        &[("Aoh", aoh, U::Area)],
        0.85 * aoh,
        U::Area,
    );
    out.at_s = tr.value(
        aci!("22.7.6.1"),
        "Closed-stirrup area per leg for torsion",
        "At/s",
        "{Tu}/({φ}·2·{Ao}·{fyt})",
        &[
            ("Tu", tu, U::Moment),
            ("φ", phi, U::Dimensionless),
            ("Ao", ao, U::Area),
            ("fyt", fyt, U::Stress),
        ],
        tu / (phi * 2.0 * ao * fyt),
        U::AreaPerLength,
    );
    let al = tr.value(
        aci!("22.7.6.1"),
        "Longitudinal torsion steel (θ = 45°)",
        "Al,req",
        "{At/s}·{ph}·{fyt}/{fy}",
        &[
            ("At/s", out.at_s, U::AreaPerLength),
            ("ph", ph, U::Length),
            ("fyt", fyt, U::Stress),
            ("fy", mat.fy, U::Stress),
        ],
        out.at_s * ph * fyt / mat.fy,
        U::Area,
    );
    let at_s_floor = tr.value(
        aci!("9.6.4.3"),
        "At/s used in the minimum, at least 0.175·bw/fyt (SI form)",
        "At/s,min",
        "max({At/s}, 0.175 MPa·{bw}/{fyt})",
        &[
            ("At/s", out.at_s, U::AreaPerLength),
            ("bw", b, U::Length),
            ("fyt", fyt, U::Stress),
        ],
        out.at_s.max(0.175 * b / fyt),
        U::AreaPerLength,
    );
    let al_min = tr.value(
        aci!("9.6.4.3"),
        "Minimum longitudinal torsion steel (SI form)",
        "Al,min",
        "0.42·{√f'c}·{Acp}/{fy} − {At/s,min}·{ph}·{fyt}/{fy}",
        &[
            ("√f'c", sqrt_fc, U::Stress),
            ("Acp", ag, U::Area),
            ("fy", mat.fy, U::Stress),
            ("At/s,min", at_s_floor, U::AreaPerLength),
            ("ph", ph, U::Length),
            ("fyt", fyt, U::Stress),
        ],
        0.42 * sqrt_fc * ag / mat.fy - at_s_floor * ph * fyt / mat.fy,
        U::Area,
    );
    out.al = tr.value(
        aci!("9.6.4.3"),
        "Longitudinal torsion steel to provide",
        "Al",
        "max({Al,req}, {Al,min})",
        &[("Al,req", al, U::Area), ("Al,min", al_min, U::Area)],
        al.max(al_min),
        U::Area,
    );
    tr.value(
        aci!("9.7.6.3.3"),
        "Maximum closed-stirrup spacing",
        "s,max",
        "min({ph}/8, 300 mm)",
        &[("ph", ph, U::Length)],
        out.s_max,
        U::Length,
    );
    let bwd = shear.bw * shear.d;
    let lhs = tr.value(
        aci!("22.7.7.1 (a)"),
        "Combined shear and torsion stress",
        "τ",
        "√(({Vu}/({bw}·{d}))² + ({Tu}·{ph}/(1.7·{Aoh}²))²)",
        &[
            ("Vu", shear.vu, U::Force),
            ("bw", shear.bw, U::Length),
            ("d", shear.d, U::Length),
            ("Tu", tu, U::Moment),
            ("ph", ph, U::Length),
            ("Aoh", aoh, U::Area),
        ],
        ((shear.vu / bwd).powi(2) + (tu * ph / (1.7 * aoh * aoh)).powi(2)).sqrt(),
        U::Stress,
    );
    let rhs = tr.value(
        aci!("22.7.7.1 (a)"),
        "Limit on the combined stress",
        "τ,max",
        "{φ}·({Vc}/({bw}·{d}) + 0.66·{√f'c})",
        &[
            ("φ", phi, U::Dimensionless),
            ("Vc", shear.vc, U::Force),
            ("bw", shear.bw, U::Length),
            ("d", shear.d, U::Length),
            ("√f'c", sqrt_fc, U::Stress),
        ],
        phi * (shear.vc / bwd + 0.66 * sqrt_fc),
        U::Stress,
    );
    tr.check(
        aci!("22.7.7.1"),
        "Cross-section limit for shear and torsion",
        "τ",
        lhs,
        Comparison::LessOrEqual,
        rhs,
    );
    if lhs > rhs {
        out.failure = Some(format!(
            "combined shear and torsion stress {:.2} MPa exceeds {:.2} MPa (22.7.7.1); section too small",
            lhs / 1e6,
            rhs / 1e6
        ));
    }
    out
}

/// Flexural check of a rectangular beam with the provided bars.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlexureCheck {
    /// |Mu|, N·m.
    pub mu: f64,
    pub d: f64,
    pub d_prime: f64,
    /// Provided steel on the tension and on the compression face, m².
    pub as_tension: f64,
    pub as_compression: f64,
    pub capacity: FlexuralCapacity,
    /// Mu/φMn.
    pub ratio: f64,
    /// The provided tension steel is below As,min of 9.6.1.2.
    pub below_min: bool,
}

/// Flexural check of given steel: φMn by strain compatibility
/// ([`rect_flexural_strength`]) and the ratio Mu/φMn.
#[allow(clippy::too_many_arguments)]
pub fn check_flexure(
    b: f64,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    mu: f64,
    mat: &ConcreteMaterial,
) -> FlexureCheck {
    check_flexure_traced(b, h, d, as_t, d_prime, as_c, mu, mat, &mut Rec::off())
}

/// [`check_flexure`] recording its steps in `tr`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_flexure_traced(
    b: f64,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    tr: &mut Rec,
) -> FlexureCheck {
    check_flexure_flanged_traced(b, None, b, h, d, as_t, d_prime, as_c, mu, mat, tr)
}

/// [`check_flexure_traced`] of a T- or L-beam: web width `b`, the flange at
/// the compression face (`None` when the flange is in tension) and the width
/// `b_min` of As,min (9.6.1.2: bw, or min(bf, 2·bw) for a statically
/// determinate beam with the flange in tension).
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_flexure_flanged_traced(
    b: f64,
    flange: Option<CompressionFlange>,
    b_min: f64,
    h: f64,
    d: f64,
    as_t: f64,
    d_prime: f64,
    as_c: f64,
    mu: f64,
    mat: &ConcreteMaterial,
    tr: &mut Rec,
) -> FlexureCheck {
    let mu = mu.abs();
    let cap = flexural_strength(b, flange, h, d, as_t, d_prime, as_c, mat);
    tr.given("", "Provided tension steel", "As,prov", as_t, U::Area);
    tr.given("", "Provided compression-face steel", "A's,prov", as_c, U::Area);
    tr.note(|| {
        "neutral axis from force equilibrium 0.85·f'c·b·a + A's·f's,net = As·fs with εcu = 0.003 \
         at the compression face (22.2.1, 22.2.2)"
            .into()
    });
    let c = tr.given(aci!("22.2.1"), "Neutral-axis depth (force equilibrium)", "c", cap.c, U::Length);
    let a = tr.value(
        aci!("22.2.2.4.1"),
        "Stress-block depth",
        "a",
        "{β1}·{c}",
        &[("β1", mat.beta1, U::Dimensionless), ("c", c, U::Length)],
        cap.a,
        U::Length,
    );
    let eps_t = tr.value(
        aci!("22.2.1.2"),
        "Net tensile strain in the tension steel",
        "εt",
        "{εcu}·({d} − {c})/{c}",
        &[("εcu", EPS_CU, U::Dimensionless), ("d", d, U::Length), ("c", c, U::Length)],
        cap.eps_t,
        U::Dimensionless,
    );
    tr.given(aci!("20.2.2.1"), "Tension steel stress, at most fy", "fs", cap.fs, U::Stress);
    let displaced = d_prime <= cap.a;
    let net = if displaced {
        tr.value(
            aci!("22.2"),
            "Compression steel stress less the displaced concrete",
            "f's,net",
            "{f's} − 0.85·{f'c}",
            &[("f's", cap.fs_compression, U::Stress), ("f'c", mat.fc, U::Stress)],
            cap.fs_compression - 0.85 * mat.fc,
            U::Stress,
        )
    } else {
        tr.given(aci!("20.2.2.1"), "Compression-face steel stress (outside the block)", "f's,net", cap.fs_compression, U::Stress)
    };
    let mn = match flange {
        None => tr.value(
            aci!("22.2"),
            "Nominal moment (about the tension steel)",
            "Mn",
            "0.85·{f'c}·{b}·{a}·({d} − {a}/2) + {A's,prov}·{f's,net}·({d} − {d'})",
            &[
                ("f'c", mat.fc, U::Stress),
                ("b", b, U::Length),
                ("a", a, U::Length),
                ("d", d, U::Length),
                ("A's,prov", as_c, U::Area),
                ("f's,net", net, U::Stress),
                ("d'", d_prime, U::Length),
            ],
            cap.mn,
            U::Moment,
        ),
        Some(fl) => {
            let (area, y) = fl.zone(b, a);
            if a > fl.thickness {
                tr.note(|| "a > hf: the stress block covers the flange and part of the web (T-section behaviour)".into());
            } else {
                tr.note(|| "a ≤ hf: the stress block lies within the flange (rectangular behaviour with b = be)".into());
            }
            let acc = tr.given(aci!("22.2.2.4.1"), "Area of the compression zone within a", "Acc", area, U::Area);
            let y = tr.given(aci!("22.2.2.4.1"), "Depth of its centroid below the compression face", "ȳ", y, U::Length);
            tr.value(
                aci!("22.2"),
                "Nominal moment (about the tension steel)",
                "Mn",
                "0.85·{f'c}·{Acc}·({d} − {ȳ}) + {A's,prov}·{f's,net}·({d} − {d'})",
                &[
                    ("f'c", mat.fc, U::Stress),
                    ("Acc", acc, U::Area),
                    ("d", d, U::Length),
                    ("ȳ", y, U::Length),
                    ("A's,prov", as_c, U::Area),
                    ("f's,net", net, U::Stress),
                    ("d'", d_prime, U::Length),
                ],
                cap.mn,
                U::Moment,
            )
        }
    };
    let phi = tr.given(aci!("Table 21.2.2"), "Strength reduction factor from εt", "φ", cap.phi, U::Dimensionless);
    let phi_mn = tr.value(
        aci!("9.5.1.1"),
        "Design flexural strength",
        "φMn",
        "{φ}·{Mn}",
        &[("φ", phi, U::Dimensionless), ("Mn", mn, U::Moment)],
        cap.phi_mn,
        U::Moment,
    );
    let ratio = tr.value(
        aci!("9.5.1.1"),
        "Flexural demand/capacity",
        "Mu/φMn",
        "{Mu}/{φMn}",
        &[("Mu", mu, U::Moment), ("φMn", phi_mn, U::Moment)],
        if phi_mn > 0.0 { mu / phi_mn } else { f64::INFINITY },
        U::Dimensionless,
    );
    tr.check(aci!("9.5.1.1"), "Flexural strength", "Mu/φMn", ratio, Comparison::LessOrEqual, 1.0);
    if eps_t < 0.004 {
        tr.note(|| format!("εt = {eps_t:.4} is below 0.004: the beam does not satisfy 9.3.3.1"));
    }
    let as_min = ((0.25 * (mat.fc / 1.0e6).sqrt()).max(1.4) / (mat.fy / 1.0e6)) * b_min * d;
    let below_min = mu > 0.0 && as_t < as_min;
    if below_min {
        tr.note(|| format!("the provided tension steel is below As,min = {:.0} mm² (9.6.1.2)", as_min * 1e6));
    }
    FlexureCheck {
        mu,
        d,
        d_prime,
        as_tension: as_t,
        as_compression: as_c,
        capacity: cap,
        ratio,
        below_min,
    }
}

/// Shear check of a beam with the provided stirrups.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShearCheck {
    pub vu: f64,
    /// Provided Av/s (all legs), m²/m.
    pub av_s: f64,
    /// Stirrup strength Av/s·fyt·d and its upper limit 0.66·√f'c·bw·d (22.5.1.2), N.
    pub vs: f64,
    pub vs_max: f64,
    pub phi_vn: f64,
    /// Vu/φVn.
    pub ratio: f64,
    /// (Av/s + 2·At/s) required over (Av/s) provided where torsion must be designed (9.5.4.3).
    pub torsion_ratio: Option<f64>,
    pub below_min: bool,
}

/// Shear check: φVn = φ·(Vc + min(Av/s·fyt·d, 0.66·√f'c·bw·d)) with Vc of
/// the design `shear` (22.5.1.1, 22.5.8.5.3); with torsion, the stirrups
/// must carry Av/s + 2·At/s of the design.
pub(crate) fn check_shear_traced(
    shear: &ShearDesign,
    torsion: Option<&TorsionDesign>,
    av_s: f64,
    mat: &ConcreteMaterial,
    tr: &mut Rec,
) -> ShearCheck {
    let (bw, d) = (shear.bw, shear.d);
    let sqrt_fc = mat.sqrt_fc_mpa_shear() * 1.0e6;
    let fyt = mat.fyt_shear();
    tr.given("", "Provided stirrups (all legs)", "Av/s,prov", av_s, U::AreaPerLength);
    let vs = tr.value(
        aci!("22.5.8.5.3"),
        "Strength of the provided stirrups",
        "Vs",
        "{Av/s,prov}·{fyt}·{d}",
        &[("Av/s,prov", av_s, U::AreaPerLength), ("fyt", fyt, U::Stress), ("d", d, U::Length)],
        av_s * fyt * d,
        U::Force,
    );
    let vs_max = tr.value(
        aci!("22.5.1.2"),
        "Largest stirrup contribution",
        "Vs,max",
        "0.66·{√f'c}·{bw}·{d}",
        &[("√f'c", sqrt_fc, U::Stress), ("bw", bw, U::Length), ("d", d, U::Length)],
        0.66 * sqrt_fc * bw * d,
        U::Force,
    );
    let phi_vn = tr.value(
        aci!("22.5.1.1"),
        "Design shear strength",
        "φVn",
        "{φ}·({Vc} + min({Vs}, {Vs,max}))",
        &[
            ("φ", PHI_SHEAR, U::Dimensionless),
            ("Vc", shear.vc, U::Force),
            ("Vs", vs, U::Force),
            ("Vs,max", vs_max, U::Force),
        ],
        PHI_SHEAR * (shear.vc + vs.min(vs_max)),
        U::Force,
    );
    let ratio = tr.value(
        aci!("9.5.1.1"),
        "Shear demand/capacity",
        "Vu/φVn",
        "{Vu}/{φVn}",
        &[("Vu", shear.vu, U::Force), ("φVn", phi_vn, U::Force)],
        if phi_vn > 0.0 { shear.vu / phi_vn } else { f64::INFINITY },
        U::Dimensionless,
    );
    tr.check(aci!("9.5.1.1"), "Shear strength", "Vu/φVn", ratio, Comparison::LessOrEqual, 1.0);
    let below_min = shear.min_required && av_s < shear.av_s_min;
    if below_min {
        tr.note(|| format!("the provided stirrups are below Av,min/s = {:.0} mm²/m (9.6.3.4)", shear.av_s_min * 1e6));
    }
    let torsion_ratio = torsion.filter(|t| t.required).map(|t| {
        let need = tr.value(
            aci!("9.5.4.3"),
            "Stirrups needed for shear and torsion (two legs of the closed stirrup)",
            "(Av + 2At)/s",
            "{Av/s} + 2·{At/s}",
            &[("Av/s", shear.av_s_strength, U::AreaPerLength), ("At/s", t.at_s, U::AreaPerLength)],
            shear.av_s_strength + 2.0 * t.at_s,
            U::AreaPerLength,
        );
        let r = tr.value(
            aci!("9.5.4.3"),
            "Stirrup demand/capacity for shear and torsion",
            "ratio,T",
            "{(Av + 2At)/s}/{Av/s,prov}",
            &[("(Av + 2At)/s", need, U::AreaPerLength), ("Av/s,prov", av_s, U::AreaPerLength)],
            if av_s > 0.0 { need / av_s } else { f64::INFINITY },
            U::Dimensionless,
        );
        tr.check(aci!("9.5.4.3"), "Closed stirrups for shear and torsion", "ratio,T", r, Comparison::LessOrEqual, 1.0);
        tr.note(|| "the longitudinal torsion steel Al is reported, not checked against the provided bars".into());
        r
    });
    ShearCheck {
        vu: shear.vu,
        av_s,
        vs,
        vs_max,
        phi_vn,
        ratio,
        torsion_ratio,
        below_min,
    }
}
