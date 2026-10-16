//! Equivalent sway imperfection forces (EN 1993-1-1 5.3.2) in the EN 1990
//! ULS combinations.
//!
//! The sway imperfection patterns ([`crate::imperfection`]; AISC notional
//! patterns are treated alike) give horizontal forces φ times the gravity of
//! their gravity pattern. In a combination the design vertical load is
//! γ·G + γ·Q + …, so each imperfection case takes the factor of its gravity
//! case. The imperfections act in every relevant horizontal direction, but in
//! one direction at a time (5.3.2(8)), and in both senses: every ULS
//! combination of the persistent and transient situations that contains
//! gravity is replaced by one variant per direction and sign.

use super::common::{Action, ActionCategory, GeneratedCombo, fmt_factor, labels};
use super::en1990::en_label;
use keystone_core::{ComboItem, NotionalDirection, ResultSource};

/// Replaces the combinations `out[from..]` by their sway imperfection
/// variants (see the module documentation); combinations without gravity of
/// an imperfection pattern stay as they are. Returns false when the result
/// was cut at `max` combinations.
pub(super) fn add_sway_variants(out: &mut Vec<GeneratedCombo>, from: usize, actions: &[Action], max: usize) -> bool {
    let imperfections: Vec<(&Action, ResultSource, NotionalDirection)> = actions
        .iter()
        .filter_map(|a| match a.category {
            ActionCategory::Notional { gravity, direction } => Some((a, gravity, direction)),
            _ => None,
        })
        .collect();
    if imperfections.is_empty() || from >= out.len() {
        return true;
    }
    let labs = labels(actions, &|a| en_label(a.category));
    let label_of = |source: ResultSource| actions.iter().zip(&labs).find(|(a, _)| a.source == source).map_or("?", |(_, l)| l.as_str());
    let mut directions: Vec<NotionalDirection> = imperfections.iter().map(|i| i.2).collect();
    directions.sort();
    directions.dedup();
    let originals = out.split_off(from);
    for gc in originals {
        let mut variants = Vec::new();
        for &dir in &directions {
            let in_dir: Vec<_> = imperfections.iter().filter(|i| i.2 == dir).collect();
            let signs: &[f64] = if in_dir.iter().any(|i| i.0.both_signs) { &[1.0, -1.0] } else { &[1.0] };
            for &sign in signs {
                let mut v = gc.clone();
                for (action, gravity, _) in in_dir.iter().copied() {
                    let factor: f64 = gc.combo.items.iter().filter(|i| i.source == *gravity).map(|i| i.factor).sum();
                    if factor.abs() > 1e-12 {
                        let f = sign * factor;
                        v.combo.items.push(ComboItem { source: action.source, factor: f });
                        let op = if f < 0.0 { " - " } else { " + " };
                        v.combo.name.push_str(&format!("{op}{}Imp{}({})", fmt_factor(f), dir.label(), label_of(*gravity)));
                    }
                }
                if v.combo.items.len() > gc.combo.items.len() {
                    variants.push(v);
                }
            }
        }
        if variants.is_empty() {
            variants.push(gc);
        }
        for v in variants {
            if out.len() >= max {
                return false;
            }
            out.push(v);
        }
    }
    true
}
