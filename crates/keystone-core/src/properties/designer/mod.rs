//! Section Designer: a frame section made of polygons and placed standard
//! shapes, possibly of several materials, with optional reinforcing bars
//! ([`DesignedSection`], stored as [`SectionShape::Designed`]).
//!
//! **Geometry.** Each [`DesignPart`] is a polygon (with holes) or one of the
//! parametric shapes placed by its centroid with an offset, a rotation and
//! an optional mirror. Coordinates are `[y, z]` in metres: y along local
//! axis 2 (up in the drawings), z along local axis 3 (to the right). A part
//! marked as an opening cuts every solid part; where solid parts overlap,
//! the later part in the list owns the overlap (it is "on top"), so the
//! overlap is never counted twice.
//!
//! **Materials.** A part may have its own material; its stiffness counts by
//! the modular ratio n = E_part / E_section (transformed section), its
//! torsional stiffness by G_part / G_section, its mass and weight by the
//! density ratios ([`DesignedProperties::mass_area`],
//! [`DesignedProperties::weight_area`]). Reinforcing bars are points of
//! area π·d²/4; when `rebar_in_properties` is set they add (n_s − n_host)
//! times their area (the concrete they displace is taken out); by default
//! the properties are those of the gross section, as concrete codes expect
//! (their cracked-section factors are property modifiers).
//!
//! **Properties.** The parts are meshed into triangles whose union is
//! exactly the section (straight edges; curves of the standard shapes are
//! polygons of [`PROPERTY_SEGMENTS`] chords per circle), so A, the
//! centroid, I33, I22, I23 and the principal axes are exact integrals of
//! polynomials over triangles; the elastic moduli are I / (largest
//! distance); the plastic moduli come from the plastic neutral axis (the
//! equal-area line, found by bisection, each triangle clipped by it
//! exactly). J, the shear centre, the warping constant and the shear areas
//! come from finite elements ([`fe`]) on a refined mesh, refined until J
//! changes by less than 0.1 % (at most [`MAX_REFINEMENTS`] times).
//!
//! **Principal axes in the analysis.** I33, I22 are about the geometric
//! local axes through the centroid and I23 = ∫ y·z dA is kept
//! ([`SectionShape::product_of_inertia`]): the frame element bends about
//! the principal axes (rotated by [`DesignedProperties::principal_angle`]
//! from 2–3) and reports forces in the geometric local axes, so loads,
//! results and the drawn section all stay in the frame's own axes. The
//! properties are computed when the section is applied in the Section
//! Designer and stored with it (they need the materials of the model).

mod fe;
mod mesh;

use super::section::{SectionProperties, SectionShape};
use crate::ids::MaterialId;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Chords per full circle when standard shapes with curves (round shapes,
/// root fillets, rounded corners) become polygons for the properties.
pub const PROPERTY_SEGMENTS: usize = 128;
/// Most uniform refinements of the finite element mesh.
pub const MAX_REFINEMENTS: usize = 3;
/// J is converged when one refinement changes it by less than this.
pub const J_TOLERANCE: f64 = 1e-3;

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Where a standard shape sits: its centroid moved to `offset`, after an
/// optional mirror (z → −z, i.e. left–right in the drawing) and a rotation
/// of `rotation` degrees counter-clockwise as drawn (2 up, 3 to the right).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Placement {
    pub offset: [f64; 2],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror: bool,
}

impl Placement {
    /// A point of the shape (relative to its centroid) in section coordinates.
    pub fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        let (y, z) = (p[0], if self.mirror { -p[1] } else { p[1] });
        let (s, c) = self.rotation.to_radians().sin_cos();
        // Counter-clockwise in the drawing (z right, y up).
        [self.offset[0] + z * s + y * c, self.offset[1] + z * c - y * s]
    }
}

/// The geometry of a part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PartGeometry {
    /// A polygon `[y, z]` (either orientation) with optional holes.
    Polygon {
        points: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f64; 2]>>,
    },
    /// A parametric shape (not General or Designed) placed in the section.
    Shape { shape: SectionShape, placement: Placement },
}

/// One part of a designed section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignPart {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub geometry: PartGeometry,
    /// A void that cuts every solid part.
    #[serde(default, skip_serializing_if = "is_false")]
    pub opening: bool,
    /// The part's material (`None`: the section's material).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<MaterialId>,
}

impl DesignPart {
    pub fn polygon(points: Vec<[f64; 2]>) -> Self {
        Self { name: String::new(), geometry: PartGeometry::Polygon { points, holes: Vec::new() }, opening: false, material: None }
    }

    pub fn shape(shape: SectionShape, placement: Placement) -> Self {
        Self { name: String::new(), geometry: PartGeometry::Shape { shape, placement }, opening: false, material: None }
    }

