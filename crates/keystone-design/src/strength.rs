//! Nominal and available member strengths to AISC 360-16 chapters D, E, F and G.
//!
//! Each function returns the nominal strength together with the resistance
//! factor φ (LRFD) and safety factor Ω (ASD) of the governing limit state,
//! and an identifier of the equation or clause that produced it. Functions
//! return `Err` with a reason for cases outside the implemented scope instead
//! of returning an unconservative value.

use crate::params::DesignMethod;
use crate::section::{Classification, ElementClass, SteelSection, SteelShape};
use serde::Serialize;
use std::f64::consts::PI;

/// Local axis about which a member bends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BendingAxis {
    /// Bending about local 3 (moment M3).
    Axis33,
    /// Bending about local 2 (moment M2).
    Axis22,
}

// ---------------------------------------------------------------------------
// Tension (chapter D)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TensionStrength {
    /// Yielding on the gross section, Fy·Ag (D2-1).
    pub pn_yield: f64,
    /// Rupture on the effective net section, Fu·Ae (D2-2).
    pub pn_rupture: f64,
    /// Governing nominal strength.
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    pub equation: &'static str,
}

/// AISC 360-16 D2: the smaller available strength of gross yielding and net rupture.
pub fn tension(sec: &SteelSection, net_area_ratio: f64, method: DesignMethod) -> TensionStrength {
    let ag = sec.area();
    let pn_yield = sec.fy * ag;
    // A material without Fu cannot rupture-check; yielding alone then governs.
    let pn_rupture = if sec.fu > 0.0 {
        sec.fu * net_area_ratio * ag
    } else {
        f64::INFINITY
    };
    let yield_avail = method.available(pn_yield, 0.90, 1.67);
    let rupture_avail = method.available(pn_rupture, 0.75, 2.00);
    if rupture_avail < yield_avail {
        TensionStrength {
            pn_yield,
            pn_rupture,
            nominal: pn_rupture,
            phi: 0.75,
            omega: 2.00,
            available: rupture_avail,
            equation: "D2-2 tensile rupture",
        }
    } else {
        TensionStrength {
            pn_yield,
            pn_rupture,
            nominal: pn_yield,
            phi: 0.90,
            omega: 1.67,
            available: yield_avail,
            equation: "D2-1 tensile yielding",
        }
    }
}

// ---------------------------------------------------------------------------
// Compression (chapter E)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompressionStrength {
    /// Effective lengths for buckling about local 3, local 2, and for torsion.
    pub lc33: f64,
    pub lc22: f64,
    pub lcz: f64,
    /// Lc/r about local 3 and local 2.
    pub slenderness_33: f64,
    pub slenderness_22: f64,
    /// Elastic buckling stresses: flexural about 3 and 2 (E3-4), and the
    /// torsional / flexural-torsional value (E4) where it applies.
    pub fe_33: f64,
    pub fe_22: f64,
    pub fe_torsional: Option<f64>,
    /// Governing elastic buckling stress.
    pub fe: f64,
    /// Critical stress (E3-2 or E3-3).
    pub fcr: f64,
    /// Effective area (equals Ag unless an element is slender, E7).
    pub ae: f64,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    /// Buckling mode and equation, e.g. "E3 flexural buckling (E3-2)".
    pub equation: String,
}

fn euler_stress(e: f64, slenderness: f64) -> f64 {
    if slenderness > 0.0 {
        PI * PI * e / (slenderness * slenderness)
    } else {
        f64::INFINITY
    }
}

/// Critical stress from the elastic buckling stress: the inelastic branch
/// while Fy/Fe ≤ 2.25 (E3-2), the elastic branch beyond (E3-3).
pub fn critical_stress(fy: f64, fe: f64) -> (f64, &'static str) {
    if fy / fe <= 2.25 {
        (0.658f64.powf(fy / fe) * fy, "E3-2")
    } else {
        (0.877 * fe, "E3-3")
    }
}

