//! Envelope design (roadmap U5): members designed from the envelope of the
//! selected design combinations instead of from each combination in turn.
//!
//! *Enumeration* (the default, [`DesignMode::Enumeration`]) checks every
//! output station for every selected combination (both sides of an
//! envelope). *Envelope* ([`DesignMode::Envelope`]) first reduces the
//! selected combinations, per frame and station, to the extreme values of
//! each force component, and checks the corners of that box: four synthetic
//! envelope combinations ([`envelope_basis`]) whose max and min sides are the
//! eight sign combinations of axial force, M2 and M3:
//!
//! | combination | max side | min side |
//! |---|---|---|
//! | 1 | P max, M2 +, M3 + | P min, M2 −, M3 − |
//! | 2 | P max, M2 +, M3 − | P min, M2 −, M3 + |
//! | 3 | P min, M2 +, M3 + | P max, M2 −, M3 − |
//! | 4 | P min, M2 +, M3 − | P max, M2 −, M3 + |
//!
//! Shears and torsion take their largest magnitude in every corner. For
//! steel ([`EnvelopeValues::Magnitudes`]) M2 + / M2 − are ± the largest
//! magnitude of M2 at the station from any combination, so the moment
//! diagram of every corner bounds the magnitude of every combination's
//! diagram everywhere along the member. For concrete
//! ([`EnvelopeValues::Signed`]) they are the largest positive and the most
//! negative value, so bottom and top reinforcement are designed for the
//! moments of their own sign. Every combination's forces at a station lie
//! inside the box of its corners, and the checks grow with the magnitude of
//! each demand (interaction diagrams are convex in the axial force).
//!
//! Factors taken from the shape of the moment diagram need care:
//! * AISC 360 Cb: Mmax/Cb = (2.5·Mmax + 3·MA + 4·MB + 3·MC)/12.5 grows with
//!   every magnitude, so the magnitude envelope is conservative as it is.
//! * EN 1993-1-1 C1 (capped quarter-point and published linear values),
//!   kc and the Annex B factors (Cmy·CmLT·M, kzy) are not monotone in the
//!   moments: a corner's diagram can have a more favourable shape than the
//!   governing combination's, by about 1.5 % on the verification models.
//!   [`steel_settings`] therefore gives every frame of an EN 1993-1-1
//!   envelope design the smallest C1 and the largest Cm of the user's
//!   combinations ([`crate::steel::en1993::check::moment_factor_bounds`]).
//!
//! With these, the envelope ratio is not below the enumeration ratio on the
//! verification models for all four codes (test `design_modes.rs` in
//! keystone-session); it is higher where the extremes of different
//! components come from different combinations.
//!
//! The work is about eight force sets per station instead of two per
//! combination, so it pays with many combinations. The governing
//! combination of an envelope run is an envelope corner, not one of the
//! user's combinations; deflection and drift checks are separate and use
//! the combinations themselves in both modes.

use crate::common::settings::{DesignCode, DesignSettings};
use keystone_core::{ComboItem, ComboType, Combination, FrameId, Model, ResultSource};
use keystone_solver::{AnalysisResults, ComboResult, FrameResult, StaticResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a design treats its combinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DesignMode {
    /// Every combination is checked on its own (the governing combination is
    /// one of the user's).
    #[default]
    Enumeration,
    /// The combinations are reduced to their envelope per station first:
    /// faster with many combinations, slightly conservative.
    Envelope,
}

impl DesignMode {
    pub const ALL: [DesignMode; 2] = [Self::Enumeration, Self::Envelope];

    pub fn label(self) -> &'static str {
        match self {
            Self::Enumeration => "Enumeration (each combination)",
            Self::Envelope => "Envelope of the combinations",
        }
    }

    pub fn is_enumeration(&self) -> bool {
        *self == Self::Enumeration
    }
}

/// What the moment corners of the envelope are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeValues {
    /// ± the largest magnitude (steel: moment diagrams bound every
    /// combination's in magnitude).
    Magnitudes,
    /// The largest positive and the most negative value (concrete: each sign
    /// designed for its own moments).
    Signed,
}

/// The model and results an envelope design runs on: the user's model with
/// the four envelope combinations added, and results holding only those.
#[derive(Debug, Clone)]
pub struct EnvelopeBasis {
    pub model: Model,
    pub results: AnalysisResults,
    /// The four envelope combinations (the run's result sources).
    pub sources: Vec<ResultSource>,
    /// The user's combinations the envelope was made from.
    pub combined: Vec<ResultSource>,
}

/// Components of a station: index into [P, V2, V3, T, M2, M3].
const P: usize = 0;
const M2: usize = 4;
const M3: usize = 5;