    /// A rectangle `depth` (along 2) × `width` (along 3) centred at `centre`.
    pub fn rectangle(centre: [f64; 2], depth: f64, width: f64) -> Self {
        let (h, b) = (depth / 2.0, width / 2.0);
        let c = centre;
        Self::polygon(vec![[c[0] - h, c[1] - b], [c[0] - h, c[1] + b], [c[0] + h, c[1] + b], [c[0] + h, c[1] - b]])
    }

    /// The part's loops in section coordinates: outer boundaries
    /// counter-clockwise, holes clockwise (in the y–z plane).
    pub fn loops(&self, segments: usize) -> Vec<Vec<[f64; 2]>> {
        match &self.geometry {
            PartGeometry::Polygon { points, holes } => {
                let mut out = vec![oriented(points.clone(), true)];
                out.extend(holes.iter().map(|h| oriented(h.clone(), false)));
                out
            }
            PartGeometry::Shape { shape, placement } => {
                let prof = shape.profile_with_segments(segments);
                prof.loops
                    .iter()
                    .map(|l| {
                        let outer = super::SectionProfile::loop_area(l) > 0.0;
                        oriented(l.iter().map(|&p| placement.apply(p)).collect(), outer)
                    })
                    .collect()
            }
        }
    }

    /// Moves the part by `d`.
    pub fn translate(&mut self, d: [f64; 2]) {
        match &mut self.geometry {
            PartGeometry::Polygon { points, holes } => {
                for p in points.iter_mut().chain(holes.iter_mut().flatten()) {
                    p[0] += d[0];
                    p[1] += d[1];
                }
            }
            PartGeometry::Shape { placement, .. } => {
                placement.offset[0] += d[0];
                placement.offset[1] += d[1];
            }
        }
    }

    /// Rotates the part by `degrees` counter-clockwise (as drawn) about `about`.
    pub fn rotate(&mut self, degrees: f64, about: [f64; 2]) {
        let turn = Placement { offset: about, rotation: degrees, mirror: false };
        let rot = |p: [f64; 2]| turn.apply([p[0] - about[0], p[1] - about[1]]);
        match &mut self.geometry {
            PartGeometry::Polygon { points, holes } => {
                for p in points.iter_mut().chain(holes.iter_mut().flatten()) {
                    *p = rot(*p);
                }
            }
            PartGeometry::Shape { placement, .. } => {
                placement.offset = rot(placement.offset);
                placement.rotation = normalise_degrees(placement.rotation + degrees);
            }
        }
    }

    /// Mirrors the part left–right (z → 2·`z0` − z) about the vertical line z = `z0`.
    pub fn mirror(&mut self, z0: f64) {
        match &mut self.geometry {
            PartGeometry::Polygon { points, holes } => {
                for p in points.iter_mut().chain(holes.iter_mut().flatten()) {
                    p[1] = 2.0 * z0 - p[1];
                }
            }
            PartGeometry::Shape { placement, .. } => {
                // M·R(r)·M = R(−r): toggle the mirror and turn the other way.
                placement.offset[1] = 2.0 * z0 - placement.offset[1];
                placement.mirror = !placement.mirror;
                placement.rotation = normalise_degrees(-placement.rotation);
            }
        }
    }
}

fn normalise_degrees(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if r > 180.0 { r - 360.0 } else { r }
}

fn oriented(mut points: Vec<[f64; 2]>, ccw: bool) -> Vec<[f64; 2]> {
    if (super::SectionProfile::loop_area(&points) > 0.0) != ccw {
        points.reverse();
    }
    points
}

/// A reinforcing bar.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RebarPoint {
    /// Centre `[y, z]`, m.
    pub position: [f64; 2],
    /// Bar diameter, m.
    pub diameter: f64,
}

impl RebarPoint {
    pub fn area(&self) -> f64 {
        PI * self.diameter * self.diameter / 4.0
    }
}

/// The finite element solution behind J, the shear centre, Cw and the
/// shear areas.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct FeSummary {
    /// Six-node triangles and nodes of the finest mesh.
    pub elements: usize,
    pub nodes: usize,
    /// Uniform refinements made.
    pub refinements: usize,
    /// Relative change of J in the last refinement (a convergence measure).
    pub j_change: f64,
}

