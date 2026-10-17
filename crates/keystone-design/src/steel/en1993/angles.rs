//! EN 1993-1-1 checks of single angles, tees and double angles (two angles
//! back to back).
//!
//! The same calculation runs with and without its record ([`Rec`]), so every
//! number in a check sheet is the number the check used.
//!
//! Axes. Tees and double angles are symmetric about local 2: EC3 y-y is
//! local 3 (M3) and z-z local 2 (M2), both principal. Single angles are
//! checked about their principal axes, u-u (major, plays y-y) and v-v (minor,
//! plays z-z) (EN 1993-1-1 1.7(2) and its NOTE); the analysis moments M2, M3
//! are resolved onto them. Stresses are σ = N/A + M·c/I with c the coordinate
//! perpendicular to the bending axis, positive M3 compressing the +2 face as
//! in the analysis.
//!
//! * Classification (5.5, Table 5.2) for the actions at each point, with the
//!   sense of the moments: legs, tee flanges and tee stems are outstands
//!   (sheet 2) with c measured from the root radius (c = h − t − r for an
//!   angle leg, (b − tw)/2 − r for a tee flange, h − tf − r for a tee stem;
//!   EN gives no separate row for tee stems). Angles in compression also meet
//!   sheet 3 (h/t ≤ 15ε and (b + h)/2t ≤ 11.5ε for class 3), except angles in
//!   continuous contact (double angles without a gap); the worse class
//!   governs, as the SBE truss example does (Steel Buildings in Europe,
//!   Single-storey buildings Part 5, App. B).
//! * Class 4 in compression: Aeff of EN 1993-1-5 4.4 (outstands, kσ = 0.43);
//!   angles take one ρ from the larger b̄/t with b̄ the full leg, removed from
//!   every leg tip (Aeff = A − t(1 − ρ)(h + b), SCI P363 Blue Book note 4.2);
//!   the shift eN of the centroid adds ΔM = NEd·eN (6.2.2.5(4), 6.2.9.3(2),
//!   6.3.1.1(2)). Class 4 under bending alone is refused (effective moduli of
//!   these shapes are not implemented).
//! * Cross-section (6.2): tension 6.2.3 (Anet from the net area ratio, which
//!   must include the EN 1993-1-8 3.10.3 reduction for angles connected by one
//!   leg, 6.2.3(5)), compression 6.2.4, bending with Wpl (classes 1 and 2 of
//!   tees and double angles), Wel,min (class 3 and all single angles, whose
//!   plastic moduli about u-u and v-v are not tabulated), and the linear
//!   interaction of 6.2.1(7) / (6.44); shear 6.2.6 with Av of a rolled tee
//!   (6.2.6(3)(c)) and the legs parallel to the force for angles (Keystone);
//!   VEd > 0.5Vpl,Rd reduces the whole section by (1 − ρ) (6.2.8, conservative).
//! * Buckling (6.3.1): flexural about both axes, Table 6.2 curve b for angles
//!   and double angles (L-sections) and c for tees (T-sections), and
//!   torsional-flexural buckling (6.3.1.4) from the lowest root of the cubic
//!   of the open section with the warping constant neglected (conservative),
//!   curve of the z-z axis. Single angles connected by two or more bolts or
//!   welds as truss web members may use Annex BB.1.2 instead: λ̄eff,v = 0.35 +
//!   0.7λ̄v, λ̄eff,y = 0.50 + 0.7λ̄y and λ̄eff,z = 0.50 + 0.7λ̄z on the geometric
//!   axes, with pure torsional buckling Ncr,T = A·G·IT/I0 (the SCI P363 Blue
//!   Book method). Double angles act as one member when interconnected at no
//!   more than 15 imin (6.4.4, Table 6.9); beyond that the reduction of the
//!   individual angle between interconnections multiplies χ (the conservative
//!   method of the SBE truss guide, 4.1.x).
//! * Lateral-torsional buckling (6.3.2.2, curve d of Table 6.4, other
//!   sections) about y-y (tees, double angles) or u-u (single angles) when
//!   that is the major axis: Mcr of a mono-symmetric section in uniform
//!   moment, Mcr = π²EIz/L²·[√(Iw/Iz + L²GIt/(π²EIz) + zj²) + zj], zj = zs −
//!   ∫v(w² + v²)dA/(2I) with v positive towards the compressed side (the C1 =
//!   C3 = 1 case of the mono-symmetric formula; uniform moment is the most
//!   severe diagram, so C1 is not taken from the moment diagram). For single
//!   angles this equals the elastic moment behind AISC 360-16 Eq. F10-4 (zj =
//!   βw/2), tested. Each sense of the moment is checked with its own Mcr.
//! * Interaction (6.3.3) by Annex B (Method 2) with the χ of the two bending
//!   axes and χLT (Table B.2 when lateral-torsional buckling applies), the
//!   Annex B forms being stated for doubly symmetric members: applied to these
//!   shapes as an approximation (as the SBE truss guide does for a double
//!   angle). Without compression: lateral-torsional buckling plus z-z bending,
//!   linearly.
//!
//! Not covered: torsion (6.2.7), class 4 under bending, single angles with a
//! single bolt at each end in the BB.1.2 mode (BB.1.2(2): use the principal
//! axes with the eccentricity in the analysis moments).

use crate::common::dispatch::Traces;
use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::common::trace::{CheckTrace, Comparison, TraceSection, TraceUnit as U};
use crate::steel::aisc360::interaction::interpolate;
use crate::steel::en1993::buckling::{
    AnnexBInput, BeamColumnInteraction, BucklingCurve, FlexuralBuckling, LateralTorsional, MomentDiagram, annex_b,
    reduction_factor,
};
use crate::steel::en1993::check::{Ec3Classes, Ec3GoverningPoint, Ec3MemberCheck, MemberDetail, SectionDetail};
use crate::steel::en1993::classify::{Ec3Classification, PartClass, PartKind, SectionClass, class_for, epsilon, outstand_limits};
use crate::steel::en1993::effective::{EffectiveProperties, PlateReduction, plate_slenderness, rho_outstand};
use crate::steel::en1993::params::{Ec3Params, LtbMethod};
use crate::steel::en1993::resistance::{SectionCheck, SectionResistance};
use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::segments_at;
use keystone_core::{FrameId, MaterialKind, Model, ResultSource, SectionShape};
use keystone_solver::{AnalysisResults, FrameResult};
use std::f64::consts::PI;

const D: U = U::Dimensionless;

// ---------------------------------------------------------------------------
// Recorder
// ---------------------------------------------------------------------------

/// Records the steps of a calculation into a trace section, or nothing.
pub(crate) struct Rec<'a> {
    s: Option<&'a mut TraceSection>,
}

fn clause(c: &str) -> String {
    if c.is_empty() || c.starts_with("EN ") || c.starts_with("NCCI") || c.starts_with("SCI") || c.starts_with("SBE") {
        c.to_string()
    } else {
        format!("EN 1993-1-1 {c}")
    }
}

