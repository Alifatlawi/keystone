//! AISC 360 checks of single angles, tees and double angles (360-16 and
//! 360-22 alike; the edition only changes the chapter E naming and, for the
//! F6 treatment of tees, the coefficient of Eq. F6-4).
//!
//! * Classification (Table B4.1a/b): single-angle legs (cases 3 and 12), tee
//!   flanges (cases 1 and 10) and stems (cases 4 and 14), double-angle legs
//!   (case 3, or case 1 for outstanding legs in continuous contact, and 12).
//! * Compression: E3 flexural buckling, E4 flexural-torsional buckling of
//!   tees and double angles (E4-5, Cw omitted and xo = 0 as the E4 user note
//!   allows) and of single angles with b/t > 0.71√(E/Fy) (E4-6 on the
//!   principal axes), E5 effective slenderness of single angles loaded through
//!   one leg, E7 slender legs, flanges and stems.
//! * Flexure: F9 for tees and double angles bent in their plane of symmetry
//!   (about local 3) with the stem / web legs in tension or in compression,
//!   F10 for single angles about their principal axes. Bending of tees about
//!   the axis of symmetry uses F6 (yielding and flange local buckling) and of
//!   double angles F10 (yielding 1.5My and leg local buckling); AISC 360-16
//!   has no clause for these, so this is Keystone's approach.
//! * Shear: G3 for angle legs and tee stems, G6 for tee flanges.
//! * Combined forces: H1 for tees and double angles (singly symmetric), H2 at
//!   the heel and leg tips of single angles (principal-axis stresses).
//!
//! Single angles. Keystone analyses angles about their geometric axes (local
//! 2 and 3, no product of inertia in the frame stiffness). The design
//! transforms the moments to the principal axes, Mw = M·w and Mz = M·z with
//! w, z the unit vectors of the major and minor principal axes, and checks
//! F10 there (the principal-axis approach of F10, valid with or without
//! lateral-torsional restraint; the geometric-axis simplification is not
//! used). With σ = P/A + Mw·cw/Iw + Mz·cz/Iz (tension positive) and the
//! coordinate of a point relative to the centroid (y along 2, z along 3),
//! cw = z·w2 − y·w3 and cz likewise, so positive M3 compresses the +2 face as
//! in the analysis. In `FlexureStrength` and the interaction, the "33" slots
//! of a single angle hold the major principal axis w and the "22" slots the
//! minor principal axis z.
//!
//! Tees and double angles have the flange (outstanding legs) at the +2 end:
//! positive M3 compresses the flange and puts the stem (web legs) in tension.
//!
//! E6 built-up double angles: with intermediate connectors given
//! ([`AngleMember::connectors`]) the slenderness about axis 2 becomes the
//! modified slenderness of E6-1 / E6-2 (Ki = 0.50, ri the minor principal
//! radius of one angle) and E6.2(a) is checked; without them the angles are
//! taken to act as a unit, as before.
//!
//! Not covered: the geometric-axis simplification of F10.2, and tees or
//! double angles with unequal legs in the plane of the flange. Torsion is in
//! [`crate::steel::aisc360::torsion`].

use crate::steel::aisc360::interaction::Interaction;
use crate::steel::aisc360::params::{AngleCompression, AngleLeg, ConnectorKind, Connectors, DesignMethod};
use crate::steel::aisc360::classify::{Classification, ElementClass, ElementSlenderness};
use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::{
    BendingAxis, CompressionStrength, FlexureStrength, Limits, MomentSense, Tr, available_traced,
    critical_stress_with, cv2_with, effective_area, euler_stress, f6_4_coefficient, min_traced, result,
    yielding,
};
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;
use std::f64::consts::PI;

use TraceUnit as U;

/// A single angle as a compression member (E5): its joint-to-joint length,
/// how it is connected and through which leg; for double angles the
/// intermediate connectors of E6.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AngleMember {
    /// Length between work points, L of E5.
    pub length: f64,
    pub mode: AngleCompression,
    pub leg: AngleLeg,
    /// Double angles: connectors between the two angles (E6); `None` takes
    /// the angles as acting as a unit.
    pub connectors: Option<Connectors>,
}

impl AngleMember {
    /// A single angle member without E6 connectors.
    pub fn new(length: f64, mode: AngleCompression, leg: AngleLeg) -> Self {
        Self { length, mode, leg, connectors: None }
    }
}

/// Minimum radius of gyration ri of one angle of a double angle (its minor
/// principal axis, two-plate model without fillets), for E6.
pub fn double_angle_ri(sec: &SteelSection) -> Option<f64> {
    let SteelShape::DoubleAngle { d, b, tf, tw, .. } = sec.shape else { return None };
    let mut one = sec.clone();
    one.shape = SteelShape::Angle { d, b, tv: tw, th: tf };
    let ax = angle_axes(&one)?;
    let area = d * tw + (b - tw) * tf;
    Some((ax.iz / area).sqrt())
}

/// E6.1 modified slenderness (Lc/r)m of a built-up member of two shapes
/// with intermediate connectors a apart: E6-1 for snug-tight bolts, E6-2a/b
/// for welded or pretensioned connectors (Ki = 0.50 for angles back to back).
/// Returns ((Lc/r)m, equation).
pub fn modified_slenderness(lc_r_o: f64, a: f64, ri: f64, kind: ConnectorKind, ki: f64) -> (f64, &'static str) {
    modified_slenderness_with(lc_r_o, a, ri, kind, ki, &mut Tr::off())
}

pub(crate) fn modified_slenderness_with(lc_r_o: f64, a: f64, ri: f64, kind: ConnectorKind, ki: f64, tr: &mut Tr) -> (f64, &'static str) {
    let a_ri = tr.value("E6.1", "Slenderness of one component between connectors", "a/ri", "{a}/{ri}", &[("a", a, U::Length), ("ri", ri, U::Length)], a / ri, U::Dimensionless);
    match kind {
        ConnectorKind::SnugTight => {
            tr.note(|| "Intermediate connectors bolted snug-tight: E6-1.".into());
            let v = tr.value(
                "E6-1",
                "Modified slenderness of the built-up member",
                "(Lc/r)m",
                "√({(Lc/r)o}² + {a/ri}²)",
                &[("(Lc/r)o", lc_r_o, U::Dimensionless), ("a/ri", a_ri, U::Dimensionless)],
                (lc_r_o * lc_r_o + a_ri * a_ri).sqrt(),
                U::Dimensionless,
            );
            (v, "E6-1")
        }
        ConnectorKind::WeldedOrPretensioned if a_ri <= 40.0 => {
            tr.note(|| "Welded or pretensioned connectors with a/ri ≤ 40: the slenderness is not modified (E6-2a).".into());
            let v = tr.value("E6-2a", "Modified slenderness of the built-up member", "(Lc/r)m", "{(Lc/r)o}", &[("(Lc/r)o", lc_r_o, U::Dimensionless)], lc_r_o, U::Dimensionless);
            (v, "E6-2a")
        }
        ConnectorKind::WeldedOrPretensioned => {
            tr.note(|| "Welded or pretensioned connectors with a/ri > 40: E6-2b.".into());
            let v = tr.value(
                "E6-2b",
                "Modified slenderness of the built-up member",
                "(Lc/r)m",
                &format!("√({{(Lc/r)o}}² + ({ki}·{{a/ri}})²)"),
                &[("(Lc/r)o", lc_r_o, U::Dimensionless), ("a/ri", a_ri, U::Dimensionless)],
                (lc_r_o * lc_r_o + (ki * a_ri).powi(2)).sqrt(),
                U::Dimensionless,
            );
            (v, "E6-2b")
        }
    }
}

/// E6.2(a): a/ri of each component may not exceed 3/4 of the governing
/// slenderness of the built-up member. Returns (a/ri, limit).
pub fn e6_spacing_limit(a: f64, ri: f64, governing: f64) -> (f64, f64) {
    (a / ri, 0.75 * governing)
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

/// Principal axes of a single angle from its two-plate model.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AngleAxes {
    /// Centroid measured from the heel corner, (y along 2, z along 3).
    pub centroid: [f64; 2],
    /// Product of inertia ∫(y − ȳ)(z − z̄)dA.
    pub i23: f64,
    /// Major and minor principal moments of inertia.
    pub iw: f64,
    pub iz: f64,
    /// Unit vectors of the major (w) and minor (z) principal axes as
    /// (local 2, local 3) components; z = e1 × w.
    pub w: [f64; 2],
    pub z: [f64; 2],
    /// |βw| of F10.2 (zero for equal legs).
    pub beta_w: f64,
    /// Shear centre (intersection of the leg centrelines) relative to the centroid.
    pub shear_centre: [f64; 2],
    /// Warping constant (b1³ + b2³)·t³/36 on the leg centrelines (small).
    pub cw: f64,
}

impl AngleAxes {
    /// Angle of the major principal axis from local axis 2, degrees.
    pub fn alpha_degrees(&self) -> f64 {
        self.w[1].atan2(self.w[0]).to_degrees()
    }

    /// Principal moments (Mw, Mz) of the local moments M2, M3.
    pub fn principal_moments(&self, m2: f64, m3: f64) -> (f64, f64) {
        (m2 * self.w[0] + m3 * self.w[1], m2 * self.z[0] + m3 * self.z[1])
    }
}

/// Stress coefficient of point `p` (relative to the centroid) for a moment
/// vector along the unit vector `u`: σ = M·c/I, tension positive.
fn coef(p: [f64; 2], u: [f64; 2]) -> f64 {
    p[1] * u[0] - p[0] * u[1]
}

/// Plates (y0, y1, z0, z1) of a single angle with the heel at the origin.
fn angle_plates(d: f64, b: f64, tv: f64, th: f64) -> [[f64; 4]; 2] {
    [[0.0, d, 0.0, tv], [0.0, th, tv, b]]
}