/// The computed properties of a designed section (SI; the transformed
/// section in the section's material). Second moments and moduli are about
/// the centroid; "principal" values about the principal axes, the axis 2'
/// being the one within 45° of local 2.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignedProperties {
    pub area: f64,
    /// Elastic centroid in the section's coordinates.
    pub centroid: [f64; 2],
    pub i33: f64,
    pub i22: f64,
    /// Product of inertia ∫ y·z dA about the centroid.
    pub i23: f64,
    /// Angle (degrees) from local 2 to principal axis 2' about local 1,
    /// as the frame local-axis angle is measured (2 towards 3).
    pub principal_angle: f64,
    /// About principal axis 3' (bending in the 1–2' plane) and 2'.
    pub i33_principal: f64,
    pub i22_principal: f64,
    pub s33: f64,
    pub s22: f64,
    pub z33: f64,
    pub z22: f64,
    pub s33_principal: f64,
    pub s22_principal: f64,
    pub z33_principal: f64,
    pub z22_principal: f64,
    /// Saint-Venant torsion constant (0 until the finite elements ran).
    pub torsion: f64,
    /// Warping constant Cw, m⁶.
    pub warping: f64,
    /// Shear centre relative to the centroid.
    pub shear_centre: [f64; 2],
    pub as2: f64,
    pub as3: f64,
    /// Σ (ρ_part/ρ_section)·A_part: the area that gives the mass with the
    /// section material's density (equals `area` for one material).
    pub mass_area: f64,
    /// The same with unit weights.
    pub weight_area: f64,
    /// Plastic neutral axes (distance from the centroid along 2 and 3).
    pub pna: [f64; 2],
    /// Modular ratios E_part / E_section used, one per part (to see when
    /// the materials changed after the computation).
    pub ratios: Vec<f64>,
    pub fe: Option<FeSummary>,
}

impl DesignedProperties {
    /// The properties the analysis and the property tables use.
    pub fn section_properties(&self) -> SectionProperties {
        SectionProperties {
            area: self.area,
            torsion: self.torsion,
            i33: self.i33,
            i22: self.i22,
            as2: self.as2,
            as3: self.as3,
            s33: self.s33,
            s22: self.s22,
            z33: self.z33,
            z22: self.z22,
        }
    }
}

/// Stiffness, mass and weight of a material relative to the section's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialRatios {
    pub e: f64,
    pub g: f64,
    pub mass: f64,
    pub weight: f64,
}

impl MaterialRatios {
    pub const ONE: Self = Self { e: 1.0, g: 1.0, mass: 1.0, weight: 1.0 };

    /// `of` relative to `base` (ratios of 1 for any constant the base lacks).
    pub fn between(of: &super::Material, base: &super::Material) -> Self {
        let r = |a: f64, b: f64| if b > 0.0 { a / b } else { 1.0 };
        Self {
            e: r(of.e, base.e),
            g: r(of.shear_modulus(), base.shear_modulus()),
            mass: r(of.unit_mass, base.unit_mass),
            weight: r(of.unit_weight, base.unit_weight),
        }
    }
}

/// A section built in the Section Designer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DesignedSection {
    pub parts: Vec<DesignPart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rebars: Vec<RebarPoint>,
    /// Material of the bars (`None`: E = 200 GPa steel against the section's E).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebar_material: Option<MaterialId>,
    /// Include the bars in the properties (transformed section).
    #[serde(default, skip_serializing_if = "is_false")]
    pub rebar_in_properties: bool,
    /// The properties, computed by [`DesignedSection::compute`].
    #[serde(default)]
    pub computed: DesignedProperties,
}

/// A part ready for meshing: loops and ratios.
struct Solid {
    loops: Vec<Vec<[f64; 2]>>,
    opening: bool,
    ratios: MaterialRatios,
}

/// Exact integrals of the solid triangles (E-, mass- and weight-weighted).
#[derive(Debug, Clone, Copy, Default)]
struct Moments {
    a: f64,
    sy: f64,
    sz: f64,
    yy: f64,
    zz: f64,
    yz: f64,
    mass: f64,
    weight: f64,
}

impl Moments {
    fn add_triangle(&mut self, p: [[f64; 2]; 3], r: &MaterialRatios) {
        let [p1, p2, p3] = p;
        let a = 0.5 * mesh::orient(p1, p2, p3);
        let (y, z) = ([p1[0], p2[0], p3[0]], [p1[1], p2[1], p3[1]]);
        let n = r.e;
        self.a += n * a;
        self.sy += n * a * (y[0] + y[1] + y[2]) / 3.0;
        self.sz += n * a * (z[0] + z[1] + z[2]) / 3.0;
        let sq = |u: [f64; 3]| u[0] * u[0] + u[1] * u[1] + u[2] * u[2] + u[0] * u[1] + u[1] * u[2] + u[2] * u[0];
        self.yy += n * a / 6.0 * sq(y);
        self.zz += n * a / 6.0 * sq(z);
        self.yz += n * a / 12.0
            * (2.0 * (y[0] * z[0] + y[1] * z[1] + y[2] * z[2]) + y[0] * z[1] + y[1] * z[0] + y[0] * z[2] + y[2] * z[0] + y[1] * z[2] + y[2] * z[1]);
        self.mass += r.mass * a;
        self.weight += r.weight * a;
    }

    fn add_point(&mut self, p: [f64; 2], area: f64, n: f64, mass: f64, weight: f64) {
        self.a += n * area;
        self.sy += n * area * p[0];
        self.sz += n * area * p[1];
        self.yy += n * area * p[0] * p[0];
        self.zz += n * area * p[1] * p[1];
        self.yz += n * area * p[0] * p[1];
        self.mass += mass * area;
        self.weight += weight * area;
    }

