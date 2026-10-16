//! Storeys of a model for the equivalent lateral force methods: levels,
//! seismic mass per level, centres of mass, plan dimensions and diaphragms.
//!
//! The mass of every joint comes from the solver's mass source
//! ([`keystone_solver::joint_masses`]: element self mass, joint masses and the
//! gravity loads of the mass-source patterns divided by g), so the storey
//! weights are exactly what modal analysis uses. Each joint above the base is
//! lumped into its nearest level; joints at or below the base, and the
//! directions in which a joint is restrained or inactive, carry no seismic mass.
//!
//! With the automatic level source and storeys defined in the model, the
//! levels are the storey elevations and the base is the bottom of the lowest
//! storey (the level rules are shared with the storeys:
//! [`keystone_core::model::storeys::levels`]).

use keystone_core::seismic::LevelSource;
use keystone_core::{DiaphragmId, GRAVITY, JointId, Model};
use serde::Serialize;

/// Horizontal direction of a seismic load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Direction {
    X,
    Y,
}

impl Direction {
    pub const ALL: [Direction; 2] = [Self::X, Self::Y];

    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
        }
    }

    /// Index of the plan coordinate perpendicular to the direction.
    pub fn perpendicular(self) -> usize {
        1 - self.index()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
        }
    }
}

/// A joint of a storey with its seismic mass in X and Y (kg).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyJoint {
    pub joint: JointId,
    pub position: [f64; 3],
    pub mass: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Storey {
    /// "L1" for the lowest level above the base, counting up.
    pub name: String,
    /// Level elevation (m).
    pub elevation: f64,
    /// Height above the base hx (m).
    pub height: f64,
    /// Seismic mass in X and Y (kg).
    pub mass: [f64; 2],
    /// Centre of mass in plan [x, y] (m), per direction of the mass.
    pub centre_of_mass: [[f64; 2]; 2],
    /// Plan dimensions [Lx, Ly] of the floor (extent of the joints at the level).
    pub extent: [f64; 2],
    /// Joints carrying the storey's mass.
    pub joints: Vec<StoreyJoint>,
    /// The diaphragm all the storey's mass joints belong to, if they share one.
    pub diaphragm: Option<DiaphragmId>,
}

