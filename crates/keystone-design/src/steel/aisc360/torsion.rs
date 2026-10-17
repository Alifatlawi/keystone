//! Torsion (AISC 360-16 / 360-22 Section H3), switched on per member with
//! [`crate::steel::aisc360::params::SteelDesignParams::torsion`].
//!
//! * **Round and rectangular HSS (H3.1, H3.2).** Tn = Fcr·C (H3-1) with Fcr
//!   from H3-2a/b (round, not above 0.6Fy) or H3-3 to H3-5 (rectangular, h
//!   the flat width of B4.1b(d)); φT = 0.90, ΩT = 1.67. C of a round HSS is
//!   the exact π(D⁴ − Di⁴)/(16·D) (Commentary C-H3-1, the value the AISC
//!   Manual tabulates); of a rectangular HSS the Specification's user-note
//!   value 2(B − t)(H − t)t − 4.5(4 − π)t³ (outside corner radius taken as
//!   2t). When Tr ≤ 0.2Tc the torsion is neglected and H1 applies; above it
//!   H3-6, (Pr/Pc + Mr33/Mc33 + Mr22/Mc22) + (Vr/Vc + Tr/Tc)² ≤ 1, with Vr/Vc
//!   the larger of the two axes (stated in 360-22 H3.2; 360-16 writes one
//!   axis and is evaluated the same way).
//! * **Other shapes (H3.3).** Stresses by elastic analysis, AISC Design
//!   Guide 9 (Seaburg and Carter, 1997): pure torsion shear τt = G·t·φ'
//!   (DG9 4.1), warping shear τw = E·Sw·φ'''/t (4.2a) and warping normal
//!   stress σw = E·Wno·φ'' (4.3a) for I-shapes and channels; single angles,
//!   tees and double angles carry torsion by pure torsion alone (DG9 3.2, 4.2,
//!   4.3: warping stresses are negligible), as do solid bars. The stresses are
//!   added to the flexural and axial stresses (DG9 4.6.1): the normal stress
//!   |P|/A + |M33|/S33 + |M22|/S22 + |σw| at the flange tips (exact for
//!   I-shapes, whose four tips include one where all terms add; an upper
//!   bound for channels) and, per element, the shear stress τt + τw + τb.
//!   Limit states (H3-7 to H3-9): normal stress ≤ φT·min(Fy, Fcr) with the
//!   buckling stress Fcr = Mn33/S33 of Chapter F at the point (as AISC Design
//!   Example H.6 does), shear stress ≤ φT·0.6Fy. Member buckling under axial
//!   force stays with H1.
//!
//! The twist derivatives come from the warping torsion equation
//! GJ·φ' − ECw·φ''' = T(x) with T(x) the torque diagram of the analysis (the
//! frame element carries St Venant torsion only, so the total torque is
//! statically the analysis torque; exact when the member's torsion is
//! statically determinate, otherwise the St Venant split of the end torques is
//! kept). Between output stations T is linear; at point-load stations it may
//! jump (the analysis gives the value just past the load, the value before it
//! is extrapolated from the previous interval). The equation is solved
//! exactly: ψ = φ' = T/GJ plus decaying exponentials at every kink and jump,
//! plus A·e^(−x/a) + B·e^(−(L−x)/a) for the end conditions (warping free:
//! φ'' = 0; fixed: φ' = 0), a = √(ECw/GJ). This reproduces the closed-form
//! cases of DG9 Appendix B for the same loading.

use crate::steel::aisc360::interaction::Interaction;
use crate::steel::aisc360::params::{DesignMethod, WarpingRestraint};
use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::{Tr, available_traced};
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;
use std::f64::consts::PI;

use TraceUnit as U;

/// Available torsional strength of a round or rectangular HSS (H3.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TorsionalStrength {
    /// HSS torsional constant C.
    pub c: f64,
    pub fcr: f64,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    /// Equation of Fcr ("H3-2a", "H3-3", …).
    pub equation: &'static str,
}

/// Torsion at one point of a member: the governing torsion ratio and how it
/// was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TorsionAtPoint {
    /// Required torsional strength |Tr|.
    pub tr: f64,
    /// HSS: Tr/Tc. Open shapes: the normal-stress ratio.
    pub normal: f64,
    /// Open shapes: the shear-stress ratio (0 for HSS).
    pub shear: f64,
    /// Ratio of this point's torsion check ("H3-6" for HSS replaces H1; for
    /// open shapes max(normal, shear); 0 when torsion is neglected).
    pub ratio: f64,
    pub equation: &'static str,
}

fn quotient(demand: f64, capacity: f64) -> f64 {
    if demand == 0.0 {
        0.0
    } else if capacity > 0.0 {
        demand / capacity
    } else {
        f64::INFINITY
    }
}

// ---------------------------------------------------------------------------
// HSS (H3.1, H3.2)
// ---------------------------------------------------------------------------

/// Whether `sec` is a round or rectangular HSS (H3.1 and H3.2 apply).
pub fn is_hss(sec: &SteelSection) -> bool {
    matches!(sec.shape, SteelShape::Tube { .. } | SteelShape::Pipe { .. })
}

/// H3.1 available torsional strength of a round or rectangular HSS of
/// length `length` (AISC 360-16).
pub fn hss_torsional_strength(sec: &SteelSection, length: f64, method: DesignMethod) -> Result<TorsionalStrength, String> {
    hss_torsional_strength_with(sec, length, method, &mut Tr::off())
}