    fn centroid(&self) -> [f64; 2] {
        [self.sy / self.a, self.sz / self.a]
    }

    /// (Iy, Iz, Iyz) about the centroid.
    fn central(&self) -> (f64, f64, f64) {
        let c = self.centroid();
        (self.yy - self.a * c[0] * c[0], self.zz - self.a * c[1] * c[1], self.yz - self.a * c[0] * c[1])
    }
}

/// Area and ∫ s dA (s = p·`dir`) of the part of a triangle with s ≤ `c`.
fn below(tri: [[f64; 2]; 3], dir: [f64; 2], c: f64) -> (f64, f64) {
    let s = |p: [f64; 2]| p[0] * dir[0] + p[1] * dir[1];
    let mut poly: Vec<[f64; 2]> = Vec::with_capacity(4);
    for k in 0..3 {
        let (p, q) = (tri[k], tri[(k + 1) % 3]);
        let (sp, sq) = (s(p) - c, s(q) - c);
        if sp <= 0.0 {
            poly.push(p);
        }
        if (sp < 0.0 && sq > 0.0) || (sp > 0.0 && sq < 0.0) {
            let t = sp / (sp - sq);
            poly.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    if poly.len() < 3 {
        return (0.0, 0.0);
    }
    let (area, centroid) = crate::polygon::area_centroid(&poly);
    (area, area * s(centroid))
}

/// Plastic modulus for bending with stress varying along `dir` (unit):
/// the equal-area line s = c and Σ n·∫|s − c| dA. Returns (Z, c).
fn plastic(tris: &[([[f64; 2]; 3], f64)], points: &[([f64; 2], f64)], dir: [f64; 2]) -> (f64, f64) {
    let s = |p: [f64; 2]| p[0] * dir[0] + p[1] * dir[1];
    let total: f64 = tris.iter().map(|(t, n)| n * 0.5 * mesh::orient(t[0], t[1], t[2])).sum::<f64>() + points.iter().map(|(_, a)| a).sum::<f64>();
    let first_total: f64 = tris
        .iter()
        .map(|(t, n)| n * 0.5 * mesh::orient(t[0], t[1], t[2]) * (s(t[0]) + s(t[1]) + s(t[2])) / 3.0)
        .sum::<f64>()
        + points.iter().map(|(p, a)| a * s(*p)).sum::<f64>();
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for (t, _) in tris {
        for p in t {
            lo = lo.min(s(*p));
            hi = hi.max(s(*p));
        }
    }
    for (p, _) in points {
        lo = lo.min(s(*p));
        hi = hi.max(s(*p));
    }
    let part_below = |c: f64| -> (f64, f64) {
        let mut a = 0.0;
        let mut m = 0.0;
        for (t, n) in tris {
            let (ta, tm) = below(*t, dir, c);
            a += n * ta;
            m += n * tm;
        }
        for (p, pa) in points {
            if s(*p) <= c {
                a += pa;
                m += pa * s(*p);
            }
        }
        (a, m)
    };
    let (mut a, mut b) = (lo, hi);
    for _ in 0..100 {
        let mid = 0.5 * (a + b);
        if part_below(mid).0 < 0.5 * total {
            a = mid;
        } else {
            b = mid;
        }
    }
    let c = 0.5 * (a + b);
    let (ab, mb) = part_below(c);
    let (aa, ma) = (total - ab, first_total - mb);
    ((c * ab - mb) + (ma - c * aa), c)
}

impl DesignedSection {
    /// A section of one standard shape at the origin.
    pub fn from_shape(shape: SectionShape) -> Self {
        Self { parts: vec![DesignPart::shape(shape, Placement::default())], ..Self::default() }
    }

    pub fn solid_parts(&self) -> impl Iterator<Item = &DesignPart> {
        self.parts.iter().filter(|p| !p.opening)
    }

    /// The geometry is usable (computed properties aside).
    pub fn validate_geometry(&self) -> Result<(), String> {
        if self.solid_parts().next().is_none() {
            return Err("the section has no solid part".into());
        }
        let finite = |p: &[f64; 2]| p[0].is_finite() && p[1].is_finite();
        for (k, part) in self.parts.iter().enumerate() {
            let name = if part.name.is_empty() { format!("part {}", k + 1) } else { format!("part '{}'", part.name) };
            match &part.geometry {
                PartGeometry::Polygon { points, holes } => {
                    for l in std::iter::once(points).chain(holes) {
                        if l.len() < 3 || !l.iter().all(finite) {
                            return Err(format!("{name}: a polygon needs at least three points"));
                        }
                        let (lo, hi) = bounds(l);
                        let tol = 1e-9 * (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
                        if super::SectionProfile::loop_area(l).abs() <= tol * tol || !crate::polygon::is_simple(l, tol) {
                            return Err(format!("{name}: the polygon crosses itself or has no area"));
                        }
                    }
                }
                PartGeometry::Shape { shape, placement } => {
                    if matches!(shape, SectionShape::General(_) | SectionShape::Designed(_)) {
                        return Err(format!("{name}: General and Section Designer sections cannot be parts"));
                    }
                    shape.validate().map_err(|e| format!("{name}: {e}"))?;
                    if !finite(&placement.offset) || !placement.rotation.is_finite() {
                        return Err(format!("{name}: the placement must be finite"));
                    }
                }
            }
        }
        for (k, b) in self.rebars.iter().enumerate() {
            if !(b.diameter > 0.0 && b.diameter.is_finite()) || !finite(&b.position) {
                return Err(format!("bar {}: the diameter must be positive", k + 1));
            }
        }
        Ok(())
    }

    /// The geometry and the computed properties.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_geometry()?;
        let p = &self.computed;
        if !(p.area > 0.0 && p.i33 > 0.0 && p.i22 > 0.0 && p.torsion > 0.0) {
            return Err("the section's properties are not computed yet (Calculate in the Section Designer)".into());
        }
        Ok(())
    }

    /// Every loop of the section for drawing, in section coordinates: each
    /// counter-clockwise outer loop is followed by its clockwise holes (its
    /// part's holes and the openings inside it).
    pub fn loops(&self, segments: usize) -> Vec<Vec<[f64; 2]>> {
        let openings: Vec<Vec<[f64; 2]>> = self
            .parts
            .iter()
            .filter(|p| p.opening)
            .flat_map(|p| p.loops(segments))
            .filter(|l| super::SectionProfile::loop_area(l) > 0.0)
            .map(|l| oriented(l, false))
            .collect();
        let mut out = Vec::new();
        for part in self.solid_parts() {
            let loops = part.loops(segments);
            let (outers, holes): (Vec<_>, Vec<_>) = loops.into_iter().partition(|l| super::SectionProfile::loop_area(l) > 0.0);
            for o in outers {
                let mine = |h: &Vec<[f64; 2]>| h.first().is_some_and(|&p| crate::polygon::inside(p, &o));
                let own: Vec<Vec<[f64; 2]>> = holes.iter().filter(|h| mine(h)).cloned().chain(openings.iter().filter(|h| mine(h)).cloned()).collect();
                out.push(o);
                out.extend(own);
            }
        }
        out
    }

    /// Overall bounds `(lo, hi)` of the solid parts and bars, section coordinates.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut pts: Vec<[f64; 2]> = self.solid_parts().flat_map(|p| p.loops(48)).flatten().collect();
        for b in &self.rebars {
            let r = b.diameter / 2.0;
            pts.push([b.position[0] - r, b.position[1] - r]);
            pts.push([b.position[0] + r, b.position[1] + r]);
        }
        bounds(&pts)
    }

    /// The standard shape this section is, when it is one shape placed
    /// without rotation or mirror in the section's material, with no
    /// openings or bars (design codes then treat it as that shape).
    pub fn as_standard_shape(&self) -> Option<SectionShape> {
        match self.parts.as_slice() {
            [DesignPart { geometry: PartGeometry::Shape { shape, placement }, opening: false, material: None, .. }]
                if self.rebars.is_empty() && placement.rotation == 0.0 && !placement.mirror =>
            {
                Some(shape.clone())
            }
            _ => None,
        }
    }

    fn solids(&self, ratios: &dyn Fn(Option<MaterialId>) -> MaterialRatios) -> Vec<Solid> {
        self.parts
            .iter()
            .map(|p| Solid {
                loops: p.loops(PROPERTY_SEGMENTS),
                opening: p.opening,
                ratios: if p.opening { MaterialRatios::ONE } else { ratios(p.material) },
            })
            .collect()
    }

    /// Computes the properties: the exact integrals, and with `torsion` the
    /// finite element quantities (J, shear centre, Cw, shear areas).
    /// `ratios` gives each part material's ratios to the section's (called
    /// with `None` for the section's own material); `rebar` those of the bars.
    pub fn compute(
        &mut self,
        ratios: &dyn Fn(Option<MaterialId>) -> MaterialRatios,
        rebar: MaterialRatios,
        torsion: bool,
    ) -> Result<(), String> {
        self.validate_geometry()?;
        let solids = self.solids(ratios);
        let all: Vec<[f64; 2]> = solids.iter().flat_map(|s| s.loops.iter().flatten().copied()).collect();
        let (lo, hi) = bounds(&all);
        let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        if !(scale > 0.0 && scale.is_finite()) {
            return Err("the section has no extent".into());
        }
        let origin = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
        let norm = |p: [f64; 2]| [(p[0] - origin[0]) / scale, (p[1] - origin[1]) / scale];
        let regions: Vec<mesh::Region> =
            solids.iter().map(|s| mesh::Region { loops: s.loops.iter().map(|l| l.iter().map(|&p| norm(p)).collect()).collect(), opening: s.opening }).collect();
        let coarse = mesh::mesh(&regions, None)?;

        // Exact integrals (normalised coordinates).
        let mut m = Moments::default();
        let mut tris: Vec<([[f64; 2]; 3], f64)> = Vec::with_capacity(coarse.triangles.len());
        for (t, &[a, b, c]) in coarse.triangles.iter().enumerate() {
            let r = &solids[coarse.part[t]].ratios;
            let p = [coarse.points[a], coarse.points[b], coarse.points[c]];
            m.add_triangle(p, r);
            tris.push((p, r.e));
        }
        let mut bars: Vec<([f64; 2], f64)> = Vec::new();
        if self.rebar_in_properties {
            for b in &self.rebars {
                let p = norm(b.position);
                // The part the bar sits in (the last solid one containing it).
                let host = (0..regions.len()).rev().find(|&k| !regions[k].opening && regions[k].contains(p)).map(|k| solids[k].ratios);
                let host = host.unwrap_or(MaterialRatios { e: 0.0, g: 0.0, mass: 0.0, weight: 0.0 });
                let a = b.area() / (scale * scale);
                m.add_point(p, a, rebar.e - host.e, rebar.mass - host.mass, rebar.weight - host.weight);
                bars.push((p, (rebar.e - host.e) * a));
            }
        }
        if !(m.a > 0.0) {
            return Err("the section has no stiffness (zero transformed area)".into());
        }
        let c = m.centroid();
        let (iy, iz, iyz) = m.central();
        let tol = 1e-9 * (iy + iz);
        let iyz = if iyz.abs() <= tol { 0.0 } else { iyz };
        // Principal axes: 2' within 45° of local 2.
        let alpha = if iyz == 0.0 {
            0.0
        } else if (iy - iz).abs() <= tol {
            iyz.signum() * PI / 4.0
        } else {
            0.5 * (2.0 * iyz / (iy - iz)).atan()
        };
        let (sa, ca) = alpha.sin_cos();
        let i33p = ca * ca * iy + 2.0 * sa * ca * iyz + sa * sa * iz;
        let i22p = sa * sa * iy - 2.0 * sa * ca * iyz + ca * ca * iz;
        // Extreme fibres of the solid parts.
        let rel = |p: [f64; 2]| [p[0] - c[0], p[1] - c[1]];
        let mut ext = [0.0f64; 4];
        for p in &coarse.points {
            let q = rel(*p);
            let (yp, zp) = (ca * q[0] + sa * q[1], -sa * q[0] + ca * q[1]);
            ext[0] = ext[0].max(q[0].abs());
            ext[1] = ext[1].max(q[1].abs());
            ext[2] = ext[2].max(yp.abs());
            ext[3] = ext[3].max(zp.abs());
        }
        let modulus = |i: f64, e: f64| if e > 0.0 { i / e } else { 0.0 };
        let (z33, pna_y) = plastic(&tris, &bars, [1.0, 0.0]);
        let (z22, pna_z) = plastic(&tris, &bars, [0.0, 1.0]);
        let (z33p, _) = plastic(&tris, &bars, [ca, sa]);
        let (z22p, _) = plastic(&tris, &bars, [-sa, ca]);
        let (l2, l3, l4) = (scale * scale, scale.powi(3), scale.powi(4));
        let mut out = DesignedProperties {
            area: m.a * l2,
            centroid: [origin[0] + c[0] * scale, origin[1] + c[1] * scale],
            i33: iy * l4,
            i22: iz * l4,
            i23: iyz * l4,
            principal_angle: alpha.to_degrees(),
            i33_principal: i33p * l4,
            i22_principal: i22p * l4,
            s33: modulus(iy, ext[0]) * l3,
            s22: modulus(iz, ext[1]) * l3,
            z33: z33 * l3,
            z22: z22 * l3,
            s33_principal: modulus(i33p, ext[2]) * l3,
            s22_principal: modulus(i22p, ext[3]) * l3,
            z33_principal: z33p * l3,
            z22_principal: z22p * l3,
            mass_area: m.mass * l2,
            weight_area: m.weight * l2,
            pna: [(pna_y - c[0]) * scale, (pna_z - c[1]) * scale],
            ratios: solids.iter().map(|s| s.ratios.e).collect(),
            ..DesignedProperties::default()
        };
        if torsion {
            let fe = torsion_fe(&regions, &solids)?;
            let (r, summary) = fe;
            out.torsion = r.torsion * l4;
            out.warping = r.warping * scale.powi(6);
            out.shear_centre = [(r.shear_centre[0] + r.centroid[0] - c[0]) * scale, (r.shear_centre[1] + r.centroid[1] - c[1]) * scale];
            out.as2 = r.shear_area[0] * l2;
            out.as3 = r.shear_area[1] * l2;
            out.fe = Some(summary);
        }
        self.computed = out;
        Ok(())
    }

    /// Convergence study of the torsion constant: J (m⁴) on the starting
    /// mesh and after each of `refinements` uniform refinements, with the
    /// number of six-node elements (single material).
    pub fn torsion_convergence(&self, refinements: usize) -> Result<Vec<(usize, f64)>, String> {
        self.validate_geometry()?;
        let solids = self.solids(&|_| MaterialRatios::ONE);
        let all: Vec<[f64; 2]> = solids.iter().flat_map(|s| s.loops.iter().flatten().copied()).collect();
        let (lo, hi) = bounds(&all);
        let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        let norm = |p: [f64; 2]| [(p[0] - lo[0]) / scale, (p[1] - lo[1]) / scale];
        let regions: Vec<mesh::Region> =
            solids.iter().map(|s| mesh::Region { loops: s.loops.iter().map(|l| l.iter().map(|&p| norm(p)).collect()).collect(), opening: s.opening }).collect();
        let mut run = FeRun::new(&regions, &solids)?;
        let mut out = Vec::new();
        for level in 0..=refinements {
            if level > 0 {
                run.refine();
            }
            let (r, elements) = run.solve();
            out.push((elements, r.torsion * scale.powi(4)));
        }
        Ok(out)
    }

    /// The properties the analysis uses.
    pub fn section_properties(&self) -> SectionProperties {
        self.computed.section_properties()
    }
}

/// Finite element results about the mesh's own elastic centroid (`centroid`,
/// normalised coordinates; bars are not part of the finite element model).
struct FeAbout {
    torsion: f64,
    warping: f64,
    shear_centre: [f64; 2],
    shear_area: [f64; 2],
    centroid: [f64; 2],
    nodes: usize,
}

/// Mesh size for the finite elements (normalised coordinates): about the
/// mean wall thickness 2A/perimeter, between 1/200 and 1/20 of the extent
/// and coarse enough for at most a few thousand triangles before refining.
fn element_size(regions: &[mesh::Region]) -> f64 {
    let mut area = 0.0;
    let mut perimeter = 0.0;
    for r in regions.iter().filter(|r| !r.opening) {
        for l in &r.loops {
            area += super::SectionProfile::loop_area(l);
            let n = l.len();
            perimeter += (0..n).map(|k| (l[(k + 1) % n][0] - l[k][0]).hypot(l[(k + 1) % n][1] - l[k][1])).sum::<f64>();
        }
    }
    let t = if perimeter > 0.0 { 2.0 * area.abs() / perimeter } else { 0.05 };
    let floor = (area.abs() / (0.433 * 4000.0)).sqrt();
    t.clamp(0.005, 0.05).max(floor)
}

/// The finite element model on nested meshes: the current (finest) mesh
/// about the elastic centroid of the finite element model, its multigrid
/// solver and the per-triangle modulus ratios.
struct FeRun<'a> {
    solids: &'a [Solid],
    mesh: mesh::Mesh,
    centroid: [f64; 2],
    inertia: fe::Inertia,
    mg: fe::Multigrid,
}