impl<'a> Rec<'a> {
    fn off() -> Rec<'static> {
        Rec { s: None }
    }

    fn on(s: &'a mut TraceSection) -> Self {
        Self { s: Some(s) }
    }

    fn is_on(&self) -> bool {
        self.s.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    fn val(&mut self, c: &str, title: &str, symbol: &str, expression: &str, inputs: &[(&str, f64, U)], value: f64, unit: U) -> f64 {
        if let Some(s) = self.s.as_deref_mut() {
            if value.is_finite() && inputs.iter().all(|i| i.1.is_finite()) {
                s.value(&clause(c), title, symbol, expression, inputs, value, unit);
            } else if value.is_finite() {
                s.value(&clause(c), title, symbol, "", &[], value, unit);
            } else {
                s.note(format!("{title}: {symbol} is unbounded."));
            }
        }
        value
    }

    fn given(&mut self, c: &str, title: &str, symbol: &str, value: f64, unit: U) -> f64 {
        self.val(c, title, symbol, "", &[], value, unit)
    }

    fn note(&mut self, text: impl FnOnce() -> String) {
        if let Some(s) = self.s.as_deref_mut() {
            s.note(text());
        }
    }

    fn check(&mut self, c: &str, title: &str, symbol: &str, value: f64) {
        if let Some(s) = self.s.as_deref_mut() {
            let v = if value.is_finite() { value } else { f64::MAX };
            s.check(&clause(c), title, symbol, v, Comparison::LessOrEqual, 1.0);
        }
    }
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

fn euler(e: f64, i: f64, l: f64) -> f64 {
    if l > 0.0 { PI * PI * e * i / (l * l) } else { f64::INFINITY }
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

/// The three shapes of this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Angle,
    Tee,
    DoubleAngle,
}

impl Kind {
    pub(crate) fn of(shape: &SteelShape) -> Option<Self> {
        match shape {
            SteelShape::Angle { .. } => Some(Self::Angle),
            SteelShape::Tee { .. } => Some(Self::Tee),
            SteelShape::DoubleAngle { .. } => Some(Self::DoubleAngle),
            _ => None,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Angle => "single angle",
            Self::Tee => "tee",
            Self::DoubleAngle => "double angle",
        }
    }

    /// Flexural buckling curve, Table 6.2: L-sections b, T-sections c (any axis, any grade).
    fn curve(self) -> BucklingCurve {
        match self {
            Self::Tee => BucklingCurve::C,
            Self::Angle | Self::DoubleAngle => BucklingCurve::B,
        }
    }
}

/// Rectangle [y0, y1] × [z0, z1] (y along local 2, z along local 3).
#[derive(Debug, Clone, Copy)]
struct Plate {
    y0: f64,
    y1: f64,
    z0: f64,
    z1: f64,
}

impl Plate {
    fn area(&self) -> f64 {
        (self.y1 - self.y0) * (self.z1 - self.z0)
    }
    fn centre(&self) -> [f64; 2] {
        [(self.y0 + self.y1) / 2.0, (self.z0 + self.z1) / 2.0]
    }
}

/// An outstand part: root and tip on its midline, width c (Table 5.2) and the
/// width b̄ its effective width is taken over (EN 1993-1-5 4.4).
#[derive(Debug, Clone)]
struct Outstand {
    name: &'static str,
    root: [f64; 2],
    tip: [f64; 2],
    c: f64,
    t: f64,
    bbar: f64,
    /// Angle leg: Aeff by one ρ for the whole angle (SCI P363).
    angle_leg: bool,
}

/// Legs of one angle for Table 5.2 sheet 3.
#[derive(Debug, Clone, Copy)]
struct Sheet3 {
    h: f64,
    b: f64,
    t: f64,
}

/// Section geometry of an angle, tee or double angle.
#[derive(Debug, Clone)]
pub(crate) struct Geometry {
    kind: Kind,
    plates: Vec<Plate>,
    area: f64,
    /// Centroid (y, z) in the shape's coordinates.
    centroid: [f64; 2],
    i33: f64,
    i22: f64,
    /// ∫(y − ȳ)(z − z̄)dA (single angles; zero for the symmetric shapes).
    i23: f64,
    /// Unit vectors (local-2, local-3 components) of the design axes y (u)
    /// and z (v), and the second moments about them.
    ey: [f64; 2],
    ez: [f64; 2],
    iy: f64,
    iz: f64,
    shear_centre: [f64; 2],
    it: f64,
    outstands: Vec<Outstand>,
    sheet3: Option<Sheet3>,
    /// Root radius.
    r: f64,
    /// Plastic moduli about y and z (props; Wel for single angles).
    wpl: [f64; 2],
    /// Elastic moduli to the extreme corners about y and z.
    wel: [f64; 2],
    /// Shear areas for V2 and V3.
    av: [f64; 2],
    /// Double angles: least radius of gyration of one angle; separation.
    angle_rmin: f64,
    separation: f64,
}

fn coef(p: [f64; 2], e: [f64; 2]) -> f64 {
    p[1] * e[0] - p[0] * e[1]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// Area and centroid of the root fillet of a re-entrant corner (an r × r
/// square less a quarter disc; centroid 0.2234·r from the corner along both
/// legs, the convention of the section properties).
fn fillet(corner: [f64; 2], r: f64, dir: [f64; 2]) -> (f64, [f64; 2]) {
    let a = (1.0 - PI / 4.0) * r * r;
    let k = 0.2234 * r;
    (a, [corner[0] + dir[0] * k, corner[1] + dir[1] * k])
}

/// Principal axes of [[I22, −I23], [−I23, I33]] (components local 2, local 3):
/// (major unit vector, minor unit vector, Imajor, Iminor).
fn principal(i33: f64, i22: f64, i23: f64) -> ([f64; 2], [f64; 2], f64, f64) {
    let mean = (i22 + i33) / 2.0;
    let radius = (((i22 - i33) / 2.0).powi(2) + i23 * i23).sqrt();
    let (imax, imin) = (mean + radius, mean - radius);
    let mut w = if i23.abs() > 1e-12 * mean {
        let v = [i23, i22 - imax];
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
    (w, [-w[1], w[0]], imax, imin)
}

/// Elastic moduli and inertia about the axis e (unit vector).
fn modulus(points: &[[f64; 2]], centroid: [f64; 2], e: [f64; 2], i: f64) -> f64 {
    i / points.iter().map(|&p| coef(sub(p, centroid), e).abs()).fold(0.0, f64::max)
}

/// The root radius of a section shape (0 for shapes without one).
fn root_radius(shape: &SectionShape) -> f64 {
    match shape.design_shape().as_ref() {
        SectionShape::Angle { root_radius, .. } | SectionShape::Tee { root_radius, .. } | SectionShape::DoubleAngle { root_radius, .. } => *root_radius,
        _ => 0.0,
    }
}

impl Geometry {
    pub(crate) fn new(sec: &SteelSection, r: f64) -> Self {
        let p = &sec.props;
        let mut fillets: Vec<(f64, [f64; 2])> = Vec::new();
        let (kind, plates, shear_centre, points, outstands, sheet3, av, angle_rmin, separation) = match sec.shape {
            SteelShape::Angle { d, b, tv, th } => {
                fillets.push(fillet([th, tv], r, [1.0, 1.0]));
                let outstands = vec![
                    Outstand { name: "leg along 2", root: [th + r, tv / 2.0], tip: [d, tv / 2.0], c: d - th - r, t: tv, bbar: d, angle_leg: true },
                    Outstand { name: "leg along 3", root: [th / 2.0, tv + r], tip: [th / 2.0, b], c: b - tv - r, t: th, bbar: b, angle_leg: true },
                ];
                (
                    Kind::Angle,
                    vec![Plate { y0: 0.0, y1: d, z0: 0.0, z1: tv }, Plate { y0: 0.0, y1: th, z0: tv, z1: b }],
                    [th / 2.0, tv / 2.0],
                    vec![[0.0, 0.0], [d, 0.0], [d, tv], [0.0, b], [th, b]],
                    outstands,
                    Some(Sheet3 { h: d.max(b), b: d.min(b), t: tv.min(th) }),
                    [d * tv, b * th],
                    0.0,
                    0.0,
                )
            }
            SteelShape::Tee { d, bf, tf, tw } => {
                for s in [1.0, -1.0] {
                    fillets.push(fillet([d - tf, s * tw / 2.0], r, [-1.0, s]));
                }
                let c_f = (bf - tw) / 2.0 - r;
                let c_s = d - tf - r;
                let mut outstands = Vec::new();
                for s in [1.0, -1.0] {
                    outstands.push(Outstand {
                        name: "flange outstand",
                        root: [d - tf / 2.0, s * (tw / 2.0 + r)],
                        tip: [d - tf / 2.0, s * bf / 2.0],
                        c: c_f,
                        t: tf,
                        bbar: c_f,
                        angle_leg: false,
                    });
                }
                outstands.push(Outstand { name: "stem", root: [d - tf - r, 0.0], tip: [0.0, 0.0], c: c_s, t: tw, bbar: c_s, angle_leg: false });
                // 6.2.6(3)(c), rolled T-section, load parallel to the web.
                let av2 = p.area - bf * tf + (tw + 2.0 * r) * tf / 2.0;
                (
                    Kind::Tee,
                    vec![Plate { y0: d - tf, y1: d, z0: -bf / 2.0, z1: bf / 2.0 }, Plate { y0: 0.0, y1: d - tf, z0: -tw / 2.0, z1: tw / 2.0 }],
                    [d - tf / 2.0, 0.0],
                    vec![[d, bf / 2.0], [d, -bf / 2.0], [d - tf, bf / 2.0], [d - tf, -bf / 2.0], [0.0, tw / 2.0], [0.0, -tw / 2.0]],
                    outstands,
                    None,
                    [av2, p.area - (d - tf) * tw],
                    0.0,
                    0.0,
                )
            }
            SteelShape::DoubleAngle { d, b, tf, tw, s } => {
                let contact = s <= 0.0;
                let mut plates = Vec::new();
                let mut outstands = Vec::new();
                for sg in [1.0, -1.0] {
                    let (z_in, z_web, z_out) = (sg * s / 2.0, sg * (s / 2.0 + tw), sg * (s / 2.0 + b));
                    plates.push(Plate { y0: 0.0, y1: d, z0: z_in.min(z_web), z1: z_in.max(z_web) });
                    plates.push(Plate { y0: d - tf, y1: d, z0: z_web.min(z_out), z1: z_web.max(z_out) });
                    fillets.push(fillet([d - tf, z_web], r, [-1.0, sg]));
                    let (c_f, c_w) = (b - tw - r, d - tf - r);
                    outstands.push(Outstand {
                        name: "flange legs",
                        root: [d - tf / 2.0, sg * (s / 2.0 + tw + r)],
                        tip: [d - tf / 2.0, z_out],
                        c: c_f,
                        t: tf,
                        bbar: if contact { c_f } else { b },
                        angle_leg: !contact,
                    });
                    outstands.push(Outstand {
                        name: "web legs",
                        root: [d - tf - r, sg * (s / 2.0 + tw / 2.0)],
                        tip: [0.0, sg * (s / 2.0 + tw / 2.0)],
                        c: c_w,
                        t: tw,
                        bbar: if contact { c_w } else { d },
                        angle_leg: !contact,
                    });
                }
                let mut points = Vec::new();
                for sg in [1.0, -1.0] {
                    points.extend([[d, sg * (s / 2.0 + b)], [d - tf, sg * (s / 2.0 + b)], [0.0, sg * s / 2.0], [0.0, sg * (s / 2.0 + tw)], [d, sg * s / 2.0]]);
                }
                // Least radius of gyration of one angle (the minor principal axis).
                let one = SectionShape::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, root_radius: r };
                let op = one.properties();
                let i23_one = {
                    let pl = [Plate { y0: 0.0, y1: d, z0: 0.0, z1: tw }, Plate { y0: d - tf, y1: d, z0: tw, z1: b }];
                    let (fa, fc) = fillet([d - tf, tw], r, [-1.0, 1.0]);
                    let a: f64 = pl.iter().map(Plate::area).sum::<f64>() + fa;
                    let c = [
                        (pl.iter().map(|q| q.area() * q.centre()[0]).sum::<f64>() + fa * fc[0]) / a,
                        (pl.iter().map(|q| q.area() * q.centre()[1]).sum::<f64>() + fa * fc[1]) / a,
                    ];
                    pl.iter().map(|q| q.area() * (q.centre()[0] - c[0]) * (q.centre()[1] - c[1])).sum::<f64>()
                        + fa * (fc[0] - c[0]) * (fc[1] - c[1])
                };
                let (_, _, _, imin) = principal(op.i33, op.i22, i23_one);
                (
                    Kind::DoubleAngle,
                    plates,
                    [d - tf / 2.0, 0.0],
                    points,
                    outstands,
                    (!contact).then_some(Sheet3 { h: d.max(b), b: d.min(b), t: tf.min(tw) }),
                    [2.0 * d * tw, 2.0 * b * tf],
                    (imin / op.area).sqrt(),
                    s,
                )
            }
            _ => unreachable!("angle, tee or double angle"),
        };
        // Centroid from the plates and fillets.
        let a_parts: f64 = plates.iter().map(Plate::area).sum::<f64>() + fillets.iter().map(|f| f.0).sum::<f64>();
        let mut centroid = [0.0; 2];
        for k in 0..2 {
            centroid[k] = (plates.iter().map(|q| q.area() * q.centre()[k]).sum::<f64>() + fillets.iter().map(|f| f.0 * f.1[k]).sum::<f64>()) / a_parts;
        }
        let i23 = if kind == Kind::Angle {
            plates.iter().map(|q| q.area() * (q.centre()[0] - centroid[0]) * (q.centre()[1] - centroid[1])).sum::<f64>()
                + fillets.iter().map(|f| f.0 * (f.1[0] - centroid[0]) * (f.1[1] - centroid[1])).sum::<f64>()
        } else {
            0.0
        };
        let (ey, ez, iy, iz) = if kind == Kind::Angle {
            principal(p.i33, p.i22, i23)
        } else {
            ([0.0, 1.0], [1.0, 0.0], p.i33, p.i22)
        };
        let wel = [modulus(&points, centroid, ey, iy), modulus(&points, centroid, ez, iz)];
        let wpl = if kind == Kind::Angle { wel } else { [p.z33, p.z22] };
        Self {
            kind,
            plates,
            area: p.area,
            centroid,
            i33: p.i33,
            i22: p.i22,
            i23,
            ey,
            ez,
            iy,
            iz,
            shear_centre,
            it: p.torsion,
            outstands,
            sheet3,
            r,
            wpl,
            wel,
            av,
            angle_rmin,
            separation,
        }
    }

    /// Moments about the design axes y (u) and z (v) of the local moments.
    fn design_moments(&self, m2: f64, m3: f64) -> (f64, f64) {
        (m2 * self.ey[0] + m3 * self.ey[1], m2 * self.ez[0] + m3 * self.ez[1])
    }

    /// Compression-positive elastic stress at the absolute point `p` for NEd
    /// (compression positive) and the design moments.
    fn sigma_c(&self, p: [f64; 2], n_c: f64, my: f64, mz: f64, area: f64) -> f64 {
        let q = sub(p, self.centroid);
        n_c / area - my * coef(q, self.ey) / self.iy - mz * coef(q, self.ez) / self.iz
    }

    /// Shear-centre offset from the centroid along y (u) and z (v), and i0².
    fn shear_centre_offsets(&self) -> (f64, f64, f64) {
        let q = sub(self.shear_centre, self.centroid);
        let (a0, b0) = (dot(q, self.ey), dot(q, self.ez));
        (a0, b0, a0 * a0 + b0 * b0 + (self.iy + self.iz) / self.area)
    }

    /// Wagner coefficient zj of bending about y (u) for the moment sense
    /// `positive`: zs − ∫v(w² + v²)dA/(2Iy), v positive towards the compressed
    /// side, integrated exactly over the plates (2 × 2 Gauss points; fillets
    /// left out).
    fn zj(&self, positive: bool) -> f64 {
        let n = [-self.ey[1], self.ey[0]];
        let s = if positive { 1.0 } else { -1.0 };
        // σ = M·(p·n)/I (tension positive): compressed where M·(p·n) < 0.
        let c = [-s * n[0], -s * n[1]];
        let g = 1.0 / 3f64.sqrt();
        let mut integral = 0.0;
        for q in &self.plates {
            let w = q.area() / 4.0;
            for gy in [-g, g] {
                for gz in [-g, g] {
                    let p = [q.centre()[0] + gy * (q.y1 - q.y0) / 2.0, q.centre()[1] + gz * (q.z1 - q.z0) / 2.0];
                    let rel = sub(p, self.centroid);
                    let (v, u) = (dot(rel, c), dot(rel, self.ey));
                    integral += w * v * (u * u + v * v);
                }
            }
        }
        let vs = dot(sub(self.shear_centre, self.centroid), c);
        vs - integral / (2.0 * self.iy)
    }
}

// ---------------------------------------------------------------------------
// Classification (5.5, Table 5.2)
// ---------------------------------------------------------------------------

const SHEET3_H: &str = "angle h/t (Table 5.2 sheet 3)";
const SHEET3_BH: &str = "angle (b + h)/2t (Table 5.2 sheet 3)";

/// Classification for NEd (compression positive) and the design moments My
/// (u) and Mz (v) with their signs.
fn classify_open(g: &Geometry, eps: f64, n_c: f64, my: f64, mz: f64, rec: &mut Rec) -> Ec3Classification {
    let mut out: Vec<PartClass> = Vec::new();
    for o in &g.outstands {
        let (s_root, s_tip) = (g.sigma_c(o.root, n_c, my, mz, g.area), g.sigma_c(o.tip, n_c, my, mz, g.area));
        let Some((limits, psi)) = outstand_limits(eps, s_root, s_tip) else { continue };
        let c_t = o.c / o.t;
        let class = class_for(c_t, limits);
        let cand = PartClass { element: o.name, kind: PartKind::Outstand, c_t, alpha: 1.0, psi, limits, class };
        match out.iter_mut().find(|q| q.element == o.name) {
            Some(q) if class > q.class || (class == q.class && limits[2] < q.limits[2]) => *q = cand,
            Some(_) => {}
            None => out.push(cand),
        }
    }
    if n_c > 0.0 {
        if let Some(s3) = g.sheet3 {
            let h_t = s3.h / s3.t;
            let bh = (s3.b + s3.h) / (2.0 * s3.t);
            for (name, v, l) in [(SHEET3_H, h_t, 15.0 * eps), (SHEET3_BH, bh, 11.5 * eps)] {
                let limits = [0.0, 0.0, l];
                out.push(PartClass { element: name, kind: PartKind::Outstand, c_t: v, alpha: 1.0, psi: 1.0, limits, class: class_for(v, limits) });
            }
        }
    }
    let class = out.iter().map(|p| p.class).max().unwrap_or(SectionClass::Class1);
    if rec.is_on() {
        record_classification(g, eps, &out, rec);
        rec.note(|| format!("Section class at this point: {} (the least favourable part, 5.5.2(6)).", class.number()));
    }
    Ec3Classification { epsilon: eps, parts: out, class }
}

fn record_classification(g: &Geometry, eps: f64, parts: &[PartClass], rec: &mut Rec) {
    rec.given("Table 5.2", "ε = √(235 MPa/fy)", "ε", eps, D);
    rec.note(|| {
        "Legs, tee flanges and tee stems are outstands (Table 5.2 sheet 2) with c measured from the root \
         radius; the stress distribution of each part is that of the actions at the point."
            .into()
    });
    for part in parts {
        let el = part.element;
        if el == SHEET3_H || el == SHEET3_BH {
            let s3 = g.sheet3.expect("sheet 3 entry of an angle");
            if el == SHEET3_H {
                rec.note(|| "Angles in compression: Table 5.2 sheet 3 (class 3 when h/t ≤ 15ε and (b + h)/2t ≤ 11.5ε).".into());
                rec.val("Table 5.2", "Larger leg over thickness", "h/t", "{h}/{t}", &[("h", s3.h, U::Length), ("t", s3.t, U::Length)], part.c_t, D);
                rec.val("Table 5.2", "Class 3 limit", "15ε", "15·{ε}", &[("ε", eps, D)], part.limits[2], D);
            } else {
                rec.val(
                    "Table 5.2",
                    "Mean leg over twice the thickness",
                    "(b + h)/2t",
                    "({b} + {h})/(2·{t})",
                    &[("b", s3.b, U::Length), ("h", s3.h, U::Length), ("t", s3.t, U::Length)],
                    part.c_t,
                    D,
                );
                rec.val("Table 5.2", "Class 3 limit", "11.5ε", "11.5·{ε}", &[("ε", eps, D)], part.limits[2], D);
            }
            rec.note(|| format!("{el}: class {}.", part.class.number()));
            continue;
        }
        let o = g.outstands.iter().find(|o| o.name == el).expect("outstand");
        rec.val(
            "Table 5.2",
            &format!("Width of the {el} (from the root radius)"),
            "c",
            "",
            &[],
            o.c,
            U::Length,
        );
        rec.val("Table 5.2", &format!("Slenderness of the {el}"), "c/t", "{c}/{t}", &[("c", o.c, U::Length), ("t", o.t, U::Length)], part.c_t, D);
        rec.note(|| {
            if part.psi >= 1.0 - 1e-12 {
                format!("The {el} is in uniform compression.")
            } else {
                format!("The {el} has a stress gradient, ψ = {:.3} (kσ from EN 1993-1-5 Table 4.2).", part.psi)
            }
        });
        rec.given("Table 5.2", &format!("Class 1 limit of the {el}"), "c/t,1", part.limits[0], D);
        rec.given("Table 5.2", &format!("Class 2 limit of the {el}"), "c/t,2", part.limits[1], D);
        rec.given("Table 5.2", &format!("Class 3 limit of the {el}"), "c/t,3", part.limits[2], D);
        rec.note(|| format!("{el}: class {}.", part.class.number()));
    }
    if parts.is_empty() {
        rec.note(|| "No part is in compression at this point: class 1.".into());
    }
}

// ---------------------------------------------------------------------------
// Effective area in compression (6.2.2.5, EN 1993-1-5 4.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Effective {
    aeff: f64,
    /// Shift of the centroid of Aeff along the normals of the y and z axes
    /// (the lever arms of ΔMy and ΔMz).
    e_ny: f64,
    e_nz: f64,
    reductions: Vec<PlateReduction>,
}

/// Aeff of the class 4 section in uniform compression and the centroid shift.
fn effective_area(g: &Geometry, eps: f64, rec: &mut Rec) -> Effective {
    let ks = 0.43;
    let mut removed: Vec<(f64, [f64; 2])> = Vec::new();
    let mut reductions = Vec::new();
    let angle = g.outstands.iter().any(|o| o.angle_leg);
    let rho_angle = if angle {
        // One ρ per angle from the larger b̄/t (SCI P363 Blue Book note 4.2).
        let (bbar, t) = g
            .outstands
            .iter()
            .filter(|o| o.angle_leg)
            .map(|o| (o.bbar, o.t))
            .max_by(|a, b| (a.0 / a.1).total_cmp(&(b.0 / b.1)))
            .expect("angle legs");
        rec.note(|| {
            "Angles: ρ of EN 1993-1-5 4.4 for an outstand in uniform compression (kσ = 0.43) with b̄ the \
             full leg of the larger b̄/t, applied to every leg tip: Aeff = A − Σ(1 − ρ)·b·t (SCI P363 \
             Blue Book, effective section properties)."
                .into()
        });
        let lp = rec.val(
            "EN 1993-1-5 4.4(2)",
            "Plate slenderness of the leg",
            "λ̄p",
            "({b̄}/{t})/(28.4·{ε}·√{kσ})",
            &[("b̄", bbar, U::Length), ("t", t, U::Length), ("ε", eps, D), ("kσ", ks, D)],
            plate_slenderness(bbar / t, eps, ks),
            D,
        );
        let rho = rho_outstand(lp);
        if lp <= 0.748 {
            rec.val("EN 1993-1-5 4.4(2)", "Reduction factor (λ̄p ≤ 0.748)", "ρ", "1", &[], 1.0, D);
        } else {
            rec.val("EN 1993-1-5 (4.3)", "Reduction factor of an outstand", "ρ", "({λ̄p} − 0.188)/{λ̄p}²", &[("λ̄p", lp, D)], rho, D);
        }
        Some(rho)
    } else {
        None
    };
    for o in &g.outstands {
        let (rho, lp) = match rho_angle {
            Some(r) if o.angle_leg => (r, plate_slenderness(o.bbar / o.t, eps, ks)),
            _ => {
                let lp = plate_slenderness(o.bbar / o.t, eps, ks);
                (rho_outstand(lp), lp)
            }
        };
        reductions.push(PlateReduction { element: format!("{} (compression)", o.name), width: o.bbar, thickness: o.t, psi: 1.0, k_sigma: ks, lambda_p: lp, rho });
        if rho < 1.0 {
            let len = (1.0 - rho) * o.bbar;
            let dir = sub(o.tip, o.root);
            let n = dir[0].hypot(dir[1]);
            let centre = [o.tip[0] - dir[0] / n * len / 2.0, o.tip[1] - dir[1] / n * len / 2.0];
            removed.push((len * o.t, centre));
        }
    }
    let a = g.area;
    let da: f64 = removed.iter().map(|r| r.0).sum();
    let aeff = a - da;
    let shift = if removed.is_empty() {
        [0.0, 0.0]
    } else {
        let mut s = [0.0; 2];
        for k in 0..2 {
            // Centroid of Aeff relative to the gross centroid.
            s[k] = -removed.iter().map(|r| r.0 * (r.1[k] - g.centroid[k])).sum::<f64>() / aeff;
        }
        s
    };
    let (ny, nz) = ([-g.ey[1], g.ey[0]], [-g.ez[1], g.ez[0]]);
    let (e_ny, e_nz) = (dot(shift, ny), dot(shift, nz));
    if rec.is_on() {
        rec.val("6.2.2.5", "Area removed at the outstand tips", "ΔA", "", &[], da, U::Area);
        rec.val("6.2.2.5", "Effective area in uniform compression", "Aeff", "{A} − {ΔA}", &[("A", a, U::Area), ("ΔA", da, U::Area)], aeff, U::Area);
        rec.val("6.2.2.5(4)", "Shift of the effective centroid, normal to the y axis", "eN,y", "", &[], e_ny, U::Length);
        rec.val("6.2.2.5(4)", "Shift of the effective centroid, normal to the z axis", "eN,z", "", &[], e_nz, U::Length);
        if da == 0.0 {
            rec.note(|| "ρ = 1 for every part: the section is fully effective although class 4 (Aeff = A).".into());
        }
    }
    Effective { aeff, e_ny, e_nz, reductions }
}

// ---------------------------------------------------------------------------
// Member data
// ---------------------------------------------------------------------------

/// Buckling of the member in compression (6.3.1).
#[derive(Debug, Clone)]
struct Buckling {
    fb: FlexuralBuckling,
    /// χ and λ̄ for the y (u) and z (v) terms of the interaction.
    chi_y: f64,
    chi_z: f64,
    lambda_y: f64,
    lambda_z: f64,
}

/// Prepared data of one member.
pub(crate) struct Member<'a> {
    sec: SteelSection,
    g: Geometry,
    params: &'a Ec3Params,
    eps: f64,
    /// Class in uniform compression and Aeff when it is 4.
    comp_class: SectionClass,
    eff: Option<Effective>,
    /// Classes under bending alone, by axis and sense: [y+, y−, z+, z−].
    bending_classes: [SectionClass; 4],
    length: f64,
    lb: f64,
    buckling: Buckling,
    frame_name: String,
    section_name: String,
    notes: Vec<String>,
}

