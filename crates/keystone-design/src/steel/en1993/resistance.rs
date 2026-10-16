//! Resistance of cross-sections, EN 1993-1-1 6.2.
//!
//! Sign convention: `n_ed` is positive in compression (Keystone's axial force
//! P is positive in tension, so NEd = −P). Shear V2 acts along local 2 (the
//! EC3 Vz,Ed, parallel to an I-section web) and V3 along local 3 (Vy,Ed).

use crate::steel::en1993::classify::SectionClass;
use crate::steel::en1993::effective::EffectiveProperties;
use crate::steel::en1993::params::Ec3Params;
use crate::steel::section::{SteelSection, SteelShape};
use serde::Serialize;
use std::f64::consts::PI;

/// Design resistances of a cross-section of a given class.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionResistance {
    pub class: SectionClass,
    /// Plastic resistance of the gross section, A·fy/γM0 (6.6).
    pub npl_rd: f64,
    /// Ultimate resistance of the net section, 0.9·Anet·fu/γM2 (6.7).
    pub nu_rd: f64,
    /// Tension resistance, the smaller of the two (6.2.3(2)).
    pub nt_rd: f64,
    /// Area used in compression: A (classes 1–3) or Aeff (class 4).
    pub area_c: f64,
    /// Compression resistance, area_c·fy/γM0 (6.10, 6.11).
    pub nc_rd: f64,
    /// Section moduli used for bending about y-y and z-z: Wpl (classes 1–2),
    /// Wel,min (class 3) or Weff,min (class 4).
    pub w_y: f64,
    pub w_z: f64,
    /// Bending resistances W·fy/γM0 (6.13–6.15).
    pub mc_y_rd: f64,
    pub mc_z_rd: f64,
    /// Shear areas for V2 (along local 2) and V3 (along local 3), 6.2.6(3).
    pub av_2: f64,
    pub av_3: f64,
    /// Plastic shear resistances Av·(fy/√3)/γM0 (6.18).
    pub vpl_2_rd: f64,
    pub vpl_3_rd: f64,
}

/// Shear areas (Av for V2, Av for V3) per 6.2.6(3), with fillet radius r = 0
/// (Keystone's plate model) and the factor η from the parameters.
pub fn shear_areas(sec: &SteelSection, eta: f64) -> (f64, f64) {
    let a = sec.area();
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            // (a) rolled I/H, load parallel to the web: A − 2btf + (tw + 2r)tf ≥ η·hw·tw.
            let hw = d - 2.0 * tf;
            let av2 = (a - 2.0 * bf * tf + tw * tf).max(eta * hw * tw);
            // Load parallel to the flanges: A − Σ(hw·tw), i.e. the two flanges.
            (av2, a - hw * tw)
        }
        SteelShape::Channel { d, bf, tf, tw } => {
            // (b) rolled channel, load parallel to the web: A − 2btf + (tw + r)tf.
            let hw = d - 2.0 * tf;
            (a - 2.0 * bf * tf + tw * tf, a - hw * tw)
        }
        SteelShape::Tube { d, b, tf, tw, .. } => {
            if (tf - tw).abs() <= 1e-9 * tf.max(tw) {
                // (f) RHS of uniform thickness: A·h/(b + h) parallel to the depth,
                // A·b/(b + h) parallel to the width.
                (a * d / (b + d), a * b / (b + d))
            } else {
                // Unequal walls: the box-section forms η·Σ(hw·tw) and A − Σ(hw·tw).
                let webs_2 = 2.0 * (d - 2.0 * tf) * tw;
                (eta * webs_2, (a - webs_2).max(0.0))
            }
        }
        // (g) circular hollow sections: 2A/π.
        SteelShape::Pipe { .. } => (2.0 * a / PI, 2.0 * a / PI),
        // (i) plates and solid bars: A.
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => (a, a),
        // Not covered by the EN 1993-1-1 checks: the section's shear areas.
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            (sec.props.as2, sec.props.as3)
        }
    }
}

/// 6.2.6(6): webs without stiffeners need a shear buckling check to
/// EN 1993-1-5 section 5 when hw/tw > 72ε/η. That check is not implemented,
/// so such members are reported as not supported.
pub fn shear_buckling_scope(sec: &SteelSection, eta: f64) -> Result<(), String> {
    let eps = crate::steel::en1993::classify::epsilon(sec.fy);
    let limit = 72.0 * eps / eta;
    let webs: Vec<(&str, f64)> = match sec.shape {
        SteelShape::I { d, tf, tw, .. } | SteelShape::Channel { d, tf, tw, .. } => {
            vec![("web", (d - 2.0 * tf) / tw)]
        }
        SteelShape::Tube { d, b, tf, tw, .. } => vec![
            ("webs", (d - 2.0 * tf) / tw),
            ("flanges", (b - 2.0 * tw) / tf),
        ],
        _ => Vec::new(),
    };
    for (name, ratio) in webs {
        if ratio > limit {
            return Err(format!(
                "{name} hw/t = {ratio:.1} exceeds 72ε/η = {limit:.1}: shear buckling \
                 (EN 1993-1-5 section 5) is not implemented"
            ));
        }
    }
    Ok(())
}