/// Principal axes of a single angle (`None` for other shapes).
pub fn angle_axes(sec: &SteelSection) -> Option<AngleAxes> {
    let SteelShape::Angle { d, b, tv, th } = sec.shape else { return None };
    let plates = angle_plates(d, b, tv, th);
    let area_of = |r: &[f64; 4]| (r[1] - r[0]) * (r[3] - r[2]);
    let area: f64 = plates.iter().map(area_of).sum();
    let yc = plates.iter().map(|r| area_of(r) * (r[0] + r[1]) / 2.0).sum::<f64>() / area;
    let zc = plates.iter().map(|r| area_of(r) * (r[2] + r[3]) / 2.0).sum::<f64>() / area;
    let (mut i33, mut i22, mut i23) = (0.0, 0.0, 0.0);
    for r in &plates {
        let (h, t) = (r[1] - r[0], r[3] - r[2]);
        let (dy, dz) = ((r[0] + r[1]) / 2.0 - yc, (r[2] + r[3]) / 2.0 - zc);
        let a = h * t;
        i33 += t * h.powi(3) / 12.0 + a * dy * dy;
        i22 += h * t.powi(3) / 12.0 + a * dz * dz;
        i23 += a * dy * dz;
    }
    // σ = qᵀ·J⁻¹·M with q = (z, −y) and J = [[I22, −I23], [−I23, I33]].
    let mean = (i22 + i33) / 2.0;
    let radius = (((i22 - i33) / 2.0).powi(2) + i23 * i23).sqrt();
    let (iw, iz) = (mean + radius, mean - radius);
    let mut w = if i23.abs() > 1e-12 * mean {
        let v = [i23, i22 - iw];
        let n = v[0].hypot(v[1]);
        [v[0] / n, v[1] / n]
    } else if i22 >= i33 {
        [1.0, 0.0]
    } else {
        [0.0, 1.0]
    };
    if w[0] < 0.0 || (w[0] == 0.0 && w[1] < 0.0) {
        w = [-w[0], -w[1]];
    }
    let z = [-w[1], w[0]];
    // βw = (1/Iw)·∫z(w² + z²)dA − 2·z0 with w, z the coordinates along the
    // major and minor axes; the integrand is cubic, so 2 × 2 Gauss points per
    // plate are exact.
    let g = 1.0 / 3f64.sqrt();
    let mut integral = 0.0;
    for r in &plates {
        let weight = area_of(r) / 4.0;
        for gy in [-g, g] {
            for gz in [-g, g] {
                let y = (r[0] + r[1]) / 2.0 + gy * (r[1] - r[0]) / 2.0 - yc;
                let zz = (r[2] + r[3]) / 2.0 + gz * (r[3] - r[2]) / 2.0 - zc;
                let (pw, pz) = (y * w[0] + zz * w[1], y * z[0] + zz * z[1]);
                integral += weight * pz * (pw * pw + pz * pz);
            }
        }
    }
    let sc = [th / 2.0 - yc, tv / 2.0 - zc];
    let z0 = sc[0] * z[0] + sc[1] * z[1];
    let equal = (d - b).abs() <= 1e-9 * d.max(b) && (tv - th).abs() <= 1e-9 * tv.max(th);
    let beta_w = if equal { 0.0 } else { (integral / iw - 2.0 * z0).abs() };
    let cw = ((d - th / 2.0).powi(3) * tv.powi(3) + (b - tv / 2.0).powi(3) * th.powi(3)) / 36.0;
    Some(AngleAxes { centroid: [yc, zc], i23, iw, iz, w, z, beta_w, shear_centre: sc, cw })
}

/// Corner points of a single angle relative to the centroid: the heel, the
/// two corners at the tip of the leg along 2 and the two at the tip of the
/// leg along 3.
struct AnglePoints {
    heel: [f64; 2],
    tip2: [[f64; 2]; 2],
    tip3: [[f64; 2]; 2],
}

fn angle_points(sec: &SteelSection, ax: &AngleAxes) -> AnglePoints {
    let SteelShape::Angle { d, b, tv, th } = sec.shape else { unreachable!("single angle") };
    let rel = |y: f64, z: f64| [y - ax.centroid[0], z - ax.centroid[1]];
    AnglePoints { heel: rel(0.0, 0.0), tip2: [rel(d, 0.0), rel(d, tv)], tip3: [rel(0.0, b), rel(th, b)] }
}

impl AnglePoints {
    fn all(&self) -> [[f64; 2]; 5] {
        [self.heel, self.tip2[0], self.tip2[1], self.tip3[0], self.tip3[1]]
    }
}

/// Centroid, elastic moduli and shear centre of a tee or double angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SymmetricGeometry {
    /// Centroid above the stem tip (web-leg tips).
    pub yc: f64,
    /// Elastic section moduli about axis 3 to the flange face and to the stem tip.
    pub s_flange: f64,
    pub s_stem: f64,
    /// Shear centre above the centroid (at mid-thickness of the flange).
    pub yo: f64,
    pub depth: f64,
}

pub(crate) fn symmetric_geometry(sec: &SteelSection) -> SymmetricGeometry {
    let (d, parts, tf) = match sec.shape {
        SteelShape::Tee { d, bf, tf, tw } => (d, [(bf * tf, d - tf / 2.0), ((d - tf) * tw, (d - tf) / 2.0)], tf),
        SteelShape::DoubleAngle { d, b, tf, tw, .. } => {
            (d, [(2.0 * (b - tw) * tf, d - tf / 2.0), (2.0 * d * tw, d / 2.0)], tf)
        }
        _ => unreachable!("tee or double angle"),
    };
    let area: f64 = parts.iter().map(|p| p.0).sum();
    let yc = parts.iter().map(|p| p.0 * p.1).sum::<f64>() / area;
    let i33 = sec.props.i33;
    SymmetricGeometry { yc, s_flange: i33 / (d - yc), s_stem: i33 / yc, yo: d - tf / 2.0 - yc, depth: d }
}

/// Records the derived geometry of an angle, tee or double angle.
pub(crate) fn trace_geometry(sec: &SteelSection, tr: &mut Tr) {
    if let Some(ax) = angle_axes(sec) {
        tr.note(|| {
            "Single angle: the two legs are rectangles meeting at the heel (no fillets). The \
             principal axes follow from I33, I22 and the product of inertia I23; the design \
             uses the principal-axis approach of F10."
                .into()
        });
        tr.given("Centroid from the heel along axis 2", "ȳ", ax.centroid[0], U::Length);
        tr.given("Centroid from the heel along axis 3", "z̄", ax.centroid[1], U::Length);
        tr.given("Product of inertia about the centroid", "I23", ax.i23, U::Inertia);
        let inputs = [
            ("I33", sec.props.i33, U::Inertia),
            ("I22", sec.props.i22, U::Inertia),
            ("I23", ax.i23, U::Inertia),
        ];
        tr.value(
            "",
            "Moment of inertia about the major principal axis",
            "Iw",
            "({I33} + {I22})/2 + √((({I22} − {I33})/2)² + {I23}²)",
            &inputs,
            ax.iw,
            U::Inertia,
        );
        tr.value(
            "",
            "Moment of inertia about the minor principal axis",
            "Iz",
            "({I33} + {I22})/2 − √((({I22} − {I33})/2)² + {I23}²)",
            &inputs,
            ax.iz,
            U::Inertia,
        );
        tr.given("Angle of the major principal axis from axis 2 (degrees)", "α", ax.alpha_degrees(), U::Dimensionless);
        tr.value(
            "",
            "Radius of gyration about the minor principal axis",
            "rz",
            "√({Iz}/{A})",
            &[("Iz", ax.iz, U::Inertia), ("A", sec.area(), U::Area)],
            (ax.iz / sec.area()).sqrt(),
            U::Length,
        );
        tr.note(|| {
            "βw = (1/Iw)·∫z(w² + z²)dA − 2·z0 (F10.2), integrated exactly over the two legs; it \
             is taken positive when the shorter leg is in compression and negative when the \
             longer leg is."
                .into()
        });
        tr.given("Magnitude of the section property βw", "|βw|", ax.beta_w, U::Length);
        tr.given("Shear centre (heel) from the centroid along axis 2", "yo", ax.shear_centre[0], U::Length);
        tr.given("Shear centre (heel) from the centroid along axis 3", "zo", ax.shear_centre[1], U::Length);
        tr.note(|| "Warping constant from (b1³ + b2³)·t³/36 on the leg centrelines (small; Keystone).".into());
        tr.given("Warping constant", "Cw", ax.cw, U::Warping);
    } else {
        let g = symmetric_geometry(sec);
        let tf = match sec.shape {
            SteelShape::Tee { tf, .. } | SteelShape::DoubleAngle { tf, .. } => tf,
            _ => 0.0,
        };
        tr.given("Centroid above the stem tip (web-leg tips)", "ȳ", g.yc, U::Length);
        tr.value(
            "",
            "Elastic section modulus about axis 3 to the flange face",
            "S33,f",
            "{I33}/({d} − {ȳ})",
            &[("I33", sec.props.i33, U::Inertia), ("d", g.depth, U::Length), ("ȳ", g.yc, U::Length)],
            g.s_flange,
            U::SectionModulus,
        );
        tr.value(
            "",
            "Elastic section modulus about axis 3 to the stem tip",
            "S33,s",
            "{I33}/{ȳ}",
            &[("I33", sec.props.i33, U::Inertia), ("ȳ", g.yc, U::Length)],
            g.s_stem,
            U::SectionModulus,
        );
        tr.value(
            "E4",
            "Shear centre above the centroid (mid-thickness of the flange)",
            "yo",
            "{d} − {tf}/2 − {ȳ}",
            &[("d", g.depth, U::Length), ("tf", tf, U::Length), ("ȳ", g.yc, U::Length)],
            g.yo,
            U::Length,
        );
    }
}

// ---------------------------------------------------------------------------
// Classification (Table B4.1)
// ---------------------------------------------------------------------------

/// λ = coefficient·√(E/Fy), traced.
fn limit(tr: &mut Tr, sec: &SteelSection, clause: &str, title: &str, symbol: &str, coefficient: f64) -> f64 {
    let r = sec.root_e_fy();
    if tr.is_on() {
        tr.value(
            clause,
            title,
            symbol,
            &format!("{coefficient}·√({{E}}/{{Fy}})"),
            &[("E", sec.e, U::Stress), ("Fy", sec.fy, U::Stress)],
            coefficient * r,
            U::Dimensionless,
        )
    } else {
        coefficient * r
    }
}

fn ratio(tr: &mut Tr, title: &str, symbol: &str, (bs, b): (&str, f64), (ts, t): (&str, f64)) -> f64 {
    tr.value("B4.1", title, symbol, &format!("{{{bs}}}/{{{ts}}}"), &[(bs, b, U::Length), (ts, t, U::Length)], b / t, U::Dimensionless)
}