impl<'a> FeRun<'a> {
    fn new(regions: &[mesh::Region], solids: &'a [Solid]) -> Result<Self, String> {
        let m = mesh::mesh(regions, Some(element_size(regions)))?;
        let mut mo = Moments::default();
        for (t, &[a, b, c]) in m.triangles.iter().enumerate() {
            mo.add_triangle([m.points[a], m.points[b], m.points[c]], &solids[m.part[t]].ratios);
        }
        let c = mo.centroid();
        let (iy, iz, iyz) = mo.central();
        let mesh = mesh::Mesh { points: m.points.iter().map(|p| [p[0] - c[0], p[1] - c[1]]).collect(), triangles: m.triangles, part: m.part };
        let n_g = Self::ratios(&mesh, solids, |r| r.g);
        let mg = fe::Multigrid::new(&mesh, &n_g);
        Ok(Self { solids, mesh, centroid: c, inertia: fe::Inertia { iy, iz, iyz }, mg })
    }

    fn ratios(mesh: &mesh::Mesh, solids: &[Solid], f: impl Fn(&MaterialRatios) -> f64) -> Vec<f64> {
        mesh.part.iter().map(|&k| f(&solids[k].ratios)).collect()
    }

    /// Solves on the current mesh.
    fn solve(&self) -> (FeAbout, usize) {
        let n_e = Self::ratios(&self.mesh, self.solids, |r| r.e);
        let n_g = Self::ratios(&self.mesh, self.solids, |r| r.g);
        let r = fe::solve(&self.mg, &self.mesh, &n_e, &n_g, self.inertia);
        (
            FeAbout { torsion: r.torsion, warping: r.warping, shear_centre: r.shear_centre, shear_area: r.shear_area, centroid: self.centroid, nodes: r.nodes },
            r.elements,
        )
    }