/// Resistances for a section of class `class`. Class 4 needs the effective
/// properties (`Err` when they are not available for the shape).
pub fn section_resistance(
    sec: &SteelSection,
    params: &Ec3Params,
    class: SectionClass,
    eff: Option<&EffectiveProperties>,
) -> Result<SectionResistance, String> {
    let p = &sec.props;
    let a = p.area;
    let fy = sec.fy;
    let (area_c, w_y, w_z) = match class {
        SectionClass::Class1 | SectionClass::Class2 => (a, p.z33, p.z22),
        SectionClass::Class3 => (a, p.s33, p.s22),
        SectionClass::Class4 => {
            let e = eff.ok_or("class 4 section without effective properties")?;
            (e.aeff, e.weff_y, e.weff_z)
        }
    };
    let npl_rd = a * fy / params.gamma_m0;
    let nu_rd = if sec.fu > 0.0 {
        0.9 * params.net_area_ratio * a * sec.fu / params.gamma_m2
    } else {
        f64::INFINITY
    };
    let (av_2, av_3) = shear_areas(sec, params.shear_eta);
    let tau = fy / 3f64.sqrt() / params.gamma_m0;
    Ok(SectionResistance {
        class,
        npl_rd,
        nu_rd,
        nt_rd: npl_rd.min(nu_rd),
        area_c,
        nc_rd: area_c * fy / params.gamma_m0,
        w_y,
        w_z,
        mc_y_rd: w_y * fy / params.gamma_m0,
        mc_z_rd: w_z * fy / params.gamma_m0,
        av_2,
        av_3,
        vpl_2_rd: av_2 * tau,
        vpl_3_rd: av_3 * tau,
    })
}

/// Result of the cross-section verification at one station.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionCheck {
    pub class: SectionClass,
    /// NEd/Nc,Rd (compression) or |NEd|/Nt,Rd (tension).
    pub axial: f64,
    /// VEd/Vpl,Rd for V2 and V3 (6.2.6).
    pub shear_2: f64,
    pub shear_3: f64,
    /// Shear reduction factors ρ = (2VEd/Vpl,Rd − 1)² (6.2.8(3)), zero while VEd ≤ 0.5Vpl,Rd.
    pub rho_2: f64,
    pub rho_3: f64,
    /// Moment resistances after the shear reduction (6.2.8).
    pub mv_y_rd: f64,
    pub mv_z_rd: f64,
    /// Moment resistances after the axial reduction (6.2.9).
    pub mn_y_rd: f64,
    pub mn_z_rd: f64,
    /// Combined bending, axial and shear utilisation (6.2.5, 6.2.8–6.2.10).
    /// For biaxial bending of class 1–2 I and RHS sections this is the
    /// larger of the single-axis ratios and the left-hand side of (6.41).
    pub bending: f64,
    /// Governing ratio.
    pub ratio: f64,
    /// Clause of the governing ratio.
    pub clause: String,
}

/// Part of the moduli carried by the shear area, used to apply the reduced
/// yield strength (1 − ρ)fy of 6.2.8(3) to that area only. Returns
/// (part of W_y affected by V2, part of W_z affected by V3).
pub(crate) fn shear_area_moduli(
    sec: &SteelSection,
    plastic: bool,
    w_y: f64,
    w_z: f64,
) -> (f64, f64) {
    let rect = |n: f64, t: f64, h: f64, depth: f64| {
        if plastic {
            n * t * h * h / 4.0
        } else {
            n * t * h.powi(3) / 6.0 / depth
        }
    };
    let (wy, wz) = match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            // Web for V2 (My,V,Rd of 6.2.8(5): Wpl − ρ·Aw²/(4tw)); flanges for V3.
            (rect(1.0, tw, d - 2.0 * tf, d), rect(2.0, tf, bf, bf))
        }
        SteelShape::Channel { d, tf, tw, .. } => (rect(1.0, tw, d - 2.0 * tf, d), w_z),
        SteelShape::Tube { d, b, tf, tw, .. } => (
            rect(2.0, tw, d - 2.0 * tf, d),
            rect(2.0, tf, b - 2.0 * tw, b),
        ),
        // Shear area spread over the whole section: reduce the whole modulus.
        SteelShape::Pipe { .. }
        | SteelShape::Bar { .. }
        | SteelShape::Rod { .. }
        | SteelShape::Angle { .. }
        | SteelShape::Tee { .. }
        | SteelShape::DoubleAngle { .. } => (w_y, w_z),
    };
    (wy.min(w_y), wz.min(w_z))
}