/// Adds the elements of an angle, tee or double angle to `c`.
pub(crate) fn classify(sec: &SteelSection, c: &mut Classification, tr: &mut Tr) {
    match sec.shape {
        SteelShape::Angle { d, b, tv, th } => {
            tr.note(|| "Leg widths are the full leg lengths (B4.1(a)).".into());
            let l2 = ratio(tr, "Leg along axis 2, width-to-thickness ratio", "λ2", ("d", d), ("t2", tv));
            let l3 = ratio(tr, "Leg along axis 3, width-to-thickness ratio", "λ3", ("b", b), ("t3", th));
            let lr_c = limit(tr, sec, "Table B4.1a case 3", "Leg limit, axial compression", "λr(c)", 0.45);
            let lp = limit(tr, sec, "Table B4.1b case 12", "Leg compact limit, flexure", "λp", 0.54);
            let lr = limit(tr, sec, "Table B4.1b case 12", "Leg noncompact limit, flexure", "λr", 0.91);
            c.compression.push(ElementSlenderness::compression(LEG2, l2, lr_c));
            c.compression.push(ElementSlenderness::compression(LEG3, l3, lr_c));
            for list in [&mut c.flexure_33, &mut c.flexure_22] {
                list.push(ElementSlenderness::flexure(LEG2, l2, lp, lr));
                list.push(ElementSlenderness::flexure(LEG3, l3, lp, lr));
            }
        }
        SteelShape::Tee { d, bf, tf, tw } => {
            let b = tr.value("B4.1", "Flange outstand, half the flange width", "b", "{bf}/2", &[("bf", bf, U::Length)], bf / 2.0, U::Length);
            let lf = ratio(tr, "Flange width-to-thickness ratio", "λf", ("b", b), ("tf", tf));
            let ls = ratio(tr, "Stem depth-to-thickness ratio (full depth)", "λs", ("d", d), ("tw", tw));
            let lrf_c = limit(tr, sec, "Table B4.1a case 1", "Flange limit, axial compression", "λr,f(c)", 0.56);
            let lrs_c = limit(tr, sec, "Table B4.1a case 4", "Stem limit, axial compression", "λr,s(c)", 0.75);
            let lpf = limit(tr, sec, "Table B4.1b case 10", "Flange compact limit, flexure", "λp,f", 0.38);
            let lrf = limit(tr, sec, "Table B4.1b case 10", "Flange noncompact limit, flexure", "λr,f", 1.0);
            let lps = limit(tr, sec, "Table B4.1b case 14", "Stem compact limit, flexure", "λp,s", 0.84);
            let lrs = limit(tr, sec, "Table B4.1b case 14", "Stem noncompact limit, flexure", "λr,s", 1.52);
            c.compression.push(ElementSlenderness::compression(FLANGE, lf, lrf_c));
            c.compression.push(ElementSlenderness::compression(STEM, ls, lrs_c));
            c.flexure_33.push(ElementSlenderness::flexure(FLANGE, lf, lpf, lrf));
            c.flexure_33.push(ElementSlenderness::flexure(STEM, ls, lps, lrs));
            c.flexure_22.push(ElementSlenderness::flexure(FLANGE, lf, lpf, lrf));
        }
        SteelShape::DoubleAngle { d, b, tf, tw, s } => {
            let lf = ratio(tr, "Flange (outstanding) leg width-to-thickness ratio", "λf", ("b", b), ("tf", tf));
            let lw = ratio(tr, "Web (back-to-back) leg width-to-thickness ratio", "λw", ("d", d), ("tw", tw));
            let lrf_c = if s > 0.0 {
                tr.note(|| "The angles are separated: all legs are case 3 of Table B4.1a.".into());
                limit(tr, sec, "Table B4.1a case 3", "Flange leg limit, axial compression", "λr,f(c)", 0.45)
            } else {
                tr.note(|| {
                    "The angles are in continuous contact: the outstanding legs are case 1 of \
                     Table B4.1a."
                        .into()
                });
                limit(tr, sec, "Table B4.1a case 1", "Flange leg limit, axial compression", "λr,f(c)", 0.56)
            };
            let lrw_c = limit(tr, sec, "Table B4.1a case 3", "Web leg limit, axial compression", "λr,w(c)", 0.45);
            let lp = limit(tr, sec, "Table B4.1b case 12", "Leg compact limit, flexure", "λp", 0.54);
            let lr = limit(tr, sec, "Table B4.1b case 12", "Leg noncompact limit, flexure", "λr", 0.91);
            c.compression.push(ElementSlenderness::compression(FLANGE_LEGS, lf, lrf_c));
            c.compression.push(ElementSlenderness::compression(WEB_LEGS, lw, lrw_c));
            c.flexure_33.push(ElementSlenderness::flexure(FLANGE_LEGS, lf, lp, lr));
            c.flexure_33.push(ElementSlenderness::flexure(WEB_LEGS, lw, lp, lr));
            c.flexure_22.push(ElementSlenderness::flexure(FLANGE_LEGS, lf, lp, lr));
        }
        _ => unreachable!("angle, tee or double angle"),
    }
}

const LEG2: &str = "leg along 2";
const LEG3: &str = "leg along 3";
const FLANGE: &str = "flange";
const STEM: &str = "stem";
const FLANGE_LEGS: &str = "flange legs";
const WEB_LEGS: &str = "web legs";

// ---------------------------------------------------------------------------
// Compression (chapter E)
// ---------------------------------------------------------------------------

/// E4-5 flexural-torsional buckling stress of a tee or double angle about the
/// axis of symmetry (local 2) with `fe22` its flexural buckling stress. The
/// warping term is omitted and xo = 0 (E4 user note for tees and double angles).
pub(crate) fn singly_symmetric_fe(sec: &SteelSection, fe22: f64, tr: &mut Tr) -> f64 {
    let p = &sec.props;
    let g = symmetric_geometry(sec);
    let ag = p.area;
    tr.note(|| {
        "Tee or double angle: symmetric about axis 2, so flexural buckling about axis 2 \
         couples with torsion (E4-5); the warping term of Fez is omitted and xo = 0 (E4 user \
         note)."
            .into()
    });
    let ro2 = tr.value(
        "E4-9",
        "Polar radius of gyration about the shear centre, squared",
        "ro²",
        "{yo}² + ({I33} + {I22})/{A}",
        &[("yo", g.yo, U::Length), ("I33", p.i33, U::Inertia), ("I22", p.i22, U::Inertia), ("A", ag, U::Area)],
        g.yo * g.yo + (p.i33 + p.i22) / ag,
        U::Area,
    );
    let h = tr.value(
        "E4-8",
        "Flexural constant",
        "H",
        "1 − {yo}²/{ro²}",
        &[("yo", g.yo, U::Length), ("ro²", ro2, U::Area)],
        1.0 - g.yo * g.yo / ro2,
        U::Dimensionless,
    );
    let fez = tr.value(
        "E4-7",
        "Elastic torsional buckling stress (warping term omitted)",
        "Fez",
        "{G}·{J}/({A}·{ro²})",
        &[("G", sec.g, U::Stress), ("J", p.torsion, U::Inertia), ("A", ag, U::Area), ("ro²", ro2, U::Area)],
        sec.g * p.torsion / (ag * ro2),
        U::Stress,
    );
    if !fe22.is_finite() {
        return fez;
    }
    let sum = fe22 + fez;
    tr.value(
        "E4-5",
        "Elastic flexural-torsional buckling stress",
        "Fe,t",
        "({Fe22} + {Fez})/(2·{H})·[1 − √(1 − 4·{Fe22}·{Fez}·{H}/({Fe22} + {Fez})²)]",
        &[("Fe22", fe22, U::Stress), ("Fez", fez, U::Stress), ("H", h, U::Dimensionless)],
        sum / (2.0 * h) * (1.0 - (1.0 - 4.0 * fe22 * fez * h / (sum * sum)).sqrt()),
        U::Stress,
    )
}

/// E7 effective area of an angle, tee or double angle: every leg, flange
/// outstand and stem is an unstiffened element (Table E7.1 case (c)).
pub(crate) fn effective_area_open(
    sec: &SteelSection,
    class: &Classification,
    fcr: f64,
    c: (f64, f64),
    tr: &mut Tr,
) -> f64 {
    let ag = sec.area();
    let fy = sec.fy;
    let lr = |name: &str| Classification::element(&class.compression, name).map_or(0.0, |e| e.lambda_r);
    let loss = |tr: &mut Tr, b: f64, t: f64, name: &str, tag: &str| crate::steel::aisc360::area_loss(b, t, lr(name), c, fy, fcr, tag, tr);
    match sec.shape {
        SteelShape::Angle { d, b, tv, th } => {
            let l2 = loss(tr, d, tv, LEG2, "2");
            let l3 = loss(tr, b, th, LEG3, "3");
            tr.value(
                "E7",
                "Effective area: both legs",
                "Ae'",
                "{Ag} − {ΔA,2} − {ΔA,3}",
                &[("Ag", ag, U::Area), ("ΔA,2", l2, U::Area), ("ΔA,3", l3, U::Area)],
                ag - l2 - l3,
                U::Area,
            )
        }
        SteelShape::Tee { d, bf, tf, tw } => {
            let lf = loss(tr, bf / 2.0, tf, FLANGE, "f");
            let ls = loss(tr, d, tw, STEM, "s");
            tr.value(
                "E7",
                "Effective area: two flange outstands and the stem",
                "Ae'",
                "{Ag} − 2·{ΔA,f} − {ΔA,s}",
                &[("Ag", ag, U::Area), ("ΔA,f", lf, U::Area), ("ΔA,s", ls, U::Area)],
                ag - 2.0 * lf - ls,
                U::Area,
            )
        }
        SteelShape::DoubleAngle { d, b, tf, tw, .. } => {
            let lf = loss(tr, b, tf, FLANGE_LEGS, "f");
            let lw = loss(tr, d, tw, WEB_LEGS, "w");
            tr.value(
                "E7",
                "Effective area: two flange legs and two web legs",
                "Ae'",
                "{Ag} − 2·{ΔA,f} − 2·{ΔA,w}",
                &[("Ag", ag, U::Area), ("ΔA,f", lf, U::Area), ("ΔA,w", lw, U::Area)],
                ag - 2.0 * lf - 2.0 * lw,
                U::Area,
            )
        }
        _ => unreachable!("angle, tee or double angle"),
    }
}