/// [`hss_torsional_strength`] that records the calculation in `trace`.
pub fn hss_torsional_strength_traced(sec: &SteelSection, length: f64, method: DesignMethod, trace: &mut TraceSection) -> Result<TorsionalStrength, String> {
    hss_torsional_strength_with(sec, length, method, &mut Tr::on(trace))
}

pub(crate) fn hss_torsional_strength_with(sec: &SteelSection, length: f64, method: DesignMethod, tr: &mut Tr) -> Result<TorsionalStrength, String> {
    let (e, fy) = (sec.e, sec.fy);
    let cap = 0.6 * fy;
    let (c, fcr, equation) = match sec.shape {
        SteelShape::Pipe { od, t } => {
            let di = od - 2.0 * t;
            let c = tr.value(
                "H3.1",
                "HSS torsional constant, round (Commentary C-H3-1)",
                "C",
                "π·({D}⁴ − {Di}⁴)/(16·{D})",
                &[("D", od, U::Length), ("Di", di, U::Length)],
                PI * (od.powi(4) - di.powi(4)) / (16.0 * od),
                U::SectionModulus,
            );
            let d_t = tr.value("H3.1", "Diameter-to-thickness ratio", "D/t", "{D}/{t}", &[("D", od, U::Length), ("t", t, U::Length)], od / t, U::Dimensionless);
            let l = tr.given("Member length", "L", length, U::Length);
            let fa = if l > 0.0 {
                tr.value(
                    "H3-2a",
                    "Critical stress, torsional buckling of a cylinder of moderate length",
                    "Fcr,a",
                    "1.23·{E}/(√({L}/{D})·{D/t}^(5/4))",
                    &[("E", e, U::Stress), ("L", l, U::Length), ("D", od, U::Length), ("D/t", d_t, U::Dimensionless)],
                    1.23 * e / ((l / od).sqrt() * d_t.powf(1.25)),
                    U::Stress,
                )
            } else {
                f64::INFINITY
            };
            let fb = tr.value(
                "H3-2b",
                "Critical stress, torsional buckling of a long cylinder",
                "Fcr,b",
                "0.60·{E}/{D/t}^(3/2)",
                &[("E", e, U::Stress), ("D/t", d_t, U::Dimensionless)],
                0.60 * e / d_t.powf(1.5),
                U::Stress,
            );
            let larger = fa.max(fb);
            let eq = if fa >= fb { "H3-2a" } else { "H3-2b" };
            let fcr = tr.value(
                "H3.1(a)",
                "Critical stress: the larger of H3-2a and H3-2b, not above 0.6Fy",
                "Fcr",
                "min(max({Fcr,a}, {Fcr,b}), 0.6·{Fy})",
                &[("Fcr,a", fa, U::Stress), ("Fcr,b", fb, U::Stress), ("Fy", fy, U::Stress)],
                larger.min(cap),
                U::Stress,
            );
            (c, fcr, if larger >= cap { "H3.1(a) 0.6Fy" } else { eq })
        }
        SteelShape::Tube { d, b, tf, tw, .. } => {
            let (t_min, t_max) = (tf.min(tw), tf.max(tw));
            if (tf - tw).abs() > 1e-12 * t_max {
                tr.note(|| {
                    "The walls differ in thickness: C uses the thinner wall (the shear flow is the same in \
                     all walls) and the corner allowance of the thicker one."
                        .into()
                });
            }
            tr.note(|| {
                "C from the Specification's user note, 2(B − t)(H − t)t − 4.5(4 − π)t³ (midline area with \
                 an outside corner radius of 2t)."
                    .into()
            });
            let c = tr.value(
                "H3.1",
                "HSS torsional constant, rectangular (user note)",
                "C",
                "2·{t}·[({B} − {tw})·({H} − {tf}) − 2.25·(4 − π)·{tc}²]",
                &[("t", t_min, U::Length), ("B", b, U::Length), ("tw", tw, U::Length), ("H", d, U::Length), ("tf", tf, U::Length), ("tc", t_max, U::Length)],
                2.0 * t_min * ((b - tw) * (d - tf) - 2.25 * (4.0 - PI) * t_max * t_max),
                U::SectionModulus,
            );
            let (flat3, flat2) = sec.tube_flats();
            let ht = (flat3 / tf).max(flat2 / tw);
            let ht = tr.value(
                "H3.1(b)",
                "Flat width over thickness of the more slender wall (B4.1b(d), flat = outside − 3t)",
                "h/t",
                "max(({B} − 3·{tf})/{tf}, ({H} − 3·{tw})/{tw})",
                &[("B", b, U::Length), ("tf", tf, U::Length), ("H", d, U::Length), ("tw", tw, U::Length)],
                ht,
                U::Dimensionless,
            );
            let r = (e / fy).sqrt();
            if ht <= 2.45 * r {
                tr.note(|| "h/t ≤ 2.45√(E/Fy): torsional yielding (H3-3).".into());
                (c, tr.value("H3-3", "Critical stress", "Fcr", "0.6·{Fy}", &[("Fy", fy, U::Stress)], cap, U::Stress), "H3-3")
            } else if ht <= 3.07 * r {
                tr.note(|| "2.45√(E/Fy) < h/t ≤ 3.07√(E/Fy): inelastic torsional buckling (H3-4).".into());
                let v = tr.value(
                    "H3-4",
                    "Critical stress",
                    "Fcr",
                    "0.6·{Fy}·2.45·√({E}/{Fy})/{h/t}",
                    &[("Fy", fy, U::Stress), ("E", e, U::Stress), ("h/t", ht, U::Dimensionless)],
                    0.6 * fy * 2.45 * r / ht,
                    U::Stress,
                );
                (c, v, "H3-4")
            } else if ht <= 260.0 {
                tr.note(|| "3.07√(E/Fy) < h/t ≤ 260: elastic torsional buckling (H3-5).".into());
                let v = tr.value(
                    "H3-5",
                    "Critical stress",
                    "Fcr",
                    "0.458·π²·{E}/{h/t}²",
                    &[("E", e, U::Stress), ("h/t", ht, U::Dimensionless)],
                    0.458 * PI * PI * e / (ht * ht),
                    U::Stress,
                );
                (c, v, "H3-5")
            } else {
                return Err(format!("rectangular HSS with h/t = {ht:.0} > 260 is outside H3.1(b)"));
            }
        }
        _ => return Err("H3.1 applies to round and rectangular HSS only".into()),
    };
    let nominal = tr.value("H3-1", "Nominal torsional strength", "Tn", "{Fcr}·{C}", &[("Fcr", fcr, U::Stress), ("C", c, U::SectionModulus)], fcr * c, U::Moment);
    let available = available_traced(tr, method, "H3.1", "Available torsional strength", "Tc", "Tn", nominal, ("φT", 0.90), ("ΩT", 1.67), U::Moment);
    Ok(TorsionalStrength { c, fcr, nominal, phi: 0.90, omega: 1.67, available, equation })
}

