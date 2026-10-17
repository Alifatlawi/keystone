//! Joint patterns: a named scalar value at every joint that drives loads
//! varying over the structure (SAP2000 "joint patterns"): fluid pressure on
//! a tank wall, a temperature field, an imposed strain that changes from
//! place to place.
//!
//! A pattern has a formula `value = A·x + B·y + C·z + D` (x, y, z the
//! global coordinates, m), optionally with negative or positive values set
//! to zero (water pressure `γ·(level − z)` is zero above the surface:
//! A = B = 0, C = −γ, D = γ·level, zero negative values). Joints may also
//! carry their own value, which overrides the formula there (Assign ›
//! Joint patterns…: written from the formula or typed, added to or replacing
//! what is there).
//!
//! A load "by joint pattern" (an area pressure, a frame or area temperature
//! or temperature gradient, a frame or area strain) multiplies its value by
//! the pattern's value at each point: over an area the value is
//! interpolated from its corners with the element shape functions; along a
//! frame linearly between its end joints. Points the analysis adds between
//! the joints (frames and areas meshed at analysis time) take the formula
//! when the object's corners all follow it, and are interpolated from the
//! corners when one of them has its own value
//! ([`crate::Model::joint_pattern_on_area`], [`crate::Model::joint_pattern_on_frame`]).

use crate::ids::{JointId, Named};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Which values of the formula are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PatternRestriction {
    /// Every value as computed.
    #[default]
    None,
    /// Negative values become zero (fluid pressure below a free surface).
    ZeroNegative,
    /// Positive values become zero.
    ZeroPositive,
}

impl PatternRestriction {
    pub const ALL: [PatternRestriction; 3] = [Self::None, Self::ZeroNegative, Self::ZeroPositive];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Use all values",
            Self::ZeroNegative => "Zero negative values",
            Self::ZeroPositive => "Zero positive values",
        }
    }

    pub fn apply(self, v: f64) -> f64 {
        match self {
            Self::None => v,
            Self::ZeroNegative => v.max(0.0),
            Self::ZeroPositive => v.min(0.0),
        }
    }

    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

/// `A·x + B·y + C·z + D` with a restriction (coordinates in m).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PatternFormula {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    #[serde(default, skip_serializing_if = "PatternRestriction::is_none")]
    pub restriction: PatternRestriction,
}

impl PatternFormula {
    /// The hydrostatic formula `γ·(level − z)`, zero above `level`.
    pub fn hydrostatic(unit_weight: f64, level: f64) -> Self {
        Self { a: 0.0, b: 0.0, c: -unit_weight, d: unit_weight * level, restriction: PatternRestriction::ZeroNegative }
    }

    /// The value at point `p`.
    pub fn value(&self, p: [f64; 3]) -> f64 {
        self.restriction.apply(self.a * p[0] + self.b * p[1] + self.c * p[2] + self.d)
    }

    /// The value before the restriction (a plane in space).
    pub fn raw(&self, p: [f64; 3]) -> f64 {
        self.a * p[0] + self.b * p[1] + self.c * p[2] + self.d
    }

    pub fn is_finite(&self) -> bool {
        [self.a, self.b, self.c, self.d].iter().all(|v| v.is_finite())
    }

    /// "−9810·z + 29430 (≥ 0)": the formula as text, SI units.
    pub fn describe(&self) -> String {
        let mut terms = Vec::new();
        for (k, v) in [(" x", self.a), (" y", self.b), (" z", self.c), ("", self.d)] {
            if v != 0.0 {
                terms.push(format!("{}{}", fmt_coef(v), k));
            }
        }
        let body = if terms.is_empty() { "0".to_string() } else { terms.join(" + ").replace("+ -", "− ") };
        match self.restriction {
            PatternRestriction::None => body,
            PatternRestriction::ZeroNegative => format!("{body} (≥ 0)"),
            PatternRestriction::ZeroPositive => format!("{body} (≤ 0)"),
        }
    }
}

fn fmt_coef(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// A named joint pattern (see the module documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointPattern {
    pub name: String,
    /// The value at joints without their own value. `None`: zero there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<PatternFormula>,
    /// Values given to individual joints (override the formula).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "joint_values")]
    pub values: BTreeMap<JointId, f64>,
    /// A note ("water in tank T1").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
}

impl Named for JointPattern {
    fn name(&self) -> &str {
        &self.name
    }
}

impl JointPattern {
    pub fn new(name: impl Into<String>, formula: Option<PatternFormula>) -> Self {
        Self { name: name.into(), formula, values: BTreeMap::new(), comment: String::new() }
    }

    /// The value at a joint at `position`: its own value, else the formula, else 0.
    pub fn joint_value(&self, joint: JointId, position: [f64; 3]) -> f64 {
        match self.values.get(&joint) {
            Some(v) => *v,
            None => self.formula_at(position),
        }
    }

    /// The formula at a point (0 without a formula).
    pub fn formula_at(&self, p: [f64; 3]) -> f64 {
        self.formula.map_or(0.0, |f| f.value(p))
    }

    /// True when the joint has its own value.
    pub fn overrides(&self, joint: JointId) -> bool {
        self.values.contains_key(&joint)
    }

