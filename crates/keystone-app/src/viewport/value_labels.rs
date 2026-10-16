//! Which result values get a label, and placing the labels without overlap.
//!
//! Every labelled result (member diagrams, deformations, shell contours) is a
//! list of objects, each with its values at output stations or mesh points,
//! on two sides (maximum and minimum of an envelope; the same values twice
//! for a single result). [`pick`] chooses the values to write:
//!
//! * extremes of each object: its largest positive value (maximum side) and
//!   its largest negative value (minimum side), as RFEM's member extremes and
//!   SAP2000's controlling values;
//! * extremes of the model: the largest positive and negative values of
//!   everything shown;
//! * all values: every station and point.
//!
//! Values within `tol` of zero are left out (round-off). The model extremes
//! come first, then the object extremes by size, then the rest, so when
//! labels would overlap ([`place`]) the important ones stay.

use super::*;
use crate::state::ValueLabels;

/// One value to label: object, side (0 maximum, 1 minimum) and station.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pick {
    pub obj: usize,
    pub side: usize,
    pub at: usize,
    pub value: f64,
    /// 0: an extreme of the model, 1: an extreme of its object, 2: other.
    pub rank: u8,
}

/// Values of one object on the maximum and minimum side.
pub(crate) type Sides<'a> = [&'a [f64]; 2];

/// Index of the largest (`hi`) or smallest value.
fn arg(values: &[f64], hi: bool) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (k, &v) in values.iter().enumerate() {
        if !v.is_finite() {
            continue;
        }
        if best.is_none_or(|(_, b)| if hi { v > b } else { v < b }) {
            best = Some((k, v));
        }
    }
    best.map(|b| b.0)
}

/// The values to label in `mode`, ordered most important first.
/// `envelope` is false when both sides are the same result (one side is enough
/// for [`ValueLabels::All`]).
pub(crate) fn pick(mode: ValueLabels, objects: &[Sides<'_>], envelope: bool, tol: f64) -> Vec<Pick> {
    // Extremes of each object.
    let mut extremes = Vec::new();
    for (obj, sides) in objects.iter().enumerate() {
        if let Some(at) = arg(sides[0], true).filter(|&k| sides[0][k] > tol) {
            extremes.push(Pick { obj, side: 0, at, value: sides[0][at], rank: 1 });
        }
        if let Some(at) = arg(sides[1], false).filter(|&k| sides[1][k] < -tol) {
            extremes.push(Pick { obj, side: 1, at, value: sides[1][at], rank: 1 });
        }
    }
    // The model's extremes among them.
    let top = extremes.iter().enumerate().filter(|(_, p)| p.side == 0).max_by(|a, b| a.1.value.total_cmp(&b.1.value)).map(|x| x.0);
    let bottom = extremes.iter().enumerate().filter(|(_, p)| p.side == 1).min_by(|a, b| a.1.value.total_cmp(&b.1.value)).map(|x| x.0);
    for k in [top, bottom].into_iter().flatten() {
        extremes[k].rank = 0;
    }
    let mut out: Vec<Pick> = match mode {
        ValueLabels::GlobalExtremes => extremes.into_iter().filter(|p| p.rank == 0).collect(),
        ValueLabels::ObjectExtremes | ValueLabels::Auto => extremes,
        ValueLabels::All => {
            // Without an envelope both sides are one result: a station once.
            let key = |p: &Pick| (p.obj, if envelope { p.side } else { 0 }, p.at);
            let taken: std::collections::HashSet<(usize, usize, usize)> = extremes.iter().map(key).collect();
            let mut all = extremes;
            let sides = if envelope { 2 } else { 1 };
            for (obj, s) in objects.iter().enumerate() {
                for (side, values) in s.iter().enumerate().take(sides) {
                    for (at, &value) in values.iter().enumerate() {
                        if value.abs() > tol && value.is_finite() && !taken.contains(&(obj, side, at)) {
                            all.push(Pick { obj, side, at, value, rank: 2 });
                        }
                    }
                }
            }
            all
        }
    };
    out.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.value.abs().total_cmp(&a.value.abs())));
    out
}

