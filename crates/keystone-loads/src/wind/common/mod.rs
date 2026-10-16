//! What the wind codes share: storeys with tributary walls and loaded widths,
//! the storey forces of a direction, and the patterns (load cases) made from
//! them.

pub mod storeys;

pub use storeys::{WindStorey, WindStoreys};

use crate::seismic::Direction;
use crate::trace::TraceSection;
use serde::Serialize;

/// Wind force on one storey for wind along one direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindStoreyForce {
    /// Index into [`WindStoreys::storeys`].
    pub storey: usize,
    pub name: String,
    /// Height of the level above the base (m).
    pub height: f64,
    /// Tributary wall [bottom, top] above the base (m).
    pub zone: [f64; 2],
    /// Loaded width, perpendicular to the wind (m).
    pub width: f64,
    /// Velocity pressure on the windward wall over the zone (Pa): q̄z (ASCE,
    /// mean over the zone) or the area-weighted qp(ze) (EN).
    pub q_windward: f64,
    /// Velocity pressure of the leeward wall (Pa): qh (ASCE) or qp(ze) of the leeward wall (EN).
    pub q_leeward: f64,
    /// External design pressure on the windward wall (Pa, positive towards the wall).
    pub p_windward: f64,
    /// External design pressure on the leeward wall (Pa, negative = suction).
    pub p_leeward: f64,
    /// Storey force along the wind (N).
    pub force: f64,
    /// Storey shear: the forces at and above the storey (N).
    pub shear: f64,
    /// Minimum design force of ASCE 7-22 27.1.5 on the zone (N); 0 for codes without one.
    pub minimum: f64,
}

/// The storey forces for wind along one direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindDirectionResult {
    pub direction: Direction,
    /// Building dimension perpendicular to the wind, B (ASCE) or b (EN), m.
    pub crosswind: f64,
    /// Building dimension along the wind, L (ASCE) or d (EN), m.
    pub alongwind: f64,
    /// Storey forces bottom-up.
    pub forces: Vec<WindStoreyForce>,
    /// Total applied force (N).
    pub base_shear: f64,
    /// Overturning moment at the base Σ Fx·zx (N·m).
    pub overturning: f64,
    /// Wind on the wall below the lowest tributary zone, which goes straight into the base (N).
    pub below: f64,
    /// Eccentricity of the torsional cases as a fraction of the loaded width
    /// (0.15 for ASCE 7 Fig. 27.3-8, 0.1 for EN 1991-1-4 7.1.2).
    pub eccentricity: f64,
    pub trace: TraceSection,
}

impl WindDirectionResult {
    /// Total minimum force of 27.1.5 (N).
    pub fn minimum_shear(&self) -> f64 {
        self.forces.iter().map(|f| f.minimum).sum()
    }
}

/// Which storey forces a pattern scales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ForceSet {
    /// The code's design wind forces.
    Design,
    /// The minimum design wind load (ASCE 7-22 27.1.5).
    Minimum,
}

/// One generated pattern: factors on the storey forces of each direction
/// and on their torsional moments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindPattern {
    /// Name without the user's prefix, e.g. "X+e".
    pub suffix: String,
    /// The code's load case it belongs to, e.g. "Case 2 (Fig. 27.3-8)".
    pub case: String,
    pub set: ForceSet,
    /// (direction, factor) on the storey forces; a negative factor reverses the wind.
    pub forces: Vec<(Direction, f64)>,
    /// (direction, factor) on the torsional moment Mt = F·e of that
    /// direction's storey forces (e = eccentricity ratio × loaded width);
    /// positive is anticlockwise seen from above (+Z).
    pub torsion: Vec<(Direction, f64)>,
}

impl WindPattern {
    pub fn new(suffix: impl Into<String>, case: impl Into<String>, forces: &[(Direction, f64)], torsion: &[(Direction, f64)]) -> Self {
        Self { suffix: suffix.into(), case: case.into(), set: ForceSet::Design, forces: forces.to_vec(), torsion: torsion.to_vec() }
    }
}

/// Storey shears bottom-up.
pub fn shears(forces: &[f64]) -> Vec<f64> {
    (0..forces.len()).map(|k| forces[k..].iter().sum()).collect()
}