/// H3.2 at one point of an HSS: `None` when Tr ≤ 0.2Tc (torsion neglected,
/// H1 applies), otherwise the H3-6 interaction. `pr_pc`, `m33`, `m22` are
/// the demand ratios of H1; `v2`, `v3` the shear ratios; `tc` the available
/// torsional strength.
#[allow(clippy::too_many_arguments)]
pub fn h3_interaction(pr_pc: f64, m33: f64, m22: f64, v2: f64, v3: f64, tr_abs: f64, tc: f64) -> Option<Interaction> {
    h3_interaction_with(pr_pc, m33, m22, v2, v3, tr_abs, tc, &mut Tr::off())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn h3_interaction_with(pr_pc: f64, m33: f64, m22: f64, v2: f64, v3: f64, tr_abs: f64, tc: f64, tr: &mut Tr) -> Option<Interaction> {
    let t = tr.value("H3.2", "Torsional demand ratio", "Tr/Tc", "|{Tr}|/{Tc}", &[("Tr", tr_abs, U::Moment), ("Tc", tc, U::Moment)], quotient(tr_abs, tc), U::Dimensionless);
    if t <= 0.2 {
        tr.note(|| format!("Tr/Tc = {t:.3} does not exceed 0.2: the torsional effects are neglected and H1 applies (H3.2)."));
        return None;
    }
    tr.note(|| format!("Tr/Tc = {t:.3} exceeds 0.2: equation H3-6 limits the interaction at this point (H3.2)."));
    let v = tr.value(
        "H3.2",
        "Shear demand ratio, the larger of the two axes",
        "Vr/Vc",
        "max({Vr2/Vc2}, {Vr3/Vc3})",
        &[("Vr2/Vc2", v2, U::Dimensionless), ("Vr3/Vc3", v3, U::Dimensionless)],
        v2.max(v3),
        U::Dimensionless,
    );
    let ratio = tr.value(
        "H3-6",
        "Interaction of axial force, flexure, shear and torsion",
        "ratio(H3)",
        "({Pr/Pc} + {Mr33/Mc33} + {Mr22/Mc22}) + ({Vr/Vc} + {Tr/Tc})²",
        &[
            ("Pr/Pc", pr_pc, U::Dimensionless),
            ("Mr33/Mc33", m33, U::Dimensionless),
            ("Mr22/Mc22", m22, U::Dimensionless),
            ("Vr/Vc", v, U::Dimensionless),
            ("Tr/Tc", t, U::Dimensionless),
        ],
        pr_pc + m33 + m22 + (v + t).powi(2),
        U::Dimensionless,
    );
    Some(Interaction { axial: pr_pc, flexure_33: m33, flexure_22: m22, ratio, equation: "H3-6" })
}

// ---------------------------------------------------------------------------
// Warping torsion of open sections (DG9)
// ---------------------------------------------------------------------------

/// Twist derivatives at a point: φ' (rad/m), φ'' (rad/m²), φ''' (rad/m³).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct TwistAt {
    pub d1: f64,
    pub d2: f64,
    /// φ''' (the larger magnitude of the two sides at a torque jump).
    pub d3: f64,
}

#[derive(Debug, Clone, Copy)]
struct Seg {
    x0: f64,
    x1: f64,
    t0: f64,
    slope: f64,
}