/// True when `model`'s frame has a single angle, tee or double angle section.
pub(crate) fn is_open_shape(model: &Model, frame: FrameId) -> bool {
    model
        .frames
        .get(frame)
        .and_then(|f| model.sections.get(f.section))
        .and_then(|s| SteelShape::from_shape(&s.shape).ok())
        .is_some_and(|s| Kind::of(&s).is_some())
}

/// Area used in compression: Aeff for a class 4 section.
fn area_c(m: &Member) -> f64 {
    m.eff.as_ref().map_or(m.g.area, |e| e.aeff)
}

fn prepare<'a>(model: &Model, frame_id: FrameId, params: &'a Ec3Params, out: &mut Ec3MemberCheck) -> Result<Member<'a>, String> {
    let frame = model.frames.get(frame_id).ok_or("frame does not exist")?;
    params.validate().map_err(|e| format!("invalid design parameters: {e}"))?;
    let section = model.sections.get(frame.section).ok_or("frame section is missing")?;
    let material = model.materials.get(section.material).ok_or("section material is missing")?;
    if material.kind != MaterialKind::Steel {
        return Err(format!("material '{}' is not steel", material.name));
    }
    if section.is_tapered() {
        return Err(crate::common::tapered_refusal(section, "EN 1993-1-1 check"));
    }
    let mut sec = SteelSection::new(&section.shape, material)?;
    crate::steel::en1993::check::thickness_strengths(&mut sec, material, out);
    let g = Geometry::new(&sec, root_radius(&section.shape));
    let eps = epsilon(sec.fy);
    let mut off = Rec::off();
    let classes = Ec3Classes {
        compression: classify_open(&g, eps, 1.0, 0.0, 0.0, &mut off),
        bending_y: worse(classify_open(&g, eps, 0.0, 1.0, 0.0, &mut off), classify_open(&g, eps, 0.0, -1.0, 0.0, &mut off)),
        bending_z: worse(classify_open(&g, eps, 0.0, 0.0, 1.0, &mut off), classify_open(&g, eps, 0.0, 0.0, -1.0, &mut off)),
    };
    out.classes = Some(classes.clone());
    let bending_classes = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].map(|(my, mz)| classify_open(&g, eps, 0.0, my, mz, &mut off).class);
    let comp_class = classes.compression.class;

    let eff = (comp_class == SectionClass::Class4).then(|| effective_area(&g, eps, &mut off));
    if let Some(e) = &eff {
        out.effective = Some(EffectiveProperties { aeff: e.aeff, weff_y: g.wel[0], weff_z: g.wel[1], reductions: e.reductions.clone() });
    }
    let length = out.length;
    let lb = params.unbraced_length_ratio_ltb * length;
    let mut notes = Vec::new();
    let m0 = Member {
        sec,
        g,
        params,
        eps,
        comp_class,
        eff,
        bending_classes,
        length,
        lb,
        buckling: Buckling { fb: placeholder_buckling(), chi_y: 1.0, chi_z: 1.0, lambda_y: 0.0, lambda_z: 0.0 },
        frame_name: out.frame_name.clone(),
        section_name: out.section_name.clone(),
        notes: Vec::new(),
    };
    let buckling = member_buckling(&m0, &mut off);
    if params.angle_web_member && m0.g.kind != Kind::Angle {
        notes.push("the Annex BB.1.2 angle web-member option applies to single angles only; it is ignored".into());
    }
    if params.ltb_method == LtbMethod::RolledSections {
        notes.push("6.3.2.3 covers rolled I/H sections only; the general case 6.3.2.2 is used".into());
    }
    if m0.g.kind == Kind::DoubleAngle && !(params.connector_spacing > 0.0) {
        notes.push(
            "double angle designed as one integral member: interconnections at no more than 15·imin are assumed \
             (6.4.4, Table 6.9); give the connector spacing to have it checked"
                .into(),
        );
    }
    Ok(Member { buckling, notes, ..m0 })
}

fn worse(a: Ec3Classification, b: Ec3Classification) -> Ec3Classification {
    if b.class > a.class { b } else { a }
}

fn placeholder_buckling() -> FlexuralBuckling {
    FlexuralBuckling {
        lcr_y: 0.0,
        lcr_z: 0.0,
        lcr_t: 0.0,
        ncr_y: f64::INFINITY,
        ncr_z: f64::INFINITY,
        ncr_t: None,
        curve_y: BucklingCurve::B,
        curve_z: BucklingCurve::B,
        lambda_y: 0.0,
        lambda_z: 0.0,
        lambda_t: None,
        chi_y: 1.0,
        chi_z: 1.0,
        chi_t: None,
        chi: 1.0,
        area: 0.0,
        nb_rd: 0.0,
        mode: "",
    }
}

