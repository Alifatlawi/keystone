//! Steel member design: the section data shared by the codes, AISC 360-16
//! ([`aisc360`], which also holds the implementation shared with 360-22),
//! AISC 360-22 ([`aisc360_22`]) and EN 1993-1-1 ([`en1993`]).

pub mod aisc360;
pub mod aisc360_22;
pub mod en1993;
pub mod section;

/// Lateral-torsional bracing segments `[a, b]` that contain station `x`.
pub(crate) fn segments_at(x: f64, length: f64, lb: f64) -> Vec<(f64, f64)> {
    if !(lb > 0.0) || lb >= length * (1.0 - 1e-9) {
        return vec![(0.0, length)];
    }
    let n = ((length / lb) - 1e-9).ceil().max(1.0) as usize;
    let tol = 1e-9 * length.max(1.0);
    (0..n)
        .map(|k| (k as f64 * lb, ((k + 1) as f64 * lb).min(length)))
        .filter(|&(a, b)| x >= a - tol && x <= b + tol)
        .collect()
}
