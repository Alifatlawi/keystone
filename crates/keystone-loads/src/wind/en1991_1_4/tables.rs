//! EN 1991-1-4:2005 tables with recommended values (Nationally Determined
//! Parameters may change them; the inputs that are NDPs are editable).

use keystone_core::wind::TerrainCategory;

/// Roughness length z0 of terrain category II (m), expression 4.5.
pub const Z0_II: f64 = 0.05;
/// Upper limit of the profile, zmax = 200 m (4.3.2).
pub const ZMAX: f64 = 200.0;

/// Roughness length z0 and minimum height zmin (m), Table 4.1.
pub fn terrain(t: TerrainCategory) -> (f64, f64) {
    match t {
        TerrainCategory::Zero => (0.003, 1.0),
        TerrainCategory::I => (0.01, 1.0),
        TerrainCategory::II => (0.05, 2.0),
        TerrainCategory::III => (0.3, 5.0),
        TerrainCategory::IV => (1.0, 10.0),
    }
}

/// Zones of vertical walls of rectangular-plan buildings (Figure 7.5):
/// A, B, C on the side walls, D windward, E leeward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    A,
    B,
    C,
    D,
    E,
}

impl Zone {
    pub const ALL: [Zone; 5] = [Self::A, Self::B, Self::C, Self::D, Self::E];

    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
        }
    }
}

/// External pressure coefficients cpe,10 of Table 7.1 at h/d = 5, 1 and ≤ 0.25.
const CPE10: [(f64, [f64; 5]); 3] = [
    (5.0, [-1.2, -0.8, -0.5, 0.8, -0.7]),
    (1.0, [-1.2, -0.8, -0.5, 0.8, -0.5]),
    (0.25, [-1.2, -0.8, -0.5, 0.7, -0.3]),
];

/// cpe,10 of a zone for the ratio h/d (Table 7.1), interpolated linearly
/// between the tabulated ratios; below 0.25 the 0.25 values, above 5 the 5
/// values (for h/d > 5 the code points to 7.6–7.8 and 7.9.2).
pub fn cpe10(zone: Zone, h_over_d: f64) -> f64 {
    let k = zone as usize;
    let r = h_over_d;
    if r >= CPE10[0].0 {
        return CPE10[0].1[k];
    }
    if r <= CPE10[2].0 {
        return CPE10[2].1[k];
    }
    let (hi, lo) = if r >= CPE10[1].0 { (CPE10[0], CPE10[1]) } else { (CPE10[1], CPE10[2]) };
    lo.1[k] + (hi.1[k] - lo.1[k]) * (r - lo.0) / (hi.0 - lo.0)
}

/// Factor for the lack of correlation between windward and leeward
/// pressures (7.2.2(3) note): 0.85 for h/d ≤ 1, 1 for h/d ≥ 5, linear between.
pub fn correlation_factor(h_over_d: f64) -> f64 {
    if h_over_d <= 1.0 {
        0.85
    } else if h_over_d >= 5.0 {
        1.0
    } else {
        0.85 + 0.15 * (h_over_d - 1.0) / 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_7_1_interpolation() {
        assert_eq!(cpe10(Zone::D, 1.0), 0.8);
        assert_eq!(cpe10(Zone::E, 1.0), -0.5);
        assert_eq!(cpe10(Zone::E, 0.1), -0.3);
        assert_eq!(cpe10(Zone::D, 0.25), 0.7);
        assert_eq!(cpe10(Zone::E, 8.0), -0.7);
        // h/d = 0.625: halfway between 0.25 and 1.
        assert!((cpe10(Zone::D, 0.625) - 0.75).abs() < 1e-12);
        assert!((cpe10(Zone::E, 0.625) - -0.4).abs() < 1e-12);
        // h/d = 3: halfway between 1 and 5.
        assert!((cpe10(Zone::E, 3.0) - -0.6).abs() < 1e-12);
        assert_eq!(cpe10(Zone::D, 3.0), 0.8);
        for z in [Zone::A, Zone::B, Zone::C] {
            assert_eq!(cpe10(z, 0.1), cpe10(z, 10.0));
        }
        assert_eq!(cpe10(Zone::A, 2.0), -1.2);
    }

    #[test]
    fn correlation() {
        assert_eq!(correlation_factor(0.5), 0.85);
        assert_eq!(correlation_factor(1.0), 0.85);
        assert!((correlation_factor(3.0) - 0.925).abs() < 1e-12);
        assert_eq!(correlation_factor(5.0), 1.0);
        assert_eq!(correlation_factor(7.0), 1.0);
    }
}