/// Lowest root of the E4-6 cubic of an unsymmetric section,
/// (Fe − Fex)(Fe − Fey)(Fe − Fez) − Fe²(Fe − Fey)(xo/ro)² − Fe²(Fe − Fex)(yo/ro)² = 0.
/// The cubic is negative at 0 and not negative at min(Fex, Fey, Fez), so the
/// root is found by bisection between them.
fn cubic_root(fex: f64, fey: f64, fez: f64, xo_ro2: f64, yo_ro2: f64) -> f64 {
    let f = |fe: f64| (fe - fex) * (fe - fey) * (fe - fez) - fe * fe * (fe - fey) * xo_ro2 - fe * fe * (fe - fex) * yo_ro2;
    let (mut lo, mut hi) = (0.0, fex.min(fey).min(fez));
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if f(mid) < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Compressive strength of a single angle: E5 effective slenderness for
/// angles loaded through one leg, or flexural buckling about the principal
/// axes; flexural-torsional buckling (E4-6) when the longer leg has
/// b/t > 0.71√(E/Fy); E7 for slender legs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn angle_compression(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    member: Option<AngleMember>,
    tr: &mut Tr,
) -> Result<CompressionStrength, String> {
    let SteelShape::Angle { d, b, tv, th } = sec.shape else { unreachable!("single angle") };
    let ax = angle_axes(sec).expect("single angle");
    let p = &sec.props;
    let ag = p.area;
    let (e, fy) = (sec.e, sec.fy);
    // Principal-axis flexural buckling with the larger of the two effective lengths.
    tr.note(|| {
        "Single angle: flexural buckling about the principal axes, with the larger of the \
         effective lengths about axes 3 and 2 for both (conservative when they differ)."
            .into()
    });
    let lc = tr.value(
        "E2",
        "Effective length for principal-axis buckling",
        "Lc",
        "max({Lc33}, {Lc22})",
        &[("Lc33", lc33, U::Length), ("Lc22", lc22, U::Length)],
        lc33.max(lc22),
        U::Length,
    );
    let rw = tr.value("E2", "Radius of gyration about the major principal axis", "rw", "√({Iw}/{A})", &[("Iw", ax.iw, U::Inertia), ("A", ag, U::Area)], (ax.iw / ag).sqrt(), U::Length);
    let rz = tr.value("E2", "Radius of gyration about the minor principal axis", "rz", "√({Iz}/{A})", &[("Iz", ax.iz, U::Inertia), ("A", ag, U::Area)], (ax.iz / ag).sqrt(), U::Length);
    let sl_w = tr.value("E2", "Slenderness about the major principal axis", "Lc/rw", "{Lc}/{rw}", &[("Lc", lc, U::Length), ("rw", rw, U::Length)], lc / rw, U::Dimensionless);
    let sl_z = tr.value("E2", "Slenderness about the minor principal axis", "Lc/rz", "{Lc}/{rz}", &[("Lc", lc, U::Length), ("rz", rz, U::Length)], lc / rz, U::Dimensionless);
    let fe_w = tr.value("E3-4", "Elastic flexural buckling stress, major axis", "Few", "π²·{E}/({Lc/rw})²", &[("E", e, U::Stress), ("Lc/rw", sl_w, U::Dimensionless)], euler_stress(e, sl_w), U::Stress);
    let fe_z = tr.value("E3-4", "Elastic flexural buckling stress, minor axis", "Fez,f", "π²·{E}/({Lc/rz})²", &[("E", e, U::Stress), ("Lc/rz", sl_z, U::Dimensionless)], euler_stress(e, sl_z), U::Stress);

    // E5 effective slenderness.
    let (long, short) = if d >= b { (d, b) } else { (b, d) };
    let leg_ratio = long / short;
    let e5 = member.filter(|m| m.mode != AngleCompression::Principal);
    let e5 = match e5 {
        Some(_) if leg_ratio > 1.7 => {
            tr.note(|| {
                format!(
                    "The leg ratio {leg_ratio:.2} exceeds 1.7: E5(c) applies, the angle is evaluated \
                     on its principal axes with the analysis moments (Chapter H)."
                )
            });
            None
        }
        other => other,
    };
    let (fe_flex, slenderness_flex, flex_symbol) = if let Some(m) = e5 {
        let planar = m.mode == AngleCompression::PlanarTruss;
        tr.note(|| {
            format!(
                "E5({}) {}: the end eccentricity is accounted for by an effective slenderness; \
                 the angle is connected through its {}.",
                if planar { "a" } else { "b" },
                if planar { "individual member or planar truss web member" } else { "box or space truss web member" },
                match m.leg {
                    AngleLeg::Vertical => "leg along axis 2",
                    AngleLeg::Horizontal => "leg along axis 3",
                }
            )
        });
        let length = tr.given("Length between work points (joint to joint)", "L", m.length, U::Length);
        let (ra, ra_title) = match m.leg {
            AngleLeg::Vertical => (sec.r22(), "Radius of gyration about the geometric axis parallel to the connected leg (axis 2)"),
            AngleLeg::Horizontal => (sec.r33(), "Radius of gyration about the geometric axis parallel to the connected leg (axis 3)"),
        };
        let ra = tr.given(ra_title, "ra", ra, U::Length);
        let l_ra = tr.value("E5", "Slenderness about the axis parallel to the connected leg", "L/ra", "{L}/{ra}", &[("L", length, U::Length), ("ra", ra, U::Length)], length / ra, U::Dimensionless);
        let inp = [("L/ra", l_ra, U::Dimensionless)];
        let mut lcr = match (planar, l_ra <= if planar { 80.0 } else { 75.0 }) {
            (true, true) => tr.value("E5-1", "Effective slenderness (L/ra ≤ 80)", "Lc/r", "72 + 0.75·{L/ra}", &inp, 72.0 + 0.75 * l_ra, U::Dimensionless),
            (true, false) => tr.value("E5-2", "Effective slenderness (L/ra > 80)", "Lc/r", "32 + 1.25·{L/ra}", &inp, 32.0 + 1.25 * l_ra, U::Dimensionless),
            (false, true) => tr.value("E5-3", "Effective slenderness (L/ra ≤ 75)", "Lc/r", "60 + 0.8·{L/ra}", &inp, 60.0 + 0.8 * l_ra, U::Dimensionless),
            (false, false) => tr.value("E5-4", "Effective slenderness (L/ra > 75)", "Lc/r", "45 + {L/ra}", &inp, 45.0 + l_ra, U::Dimensionless),
        };
        let connected = match m.leg {
            AngleLeg::Vertical => d,
            AngleLeg::Horizontal => b,
        };
        if long > short * (1.0 + 1e-9) && connected < long {
            let (k, floor) = if planar { (4.0, 0.95) } else { (6.0, 0.82) };
            tr.note(|| "Unequal-leg angle connected through its shorter leg: the effective slenderness is increased (E5).".into());
            let inc = tr.value(
                "E5",
                "Effective slenderness, shorter leg connected",
                "Lc/r'",
                &format!("{{Lc/r}} + {k}·(({{bl}}/{{bs}})² − 1)"),
                &[("Lc/r", lcr, U::Dimensionless), ("bl", long, U::Length), ("bs", short, U::Length)],
                lcr + k * (leg_ratio * leg_ratio - 1.0),
                U::Dimensionless,
            );
            lcr = tr.value(
                "E5",
                "Effective slenderness, not below the minor-axis value",
                "Lc/r",
                &format!("max({{Lc/r'}}, {floor}·{{L}}/{{rz}})"),
                &[("Lc/r'", inc, U::Dimensionless), ("L", length, U::Length), ("rz", rz, U::Length)],
                inc.max(floor * length / rz),
                U::Dimensionless,
            );
        }
        if lcr > 200.0 {
            tr.note(|| format!("Lc/r = {lcr:.0} exceeds 200, the limit of E5-2 / E5-4."));
        }
        let fe = tr.value("E3-4", "Elastic buckling stress with the E5 slenderness", "Fe,E5", "π²·{E}/({Lc/r})²", &[("E", e, U::Stress), ("Lc/r", lcr, U::Dimensionless)], euler_stress(e, lcr), U::Stress);
        (fe, lcr, "Fe,E5")
    } else {
        let fe = fe_w.min(fe_z);
        min_traced(tr, "E3", "Flexural buckling stress, principal axes", "Fe,f", &[("Few", fe_w), ("Fez,f", fe_z)], fe, U::Stress);
        (fe, sl_w.max(sl_z), "Fe,f")
    };

    // E4 flexural-torsional buckling (E4 scope: single angles with b/t > 0.71√(E/Fy)).
    let t_long = if d >= b { tv } else { th };
    let bt = tr.value("E4", "Width-to-thickness ratio of the longer leg", "b/t", "{b}/{t}", &[("b", long, U::Length), ("t", t_long, U::Length)], long / t_long, U::Dimensionless);
    let ftb_limit = limit(tr, sec, "E4", "Limit above which flexural-torsional buckling is considered", "λ,FTB", 0.71);
    let fe_torsional = if bt > ftb_limit {
        tr.note(|| "b/t exceeds 0.71√(E/Fy): flexural-torsional buckling is checked (E4-6, principal axes).".into());
        let xo = ax.shear_centre[0] * ax.w[0] + ax.shear_centre[1] * ax.w[1];
        let yo = ax.shear_centre[0] * ax.z[0] + ax.shear_centre[1] * ax.z[1];
        let ro2 = tr.value(
            "E4-9",
            "Polar radius of gyration about the shear centre, squared",
            "ro²",
            "{xo}² + {yo}² + ({Iw} + {Iz})/{A}",
            &[("xo", xo, U::Length), ("yo", yo, U::Length), ("Iw", ax.iw, U::Inertia), ("Iz", ax.iz, U::Inertia), ("A", ag, U::Area)],
            xo * xo + yo * yo + (ax.iw + ax.iz) / ag,
            U::Area,
        );
        let warping = if lcz > 0.0 { PI * PI * e * ax.cw / (lcz * lcz) } else { f64::INFINITY };
        let fez = tr.value(
            "E4-7",
            "Elastic torsional buckling stress",
            "Fe,tz",
            "(π²·{E}·{Cw}/{Lcz}² + {G}·{J})/({A}·{ro²})",
            &[("E", e, U::Stress), ("Cw", ax.cw, U::Warping), ("Lcz", lcz, U::Length), ("G", sec.g, U::Stress), ("J", p.torsion, U::Inertia), ("A", ag, U::Area), ("ro²", ro2, U::Area)],
            (warping + sec.g * p.torsion) / (ag * ro2),
            U::Stress,
        );
        let finite = |v: f64| if v.is_finite() { v } else { 1e300 };
        let root = cubic_root(finite(fe_w), finite(fe_z), finite(fez), xo * xo / ro2, yo * yo / ro2);
        tr.note(|| "xo and yo are the shear-centre coordinates along the major and minor principal axes.".into());
        Some(tr.value(
            "E4-6",
            "Flexural-torsional buckling stress, lowest root of the cubic",
            "Fe,t",
            "root of ({Fe}−{Few})({Fe}−{Fez,f})({Fe}−{Fe,tz}) − {Fe}²({Fe}−{Fez,f})({xo}/ro)² − {Fe}²({Fe}−{Few})({yo}/ro)²",
            &[("Few", fe_w, U::Stress), ("Fez,f", fe_z, U::Stress), ("Fe,tz", fez, U::Stress), ("xo", xo, U::Length), ("yo", yo, U::Length), ("Fe", root, U::Stress)],
            if root >= 1e299 { f64::INFINITY } else { root },
            U::Stress,
        ))
    } else {
        tr.note(|| "b/t does not exceed 0.71√(E/Fy): flexural-torsional buckling need not be considered (E4, E5).".into());
        None
    };

    let mut fe = fe_flex;
    let mut mode = if e5.is_some() { "E5 flexural buckling" } else { "E3 flexural buckling" };
    let mut candidates = vec![(flex_symbol, fe_flex)];
    if let Some(ft) = fe_torsional {
        candidates.push(("Fe,t", ft));
        if ft < fe {
            fe = ft;
            mode = "E4 flexural-torsional buckling";
        }
    }
    min_traced(tr, "E3", "Governing elastic buckling stress", "Fe", &candidates, fe, U::Stress);
    tr.note(|| format!("The lowest elastic buckling stress governs: {mode}."));
    let sp = tr.spec();
    let (fcr, branch) = if fe.is_infinite() {
        tr.note(|| sp.ch_e_owned("No buckling length: the critical stress equals the yield stress.".into()));
        (tr.value("E3", &sp.ch_e("Critical stress without buckling"), &sp.ch_e("Fcr"), "{Fy}", &[("Fy", fy, U::Stress)], fy, U::Stress), "E3-2")
    } else {
        critical_stress_with(fy, fe, tr)
    };
    let slender = class.has_slender_compression_element();
    let ae = if slender {
        tr.note(|| "At least one leg is slender for axial compression, so the effective area is used (E7).".into());
        effective_area(sec, class, fcr, tr)?
    } else {
        tr.note(|| "No leg is slender for axial compression: the full area is effective.".into());
        tr.value("E3", "Effective area (full section)", "Ae", "{Ag}", &[("Ag", ag, U::Area)], ag, U::Area)
    };
    let nominal = tr.value(
        if slender { "E7-1" } else { "E3-1" },
        "Nominal compressive strength",
        "Pn",
        &sp.ch_e("{Fcr}·{Ae}"),
        &[(&sp.ch_e("Fcr"), fcr, U::Stress), ("Ae", ae, U::Area)],
        fcr * ae,
        U::Force,
    );
    let available = available_traced(tr, method, "E1", "Available compressive strength", "Pc", "Pn", nominal, ("φc", 0.90), ("Ωc", 1.67), U::Force);
    Ok(CompressionStrength {
        lc33,
        lc22,
        lcz,
        slenderness_33: sl_w,
        slenderness_22: slenderness_flex,
        fe_33: fe_w,
        fe_22: fe_flex,
        fe_torsional,
        fe,
        fcr,
        ae,
        nominal,
        phi: 0.90,
        omega: 1.67,
        available,
        equation: format!("{mode} ({branch}{})", if slender { ", E7 slender elements" } else { "" }),
        built_up: None,
    })
}

