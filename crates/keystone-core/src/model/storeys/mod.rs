//! Storeys of a building as model objects (RFEM's "Building Model" stories,
//! ETABS-style storey levels).
//!
//! A storey is a named level: its elevation (the floor at its top), its
//! height (down to the floor below, or to the base for the lowest storey)
//! and optionally the rigid diaphragm of its floor. Storeys change nothing in
//! the analysis; they organise the building for
//! * storey results (shear and overturning moment from section cuts at the
//!   storey bottoms, mass and centre of mass, centre of rigidity, drifts and
//!   storey stiffness, in `keystone_solver::post::storeys`);
//! * the seismic and wind generators, which take their levels (and base)
//!   from the storeys when their level source is automatic;
//! * the drift check and "show only storey" views.
//!
//! [`generate`] derives storeys from the Z grid lines, the diaphragms, the
//! joint elevations or a list of elevations with the same level rules the
//! load generators use ([`levels`]). The model keeps them in
//! [`Model::storeys`]; left out of the file when there are none.

pub mod levels;
pub mod stack;

use crate::ids::*;
use crate::model::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One storey: the floor at `elevation` and the part of the building down to
/// `elevation - height`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Storey {
    pub name: String,
    /// Elevation of the storey's floor (its top), m.
    pub elevation: f64,
    /// Storey height (top minus bottom), m.
    pub height: f64,
    /// The rigid diaphragm of the storey's floor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diaphragm: Option<DiaphragmId>,
    /// Name of the master storey this one is similar to (ETABS "similar
    /// to"): drawing with "similar floors" on one of them draws on all of
    /// them. A storey others are similar to is their master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similar_to: Option<String>,
}

impl Named for Storey {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Storey {
    /// A storey with no diaphragm and no master.
    pub fn new(name: impl Into<String>, elevation: f64, height: f64) -> Self {
        Self { name: name.into(), elevation, height, diaphragm: None, similar_to: None }
    }

    /// Elevation of the storey's bottom (the floor below or the base), m.
    pub fn bottom(&self) -> f64 {
        self.elevation - self.height
    }
}

/// What the storey stiffness of the storey results divides the storey shear
/// by. Left out of the file at its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoreyStiffnessBasis {
    /// The mean drift over the storey's column lines.
    #[default]
    MeanDrift,
    /// The drift at the storey's centre of mass (the CSI programs' storey
    /// stiffness).
    CentreOfMassDrift,
}

impl StoreyStiffnessBasis {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MeanDrift => "Mean drift of the column lines",
            Self::CentreOfMassDrift => "Drift at the centre of mass",
        }
    }
}

/// Where generated storeys come from.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum StoreySource {
    /// The Z grid lines above the base.
    #[default]
    GridZ,
    /// Elevations of the joints assigned to diaphragms (one storey per
    /// diaphragm level, linked to its diaphragm).
    Diaphragms,
    /// Distinct elevations of the structural joints (frame ends and area
    /// corners) above the base.
    JointElevations,
    /// The given elevations (m).
    Elevations(Vec<f64>),
}

impl StoreySource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::GridZ => "Z grid lines",
            Self::Diaphragms => "Diaphragm levels",
            Self::JointElevations => "Joint elevations",
            Self::Elevations(_) => "Elevations",
        }
    }
}

/// Generated storeys with notes on how they were found.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedStoreys {
    /// Base elevation: the bottom of the lowest storey (m).
    pub base: f64,
    pub storeys: Vec<Storey>,
    pub notes: Vec<String>,
}

/// The diaphragm all diaphragm joints within `tol` of `z` share, if they share one.
pub fn diaphragm_at(model: &Model, z: f64, tol: f64) -> Option<DiaphragmId> {
    let ids: BTreeSet<DiaphragmId> = model
        .joints
        .values()
        .filter(|j| (j.position[2] - z).abs() <= tol)
        .filter_map(|j| j.diaphragm)
        .collect();
    if ids.len() == 1 { ids.into_iter().next() } else { None }
}