/// AISC 360-16 E3 / E4 / E7 compressive strength. `lc33`, `lc22` are the
/// effective lengths for flexural buckling about local 3 and 2, `lcz` for
/// torsional buckling.
pub fn compression(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
) -> Result<CompressionStrength, String> {
    let p = &sec.props;
    let ag = p.area;
    let (e, fy) = (sec.e, sec.fy);
    let slenderness_33 = lc33 / sec.r33();
    let slenderness_22 = lc22 / sec.r22();
    let fe_33 = euler_stress(e, slenderness_33);
    let fe_22 = euler_stress(e, slenderness_22);

    // E4: torsional buckling of doubly symmetric I (E4-2) and
    // flexural-torsional buckling of channels (E4-5, with the axis of symmetry
    // being local 3 for a channel). Closed and solid sections are not
    // susceptible (E4 scope).
    let warping_term = |cw: f64| {
        if lcz > 0.0 {
            PI * PI * e * cw / (lcz * lcz)
        } else {
            f64::INFINITY
        }
    };
    let fe_torsional = match sec.shape {
        SteelShape::I { .. } => Some((warping_term(sec.cw) + sec.g * p.torsion) / (p.i33 + p.i22)),
        SteelShape::Channel { .. } => {
            let ro2 = sec.xo * sec.xo + (p.i33 + p.i22) / ag;
            let h = 1.0 - sec.xo * sec.xo / ro2;
            let fez = (warping_term(sec.cw) + sec.g * p.torsion) / (ag * ro2);
            let fes = fe_33;
            if fez.is_infinite() || fes.is_infinite() {
                Some(fez.min(fes))
            } else {
                let sum = fes + fez;
                Some(sum / (2.0 * h) * (1.0 - (1.0 - 4.0 * fes * fez * h / (sum * sum)).sqrt()))
            }
        }
        _ => None,
    };

    let mut fe = fe_33.min(fe_22);
    let mut mode = "E3 flexural buckling";
    if let Some(ft) = fe_torsional {
        if ft < fe {
            fe = ft;
            mode = match sec.shape {
                SteelShape::Channel { .. } => "E4 flexural-torsional buckling",
                _ => "E4 torsional buckling",
            };
        }
    }
    let (fcr, branch) = if fe.is_infinite() {
        (fy, "E3-2")
    } else {
        critical_stress(fy, fe)
    };

    let (ae, slender_note) = if class.has_slender_compression_element() {
        (effective_area(sec, class, fcr)?, ", E7 slender elements")
    } else {
        (ag, "")
    };
    let nominal = fcr * ae;
    Ok(CompressionStrength {
        lc33,
        lc22,
        lcz,
        slenderness_33,
        slenderness_22,
        fe_33,
        fe_22,
        fe_torsional,
        fe,
        fcr,
        ae,
        nominal,
        phi: 0.90,
        omega: 1.67,
        available: method.available(nominal, 0.90, 1.67),
        equation: format!("{mode} ({branch}{slender_note})"),
    })
}

/// E7.1 effective width of one slender element: unchanged while
/// λ ≤ λr·√(Fy/Fcr) (E7-2), otherwise reduced by E7-3 with the elastic local
/// buckling stress Fel = (c2·λr/λ)²·Fy (E7-5). `c1`, `c2` are the imperfection
/// adjustment factors of Table E7.1.
pub fn effective_width(b: f64, t: f64, lambda_r: f64, c1: f64, c2: f64, fy: f64, fcr: f64) -> f64 {
    let lambda = b / t;
    if lambda <= lambda_r * (fy / fcr).sqrt() {
        return b;
    }
    let fel = (c2 * lambda_r / lambda).powi(2) * fy;
    let k = (fel / fcr).sqrt();
    (b * (1.0 - c1 * k) * k).clamp(0.0, b)
}