impl Seg {
    fn at(&self, x: f64) -> f64 {
        self.t0 + self.slope * (x - self.x0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
}

/// Solution of GJ·ψ − ECw·ψ'' = T(x), ψ = φ'.
struct WarpingSolution {
    segs: Vec<Seg>,
    /// Interior nodes: (x, value jump, slope change).
    nodes: Vec<(f64, f64, f64)>,
    a: f64,
    gj: f64,
    ecw: f64,
    length: f64,
    coef: [f64; 2],
}

impl WarpingSolution {
    fn seg_index(&self, x: f64, side: Side) -> usize {
        let n = self.segs.len();
        let tol = 1e-12 * self.length.max(1.0);
        for (k, s) in self.segs.iter().enumerate() {
            let inside = match side {
                Side::Left => x > s.x0 + tol && x <= s.x1 + tol,
                Side::Right => x >= s.x0 - tol && x < s.x1 - tol,
            };
            if inside {
                return k;
            }
        }
        if x <= self.segs[0].x0 + tol { 0 } else { n - 1 }
    }

    /// (ψ0, ψ0', T, slope) at x on `side`, without the end terms.
    fn base(&self, x: f64, side: Side) -> (f64, f64, f64) {
        let s = self.segs[self.seg_index(x, side)];
        let t = s.at(x);
        let (gj, a) = (self.gj, self.a);
        let tol = 1e-12 * self.length.max(1.0);
        let mut psi = t / gj;
        let mut dpsi = s.slope / gj;
        for &(xj, jump, kink) in &self.nodes {
            let d = x - xj;
            let sg = if d > tol {
                1.0
            } else if d < -tol {
                -1.0
            } else if side == Side::Right {
                1.0
            } else {
                -1.0
            };
            let ex = (-d.abs() / a).exp();
            psi += kink * a / (2.0 * gj) * ex - jump / (2.0 * gj) * sg * ex;
            dpsi += -kink * sg / (2.0 * gj) * ex + jump / (2.0 * gj * a) * ex;
        }
        (psi, dpsi, t)
    }

    fn eval(&self, x: f64, side: Side) -> (f64, f64, f64) {
        let (p0, d0, t) = self.base(x, side);
        let (h1, h2) = ((-x / self.a).exp(), (-(self.length - x) / self.a).exp());
        let psi = p0 + self.coef[0] * h1 + self.coef[1] * h2;
        let dpsi = d0 - self.coef[0] * h1 / self.a + self.coef[1] * h2 / self.a;
        let ddpsi = (self.gj * psi - t) / self.ecw;
        (psi, dpsi, ddpsi)
    }
}

/// φ', φ'' and φ''' at every station of a member of `length` whose torque
/// diagram is `torques` at `stations` (from joint i); `jumps[k]` marks a
/// station at a point load, where the torque may jump. `gj` and `ecw` are
/// G·J and E·Cw; with `ecw` = 0 the member has no warping stiffness and
/// φ' = T/GJ.
pub fn twist_derivatives(
    stations: &[f64],
    torques: &[f64],
    jumps: &[bool],
    length: f64,
    gj: f64,
    ecw: f64,
    restraint: WarpingRestraint,
) -> Vec<TwistAt> {
    let n = stations.len().min(torques.len());
    if n == 0 || !(gj > 0.0) {
        return vec![TwistAt::default(); n];
    }
    if !(ecw > 0.0) || n < 2 || !(length > 0.0) {
        return torques[..n].iter().map(|t| TwistAt { d1: t / gj, d2: 0.0, d3: 0.0 }).collect();
    }
    let a = (ecw / gj).sqrt();
    let tiny = 1e-12 * length;
    let mut segs: Vec<Seg> = Vec::with_capacity(n);
    let mut prev_slope = 0.0;
    for i in 0..n - 1 {
        let (x0, x1) = (stations[i], stations[i + 1]);
        if x1 - x0 <= tiny {
            continue;
        }
        let jump_next = jumps.get(i + 1).copied().unwrap_or(false);
        let slope = if jump_next { prev_slope } else { (torques[i + 1] - torques[i]) / (x1 - x0) };
        segs.push(Seg { x0, x1, t0: torques[i], slope });
        prev_slope = slope;
    }
    if segs.is_empty() {
        return torques[..n].iter().map(|t| TwistAt { d1: t / gj, d2: 0.0, d3: 0.0 }).collect();
    }
    let nodes: Vec<(f64, f64, f64)> =
        segs.windows(2).map(|w| (w[0].x1, w[1].t0 - w[0].at(w[0].x1), w[1].slope - w[0].slope)).collect();
    let (x_start, x_end) = (segs[0].x0, segs[segs.len() - 1].x1);
    let mut sol = WarpingSolution { segs, nodes, a, gj, ecw, length: x_end, coef: [0.0, 0.0] };
    // End conditions on [A, B]: rows of h and h' (x measured from x_start = 0).
    let (fixed_i, fixed_j) = restraint.fixed_ends();
    let row = |sol: &WarpingSolution, x: f64, side: Side, fixed: bool| -> ([f64; 2], f64) {
        let (p0, d0, _) = sol.base(x, side);
        let (h1, h2) = ((-x / a).exp(), (-(sol.length - x) / a).exp());
        if fixed { ([h1, h2], -p0) } else { ([-h1 / a, h2 / a], -d0) }
    };
    let (r1, b1) = row(&sol, x_start, Side::Right, fixed_i);
    let (r2, b2) = row(&sol, x_end, Side::Left, fixed_j);
    let det = r1[0] * r2[1] - r1[1] * r2[0];
    if det.abs() > 0.0 && det.is_finite() {
        sol.coef = [(b1 * r2[1] - r1[1] * b2) / det, (r1[0] * b2 - b1 * r2[0]) / det];
    }
    let node_tol = 1e-9 * length;
    (0..n)
        .map(|k| {
            let x = stations[k];
            let side = if k + 1 == n { Side::Left } else { Side::Right };
            let (psi, dpsi, dd) = sol.eval(x, side);
            let at_jump = sol.nodes.iter().any(|&(xj, jump, _)| (xj - x).abs() <= node_tol && jump != 0.0);
            let d3 = if at_jump {
                let (_, _, other) = sol.eval(x, if side == Side::Left { Side::Right } else { Side::Left });
                if other.abs() > dd.abs() { other } else { dd }
            } else {
                dd
            };
            TwistAt { d1: psi, d2: dpsi, d3 }
        })
        .collect()
}

/// Section data for the torsional stresses of an open section (DG9).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OpenSection {
    /// I-shapes and channels: warping stresses are computed.
    pub warping: bool,
    /// √(E·Cw/(G·J)), 0 without warping.
    pub a: f64,
    /// Normalised warping function at the flange tip, Wno.
    pub wno: f64,
    /// Largest warping statical moment in the flange and in the web.
    pub sw_flange: f64,
    pub sw_web: f64,
    /// Thickness of the flange and the web elements (legs: the leg along 3 is
    /// the "flange", the leg along 2 the "web").
    pub t_flange: f64,
    pub t_web: f64,
    /// Flexural shear stress per unit shear, τ = V·k: V2 and V3 in the flange
    /// and in the web.
    pub k2_flange: f64,
    pub k3_flange: f64,
    pub k2_web: f64,
    pub k3_web: f64,
}

/// I-shape and channel warping properties from thin-walled theory on the
/// plate centrelines (DG9 3.2.2; h0 = d − tf, b' = bf − tw/2 for channels):
/// (Wno, Sw in the flange, Sw at mid-web).
pub fn warping_properties(sec: &SteelSection) -> Option<(f64, f64, f64)> {
    match sec.shape {
        SteelShape::I { d, bf, tf, .. } => {
            let h0 = d - tf;
            Some((h0 * bf / 4.0, h0 * bf * bf * tf / 16.0, 0.0))
        }
        SteelShape::Channel { d, bf, tf, tw } => {
            let b = bf - tw / 2.0;
            let h = d - tf;
            // Shear centre from the web centreline (as in the section's xo).
            let e = 3.0 * b * b * tf / (6.0 * b * tf + h * tw);
            let wno = (b - e).abs().max(e) * h / 2.0;
            let sw1 = tf * (b - e).powi(2) * h / 4.0;
            let sw2 = tf * h * b / 2.0 * (b / 2.0 - e);
            let sw3 = sw2 - tw * e * h * h / 8.0;
            Some((wno, sw1.max(sw2.abs()), sw3.abs()))
        }
        _ => None,
    }
}

/// The torsional stress data of an open section.
pub fn open_section(sec: &SteelSection) -> OpenSection {
    let p = &sec.props;
    let (i33, i22) = (p.i33, p.i22);
    let warping = warping_properties(sec);
    let a = if warping.is_some() && p.torsion > 0.0 { (sec.e * sec.cw / (sec.g * p.torsion)).sqrt() } else { 0.0 };
    let (wno, sw_f, sw_w) = warping.unwrap_or((0.0, 0.0, 0.0));
    let mut s = OpenSection {
        warping: warping.is_some(),
        a,
        wno,
        sw_flange: sw_f,
        sw_web: sw_w,
        t_flange: 0.0,
        t_web: 0.0,
        k2_flange: 0.0,
        k3_flange: 0.0,
        k2_web: 0.0,
        k3_web: 0.0,
    };
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            let qf = (bf - tw) / 2.0 * tf * (d - tf) / 2.0;
            let qw = bf * tf * (d - tf) / 2.0 + tw * (d / 2.0 - tf).powi(2) / 2.0;
            s.t_flange = tf;
            s.t_web = tw;
            s.k2_flange = qf / (i33 * tf);
            s.k2_web = qw / (i33 * tw);
            s.k3_flange = bf * bf / (8.0 * i22);
        }
        SteelShape::Channel { d, bf, tf, tw } => {
            let qf = (bf - tw) * tf * (d - tf) / 2.0;
            let qw = bf * tf * (d - tf) / 2.0 + tw * (d / 2.0 - tf).powi(2) / 2.0;
            let area = 2.0 * bf * tf + (d - 2.0 * tf) * tw;
            let x_bar = (2.0 * bf * tf * bf / 2.0 + (d - 2.0 * tf) * tw * tw / 2.0) / area;
            s.t_flange = tf;
            s.t_web = tw;
            s.k2_flange = qf / (i33 * tf);
            s.k2_web = qw / (i33 * tw);
            s.k3_flange = (bf - x_bar).powi(2) / (2.0 * i22);
        }
        SteelShape::Tee { d, bf, tf, tw } => {
            let g = crate::steel::aisc360::angles::symmetric_geometry(sec);
            let yc = g.yc;
            let q_na = if yc <= d - tf { tw * yc * yc / 2.0 } else { (d - tf) * tw * (yc - (d - tf) / 2.0) + bf * (yc - (d - tf)).powi(2) / 2.0 };
            s.t_flange = tf;
            s.t_web = tw;
            s.k2_web = q_na / (i33 * tw);
            s.k2_flange = (bf - tw) / 2.0 * tf * (d - tf / 2.0 - yc).abs() / (i33 * tf);
            s.k3_flange = bf * bf / (8.0 * i22);
        }
        SteelShape::DoubleAngle { d, b, tf, tw, s: gap } => {
            let g = crate::steel::aisc360::angles::symmetric_geometry(sec);
            let yc = g.yc.min(d - tf);
            s.t_flange = tf;
            s.t_web = tw;
            s.k2_web = yc * yc / (2.0 * i33);
            s.k3_flange = b * (gap + b) / (2.0 * i22);
        }
        SteelShape::Angle { d, b, tv, th } => {
            s.t_flange = th;
            s.t_web = tv;
            s.k2_web = 1.5 / (d * tv);
            s.k3_flange = 1.5 / (b * th);
        }
        SteelShape::Bar { d, b } => {
            s.t_web = d.min(b);
            s.k2_web = 1.5 / (d * b);
            s.k3_web = 1.5 / (d * b);
        }
        SteelShape::Rod { d } => {
            let area = PI * d * d / 4.0;
            s.t_web = d / 2.0;
            s.k2_web = 4.0 / (3.0 * area);
            s.k3_web = 4.0 / (3.0 * area);
        }
        SteelShape::Tube { .. } | SteelShape::Pipe { .. } => {}
    }
    s
}

