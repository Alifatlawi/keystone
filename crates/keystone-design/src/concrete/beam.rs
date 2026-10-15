//! Rectangular beam sections: flexural reinforcement (ACI 318-19 9.5, 9.6.1,
//! 22.2, 22.3), shear reinforcement (22.5, 9.6.3, 9.7.6.2) and torsion
//! (22.7, 9.6.4). All quantities SI: N, m, Pa; areas in m², Av/s in m²/m.

use super::params::{
    ConcreteMaterial, Confinement, EPS_CU, ES, PHI_SHEAR, PHI_TENSION, phi_from_strain,
};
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
    let mu = mu.abs();
    let fc = mat.fc;
    let fy = mat.fy;
    let fc_mpa = fc / 1.0e6;
    let fy_mpa = fy / 1.0e6;
    let as_min = (0.25 * fc_mpa.sqrt()).max(1.4) / fy_mpa * b * d;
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
        return out;
    }
    let phi = PHI_TENSION;
    let eps_ty = mat.eps_ty();
    let c_tc = EPS_CU / (EPS_CU + eps_ty + 0.003) * d;
    let a_tc = mat.beta1 * c_tc;
    let mn_tc = 0.85 * fc * b * a_tc * (d - a_tc / 2.0);
    if mu <= phi * mn_tc {
        let a = d - (d * d - 2.0 * mu / (phi * 0.85 * fc * b)).sqrt();
        out.as_strength = 0.85 * fc * b * a / fy;
        out.c = a / mat.beta1;
        out.eps_t = Some(EPS_CU * (d - out.c) / out.c);
    } else {
        out.doubly = true;
        out.c = c_tc;
        out.eps_t = Some(eps_ty + 0.003);
        let fs_c = (ES * EPS_CU * (c_tc - d_prime) / c_tc).min(fy);
        let net = fs_c - 0.85 * fc;
        if !(net > 0.0) || d_prime >= d {
            out.failure = Some(format!(
                "compression steel at d' = {:.0} mm is ineffective (c = {:.0} mm); \
                 section too small for Mu = {:.1} kN·m",
                d_prime * 1e3,
                c_tc * 1e3,
                mu / 1e3
            ));
            out.as_strength = 0.85 * fc * b * a_tc / fy;
        } else {
            let dmn = mu / phi - mn_tc;
            out.as_compression = dmn / (net * (d - d_prime));
            out.fs_compression = fs_c;
            out.as_strength = (0.85 * fc * b * a_tc + out.as_compression * net) / fy;
        }
    }
    let floor = if four_thirds_rule {
        as_min.min(4.0 / 3.0 * out.as_strength)
    } else {
        as_min
    };
    out.min_governs = floor > out.as_strength;
    out.as_required = out.as_strength.max(floor);
    if out.failure.is_none() && out.as_required > rho_max * b * d {
        out.failure = Some(format!(
            "required tension steel ratio {:.2} % exceeds the {:.2} % limit; section too small",
            100.0 * out.as_required / (b * d),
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
    let fy = mat.fy;
    let steel = |eps: f64| (ES * eps).clamp(-fy, fy);
    let state = |c: f64| {
        let a = (mat.beta1 * c).min(h);
        let cc = 0.85 * mat.fc * a * b;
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
    let mn = cc * (d - a / 2.0) + as_c * (fs_c - displaced) * (d - d_prime);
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
    let vu = vu.abs();
    let lambda = mat.lambda;
    let sqrt_fc = mat.sqrt_fc_mpa_shear() * 1.0e6; // Pa
    let fyt = mat.fyt_shear();
    let axial = (nu / (6.0 * ag)).min(0.05 * mat.fc);
    let vc = ((0.17 * lambda * sqrt_fc + axial) * bw * d)
        .max(0.0)
        .min(0.42 * lambda * sqrt_fc * bw * d);
    let phi = PHI_SHEAR;
    let vs = (vu / phi - vc).max(0.0);
    let av_s_strength = vs / (fyt * d);
    let av_s_min = (0.062 * sqrt_fc).max(0.35e6) * bw / fyt;
    let min_required = vu > phi * 0.083 * lambda * sqrt_fc * bw * d;
    let av_s_required = if min_required {
        av_s_strength.max(av_s_min)
    } else {
        av_s_strength
    };
    let s_max = if vs <= 0.33 * sqrt_fc * bw * d {
        (d / 2.0).min(0.6)
    } else {
        (d / 4.0).min(0.3)
    };
    let phi_vn_max = phi * (vc + 0.66 * sqrt_fc * bw * d);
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
    let sqrt_fc = mat.sqrt_fc_mpa_shear() * 1.0e6;
    let axial = (1.0 + nu / (0.33 * ag * mat.lambda * sqrt_fc))
        .max(0.0)
        .sqrt();
    0.083 * mat.lambda * sqrt_fc * acp * acp / pcp * axial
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
    let tu = tu.abs();
    let ag = b * h;
    let phi = PHI_SHEAR;
    let tth = torsion_threshold(ag, 2.0 * (b + h), nu, ag, mat);
    let aoh = x1 * y1;
    let ph = 2.0 * (x1 + y1);
    let mut out = TorsionDesign {
        tu,
        phi_tth: phi * tth,
        required: tu >= phi * tth && tu > 0.0,
        at_s: 0.0,
        al: 0.0,
        s_max: (ph / 8.0).min(0.3),
        failure: None,
    };
    if !out.required {
        return out;
    }
    let fyt = mat.fyt_shear();
    let sqrt_fc = mat.sqrt_fc_mpa_shear() * 1.0e6;
    let ao = 0.85 * aoh;
    out.at_s = tu / (phi * 2.0 * ao * fyt);
    let al = out.at_s * ph * fyt / mat.fy;
    let at_s_floor = out.at_s.max(0.175 * b / fyt);
    let al_min = 0.42 * sqrt_fc * ag / mat.fy - at_s_floor * ph * fyt / mat.fy;
    out.al = al.max(al_min);
    let bwd = shear.bw * shear.d;
    let lhs = ((shear.vu / bwd).powi(2) + (tu * ph / (1.7 * aoh * aoh)).powi(2)).sqrt();
    let rhs = phi * (shear.vc / bwd + 0.66 * sqrt_fc);
    if lhs > rhs {
        out.failure = Some(format!(
            "combined shear and torsion stress {:.2} MPa exceeds {:.2} MPa (22.7.7.1); section too small",
            lhs / 1e6,
            rhs / 1e6
        ));
    }
    out
}
