//! Storeys of a building for wind: levels, the joints that take each level's
//! wind force, the tributary wall height of each level and the loaded widths.
//!
//! A level takes the wind on the wall from halfway down to the level below
//! (the base for the lowest level) to halfway up to the level above (the top
//! for the highest level). The wind on the lower half of the lowest storey
//! goes straight into the base and is not applied. The loaded width for wind
//! along X is the storey's plan dimension in Y (and the other way round),
//! unless the definition gives the building's plan dimensions.

use crate::seismic::common::storeys::{base_elevation, cluster, level_tolerance, storey_levels, uses_model_storeys};
use crate::seismic::Direction;
use keystone_core::seismic::LevelSource;
use keystone_core::{DiaphragmId, JointId, Model};
use serde::Serialize;
use std::collections::BTreeSet;

/// A joint with its position.
type Placed = (JointId, [f64; 3]);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindStorey {
    /// "L1" for the lowest level above the base, counting up.
    pub name: String,
    /// Level elevation (m).
    pub elevation: f64,
    /// Height of the level above the base z (m).
    pub height: f64,
    /// Tributary wall from `zone[0]` to `zone[1]` above the base (m).
    pub zone: [f64; 2],
    /// Joints at the level that take the force, with their positions.
    pub joints: Vec<Placed>,
    /// Plan bounds [x, y] of the level's joints (m).
    pub lo: [f64; 2],
    pub hi: [f64; 2],
    /// Loaded width for wind along X (index 0) and along Y (index 1), m:
    /// the plan dimension perpendicular to the wind.
    pub width: [f64; 2],
    /// Plan coordinate [x, y] of the middle of the loaded faces, where the
    /// resultant of the windward and leeward pressures acts.
    pub centre: [f64; 2],
    /// The diaphragm all the level's joints belong to, if they share one.
    pub diaphragm: Option<DiaphragmId>,
}

