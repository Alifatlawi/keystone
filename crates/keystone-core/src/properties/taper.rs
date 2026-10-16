//! Non-prismatic (tapered) frame sections.
//!
//! A tapered section is a [`FrameSection`](super::FrameSection) with a
//! [`Taper`]: segments along the member, each going from a start shape to an
//! end shape (SAP2000's non-prismatic section, RFEM's tapered member with
//! internal sections). The first segment starts with the section's own
//! `shape`; every later one starts with the previous segment's end unless it
//! gives a `start` of its own (a step).
//!
//! Segment lengths are SAP2000's: *variable* (relative) lengths share what
//! the *absolute* lengths leave of the member, in proportion to their values;
//! if the absolute lengths alone exceed the member they are scaled to fit and
//! the variable segments get no length ([`TaperLayout::squeezed`]); if every
//! segment is absolute and they fall short, the rest of the member keeps the
//! last end shape. As in SAP2000 the segments are laid out along the clear
//! length (the member less its end offsets); inside an end offset the
//! section keeps the shape of that end.
//!
//! Along a segment the properties follow its [`TaperVariation`]:
//! - [`TaperVariation::Dimensions`] (RFEM 6): both shapes are the same kind,
//!   every dimension varies linearly, and the properties at a point are those
//!   of the shape there, computed exactly (I of an I-beam with varying depth,
//!   fillets included). The default, and the more accurate choice.
//! - [`TaperVariation::Properties`] (SAP2000): A, the shear areas, J, the
//!   section moduli (and so mass and weight) vary linearly; for I33 and I22
//!   the first, second or third root varies linearly (linear, parabolic,
//!   cubic). Works for any pair of shapes.

use super::section::{SectionProperties, SectionShape};
use serde::{Deserialize, Serialize};

/// How I33 or I22 varies along a segment in [`TaperVariation::Properties`]:
/// I^(1/n) varies linearly (SAP2000's EI variation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InertiaVariation {
    /// I linear (n = 1): e.g. a flange width varying, or a constant-depth
    /// section whose flanges thicken.
    #[default]
    Linear,
    /// √I linear (n = 2): about right for an I-beam whose depth varies.
    Parabolic,
    /// ∛I linear (n = 3): a solid rectangle whose depth varies.
    Cubic,
}

impl InertiaVariation {
    pub const ALL: [Self; 3] = [Self::Linear, Self::Parabolic, Self::Cubic];

    pub fn exponent(self) -> i32 {
        match self {
            Self::Linear => 1,
            Self::Parabolic => 2,
            Self::Cubic => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Parabolic => "Parabolic",
            Self::Cubic => "Cubic",
        }
    }

    /// I at fraction `t` between `a` and `b`.
    pub fn interpolate(self, a: f64, b: f64, t: f64) -> f64 {
        match self {
            Self::Linear => a + (b - a) * t,
            Self::Parabolic => {
                let r = a.max(0.0).sqrt() + (b.max(0.0).sqrt() - a.max(0.0).sqrt()) * t;
                r * r
            }
            Self::Cubic => {
                let r = a.cbrt() + (b.cbrt() - a.cbrt()) * t;
                r * r * r
            }
        }
    }
}

/// How the properties vary along a segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TaperVariation {
    /// Dimensions interpolated linearly, properties computed exactly at
    /// each point (both shapes must be the same kind).
    #[default]
    Dimensions,
    /// SAP2000's rule: A, As2, As3, J, S, Z linear; I33 and I22 as given.
    Properties { i33: InertiaVariation, i22: InertiaVariation },
}

impl TaperVariation {
    pub fn label(&self) -> String {
        match self {
            Self::Dimensions => "Dimensions (exact properties)".into(),
            Self::Properties { i33, i22 } => format!("Properties: I33 {}, I22 {}", i33.label().to_lowercase(), i22.label().to_lowercase()),
        }
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// One segment of a tapered section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaperSegment {
    /// The shape at the segment's start; `None`: the previous segment's end
    /// (the section's shape for the first segment, which cannot have one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<SectionShape>,
    /// The shape at the segment's end.
    pub end: SectionShape,
    /// Relative weight (variable length) or metres (`absolute`).
    pub length: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub absolute: bool,
    #[serde(default)]
    pub variation: TaperVariation,
}

impl TaperSegment {
    /// A segment of variable length 1 to `end` with the default variation.
    pub fn to(end: SectionShape) -> Self {
        Self { start: None, end, length: 1.0, absolute: false, variation: TaperVariation::Dimensions }
    }
}

/// The segments of a tapered section, from joint i to joint j.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Taper {
    pub segments: Vec<TaperSegment>,
}