    /// Refines the mesh uniformly (a new multigrid level).
    fn refine(&mut self) {
        self.mesh = self.mesh.refined();
        let n_g = Self::ratios(&self.mesh, self.solids, |r| r.g);
        self.mg.push(&self.mesh, &n_g);
    }
}

fn torsion_fe(regions: &[mesh::Region], solids: &[Solid]) -> Result<(FeAbout, FeSummary), String> {
    let mut run = FeRun::new(regions, solids)?;
    let mut prev: Option<FeAbout> = None;
    let mut refinements = 0;
    let mut change = f64::NAN;
    loop {
        let (about, elements) = run.solve();
        if let Some(p) = &prev {
            change = ((about.torsion - p.torsion) / about.torsion).abs();
        }
        let summary = FeSummary { elements, nodes: about.nodes, refinements, j_change: if change.is_finite() { change } else { 0.0 } };
        if !(about.torsion > 0.0) {
            return Err("the torsion constant could not be computed".into());
        }
        let done = change < J_TOLERANCE || refinements >= MAX_REFINEMENTS || 4 * run.mesh.triangles.len() > 160_000;
        if done {
            return Ok((about, summary));
        }
        prev = Some(about);
        run.refine();
        refinements += 1;
    }
}

fn bounds(points: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if lo[0].is_finite() { (lo, hi) } else { ([0.0; 2], [0.0; 2]) }
}