fn ratio(demand: f64, capacity: f64) -> f64 {
    if demand == 0.0 {
        0.0
    } else if capacity > 0.0 {
        demand / capacity
    } else {
        f64::INFINITY
    }
}

/// Cross-section verification for NEd (compression positive), V2, V3, My (M3)
/// and Mz (M2).
#[allow(clippy::too_many_arguments)]
pub fn section_check(
    sec: &SteelSection,
    params: &Ec3Params,
    res: &SectionResistance,
    n_ed: f64,
    v2: f64,
    v3: f64,
    my: f64,
    mz: f64,
) -> SectionCheck {
    let (my, mz) = (my.abs(), mz.abs());
    let fy_m0 = sec.fy / params.gamma_m0;
    let a = sec.area();
    let class = res.class;
    let plastic = class.is_plastic();

    // 6.2.3 / 6.2.4
    let axial = if n_ed > 0.0 {
        ratio(n_ed, res.nc_rd)
    } else {
        ratio(-n_ed, res.nt_rd)
    };
    // 6.2.6
    let shear_2 = ratio(v2.abs(), res.vpl_2_rd);
    let shear_3 = ratio(v3.abs(), res.vpl_3_rd);
    // 6.2.8(3): ρ = (2VEd/Vpl,Rd − 1)² once VEd exceeds half of Vpl,Rd.
    let rho = |u: f64| {
        if u <= 0.5 {
            0.0
        } else {
            ((2.0 * u - 1.0).powi(2)).min(1.0)
        }
    };
    let (rho_2, rho_3) = (rho(shear_2), rho(shear_3));
    let (wv_y, wv_z) = shear_area_moduli(sec, plastic, res.w_y, res.w_z);
    let mv_y_rd = (res.w_y - rho_2 * wv_y) * fy_m0;
    let mv_z_rd = (res.w_z - rho_3 * wv_z) * fy_m0;
    // 6.2.10: under high shear the axial resistance is taken on the area left
    // after removing ρ·Av for each shear direction.
    let area_n = if n_ed > 0.0 { res.area_c } else { a };
    let n_area = (area_n - rho_2 * res.av_2 - rho_3 * res.av_3).max(0.0);
    let n_rd_v = n_area * fy_m0;
    let n = ratio(n_ed.abs(), n_rd_v);

    let mn_y_rd;
    let mn_z_rd;
    let n_abs = n_ed.abs();
    let bending = if !plastic {
        // 6.2.9.2 / 6.2.9.3: elastic linear summation of the extreme fibre
        // stresses, σ = N/A(eff) + My/W(eff),y + Mz/W(eff),z ≤ fy/γM0 (eN = 0
        // for the doubly symmetric class 4 shapes supported).
        mn_y_rd = mv_y_rd * (1.0 - n).max(0.0);
        mn_z_rd = mv_z_rd * (1.0 - n).max(0.0);
        n + ratio(my, mv_y_rd) + ratio(mz, mv_z_rd)
    } else if n >= 1.0 {
        // Beyond the plastic axial resistance: the linear criterion of 6.2.1(7).
        mn_y_rd = 0.0;
        mn_z_rd = 0.0;
        n + ratio(my, mv_y_rd) + ratio(mz, mv_z_rd)
    } else {
        match sec.shape {
            SteelShape::I { d, bf, tf, tw } => {
                // 6.2.9.1(5): a = (A − 2btf)/A ≤ 0.5.
                let hw = d - 2.0 * tf;
                let aa = ((a - 2.0 * bf * tf) / a).min(0.5);
                // 6.2.9.1(4): no reduction about y-y while NEd ≤ 0.25Npl,Rd and
                // NEd ≤ 0.5·hw·tw·fy/γM0; about z-z while NEd ≤ hw·tw·fy/γM0.
                mn_y_rd = if n_abs <= 0.25 * res.npl_rd && n_abs <= 0.5 * hw * tw * fy_m0 {
                    mv_y_rd
                } else {
                    mv_y_rd * ((1.0 - n) / (1.0 - 0.5 * aa)).min(1.0)
                };
                mn_z_rd = if n_abs <= hw * tw * fy_m0 || n <= aa {
                    mv_z_rd
                } else {
                    mv_z_rd * (1.0 - ((n - aa) / (1.0 - aa)).powi(2))
                };
                // 6.2.9.1(6): exponents α = 2 and β = 5n ≥ 1.
                biaxial(my, mn_y_rd, mz, mn_z_rd, 2.0, (5.0 * n).max(1.0)).max(n)
            }
            SteelShape::Tube { d, b, tf, tw, .. } => {
                // 6.2.9.1(5) for RHS: aw = (A − 2btf)/A, af = (A − 2htw)/A, each ≤ 0.5.
                let aw = ((a - 2.0 * b * tf) / a).min(0.5);
                let af = ((a - 2.0 * d * tw) / a).min(0.5);
                mn_y_rd = mv_y_rd * ((1.0 - n) / (1.0 - 0.5 * aw)).min(1.0);
                mn_z_rd = mv_z_rd * ((1.0 - n) / (1.0 - 0.5 * af)).min(1.0);
                // 6.2.9.1(6): α = β = 1.66/(1 − 1.13n²) ≤ 6.
                let den = 1.0 - 1.13 * n * n;
                let e = if den > 0.0 {
                    (1.66 / den).min(6.0)
                } else {
                    6.0
                };
                biaxial(my, mn_y_rd, mz, mn_z_rd, e, e).max(n)
            }
            SteelShape::Pipe { .. } => {
                // Circular hollow sections: MN,Rd = Mpl,Rd(1 − n^1.7); the two
                // components are combined as a vector (α = β = 2).
                let f = 1.0 - n.powf(1.7);
                mn_y_rd = mv_y_rd * f;
                mn_z_rd = mv_z_rd * f;
                ratio(my, mn_y_rd).hypot(ratio(mz, mn_z_rd)).max(n)
            }
            SteelShape::Bar { .. } => {
                // Solid rectangle: MN = Mpl(1 − n²) exactly; biaxial terms added
                // linearly (conservative).
                let f = 1.0 - n * n;
                mn_y_rd = mv_y_rd * f;
                mn_z_rd = mv_z_rd * f;
                (ratio(my, mn_y_rd) + ratio(mz, mn_z_rd)).max(n)
            }
            SteelShape::Channel { .. }
            | SteelShape::Rod { .. }
            | SteelShape::Angle { .. }
            | SteelShape::Tee { .. }
            | SteelShape::DoubleAngle { .. } => {
                // No 6.2.9.1 formula: the linear criterion of 6.2.1(7).
                mn_y_rd = mv_y_rd * (1.0 - n);
                mn_z_rd = mv_z_rd * (1.0 - n);
                n + ratio(my, mv_y_rd) + ratio(mz, mv_z_rd)
            }
        }
    };

    let mut clause = if n_ed > 0.0 {
        "6.2.4 compression".to_string()
    } else {
        "6.2.3 tension".to_string()
    };
    let mut governing = axial;
    if shear_2 > governing {
        governing = shear_2;
        clause = "6.2.6 shear Vz".into();
    }
    if shear_3 > governing {
        governing = shear_3;
        clause = "6.2.6 shear Vy".into();
    }
    if bending > governing {
        governing = bending;
        let base = if n_ed == 0.0 {
            "6.2.5 bending"
        } else if plastic {
            "6.2.9.1 bending and axial force"
        } else if class == SectionClass::Class3 {
            "6.2.9.2 bending and axial force (elastic)"
        } else {
            "6.2.9.3 bending and axial force (class 4)"
        };
        clause = if rho_2 > 0.0 || rho_3 > 0.0 {
            format!("{base}, with shear (6.2.8/6.2.10)")
        } else {
            base.to_string()
        };
    }
    SectionCheck {
        class,
        axial,
        shear_2,
        shear_3,
        rho_2,
        rho_3,
        mv_y_rd,
        mv_z_rd,
        mn_y_rd,
        mn_z_rd,
        bending,
        ratio: governing,
        clause,
    }
}

/// Biaxial criterion (My/MN,y)^α + (Mz/MN,z)^β ≤ 1 (6.41), reported as the
/// larger of the left-hand side and the single-axis ratios so that it is
/// continuous with the uniaxial case and fails exactly when (6.41) fails.
fn biaxial(my: f64, mn_y: f64, mz: f64, mn_z: f64, alpha: f64, beta: f64) -> f64 {
    let ry = ratio(my, mn_y);
    let rz = ratio(mz, mn_z);
    ry.max(rz).max(ry.powf(alpha) + rz.powf(beta))
}