// ---------------------------------------------------------------------------
// Flexure (chapter F)
// ---------------------------------------------------------------------------

/// Flexural strength of an angle, tee or double angle about `axis` for the
/// moment `sense` (both senses, the weaker governing, when the sign is unknown).
pub(crate) fn flexure(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    sense: MomentSense,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let sign_matters = matches!(
        (sec.shape, axis),
        (SteelShape::Angle { .. }, _) | (SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. }, BendingAxis::Axis33)
    );
    let positive = match sense.at_point {
        Some(p) => p,
        None if sign_matters => {
            // Unknown sign: the weaker sense governs.
            let pos = flexure_signed(sec, class, axis, lb, cb, sense.with_point(true), &mut Tr::off_in(tr.spec()));
            let neg = flexure_signed(sec, class, axis, lb, cb, sense.with_point(false), &mut Tr::off_in(tr.spec()));
            let positive = pos.nominal <= neg.nominal;
            tr.note(|| {
                format!(
                    "No moment at this point: the weaker of the two senses is shown ({} moment).",
                    if positive { "positive" } else { "negative" }
                )
            });
            positive
        }
        None => true,
    };
    Ok(flexure_signed(sec, class, axis, lb, cb, sense.with_point(positive), tr))
}

fn flexure_signed(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    sense: MomentSense,
    tr: &mut Tr,
) -> FlexureStrength {
    let positive = sense.at_point.unwrap_or(true);
    match (sec.shape, axis) {
        (SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. }, BendingAxis::Axis33) => {
            f9(sec, class, lb, !positive, sense.segment_negative, tr)
        }
        (SteelShape::Tee { .. }, BendingAxis::Axis22) => tee_minor(sec, class, tr),
        (SteelShape::DoubleAngle { .. }, BendingAxis::Axis22) => double_angle_minor(sec, class, tr),
        (SteelShape::Angle { .. }, BendingAxis::Axis33) => angle_major(sec, class, lb, cb, positive, tr),
        (SteelShape::Angle { .. }, BendingAxis::Axis22) => angle_minor(sec, class, positive, tr),
        _ => unreachable!("angle, tee or double angle"),
    }
}

fn element(list: &[ElementSlenderness], name: &str) -> ElementSlenderness {
    Classification::element(list, name).expect("element classified")
}

/// F10.3 leg local buckling with the elastic section modulus `sc` to the toe
/// in compression; adds the limit state to `limits` (none for a compact leg).
fn leg_local_buckling(sec: &SteelSection, leg: &ElementSlenderness, sc: f64, sc_symbol: &'static str, limits: &mut Limits, tr: &mut Tr) {
    let (e, fy) = (sec.e, sec.fy);
    let bt = leg.ratio;
    match leg.class {
        ElementClass::Compact | ElementClass::Nonslender => {
            tr.note(|| format!("The {} in compression is compact: leg local buckling does not apply (F10.3(a)).", leg.element));
        }
        ElementClass::Noncompact => {
            tr.note(|| format!("The {} in compression is noncompact (F10.3(b)).", leg.element));
            limits.add(
                tr.value(
                    "F10-6",
                    "Nominal strength for leg local buckling (noncompact)",
                    "Mn,LLB",
                    &format!("{{Fy}}·{{{sc_symbol}}}·(2.43 − 1.72·{{b/t}}·√({{Fy}}/{{E}}))"),
                    &[("Fy", fy, U::Stress), (sc_symbol, sc, U::SectionModulus), ("b/t", bt, U::Dimensionless), ("E", e, U::Stress)],
                    fy * sc * (2.43 - 1.72 * bt * (fy / e).sqrt()),
                    U::Moment,
                ),
                "F10-6 leg local buckling",
                "Mn,LLB",
            );
        }
        ElementClass::Slender => {
            tr.note(|| format!("The {} in compression is slender (F10.3(c)).", leg.element));
            let fcr = tr.value("F10-8", "Critical stress for leg local buckling", "Fcr,LLB", "0.71·{E}/({b/t})²", &[("E", e, U::Stress), ("b/t", bt, U::Dimensionless)], 0.71 * e / (bt * bt), U::Stress);
            limits.add(
                tr.value(
                    "F10-7",
                    "Nominal strength for leg local buckling (slender)",
                    "Mn,LLB",
                    &format!("{{Fcr,LLB}}·{{{sc_symbol}}}"),
                    &[("Fcr,LLB", fcr, U::Stress), (sc_symbol, sc, U::SectionModulus)],
                    fcr * sc,
                    U::Moment,
                ),
                "F10-7 leg local buckling",
                "Mn,LLB",
            );
        }
    }
}

/// F10-2 / F10-3: strength from the elastic lateral-torsional buckling moment.
fn f10_ltb(tr: &mut Tr, clause_note: &str, my: f64, mcr: f64, cap: f64, limits: &mut Limits) {
    let r = tr.value("F10.2", "Ratio of the yield moment to the elastic buckling moment", "My/Mcr", "{My}/{Mcr}", &[("My", my, U::Moment), ("Mcr", mcr, U::Moment)], my / mcr, U::Dimensionless);
    if r <= 1.0 {
        tr.note(|| format!("My/Mcr ≤ 1: inelastic lateral-torsional buckling (F10-2{clause_note})."));
        limits.add(
            tr.value(
                "F10-2",
                "Nominal strength for lateral-torsional buckling",
                "Mn,LTB",
                "min((1.92 − 1.17·√({My/Mcr}))·{My}, {Mcap})",
                &[("My/Mcr", r, U::Dimensionless), ("My", my, U::Moment), ("Mcap", cap, U::Moment)],
                ((1.92 - 1.17 * r.sqrt()) * my).min(cap),
                U::Moment,
            ),
            "F10-2 LTB (inelastic)",
            "Mn,LTB",
        );
    } else {
        tr.note(|| format!("My/Mcr > 1: elastic lateral-torsional buckling (F10-3{clause_note})."));
        limits.add(
            tr.value(
                "F10-3",
                "Nominal strength for lateral-torsional buckling",
                "Mn,LTB",
                "(0.92 − 0.17·{Mcr}/{My})·{Mcr}",
                &[("Mcr", mcr, U::Moment), ("My", my, U::Moment)],
                (0.92 - 0.17 * mcr / my) * mcr,
                U::Moment,
            ),
            "F10-3 LTB (elastic)",
            "Mn,LTB",
        );
    }
}