/// Lowest root of (N − Ny)(N − Nz)(N − NT) − N²(N − Nz)(a0/i0)² − N²(N − Ny)(b0/i0)² = 0,
/// a0 and b0 the shear-centre offsets along the y and z axes (6.3.1.4: Ncr,TF).
///
/// With the shear centre on one principal axis the cubic splits into the
/// uncoupled flexural mode about the other axis and the quadratic of the
/// coupled mode; the coupled root is returned then.
fn ncr_tf(ny: f64, nz: f64, nt: f64, a2: f64, b2: f64) -> f64 {
    let fin = |v: f64| if v.is_finite() { v } else { 1e300 };
    let (ny, nz, nt) = (fin(ny), fin(nz), fin(nt));
    let tiny = 1e-12;
    if a2 <= tiny || b2 <= tiny {
        // Coupled pair: buckling about the axis carrying the shear centre and torsion.
        let (nf, k2) = if a2 <= tiny { (nz, b2) } else { (ny, a2) };
        if k2 <= tiny {
            return nf.min(nt);
        }
        let beta = 1.0 - k2;
        let s = nf + nt;
        let r = s / (2.0 * beta) * (1.0 - (1.0 - 4.0 * beta * nf * nt / (s * s)).max(0.0).sqrt());
        return if r >= 1e299 { f64::INFINITY } else { r };
    }
    let f = |n: f64| (n - ny) * (n - nz) * (n - nt) - n * n * (n - nz) * a2 - n * n * (n - ny) * b2;
    let (mut lo, mut hi) = (0.0, ny.min(nz).min(nt));
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if f(mid) < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let r = 0.5 * (lo + hi);
    if r >= 1e299 { f64::INFINITY } else { r }
}

/// χ of curve `c` at λ̄, recorded.
fn chi_rec(rec: &mut Rec, what: &str, sym: &str, lambda: f64, c: BucklingCurve) -> f64 {
    let alpha = c.alpha();
    let chi = reduction_factor(lambda, alpha);
    if rec.is_on() && lambda.is_finite() && lambda > 0.0 {
        let phi = 0.5 * (1.0 + alpha * (lambda - 0.2) + lambda * lambda);
        rec.val("6.3.1.2", &format!("Φ for {what}"), &format!("Φ{sym}"), "0.5·(1 + {α}·({λ̄} − 0.2) + {λ̄}²)", &[("α", alpha, D), ("λ̄", lambda, D)], phi, D);
        rec.val(
            "6.3.1.2 (6.49)",
            &format!("Reduction factor for {what} (curve {})", c.label()),
            &format!("χ{sym}"),
            "min(1/({Φ} + √({Φ}² − {λ̄}²)), 1)",
            &[("Φ", phi, D), ("λ̄", lambda, D)],
            chi,
            D,
        );
    } else {
        rec.val("6.3.1.2", &format!("Reduction factor for {what}"), &format!("χ{sym}"), "", &[], chi, D);
    }
    chi
}

/// 6.3.1: flexural, torsional-flexural (or BB.1.2) buckling of the member.
fn member_buckling(m: &Member, rec: &mut Rec) -> Buckling {
    let (sec, g, p) = (&m.sec, &m.g, m.params);
    let (e, gm, fy) = (sec.e, sec.g, sec.fy);
    let l = m.length;
    let lcr33 = p.k33 * p.unbraced_length_ratio_major * l;
    let lcr22 = p.k22 * p.unbraced_length_ratio_minor * l;
    let lcr_t = p.kz * m.lb;
    let a_c = area_c(m);
    let curve = g.kind.curve();
    let bb12 = g.kind == Kind::Angle && p.angle_web_member;
    rec.note(|| {
        format!(
            "Buckling curve {} (Table 6.2: {}), also for torsional-flexural buckling (6.3.1.4(3)).",
            curve.label(),
            if g.kind == Kind::Tee { "T-sections" } else { "L-sections" }
        )
    });
    if m.eff.is_some() {
        rec.note(|| "Class 4 in compression: λ̄ = √(Aeff·fy/Ncr) (6.51, 6.53).".into());
    }
    let area_in = ("A", a_c, U::Area);
    let slender = |ncr: f64| (a_c * fy / ncr).sqrt();
    let lam_rec = |rec: &mut Rec, what: &str, sym: &str, ncr: f64| {
        rec.val("6.3.1.2 (6.50)", &format!("Non-dimensional slenderness, {what}"), sym, "√({A}·{fy}/{Ncr})", &[area_in, ("fy", fy, U::Stress), ("Ncr", ncr, U::Force)], slender(ncr), D)
    };
    // Shear-centre offsets and the torsional buckling force (warping neglected).
    let (a0, b0, i02) = g.shear_centre_offsets();
    rec.val("6.3.1.4", "Shear-centre offset along the y (u) axis", "y0", "", &[], a0, U::Length);
    rec.val("6.3.1.4", "Shear-centre offset along the z (v) axis", "z0", "", &[], b0, U::Length);
    rec.val(
        "6.3.1.4",
        "Polar radius of gyration about the shear centre, squared",
        "i0²",
        "{y0}² + {z0}² + ({Iy} + {Iz})/{A}",
        &[("y0", a0, U::Length), ("z0", b0, U::Length), ("Iy", g.iy, U::Inertia), ("Iz", g.iz, U::Inertia), ("A", g.area, U::Area)],
        i02,
        U::Area,
    );
    rec.note(|| "The warping constant of these shapes is small and is left out of Ncr,T (conservative).".into());
    let nt = rec.val("6.3.1.4", "Elastic torsional buckling force", "Ncr,T", "{G}·{It}/{i0²}", &[("G", gm, U::Stress), ("It", g.it, U::Inertia), ("i0²", i02, U::Area)], gm * g.it / i02, U::Force);

    let (fb, chi_y, chi_z, lambda_y, lambda_z);
    if bb12 {
        rec.note(|| {
            "Annex BB.1.2: angle web member of a truss, connected by two or more bolts or welded, with end \
             restraint from the chords: eccentricities neglected, end fixity allowed for by the effective \
             slenderness (SCI P363 applies it with the system length about y-y, z-z and v-v)."
                .into()
        });
        let lv = lcr33.max(lcr22);
        let ncr33 = rec.val("6.3.1.3", "Elastic critical force about the geometric axis 3", "Ncr,y", "π²·{E}·{I33}/{Ly}²", &[("E", e, U::Stress), ("I33", g.i33, U::Inertia), ("Ly", lcr33, U::Length)], euler(e, g.i33, lcr33), U::Force);
        let ncr22 = rec.val("6.3.1.3", "Elastic critical force about the geometric axis 2", "Ncr,z", "π²·{E}·{I22}/{Lz}²", &[("E", e, U::Stress), ("I22", g.i22, U::Inertia), ("Lz", lcr22, U::Length)], euler(e, g.i22, lcr22), U::Force);
        rec.val("BB.1.2", "Length for v-v buckling (the larger)", "Lv", "max({Ly}, {Lz})", &[("Ly", lcr33, U::Length), ("Lz", lcr22, U::Length)], lv, U::Length);
        let ncrv = rec.val("6.3.1.3", "Elastic critical force about the minor principal axis v-v", "Ncr,v", "π²·{E}·{Iv}/{Lv}²", &[("E", e, U::Stress), ("Iv", g.iz, U::Inertia), ("Lv", lv, U::Length)], euler(e, g.iz, lv), U::Force);
        let ly = lam_rec(rec, "geometric axis 3", "λ̄y", ncr33);
        let lz = lam_rec(rec, "geometric axis 2", "λ̄z", ncr22);
        let lvv = lam_rec(rec, "v-v", "λ̄v", ncrv);
        let ey = rec.val("BB.1.2 (BB.1)", "Effective slenderness, axis 3", "λ̄eff,y", "0.50 + 0.7·{λ̄y}", &[("λ̄y", ly, D)], 0.5 + 0.7 * ly, D);
        let ez = rec.val("BB.1.2 (BB.1)", "Effective slenderness, axis 2", "λ̄eff,z", "0.50 + 0.7·{λ̄z}", &[("λ̄z", lz, D)], 0.5 + 0.7 * lz, D);
        let ev = rec.val("BB.1.2 (BB.1)", "Effective slenderness, v-v", "λ̄eff,v", "0.35 + 0.7·{λ̄v}", &[("λ̄v", lvv, D)], 0.35 + 0.7 * lvv, D);
        let lt = lam_rec(rec, "torsional buckling", "λ̄T", nt);
        let cy = chi_rec(rec, "axis 3 (BB.1.2)", "y", ey, curve);
        let cz = chi_rec(rec, "axis 2 (BB.1.2)", "z", ez, curve);
        let cv = chi_rec(rec, "v-v (BB.1.2)", "v", ev, curve);
        let ct = chi_rec(rec, "torsional buckling", "T", lt, curve);
        let (geo_chi, geo_l) = if cy <= cz { (cy, ey) } else { (cz, ez) };
        let (mut chi, mut mode) = (geo_chi, "BB.1.2 flexural buckling, geometric axis");
        if cv < chi {
            chi = cv;
            mode = "BB.1.2 flexural buckling v-v";
        }
        if ct < chi {
            chi = ct;
            mode = "6.3.1.4 torsional buckling";
        }
        rec.val("6.3.1.1", "Governing reduction factor", "χ", "min({χy}, {χz}, {χv}, {χT})", &[("χy", cy, D), ("χz", cz, D), ("χv", cv, D), ("χT", ct, D)], chi, D);
        rec.note(|| format!("Governing mode: {mode}."));
        let nb = rec.val("6.3.1.1 (6.47)", "Design buckling resistance", "Nb,Rd", "{χ}·{A}·{fy}/{γM1}", &[("χ", chi, D), area_in, ("fy", fy, U::Stress), ("γM1", p.gamma_m1, D)], chi * a_c * fy / p.gamma_m1, U::Force);
        fb = FlexuralBuckling {
            lcr_y: lcr33,
            lcr_z: lv,
            lcr_t,
            ncr_y: ncr33.min(ncr22),
            ncr_z: ncrv,
            ncr_t: Some(nt),
            curve_y: curve,
            curve_z: curve,
            lambda_y: geo_l,
            lambda_z: ev,
            lambda_t: Some(lt),
            chi_y: geo_chi,
            chi_z: cv,
            chi_t: Some(ct),
            chi,
            area: a_c,
            nb_rd: nb,
            mode,
        };
        chi_y = geo_chi;
        chi_z = cv.min(ct);
        lambda_y = geo_l;
        lambda_z = if cv <= ct { ev } else { lt };
    } else {
        let (ly_len, lz_len) = if g.kind == Kind::Angle {
            let lc = lcr33.max(lcr22);
            rec.note(|| "Single angle on its principal axes: the larger of the buckling lengths about axes 3 and 2 is used for both (conservative when they differ).".into());
            (lc, lc)
        } else {
            (lcr33, lcr22)
        };
        let (ny_name, nz_name) = if g.kind == Kind::Angle { ("u-u", "v-v") } else { ("y-y", "z-z") };
        let ncr_y = rec.val("6.3.1.3", &format!("Elastic critical force about {ny_name}"), "Ncr,y", "π²·{E}·{Iy}/{Lcr,y}²", &[("E", e, U::Stress), ("Iy", g.iy, U::Inertia), ("Lcr,y", ly_len, U::Length)], euler(e, g.iy, ly_len), U::Force);
        let ncr_z = rec.val("6.3.1.3", &format!("Elastic critical force about {nz_name}"), "Ncr,z", "π²·{E}·{Iz}/{Lcr,z}²", &[("E", e, U::Stress), ("Iz", g.iz, U::Inertia), ("Lcr,z", lz_len, U::Length)], euler(e, g.iz, lz_len), U::Force);
        let ntf = ncr_tf(ncr_y, ncr_z, nt, a0 * a0 / i02, b0 * b0 / i02);
        rec.val(
            "6.3.1.4",
            "Torsional-flexural buckling force, lowest root of the cubic",
            "Ncr,TF",
            "",
            &[],
            ntf,
            U::Force,
        );
        rec.note(|| "Ncr,TF is the lowest root of (N − Ncr,y)(N − Ncr,z)(N − Ncr,T) − N²(N − Ncr,z)(y0/i0)² − N²(N − Ncr,y)(z0/i0)² = 0 (open section, shear centre at (y0, z0)).".into());
        let lyy = lam_rec(rec, ny_name, "λ̄y", ncr_y);
        let lzz = lam_rec(rec, nz_name, "λ̄z", ncr_z);
        let lt = lam_rec(rec, "torsional-flexural buckling", "λ̄T", ntf);
        let cy = chi_rec(rec, ny_name, "y", lyy, curve);
        let cz = chi_rec(rec, nz_name, "z", lzz, curve);
        let ct = chi_rec(rec, "torsional-flexural buckling", "T", lt, curve);
        let mut chi = cy;
        let mut mode = if g.kind == Kind::Angle { "6.3.1 flexural buckling u-u" } else { "6.3.1 flexural buckling y-y" };
        if cz < chi {
            chi = cz;
            mode = if g.kind == Kind::Angle { "6.3.1 flexural buckling v-v" } else { "6.3.1 flexural buckling z-z" };
        }
        if ct < chi {
            chi = ct;
            mode = "6.3.1.4 torsional-flexural buckling";
        }
        rec.val("6.3.1.1", "Governing reduction factor", "χ", "min({χy}, {χz}, {χT})", &[("χy", cy, D), ("χz", cz, D), ("χT", ct, D)], chi, D);
        // Double angles: 6.4.4 interconnection spacing.
        if g.kind == Kind::DoubleAngle && p.connector_spacing > 0.0 {
            let a = p.connector_spacing;
            let limit = rec.val("6.4.4 Table 6.9", "Largest spacing for one integral member", "15·imin", "15·{imin}", &[("imin", g.angle_rmin, U::Length)], 15.0 * g.angle_rmin, U::Length);
            rec.given("6.4.4", "Spacing of the interconnections (centre to centre)", "a", a, U::Length);
            if a <= limit * (1.0 + 1e-12) {
                rec.note(|| "a ≤ 15·imin: the double angle buckles as one integral member (6.4.4(1)).".into());
            } else {
                rec.note(|| {
                    "a > 15·imin: 6.4.4 does not allow the integral-member check. The individual angle between \
                     interconnections is checked about its minor axis with Lcr = a and its χ multiplies the \
                     member χ (the conservative method of the SBE truss guide, Steel Buildings in Europe, \
                     Single-storey buildings Part 5, 4.1)."
                        .into()
                });
                let a1 = g.area / 2.0;
                let ncr_v = rec.val("6.3.1.3", "Elastic critical force of one angle about its minor axis", "Ncr,v1", "π²·{E}·{A1}·{imin}²/{a}²", &[("E", e, U::Stress), ("A1", a1, U::Area), ("imin", g.angle_rmin, U::Length), ("a", a, U::Length)], euler(e, a1 * g.angle_rmin * g.angle_rmin, a), U::Force);
                let lv = rec.val("6.3.1.2", "Slenderness of one angle between interconnections", "λ̄v1", "√({A1}·{fy}/{Ncr,v1})", &[("A1", a1, U::Area), ("fy", fy, U::Stress), ("Ncr,v1", ncr_v, U::Force)], (a1 * fy / ncr_v).sqrt(), D);
                let cv = chi_rec(rec, "one angle between interconnections", "v1", lv, curve);
                chi = rec.val("SBE Part 5 4.1", "Reduction factor of the built-up member", "χ'", "{χ}·{χv1}", &[("χ", chi, D), ("χv1", cv, D)], chi * cv, D);
                mode = "6.4.4 member with the angle between interconnections";
            }
        }
        rec.note(|| format!("Governing mode: {mode}."));
        let nb = rec.val("6.3.1.1 (6.47)", "Design buckling resistance", "Nb,Rd", "{χ}·{A}·{fy}/{γM1}", &[("χ", chi, D), area_in, ("fy", fy, U::Stress), ("γM1", p.gamma_m1, D)], chi * a_c * fy / p.gamma_m1, U::Force);
        fb = FlexuralBuckling {
            lcr_y: ly_len,
            lcr_z: lz_len,
            lcr_t,
            ncr_y,
            ncr_z,
            ncr_t: Some(ntf),
            curve_y: curve,
            curve_z: curve,
            lambda_y: lyy,
            lambda_z: lzz,
            lambda_t: Some(lt),
            chi_y: cy,
            chi_z: cz,
            chi_t: Some(ct),
            chi,
            area: a_c,
            nb_rd: nb,
            mode,
        };
        chi_y = cy;
        chi_z = cz.min(ct);
        lambda_y = lyy;
        lambda_z = if cz <= ct { lzz } else { lt };
    }
    Buckling { fb, chi_y, chi_z, lambda_y, lambda_z }
}