/// H3.3 result at one point of an open section.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OpenTorsionCheck {
    /// Normal stress at the flange tips (0 for shapes without warping, which
    /// are not checked for normal stress here).
    pub normal_stress: f64,
    /// Available normal stress φT·Fn (or Fn/ΩT), Fn = min(Fy, Fcr).
    pub normal_available: f64,
    /// Largest element shear stress and its available value.
    pub shear_stress: f64,
    pub shear_available: f64,
    pub normal_ratio: f64,
    pub shear_ratio: f64,
    pub ratio: f64,
    pub equation: &'static str,
}

/// H3.3 stresses and ratios at one point. `forces` = [P, V2, V3, T, M2, M3];
/// `twist` the twist derivatives there; `mn33` the nominal flexural strength
/// about axis 3 at the point (for the buckling stress Fcr = Mn33/S33).
pub fn open_torsion_check(sec: &SteelSection, os: &OpenSection, forces: [f64; 6], twist: TwistAt, mn33: f64, method: DesignMethod) -> OpenTorsionCheck {
    open_torsion_check_with(sec, os, forces, twist, mn33, method, &mut Tr::off())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn open_torsion_check_with(
    sec: &SteelSection,
    os: &OpenSection,
    forces: [f64; 6],
    twist: TwistAt,
    mn33: f64,
    method: DesignMethod,
    tr: &mut Tr,
) -> OpenTorsionCheck {
    let p = &sec.props;
    let (e, g, fy) = (sec.e, sec.g, sec.fy);
    let [pr, v2, v3, t, m2, m3] = forces;
    tr.given("Torsional moment at the point", "Tr", t, U::Moment);
    if os.warping {
        let a = os.a;
        tr.note(|| {
            "Twist derivatives from the warping torsion equation GJ·φ' − ECw·φ''' = T(x) along the \
             member with the analysis torque diagram (see the notes above); they are shown \
             multiplied by powers of a to be free of units."
                .into()
        });
        tr.given("a·φ' (rad)", "a·φ'", a * twist.d1, U::Dimensionless);
        tr.given("a²·φ'' (rad)", "a²·φ''", a * a * twist.d2, U::Dimensionless);
        tr.given("a³·φ''' (rad)", "a³·φ'''", a.powi(3) * twist.d3, U::Dimensionless);
    } else {
        tr.note(|| {
            "No warping stresses for this shape (DG9 3.2, 4.2, 4.3: negligible for single angles, \
             tees and double angles; none for solid bars): the torque is carried by pure torsion, \
             φ' = T/(G·J)."
                .into()
        });
    }
    let a = os.a;
    let a1 = a * twist.d1;
    let a2 = a * a * twist.d2;
    let a3 = a.powi(3) * twist.d3;
    // Pure torsion shear in an element of thickness t: G·t·φ'.
    let pure = |tr: &mut Tr, title: &str, sym: &str, th: f64| -> f64 {
        if os.warping {
            tr.value("DG9 4.1", title, sym, "{G}·{t}·|{a·φ'}|/{a}", &[("G", g, U::Stress), ("t", th, U::Length), ("a·φ'", a1, U::Dimensionless), ("a", a, U::Length)], g * th * twist.d1.abs(), U::Stress)
        } else {
            tr.value("DG9 4.1", title, sym, "|{Tr}|·{t}/{J}", &[("Tr", t, U::Moment), ("t", th, U::Length), ("J", p.torsion, U::Inertia)], quotient(t.abs() * th, p.torsion), U::Stress)
        }
    };
    // Flange (or the leg along 3) and web (stem, leg along 2, bar).
    let mut shear = 0.0f64;
    let has_flange = os.t_flange > 0.0;
    if has_flange {
        let tt = pure(tr, "Pure torsion shear stress in the flange", "τt,f", os.t_flange);
        let tw = if os.warping {
            tr.value(
                "DG9 4.2a",
                "Warping shear stress in the flange",
                "τw,f",
                "{E}·{Sw,f}·|{a³·φ'''}|/({a}³·{tf})",
                &[("E", e, U::Stress), ("Sw,f", os.sw_flange, U::Inertia), ("a³·φ'''", a3, U::Dimensionless), ("a", a, U::Length), ("tf", os.t_flange, U::Length)],
                e * os.sw_flange * twist.d3.abs() / os.t_flange,
                U::Stress,
            )
        } else {
            0.0
        };
        let tb = tr.value(
            "DG9 4.6",
            "Flexural shear stress in the flange",
            "τb,f",
            "|{Vr2}|·(Q/(I·t))2,f + |{Vr3}|·(Q/(I·t))3,f",
            &[("Vr2", v2, U::Force), ("Vr3", v3, U::Force)],
            v2.abs() * os.k2_flange + v3.abs() * os.k3_flange,
            U::Stress,
        );
        let f = tr.value("DG9 4.9", "Total shear stress in the flange", "fv,f", "{τt,f} + {τw,f} + {τb,f}", &[("τt,f", tt, U::Stress), ("τw,f", tw, U::Stress), ("τb,f", tb, U::Stress)], tt + tw + tb, U::Stress);
        shear = shear.max(f);
    }
    {
        let tt = pure(tr, "Pure torsion shear stress in the web", "τt,w", os.t_web);
        let tw = if os.warping && os.sw_web > 0.0 {
            tr.value(
                "DG9 4.2a",
                "Warping shear stress in the web",
                "τw,w",
                "{E}·{Sw,w}·|{a³·φ'''}|/({a}³·{tw})",
                &[("E", e, U::Stress), ("Sw,w", os.sw_web, U::Inertia), ("a³·φ'''", a3, U::Dimensionless), ("a", a, U::Length), ("tw", os.t_web, U::Length)],
                e * os.sw_web * twist.d3.abs() / os.t_web,
                U::Stress,
            )
        } else {
            0.0
        };
        let tb = tr.value(
            "DG9 4.6",
            "Flexural shear stress in the web",
            "τb,w",
            "|{Vr2}|·(Q/(I·t))2,w + |{Vr3}|·(Q/(I·t))3,w",
            &[("Vr2", v2, U::Force), ("Vr3", v3, U::Force)],
            v2.abs() * os.k2_web + v3.abs() * os.k3_web,
            U::Stress,
        );
        let f = tr.value("DG9 4.9", "Total shear stress in the web", "fv,w", "{τt,w} + {τw,w} + {τb,w}", &[("τt,w", tt, U::Stress), ("τw,w", tw, U::Stress), ("τb,w", tb, U::Stress)], tt + tw + tb, U::Stress);
        shear = shear.max(f);
    }
    let fv = tr.value("DG9 4.9", "Largest shear stress", "fuv", "max over the elements", &[], shear, U::Stress);
    let fnv = tr.value("H3-8", "Nominal stress, shear yielding", "Fn,v", "0.6·{Fy}", &[("Fy", fy, U::Stress)], 0.6 * fy, U::Stress);
    let shear_available = available_traced(tr, method, "H3.3", "Available shear stress", "Fc,v", "Fn,v", fnv, ("φT", 0.90), ("ΩT", 1.67), U::Stress);
    let shear_ratio = tr.value("H3.3", "Shear stress ratio", "fuv/Fc,v", "{fuv}/{Fc,v}", &[("fuv", fv, U::Stress), ("Fc,v", shear_available, U::Stress)], quotient(fv, shear_available), U::Dimensionless);

    let (mut normal_stress, mut normal_available, mut normal_ratio) = (0.0, 0.0, 0.0);
    let mut equation = "H3-8";
    if os.warping {
        let sb = tr.value(
            "DG9 4.5",
            "Normal stress from axial force and flexure at the flange tips",
            "σb",
            "|{Pr}|/{A} + |{Mr33}|/{S33} + |{Mr22}|/{S22}",
            &[("Pr", pr, U::Force), ("A", p.area, U::Area), ("Mr33", m3, U::Moment), ("S33", p.s33, U::SectionModulus), ("Mr22", m2, U::Moment), ("S22", p.s22, U::SectionModulus)],
            pr.abs() / p.area + m3.abs() / p.s33 + m2.abs() / p.s22,
            U::Stress,
        );
        let sw = tr.value(
            "DG9 4.3a",
            "Warping normal stress at the flange tips",
            "σw",
            "{E}·{Wno}·|{a²·φ''}|/{a}²",
            &[("E", e, U::Stress), ("Wno", os.wno, U::Area), ("a²·φ''", a2, U::Dimensionless), ("a", a, U::Length)],
            e * os.wno * twist.d2.abs(),
            U::Stress,
        );
        if matches!(sec.shape, SteelShape::Channel { .. }) {
            tr.note(|| {
                "Channel: the largest terms are added whatever their signs (an upper bound; DG9 4.6.1 \
                 gives no general rule for channels)."
                    .into()
            });
        } else {
            tr.note(|| "I-shape: at two flange tips the flexural and warping normal stresses add (DG9 4.6.1).".into());
        }
        let fun = tr.value("DG9 4.8b", "Total normal stress", "fun", "{σb} + {σw}", &[("σb", sb, U::Stress), ("σw", sw, U::Stress)], sb + sw, U::Stress);
        let fcr = tr.value(
            "H3-9",
            "Buckling stress from the flexural strength at the point (as AISC Design Example H.6)",
            "Fcr",
            "{Mn33}/{S33}",
            &[("Mn33", mn33, U::Moment), ("S33", p.s33, U::SectionModulus)],
            mn33 / p.s33,
            U::Stress,
        );
        let buckling = fcr < fy;
        let fnn = tr.value(
            if buckling { "H3-9" } else { "H3-7" },
            "Nominal normal stress: yielding (H3-7) or buckling (H3-9), the lower",
            "Fn",
            "min({Fy}, {Fcr})",
            &[("Fy", fy, U::Stress), ("Fcr", fcr, U::Stress)],
            fy.min(fcr),
            U::Stress,
        );
        normal_available = available_traced(tr, method, "H3.3", "Available normal stress", "Fc,n", "Fn", fnn, ("φT", 0.90), ("ΩT", 1.67), U::Stress);
        normal_stress = fun;
        normal_ratio = tr.value("H3.3", "Normal stress ratio", "fun/Fc,n", "{fun}/{Fc,n}", &[("fun", fun, U::Stress), ("Fc,n", normal_available, U::Stress)], quotient(fun, normal_available), U::Dimensionless);
        if normal_ratio >= shear_ratio {
            equation = if buckling { "H3-9" } else { "H3-7" };
        }
    }
    let ratio = normal_ratio.max(shear_ratio);
    tr.check(equation, "Torsion and combined stress within the available stress", "ratio(H3.3)", ratio, 1.0);
    OpenTorsionCheck { normal_stress, normal_available, shear_stress: fv, shear_available, normal_ratio, shear_ratio, ratio, equation }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DG9 Appendix B Case 3 / Example H.6: concentrated torque at midspan,
    /// warping free at both ends; closed form on the half span:
    /// φ' = T/(2GJ)·(1 − cosh(z/a)/cosh(L/2a)).
    #[test]
    fn midspan_torque_matches_closed_form() {
        let (gj, a, l, t) = (1.0, 0.5, 3.0, 1.0);
        let ecw = gj * a * a;
        let xs: Vec<f64> = (0..=10).map(|k| l * k as f64 / 10.0).collect();
        // Value just past the load at midspan (index 5), as the analysis gives it.
        let ts: Vec<f64> = xs.iter().enumerate().map(|(k, _)| if k < 5 { t / 2.0 } else { -t / 2.0 }).collect();
        let mut jumps = vec![false; xs.len()];
        jumps[5] = true;
        let r = twist_derivatives(&xs, &ts, &jumps, l, gj, ecw, WarpingRestraint::Free);
        let ch = (l / (2.0 * a)).cosh();
        for (k, &x) in xs.iter().enumerate().take(5) {
            let exact = t / (2.0 * gj) * (1.0 - (x / a).cosh() / ch);
            assert!((r[k].d1 - exact).abs() < 1e-12, "φ' at {x}: {} vs {exact}", r[k].d1);
            let d2 = -t / (2.0 * gj * a) * (x / a).sinh() / ch;
            assert!((r[k].d2 - d2).abs() < 1e-12, "φ'' at {x}");
        }
        // Midspan: φ' = 0, φ'' = −T/(2GJa)·tanh(L/2a), |φ'''| = T/(2GJa²).
        assert!(r[5].d1.abs() < 1e-12);
        assert!((r[5].d2 + t / (2.0 * gj * a) * (l / (2.0 * a)).tanh()).abs() < 1e-12);
        assert!((r[5].d3.abs() - t / (2.0 * gj * a * a)).abs() < 1e-12);
    }

    /// Cantilever with a tip torque, warping fixed at the support (DG9 Case
    /// 6 type): φ' = T/GJ·(1 − cosh((L − z)/a)/cosh(L/a)).
    #[test]
    fn cantilever_tip_torque() {
        let (gj, a, l, t) = (2.0, 0.8, 4.0, 3.0);
        let xs: Vec<f64> = (0..=8).map(|k| l * k as f64 / 8.0).collect();
        let ts = vec![t; xs.len()];
        let r = twist_derivatives(&xs, &ts, &vec![false; xs.len()], l, gj, gj * a * a, WarpingRestraint::FixedAtI);
        for (k, &x) in xs.iter().enumerate() {
            let exact = t / gj * (1.0 - ((l - x) / a).cosh() / (l / a).cosh());
            assert!((r[k].d1 - exact).abs() < 1e-12, "{x}");
            let d2 = t / (gj * a) * ((l - x) / a).sinh() / (l / a).cosh();
            assert!((r[k].d2 - d2).abs() < 1e-12, "{x}");
        }
    }

    /// Uniform torque m on a span with warping free ends (DG9 Case 4 type):
    /// T(z) = m(L/2 − z); φ' = m/GJ·[(L/2 − z) − a·sinh((L/2 − z)/a)/cosh(L/2a)].
    #[test]
    fn uniform_torque_free_ends() {
        let (gj, a, l, m) = (1.5, 0.7, 5.0, 2.0);
        let xs: Vec<f64> = (0..=20).map(|k| l * k as f64 / 20.0).collect();
        let ts: Vec<f64> = xs.iter().map(|x| m * (l / 2.0 - x)).collect();
        let r = twist_derivatives(&xs, &ts, &vec![false; xs.len()], l, gj, gj * a * a, WarpingRestraint::Free);
        for (k, &x) in xs.iter().enumerate() {
            let u = l / 2.0 - x;
            let exact = m / gj * (u - a * (u / a).sinh() / (l / (2.0 * a)).cosh());
            assert!((r[k].d1 - exact).abs() < 1e-12, "{x}: {} vs {exact}", r[k].d1);
        }
    }
}