/// F9: tees and double angles bent in the plane of symmetry (about axis 3).
fn f9(sec: &SteelSection, class: &Classification, lb: f64, stem_compression: bool, stem_compressed_in_segment: bool, tr: &mut Tr) -> FlexureStrength {
    let double = matches!(sec.shape, SteelShape::DoubleAngle { .. });
    let (stem, flange) = if double { ("web legs", "flange legs") } else { ("stem", "flange") };
    let g = symmetric_geometry(sec);
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let d = g.depth;
    tr.note(|| {
        format!(
            "{} bent in its plane of symmetry (F9). Positive M3 compresses the {flange}; at this \
             point the {stem} {} in {}.",
            if double { "Double angle" } else { "Tee" },
            if double { "are" } else { "is" },
            if stem_compression { "compression" } else { "tension" }
        )
    });
    let mut limits = Limits::new();
    let sx = tr.value(
        "F9",
        "Elastic section modulus about axis 3 (smaller value)",
        "Sx",
        "min({S33,f}, {S33,s})",
        &[("S33,f", g.s_flange, U::SectionModulus), ("S33,s", g.s_stem, U::SectionModulus)],
        g.s_flange.min(g.s_stem),
        U::SectionModulus,
    );
    let my = tr.value("F9-3", "Yield moment", "My", "{Fy}·{Sx}", &[("Fy", fy, U::Stress), ("Sx", sx, U::SectionModulus)], fy * sx, U::Moment);
    // 1. Yielding.
    let mp = if !stem_compression {
        tr.value(
            "F9-2",
            &format!("Plastic moment, {stem} in tension (not above 1.6My)"),
            "Mp",
            "min({Fy}·{Z33}, 1.6·{My})",
            &[("Fy", fy, U::Stress), ("Z33", p.z33, U::SectionModulus), ("My", my, U::Moment)],
            (fy * p.z33).min(1.6 * my),
            U::Moment,
        )
    } else if double {
        tr.value("F9-5", "Plastic moment, web legs in compression", "Mp", "1.5·{My}", &[("My", my, U::Moment)], 1.5 * my, U::Moment)
    } else {
        tr.value("F9-4", "Plastic moment, stem in compression", "Mp", "{My}", &[("My", my, U::Moment)], my, U::Moment)
    };
    limits.add(yielding(tr, "F9-1", "Mp", mp), "F9-1 yielding", "Mn,Y");

    // 2. Lateral-torsional buckling.
    let (iy, j) = (p.i22, p.torsion);
    let root = (iy * j).sqrt();
    let (mut lp_out, mut lr_out) = (None, None);
    if !(lb > 0.0) {
        tr.note(|| "Continuous lateral bracing (Lb = 0): lateral-torsional buckling does not apply.".into());
    } else {
        tr.note(|| "F9 lateral-torsional buckling does not use Cb (taken as 1).".into());
        let lb = tr.given("Unbraced length", "Lb", lb, U::Length);
        if !stem_compressed_in_segment {
            tr.note(|| format!("The {stem} {} in tension along the whole unbraced length: F9.2(a).", if double { "are" } else { "is" }));
            let ry = sec.r22();
            let lp = tr.value("F9-8", "Limiting unbraced length for yielding", "Lp", "1.76·{r22}·√({E}/{Fy})", &[("r22", ry, U::Length), ("E", e, U::Stress), ("Fy", fy, U::Stress)], 1.76 * ry * (e / fy).sqrt(), U::Length);
            let lr = tr.value(
                "F9-9",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "1.95·({E}/{Fy})·√({I22}·{J})/{Sx}·√(2.36·({Fy}/{E})·{d}·{Sx}/{J} + 1)",
                &[("E", e, U::Stress), ("Fy", fy, U::Stress), ("I22", iy, U::Inertia), ("J", j, U::Inertia), ("Sx", sx, U::SectionModulus), ("d", d, U::Length)],
                1.95 * (e / fy) * root / sx * (2.36 * (fy / e) * d * sx / j + 1.0).sqrt(),
                U::Length,
            );
            lp_out = Some(lp);
            lr_out = Some(lr);
            crate::steel::aisc360::ltb_range_note(tr, lb, lp, lr, "F9-6", "F9-7");
            if lb > lp && lb <= lr {
                limits.add(
                    tr.value(
                        "F9-6",
                        "Nominal strength for inelastic lateral-torsional buckling",
                        "Mn,LTB",
                        "{Mp} − ({Mp} − {My})·({Lb} − {Lp})/({Lr} − {Lp})",
                        &[("Mp", mp, U::Moment), ("My", my, U::Moment), ("Lb", lb, U::Length), ("Lp", lp, U::Length), ("Lr", lr, U::Length)],
                        mp - (mp - my) * (lb - lp) / (lr - lp),
                        U::Moment,
                    ),
                    "F9-6 LTB (inelastic)",
                    "Mn,LTB",
                );
            } else if lb > lr {
                let bb = tr.value("F9-11", "Lateral-torsional buckling parameter", "B", "2.3·({d}/{Lb})·√({I22}/{J})", &[("d", d, U::Length), ("Lb", lb, U::Length), ("I22", iy, U::Inertia), ("J", j, U::Inertia)], 2.3 * (d / lb) * (iy / j).sqrt(), U::Dimensionless);
                let mcr = mcr_f9(tr, e, lb, iy, j, bb);
                limits.add(tr.value("F9-7", "Nominal strength for elastic lateral-torsional buckling", "Mn,LTB", "{Mcr}", &[("Mcr", mcr, U::Moment)], mcr, U::Moment), "F9-7 LTB (elastic)", "Mn,LTB");
            }
        } else {
            tr.note(|| format!("The {stem} {} in compression somewhere along the unbraced length: F9.2(b).", if double { "are" } else { "is" }));
            let bb = tr.value("F9-12", "Lateral-torsional buckling parameter (stem in compression)", "B", "−2.3·({d}/{Lb})·√({I22}/{J})", &[("d", d, U::Length), ("Lb", lb, U::Length), ("I22", iy, U::Inertia), ("J", j, U::Inertia)], -2.3 * (d / lb) * (iy / j).sqrt(), U::Dimensionless);
            let mcr = mcr_f9(tr, e, lb, iy, j, bb);
            if double {
                tr.note(|| "Double-angle web legs in compression: Mn from F10-2 / F10-3 with this Mcr and My (F9.2(b)(2)).".into());
                f10_ltb(tr, ", F9.2(b)(2)", my, mcr, 1.5 * my, &mut limits);
            } else {
                limits.add(
                    tr.value("F9-13", "Nominal strength for lateral-torsional buckling (not above My)", "Mn,LTB", "min({Mcr}, {My})", &[("Mcr", mcr, U::Moment), ("My", my, U::Moment)], mcr.min(my), U::Moment),
                    "F9-13 LTB (stem in compression)",
                    "Mn,LTB",
                );
            }
        }
    }

    // 3. / 4. Local buckling of the element in flexural compression.
    if !stem_compression {
        let fl = element(&class.flexure_33, if double { FLANGE_LEGS } else { FLANGE });
        if double {
            tr.note(|| "Flange legs in compression: leg local buckling by F10.3 with Sc to the flange (F9.3(b)).".into());
            leg_local_buckling(sec, &fl, g.s_flange, "S33,f", &mut limits, tr);
        } else {
            match fl.class {
                ElementClass::Compact | ElementClass::Nonslender => {
                    tr.note(|| "Compact flange: flange local buckling does not apply (F9.3(a)(1)).".into());
                }
                ElementClass::Noncompact => {
                    tr.note(|| "Noncompact flange in compression (F9.3(a)(2)).".into());
                    limits.add(
                        tr.value(
                            "F9-14",
                            "Nominal strength for flange local buckling (noncompact), not above 1.6My",
                            "Mn,FLB",
                            "min({Mp} − ({Mp} − 0.7·{Fy}·{S33,f})·({λf} − {λp,f})/({λr,f} − {λp,f}), 1.6·{My})",
                            &[("Mp", mp, U::Moment), ("Fy", fy, U::Stress), ("S33,f", g.s_flange, U::SectionModulus), ("λf", fl.ratio, U::Dimensionless), ("λp,f", fl.lambda_p.unwrap_or(0.0), U::Dimensionless), ("λr,f", fl.lambda_r, U::Dimensionless), ("My", my, U::Moment)],
                            (mp - (mp - 0.7 * fy * g.s_flange) * (fl.ratio - fl.lambda_p.unwrap_or(0.0)) / (fl.lambda_r - fl.lambda_p.unwrap_or(0.0))).min(1.6 * my),
                            U::Moment,
                        ),
                        "F9-14 FLB",
                        "Mn,FLB",
                    );
                }
                ElementClass::Slender => {
                    tr.note(|| "Slender flange in compression (F9.3(a)(3)).".into());
                    limits.add(
                        tr.value("F9-15", "Nominal strength for flange local buckling (slender)", "Mn,FLB", "0.7·{E}·{S33,f}/({λf})²", &[("E", e, U::Stress), ("S33,f", g.s_flange, U::SectionModulus), ("λf", fl.ratio, U::Dimensionless)], 0.7 * e * g.s_flange / (fl.ratio * fl.ratio), U::Moment),
                        "F9-15 FLB",
                        "Mn,FLB",
                    );
                }
            }
        }
    } else if double {
        let wl = element(&class.flexure_33, WEB_LEGS);
        tr.note(|| "Web legs in flexural compression: leg local buckling by F10.3 with Sc to the leg tips (F9.4(b)).".into());
        leg_local_buckling(sec, &wl, g.s_stem, "S33,s", &mut limits, tr);
    } else {
        let st = element(&class.flexure_33, STEM);
        let dt = st.ratio;
        let inputs = [("d/tw", dt, U::Dimensionless), ("Fy", fy, U::Stress), ("E", e, U::Stress)];
        let lp = st.lambda_p.unwrap_or(0.0);
        let fcr = if dt <= lp {
            tr.note(|| "d/tw ≤ 0.84√(E/Fy): the stem reaches yield (F9-17).".into());
            tr.value("F9-17", "Critical stress of the stem", "Fcr,s", "{Fy}", &[("Fy", fy, U::Stress)], fy, U::Stress)
        } else if dt <= st.lambda_r {
            tr.note(|| "0.84√(E/Fy) < d/tw ≤ 1.52√(E/Fy): inelastic stem local buckling (F9-18).".into());
            tr.value("F9-18", "Critical stress of the stem", "Fcr,s", "(1.43 − 0.515·{d/tw}·√({Fy}/{E}))·{Fy}", &inputs, (1.43 - 0.515 * dt * (fy / e).sqrt()) * fy, U::Stress)
        } else {
            tr.note(|| "d/tw > 1.52√(E/Fy): elastic stem local buckling (F9-19).".into());
            tr.value("F9-19", "Critical stress of the stem", "Fcr,s", "1.52·{E}/({d/tw})²", &[("E", e, U::Stress), ("d/tw", dt, U::Dimensionless)], 1.52 * e / (dt * dt), U::Stress)
        };
        limits.add(
            tr.value("F9-16", "Nominal strength for local buckling of the stem", "Mn,SLB", "{Fcr,s}·{S33,s}", &[("Fcr,s", fcr, U::Stress), ("S33,s", g.s_stem, U::SectionModulus)], fcr * g.s_stem, U::Moment),
            "F9-16 stem local buckling",
            "Mn,SLB",
        );
    }
    result(mp, lp_out, lr_out, &limits, tr)
}

/// F9-10: Mcr = 1.95·E/Lb·√(Iy·J)·(B + √(1 + B²)).
fn mcr_f9(tr: &mut Tr, e: f64, lb: f64, iy: f64, j: f64, bb: f64) -> f64 {
    tr.value(
        "F9-10",
        "Elastic lateral-torsional buckling moment",
        "Mcr",
        "1.95·{E}/{Lb}·√({I22}·{J})·({B} + √(1 + {B}²))",
        &[("E", e, U::Stress), ("Lb", lb, U::Length), ("I22", iy, U::Inertia), ("J", j, U::Inertia), ("B", bb, U::Dimensionless)],
        1.95 * e / lb * (iy * j).sqrt() * (bb + (1.0 + bb * bb).sqrt()),
        U::Moment,
    )
}