// ---------------------------------------------------------------------------
// Lateral-torsional buckling (6.3.2)
// ---------------------------------------------------------------------------

/// Whether lateral-torsional buckling applies about y (u): y is the major axis
/// and the segment is not continuously restrained.
fn ltb_applies(m: &Member, length: f64) -> bool {
    m.g.iy > m.g.iz * (1.0 + 1e-9) && m.params.kz * length > 0.0
}

/// Wy for bending about y in the sense `positive` by the class under that
/// bending (Wpl for classes 1 and 2 of tees and double angles, else Wel,min).
fn w_y_for(m: &Member, class: SectionClass) -> f64 {
    if class.is_plastic() { m.g.wpl[0] } else { m.g.wel[0] }
}

/// 6.3.2.2 for one sense of My over a segment of `length`.
fn lateral_torsional_sense(m: &Member, length: f64, positive: bool, w_y: f64, rec: &mut Rec) -> LateralTorsional {
    let (sec, g, p) = (&m.sec, &m.g, m.params);
    let (e, gm, fy) = (sec.e, sec.g, sec.fy);
    let lcr = p.kz * length;
    let curve = BucklingCurve::D;
    let susceptible = ltb_applies(m, length);
    let mut out = LateralTorsional {
        length,
        lcr,
        c1: 1.0,
        kc: 1.0,
        susceptible,
        mcr: f64::INFINITY,
        w_y,
        lambda_lt: 0.0,
        curve,
        method: LtbMethod::General,
        chi_lt: 1.0,
        f: 1.0,
        chi_lt_mod: 1.0,
        mb_rd: w_y * fy / p.gamma_m1,
    };
    let axis = if g.kind == Kind::Angle { "u-u" } else { "y-y" };
    if !susceptible {
        rec.note(|| {
            if !(lcr > 0.0) {
                "Continuous lateral-torsional restraint: no lateral-torsional buckling, χLT = 1.".into()
            } else {
                format!("Bending about {axis} is not about the major axis: no lateral-torsional buckling (6.3.2.1), χLT = 1.")
            }
        });
        rec.val("6.3.2.1 (6.55)", "Bending resistance", "Mb,Rd", "{Wy}·{fy}/{γM1}", &[("Wy", w_y, U::SectionModulus), ("fy", fy, U::Stress), ("γM1", p.gamma_m1, D)], out.mb_rd, U::Moment);
        return out;
    }
    rec.note(|| {
        format!(
            "{} moment about {axis}. Mcr of the mono-symmetric section in uniform moment (C1 = C3 = 1, load at the \
             shear centre, warping neglected), the most severe diagram: Mcr = π²EIz/L²·[√(L²GIt/(π²EIz) + zj²) + zj], \
             zj = zs − ∫v(w² + v²)dA/(2Iy) with v positive towards the compressed side.",
            if positive { "Positive" } else { "Negative" }
        )
    });
    let zj = rec.val("6.3.2.2", "Mono-symmetry coefficient", "zj", "", &[], g.zj(positive), U::Length);
    let pz = rec.val("6.3.2.2", "Euler load for lateral bending", "Ncr,z", "π²·{E}·{Iz}/{Lcr}²", &[("E", e, U::Stress), ("Iz", g.iz, U::Inertia), ("Lcr", lcr, U::Length)], euler(e, g.iz, lcr), U::Force);
    let mcr = rec.val(
        "6.3.2.2",
        "Elastic critical moment",
        "Mcr",
        "{Ncr,z}·(√({G}·{It}/{Ncr,z} + {zj}²) + {zj})",
        &[("Ncr,z", pz, U::Force), ("G", gm, U::Stress), ("It", g.it, U::Inertia), ("zj", zj, U::Length)],
        pz * ((gm * g.it / pz + zj * zj).sqrt() + zj),
        U::Moment,
    );
    let lt = rec.val("6.3.2.2", "Non-dimensional slenderness", "λ̄LT", "√({Wy}·{fy}/{Mcr})", &[("Wy", w_y, U::SectionModulus), ("fy", fy, U::Stress), ("Mcr", mcr, U::Moment)], (w_y * fy / mcr).sqrt(), D);
    let alpha = curve.alpha();
    let chi = if lt <= p.lambda_lt_0 {
        rec.note(|| format!("λ̄LT ≤ λ̄LT,0 = {:.2}: lateral-torsional buckling effects may be ignored (6.3.2.2(4)).", p.lambda_lt_0));
        rec.val("6.3.2.2(4)", "Reduction factor for lateral-torsional buckling", "χLT", "1", &[], 1.0, D)
    } else {
        let phi = rec.val("6.3.2.2", "ΦLT (curve d, Table 6.4: other cross-sections)", "ΦLT", "0.5·(1 + {αLT}·({λ̄LT} − 0.2) + {λ̄LT}²)", &[("αLT", alpha, D), ("λ̄LT", lt, D)], 0.5 * (1.0 + alpha * (lt - 0.2) + lt * lt), D);
        rec.val("6.3.2.2 (6.56)", "Reduction factor for lateral-torsional buckling", "χLT", "min(1/({ΦLT} + √({ΦLT}² − {λ̄LT}²)), 1)", &[("ΦLT", phi, D), ("λ̄LT", lt, D)], reduction_factor(lt, alpha), D)
    };
    let mb = rec.val("6.3.2.1 (6.55)", "Design buckling resistance moment", "Mb,Rd", "{χLT}·{Wy}·{fy}/{γM1}", &[("χLT", chi, D), ("Wy", w_y, U::SectionModulus), ("fy", fy, U::Stress), ("γM1", p.gamma_m1, D)], chi * w_y * fy / p.gamma_m1, U::Moment);
    out.mcr = mcr;
    out.lambda_lt = lt;
    out.chi_lt = chi;
    out.chi_lt_mod = chi;
    out.mb_rd = mb;
    out
}

// ---------------------------------------------------------------------------
// Cross-section check (6.2)
// ---------------------------------------------------------------------------

/// Classification, resistances and check of the cross-section at one point.
struct PointCheck {
    res: SectionResistance,
    check: SectionCheck,
}

/// The class used for the resistances: the combined class, with class 4 only
/// through compression (bending alone at class 4 is refused before).
fn section_resistance_open(m: &Member, class: SectionClass, rec: &mut Rec) -> SectionResistance {
    let (sec, g, p) = (&m.sec, &m.g, m.params);
    let fy = sec.fy;
    let a = g.area;
    let npl = rec.val("6.2.3 (6.6)", "Plastic resistance of the gross section", "Npl,Rd", "{A}·{fy}/{γM0}", &[("A", a, U::Area), ("fy", fy, U::Stress), ("γM0", p.gamma_m0, D)], a * fy / p.gamma_m0, U::Force);
    let nu = if sec.fu > 0.0 {
        rec.note(|| {
            "Anet/A must include the holes and, for angles connected through one leg, the reduction of EN 1993-1-8 3.10.3 (6.2.3(5))."
                .into()
        });
        rec.val(
            "6.2.3 (6.7)",
            "Ultimate resistance of the net section",
            "Nu,Rd",
            "0.9·{Anet/A}·{A}·{fu}/{γM2}",
            &[("Anet/A", p.net_area_ratio, D), ("A", a, U::Area), ("fu", sec.fu, U::Stress), ("γM2", p.gamma_m2, D)],
            0.9 * p.net_area_ratio * a * sec.fu / p.gamma_m2,
            U::Force,
        )
    } else {
        f64::INFINITY
    };
    let nt = rec.val("6.2.3(2)", "Tension resistance", "Nt,Rd", "min({Npl,Rd}, {Nu,Rd})", &[("Npl,Rd", npl, U::Force), ("Nu,Rd", nu, U::Force)], npl.min(nu), U::Force);
    let area_c = if class == SectionClass::Class4 { area_c(m) } else { a };
    let a_sym = if class == SectionClass::Class4 { "Aeff" } else { "A" };
    let nc = rec.val(
        if class == SectionClass::Class4 { "6.2.4 (6.11)" } else { "6.2.4 (6.10)" },
        "Compression resistance",
        "Nc,Rd",
        &format!("{{{a_sym}}}·{{fy}}/{{γM0}}"),
        &[(a_sym, area_c, U::Area), ("fy", fy, U::Stress), ("γM0", p.gamma_m0, D)],
        area_c * fy / p.gamma_m0,
        U::Force,
    );
    let plastic = class.is_plastic() && g.kind != Kind::Angle;
    let (wy, wz) = if plastic { (g.wpl[0], g.wpl[1]) } else { (g.wel[0], g.wel[1]) };
    if rec.is_on() {
        if g.kind == Kind::Angle {
            rec.note(|| "Single angle: elastic moduli to the extreme corners about u-u and v-v (plastic moduli about the principal axes are not tabulated, SCI P363 note 3.2.4).".into());
        } else if plastic {
            rec.note(|| "Class 1 or 2: plastic moduli (6.2.5(2), 6.13).".into());
        } else {
            rec.note(|| "Class 3 (or class 4 only through compression): Wel,min (6.14); with class 4 the moduli of the gross section apply as bending alone is not class 4 (6.2.2.5(4)).".into());
        }
    }
    let wsym = if plastic { ("Wpl,y", "Wpl,z") } else { ("Wel,y,min", "Wel,z,min") };
    rec.given("6.2.5", "Section modulus about y (u)", wsym.0, wy, U::SectionModulus);
    rec.given("6.2.5", "Section modulus about z (v)", wsym.1, wz, U::SectionModulus);
    let mcy = rec.val("6.2.5", "Bending resistance about y (u)", "Mc,y,Rd", &format!("{{{}}}·{{fy}}/{{γM0}}", wsym.0), &[(wsym.0, wy, U::SectionModulus), ("fy", fy, U::Stress), ("γM0", p.gamma_m0, D)], wy * fy / p.gamma_m0, U::Moment);
    let mcz = rec.val("6.2.5", "Bending resistance about z (v)", "Mc,z,Rd", &format!("{{{}}}·{{fy}}/{{γM0}}", wsym.1), &[(wsym.1, wz, U::SectionModulus), ("fy", fy, U::Stress), ("γM0", p.gamma_m0, D)], wz * fy / p.gamma_m0, U::Moment);
    let tau = fy / 3f64.sqrt() / p.gamma_m0;
    rec.note(|| match g.kind {
        Kind::Tee => "Shear areas: Av,z = A − b·tf + (tw + 2r)·tf/2 (6.2.6(3)(c), rolled T-section) and the flange, A − (h − tf)·tw, for shear along it.".into(),
        Kind::Angle => "Shear areas: the leg parallel to the force, h·t (EN gives no angle row in 6.2.6(3); Keystone).".into(),
        Kind::DoubleAngle => "Shear areas: the two legs parallel to the force, 2·h·t (Keystone).".into(),
    });
    let av2 = rec.given("6.2.6(3)", "Shear area for V2 (along local 2)", "Av,z", g.av[0], U::Area);
    let av3 = rec.given("6.2.6(3)", "Shear area for V3 (along local 3)", "Av,y", g.av[1], U::Area);
    let v2 = rec.val("6.2.6 (6.18)", "Plastic shear resistance along local 2", "Vpl,z,Rd", "{Av,z}·{fy}/(√3·{γM0})", &[("Av,z", av2, U::Area), ("fy", fy, U::Stress), ("γM0", p.gamma_m0, D)], av2 * tau, U::Force);
    let v3 = rec.val("6.2.6 (6.18)", "Plastic shear resistance along local 3", "Vpl,y,Rd", "{Av,y}·{fy}/(√3·{γM0})", &[("Av,y", av3, U::Area), ("fy", fy, U::Stress), ("γM0", p.gamma_m0, D)], av3 * tau, U::Force);
    SectionResistance {
        class,
        npl_rd: npl,
        nu_rd: nu,
        nt_rd: nt,
        area_c,
        nc_rd: nc,
        w_y: wy,
        w_z: wz,
        mc_y_rd: mcy,
        mc_z_rd: mcz,
        av_2: av2,
        av_3: av3,
        vpl_2_rd: v2,
        vpl_3_rd: v3,
    }
}