/// E7 effective area at the critical stress `fcr`.
fn effective_area(sec: &SteelSection, class: &Classification, fcr: f64) -> Result<f64, String> {
    let ag = sec.area();
    let fy = sec.fy;
    let lr = |name: &str| {
        Classification::element(&class.compression, name)
            .map(|e| e.lambda_r)
            .unwrap_or(0.0)
    };
    // Table E7.1 factors.
    const STIFFENED: (f64, f64) = (0.18, 1.31);
    const HSS_WALL: (f64, f64) = (0.20, 1.38);
    const UNSTIFFENED: (f64, f64) = (0.22, 1.49);
    let loss = |b: f64, t: f64, lambda_r: f64, c: (f64, f64)| {
        (b - effective_width(b, t, lambda_r, c.0, c.1, fy, fcr)) * t
    };
    let ae = match sec.shape {
        SteelShape::I { bf, tf, tw, .. } => {
            ag - 4.0 * loss(bf / 2.0, tf, lr("flange"), UNSTIFFENED)
                - loss(sec.web_height(), tw, lr("web"), STIFFENED)
        }
        SteelShape::Channel { bf, tf, tw, .. } => {
            ag - 2.0 * loss(bf, tf, lr("flange"), UNSTIFFENED)
                - loss(sec.web_height(), tw, lr("web"), STIFFENED)
        }
        SteelShape::Tube { tf, tw, .. } => {
            let (b_flat, h_flat) = sec.tube_flats();
            ag - 2.0 * loss(b_flat, tf, lr("flange"), HSS_WALL)
                - 2.0 * loss(h_flat, tw, lr("web"), HSS_WALL)
        }
        SteelShape::Pipe { od, t } => {
            // E7.2(c): round HSS between 0.11E/Fy and 0.45E/Fy.
            let dt = od / t;
            let e_fy = sec.e / fy;
            if dt > 0.45 * e_fy {
                return Err(format!(
                    "round HSS D/t = {dt:.1} exceeds 0.45E/Fy = {:.1}: slender pipe compression not supported",
                    0.45 * e_fy
                ));
            }
            (0.038 * e_fy / dt + 2.0 / 3.0) * ag
        }
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => ag,
    };
    Ok(ae.min(ag))
}

// ---------------------------------------------------------------------------
// Flexure (chapter F)
// ---------------------------------------------------------------------------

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