/// Tee bent about its axis of symmetry (axis 2): yielding and flange local
/// buckling as F6 gives them for I-shapes (Keystone's approach).
fn tee_minor(sec: &SteelSection, class: &Classification, tr: &mut Tr) -> FlexureStrength {
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let sp = tr.spec();
    tr.note(|| {
        format!(
            "Tee bent about its axis of symmetry (axis 2). {} F9 covers bending in the \
             plane of symmetry only; Keystone applies F6 (yielding and flange local buckling) as \
             for the flanges of I-shapes.",
            sp.label()
        )
    });
    let mut limits = Limits::new();
    let mp = tr.value("F6-1", "Plastic moment about axis 2 (not above 1.6FyS22)", "Mp", "min({Fy}·{Z22}, 1.6·{Fy}·{S22})", &[("Fy", fy, U::Stress), ("Z22", p.z22, U::SectionModulus), ("S22", p.s22, U::SectionModulus)], (fy * p.z22).min(1.6 * fy * p.s22), U::Moment);
    limits.add(yielding(tr, "F6-1", "Mp", mp), "F6-1 yielding (tee, Keystone)", "Mn,Y");
    let fl = element(&class.flexure_22, FLANGE);
    match fl.class {
        ElementClass::Compact | ElementClass::Nonslender => tr.note(|| "Compact flange: no flange local buckling.".into()),
        ElementClass::Noncompact => {
            let lp = fl.lambda_p.unwrap_or(0.0);
            limits.add(
                tr.value(
                    "F6-2",
                    "Nominal strength for flange local buckling (noncompact)",
                    "Mn,FLB",
                    "{Mp} − ({Mp} − 0.7·{Fy}·{S22})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                    &[("Mp", mp, U::Moment), ("Fy", fy, U::Stress), ("S22", p.s22, U::SectionModulus), ("λf", fl.ratio, U::Dimensionless), ("λp,f", lp, U::Dimensionless), ("λr,f", fl.lambda_r, U::Dimensionless)],
                    mp - (mp - 0.7 * fy * p.s22) * (fl.ratio - lp) / (fl.lambda_r - lp),
                    U::Moment,
                ),
                "F6-2 FLB (tee, Keystone)",
                "Mn,FLB",
            );
        }
        ElementClass::Slender => {
            let k = f6_4_coefficient(sp);
            let fcr = tr.value("F6-4", "Critical stress for flange local buckling", "Fcr", &format!("{k:.2}·{{E}}/({{λf}})²"), &[("E", e, U::Stress), ("λf", fl.ratio, U::Dimensionless)], k * e / (fl.ratio * fl.ratio), U::Stress);
            limits.add(tr.value("F6-3", "Nominal strength for flange local buckling (slender)", "Mn,FLB", "{Fcr}·{S22}", &[("Fcr", fcr, U::Stress), ("S22", p.s22, U::SectionModulus)], fcr * p.s22, U::Moment), "F6-3 FLB (tee, Keystone)", "Mn,FLB");
        }
    }
    result(mp, None, None, &limits, tr)
}

/// Double angle bent about its axis of symmetry (axis 2): yielding at 1.5My
/// (not above FyZ) and local buckling of the flange legs by F10.3 (Keystone).
fn double_angle_minor(sec: &SteelSection, class: &Classification, tr: &mut Tr) -> FlexureStrength {
    let p = &sec.props;
    let fy = sec.fy;
    let sp = tr.spec();
    tr.note(|| {
        format!(
            "Double angle bent about its axis of symmetry (axis 2). {} F9 covers bending \
             in the plane of symmetry only; Keystone treats the angles as in F10 (yielding at \
             1.5My, not above FyZ22, and leg local buckling of the outstanding legs).",
            sp.label()
        )
    });
    let mut limits = Limits::new();
    let my = tr.value("F10-1", "Yield moment about axis 2", "My", "{Fy}·{S22}", &[("Fy", fy, U::Stress), ("S22", p.s22, U::SectionModulus)], fy * p.s22, U::Moment);
    let mp = tr.value("F10-1", "Yielding strength", "Mp", "min(1.5·{My}, {Fy}·{Z22})", &[("My", my, U::Moment), ("Fy", fy, U::Stress), ("Z22", p.z22, U::SectionModulus)], (1.5 * my).min(fy * p.z22), U::Moment);
    limits.add(yielding(tr, "F10-1", "Mp", mp), "F10-1 yielding (double angle, Keystone)", "Mn,Y");
    let fl = element(&class.flexure_22, FLANGE_LEGS);
    leg_local_buckling(sec, &fl, p.s22, "S22", &mut limits, tr);
    result(mp, None, None, &limits, tr)
}

/// Section modulus of the principal axis `u` (inertia `i`) to the corner of
/// `points` furthest from that axis.
fn modulus_to(points: &[[f64; 2]], u: [f64; 2], i: f64) -> f64 {
    i / points.iter().map(|&p| coef(p, u).abs()).fold(0.0, f64::max)
}

/// F10, major principal axis w: yielding, lateral-torsional buckling (F10-4)
/// and local buckling of the leg whose tip is in compression.
fn angle_major(sec: &SteelSection, class: &Classification, lb: f64, cb: f64, positive: bool, tr: &mut Tr) -> FlexureStrength {
    let SteelShape::Angle { d, b, tv, th } = sec.shape else { unreachable!("single angle") };
    let ax = angle_axes(sec).expect("single angle");
    let pts = angle_points(sec, &ax);
    let (e, fy) = (sec.e, sec.fy);
    let sign = if positive { 1.0 } else { -1.0 };
    tr.note(|| {
        format!(
            "Single angle bent about its major principal axis w (F10), {} moment Mw.",
            if positive { "positive" } else { "negative" }
        )
    });
    let mut limits = Limits::new();
    let sw = tr.value("F10", "Elastic section modulus about w (extreme corner)", "Sw", "{Iw}/cmax", &[("Iw", ax.iw, U::Inertia)], modulus_to(&pts.all(), ax.w, ax.iw), U::SectionModulus);
    let my = tr.value("F10-1", "Yield moment about w", "My", "{Fy}·{Sw}", &[("Fy", fy, U::Stress), ("Sw", sw, U::SectionModulus)], fy * sw, U::Moment);
    let mp = tr.value("F10-1", "Nominal strength for yielding", "Mn,Y", "1.5·{My}", &[("My", my, U::Moment)], 1.5 * my, U::Moment);
    limits.add(mp, "F10-1 yielding", "Mn,Y");

    // Which leg tip is in compression: σ ∝ Mw·cw.
    let mid = |c: [[f64; 2]; 2]| [(c[0][0] + c[1][0]) / 2.0, (c[0][1] + c[1][1]) / 2.0];
    let s2 = sign * coef(mid(pts.tip2), ax.w);
    let s3 = sign * coef(mid(pts.tip3), ax.w);
    let leg2_compressed = s2 < s3;
    let (leg_len, other_len, leg_name, tip) = if leg2_compressed { (d, b, LEG2, pts.tip2) } else { (b, d, LEG3, pts.tip3) };
    tr.note(|| format!("The tip of the {leg_name} is in compression."));

    if lb > 0.0 {
        let cb_used = tr.value("F10.2", "Cb for single angles (not above 1.5)", "Cb,a", "min({Cb}, 1.5)", &[("Cb", cb, U::Dimensionless)], cb.min(1.5), U::Dimensionless);
        let beta = if ax.beta_w == 0.0 {
            tr.note(|| "Equal legs: βw = 0.".into());
            0.0
        } else if leg_len < other_len {
            tr.note(|| "The shorter leg is in compression: βw is positive.".into());
            ax.beta_w
        } else {
            tr.note(|| "The longer leg is in compression: βw is negative.".into());
            -ax.beta_w
        };
        let beta = tr.given("Section property for the major-axis buckling of the angle", "βw", beta, U::Length);
        let t = tr.value("F10.2", "Leg thickness (the thinner leg)", "t", "min({t2}, {t3})", &[("t2", tv, U::Length), ("t3", th, U::Length)], tv.min(th), U::Length);
        let rz = (ax.iz / sec.area()).sqrt();
        let x = 4.4 * beta * rz / (lb * t);
        let mcr = tr.value(
            "F10-4",
            "Elastic lateral-torsional buckling moment about the major principal axis",
            "Mcr",
            "9·{E}·{A}·{rz}·{t}·{Cb,a}/(8·{Lb})·[√(1 + (4.4·{βw}·{rz}/({Lb}·{t}))²) + 4.4·{βw}·{rz}/({Lb}·{t})]",
            &[("E", e, U::Stress), ("A", sec.area(), U::Area), ("rz", rz, U::Length), ("t", t, U::Length), ("Cb,a", cb_used, U::Dimensionless), ("Lb", lb, U::Length), ("βw", beta, U::Length)],
            9.0 * e * sec.area() * rz * t * cb_used / (8.0 * lb) * ((1.0 + x * x).sqrt() + x),
            U::Moment,
        );
        f10_ltb(tr, "", my, mcr, 1.5 * my, &mut limits);
    } else {
        tr.note(|| "Continuous lateral-torsional restraint (Lb = 0): lateral-torsional buckling does not apply.".into());
    }
    let leg = element(&class.flexure_33, leg_name);
    let sc = tr.value("F10.3", "Elastic section modulus about w to the compressed tip", "Sc", "{Iw}/cw,tip", &[("Iw", ax.iw, U::Inertia)], modulus_to(&tip, ax.w, ax.iw), U::SectionModulus);
    leg_local_buckling(sec, &leg, sc, "Sc", &mut limits, tr);
    result(mp, None, None, &limits, tr)
}

/// F10, minor principal axis z: yielding and leg local buckling of the leg
/// tips in compression (no lateral-torsional buckling about the minor axis).
fn angle_minor(sec: &SteelSection, class: &Classification, positive: bool, tr: &mut Tr) -> FlexureStrength {
    let ax = angle_axes(sec).expect("single angle");
    let pts = angle_points(sec, &ax);
    let fy = sec.fy;
    let sign = if positive { 1.0 } else { -1.0 };
    tr.note(|| {
        format!(
            "Single angle bent about its minor principal axis z (F10), {} moment Mz; lateral-torsional \
             buckling does not apply about the minor axis.",
            if positive { "positive" } else { "negative" }
        )
    });
    let mut limits = Limits::new();
    let sz = tr.value("F10", "Elastic section modulus about z (extreme corner)", "Sz", "{Iz}/cmax", &[("Iz", ax.iz, U::Inertia)], modulus_to(&pts.all(), ax.z, ax.iz), U::SectionModulus);
    let my = tr.value("F10-1", "Yield moment about z", "My", "{Fy}·{Sz}", &[("Fy", fy, U::Stress), ("Sz", sz, U::SectionModulus)], fy * sz, U::Moment);
    let mp = tr.value("F10-1", "Nominal strength for yielding", "Mn,Y", "1.5·{My}", &[("My", my, U::Moment)], 1.5 * my, U::Moment);
    limits.add(mp, "F10-1 yielding", "Mn,Y");
    let mut any = false;
    for (tip, name) in [(pts.tip2, LEG2), (pts.tip3, LEG3)] {
        let mid = [(tip[0][0] + tip[1][0]) / 2.0, (tip[0][1] + tip[1][1]) / 2.0];
        if sign * coef(mid, ax.z) < 0.0 {
            any = true;
            tr.note(|| format!("The tip of the {name} is in compression."));
            let leg = element(&class.flexure_22, name);
            let sc = tr.value("F10.3", "Elastic section modulus about z to the compressed tip", "Sc", "{Iz}/cz,tip", &[("Iz", ax.iz, U::Inertia)], modulus_to(&tip, ax.z, ax.iz), U::SectionModulus);
            leg_local_buckling(sec, &leg, sc, "Sc", &mut limits, tr);
        }
    }
    if !any {
        tr.note(|| "The leg tips are in tension: leg local buckling does not apply.".into());
    }
    result(mp, None, None, &limits, tr)
}