/// 6.2 at one point for [P, V2, V3, T, M2, M3].
fn point_check(m: &Member, f: [f64; 6], rec: &mut Rec) -> Result<PointCheck, String> {
    let g = &m.g;
    let n_c = -f[0];
    let (my, mz) = g.design_moments(f[4], f[5]);
    // Class 4 under bending alone is not covered.
    for (k, (v, axis)) in [(my, "y (u)"), (mz, "z (v)")].into_iter().enumerate() {
        if v != 0.0 {
            let c = m.bending_classes[2 * k + usize::from(v < 0.0)];
            if c == SectionClass::Class4 {
                return Err(format!(
                    "{} class 4 in bending about {axis}: effective section moduli of angles and tees are not implemented",
                    g.kind.noun()
                ));
            }
        }
    }
    let classification = classify_open(g, m.eps, n_c, my, mz, &mut Rec::off());
    let mut class = classification.class;
    if class == SectionClass::Class4 && m.comp_class != SectionClass::Class4 {
        // Class 4 only under the combination: Aeff of uniform compression is A
        // and Weff of bending alone is Wel (6.2.2.5(4)), i.e. class 3 values.
        class = SectionClass::Class3;
    }
    if rec.is_on() {
        classify_open(g, m.eps, n_c, my, mz, rec);
        if class != classification.class {
            rec.note(|| "Class 4 only through the combination: Aeff in uniform compression equals A and bending alone is not class 4, so the class 3 resistances apply (6.2.2.5(4)).".into());
        }
    }
    let res = section_resistance_open(m, class, rec);
    let axial = if n_c > 0.0 {
        rec.val("6.2.4 (6.9)", "Compression utilisation", "NEd/Nc,Rd", "{NEd}/{Nc,Rd}", &[("NEd", n_c, U::Force), ("Nc,Rd", res.nc_rd, U::Force)], ratio(n_c, res.nc_rd), D)
    } else {
        rec.val("6.2.3 (6.5)", "Tension utilisation", "NEd/Nt,Rd", "{NEd}/{Nt,Rd}", &[("NEd", -n_c, U::Force), ("Nt,Rd", res.nt_rd, U::Force)], ratio(-n_c, res.nt_rd), D)
    };
    let shear_2 = rec.val("6.2.6 (6.17)", "Shear utilisation along local 2", "Vz,Ed/Vpl,z,Rd", "{Vz,Ed}/{Vpl,z,Rd}", &[("Vz,Ed", f[1].abs(), U::Force), ("Vpl,z,Rd", res.vpl_2_rd, U::Force)], ratio(f[1].abs(), res.vpl_2_rd), D);
    let shear_3 = rec.val("6.2.6 (6.17)", "Shear utilisation along local 3", "Vy,Ed/Vpl,y,Rd", "{Vy,Ed}/{Vpl,y,Rd}", &[("Vy,Ed", f[2].abs(), U::Force), ("Vpl,y,Rd", res.vpl_3_rd, U::Force)], ratio(f[2].abs(), res.vpl_3_rd), D);
    let rho = |u: f64| if u <= 0.5 { 0.0 } else { (2.0 * u - 1.0).powi(2).min(1.0) };
    let (rho_2, rho_3) = (rho(shear_2), rho(shear_3));
    let rho_max = rho_2.max(rho_3);
    if rho_max > 0.0 {
        rec.note(|| "VEd > 0.5·Vpl,Rd: the yield strength of the whole section is reduced by (1 − ρ) (6.2.8(3), conservative for these shapes).".into());
        rec.val("6.2.8(3)", "Shear reduction factor", "ρ", "(2·{u} − 1)²", &[("u", shear_2.max(shear_3), D)], rho_max, D);
    }
    let red = 1.0 - rho_max;
    let mv_y = res.mc_y_rd * red;
    let mv_z = res.mc_z_rd * red;
    let n_rd = if n_c > 0.0 { res.nc_rd } else { res.nt_rd } * red;
    let n = ratio(n_c.abs(), n_rd);
    // ΔM of a class 4 section in compression (6.2.9.3(2)).
    let (dmy, dmz) = match (&m.eff, class) {
        (Some(e), SectionClass::Class4) if n_c > 0.0 => (n_c * e.e_ny.abs(), n_c * e.e_nz.abs()),
        _ => (0.0, 0.0),
    };
    let my_t = my.abs() + dmy;
    let mz_t = mz.abs() + dmz;
    let bending = if rec.is_on() {
        rec.given("", "Design moment about y (u)", "My,Ed", my, U::Moment);
        rec.given("", "Design moment about z (v)", "Mz,Ed", mz, U::Moment);
        if dmy > 0.0 || dmz > 0.0 {
            rec.val("6.2.2.5(4) (6.4)", "Additional moment about y from eN", "ΔMy,Ed", "{NEd}·{eN,y}", &[("NEd", n_c, U::Force), ("eN,y", m.eff.as_ref().map_or(0.0, |e| e.e_ny.abs()), U::Length)], dmy, U::Moment);
            rec.val("6.2.2.5(4) (6.4)", "Additional moment about z from eN", "ΔMz,Ed", "{NEd}·{eN,z}", &[("NEd", n_c, U::Force), ("eN,z", m.eff.as_ref().map_or(0.0, |e| e.e_nz.abs()), U::Length)], dmz, U::Moment);
        }
        rec.note(|| "Bending and axial force: the linear interaction of 6.2.1(7), with the additional moments of a class 4 section (6.44).".into());
        rec.val(
            if class == SectionClass::Class4 { "6.2.9.3 (6.44)" } else { "6.2.1(7) (6.2)" },
            "Cross-section utilisation, axial force and bending",
            "ratio(6.2)",
            "{NEd}/{NRd} + {My}/{My,Rd} + {Mz}/{Mz,Rd}",
            &[("NEd", n_c.abs(), U::Force), ("NRd", n_rd, U::Force), ("My", my_t, U::Moment), ("My,Rd", mv_y, U::Moment), ("Mz", mz_t, U::Moment), ("Mz,Rd", mv_z, U::Moment)],
            n + ratio(my_t, mv_y) + ratio(mz_t, mv_z),
            D,
        )
    } else {
        n + ratio(my_t, mv_y) + ratio(mz_t, mv_z)
    };
    let mut clause = if n_c > 0.0 { "6.2.4 compression" } else { "6.2.3 tension" }.to_string();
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
        clause = if class == SectionClass::Class4 { "6.2.9.3 bending and axial force (class 4)" } else { "6.2.1(7) bending and axial force (linear)" }.into();
    }
    rec.check("6.2", "Cross-section utilisation", "ratio(6.2)", governing);
    let check = SectionCheck {
        class,
        axial,
        shear_2,
        shear_3,
        rho_2,
        rho_3,
        mv_y_rd: mv_y,
        mv_z_rd: mv_z,
        mn_y_rd: mv_y * (1.0 - n).max(0.0),
        mn_z_rd: mv_z * (1.0 - n).max(0.0),
        bending,
        ratio: governing,
        clause,
    };
    Ok(PointCheck { res, check })
}

// ---------------------------------------------------------------------------
// Member check (6.3)
// ---------------------------------------------------------------------------

/// Design moment diagrams (My, Mz) about the design axes.
fn design_diagrams(g: &Geometry, fr: &FrameResult) -> (Vec<f64>, Vec<f64>) {
    fr.forces.iter().map(|f| g.design_moments(f[4], f[5])).unzip()
}

fn segment_points(stations: &[f64], a: f64, b: f64) -> Vec<f64> {
    let mut xs = vec![a];
    xs.extend(stations.iter().copied().filter(|&x| x > a && x < b));
    xs.push(b);
    xs
}

fn forces_at(fr: &FrameResult, x: f64) -> [f64; 6] {
    let mut out = [0.0; 6];
    for (k, o) in out.iter_mut().enumerate() {
        let col: Vec<f64> = fr.forces.iter().map(|f| f[k]).collect();
        *o = interpolate(&fr.stations, &col, x);
    }
    out
}