/// Storeys of `model` from `source`, above `base` (the lowest supported joint
/// when `None`, else the lowest joint). Names are "Storey 1", "Storey 2", …
/// from the bottom up; each storey is linked to the diaphragm its floor's
/// diaphragm joints share.
pub fn generate(model: &Model, source: &StoreySource, base: Option<f64>) -> Result<GeneratedStoreys, String> {
    let mut notes = Vec::new();
    let base = match base {
        Some(b) => {
            notes.push("Base elevation given.".to_string());
            b
        }
        None => match levels::lowest_support(model) {
            Some(b) => {
                notes.push("Base elevation: the lowest supported joint.".to_string());
                b
            }
            None => {
                let b = model.joints.values().map(|j| j.position[2]).min_by(|a, b| a.total_cmp(b)).ok_or("The model has no joints.")?;
                notes.push("Base elevation: the lowest joint (no joint is supported).".to_string());
                b
            }
        },
    };
    let tol = levels::level_tolerance(model);
    let above = |z: &f64| *z > base + tol;
    let elevations: Vec<f64> = match source {
        StoreySource::GridZ => {
            notes.push("Levels: Z grid lines above the base.".into());
            levels::cluster(model.grid.z.iter().copied().filter(above).collect(), tol)
        }
        StoreySource::Diaphragms => {
            notes.push("Levels: elevations of the joints assigned to diaphragms.".into());
            levels::cluster(model.joints.values().filter(|j| j.diaphragm.is_some()).map(|j| j.position[2]).filter(above).collect(), tol)
        }
        StoreySource::JointElevations => {
            notes.push("Levels: distinct elevations of the frame ends and area corners.".into());
            let mut used: BTreeSet<JointId> = BTreeSet::new();
            for f in model.frames.values() {
                used.insert(f.joint_i);
                used.insert(f.joint_j);
            }
            for a in model.areas.values() {
                used.extend(a.joints.iter().copied());
            }
            levels::cluster(used.iter().filter_map(|&id| model.joints.get(id)).map(|j| j.position[2]).filter(above).collect(), tol)
        }
        StoreySource::Elevations(v) => {
            notes.push("Levels: the given elevations.".into());
            if v.iter().any(|z| !z.is_finite()) {
                return Err("An elevation is not a number.".into());
            }
            levels::cluster(v.iter().copied().filter(above).collect(), tol)
        }
    };
    if elevations.is_empty() {
        return Err(format!("No storey level above the base ({}).", source.label().to_lowercase()));
    }
    let mut storeys = Vec::with_capacity(elevations.len());
    let mut below = base;
    for (k, &z) in elevations.iter().enumerate() {
        storeys.push(Storey { diaphragm: diaphragm_at(model, z, tol), ..Storey::new(format!("Storey {}", k + 1), z, z - below) });
        below = z;
    }
    Ok(GeneratedStoreys { base, storeys, notes })
}

/// The storeys drawn on together with storey `k` of `storeys` (bottom up)
/// when drawing on similar floors: its master and the other storeys similar
/// to the same master, without `k` itself.
pub fn similar_group(storeys: &[Storey], k: usize) -> Vec<usize> {
    let Some(me) = storeys.get(k) else { return Vec::new() };
    let master = me.similar_to.clone().unwrap_or_else(|| me.name.clone());
    (0..storeys.len())
        .filter(|&i| i != k && (storeys[i].name == master || storeys[i].similar_to.as_deref() == Some(master.as_str())))
        .collect()
}