/// Candidate limit-state values; the smallest governs.
struct Limits(Vec<(f64, &'static str)>);

impl Limits {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn add(&mut self, value: f64, eq: &'static str) {
        self.0.push((value, eq));
    }
    fn governing(&self) -> (f64, &'static str) {
        self.0
            .iter()
            .copied()
            .fold((f64::INFINITY, ""), |a, b| if b.0 < a.0 { b } else { a })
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
    let mut out = match (sec.shape, axis) {
        (SteelShape::I { .. } | SteelShape::Channel { .. }, BendingAxis::Axis33) => {
            major_i(sec, class, lb, cb)?
        }
        (SteelShape::I { .. } | SteelShape::Channel { .. }, BendingAxis::Axis22) => {
            minor_i(sec, class)
        }
        (SteelShape::Tube { .. }, _) => tube(sec, class, axis, lb, cb)?,
        (SteelShape::Pipe { .. }, _) => pipe(sec, class)?,
        (SteelShape::Bar { .. } | SteelShape::Rod { .. }, _) => solid(sec, axis, lb, cb),
    };
    out.axis = axis;
    out.lb = lb;
    out.cb = cb;
    out.phi = 0.90;
    out.omega = 1.67;
    out.available = method.available(out.nominal, 0.90, 1.67);
    Ok(out)
}

fn result(mp: f64, lp: Option<f64>, lr: Option<f64>, limits: &Limits) -> FlexureStrength {
    let (nominal, equation) = limits.governing();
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

/// Major-axis (M3) flexure of I-shapes and channels: F2 to F5.
fn major_i(
    sec: &SteelSection,
    class: &Classification,
    lb: f64,
    cb: f64,
) -> Result<FlexureStrength, String> {
    let (d, bf, tf, tw, is_channel) = match sec.shape {
        SteelShape::I { d, bf, tf, tw } => (d, bf, tf, tw, false),
        SteelShape::Channel { d, bf, tf, tw } => (d, bf, tf, tw, true),
        _ => unreachable!(),
    };
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let sx = p.s33;
    let mp = fy * p.z33;
    let ho = d - tf;
    let flange = Classification::element(&class.flexure_33, "flange").expect("flange classified");
    let web = Classification::element(&class.flexure_33, "web").expect("web classified");
    let mut limits = Limits::new();

    if is_channel && (flange.class != ElementClass::Compact || web.class != ElementClass::Compact) {
        return Err(
            "channel with noncompact or slender elements in major-axis flexure: not supported"
                .into(),
        );
    }

    match web.class {
        ElementClass::Compact | ElementClass::Nonslender => {
            // F2 (compact) / F3 (noncompact or slender flange), compact web.
            limits.add(mp, "F2-1 yielding");
            let ry = sec.r22();
            let lp = 1.76 * ry * sec.root_e_fy(); // F2-5
            let c = if is_channel {
                ho / 2.0 * (p.i22 / sec.cw).sqrt()
            } else {
                1.0
            }; // F2-8
            let rts = ((p.i22 * sec.cw).sqrt() / sx).sqrt(); // F2-7
            let jc = p.torsion * c / (sx * ho);
            let k = 0.7 * fy / e;
            let lr = 1.95 * rts / k * (jc + (jc * jc + 6.76 * k * k).sqrt()).sqrt(); // F2-6
            if lb > lp {
                if lb <= lr {
                    limits.add(
                        ltb_linear(cb, mp, 0.7 * fy * sx, lb, lp, lr).min(mp),
                        "F2-2 LTB (inelastic)",
                    );
                } else {
                    let s = lb / rts;
                    let fcr = cb * PI * PI * e / (s * s) * (1.0 + 0.078 * jc * s * s).sqrt(); // F2-4
                    limits.add((fcr * sx).min(mp), "F2-3 LTB (elastic)");
                }
            }
            match flange.class {
                ElementClass::Noncompact => limits.add(
                    lb_linear(
                        mp,
                        0.7 * fy * sx,
                        flange.ratio,
                        flange.lambda_p.unwrap_or(0.0),
                        flange.lambda_r,
                    ),
                    "F3-1 flange local buckling",
                ),
                ElementClass::Slender => {
                    let kc = kc_factor(sec.web_height() / tw);
                    limits.add(
                        0.9 * e * kc * sx / (flange.ratio * flange.ratio),
                        "F3-2 flange local buckling",
                    );
                }
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits))
        }
        ElementClass::Noncompact => {
            // F4: doubly symmetric I with a noncompact web (Sxt = Sxc, Iyc/Iy = 0.5).
            let myc = fy * sx;
            let mp_cap = mp.min(1.6 * myc);
            let hc = sec.web_height();
            let lambda_w = hc / tw;
            let (lpw, lrw) = (web.lambda_p.unwrap_or(0.0), web.lambda_r);
            // Web plastification factor (F4-9b; λw > λpw here by classification).
            let rpc = lb_linear(mp_cap / myc, 1.0, lambda_w, lpw, lrw).min(mp_cap / myc);
            let fl = 0.7 * fy; // Sxt/Sxc = 1 ≥ 0.7
            let aw = hc * tw / (bf * tf);
            let rt = bf / (12.0 * (1.0 + aw / 6.0)).sqrt();
            let lp = 1.1 * rt * sec.root_e_fy();
            let jt = p.torsion / (sx * ho);
            let k = fl / e;
            let lr = 1.95 * rt / k * (jt + (jt * jt + 6.76 * k * k).sqrt()).sqrt();
            let m_cfy = rpc * myc;
            limits.add(m_cfy, "F4-1 compression flange yielding");
            if lb > lp {
                if lb <= lr {
                    limits.add(
                        ltb_linear(cb, m_cfy, fl * sx, lb, lp, lr).min(m_cfy),
                        "F4.2 LTB (inelastic)",
                    );
                } else {
                    let s = lb / rt;
                    let fcr = cb * PI * PI * e / (s * s) * (1.0 + 0.078 * jt * s * s).sqrt();
                    limits.add((fcr * sx).min(m_cfy), "F4.2 LTB (elastic)");
                }
            }
            match flange.class {
                ElementClass::Noncompact => limits.add(
                    lb_linear(
                        m_cfy,
                        fl * sx,
                        flange.ratio,
                        flange.lambda_p.unwrap_or(0.0),
                        flange.lambda_r,
                    ),
                    "F4.3 flange local buckling",
                ),
                ElementClass::Slender => limits.add(
                    0.9 * e * kc_factor(lambda_w) * sx / (flange.ratio * flange.ratio),
                    "F4.3 flange local buckling",
                ),
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits))
        }
        ElementClass::Slender => {
            // F5: doubly symmetric I with a slender web.
            let hc = sec.web_height();
            let aw = (hc * tw / (bf * tf)).min(10.0);
            let rpg =
                (1.0 - aw / (1200.0 + 300.0 * aw) * (hc / tw - 5.7 * sec.root_e_fy())).min(1.0); // F5-6
            let rt = bf / (12.0 * (1.0 + aw / 6.0)).sqrt();
            let lp = 1.1 * rt * sec.root_e_fy();
            let lr = PI * rt * (e / (0.7 * fy)).sqrt();
            limits.add(rpg * fy * sx, "F5-1 compression flange yielding");
            if lb > lp {
                let (fcr, eq) = if lb <= lr {
                    (
                        cb * (fy - 0.3 * fy * (lb - lp) / (lr - lp)),
                        "F5.2 LTB (inelastic)",
                    )
                } else {
                    (cb * PI * PI * e / (lb / rt).powi(2), "F5.2 LTB (elastic)")
                };
                limits.add(rpg * fcr.min(fy) * sx, eq);
            }
            match flange.class {
                ElementClass::Noncompact => {
                    let fcr = fy
                        - 0.3 * fy * (flange.ratio - flange.lambda_p.unwrap_or(0.0))
                            / (flange.lambda_r - flange.lambda_p.unwrap_or(0.0));
                    limits.add(rpg * fcr * sx, "F5.3 flange local buckling");
                }
                ElementClass::Slender => {
                    let fcr = 0.9 * e * kc_factor(hc / tw) / (flange.ratio * flange.ratio);
                    limits.add(rpg * fcr * sx, "F5.3 flange local buckling");
                }
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits))
        }
    }
}

/// kc = 4/√(h/tw) bounded to [0.35, 0.76] (Table B4.1b note).
fn kc_factor(h_tw: f64) -> f64 {
    (4.0 / h_tw.sqrt()).clamp(0.35, 0.76)
}

/// F6: minor-axis (M2) flexure of I-shapes and channels.
fn minor_i(sec: &SteelSection, class: &Classification) -> FlexureStrength {
    let p = &sec.props;
    let fy = sec.fy;
    let sy = p.s22;
    let mp = fy * p.z22;
    let mp_cap = mp.min(1.6 * fy * sy); // F6-1
    let flange = Classification::element(&class.flexure_22, "flange").expect("flange classified");
    let mut limits = Limits::new();
    limits.add(mp_cap, "F6-1 yielding");
    match flange.class {
        ElementClass::Noncompact => limits.add(
            lb_linear(
                mp_cap,
                0.7 * fy * sy,
                flange.ratio,
                flange.lambda_p.unwrap_or(0.0),
                flange.lambda_r,
            ),
            "F6-2 flange local buckling",
        ),
        ElementClass::Slender => {
            let fcr = 0.69 * sec.e / (flange.ratio * flange.ratio); // F6-4
            limits.add(fcr * sy, "F6-3 flange local buckling");
        }
        _ => {}
    }
    result(mp, None, None, &limits)
}

/// F7: rectangular HSS about either axis.
fn tube(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
) -> Result<FlexureStrength, String> {
    let SteelShape::Tube { d, b, tf, tw } = sec.shape else {
        unreachable!()
    };
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let (b_flat, h_flat) = sec.tube_flats();
    // Geometry in the bending plane: total height, flange thickness and flat
    // width, section moduli, radius about the other axis, and whether this
    // is the major axis.
    let (height, t_flange, flange_flat, i, s, z, r_other, major, list) = match axis {
        BendingAxis::Axis33 => (
            d,
            tf,
            b_flat,
            p.i33,
            p.s33,
            p.z33,
            sec.r22(),
            d > b,
            &class.flexure_33,
        ),
        BendingAxis::Axis22 => (
            b,
            tw,
            h_flat,
            p.i22,
            p.s22,
            p.z22,
            sec.r33(),
            b > d,
            &class.flexure_22,
        ),
    };
    let flange = Classification::element(list, "flange").expect("flange classified");
    let web = Classification::element(list, "web").expect("web classified");
    if web.class == ElementClass::Slender {
        return Err("rectangular HSS with a slender web in flexure: not supported".into());
    }
    let mp = fy * z;
    let my = fy * s;
    let root_fy_e = (fy / e).sqrt();
    let mut limits = Limits::new();
    limits.add(mp, "F7-1 yielding");
    match flange.class {
        ElementClass::Noncompact => limits.add(
            (mp - (mp - my) * (3.57 * flange.ratio * root_fy_e - 4.0)).min(mp),
            "F7-2 flange local buckling",
        ),
        ElementClass::Slender => {
            // F7-4 effective width of the compression flange, then Se.
            let be = (1.92 * t_flange / root_fy_e * (1.0 - 0.38 / flange.ratio / root_fy_e))
                .min(flange_flat);
            let se = reduced_modulus(i, p.area, height, t_flange, flange_flat - be);
            limits.add(fy * se, "F7-3 flange local buckling");
        }
        _ => {}
    }
    if web.class == ElementClass::Noncompact {
        limits.add(
            (mp - (mp - my) * (0.305 * web.ratio * root_fy_e - 0.738)).min(mp),
            "F7-6 web local buckling",
        );
    }
    let (mut lp_out, mut lr_out) = (None, None);
    if major {
        // F7.4 lateral-torsional buckling (major axis only).
        let ja = (p.torsion * p.area).sqrt();
        let lp = 0.13 * e * r_other * ja / mp;
        let lr = 2.0 * e * r_other * ja / (0.7 * fy * s);
        if lb > lp {
            if lb <= lr {
                limits.add(
                    ltb_linear(cb, mp, 0.7 * fy * s, lb, lp, lr).min(mp),
                    "F7-10 LTB (inelastic)",
                );
            } else {
                limits.add(
                    (2.0 * e * cb * ja / (lb / r_other)).min(mp),
                    "F7-11 LTB (elastic)",
                );
            }
        }
        lp_out = Some(lp);
        lr_out = Some(lr);
    }
    Ok(result(mp, lp_out, lr_out, &limits))
}

/// Elastic section modulus after removing a strip of width `removed` and
/// thickness `t` from the compression face of a symmetric section of total
/// `height` (I and A about the original centroid). Uses the extreme fibre
/// furthest from the shifted neutral axis.
fn reduced_modulus(i: f64, area: f64, height: f64, t: f64, removed: f64) -> f64 {
    let a_rem = removed * t;
    let y_rem = height / 2.0 - t / 2.0;
    let a_eff = area - a_rem;
    let shift = a_rem * y_rem / a_eff; // neutral axis moves away from the compression face
    let i_eff = i - (removed * t.powi(3) / 12.0 + a_rem * y_rem * y_rem) - a_eff * shift * shift;
    i_eff / (height / 2.0 + shift)
}

/// F8: round HSS.
fn pipe(sec: &SteelSection, class: &Classification) -> Result<FlexureStrength, String> {
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let wall = &class.flexure_33[0];
    let dt = wall.ratio;
    if dt > 0.45 * e / fy {
        return Err(format!(
            "round HSS D/t = {dt:.1} exceeds 0.45E/Fy: flexure not supported (F8 scope)"
        ));
    }
    let mp = fy * p.z33;
    let mut limits = Limits::new();
    limits.add(mp, "F8-1 yielding");
    match wall.class {
        ElementClass::Noncompact => {
            limits.add((0.021 * e / dt + fy) * p.s33, "F8-2 local buckling")
        }
        ElementClass::Slender => limits.add(0.33 * e / dt * p.s33, "F8-3 local buckling"),
        _ => {}
    }
    Ok(result(mp, None, None, &limits))
}

/// F11: solid rectangular and round bars.
fn solid(sec: &SteelSection, axis: BendingAxis, lb: f64, cb: f64) -> FlexureStrength {
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let (z, s) = match axis {
        BendingAxis::Axis33 => (p.z33, p.s33),
        BendingAxis::Axis22 => (p.z22, p.s22),
    };
    let mp = fy * z;
    let mp_cap = mp.min(1.6 * fy * s); // F11-1
    let mut limits = Limits::new();
    limits.add(mp_cap, "F11-1 yielding");
    // LTB of a rectangular bar bent about its major axis: depth in the plane
    // of bending `dd`, thickness `tt`.
    let ltb = match (sec.shape, axis) {
        (SteelShape::Bar { d, b }, BendingAxis::Axis33) if d > b => Some((d, b)),
        (SteelShape::Bar { d, b }, BendingAxis::Axis22) if b > d => Some((b, d)),
        _ => None,
    };
    if let Some((dd, tt)) = ltb {
        let x = lb * dd / (tt * tt);
        if x > 0.08 * e / fy {
            let my = fy * s;
            if x <= 1.9 * e / fy {
                limits.add(
                    (cb * (1.52 - 0.274 * x * fy / e) * my).min(mp_cap),
                    "F11-2 LTB (inelastic)",
                );
            } else {
                let fcr = 1.9 * e * cb / x; // F11-4
                limits.add((fcr * s).min(mp_cap), "F11-3 LTB (elastic)");
            }
        }
    }
    result(mp, None, None, &limits)
}

// ---------------------------------------------------------------------------
// Shear (chapter G)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShearStrength {
    /// Shear area used (Aw or Ag/2).
    pub area: f64,
    /// Web shear strength coefficient (Cv1 or Cv2), or Fcr/(0.6Fy) for round HSS.
    pub cv: f64,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    pub equation: &'static str,
}