/// Extremes of one station over every side of every source.
#[derive(Clone, Copy)]
struct Extremes {
    max: [f64; 6],
    min: [f64; 6],
}

impl Extremes {
    fn new() -> Self {
        Self { max: [f64::NEG_INFINITY; 6], min: [f64::INFINITY; 6] }
    }

    fn add(&mut self, f: &[f64; 6]) {
        for k in 0..6 {
            self.max[k] = self.max[k].max(f[k]);
            self.min[k] = self.min[k].min(f[k]);
        }
    }

    fn magnitude(&self, k: usize) -> f64 {
        self.max[k].abs().max(self.min[k].abs())
    }

    /// The corner with axial force `p_max` (else min) and moment signs `s2`, `s3` (+1 / −1).
    fn corner(&self, values: EnvelopeValues, p_max: bool, s2: f64, s3: f64) -> [f64; 6] {
        let moment = |k: usize, s: f64| match values {
            EnvelopeValues::Magnitudes => s * self.magnitude(k),
            EnvelopeValues::Signed => {
                if s > 0.0 { self.max[k] } else { self.min[k] }
            }
        };
        [
            if p_max { self.max[P] } else { self.min[P] },
            self.magnitude(1),
            self.magnitude(2),
            self.magnitude(3),
            moment(M2, s2),
            moment(M3, s3),
        ]
    }
}

/// Stations, deflections and extremes of one frame.
type FrameExtremes = (Vec<f64>, Vec<[f64; 3]>, Vec<Extremes>);

/// Smallest C1 and largest [Cmy, Cmz, CmLT] of a frame.
type FactorBounds = (f64, [f64; 3]);

/// (P max?, sign of M2, sign of M3) of the max and min side of each envelope combination.
const CORNERS: [[(bool, f64, f64); 2]; 4] = [
    [(true, 1.0, 1.0), (false, -1.0, -1.0)],
    [(true, 1.0, -1.0), (false, -1.0, 1.0)],
    [(false, 1.0, 1.0), (true, -1.0, -1.0)],
    [(false, 1.0, -1.0), (true, -1.0, 1.0)],
];

/// Every side (one for a static case, max and min otherwise) of `sources`.
fn sides<'a>(results: &'a AnalysisResults, sources: &[ResultSource]) -> Vec<&'a StaticResult> {
    let mut out = Vec::new();
    for &s in sources {
        if let Some((max, min)) = results.envelope(s) {
            out.push(max);
            if !std::ptr::eq(max, min) {
                out.push(min);
            }
        }
    }
    out
}

/// The envelope of `sources` per frame and station, as four envelope
/// combinations added to a copy of `model` (see the module docs). Frames
/// without results in any source are left out; a source whose stations of
/// a frame differ from the first source's is not used for that frame.
pub fn envelope_basis(model: &Model, results: &AnalysisResults, sources: &[ResultSource], values: EnvelopeValues) -> EnvelopeBasis {
    let sides = sides(results, sources);
    let mut frames: BTreeMap<FrameId, FrameExtremes> = BTreeMap::new();
    for side in &sides {
        for (&id, fr) in &side.frames {
            let entry = frames.entry(id).or_insert_with(|| (fr.stations.clone(), fr.deflections.clone(), vec![Extremes::new(); fr.stations.len()]));
            if entry.0 != fr.stations || fr.forces.len() != entry.2.len() {
                continue;
            }
            for (e, f) in entry.2.iter_mut().zip(&fr.forces) {
                e.add(f);
            }
        }
    }
    let side_of = |p_max: bool, s2: f64, s3: f64| StaticResult {
        displacements: BTreeMap::new(),
        reactions: BTreeMap::new(),
        frames: frames
            .iter()
            .map(|(&id, (stations, deflections, ext))| {
                let forces = ext.iter().map(|e| e.corner(values, p_max, s2, s3)).collect();
                (id, FrameResult { stations: stations.clone(), forces, deflections: deflections.clone() })
            })
            .collect(),
        areas: BTreeMap::new(),
        constraint_forces: BTreeMap::new(),
        frame_nodes: Vec::new(),
        diaphragm_forces: BTreeMap::new(),
        generated_constraint_forces: BTreeMap::new(),
        line_springs: BTreeMap::new(),
        area_springs: BTreeMap::new(),
        generated_reactions: BTreeMap::new(),
        base_reaction: [0.0; 6],
    };
    let mut model = model.clone();
    let items: Vec<ComboItem> = sources.iter().map(|&source| ComboItem { source, factor: 1.0 }).collect();
    let mut combos = BTreeMap::new();
    let mut ids = Vec::new();
    for (k, [max, min]) in CORNERS.iter().enumerate() {
        let name = model.combos.unique_name(&format!("Envelope {}", k + 1));
        let id = model.combos.insert(Combination { name, kind: ComboType::Envelope, items: items.clone() });
        combos.insert(id, ComboResult { max: side_of(max.0, max.1, max.2), min: side_of(min.0, min.1, min.2) });
        ids.push(ResultSource::Combo(id));
    }
    let results = AnalysisResults {
        cases: BTreeMap::new(),
        combos,
        warnings: Vec::new(),
        stats: Default::default(),
        mesh: Default::default(),
    };
    EnvelopeBasis { model, results, sources: ids, combined: sources.to_vec() }
}