// ---------------------------------------------------------------------------
// Shear (chapter G)
// ---------------------------------------------------------------------------

/// G3 / G6 shear of an angle, tee or double angle along local 2 (`Axis33`)
/// or local 3 (`Axis22`): (area, Cv2, Vn, equation).
pub(crate) fn shear(sec: &SteelSection, axis: BendingAxis, tr: &mut Tr) -> (f64, f64, f64, &'static str) {
    let (e, fy) = (sec.e, sec.fy);
    // (number of elements, width, thickness, slenderness width, title, equation)
    let (n, b, t, hb, what, eq) = match (sec.shape, axis) {
        (SteelShape::Angle { d, tv, .. }, BendingAxis::Axis33) => (1.0, d, tv, d, "the leg along axis 2", "G3-1 angle leg shear"),
        (SteelShape::Angle { b, th, .. }, BendingAxis::Axis22) => (1.0, b, th, b, "the leg along axis 3", "G3-1 angle leg shear"),
        (SteelShape::Tee { d, tw, .. }, BendingAxis::Axis33) => (1.0, d, tw, d, "the stem (full depth)", "G3-1 tee stem shear"),
        (SteelShape::Tee { bf, tf, .. }, BendingAxis::Axis22) => (1.0, bf, tf, bf / 2.0, "the flange (G6, h/t = bf/2tf)", "G6-1 tee flange shear"),
        (SteelShape::DoubleAngle { d, tw, .. }, BendingAxis::Axis33) => (2.0, d, tw, d, "the two web legs", "G3-1 double angle web legs"),
        (SteelShape::DoubleAngle { b, tf, .. }, BendingAxis::Axis22) => (2.0, b, tf, b, "the two flange legs", "G3-1 double angle flange legs"),
        _ => unreachable!("angle, tee or double angle"),
    };
    tr.note(|| format!("Shear is resisted by {what}; kv = 1.2 (G3, G6)."));
    let h_t = tr.value("G3", "Slenderness of the shear-resisting element", "h/t", "{b}/{t}", &[("b", hb, U::Length), ("t", t, U::Length)], hb / t, U::Dimensionless);
    let cv = cv2_with(h_t, 1.2, e, fy, tr);
    let area = tr.value("G3", "Shear area", "Av", &format!("{n}·{{b}}·{{t}}"), &[("b", b, U::Length), ("t", t, U::Length)], n * b * t, U::Area);
    let vn = tr.value(
        if eq.starts_with("G6") { "G6-1" } else { "G3-1" },
        "Nominal shear strength",
        "Vn",
        "0.6·{Fy}·{Av}·{Cv2}",
        &[("Fy", fy, U::Stress), ("Av", area, U::Area), ("Cv2", cv, U::Dimensionless)],
        0.6 * fy * area * cv,
        U::Force,
    );
    (area, cv, vn, eq)
}

// ---------------------------------------------------------------------------
// Combined forces (H2)
// ---------------------------------------------------------------------------

fn quotient(demand: f64, capacity: f64) -> f64 {
    if demand == 0.0 {
        0.0
    } else if capacity > 0.0 {
        demand / capacity
    } else {
        f64::INFINITY
    }
}

/// H2-1 interaction of a single angle: |fra/Fca + frbw/Fcbw + frbz/Fcbz| at the
/// heel and the four tip corners, with signs (tension positive). Since
/// Fcb = Mc/S at each point, every flexural term is ±Mr/Mc. `pr` is the axial
/// force (tension positive) and `pc` the available strength for its sign;
/// `mw`, `mz` the principal moments and `mcw`, `mcz` their available strengths.
#[allow(clippy::too_many_arguments)]
pub fn h2_interaction(sec: &SteelSection, pr: f64, pc: f64, mw: f64, mcw: f64, mz: f64, mcz: f64) -> Interaction {
    h2_interaction_with(sec, pr, pc, mw, mcw, mz, mcz, &mut Tr::off())
}

/// [`h2_interaction`] that also records the calculation in `trace`.
#[allow(clippy::too_many_arguments)]
pub fn h2_interaction_traced(sec: &SteelSection, pr: f64, pc: f64, mw: f64, mcw: f64, mz: f64, mcz: f64, trace: &mut TraceSection) -> Interaction {
    h2_interaction_with(sec, pr, pc, mw, mcw, mz, mcz, &mut Tr::on(trace))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn h2_interaction_with(sec: &SteelSection, pr: f64, pc: f64, mw: f64, mcw: f64, mz: f64, mcz: f64, tr: &mut Tr) -> Interaction {
    let ax = angle_axes(sec).expect("single angle");
    let pts = angle_points(sec, &ax);
    tr.note(|| {
        "H2: stresses are combined at the heel and the leg tips with their signs (tension \
         positive); with Fcb = Mc/S at each point every flexural term is ±Mr/Mc."
            .into()
    });
    let axial = tr.value("H2", "Axial term (tension positive)", "fra/Fca", "{Pr}/{Pc}", &[("Pr", pr, U::Force), ("Pc", pc, U::Force)], if pr == 0.0 { 0.0 } else { quotient(pr.abs(), pc) * pr.signum() }, U::Dimensionless);
    let rw = tr.value("H2", "Flexural term, major principal axis", "Mrw/Mcw", "|{Mrw}|/{Mcw}", &[("Mrw", mw, U::Moment), ("Mcw", mcw, U::Moment)], quotient(mw.abs(), mcw), U::Dimensionless);
    let rz = tr.value("H2", "Flexural term, minor principal axis", "Mrz/Mcz", "|{Mrz}|/{Mcz}", &[("Mrz", mz, U::Moment), ("Mcz", mcz, U::Moment)], quotient(mz.abs(), mcz), U::Dimensionless);
    let points: [(&str, [f64; 2]); 5] = [
        ("heel", pts.heel),
        ("tip of the leg along 2, outer corner", pts.tip2[0]),
        ("tip of the leg along 2, inner corner", pts.tip2[1]),
        ("tip of the leg along 3, outer corner", pts.tip3[0]),
        ("tip of the leg along 3, inner corner", pts.tip3[1]),
    ];
    let sgn = |v: f64, scale: f64| if v.abs() <= 1e-9 * scale { 0.0 } else { v.signum() };
    let size = pts.all().iter().fold(0.0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let mut ratio: f64 = 0.0;
    for (name, p) in points {
        let sw = sgn(mw, 0.0) * sgn(coef(p, ax.w), size);
        let sz = sgn(mz, 0.0) * sgn(coef(p, ax.z), size);
        let f = axial + sw * rw + sz * rz;
        if tr.is_on() {
            tr.value(
                "H2-1",
                &format!("Combined stress ratio at the {name}"),
                &format!("f({name})"),
                &format!("{{fra/Fca}} {} {{Mrw/Mcw}} {} {{Mrz/Mcz}}", if sw < 0.0 { "−" } else { "+" }, if sz < 0.0 { "−" } else { "+" }),
                &[("fra/Fca", axial, U::Dimensionless), ("Mrw/Mcw", rw * sw.abs(), U::Dimensionless), ("Mrz/Mcz", rz * sz.abs(), U::Dimensionless)],
                f,
                U::Dimensionless,
            );
        }
        ratio = ratio.max(f.abs());
    }
    let ratio = tr.value("H2-1", "Largest combined stress ratio", "ratio(H2)", "max|f|", &[], ratio, U::Dimensionless);
    Interaction { axial: axial.abs(), flexure_33: rw, flexure_22: rz, ratio, equation: "H2-1" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{Material, SectionShape};

    fn angle(d: f64, b: f64, t: f64) -> SteelSection {
        let shape = SectionShape::Angle { depth: d, width: b, flange_thickness: t, web_thickness: t, root_radius: 0.0 };
        SteelSection::new(&shape, &Material::steel("S", 345e6, 450e6)).unwrap()
    }

    #[test]
    #[allow(clippy::approx_constant)] // 3.14 is a tabulated βw, not π
    fn beta_w_matches_published_values() {
        // AISC 360-16 Commentary Table C-F10.1 lists βw (in.) for unequal-leg
        // angles: L9x4 6.54, L8x6 3.31, L8x4 5.48, L6x4 3.14, L4x3 1.65. The
        // two-plate model (no fillets, t = 1/2 in.) reproduces them within 1 %.
        let inch = 0.0254;
        for (dl, bl, expected) in [(9.0, 4.0, 6.54), (8.0, 6.0, 3.31), (8.0, 4.0, 5.48), (6.0, 4.0, 3.14), (4.0, 3.0, 1.65)] {
            let ax = angle_axes(&angle(dl * inch, bl * inch, 0.5 * inch)).unwrap();
            let got = ax.beta_w / inch;
            assert!((got - expected).abs() <= 0.01 * expected, "L{dl}x{bl}: βw = {got:.3} in., expected {expected}");
        }
        // Equal legs: the principal axes are at 45°, βw = 0, Iw + Iz = I33 + I22.
        let s = angle(0.1, 0.1, 0.01);
        let ax = angle_axes(&s).unwrap();
        assert_eq!(ax.beta_w, 0.0);
        assert!((ax.alpha_degrees() - 45.0).abs() < 1e-9);
        assert!(((ax.iw + ax.iz) - (s.props.i33 + s.props.i22)).abs() < 1e-12 * ax.iw);
    }

    #[test]
    fn principal_stresses_match_the_geometric_formula() {
        // For bending about local 3 only, the unsymmetric bending formula
        // σ = −(M3·I22·y − M3·I23·z)/(I33·I22 − I23²) (tension positive, sign
        // convention of the analysis) must equal the principal-axis sum.
        let s = angle(0.15, 0.09, 0.012);
        let ax = angle_axes(&s).unwrap();
        let (m2, m3) = (0.0, 10.0e3);
        let (mw, mz) = ax.principal_moments(m2, m3);
        let p = [0.15 - ax.centroid[0], -ax.centroid[1]]; // tip of the long leg
        let principal = mw * coef(p, ax.w) / ax.iw + mz * coef(p, ax.z) / ax.iz;
        let (i33, i22, i23) = (s.props.i33, s.props.i22, ax.i23);
        let geometric = -(m3 * i22 * p[0] - m3 * i23 * p[1]) / (i33 * i22 - i23 * i23);
        assert!((principal - geometric).abs() < 1e-9 * geometric.abs(), "{principal} vs {geometric}");
        assert!(geometric < 0.0, "positive M3 compresses the +2 tip");
    }
}