/// Member stability of the segment [a, b] (6.3).
#[allow(clippy::too_many_arguments)]
fn check_segment(m: &Member, fr: &FrameResult, source: ResultSource, side: EnvelopeSide, (a, b): (f64, f64), rec: &mut Rec) -> Result<MemberDetail, String> {
    let (g, p, sec) = (&m.g, m.params, &m.sec);
    let fy = sec.fy;
    let (my_d, mz_d) = design_diagrams(g, fr);
    let pcol: Vec<f64> = fr.forces.iter().map(|f| f[0]).collect();
    let pts = segment_points(&fr.stations, a, b);
    let at = |v: &[f64], x: f64| interpolate(&fr.stations, v, x);
    let argmax = |f: &dyn Fn(f64) -> f64| pts.iter().map(|&x| (x, f(x))).fold((a, f64::NEG_INFINITY), |acc, c| if c.1 > acc.1 { c } else { acc });
    let (x_n, n_ed) = argmax(&|x| -at(&pcol, x));
    let n_ed = n_ed.max(0.0);
    let (x_my, my_ed) = argmax(&|x| at(&my_d, x).abs());
    let (x_mz, mz_ed) = argmax(&|x| at(&mz_d, x).abs());
    let (_, my_pos) = argmax(&|x| at(&my_d, x));
    let (_, my_neg) = argmax(&|x| -at(&my_d, x));
    let (_, mz_pos) = argmax(&|x| at(&mz_d, x));
    let (_, mz_neg) = argmax(&|x| -at(&mz_d, x));
    // Class 4 under bending alone is not covered (as at the cross-sections).
    for (k, v) in [my_pos, my_neg, mz_pos, mz_neg].into_iter().enumerate() {
        if v > 0.0 && m.bending_classes[k] == SectionClass::Class4 {
            return Err(format!(
                "{} class 4 in bending about {}: effective section moduli of angles and tees are not implemented",
                g.kind.noun(),
                if k < 2 { "y (u)" } else { "z (v)" }
            ));
        }
    }
    let x_rep = if my_ed > 0.0 { x_my } else if mz_ed > 0.0 { x_mz } else { x_n };
    let forces = forces_at(fr, x_rep);
    let axis = if g.kind == Kind::Angle { ("u-u", "v-v") } else { ("y-y", "z-z") };
    if rec.is_on() {
        rec.note(|| format!("Segment between lateral-torsional restraints: {a:.3} m to {b:.3} m; design values are the largest in the segment."));
        rec.given("6.3", "Largest compression in the segment", "NEd", n_ed, U::Force);
        rec.given("6.3", &format!("Largest |M| about {}", axis.0), "My,Ed", my_ed, U::Moment);
        rec.given("6.3", &format!("Largest |M| about {}", axis.1), "Mz,Ed", mz_ed, U::Moment);
    }
    // Class of the segment's design actions (by the sense at the largest My).
    let my_sign = at(&my_d, x_my);
    let mz_sign = at(&mz_d, x_mz);
    let class = {
        let c = classify_open(g, m.eps, n_ed, my_ed.copysign(my_sign), mz_ed.copysign(mz_sign), &mut Rec::off()).class;
        if c == SectionClass::Class4 && m.comp_class != SectionClass::Class4 { SectionClass::Class3 } else { c }
    };
    let plastic = class.is_plastic() && g.kind != Kind::Angle;
    let (wy, wz) = if plastic { (g.wpl[0], g.wpl[1]) } else { (g.wel[0], g.wel[1]) };

    // 6.3.2 for each sense present in the segment.
    let length = b - a;
    let mut ltb: Option<LateralTorsional> = None;
    let mut ratio_ltb = 0.0;
    let mut chi_lt_min = 1.0f64;
    for (positive, m_s) in [(true, my_pos), (false, my_neg)] {
        if !(m_s > 0.0) {
            continue;
        }
        let c = m.bending_classes[usize::from(!positive)];
        let w = w_y_for(m, if g.kind != Kind::Angle && class.is_plastic() && c.is_plastic() { SectionClass::Class1 } else { SectionClass::Class3 });
        let lt = lateral_torsional_sense(m, length, positive, w, rec);
        let r = rec.val("6.3.2.1 (6.54)", "Lateral-torsional buckling utilisation", "My,Ed/Mb,Rd", "{My,Ed}/{Mb,Rd}", &[("My,Ed", m_s, U::Moment), ("Mb,Rd", lt.mb_rd, U::Moment)], m_s / lt.mb_rd, D);
        chi_lt_min = chi_lt_min.min(lt.chi_lt_mod);
        if r >= ratio_ltb {
            ratio_ltb = r;
            ltb = Some(lt);
        }
    }
    let ltb = match ltb {
        Some(l) => l,
        None => lateral_torsional_sense(m, length, true, wy, &mut Rec::off()),
    };

    // 6.3.1
    let bk = &m.buckling;
    let ratio_buckling = if n_ed > 0.0 {
        rec.val("6.3.1.1 (6.46)", "Buckling utilisation", "NEd/Nb,Rd", "{NEd}/{Nb,Rd}", &[("NEd", n_ed, U::Force), ("Nb,Rd", bk.fb.nb_rd, U::Force)], n_ed / bk.fb.nb_rd, D)
    } else {
        0.0
    };
    let mut clause = "6.3.2 lateral-torsional buckling".to_string();
    let mut ratio = ratio_ltb;
    if ratio_buckling > ratio {
        ratio = ratio_buckling;
        clause = bk.fb.mode.to_string();
    }
    let mut interaction: Option<BeamColumnInteraction> = None;
    let mut ratio_bending = 0.0;
    let susceptible = ltb_applies(m, length);
    if n_ed > 0.0 {
        let l = m.length;
        let ly = p.unbraced_length_ratio_major * l;
        let lz = p.unbraced_length_ratio_minor * l;
        let span_y = crate::steel::en1993::check::span_containing(x_rep, l, ly);
        let span_z = crate::steel::en1993::check::span_containing(x_rep, l, lz);
        let lt_diag = MomentDiagram::of(&fr.stations, &my_d, a, b);
        let [cmy, cmz, cmlt] = p.cm.unwrap_or_else(|| {
            [MomentDiagram::of(&fr.stations, &my_d, span_y.0, span_y.1).cm(), MomentDiagram::of(&fr.stations, &mz_d, span_z.0, span_z.1).cm(), lt_diag.cm()]
        });
        let (dmy, dmz) = match (&m.eff, class) {
            (Some(e), SectionClass::Class4) => (n_ed * e.e_ny.abs(), n_ed * e.e_nz.abs()),
            _ => (0.0, 0.0),
        };
        let input = AnnexBInput {
            plastic,
            susceptible,
            hollow: false,
            lambda_y: bk.lambda_y,
            lambda_z: bk.lambda_z,
            chi_y: bk.chi_y,
            chi_z: bk.chi_z,
            chi_lt: chi_lt_min,
            n_ed,
            my_ed: my_ed + dmy,
            mz_ed: mz_ed + dmz,
            n_rk: bk.fb.area * fy,
            my_rk: wy * fy,
            mz_rk: wz * fy,
            gamma_m1: p.gamma_m1,
            cmy,
            cmz,
            cmlt,
        };
        let bc = annex_b(&input);
        if rec.is_on() {
            record_interaction(&input, &bc, dmy, dmz, rec);
        }
        if bc.eq_6_61 > ratio {
            ratio = bc.eq_6_61;
            clause = format!("6.3.3 (6.61), Table {}", bc.table);
        }
        if bc.eq_6_62 > ratio {
            ratio = bc.eq_6_62;
            clause = format!("6.3.3 (6.62), Table {}", bc.table);
        }
        interaction = Some(bc);
    } else if mz_ed > 0.0 {
        let mb = if ratio_ltb > 0.0 { my_ed / ratio_ltb } else { wy * fy / p.gamma_m1 };
        ratio_bending = rec.val(
            "6.3.2",
            "Without compression: lateral-torsional buckling plus z-z bending",
            "ratio(LT+z)",
            "{My,Ed}/{Mb,Rd} + {Mz,Ed}/({Mz,Rk}/{γM1})",
            &[("My,Ed", my_ed, U::Moment), ("Mb,Rd", mb, U::Moment), ("Mz,Ed", mz_ed, U::Moment), ("Mz,Rk", wz * fy, U::Moment), ("γM1", p.gamma_m1, D)],
            ratio_ltb + mz_ed / (wz * fy / p.gamma_m1),
            D,
        );
        if ratio_bending > ratio {
            ratio = ratio_bending;
            clause = "6.3.2 with z-z bending (linear sum)".into();
        }
    }
    rec.check("6.3", "Member stability utilisation", "ratio(6.3)", ratio);
    Ok(MemberDetail {
        point: Ec3GoverningPoint { source, side, station: x_rep, check: clause, forces, class, ratio },
        segment: (a, b),
        n_ed,
        my_ed,
        mz_ed,
        buckling: bk.fb.clone(),
        ltb,
        ratio_buckling,
        ratio_ltb,
        interaction,
        ratio_bending,
        ratio,
    })
}

fn record_interaction(i: &AnnexBInput, bc: &BeamColumnInteraction, dmy: f64, dmz: f64, rec: &mut Rec) {
    rec.note(|| {
        format!(
            "6.3.3 with the Annex B (Method 2) factors, Table {} ({}); Annex B is stated for doubly symmetric \
             members and is applied here as an approximation.",
            bc.table,
            if i.plastic { "class 1 and 2 forms" } else { "class 3 and 4 forms" }
        )
    });
    if dmy > 0.0 || dmz > 0.0 {
        rec.note(|| format!("ΔMy,Ed = {:.3} kN·m and ΔMz,Ed = {:.3} kN·m from the shift eN of the class 4 section are included (6.61, 6.62).", dmy / 1e3, dmz / 1e3));
    }
    rec.given("Table B.3", "Equivalent uniform moment factor, y", "Cmy", i.cmy, D);
    rec.given("Table B.3", "Equivalent uniform moment factor, z", "Cmz", i.cmz, D);
    rec.given("Table B.3", "Equivalent uniform moment factor, LT", "CmLT", i.cmlt, D);
    rec.given("6.3.3", "Reduction factor χy", "χy", i.chi_y, D);
    rec.given("6.3.3", "Reduction factor χz (least of z and torsional modes)", "χz", i.chi_z, D);
    rec.given("6.3.3", "Reduction factor χLT", "χLT", bc.chi_lt, D);
    rec.given("Annex B", "Interaction factor", "kyy", bc.kyy, D);
    rec.given("Annex B", "Interaction factor", "kyz", bc.kyz, D);
    rec.given("Annex B", "Interaction factor", "kzy", bc.kzy, D);
    rec.given("Annex B", "Interaction factor", "kzz", bc.kzz, D);
    let inputs = [
        ("NEd", i.n_ed, U::Force),
        ("χy", i.chi_y, D),
        ("χz", i.chi_z, D),
        ("NRk", i.n_rk, U::Force),
        ("γM1", i.gamma_m1, D),
        ("My,Ed", i.my_ed, U::Moment),
        ("Mz,Ed", i.mz_ed, U::Moment),
        ("χLT", bc.chi_lt, D),
        ("My,Rk", i.my_rk, U::Moment),
        ("Mz,Rk", i.mz_rk, U::Moment),
        ("kyy", bc.kyy, D),
        ("kyz", bc.kyz, D),
        ("kzy", bc.kzy, D),
        ("kzz", bc.kzz, D),
    ];
    rec.val(
        "6.3.3 (6.61)",
        "Interaction about y",
        "(6.61)",
        "{NEd}/({χy}·{NRk}/{γM1}) + {kyy}·{My,Ed}/({χLT}·{My,Rk}/{γM1}) + {kyz}·{Mz,Ed}/({Mz,Rk}/{γM1})",
        &inputs,
        bc.eq_6_61,
        D,
    );
    rec.val(
        "6.3.3 (6.62)",
        "Interaction about z",
        "(6.62)",
        "{NEd}/({χz}·{NRk}/{γM1}) + {kzy}·{My,Ed}/({χLT}·{My,Rk}/{γM1}) + {kzz}·{Mz,Ed}/({Mz,Rk}/{γM1})",
        &inputs,
        bc.eq_6_62,
        D,
    );
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

fn lt_segments(length: f64, lb: f64) -> Vec<(f64, f64)> {
    if !(lb > 0.0) || lb >= length * (1.0 - 1e-9) {
        return vec![(0.0, length)];
    }
    let n = ((length / lb) - 1e-9).ceil().max(1.0) as usize;
    (0..n).map(|k| (k as f64 * lb, ((k + 1) as f64 * lb).min(length))).collect()
}

fn side_label(side: EnvelopeSide, envelope: bool) -> &'static str {
    match (envelope, side) {
        (false, _) => "",
        (true, EnvelopeSide::Max) => ", envelope maximum",
        (true, EnvelopeSide::Min) => ", envelope minimum",
    }
}

/// EN 1993-1-1 check of a single angle, tee or double angle.
pub(crate) fn check_frame_with(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &Ec3Params,
    traces: Traces,
) -> Ec3MemberCheck {
    let mut out = Ec3MemberCheck::empty_for(model, frame_id);
    let m = match prepare(model, frame_id, params, &mut out) {
        Ok(m) => m,
        Err(e) => return out.unsupported_with(e),
    };
    out.notes.extend(m.notes.iter().cloned());
    let segs = lt_segments(m.length, m.lb);
    let mut unsupported: Option<String> = None;
    let mut best_section: Option<SectionDetail> = None;
    let mut best_member: Option<MemberDetail> = None;
    let mut torsion = false;
    for &source in combos {
        let Some((max, min)) = results.envelope(source) else {
            out.notes.push(format!("{}: no static or envelope results", model.source_name(source)));
            continue;
        };
        let sides: Vec<(EnvelopeSide, &FrameResult)> = if std::ptr::eq(max, min) {
            max.frames.get(&frame_id).map(|r| vec![(EnvelopeSide::Max, r)]).unwrap_or_default()
        } else {
            [(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)].into_iter().filter_map(|(s, r)| r.frames.get(&frame_id).map(|fr| (s, fr))).collect()
        };
        for (side, fr) in sides {
            for (&x, f) in fr.stations.iter().zip(&fr.forces) {
                torsion |= f[3] != 0.0;
                match point_check(&m, *f, &mut Rec::off()) {
                    Ok(pc) => {
                        out.max_section_ratio = out.max_section_ratio.max(pc.check.ratio);
                        out.max_shear_2 = out.max_shear_2.max(pc.check.shear_2);
                        out.max_shear_3 = out.max_shear_3.max(pc.check.shear_3);
                        if best_section.as_ref().is_none_or(|b| pc.check.ratio > b.check.ratio) {
                            best_section = Some(SectionDetail {
                                point: Ec3GoverningPoint { source, side, station: x, check: pc.check.clause.clone(), forces: *f, class: pc.check.class, ratio: pc.check.ratio },
                                resistance: pc.res,
                                check: pc.check,
                            });
                        }
                    }
                    Err(e) => {
                        unsupported.get_or_insert(e);
                    }
                }
            }
            for &seg in &segs {
                match check_segment(&m, fr, source, side, seg, &mut Rec::off()) {
                    Ok(d) => {
                        out.max_member_ratio = out.max_member_ratio.max(d.ratio);
                        if best_member.as_ref().is_none_or(|b| d.ratio > b.ratio) {
                            best_member = Some(d);
                        }
                    }
                    Err(e) => {
                        unsupported.get_or_insert(e);
                    }
                }
            }
        }
    }
    if let Some(reason) = unsupported {
        return out.unsupported_with(reason);
    }
    if best_section.is_none() && best_member.is_none() {
        out.status = CheckStatus::NoResults;
        return out;
    }
    let sec_ratio = best_section.as_ref().map_or(0.0, |s| s.check.ratio);
    let mem_ratio = best_member.as_ref().map_or(0.0, |m| m.ratio);
    out.governing = if mem_ratio > sec_ratio { best_member.as_ref().map(|m| m.point.clone()) } else { best_section.as_ref().map(|s| s.point.clone()) };
    out.ratio = sec_ratio.max(mem_ratio);
    out.status = if out.ratio <= 1.0 { CheckStatus::Pass } else { CheckStatus::Overstressed };
    if torsion {
        out.notes.push("torsional moments T are not checked (6.2.7 not implemented)".into());
    }
    if traces.keep() {
        let member_point = if mem_ratio > sec_ratio { best_member.as_ref().map(|d| (d.segment, d.point.station)) } else { None };
        out.trace = governing_trace(model, frame_id, results, &m, &out, member_point);
    }
    out.section = best_section;
    out.member = best_member;
    out
}

