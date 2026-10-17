//! What the wind codes share: storeys with tributary walls and loaded widths,
//! the storey forces of a direction, and the patterns (load cases) made from
//! them.

pub mod roof;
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
    /// Storey force of the torsional load distribution (N): EN 1991-1-4
    /// Figure 7.1 (zone D triangular); equal to `force` for ASCE 7.
    pub torsional_force: f64,
    /// Torsional moment of the storey for a pattern factor of 1 (N·m):
    /// F·0.15·B for ASCE 7 (Figure 27.3-8 multiplies it by 0.75 or 0.563),
    /// the moment of the Figure 7.1 distribution about the face centre for EN 1991-1-4;
    /// for the ASCE 7-22 envelope procedure the moment of the end zones of
    /// Load Case 1 or 2 with the windward corner at the + side.
    pub torsion: f64,
    /// ASCE 7-22 envelope procedure: the torsional moment of Load Case 3 or
    /// 4 (Figure 28.3-2) with the windward corner at the + side (N·m); its
    /// storey force is `torsional_force`.
    pub envelope_torsion: f64,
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
    /// Gust-effect factor G (ASCE 7) or structural factor cs·cd (EN 1991-1-4) of the direction.
    pub factor: f64,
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
    /// The forces of the torsional pressure distribution (EN 1991-1-4 Figure 7.1).
    Torsional,
    /// The torsional load cases 3 and 4 of the ASCE 7-22 envelope procedure
    /// (Figure 28.3-2): `torsional_force` with `envelope_torsion`.
    EnvelopeTorsional,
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
    /// (direction, factor) on the torsional moments [`WindStoreyForce::torsion`]
    /// of that direction; positive is anticlockwise seen from above (+Z).
    pub torsion: Vec<(Direction, f64)>,
    /// The roof pressures that act with the walls in this pattern.
    pub roof: Option<RoofCase>,
}

/// Which roof pressures a pattern carries: wind along `direction` blowing
/// towards +`direction` (`sign` +1) or −`direction` (−1), the code's
/// variant (two Cp values, four EN combinations, …) and the sign of the
/// internal pressure (+1, −1, or 0 for none).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RoofCase {
    pub direction: Direction,
    pub sign: f64,
    pub variant: usize,
    pub internal: i8,
}

impl WindPattern {
    pub fn new(suffix: impl Into<String>, case: impl Into<String>, forces: &[(Direction, f64)], torsion: &[(Direction, f64)]) -> Self {
        Self { suffix: suffix.into(), case: case.into(), set: ForceSet::Design, forces: forces.to_vec(), torsion: torsion.to_vec(), roof: None }
    }
}

/// Replaces the patterns with the full wall forces of each direction (the
/// first pattern per direction whose forces are exactly that direction with
/// factor 1 and no torsion) by one pattern per wind sign, roof variant and
/// internal pressure sign, carrying the roof pressures. `variants[d]` is
/// the number of roof variants for (direction index, sign index 0 = +, 1 = −).
pub fn with_roof_patterns(patterns: Vec<WindPattern>, variants: &dyn Fn(Direction, usize) -> usize, internal: bool, roof_case: &str) -> Vec<WindPattern> {
    let mut out = Vec::new();
    for p in patterns {
        let full = p.set == ForceSet::Design && p.torsion.is_empty() && p.forces.len() == 1 && p.forces[0].1 == 1.0;
        if !full {
            out.push(p);
            continue;
        }
        let d = p.forces[0].0;
        for (si, sign) in [1.0, -1.0].into_iter().enumerate() {
            let nv = variants(d, si).max(1);
            for v in 0..nv {
                let ints: &[i8] = if internal { &[1, -1] } else { &[0] };
                for &i in ints {
                    let suffix = format!(
                        "{}{}{}{}",
                        if sign < 0.0 { "-" } else { "" },
                        d.label(),
                        if nv > 1 { ((b'a' + v as u8) as char).to_string() } else { String::new() },
                        match i {
                            1 => "+i",
                            -1 => "-i",
                            _ => "",
                        }
                    );
                    let case = format!(
                        "{} with roof pressures{}{}, wind towards {}{}",
                        p.case,
                        if nv > 1 { format!(", variant {}", (b'a' + v as u8) as char) } else { String::new() },
                        match i {
                            1 => ", internal pressure +",
                            -1 => ", internal pressure −",
                            _ => "",
                        },
                        if sign < 0.0 { "−" } else { "+" },
                        d.label()
                    );
                    out.push(WindPattern {
                        suffix,
                        case: format!("{case} ({roof_case})"),
                        set: ForceSet::Design,
                        forces: vec![(d, sign)],
                        torsion: Vec::new(),
                        roof: Some(RoofCase { direction: d, sign, variant: v, internal: i }),
                    });
                }
            }
        }
    }
    out
}

