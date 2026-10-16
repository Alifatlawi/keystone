//! Level finding shared by the storeys, the seismic and the wind generators:
//! the base (lowest supported joint), the tolerance within which joints
//! belong to a level, and the clustering of elevations into levels.

use crate::model::Model;

/// Lowest elevation of a joint with a translational restraint or spring.
pub fn lowest_support(model: &Model) -> Option<f64> {
    model
        .joints
        .values()
        .filter(|j| j.restraint[..3].iter().any(|&r| r) || j.spring[..3].iter().any(|&k| k > 0.0))
        .map(|j| j.position[2])
        .min_by(|a, b| a.total_cmp(b))
}

/// Elevation tolerance for levels: 0.1 % of the model's height, at least the
/// merge tolerance and 0.1 mm.
pub fn level_tolerance(model: &Model) -> f64 {
    let (lo, hi) = model.bounds();
    (1e-3 * (hi[2] - lo[2]).abs()).max(model.merge_tolerance()).max(1e-4)
}

/// Groups sorted values that lie within `tol` of the first value of a group;
/// returns the mean of each group.
pub fn cluster(mut values: Vec<f64>, tol: f64) -> Vec<f64> {
    values.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<(f64, f64, usize)> = Vec::new(); // (first, sum, count)
    for v in values {
        match out.last_mut() {
            Some((first, sum, n)) if v - *first <= tol => {
                *sum += v;
                *n += 1;
            }
            _ => out.push((v, v, 1)),
        }
    }
    out.into_iter().map(|(_, s, n)| s / n as f64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_and_support() {
        let c = cluster(vec![3.0, 0.0, 3.0005, 6.0], 1e-3);
        assert_eq!(c.len(), 3);
        assert!((c[1] - 3.00025).abs() < 1e-12 && c[0] == 0.0 && c[2] == 6.0);
        let m = crate::templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
        assert_eq!(lowest_support(&m), Some(0.0));
        assert!((level_tolerance(&m) - 7e-3).abs() < 1e-12);
    }
}