impl WindStorey {
    /// Height of the tributary wall (m).
    pub fn zone_height(&self) -> f64 {
        self.zone[1] - self.zone[0]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindStoreys {
    /// Base (ground) elevation (m).
    pub base: f64,
    /// Storeys from the bottom up.
    pub storeys: Vec<WindStorey>,
    /// Building plan dimensions [Lx, Ly] (m).
    pub plan: [f64; 2],
    /// Whether the plan dimensions were given rather than taken from the joints.
    pub plan_given: bool,
    /// Notes on how the levels were found.
    pub notes: Vec<String>,
}

impl WindStoreys {
    /// Height of the top level above the base, h (m): the roof height of a flat-roofed building.
    pub fn height(&self) -> f64 {
        self.storeys.last().map_or(0.0, |s| s.height)
    }

    /// Plan dimension perpendicular to wind along `d` (B in ASCE 7, b in EN 1991-1-4).
    pub fn crosswind(&self, d: Direction) -> f64 {
        self.plan[d.perpendicular()]
    }

    /// Plan dimension parallel to wind along `d` (L in ASCE 7, d in EN 1991-1-4).
    pub fn alongwind(&self, d: Direction) -> f64 {
        self.plan[d.index()]
    }
}

/// Joints that carry structure (ends of frames, corners of areas, diaphragm
/// joints) and are not fixed in both horizontal directions.
fn loadable_joints(model: &Model) -> BTreeSet<JointId> {
    let mut set: BTreeSet<JointId> = BTreeSet::new();
    for f in model.frames.values() {
        set.insert(f.joint_i);
        set.insert(f.joint_j);
    }
    for a in model.areas.values() {
        set.extend(a.joints.iter().copied());
    }
    for (id, j) in model.joints.iter() {
        if j.diaphragm.is_some() {
            set.insert(id);
        }
    }
    set.retain(|&id| model.joints.get(id).is_some_and(|j| !(j.restraint[0] && j.restraint[1])));
    set
}

/// Derives the wind storeys of `model`. `plan` overrides the plan dimensions [Lx, Ly].
pub fn storeys(model: &Model, levels: &LevelSource, base: Option<f64>, plan: Option<[f64; 2]>) -> Result<WindStoreys, String> {
    let mut notes = Vec::new();
    let base = base_elevation(model, levels, base, &mut notes, "Base (ground) elevation")?;
    let tol = level_tolerance(model);
    let loadable = loadable_joints(model);
    let above: Vec<Placed> =
        loadable.iter().filter_map(|&id| model.joints.get(id).map(|j| (id, j.position))).filter(|(_, p)| p[2] > base + tol).collect();
    if above.is_empty() {
        return Err("No joint above the base level can take the wind: lower the base level, or check the elevations of the model.".into());
    }
    let elevations: Vec<f64> = match levels {
        LevelSource::Auto if uses_model_storeys(model, levels) => {
            notes.push("Levels: the model's storeys.".into());
            storey_levels(model, base, tol)
        }
        LevelSource::Auto => {
            let with_diaphragm: Vec<f64> = above.iter().filter(|(id, _)| model.joints[*id].diaphragm.is_some()).map(|(_, p)| p[2]).collect();
            if !with_diaphragm.is_empty() {
                notes.push("Levels: elevations of the joints assigned to diaphragms.".into());
                cluster(with_diaphragm, tol)
            } else {
                let grid: Vec<f64> = model.grid.z.iter().copied().filter(|&z| z > base + tol).collect();
                let on_grid = grid.iter().filter(|&&z| above.iter().any(|(_, p)| (p[2] - z).abs() <= tol)).count();
                if !grid.is_empty() && on_grid == grid.len() {
                    notes.push("Levels: Z grid lines above the base (each has joints).".into());
                    cluster(grid, tol)
                } else {
                    notes.push("Levels: distinct elevations of the structural joints above the base.".into());
                    cluster(above.iter().map(|(_, p)| p[2]).collect(), tol)
                }
            }
        }
        LevelSource::GridZ => {
            notes.push("Levels: Z grid lines above the base.".into());
            cluster(model.grid.z.iter().copied().filter(|&z| z > base + tol).collect(), tol)
        }
        LevelSource::User(v) => {
            notes.push("Levels: user elevations.".into());
            cluster(v.iter().copied().filter(|&z| z > base + tol).collect(), tol)
        }
    };
    let mut kept: Vec<(f64, Vec<Placed>)> = Vec::new();
    for z in elevations {
        let joints: Vec<Placed> = above.iter().copied().filter(|(_, p)| (p[2] - z).abs() <= tol).collect();
        if joints.is_empty() {
            notes.push(format!("No structural joint at elevation {z:.3} m: the level is left out."));
        } else {
            kept.push((z, joints));
        }
    }
    if kept.is_empty() {
        return Err("No storey level above the base: every structural joint lies at or below the base level. Lower the base level, or define the storeys (Define › Storeys…).".into());
    }
    // Plan bounds of every level, and of the building.
    let bounds = |joints: &[Placed]| -> ([f64; 2], [f64; 2]) {
        let lo = std::array::from_fn(|c| joints.iter().map(|j| j.1[c]).fold(f64::INFINITY, f64::min));
        let hi = std::array::from_fn(|c| joints.iter().map(|j| j.1[c]).fold(f64::NEG_INFINITY, f64::max));
        (lo, hi)
    };
    let all: Vec<Placed> = kept.iter().flat_map(|k| k.1.iter().copied()).collect();
    let (blo, bhi) = bounds(&all);
    let plan_given = plan.is_some();
    let plan = match plan {
        Some(p) => {
            notes.push(format!("Plan dimensions given: Lx = {:.3} m, Ly = {:.3} m; they are the loaded widths of every storey.", p[0], p[1]));
            p
        }
        None => {
            notes.push("Plan dimensions: extent of the storey joints; each storey is loaded over its own plan extent.".into());
            [bhi[0] - blo[0], bhi[1] - blo[1]]
        }
    };
    let n = kept.len();
    let heights: Vec<f64> = kept.iter().map(|k| k.0 - base).collect();
    let mut out = Vec::new();
    for (k, (elevation, joints)) in kept.into_iter().enumerate() {
        let (lo, hi) = bounds(&joints);
        let width = if plan_given { [plan[1], plan[0]] } else { [hi[1] - lo[1], hi[0] - lo[0]] };
        let centre = if plan_given {
            let n = joints.len() as f64;
            std::array::from_fn(|c| joints.iter().map(|j| j.1[c]).sum::<f64>() / n)
        } else {
            std::array::from_fn(|c| 0.5 * (lo[c] + hi[c]))
        };
        let z0 = if k == 0 { 0.5 * heights[0] } else { 0.5 * (heights[k - 1] + heights[k]) };
        let z1 = if k + 1 == n { heights[k] } else { 0.5 * (heights[k] + heights[k + 1]) };
        let first = model.joints[joints[0].0].diaphragm;
        let diaphragm = first.filter(|_| joints.iter().all(|j| model.joints[j.0].diaphragm == first));
        out.push(WindStorey {
            name: format!("L{}", k + 1),
            elevation,
            height: heights[k],
            zone: [z0, z1],
            joints,
            lo,
            hi,
            width,
            centre,
            diaphragm,
        });
    }
    if !plan_given && out.iter().any(|s| s.width[0] <= 0.0 || s.width[1] <= 0.0) {
        notes.push("A storey has no plan extent in one direction (a planar frame?): give the plan dimensions (loaded widths).".into());
    }
    Ok(WindStoreys { base, storeys: out, plan, plan_given, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn building_levels_zones_and_widths() {
        let m = templates::space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        let s = storeys(&m, &LevelSource::Auto, None, None).unwrap();
        assert_eq!(s.base, 0.0);
        assert_eq!(s.storeys.len(), 3);
        assert_eq!(s.plan, [12.0, 10.0]);
        assert!((s.height() - 10.5).abs() < 1e-12);
        let zones: Vec<[f64; 2]> = s.storeys.iter().map(|st| st.zone).collect();
        assert_eq!(zones, [[1.75, 5.25], [5.25, 8.75], [8.75, 10.5]]);
        for st in &s.storeys {
            assert_eq!(st.joints.len(), 9);
            // Wind along X loads the 10 m face, along Y the 12 m face.
            assert_eq!(st.width, [10.0, 12.0]);
            assert_eq!(st.centre, [6.0, 5.0]);
        }
        assert_eq!(s.crosswind(Direction::X), 10.0);
        assert_eq!(s.alongwind(Direction::X), 12.0);
        // Given plan dimensions override the widths.
        let g = storeys(&m, &LevelSource::User(vec![7.0, 10.5]), None, Some([30.0, 40.0])).unwrap();
        assert_eq!(g.storeys.len(), 2);
        assert_eq!(g.storeys[0].zone, [3.5, 8.75]);
        assert_eq!(g.storeys[1].width, [40.0, 30.0]);
        // A level without joints is left out with a note.
        let e = storeys(&m, &LevelSource::User(vec![5.0, 10.5]), None, None).unwrap();
        assert_eq!(e.storeys.len(), 1);
        assert!(e.notes.iter().any(|n| n.contains("left out")));
        assert!(storeys(&m, &LevelSource::User(vec![-1.0]), None, None).is_err());
    }
}