/// A label to place: anchor point on screen, text and colour.
pub(crate) struct Label {
    pub pos: Pos2,
    pub anchor: Align2,
    pub text: String,
}

/// Draws the labels in order, leaving out any that would overlap one already
/// placed (also those in `placed`, which collects them).
pub(crate) fn place(painter: &egui::Painter, placed: &mut Vec<Rect>, labels: impl IntoIterator<Item = Label>, font: FontId, color: Color32, halo: Color32) {
    for l in labels {
        let galley = painter.layout_no_wrap(l.text, font.clone(), color);
        let rect = l.anchor.anchor_size(l.pos, galley.size());
        if placed.iter().any(|r| r.intersects(rect)) {
            continue;
        }
        placed.push(rect.expand(2.0));
        painter.rect_filled(rect.expand(1.0), 2.0, halo);
        painter.galley(rect.min, galley, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extremes_of_each_member_are_its_max_and_min() {
        // A beam with hogging ends and sagging span; a column in compression
        // only; a member with nothing.
        let beam = [-50.0, -10.0, 30.0, 12.0, -42.0];
        let column = [-100.0, -100.0, -99.0];
        let zero = [0.0, 1e-12, -1e-12];
        let objects: Vec<Sides> = vec![[&beam, &beam], [&column, &column], [&zero, &zero]];
        let p = pick(ValueLabels::ObjectExtremes, &objects, false, 1e-6);
        let of = |obj: usize| p.iter().filter(|x| x.obj == obj).map(|x| (x.at, x.value)).collect::<Vec<_>>();
        let mut b = of(0);
        b.sort_by_key(|x| x.0);
        assert_eq!(b, vec![(0, -50.0), (2, 30.0)]);
        // All negative: only the largest negative (the max is not a positive peak).
        assert_eq!(of(1), vec![(0, -100.0)]);
        assert!(of(2).is_empty(), "round-off is not labelled");
        // Model extremes first: +30 (beam) and −100 (column).
        let ranked: Vec<(usize, u8)> = p.iter().map(|x| (x.obj, x.rank)).collect();
        assert_eq!(ranked[..2].iter().filter(|x| x.1 == 0).count(), 2);
        assert!(p[..2].iter().any(|x| x.value == 30.0) && p[..2].iter().any(|x| x.value == -100.0));
    }

    #[test]
    fn global_extremes_only_pick_the_model_max_and_min() {
        let a = [1.0, 5.0, -2.0];
        let b = [-7.0, 3.0, 4.0];
        let objects: Vec<Sides> = vec![[&a, &a], [&b, &b]];
        let p = pick(ValueLabels::GlobalExtremes, &objects, false, 1e-9);
        assert_eq!(p.len(), 2);
        assert!(p.contains(&Pick { obj: 0, side: 0, at: 1, value: 5.0, rank: 0 }));
        assert!(p.contains(&Pick { obj: 1, side: 1, at: 0, value: -7.0, rank: 0 }));
    }

    #[test]
    fn envelopes_take_the_max_from_the_max_side_and_the_min_from_the_min_side() {
        let max = [2.0, 9.0, 4.0];
        let min = [-6.0, 1.0, -3.0];
        let p = pick(ValueLabels::ObjectExtremes, &[[&max, &min]], true, 1e-9);
        assert_eq!(p.len(), 2);
        assert!(p.contains(&Pick { obj: 0, side: 0, at: 1, value: 9.0, rank: 0 }));
        assert!(p.contains(&Pick { obj: 0, side: 1, at: 0, value: -6.0, rank: 0 }));
    }

    #[test]
    fn all_values_list_every_station_once_extremes_first() {
        let v = [3.0, -1.0, 0.0, 2.0];
        let p = pick(ValueLabels::All, &[[&v, &v]], false, 1e-9);
        // 3 non-zero values, each once, the extremes (3 and −1) first.
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].value, 3.0);
        assert_eq!(p[1].value, -1.0);
        assert_eq!(p[2].value, 2.0);
    }
}