/// G2.2 web shear buckling coefficient Cv2 for slenderness `h_t` and plate
/// buckling coefficient `kv`.
pub fn cv2(h_t: f64, kv: f64, e: f64, fy: f64) -> f64 {
    let a = (kv * e / fy).sqrt();
    if h_t <= 1.10 * a {
        1.0
    } else if h_t <= 1.37 * a {
        1.10 * a / h_t
    } else {
        1.51 * kv * e / (h_t * h_t * fy)
    }
}

/// Shear strength for shear along local 2 (`Axis33`, i.e. accompanying M3) or
/// along local 3 (`Axis22`). `length` is the member length (used as Lv for
/// round HSS, which is conservative).
pub fn shear(
    sec: &SteelSection,
    axis: BendingAxis,
    length: f64,
    method: DesignMethod,
) -> ShearStrength {
    let (e, fy) = (sec.e, sec.fy);
    let make = |area: f64, cv: f64, nominal: f64, phi: f64, omega: f64, equation: &'static str| {
        ShearStrength {
            area,
            cv,
            nominal,
            phi,
            omega,
            available: method.available(nominal, phi, omega),
            equation,
        }
    };
    match (sec.shape, axis) {
        (SteelShape::I { d, tw, .. } | SteelShape::Channel { d, tw, .. }, BendingAxis::Axis33) => {
            // G2.1: web shear, Aw = d·tw, no transverse stiffeners (kv = 5.34).
            let aw = d * tw;
            let h_tw = sec.web_height() / tw;
            let rolled_i = matches!(sec.shape, SteelShape::I { .. });
            if rolled_i && h_tw <= 2.24 * sec.root_e_fy() {
                make(
                    aw,
                    1.0,
                    0.6 * fy * aw,
                    1.00,
                    1.50,
                    "G2-1 web shear (G2.1(a), Cv1 = 1)",
                )
            } else {
                let kv = 5.34;
                let a = 1.10 * (kv * e / fy).sqrt();
                let cv1 = if h_tw <= a { 1.0 } else { a / h_tw };
                make(
                    aw,
                    cv1,
                    0.6 * fy * aw * cv1,
                    0.90,
                    1.67,
                    "G2-1 web shear (G2.1(b))",
                )
            }
        }
        (
            SteelShape::I { bf, tf, .. } | SteelShape::Channel { bf, tf, .. },
            BendingAxis::Axis22,
        ) => {
            // G6: two flanges, b = half flange width for I, full width for channels, kv = 1.2.
            let b = if matches!(sec.shape, SteelShape::I { .. }) {
                bf / 2.0
            } else {
                bf
            };
            let cv = cv2(b / tf, 1.2, e, fy);
            let area = 2.0 * bf * tf;
            make(
                area,
                cv,
                0.6 * fy * area * cv,
                0.90,
                1.67,
                "G6-1 flange shear",
            )
        }
        (SteelShape::Tube { tf, tw, .. }, _) => {
            // G4: two webs parallel to the shear, kv = 5.
            let (b_flat, h_flat) = sec.tube_flats();
            let (h, t) = match axis {
                BendingAxis::Axis33 => (h_flat, tw),
                BendingAxis::Axis22 => (b_flat, tf),
            };
            let aw = 2.0 * h * t;
            let cv = cv2(h / t, 5.0, e, fy);
            make(aw, cv, 0.6 * fy * aw * cv, 0.90, 1.67, "G4-1 HSS shear")
        }
        (SteelShape::Pipe { od, t }, _) => {
            // G5 with Lv taken as the member length.
            let dt = od / t;
            let lv = length.max(od);
            let f1 = 1.60 * e / ((lv / od).sqrt() * dt.powf(1.25));
            let f2 = 0.78 * e / dt.powf(1.5);
            let fcr = f1.max(f2).min(0.6 * fy);
            let area = sec.area() / 2.0;
            make(
                area,
                fcr / (0.6 * fy),
                fcr * area,
                0.90,
                1.67,
                "G5-1 round HSS shear",
            )
        }
        (SteelShape::Bar { .. } | SteelShape::Rod { .. }, _) => {
            // Solid bars are not covered by chapter G; Keystone uses 0.6·Fy on
            // the section's shear area.
            let area = match axis {
                BendingAxis::Axis33 => sec.props.as2,
                BendingAxis::Axis22 => sec.props.as3,
            };
            make(
                area,
                1.0,
                0.6 * fy * area,
                0.90,
                1.67,
                "0.6FyAv (solid section, Keystone)",
            )
        }
    }
}