impl crate::model::Model {
    /// Material ratios of `part` (`None`: the section's material) to the
    /// section material `base`.
    pub fn material_ratios(&self, base: MaterialId, part: Option<MaterialId>) -> MaterialRatios {
        match (self.materials.get(base), part.and_then(|p| self.materials.get(p))) {
            (Some(b), Some(p)) => MaterialRatios::between(p, b),
            _ => MaterialRatios::ONE,
        }
    }

    /// Ratios of reinforcing bars of `rebar` (`None`: 200 GPa steel) to `base`.
    pub fn rebar_ratios(&self, base: MaterialId, rebar: Option<MaterialId>) -> MaterialRatios {
        match (self.materials.get(base), rebar.and_then(|r| self.materials.get(r))) {
            (Some(b), Some(r)) => MaterialRatios::between(r, b),
            (Some(b), None) => {
                let steel = super::Material::steel("rebar", 0.0, 0.0);
                MaterialRatios::between(&steel, b)
            }
            _ => MaterialRatios::ONE,
        }
    }

    /// Computes the properties of a designed section with this model's
    /// materials (`material`: the section's material).
    pub fn compute_designed(&self, material: MaterialId, d: &mut DesignedSection, torsion: bool) -> Result<(), String> {
        let rebar = self.rebar_ratios(material, d.rebar_material);
        d.compute(&|m| self.material_ratios(material, m), rebar, torsion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_part(y0: f64, z0: f64, y1: f64, z1: f64) -> DesignPart {
        DesignPart::polygon(vec![[y0, z0], [y1, z0], [y1, z1], [y0, z1]])
    }

    fn one(_: Option<MaterialId>) -> MaterialRatios {
        MaterialRatios::ONE
    }

    #[test]
    fn rectangle_from_a_polygon() {
        let mut d = DesignedSection { parts: vec![rect_part(0.0, 0.0, 0.4, 0.2)], ..Default::default() };
        d.compute(&one, MaterialRatios::ONE, true).unwrap();
        let p = &d.computed;
        let (h, b) = (0.4f64, 0.2f64);
        assert!((p.area - h * b).abs() < 1e-15);
        assert!((p.i33 - b * h.powi(3) / 12.0).abs() < 1e-14 * p.i33.max(1.0));
        assert!(((p.i33 - b * h.powi(3) / 12.0) / p.i33).abs() < 1e-12);
        assert!(((p.i22 - h * b.powi(3) / 12.0) / p.i22).abs() < 1e-12);
        assert_eq!(p.i23, 0.0);
        assert!(((p.z33 - b * h * h / 4.0) / p.z33).abs() < 1e-9);
        assert!(((p.s33 - b * h * h / 6.0) / p.s33).abs() < 1e-12);
        assert!((p.centroid[0] - 0.2).abs() < 1e-15 && (p.centroid[1] - 0.1).abs() < 1e-15);
        // J of a 2:1 rectangle: β = 0.229 (Timoshenko & Goodier Table 6:
        // k1 = 0.229 for b/a = 2), J = β·h·b³.
        let j = 0.2287 * h * b.powi(3);
        assert!(((p.torsion - j) / j).abs() < 2e-3, "J = {} vs {}", p.torsion, j);
        // Shear areas with ν = 0: 5/6 A.
        assert!(((p.as2 - 5.0 / 6.0 * h * b) / p.as2).abs() < 2e-3, "{}", p.as2 / (h * b));
        assert!(((p.as3 - 5.0 / 6.0 * h * b) / p.as3).abs() < 2e-3, "{}", p.as3 / (h * b));
        assert!(p.shear_centre[0].abs() < 1e-6 && p.shear_centre[1].abs() < 1e-6);
    }
}