/// The ASCE 7-22 Figure 27.3-8 load cases for the directions given.
/// Cases 3 and 4 need both directions.
pub fn asce7_patterns(directions: &[Direction], cases: [bool; 4], minimum: bool) -> Vec<WindPattern> {
    use Direction::{X, Y};
    let mut out = Vec::new();
    let c1 = "Case 1 (Fig. 27.3-8)";
    let c2 = "Case 2 (Fig. 27.3-8)";
    if cases[0] {
        for &d in directions {
            out.push(WindPattern::new(d.label(), c1, &[(d, 1.0)], &[]));
        }
    }
    if cases[1] {
        for &d in directions {
            out.push(WindPattern::new(format!("{}+e", d.label()), c2, &[(d, 0.75)], &[(d, 0.75)]));
            out.push(WindPattern::new(format!("{}-e", d.label()), c2, &[(d, 0.75)], &[(d, -0.75)]));
        }
    }
    let both = directions.contains(&X) && directions.contains(&Y);
    if both && cases[2] {
        let c3 = "Case 3 (Fig. 27.3-8)";
        out.push(WindPattern::new("XY", c3, &[(X, 0.75), (Y, 0.75)], &[]));
        out.push(WindPattern::new("X-Y", c3, &[(X, 0.75), (Y, -0.75)], &[]));
    }
    if both && cases[3] {
        let c4 = "Case 4 (Fig. 27.3-8)";
        for (name, sy) in [("XY", 1.0), ("X-Y", -1.0)] {
            for (s, sign) in [("+e", 1.0), ("-e", -1.0)] {
                out.push(WindPattern::new(format!("{name}{s}"), c4, &[(X, 0.563), (Y, 0.563 * sy)], &[(X, 0.563 * sign), (Y, 0.563 * sign)]));
            }
        }
    }
    if minimum {
        for &d in directions {
            let mut p = WindPattern::new(format!("min{}", d.label()), "Minimum design wind load (27.1.5)", &[(d, 1.0)], &[]);
            p.set = ForceSet::Minimum;
            out.push(p);
        }
    }
    out
}

/// The EN 1991-1-4 patterns: the force of each direction, with ±e = b/10
/// (7.1.2) when torsion is asked for.
pub fn en1991_patterns(directions: &[Direction], torsion: bool) -> Vec<WindPattern> {
    let mut out = Vec::new();
    for &d in directions {
        if torsion {
            out.push(WindPattern::new(format!("{}+e", d.label()), "Wind with eccentricity e = +b/10 (7.1.2)", &[(d, 1.0)], &[(d, 1.0)]));
            out.push(WindPattern::new(format!("{}-e", d.label()), "Wind with eccentricity e = −b/10 (7.1.2)", &[(d, 1.0)], &[(d, -1.0)]));
        } else {
            out.push(WindPattern::new(d.label(), "Wind (7.2.2)", &[(d, 1.0)], &[]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asce_cases_of_figure_27_3_8() {
        let all = asce7_patterns(&Direction::ALL, [true; 4], true);
        let names: Vec<&str> = all.iter().map(|p| p.suffix.as_str()).collect();
        assert_eq!(names, ["X", "Y", "X+e", "X-e", "Y+e", "Y-e", "XY", "X-Y", "XY+e", "XY-e", "X-Y+e", "X-Y-e", "minX", "minY"]);
        // Case 2: 75 % with ±0.75·F·e.
        assert_eq!(all[2].forces, [(Direction::X, 0.75)]);
        assert_eq!(all[3].torsion, [(Direction::X, -0.75)]);
        // Case 4: 56.3 % in both directions with both torsional parts of one sign.
        assert_eq!(all[10].forces, [(Direction::X, 0.563), (Direction::Y, -0.563)]);
        assert_eq!(all[10].torsion, [(Direction::X, 0.563), (Direction::Y, 0.563)]);
        assert_eq!(all[13].set, ForceSet::Minimum);
        // One direction: no cases 3 and 4.
        let x = asce7_patterns(&[Direction::X], [true; 4], false);
        assert_eq!(x.len(), 3);
        assert_eq!(en1991_patterns(&Direction::ALL, true).len(), 4);
        assert_eq!(en1991_patterns(&[Direction::Y], false)[0].suffix, "Y");
        assert_eq!(shears(&[1.0, 2.0, 3.0]), [6.0, 5.0, 3.0]);
    }
}