    /// What is wrong with the definition, if anything.
    pub fn problem(&self) -> Option<String> {
        if self.formula.is_some_and(|f| !f.is_finite()) {
            return Some(format!("joint pattern '{}': the constants A, B, C and D must be numbers", self.name));
        }
        if self.values.values().any(|v| !v.is_finite()) {
            return Some(format!("joint pattern '{}' has a joint value that is not a number", self.name));
        }
        None
    }
}

/// How joint values are assigned (Assign › Joint patterns…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PatternAssign {
    /// The new value replaces the joint's value.
    #[default]
    Replace,
    /// The new value is added to the joint's current value (its own or the formula's).
    Add,
    /// The joint's own value is removed (it follows the formula again).
    Delete,
}

/// Joint values as a list of `[joint, value]` pairs (JSON object keys are strings).
mod joint_values {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(map: &BTreeMap<JointId, f64>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(map.iter().map(|(j, v)| (j, v)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<JointId, f64>, D::Error> {
        let pairs: Vec<(JointId, f64)> = Vec::deserialize(d)?;
        Ok(pairs.into_iter().collect())
    }
}

/// Interpolation weights of point `p` in the polygon `corners` (in space,
/// the polygon roughly plane): barycentric for triangles, the bilinear
/// shape functions for quadrilaterals (natural coordinates by Newton), mean
/// value coordinates for more corners. The weights sum to one and
/// reproduce linear fields.
pub fn polygon_weights(corners: &[[f64; 3]], p: [f64; 3]) -> Vec<f64> {
    let n = corners.len();
    if n == 0 {
        return Vec::new();
    }
    if n < 3 {
        return vec![1.0 / n as f64; n];
    }
    // The polygon's plane (Newell normal) and 2D axes in it.
    let mut nrm = [0.0; 3];
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        nrm[0] += (a[1] - b[1]) * (a[2] + b[2]);
        nrm[1] += (a[2] - b[2]) * (a[0] + b[0]);
        nrm[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
    if len <= 0.0 {
        return vec![1.0 / n as f64; n];
    }
    let nz = nrm.map(|c| c / len);
    let seed = if nz[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let e1 = {
        let c = cross(seed, nz);
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        c.map(|x| x / l)
    };
    let e2 = cross(nz, e1);
    let to2 = |q: [f64; 3]| {
        let d = [q[0] - corners[0][0], q[1] - corners[0][1], q[2] - corners[0][2]];
        [d[0] * e1[0] + d[1] * e1[1] + d[2] * e1[2], d[0] * e2[0] + d[1] * e2[1] + d[2] * e2[2]]
    };
    let uv: Vec<[f64; 2]> = corners.iter().map(|&c| to2(c)).collect();
    let q = to2(p);
    match n {
        3 => {
            let d = (uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1]) - (uv[2][0] - uv[0][0]) * (uv[1][1] - uv[0][1]);
            if d == 0.0 {
                return vec![1.0 / 3.0; 3];
            }
            let l1 = ((q[0] - uv[0][0]) * (uv[2][1] - uv[0][1]) - (uv[2][0] - uv[0][0]) * (q[1] - uv[0][1])) / d;
            let l2 = ((uv[1][0] - uv[0][0]) * (q[1] - uv[0][1]) - (q[0] - uv[0][0]) * (uv[1][1] - uv[0][1])) / d;
            vec![1.0 - l1 - l2, l1, l2]
        }
        4 => bilinear_weights(&uv, q).to_vec(),
        _ => mean_value_weights(&uv, q),
    }
}

/// The bilinear shape functions of quadrilateral `uv` at point `q`.
pub fn bilinear_weights(uv: &[[f64; 2]], q: [f64; 2]) -> [f64; 4] {
    let n = |xi: f64, eta: f64| {
        [(1.0 - xi) * (1.0 - eta) / 4.0, (1.0 + xi) * (1.0 - eta) / 4.0, (1.0 + xi) * (1.0 + eta) / 4.0, (1.0 - xi) * (1.0 + eta) / 4.0]
    };
    let (mut xi, mut eta) = (0.0, 0.0);
    let size = (uv[2][0] - uv[0][0]).hypot(uv[2][1] - uv[0][1]).max((uv[3][0] - uv[1][0]).hypot(uv[3][1] - uv[1][1]));
    for _ in 0..30 {
        let s = n(xi, eta);
        let x: [f64; 2] = std::array::from_fn(|k| (0..4).map(|c| s[c] * uv[c][k]).sum());
        let r = [x[0] - q[0], x[1] - q[1]];
        if r[0].hypot(r[1]) <= 1e-13 * size {
            break;
        }
        let dxi = [-(1.0 - eta) / 4.0, (1.0 - eta) / 4.0, (1.0 + eta) / 4.0, -(1.0 + eta) / 4.0];
        let deta = [-(1.0 - xi) / 4.0, -(1.0 + xi) / 4.0, (1.0 + xi) / 4.0, (1.0 - xi) / 4.0];
        let j: [[f64; 2]; 2] = std::array::from_fn(|k| [(0..4).map(|c| dxi[c] * uv[c][k]).sum(), (0..4).map(|c| deta[c] * uv[c][k]).sum()]);
        let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
        if det.abs() <= f64::MIN_POSITIVE {
            break;
        }
        xi -= (j[1][1] * r[0] - j[0][1] * r[1]) / det;
        eta -= (-j[1][0] * r[0] + j[0][0] * r[1]) / det;
    }
    n(xi, eta)
}

/// Mean value coordinates (Floater 2003) of `q` in polygon `uv`; a point on
/// a corner or an edge gets the corner or the linear edge weights.
fn mean_value_weights(uv: &[[f64; 2]], q: [f64; 2]) -> Vec<f64> {
    let n = uv.len();
    let d: Vec<[f64; 2]> = uv.iter().map(|c| [c[0] - q[0], c[1] - q[1]]).collect();
    let r: Vec<f64> = d.iter().map(|v| v[0].hypot(v[1])).collect();
    let size = uv.iter().fold(0.0f64, |s, c| s.max((c[0] - uv[0][0]).hypot(c[1] - uv[0][1]))).max(f64::MIN_POSITIVE);
    let eps = 1e-12 * size;
    let mut w = vec![0.0; n];
    for i in 0..n {
        if r[i] <= eps {
            w[i] = 1.0;
            return w;
        }
    }
    for i in 0..n {
        let k = (i + 1) % n;
        let cr = d[i][0] * d[k][1] - d[i][1] * d[k][0];
        let dt = d[i][0] * d[k][0] + d[i][1] * d[k][1];
        if cr.abs() <= eps * (r[i] + r[k]) && dt < 0.0 {
            // On the edge from i to k.
            let t = r[i] / (r[i] + r[k]);
            w[i] = 1.0 - t;
            w[k] = t;
            return w;
        }
    }
    let tan_half = |i: usize, k: usize| {
        let cr = d[i][0] * d[k][1] - d[i][1] * d[k][0];
        let dt = d[i][0] * d[k][0] + d[i][1] * d[k][1];
        let a = cr.atan2(dt);
        (a / 2.0).tan()
    };
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let next = (i + 1) % n;
        w[i] = (tan_half(prev, i) + tan_half(i, next)) / r[i];
    }
    let s: f64 = w.iter().sum();
    if s.abs() > 0.0 { w.iter().map(|x| x / s).collect() } else { vec![1.0 / n as f64; n] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_and_restrictions() {
        let f = PatternFormula::hydrostatic(9810.0, 3.0);
        assert!((f.value([0.0, 0.0, 1.0]) - 2.0 * 9810.0).abs() < 1e-9);
        assert_eq!(f.value([5.0, 2.0, 4.0]), 0.0);
        let g = PatternFormula { restriction: PatternRestriction::ZeroPositive, ..f };
        assert_eq!(g.value([0.0, 0.0, 1.0]), 0.0);
        assert!((g.value([0.0, 0.0, 4.0]) + 9810.0).abs() < 1e-9);
        assert_eq!(f.describe(), "-9810 z + 29430 (≥ 0)");
        let mut p = JointPattern::new("Water", Some(f));
        p.values.insert(JointId(7), 1.5);
        assert_eq!(p.joint_value(JointId(7), [0.0; 3]), 1.5);
        assert!((p.joint_value(JointId(8), [0.0; 3]) - 29430.0).abs() < 1e-9);
    }

    #[test]
    fn weights_reproduce_linear_fields() {
        let lin = |p: [f64; 3]| 2.0 + 3.0 * p[0] - 1.5 * p[1] + 0.7 * p[2];
        let polys: Vec<Vec<[f64; 3]>> = vec![
            vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.5, 1.5, 0.0]],
            vec![[0.0, 0.0, 0.0], [3.0, 0.2, 0.0], [2.5, 2.0, 0.0], [-0.3, 1.5, 0.0]],
            vec![[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 3.0], [2.0, 0.0, 4.0], [0.0, 0.0, 3.0]],
        ];
        for poly in polys {
            let c: [f64; 3] = std::array::from_fn(|k| poly.iter().map(|p| p[k]).sum::<f64>() / poly.len() as f64);
            let q = [0.6 * c[0] + 0.4 * poly[1][0], 0.6 * c[1] + 0.4 * poly[1][1], 0.6 * c[2] + 0.4 * poly[1][2]];
            let w = polygon_weights(&poly, q);
            assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            let v: f64 = w.iter().zip(&poly).map(|(w, p)| w * lin(*p)).sum();
            assert!((v - lin(q)).abs() < 1e-9, "{v} vs {}", lin(q));
            // At a corner: that corner's weight.
            let w = polygon_weights(&poly, poly[2]);
            assert!((w[2] - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn joint_values_serialise_as_pairs() {
        let mut p = JointPattern::new("T", None);
        p.values.insert(JointId(3), 20.0);
        let s = serde_json::to_string(&p).unwrap();
        assert_eq!(s, r#"{"name":"T","values":[[3,20.0]]}"#);
        let back: JointPattern = serde_json::from_str(&s).unwrap();
        assert_eq!(back, p);
    }
}