impl Taper {
    /// A single segment from the section's shape to `end` over the whole member.
    pub fn linear(end: SectionShape) -> Self {
        Self { segments: vec![TaperSegment::to(end)] }
    }

    /// The start shape of every segment, given the section's shape.
    pub fn starts<'a>(&'a self, shape: &'a SectionShape) -> Vec<&'a SectionShape> {
        let mut prev = shape;
        self.segments
            .iter()
            .map(|s| {
                let start = s.start.as_ref().unwrap_or(prev);
                prev = &s.end;
                start
            })
            .collect()
    }

    /// The shape at joint j.
    pub fn end_shape<'a>(&'a self, shape: &'a SectionShape) -> &'a SectionShape {
        self.segments.last().map_or(shape, |s| &s.end)
    }

    /// Checks the segments (`shape` is the section's own, the first start).
    pub fn validate(&self, shape: &SectionShape) -> Result<(), String> {
        let designed = |s: &SectionShape| matches!(s, SectionShape::Designed(_));
        if designed(shape) || self.segments.iter().any(|s| designed(&s.end) || s.start.as_ref().is_some_and(designed)) {
            return Err("Section Designer sections cannot be tapered".into());
        }
        if self.segments.is_empty() {
            return Err("a tapered section needs at least one segment".into());
        }
        if self.segments[0].start.is_some() {
            return Err("the first segment starts with the section's shape".into());
        }
        let starts = self.starts(shape);
        let mut any_length = false;
        for (k, (s, start)) in self.segments.iter().zip(starts).enumerate() {
            let n = k + 1;
            if !(s.length.is_finite() && s.length >= 0.0) {
                return Err(format!("segment {n}: the length must be zero or positive"));
            }
            any_length |= s.length > 0.0;
            if let Some(st) = &s.start {
                st.validate().map_err(|e| format!("segment {n}, start: {e}"))?;
            }
            s.end.validate().map_err(|e| format!("segment {n}, end: {e}"))?;
            if s.variation == TaperVariation::Dimensions && interpolate_shape(start, &s.end, 0.5).is_none() {
                return Err(format!(
                    "segment {n}: the start ({}) and end ({}) are different kinds of shape, so their dimensions cannot be \
                     interpolated; choose \"Properties\" (SAP2000 rule) as the variation",
                    start.kind_label(),
                    s.end.kind_label()
                ));
            }
        }
        if !any_length {
            return Err("the segment lengths are all zero".into());
        }
        Ok(())
    }

    /// The segments laid out along a member of length `length`.
    pub fn layout(&self, shape: &SectionShape, length: f64) -> TaperLayout {
        let length = length.max(0.0);
        let starts = self.starts(shape);
        let absolute: f64 = self.segments.iter().filter(|s| s.absolute).map(|s| s.length.max(0.0)).sum();
        let variable: f64 = self.segments.iter().filter(|s| !s.absolute).map(|s| s.length.max(0.0)).sum();
        let squeezed = absolute > length * (1.0 + 1e-9);
        let abs_scale = if squeezed { length / absolute } else { 1.0 };
        let rest = (length - absolute).max(0.0);
        let var_scale = if variable > 0.0 { rest / variable } else { 0.0 };
        let mut x = 0.0;
        let mut pieces = Vec::with_capacity(self.segments.len() + 1);
        for (s, start) in self.segments.iter().zip(starts) {
            let l = s.length.max(0.0) * if s.absolute { abs_scale } else { var_scale };
            let x1 = (x + l).min(length);
            pieces.push(LaidSegment::new(x, x1, start.clone(), s.end.clone(), s.variation));
            x = x1;
        }
        if x < length * (1.0 - 1e-12) {
            // Absolute segments only, shorter than the member: the rest is
            // prismatic with the last end shape.
            let end = self.end_shape(shape).clone();
            pieces.push(LaidSegment::new(x, length, end.clone(), end, TaperVariation::Dimensions));
        }
        // The last segment reaches the end exactly.
        if let Some(last) = pieces.iter_mut().rev().find(|p| p.x1 > p.x0) {
            last.x1 = length;
        }
        pieces.retain(|p| p.x1 > p.x0);
        TaperLayout { length, pieces, squeezed }
    }
}