/// The settings an envelope design of the steel frames runs with. For
/// EN 1993-1-1 every steel frame gets the smallest C1 and the largest Cm
/// factors of the user's combinations `sources`
/// ([`crate::steel::en1993::check::moment_factor_bounds`]), because those
/// factors depend on the shape of the moment diagram in ways that are not
/// monotone in the moments; AISC 360's Cb is conservative with the
/// magnitude envelope as it is (module docs). Other settings are returned
/// unchanged.
pub fn steel_settings(model: &Model, results: &AnalysisResults, sources: &[ResultSource], settings: &DesignSettings) -> DesignSettings {
    use rayon::prelude::*;
    let mut out = settings.clone();
    if settings.steel.code != DesignCode::En1993_1_1 {
        return out;
    }
    let ec3 = &settings.steel.ec3;
    let frames: Vec<FrameId> = model
        .frames
        .iter()
        .filter(|(_, f)| {
            model.sections.get(f.section).and_then(|s| model.materials.get(s.material)).is_some_and(|m| m.kind == keystone_core::MaterialKind::Steel)
        })
        .map(|(id, _)| id)
        .collect();
    let bounds: Vec<(FrameId, Option<FactorBounds>)> = frames
        .par_iter()
        .map(|&f| (f, crate::steel::en1993::check::moment_factor_bounds(model, f, results, sources, ec3.params_for(f))))
        .collect();
    for (f, b) in bounds {
        if let Some((c1, cm)) = b {
            let mut p = *ec3.params_for(f);
            p.c1 = Some(c1);
            p.cm = Some(cm);
            out.steel.ec3.overrides.insert(f, p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_is_saved_only_when_not_the_default() {
        let mut s = DesignSettings::default();
        assert!(!serde_json::to_string(&s).unwrap().contains("\"mode\""));
        s.mode = DesignMode::Envelope;
        assert!(!s.is_default());
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"mode\":\"Envelope\""));
        let back: DesignSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back.mode, DesignMode::Envelope);
        let mut p = crate::steel::en1993::Ec3Params::default();
        assert!(!serde_json::to_string(&p).unwrap().contains("\"cm\""));
        p.cm = Some([0.9, 0.8, 1.0]);
        assert_eq!(serde_json::from_str::<crate::steel::en1993::Ec3Params>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
    }

    #[test]
    fn corners_bound_every_force_set() {
        let mut e = Extremes::new();
        let sets = [[-100.0, 5.0, -2.0, 1.0, 30.0, -80.0], [20.0, -9.0, 1.0, -3.0, -10.0, 50.0], [-40.0, 2.0, 4.0, 0.5, 5.0, 10.0]];
        for s in &sets {
            e.add(s);
        }
        for values in [EnvelopeValues::Magnitudes, EnvelopeValues::Signed] {
            let corners: Vec<[f64; 6]> =
                CORNERS.iter().flat_map(|c| c.iter().map(|&(p, s2, s3)| e.corner(values, p, s2, s3))).collect();
            assert_eq!(corners.len(), 8);
            for s in &sets {
                // Some corner has the same signs of M2 and M3 with at least
                // their magnitude, and an axial force at each end of the range.
                for p_max in [true, false] {
                    let ok = corners.iter().any(|c| {
                        (if p_max { c[0] >= s[0] } else { c[0] <= s[0] })
                            && c[4] * s[4] >= 0.0
                            && c[4].abs() >= s[4].abs()
                            && c[5] * s[5] >= 0.0
                            && c[5].abs() >= s[5].abs()
                            && (1..4).all(|k| c[k] >= s[k].abs())
                    });
                    assert!(ok, "{values:?}: {s:?} not bounded");
                }
            }
        }
        // Steel corners carry the largest magnitude with both signs.
        assert_eq!(e.corner(EnvelopeValues::Magnitudes, true, 1.0, 1.0)[5], 80.0);
        assert_eq!(e.corner(EnvelopeValues::Signed, true, 1.0, 1.0)[5], 50.0);
        assert_eq!(e.corner(EnvelopeValues::Signed, false, -1.0, -1.0)[5], -80.0);
    }
}
