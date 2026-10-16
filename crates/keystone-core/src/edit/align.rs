//! Aligning joints to a coordinate, a line or a plane.

use super::*;

/// Where [`align_joints`] puts the joints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AlignTarget {
    /// Set one coordinate (0 = X, 1 = Y, 2 = Z) to `value`.
    Coordinate { axis: usize, value: f64 },
    /// The nearest point on the infinite line through `a` and `b`.
    Line { a: V3, b: V3 },
    /// The nearest point on the plane through `point` with `normal`.
    Plane { point: V3, normal: V3 },
}

impl AlignTarget {
    /// Where `p` goes; `None` when the line or plane is degenerate.
    pub fn project(&self, p: V3) -> Option<V3> {
        match *self {
            Self::Coordinate { axis, value } => {
                let mut q = p;
                *q.get_mut(axis)? = value;
                Some(q)
            }
            Self::Line { a, b } => {
                let d = sub(b, a);
                let l2 = dot(d, d);
                (l2 > 0.0 && l2.is_finite()).then(|| add(a, scale(d, dot(sub(p, a), d) / l2)))
            }
            Self::Plane { point, normal } => {
                let n2 = dot(normal, normal);
                (n2 > 0.0 && n2.is_finite()).then(|| sub(p, scale(normal, dot(sub(p, point), normal) / n2)))
            }
        }
    }
}

/// Moves `joints` onto `target` (orthogonal projection). Frames and areas
/// follow their joints; joints that end up on top of others are not merged
/// (use Merge joints or Connect). Returns the number of joints that moved, or
/// an error when the target is degenerate.
pub fn align_joints(model: &mut Model, joints: &BTreeSet<JointId>, target: AlignTarget) -> Result<usize, String> {
    if target.project([0.0; 3]).is_none() {
        return Err("the line or plane to align to is not defined (coincident points or zero normal)".into());
    }
    let mut moved = 0;
    for &j in joints {
        let Some(joint) = model.joints.get(j) else { continue };
        let p = joint.position;
        let q = target.project(p).expect("checked above");
        if q != p {
            model.joints[j].position = q;
            moved += 1;
        }
    }
    Ok(moved)
}