fn frame_result(results: &AnalysisResults, frame_id: FrameId, source: ResultSource, side: EnvelopeSide) -> Option<(&FrameResult, bool)> {
    let (max, min) = results.envelope(source)?;
    let envelope = !std::ptr::eq(max, min);
    let set = match side {
        EnvelopeSide::Max => max,
        EnvelopeSide::Min => min,
    };
    set.frames.get(&frame_id).map(|fr| (fr, envelope))
}

fn governing_trace(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    m: &Member,
    out: &Ec3MemberCheck,
    member_point: Option<((f64, f64), f64)>,
) -> Option<CheckTrace> {
    let g = out.governing.as_ref()?;
    let (fr, envelope) = frame_result(results, frame_id, g.source, g.side)?;
    let nearest = |x: f64, within: Option<(f64, f64)>| {
        let tol = 1e-9 * m.length.max(1.0);
        fr.stations
            .iter()
            .enumerate()
            .filter(|&(_, &s)| within.is_none_or(|(a, b)| s >= a - tol && s <= b + tol))
            .min_by(|p, q| (p.1 - x).abs().total_cmp(&(q.1 - x).abs()))
            .map(|(i, _)| i)
    };
    let (idx, segment) = match member_point {
        Some((seg, x)) => (nearest(x, Some(seg)).or_else(|| nearest(x, None))?, Some(seg)),
        None => (nearest(g.station, None)?, None),
    };
    let mut t = point_trace(model, m, fr, envelope, g.source, g.side, idx, segment)?;
    let s = t.section("Member summary (all stations and result sources)");
    s.note(format!(
        "Governing check of the member: {} with ratio {:.4} at x = {:.3} m ({}{}).",
        g.check,
        g.ratio,
        g.station,
        model.source_name(g.source),
        side_label(g.side, envelope)
    ));
    s.note(format!(
        "Largest ratios over the member: cross-section (6.2) {:.4}, member stability (6.3) {:.4}, shear along local 2 {:.4}, shear along local 3 {:.4}.",
        out.max_section_ratio, out.max_member_ratio, out.max_shear_2, out.max_shear_3
    ));
    for n in &out.notes {
        s.note(format!("Note: {n}."));
    }
    Some(t)
}

/// The check sheet at station `idx` of `fr`.
#[allow(clippy::too_many_arguments)]
fn point_trace(
    model: &Model,
    m: &Member,
    fr: &FrameResult,
    envelope: bool,
    source: ResultSource,
    side: EnvelopeSide,
    idx: usize,
    segment: Option<(f64, f64)>,
) -> Option<CheckTrace> {
    let x = *fr.stations.get(idx)?;
    let f = *fr.forces.get(idx)?;
    let g = &m.g;
    let sec = &m.sec;
    let mut t = CheckTrace::for_edition(
        crate::steel::en1993::EDITION,
        format!("EN 1993-1-1 — frame {} ({}), {}{}, x = {:.3} m", m.frame_name, m.section_name, model.source_name(source), side_label(side, envelope), x),
    );
    {
        let mut r = Rec::on(t.section("Material and section properties"));
        r.note(|| format!("{} ({}).", g.kind.noun(), m.section_name));
        r.given("3.2.1", "Yield strength", "fy", sec.fy, U::Stress);
        r.given("3.2.1", "Ultimate strength", "fu", sec.fu, U::Stress);
        r.given("3.2.6", "Modulus of elasticity", "E", sec.e, U::Stress);
        r.given("3.2.6", "Shear modulus", "G", sec.g, U::Stress);
        r.given("", "Area", "A", g.area, U::Area);
        r.given("", "Root radius", "r", g.r, U::Length);
        r.given("", "Second moment of area about local 3", "I33", g.i33, U::Inertia);
        r.given("", "Second moment of area about local 2", "I22", g.i22, U::Inertia);
        if g.kind == Kind::Angle {
            r.note(|| "Single angle: principal axes from I33, I22 and the product of inertia I23 (legs and root fillet; toe radii not modelled). EN 1993-1-1 1.7(2): u-u major, v-v minor.".into());
            r.given("", "Product of inertia", "I23", g.i23, U::Inertia);
            let inputs = [("I33", g.i33, U::Inertia), ("I22", g.i22, U::Inertia), ("I23", g.i23, U::Inertia)];
            r.val("1.7(2)", "Second moment about the major principal axis u-u", "Iu", "({I33} + {I22})/2 + √((({I22} − {I33})/2)² + {I23}²)", &inputs, g.iy, U::Inertia);
            r.val("1.7(2)", "Second moment about the minor principal axis v-v", "Iv", "({I33} + {I22})/2 − √((({I22} − {I33})/2)² + {I23}²)", &inputs, g.iz, U::Inertia);
            r.given("", "Angle of u-u from local 2 (degrees)", "α", g.ey[1].atan2(g.ey[0]).to_degrees(), D);
        } else {
            r.note(|| "Symmetric about local 2: y-y is local 3 and z-z local 2.".into());
        }
        r.given("", "Torsion constant", "It", g.it, U::Inertia);
        r.given("6.2.5", "Elastic modulus about y (u), extreme corner", "Wel,y,min", g.wel[0], U::SectionModulus);
        r.given("6.2.5", "Elastic modulus about z (v), extreme corner", "Wel,z,min", g.wel[1], U::SectionModulus);
        if g.kind != Kind::Angle {
            r.given("6.2.5", "Plastic modulus about y", "Wpl,y", g.wpl[0], U::SectionModulus);
            r.given("6.2.5", "Plastic modulus about z", "Wpl,z", g.wpl[1], U::SectionModulus);
        }
        if g.kind == Kind::DoubleAngle {
            r.given("", "Gap between the angles", "s", g.separation, U::Length);
        }
        r.given("", "Member length", "L", m.length, U::Length);
    }
    {
        let mut r = Rec::on(t.section("Design forces at the point"));
        r.note(|| format!("{}{}, x = {x:.3} m from joint i; Keystone's axial force is positive in tension, NEd = −P.", model.source_name(source), side_label(side, envelope)));
        r.given("", "Axial force (tension +)", "P", f[0], U::Force);
        r.given("", "Shear along local 2", "V2", f[1], U::Force);
        r.given("", "Shear along local 3", "V3", f[2], U::Force);
        r.given("", "Torsion", "T", f[3], U::Moment);
        r.given("", "Moment about local 2", "M2", f[4], U::Moment);
        r.given("", "Moment about local 3", "M3", f[5], U::Moment);
        if g.kind == Kind::Angle {
            let (mu, mv) = g.design_moments(f[4], f[5]);
            let inputs = [("M2", f[4], U::Moment), ("M3", f[5], U::Moment)];
            r.val("", "Moment about u-u", "Mu", &format!("{{M2}}·({:?}) + {{M3}}·({:?})", g.ey[0], g.ey[1]), &inputs, mu, U::Moment);
            r.val("", "Moment about v-v", "Mv", &format!("{{M2}}·({:?}) + {{M3}}·({:?})", g.ez[0], g.ez[1]), &inputs, mv, U::Moment);
        }
    }
    if m.eff.is_some() {
        let mut r = Rec::on(t.section("Effective area in compression (6.2.2.5, EN 1993-1-5 4.4)"));
        effective_area(g, m.eps, &mut r);
    }
    {
        let mut r = Rec::on(t.section("Cross-section verification (6.2)"));
        point_check(m, f, &mut r).ok()?;
    }
    {
        let mut r = Rec::on(t.section("Buckling resistance in compression (6.3.1)"));
        member_buckling(m, &mut r);
    }
    let candidates = match segment {
        Some(s) => vec![s],
        None => segments_at(x, m.length, m.lb),
    };
    let mut best: Option<((f64, f64), f64)> = None;
    for s in candidates {
        let d = check_segment(m, fr, source, side, s, &mut Rec::off()).ok()?;
        if best.is_none_or(|b| d.ratio > b.1) {
            best = Some((s, d.ratio));
        }
    }
    let (seg, _) = best?;
    {
        let mut r = Rec::on(t.section("Member stability: lateral-torsional buckling and interaction (6.3.2, 6.3.3)"));
        check_segment(m, fr, source, side, seg, &mut r).ok()?;
    }
    Some(t)
}

/// On-demand trace at one station (see [`crate::steel::en1993::trace_frame_at`]).
pub(crate) fn trace_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &Ec3Params,
) -> Option<CheckTrace> {
    let mut scratch = Ec3MemberCheck::empty_for(model, frame);
    let m = prepare(model, frame, params, &mut scratch).ok()?;
    let (fr, envelope) = frame_result(results, frame, source, side)?;
    point_trace(model, &m, fr, envelope, source, side, station_index, None)
}

/// Design moment diagrams of a frame for the envelope factor bounds: (My, Mz)
/// about the principal axes of a single angle, `None` for other shapes.
pub(crate) fn principal_diagrams(model: &Model, frame: FrameId, fr: &FrameResult) -> Option<(Vec<f64>, Vec<f64>)> {
    let section = model.sections.get(model.frames.get(frame)?.section)?;
    let material = model.materials.get(section.material)?;
    let sec = SteelSection::new(&section.shape, material).ok()?;
    (Kind::of(&sec.shape)? == Kind::Angle).then(|| design_diagrams(&Geometry::new(&sec, root_radius(&section.shape)), fr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::Material;

    fn section(shape: SectionShape, fy: f64) -> SteelSection {
        let mut m = Material::steel("S", fy, 490e6);
        m.e = 210e9;
        SteelSection::new(&shape, &m).unwrap()
    }

    #[test]
    fn principal_axes_of_an_equal_angle_are_at_45_degrees() {
        let sec = section(SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.0 }, 275e6);
        let g = Geometry::new(&sec, 0.0);
        assert!((g.ey[1].atan2(g.ey[0]).to_degrees().abs() - 45.0).abs() < 1e-9);
        assert!(((g.iy + g.iz) - (g.i33 + g.i22)).abs() < 1e-12 * g.iy);
        // Equal legs: symmetric about u, so zj = 0 for both senses.
        assert!(g.zj(true).abs() < 1e-9 && g.zj(false).abs() < 1e-9);
    }

    /// zj of an unequal angle bent about u-u equals βw/2 of AISC 360-16 F10.2
    /// (Commentary Table C-F10.1: L9x4 6.54, L8x6 3.31, L8x4 5.48, L6x4 3.14,
    /// L4x3 1.65 in., t = 1/2 in.), so Mcr here is the elastic moment behind
    /// Eq. F10-4; the sign flips with the sense of the moment.
    #[test]
    #[allow(clippy::approx_constant)]
    fn angle_zj_is_half_the_published_beta_w() {
        let inch = 0.0254;
        for (dl, bl, beta) in [(9.0, 4.0, 6.54), (8.0, 6.0, 3.31), (8.0, 4.0, 5.48), (6.0, 4.0, 3.14), (4.0, 3.0, 1.65)] {
            let sec = section(SectionShape::Angle { depth: dl * inch, width: bl * inch, flange_thickness: 0.5 * inch, web_thickness: 0.5 * inch, root_radius: 0.0 }, 345e6);
            let g = Geometry::new(&sec, 0.0);
            let (zp, zn) = (g.zj(true), g.zj(false));
            assert!((zp + zn).abs() < 1e-9 * zp.abs(), "L{dl}x{bl}: {zp} {zn}");
            let got = 2.0 * zp.abs() / inch;
            assert!((got - beta).abs() <= 0.01 * beta, "L{dl}x{bl}: 2·zj = {got:.3} in., published βw {beta}");
        }
    }

    #[test]
    fn tee_monosymmetry_increases_mcr_with_the_flange_in_compression() {
        let sec = section(SectionShape::Tee { depth: 0.215, flange_width: 0.2, flange_thickness: 0.015, web_thickness: 0.01, root_radius: 0.0 }, 355e6);
        let g = Geometry::new(&sec, 0.0);
        // Positive M3 compresses the +2 face (the flange).
        let (zf, zs) = (g.zj(true), g.zj(false));
        assert!(zf > 0.0 && zs < 0.0, "{zf} {zs}");
    }

    #[test]
    fn torsional_flexural_root_reduces_to_the_symmetric_formula() {
        // Shear centre on the z axis only: Ncr,TF = (Nz + NT)/(2β)·[1 − √(1 − 4βNzNT/(Nz + NT)²)].
        let (ny, nz, nt, b2): (f64, f64, f64, f64) = (5.0e6, 2.0e6, 3.0e6, 0.4);
        let beta = 1.0 - b2;
        let s = nz + nt;
        let expected = s / (2.0 * beta) * (1.0 - (1.0 - 4.0 * beta * nz * nt / (s * s)).sqrt());
        let got = ncr_tf(ny, nz, nt, 0.0, b2);
        assert!((got - expected).abs() < 1e-6 * expected, "{got} vs {expected}");
    }
}