/// A segment at its place along a member.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidSegment {
    pub x0: f64,
    pub x1: f64,
    pub start: SectionShape,
    pub end: SectionShape,
    pub variation: TaperVariation,
    start_props: SectionProperties,
    end_props: SectionProperties,
    /// Both shapes alike: the variation is no variation at all.
    prismatic: bool,
}

impl LaidSegment {
    fn new(x0: f64, x1: f64, start: SectionShape, end: SectionShape, variation: TaperVariation) -> Self {
        let (start_props, end_props) = (start.properties(), end.properties());
        let prismatic = start == end;
        Self { x0, x1, start, end, variation, start_props, end_props, prismatic }
    }

    fn fraction(&self, x: f64) -> f64 {
        if self.x1 > self.x0 { ((x - self.x0) / (self.x1 - self.x0)).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// Properties at fraction `t` of the segment.
    pub fn properties_at(&self, t: f64) -> SectionProperties {
        if self.prismatic {
            return self.start_props;
        }
        match self.variation {
            TaperVariation::Dimensions => match interpolate_shape(&self.start, &self.end, t) {
                Some(s) => s.properties(),
                // Validation refuses this; fall back on linear properties.
                None => interpolate_properties(&self.start_props, &self.end_props, t, InertiaVariation::Linear, InertiaVariation::Linear),
            },
            TaperVariation::Properties { i33, i22 } => interpolate_properties(&self.start_props, &self.end_props, t, i33, i22),
        }
    }

    /// The shape at fraction `t` for drawing: interpolated when both ends
    /// are the same kind, otherwise the nearer end's shape.
    pub fn shape_at(&self, t: f64) -> SectionShape {
        if self.prismatic {
            return self.start.clone();
        }
        interpolate_shape(&self.start, &self.end, t).unwrap_or_else(|| if t < 0.5 { self.start.clone() } else { self.end.clone() })
    }

    /// Overall depth and width at fraction `t` (linear between the ends for
    /// different kinds).
    pub fn outline_at(&self, t: f64) -> (f64, f64) {
        match interpolate_shape(&self.start, &self.end, t) {
            Some(s) => s.outline(),
            None => {
                let (a, b) = (self.start.outline(), self.end.outline());
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            }
        }
    }

    /// True when the properties are the same all along.
    pub fn is_prismatic(&self) -> bool {
        self.prismatic
    }
}

/// A taper laid out along a member: where each segment lies.
#[derive(Debug, Clone, PartialEq)]
pub struct TaperLayout {
    pub length: f64,
    /// Segments with a length, in order from joint i.
    pub pieces: Vec<LaidSegment>,
    /// The absolute lengths exceeded the member and were scaled to fit
    /// (variable segments got no length).
    pub squeezed: bool,
}

impl TaperLayout {
    /// The segment at distance `x` from joint i and the fraction along it.
    /// At a boundary the later segment is taken (the earlier one at the end).
    pub fn locate(&self, x: f64) -> (&LaidSegment, f64) {
        let k = self.pieces.partition_point(|p| p.x1 <= x).min(self.pieces.len().saturating_sub(1));
        let p = &self.pieces[k];
        (p, p.fraction(x))
    }

    /// Section properties at distance `x` from joint i.
    pub fn properties_at(&self, x: f64) -> SectionProperties {
        if self.pieces.is_empty() {
            return SectionProperties::default();
        }
        let (p, t) = self.locate(x);
        p.properties_at(t)
    }

    /// The shape at `x` for drawing (see [`LaidSegment::shape_at`]).
    pub fn shape_at(&self, x: f64) -> Option<SectionShape> {
        (!self.pieces.is_empty()).then(|| {
            let (p, t) = self.locate(x);
            p.shape_at(t)
        })
    }

    /// Overall depth and width at `x`.
    pub fn outline_at(&self, x: f64) -> (f64, f64) {
        if self.pieces.is_empty() {
            return (0.0, 0.0);
        }
        let (p, t) = self.locate(x);
        p.outline_at(t)
    }

    /// Positions where the properties may change abruptly or their
    /// variation changes (segment ends), from 0 to the length.
    pub fn breaks(&self) -> Vec<f64> {
        let mut b = vec![0.0];
        b.extend(self.pieces.iter().map(|p| p.x1));
        b.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * self.length.max(1.0));
        b
    }

    /// ∫ A dx over the member (for masses and weights).
    pub fn area_integral(&self) -> f64 {
        self.pieces
            .iter()
            .map(|p| {
                let h = p.x1 - p.x0;
                // Simpson's rule: exact for A linear or quadratic in x.
                h / 6.0 * (p.properties_at(0.0).area + 4.0 * p.properties_at(0.5).area + p.properties_at(1.0).area)
            })
            .sum()
    }
}

/// Linear interpolation of the properties, I by the given variations.
fn interpolate_properties(a: &SectionProperties, b: &SectionProperties, t: f64, i33: InertiaVariation, i22: InertiaVariation) -> SectionProperties {
    let lin = |x: f64, y: f64| x + (y - x) * t;
    SectionProperties {
        area: lin(a.area, b.area),
        torsion: lin(a.torsion, b.torsion),
        i33: i33.interpolate(a.i33, b.i33, t),
        i22: i22.interpolate(a.i22, b.i22, t),
        as2: lin(a.as2, b.as2),
        as3: lin(a.as3, b.as3),
        s33: lin(a.s33, b.s33),
        s22: lin(a.s22, b.s22),
        z33: lin(a.z33, b.z33),
        z22: lin(a.z22, b.z22),
    }
}

/// The shape with every dimension interpolated linearly between `a` and `b`
/// at fraction `t`; `None` when they are different kinds. A general section
/// interpolates its properties linearly.
pub fn interpolate_shape(a: &SectionShape, b: &SectionShape, t: f64) -> Option<SectionShape> {
    use SectionShape as S;
    let l = |x: f64, y: f64| x + (y - x) * t;
    Some(match (a, b) {
        (S::Rectangle { depth: d0, width: w0 }, S::Rectangle { depth: d1, width: w1 }) => S::Rectangle { depth: l(*d0, *d1), width: l(*w0, *w1) },
        (S::Circle { diameter: d0 }, S::Circle { diameter: d1 }) => S::Circle { diameter: l(*d0, *d1) },
        (S::Pipe { diameter: d0, thickness: t0 }, S::Pipe { diameter: d1, thickness: t1 }) => {
            S::Pipe { diameter: l(*d0, *d1), thickness: l(*t0, *t1) }
        }
        (
            S::Tube { depth: d0, width: w0, flange_thickness: f0, web_thickness: e0, corner_radius: r0 },
            S::Tube { depth: d1, width: w1, flange_thickness: f1, web_thickness: e1, corner_radius: r1 },
        ) => S::Tube {
            depth: l(*d0, *d1),
            width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            corner_radius: l(*r0, *r1),
        },
        (
            S::ISection { depth: d0, flange_width: w0, flange_thickness: f0, web_thickness: e0, root_radius: r0 },
            S::ISection { depth: d1, flange_width: w1, flange_thickness: f1, web_thickness: e1, root_radius: r1 },
        ) => S::ISection {
            depth: l(*d0, *d1),
            flange_width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            root_radius: l(*r0, *r1),
        },
        (
            S::Channel { depth: d0, flange_width: w0, flange_thickness: f0, web_thickness: e0, root_radius: r0 },
            S::Channel { depth: d1, flange_width: w1, flange_thickness: f1, web_thickness: e1, root_radius: r1 },
        ) => S::Channel {
            depth: l(*d0, *d1),
            flange_width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            root_radius: l(*r0, *r1),
        },
        (
            S::Tee { depth: d0, flange_width: w0, flange_thickness: f0, web_thickness: e0, root_radius: r0 },
            S::Tee { depth: d1, flange_width: w1, flange_thickness: f1, web_thickness: e1, root_radius: r1 },
        ) => S::Tee {
            depth: l(*d0, *d1),
            flange_width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            root_radius: l(*r0, *r1),
        },
        (
            S::Angle { depth: d0, width: w0, flange_thickness: f0, web_thickness: e0, root_radius: r0 },
            S::Angle { depth: d1, width: w1, flange_thickness: f1, web_thickness: e1, root_radius: r1 },
        ) => S::Angle {
            depth: l(*d0, *d1),
            width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            root_radius: l(*r0, *r1),
        },
        (
            S::DoubleAngle { depth: d0, width: w0, flange_thickness: f0, web_thickness: e0, separation: s0, root_radius: r0 },
            S::DoubleAngle { depth: d1, width: w1, flange_thickness: f1, web_thickness: e1, separation: s1, root_radius: r1 },
        ) => S::DoubleAngle {
            depth: l(*d0, *d1),
            width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            separation: l(*s0, *s1),
            root_radius: l(*r0, *r1),
        },
        (
            S::AsymmetricI {
                depth: d0,
                top_flange_width: tw0,
                top_flange_thickness: tt0,
                bottom_flange_width: bw0,
                bottom_flange_thickness: bt0,
                web_thickness: e0,
            },
            S::AsymmetricI {
                depth: d1,
                top_flange_width: tw1,
                top_flange_thickness: tt1,
                bottom_flange_width: bw1,
                bottom_flange_thickness: bt1,
                web_thickness: e1,
            },
        ) => S::AsymmetricI {
            depth: l(*d0, *d1),
            top_flange_width: l(*tw0, *tw1),
            top_flange_thickness: l(*tt0, *tt1),
            bottom_flange_width: l(*bw0, *bw1),
            bottom_flange_thickness: l(*bt0, *bt1),
            web_thickness: l(*e0, *e1),
        },
        (
            S::DoubleChannel { depth: d0, flange_width: w0, flange_thickness: f0, web_thickness: e0, separation: s0, root_radius: r0 },
            S::DoubleChannel { depth: d1, flange_width: w1, flange_thickness: f1, web_thickness: e1, separation: s1, root_radius: r1 },
        ) => S::DoubleChannel {
            depth: l(*d0, *d1),
            flange_width: l(*w0, *w1),
            flange_thickness: l(*f0, *f1),
            web_thickness: l(*e0, *e1),
            separation: l(*s0, *s1),
            root_radius: l(*r0, *r1),
        },
        (S::General(p0), S::General(p1)) => {
            S::General(interpolate_properties(p0, p1, t, InertiaVariation::Linear, InertiaVariation::Linear))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(d: f64) -> SectionShape {
        SectionShape::Rectangle { depth: d, width: 0.3 }
    }

    fn i_beam(d: f64) -> SectionShape {
        SectionShape::ISection { depth: d, flange_width: 0.2, flange_thickness: 0.015, web_thickness: 0.01, root_radius: 0.0 }
    }

    #[test]
    fn variable_lengths_share_what_absolute_ones_leave() {
        let t = Taper {
            segments: vec![
                TaperSegment { length: 1.5, absolute: true, ..TaperSegment::to(rect(0.8)) },
                TaperSegment { length: 1.0, ..TaperSegment::to(rect(0.5)) },
                TaperSegment { length: 3.0, ..TaperSegment::to(rect(0.5)) },
            ],
        };
        let lay = t.layout(&rect(0.5), 9.5);
        let ends: Vec<f64> = lay.pieces.iter().map(|p| p.x1).collect();
        assert_eq!(ends, vec![1.5, 3.5, 9.5]);
        assert!(!lay.squeezed);
        assert_eq!(lay.breaks(), vec![0.0, 1.5, 3.5, 9.5]);
        // Absolute lengths beyond the member are scaled, variable ones vanish.
        let lay = t.layout(&rect(0.5), 1.0);
        assert!(lay.squeezed);
        assert_eq!(lay.pieces.len(), 1);
        assert_eq!(lay.pieces[0].x1, 1.0);
        // Absolute only and short: the rest keeps the last end shape.
        let t = Taper { segments: vec![TaperSegment { length: 2.0, absolute: true, ..TaperSegment::to(rect(0.8)) }] };
        let lay = t.layout(&rect(0.5), 5.0);
        assert_eq!(lay.pieces.len(), 2);
        assert_eq!(lay.properties_at(4.0), rect(0.8).properties());
    }

    #[test]
    fn dimensions_give_exact_properties_and_sap_rules_interpolate() {
        let t = Taper::linear(rect(1.0));
        let lay = t.layout(&rect(0.5), 4.0);
        let p = lay.properties_at(2.0);
        assert!((p.i33 - 0.3 * 0.75f64.powi(3) / 12.0).abs() < 1e-15);
        // SAP's cubic rule is exact for a rectangle of varying depth.
        let sap = Taper {
            segments: vec![TaperSegment {
                variation: TaperVariation::Properties { i33: InertiaVariation::Cubic, i22: InertiaVariation::Linear },
                ..TaperSegment::to(rect(1.0))
            }],
        };
        let q = sap.layout(&rect(0.5), 4.0).properties_at(1.0);
        let exact = rect(0.625).properties();
        assert!((q.i33 / exact.i33 - 1.0).abs() < 1e-12);
        assert!((q.i22 / exact.i22 - 1.0).abs() < 1e-12, "b·d linear → I22 linear");
        assert!((q.area / exact.area - 1.0).abs() < 1e-12);
        // Parabolic on an I-beam whose depth triples: 6 % above the exact
        // value at mid-length (the web's d³ part), which is why Dimensions
        // is the default.
        let ib = Taper {
            segments: vec![TaperSegment {
                variation: TaperVariation::Properties { i33: InertiaVariation::Parabolic, i22: InertiaVariation::Linear },
                ..TaperSegment::to(i_beam(0.9))
            }],
        };
        let q = ib.layout(&i_beam(0.3), 1.0).properties_at(0.5).i33;
        let exact = i_beam(0.6).properties().i33;
        assert!(q / exact > 1.05 && q / exact < 1.07, "{}", q / exact);
    }

    #[test]
    fn validation_names_the_problem() {
        let t = Taper::linear(i_beam(0.6));
        assert!(t.validate(&i_beam(0.3)).is_ok());
        let e = t.validate(&rect(0.3)).unwrap_err();
        assert!(e.contains("different kinds") && e.contains("Properties"), "{e}");
        let ok = Taper {
            segments: vec![TaperSegment { variation: TaperVariation::Properties { i33: InertiaVariation::Parabolic, i22: InertiaVariation::Linear }, ..TaperSegment::to(i_beam(0.6)) }],
        };
        assert!(ok.validate(&rect(0.3)).is_ok());
        let bad = Taper { segments: vec![TaperSegment { start: Some(rect(0.2)), ..TaperSegment::to(rect(0.4)) }] };
        assert!(bad.validate(&rect(0.3)).is_err());
        assert!(Taper { segments: vec![] }.validate(&rect(0.3)).is_err());
        let zero = Taper { segments: vec![TaperSegment { length: 0.0, ..TaperSegment::to(rect(0.4)) }] };
        assert!(zero.validate(&rect(0.3)).is_err());
    }

    /// A haunched rafter placed by its top flange: the centroid line runs
    /// from the deep end's centroid to the shallow end's, so the top flange
    /// stays on the joint line; the section's mass uses the mean area.
    #[test]
    fn top_flange_insertion_follows_the_taper() {
        use crate::model::{CardinalPoint, Model};
        let mut m = Model::new("t");
        let mat = m.materials.insert(crate::properties::Material::steel("S355", 355e6, 490e6));
        let s = m.sections.insert(crate::properties::FrameSection::tapered("H", mat, i_beam(0.9), Taper::linear(i_beam(0.45))));
        let a = m.add_joint([0.0; 3]);
        let b = m.add_joint([6.0, 0.0, 0.0]);
        let f = m.add_frame(a, b, s);
        m.frames[f].insertion.cardinal = CardinalPoint::TopCenter;
        let e = m.frame_eccentricity(f).unwrap();
        assert!((e.offset_i[2] + 0.45).abs() < 1e-12 && (e.offset_j[2] + 0.225).abs() < 1e-12, "{e:?}");
        assert!(m.validate().iter().all(|i| i.severity != crate::model::Severity::Error));
        let usage = m.section_usage(s);
        let mean = 0.5 * (i_beam(0.9).properties().area + i_beam(0.45).properties().area);
        assert!((usage.mass - mean * 7850.0 * 6.0).abs() < 1e-9 * usage.mass, "{}", usage.mass);
    }

    #[test]
    fn steps_and_area_integral() {
        // A haunch over the first 20 %, then a step to a smaller prismatic part.
        let t = Taper {
            segments: vec![
                TaperSegment { length: 0.2, ..TaperSegment::to(rect(0.5)) },
                TaperSegment { start: Some(rect(0.4)), length: 0.8, ..TaperSegment::to(rect(0.4)) },
            ],
        };
        let lay = t.layout(&rect(1.0), 10.0);
        assert_eq!(lay.pieces[1].start, rect(0.4));
        assert!(lay.pieces[1].is_prismatic());
        let expect = 0.3 * (2.0 * 0.75 + 8.0 * 0.4);
        assert!((lay.area_integral() - expect).abs() < 1e-12);
        assert_eq!(lay.outline_at(1.0), (0.75, 0.3));
    }
}