impl Storey {
    /// Seismic weight in a direction, W = m·g (N).
    pub fn weight(&self, d: Direction) -> f64 {
        self.mass[d.index()] * GRAVITY
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Storeys {
    /// Base elevation (m).
    pub base: f64,
    /// Storeys from the bottom up.
    pub storeys: Vec<Storey>,
    /// Seismic mass at or below the base, which carries no load (kg).
    pub mass_below: f64,
    /// How the levels were found, joints that were lumped, ignored masses.
    pub notes: Vec<String>,
}

impl Storeys {
    /// Total seismic mass in a direction (kg).
    pub fn mass(&self, d: Direction) -> f64 {
        self.storeys.iter().map(|s| s.mass[d.index()]).sum()
    }

    /// Height of the top level above the base (m).
    pub fn height(&self) -> f64 {
        self.storeys.last().map_or(0.0, |s| s.height)
    }
}

pub use keystone_core::model::storeys::levels::{cluster, level_tolerance, lowest_support};

/// True when the levels come from the model's storeys: an automatic level
/// source on a model with storeys.
pub fn uses_model_storeys(model: &Model, levels: &LevelSource) -> bool {
    matches!(levels, LevelSource::Auto) && !model.storeys.is_empty()
}

/// The base elevation: given, else the bottom of the lowest storey (when
/// the levels come from the storeys), else the lowest supported joint; with a
/// note on where it came from.
pub fn base_elevation(model: &Model, levels: &LevelSource, base: Option<f64>, notes: &mut Vec<String>, what: &str) -> Result<f64, String> {
    if let Some(b) = base {
        notes.push(format!("{what} given."));
        return Ok(b);
    }
    if uses_model_storeys(model, levels) {
        if let Some(b) = model.storey_base() {
            notes.push(format!("{what}: the bottom of the lowest storey."));
            return Ok(b);
        }
    }
    let b = lowest_support(model).ok_or("No joint is supported: the base level cannot be found.")?;
    notes.push(format!("{what}: the lowest supported joint."));
    Ok(b)
}

/// Storey elevations above the base, when the levels come from the storeys.
pub fn storey_levels(model: &Model, base: f64, tol: f64) -> Vec<f64> {
    cluster(model.storey_elevations().into_iter().filter(|&z| z > base + tol).collect(), tol)
}

/// Derives the storeys of `model` with the joint masses `masses` (from
/// [`keystone_solver::joint_masses`]).
pub fn storeys(model: &Model, levels: &LevelSource, base: Option<f64>, masses: &[(JointId, [f64; 6])]) -> Result<Storeys, String> {
    let mut notes = Vec::new();
    let base = base_elevation(model, levels, base, &mut notes, "Base elevation")?;
    let tol = level_tolerance(model);
    let active = model.options.active_dofs;
    // Seismic mass per joint in X and Y above the base.
    let mut mass_joints: Vec<StoreyJoint> = Vec::new();
    let mut ignored_below = 0.0;
    for &(id, m) in masses {
        let Some(j) = model.joints.get(id) else { continue };
        if j.position[2] <= base + tol {
            ignored_below += m[0].max(m[1]);
            continue;
        }
        let mass: [f64; 2] = std::array::from_fn(|d| if active[d] && !j.restraint[d] { m[d] } else { 0.0 });
        if mass[0] > 0.0 || mass[1] > 0.0 {
            mass_joints.push(StoreyJoint { joint: id, position: j.position, mass });
        }
    }
    if mass_joints.is_empty() {
        return Err("No mass above the base: check the mass source (Analysis options).".into());
    }
    let elevations: Vec<f64> = match levels {
        LevelSource::Auto if uses_model_storeys(model, levels) => {
            notes.push("Levels: the model's storeys; other masses are lumped to the nearest level.".into());
            storey_levels(model, base, tol)
        }
        LevelSource::Auto => {
            let with_diaphragm: Vec<f64> = mass_joints
                .iter()
                .filter(|sj| model.joints[sj.joint].diaphragm.is_some())
                .map(|sj| sj.position[2])
                .collect();
            if with_diaphragm.is_empty() {
                notes.push("Levels: distinct elevations of the joints carrying mass.".into());
                cluster(mass_joints.iter().map(|sj| sj.position[2]).collect(), tol)
            } else {
                notes.push("Levels: elevations of the joints assigned to diaphragms; other masses are lumped to the nearest level.".into());
                cluster(with_diaphragm, tol)
            }
        }
        LevelSource::GridZ => {
            notes.push("Levels: Z grid lines above the base; masses are lumped to the nearest level.".into());
            cluster(model.grid.z.iter().copied().filter(|&z| z > base + tol).collect(), tol)
        }
        LevelSource::User(v) => {
            notes.push("Levels: user elevations; masses are lumped to the nearest level.".into());
            cluster(v.iter().copied().filter(|&z| z > base + tol).collect(), tol)
        }
    };
    if elevations.is_empty() {
        return Err("No storey level above the base: every joint with mass lies at or below the base level. Lower the base level, or define the storeys (Define › Storeys…).".into());
    }
    let mut groups: Vec<Vec<StoreyJoint>> = vec![Vec::new(); elevations.len()];
    let mut lumped = 0usize;
    for sj in mass_joints {
        let z = sj.position[2];
        let (k, dz) = elevations
            .iter()
            .enumerate()
            .map(|(k, &e)| (k, (e - z).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("levels not empty");
        if dz > tol {
            lumped += 1;
        }
        groups[k].push(sj);
    }
    if lumped > 0 {
        notes.push(format!("{lumped} joint(s) with mass between levels were lumped to the nearest level."));
    }
    let mut out = Vec::new();
    for (k, (elevation, joints)) in elevations.into_iter().zip(groups).enumerate() {
        if joints.is_empty() {
            notes.push("A level without mass is left out.".to_string());
            continue;
        }
        let mass: [f64; 2] = std::array::from_fn(|d| joints.iter().map(|j| j.mass[d]).sum());
        let centre_of_mass: [[f64; 2]; 2] = std::array::from_fn(|d| {
            if mass[d] > 0.0 {
                std::array::from_fn(|c| joints.iter().map(|j| j.mass[d] * j.position[c]).sum::<f64>() / mass[d])
            } else {
                let n = joints.len() as f64;
                std::array::from_fn(|c| joints.iter().map(|j| j.position[c]).sum::<f64>() / n)
            }
        });
        // Plan extent of every joint at the level (the floor), or of the mass joints.
        let at_level: Vec<[f64; 3]> = model.joints.values().map(|j| j.position).filter(|p| (p[2] - elevation).abs() <= tol).collect();
        let points: Vec<[f64; 3]> = if at_level.len() >= 2 { at_level } else { joints.iter().map(|j| j.position).collect() };
        let extent: [f64; 2] = std::array::from_fn(|c| {
            let lo = points.iter().map(|p| p[c]).fold(f64::INFINITY, f64::min);
            let hi = points.iter().map(|p| p[c]).fold(f64::NEG_INFINITY, f64::max);
            hi - lo
        });
        let first = model.joints[joints[0].joint].diaphragm;
        let diaphragm = first.filter(|_| joints.iter().all(|j| model.joints[j.joint].diaphragm == first));
        out.push(Storey {
            name: format!("L{}", k + 1),
            elevation,
            height: elevation - base,
            mass,
            centre_of_mass,
            extent,
            joints,
            diaphragm,
        });
    }
    // Renumber after empty levels were left out.
    for (k, s) in out.iter_mut().enumerate() {
        s.name = format!("L{}", k + 1);
    }
    Ok(Storeys { base, storeys: out, mass_below: ignored_below, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn building_storeys_from_mass_source() {
        let m = templates::space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        let masses = keystone_solver::joint_masses(&m).unwrap();
        let s = storeys(&m, &LevelSource::Auto, None, &masses).unwrap();
        assert_eq!(s.base, 0.0);
        assert_eq!(s.storeys.len(), 3);
        for (k, st) in s.storeys.iter().enumerate() {
            assert!((st.height - 3.5 * (k + 1) as f64).abs() < 1e-9);
            assert_eq!(st.joints.len(), 9);
            assert!((st.extent[0] - 12.0).abs() < 1e-9 && (st.extent[1] - 10.0).abs() < 1e-9);
            // Symmetric plan: the centre of mass is the plan centre.
            assert!((st.centre_of_mass[0][0] - 6.0).abs() < 1e-9 && (st.centre_of_mass[0][1] - 5.0).abs() < 1e-9);
        }
        // The roof carries half the columns of a floor.
        assert!(s.storeys[2].mass[0] < s.storeys[1].mass[0]);
        // Every mass above the base is in a storey.
        let total: f64 = masses.iter().filter(|(j, _)| m.joints[*j].position[2] > 0.0).map(|(_, v)| v[0]).sum();
        assert!((s.mass(Direction::X) - total).abs() < 1e-6 * total);
        // User levels lump the masses.
        let one = storeys(&m, &LevelSource::User(vec![10.5]), None, &masses).unwrap();
        assert_eq!(one.storeys.len(), 1);
        assert!((one.mass(Direction::Y) - total).abs() < 1e-6 * total);
        assert!(one.notes.iter().any(|n| n.contains("lumped")));
    }
}