/// Checks the "similar to" references of `storeys`: each names another
/// storey of the list that is not itself similar to a third one.
pub fn check_similar(storeys: &[Storey]) -> Result<(), String> {
    for s in storeys {
        let Some(m) = &s.similar_to else { continue };
        if *m == s.name {
            return Err(format!("Storey {} cannot be similar to itself", s.name));
        }
        match storeys.iter().find(|t| t.name == *m) {
            None => return Err(format!("Storey {} is similar to {m}, which does not exist", s.name)),
            Some(t) if t.similar_to.is_some() => {
                return Err(format!("Storey {} is similar to {m}, which is itself similar to another storey: choose the master", s.name));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

impl Model {
    /// The storeys from the bottom up (by elevation).
    pub fn storeys_bottom_up(&self) -> Vec<(StoreyId, &Storey)> {
        let mut v: Vec<(StoreyId, &Storey)> = self.storeys.iter().collect();
        v.sort_by(|a, b| a.1.elevation.total_cmp(&b.1.elevation).then(a.0.cmp(&b.0)));
        v
    }

    /// Bottom of the lowest storey: the building's base (`None` without storeys).
    pub fn storey_base(&self) -> Option<f64> {
        self.storeys.values().map(Storey::bottom).min_by(|a, b| a.total_cmp(b))
    }

    /// Storey elevations from the bottom up.
    pub fn storey_elevations(&self) -> Vec<f64> {
        self.storeys_bottom_up().into_iter().map(|(_, s)| s.elevation).collect()
    }

    /// Replaces every storey by `storeys` (ids of the old ones are not reused).
    pub fn set_storeys(&mut self, storeys: Vec<Storey>) {
        self.storeys.retain(|_, _| false);
        for s in storeys {
            self.storeys.insert(s);
        }
    }

    /// Floor levels from the bottom up: the base (bottom of the lowest
    /// storey) and the storey elevations; empty without storeys.
    pub fn floor_levels(&self) -> Vec<f64> {
        let st = self.storeys_bottom_up();
        let Some((_, first)) = st.first() else { return Vec::new() };
        std::iter::once(first.bottom()).chain(st.iter().map(|(_, s)| s.elevation)).collect()
    }

    /// The storey (index from the bottom) whose floor is at elevation `z`.
    pub fn storey_with_floor_at(&self, z: f64, tol: f64) -> Option<usize> {
        self.storeys_bottom_up().iter().position(|(_, s)| (s.elevation - z).abs() <= tol)
    }

    /// The storey diaphragm, when it still exists.
    pub fn storey_diaphragm(&self, id: StoreyId) -> Option<DiaphragmId> {
        self.storeys.get(id)?.diaphragm.filter(|&d| self.diaphragms.contains(d))
    }

    /// The elevations a grid's storey range covers: from the bottom of its
    /// bottom storey to the top (floor) of its top storey. `None` when the
    /// range names a storey that does not exist (the grid is then not
    /// limited).
    pub fn storey_range_z(&self, r: &crate::model::grid::StoreyRange) -> Option<(f64, f64)> {
        let find = |n: &str| self.storeys.values().find(|s| s.name == n);
        let (b, t) = (find(&r.bottom)?, find(&r.top)?);
        let (lo, hi) = (b.bottom().min(t.bottom()), b.elevation.max(t.elevation));
        Some((lo, hi))
    }

    /// Renames storeys from `old` to `new` names (pairs by position) in the
    /// places that refer to storeys by name: "similar to" masters, grid storey
    /// ranges, and Z grid line labels that carry the old name.
    pub fn follow_storey_renames(&mut self, renames: &[(String, String)]) {
        let renames: Vec<&(String, String)> = renames.iter().filter(|(a, b)| a != b).collect();
        if renames.is_empty() {
            return;
        }
        let to = |n: &str| renames.iter().find(|(a, _)| a == n).map(|(_, b)| b.clone());
        let ids: Vec<StoreyId> = self.storeys.ids().collect();
        for id in ids {
            if let Some(new) = self.storeys[id].similar_to.as_deref().and_then(to) {
                self.storeys[id].similar_to = Some(new);
            }
        }
        let mut grid = self.grid.clone();
        let fix = |r: &mut Option<crate::model::grid::StoreyRange>| {
            if let Some(r) = r {
                for n in [&mut r.bottom, &mut r.top] {
                    if let Some(new) = to(n) {
                        *n = new;
                    }
                }
            }
        };
        fix(&mut grid.storeys);
        for d in grid.systems.iter_mut() {
            fix(&mut d.storeys);
        }
        for s in grid.styles.iter_mut().filter(|s| s.axis == 2) {
            if let Some(new) = s.label.as_deref().and_then(to) {
                s.label = Some(new);
            }
        }
        if grid != self.grid {
            self.grid = grid;
        }
    }

    /// Gives the Z grid line on every floor level the storey's name (the
    /// base level keeps its label); returns how many lines were labelled.
    /// The labels then move with the levels and follow renamed storeys.
    pub fn label_level_lines_with_storeys(&mut self) -> usize {
        let tol = self.merge_tolerance().max(1e-4);
        let mut def = self.grid.global();
        let mut n = 0;
        for (_, s) in self.storeys_bottom_up() {
            if let Some(line) = def.lines[2].iter_mut().find(|l| (l.ordinate - s.elevation).abs() <= tol) {
                if line.label != s.name {
                    line.label = s.name.clone();
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.grid.set_global(&def);
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    #[test]
    fn storeys_from_grid_diaphragms_and_elevations() {
        let mut m = templates::space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        let g = generate(&m, &StoreySource::GridZ, None).unwrap();
        assert_eq!(g.base, 0.0);
        assert_eq!(g.storeys.len(), 3);
        for (k, s) in g.storeys.iter().enumerate() {
            assert_eq!(s.name, format!("Storey {}", k + 1));
            assert!((s.elevation - 3.5 * (k + 1) as f64).abs() < 1e-12);
            assert!((s.height - 3.5).abs() < 1e-12);
            assert!((s.bottom() - 3.5 * k as f64).abs() < 1e-12);
            assert_eq!(s.diaphragm, None);
        }
        assert_eq!(generate(&m, &StoreySource::JointElevations, None).unwrap().storeys, g.storeys);
        assert!(generate(&m, &StoreySource::Diaphragms, None).is_err(), "no diaphragms");
        // Diaphragms at the first two floors.
        let d1 = m.diaphragms.insert(crate::Diaphragm { name: "D1".into() });
        let d2 = m.diaphragms.insert(crate::Diaphragm { name: "D2".into() });
        let ids: Vec<JointId> = m.joints.ids().collect();
        for id in ids {
            let z = m.joints[id].position[2];
            if (z - 3.5).abs() < 1e-9 {
                m.joints[id].diaphragm = Some(d1);
            } else if (z - 7.0).abs() < 1e-9 {
                m.joints[id].diaphragm = Some(d2);
            }
        }
        let d = generate(&m, &StoreySource::Diaphragms, None).unwrap();
        assert_eq!(d.storeys.iter().map(|s| s.diaphragm).collect::<Vec<_>>(), vec![Some(d1), Some(d2)]);
        let grid = generate(&m, &StoreySource::GridZ, None).unwrap();
        assert_eq!(grid.storeys.iter().map(|s| s.diaphragm).collect::<Vec<_>>(), vec![Some(d1), Some(d2), None]);
        let e = generate(&m, &StoreySource::Elevations(vec![10.5, 5.0, -1.0]), Some(0.0)).unwrap();
        assert_eq!(e.storeys.iter().map(|s| (s.elevation, s.height)).collect::<Vec<_>>(), vec![(5.0, 5.0), (10.5, 5.5)]);
        // Kept in the model, sorted by elevation.
        m.set_storeys(e.storeys.into_iter().rev().collect());
        assert_eq!(m.storey_elevations(), vec![5.0, 10.5]);
        assert_eq!(m.storey_base(), Some(0.0));
        m.delete_diaphragm(d1);
        let first = m.storeys_bottom_up()[0].0;
        m.storeys[first].diaphragm = Some(d1);
        assert_eq!(m.storey_diaphragm(first), None, "a deleted diaphragm is not linked");
    }

    #[test]
    fn files_without_storeys_are_unchanged() {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
        let plain = serde_json::to_string(&m).unwrap();
        assert!(!plain.contains("storeys"));
        let g = generate(&m, &StoreySource::GridZ, None).unwrap();
        m.set_storeys(g.storeys);
        let text = serde_json::to_string(&m).unwrap();
        assert!(text.contains("\"storeys\""));
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn storeys_written_before_similar_floors_load_unchanged() {
        // A storey as files wrote it before "similar to" existed.
        let old = r#"{"name":"Storey 1","elevation":3.5,"height":3.5}"#;
        let s: Storey = serde_json::from_str(old).unwrap();
        assert_eq!(s, Storey::new("Storey 1", 3.5, 3.5));
        assert_eq!(serde_json::to_string(&s).unwrap(), old, "written back the same");
        let mut m = Storey::new("Level 2", 7.0, 3.5);
        m.similar_to = Some("Level 1".into());
        let text = serde_json::to_string(&m).unwrap();
        assert!(text.contains("similar_to"));
        assert_eq!(serde_json::from_str::<Storey>(&text).unwrap(), m);
        // Floor levels: the base and the storey elevations.
        let mut model = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
        assert!(model.floor_levels().is_empty(), "no storeys, no floor levels");
        model.set_storeys(generate(&model, &StoreySource::GridZ, None).unwrap().storeys);
        assert_eq!(model.floor_levels(), vec![0.0, 3.5, 7.0]);
        assert_eq!(model.storey_with_floor_at(7.0, 1e-6), Some(1));
        assert_eq!(model.storey_with_floor_at(0.0, 1e-6), None);
    }
}