/// The envelope procedure's patterns with roof pressures: every Load Case
/// 1/2 and torsional 3/4 pattern carries the roof zones of its wind sense
/// and windward corner ([`RoofCase::variant`]: 0/1 the basic case with the
/// corner at the +/− end, 2/3 the torsional case), once per internal
/// pressure sign when `internal`; the minimum load (28.3.6) stays on the
/// walls.
pub fn with_envelope_roof_patterns(patterns: Vec<WindPattern>, internal: bool) -> Vec<WindPattern> {
    let mut out = Vec::new();
    for p in patterns {
        let roofed = matches!(p.set, ForceSet::Design | ForceSet::EnvelopeTorsional) && p.forces.len() == 1 && p.torsion.len() == 1;
        if !roofed {
            out.push(p);
            continue;
        }
        let (d, ws) = p.forces[0];
        let corner = p.torsion[0].1 * ws;
        let variant = usize::from(corner < 0.0) + if p.set == ForceSet::EnvelopeTorsional { 2 } else { 0 };
        let ints: &[i8] = if internal { &[1, -1] } else { &[0] };
        for &i in ints {
            let mut q = p.clone();
            q.suffix = format!("{}{}", p.suffix, ["", "+i", "-i"][match i {
                1 => 1,
                -1 => 2,
                _ => 0,
            }]);
            q.case = format!(
                "{} with roof pressures{}",
                p.case,
                match i {
                    1 => ", internal pressure +",
                    -1 => ", internal pressure −",
                    _ => "",
                }
            );
            q.roof = Some(RoofCase { direction: d, sign: ws, variant, internal: i });
            out.push(q);
        }
    }
    out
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

/// The ASCE 7-22 envelope procedure patterns (Chapter 28): for each
/// direction the wind in both senses with the windward corner at either end
/// (the end zones' moment with both signs), Load Case 1 or 2; the torsional
/// Load Cases 3 or 4 likewise; the minimum load of 28.3.6.
pub fn asce7_envelope_patterns(directions: &[Direction], torsion: bool, minimum: bool) -> Vec<WindPattern> {
    let mut out = Vec::new();
    let sets: &[(ForceSet, &str, &str)] = if torsion {
        &[(ForceSet::Design, "", "Load case 1/2 (Fig. 28.3-1)"), (ForceSet::EnvelopeTorsional, "T", "Torsional load case 3/4 (Fig. 28.3-2)")]
    } else {
        &[(ForceSet::Design, "", "Load case 1/2 (Fig. 28.3-1)")]
    };
    for &(set, tag, case) in sets {
        for &d in directions {
            for (w, ws) in [("", 1.0), ("-", -1.0)] {
                for (c, cs) in [("a", 1.0), ("b", -1.0)] {
                    let mut p = WindPattern::new(format!("{w}{}{tag}{c}", d.label()), format!("{case}, end zones at the {} end", if c == "a" { "+" } else { "−" }), &[(d, ws)], &[(d, ws * cs)]);
                    p.set = set;
                    out.push(p);
                }
            }
        }
    }
    if minimum {
        for &d in directions {
            let mut p = WindPattern::new(format!("min{}", d.label()), "Minimum design wind load (28.3.6)", &[(d, 1.0)], &[]);
            p.set = ForceSet::Minimum;
            out.push(p);
        }
    }
    out
}

/// The EN 1991-1-4 patterns: the uniform wall pressures of each direction
/// (7.2.2) and, when torsion is asked for, the torsional distribution of
/// Figure 7.1 (7.1.2(2) note a) with the zone D triangle rising to either side.
pub fn en1991_patterns(directions: &[Direction], torsion: bool) -> Vec<WindPattern> {
    let mut out = Vec::new();
    for &d in directions {
        out.push(WindPattern::new(d.label(), "Wind, zones D and E (7.2.2)", &[(d, 1.0)], &[]));
    }
    if torsion {
        for &d in directions {
            for (s, sign) in [("+T", 1.0), ("-T", -1.0)] {
                let mut p = WindPattern::new(format!("{}{s}", d.label()), "Torsion, Figure 7.1 (7.1.2)", &[(d, 1.0)], &[(d, sign)]);
                p.set = ForceSet::Torsional;
                out.push(p);
            }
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
        let en: Vec<String> = en1991_patterns(&Direction::ALL, true).into_iter().map(|p| p.suffix).collect();
        assert_eq!(en, ["X", "Y", "X+T", "X-T", "Y+T", "Y-T"]);
        assert_eq!(en1991_patterns(&[Direction::Y], false)[0].suffix, "Y");
        assert_eq!(en1991_patterns(&[Direction::Y], true)[2].set, ForceSet::Torsional);
        assert_eq!(shears(&[1.0, 2.0, 3.0]), [6.0, 5.0, 3.0]);
    }
}
