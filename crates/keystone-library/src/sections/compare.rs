//! Computed against tabulated properties.
//!
//! Keystone computes properties from the nominal plates of a shape, with
//! the root fillets when the table gives the root radius (AISC W, HP, WT:
//! kdes − tf) and the corner radius of a rectangular hollow section when the
//! table gives it (AISC HSS: 2·tdes); toe radii and sloped flanges are not
//! modelled. [`expected`] is the largest difference measured per
//! family on the AISC Shapes Database v16.0 (all 2,299 shapes, see
//! `data/sections/README.md`); the library window marks every property that
//! differs by more than [`SIGNIFICANT`], and for those the tabulated value can
//! be used instead (a General section, [`super::PropertySource::Tabulated`]).

use super::{SectionEntry, ShapeKind};
use keystone_core::SectionShape;

/// A difference above this (5 %) is shown as significant.
pub const SIGNIFICANT: f64 = 0.05;

/// The properties compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Prop {
    Area,
    I33,
    I22,
    J,
    S33,
    S22,
    Z33,
    Z22,
}

impl Prop {
    pub const ALL: [Prop; 8] = [
        Self::Area,
        Self::I33,
        Self::I22,
        Self::J,
        Self::S33,
        Self::S22,
        Self::Z33,
        Self::Z22,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Area => "A",
            Self::I33 => "I33",
            Self::I22 => "I22",
            Self::J => "J",
            Self::S33 => "S33",
            Self::S22 => "S22",
            Self::Z33 => "Z33",
            Self::Z22 => "Z22",
        }
    }
}

/// Largest difference expected for any property of a rectangular hollow
/// section modelled with its corner radius: the AISC v16.0 HSS (outside
/// radius 2·tdes) are within 0.93 % (I of HSS1-1/2X1-1/2X1/4), the rest being
/// the rounding of the tabulated values.
pub const ROUNDED_TUBE: f64 = 0.015;

/// Largest relative difference |computed / tabulated − 1| expected for a
/// property of a family (measured on AISC v16.0, rounded up). Families not in
/// that database (parallel-flange channels) use the nearest measured family.
pub fn expected(kind: ShapeKind, sloped_flanges: bool, prop: Prop) -> f64 {
    use Prop::*;
    use ShapeKind as K;
    let major = matches!(prop, I33 | S33 | Z33);
    match (kind, sloped_flanges) {
        // Exact shapes: only rounding of the tabulated values.
        (K::Rectangle | K::Circle, _) => {
            if prop == J {
                0.02
            } else {
                0.005
            }
        }
        // Pipes: AISC lists A, I, S, Z for the design wall but a few rounded.
        (K::Pipe, _) => 0.04,
        // Rectangular HSS with square corners (a table without the corner
        // radius): worst on small, thick tubes (HSS1-1/2X1-1/2X1/4 with
        // square corners: A +14 %, I +26 %). With the corner radius (AISC:
        // 2·tdes) see [`ROUNDED_TUBE`].
        (K::Tube, _) => match prop {
            Area => 0.15,
            J => 0.04,
            Z33 | Z22 => 0.22,
            _ => 0.27,
        },
        // Parallel-flange I shapes (W, HP, M): fillets; worst on the smallest
        // M shapes (M3X2.9: A −9 %, I33 −9 %, J −49 %).
        (K::I, false) => match prop {
            J => 0.50,
            _ if major => 0.10,
            Area => 0.10,
            _ => 0.03,
        },
        // Sloped-flange I shapes (S, M with sloped flanges): the minor axis
        // with a uniform mean flange thickness is high.
        (K::I, true) => match prop {
            J => 0.30,
            Z22 => 0.12,
            I22 | S22 => 0.25,
            _ => 0.03,
        },
        // Channels (C, MC: all sloped in AISC).
        (K::Channel, _) => match prop {
            J => 0.20,
            Z22 => 0.17,
            I22 | S22 => 0.35,
            _ => 0.03,
        },
        // Tees cut from W and M shapes (WT, MT).
        (K::Tee, false) => match prop {
            J => 0.30,
            Area => 0.05,
            I33 => 0.04,
            _ => 0.03,
        },
        // Tees cut from S shapes (ST).
        (K::Tee, true) => match prop {
            J => 0.30,
            Z22 => 0.12,
            I22 | S22 => 0.25,
            _ => 0.05,
        },
        (K::Angle, _) => match prop {
            J => 0.15,
            Area => 0.02,
            _ => 0.04,
        },
        (K::DoubleAngle, _) => match prop {
            Area => 0.02,
            _ => 0.04,
        },
    }
}

/// Largest relative difference expected for a rolled shape modelled with its
/// root fillets (a table that gives `r`, or the AISC W, HP and WT shapes with
/// r = kdes − tf). Measured on AISC v16.0: W shapes within 1.5 % (J 1.2 %),
/// WT within 1.7 % (J 1.3 %), HP within 2.9 % (J +18 % on HP8X36, mean
/// +3 %); angles with r = kdes − t within 4 % (J 16 %: their toe radii are
/// not modelled). Channels with parallel flanges were not measured (AISC has
/// none): they keep the plate tolerances.
pub fn expected_with_fillets(kind: ShapeKind, prop: Prop) -> Option<f64> {
    use Prop::*;
    use ShapeKind as K;
    Some(match kind {
        K::I => match prop {
            J => 0.20,
            _ => 0.03,
        },
        K::Tee => match prop {
            J => 0.05,
            _ => 0.03,
        },
        K::Angle | K::DoubleAngle => match prop {
            J => 0.17,
            _ => 0.045,
        },
        _ => return None,
    })
}

/// One property: Keystone's computed value against the table's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Check {
    pub prop: Prop,
    pub computed: f64,
    pub tabulated: f64,
    /// Largest difference expected for the family ([`expected`]).
    pub expected: f64,
}

impl Check {
    /// computed / tabulated − 1.
    pub fn difference(&self) -> f64 {
        self.computed / self.tabulated - 1.0
    }

    /// Within what the family is expected to show.
    pub fn as_expected(&self) -> bool {
        self.difference().abs() <= self.expected
    }

    /// Differs by more than [`SIGNIFICANT`]: consider the tabulated value.
    pub fn significant(&self) -> bool {
        self.difference().abs() > SIGNIFICANT
    }
}

/// Every property the entry tabulates, computed against tabulated.
pub fn compare(entry: &SectionEntry) -> Vec<Check> {
    let c = entry.properties();
    let t = &entry.tabulated;
    let (kind, sloped) = (entry.kind(), entry.sloped_flanges);
    let rounded_tube = matches!(entry.shape, SectionShape::Tube { corner_radius, .. } if corner_radius > 0.0);
    let filleted = entry.shape.root_radius() > 0.0;
    let expected = |prop| {
        if rounded_tube {
            ROUNDED_TUBE
        } else if filleted {
            expected_with_fillets(kind, prop).unwrap_or_else(|| expected(kind, sloped, prop))
        } else {
            expected(kind, sloped, prop)
        }
    };
    [
        (Prop::Area, c.area, t.area),
        (Prop::I33, c.i33, t.i33),
        (Prop::I22, c.i22, t.i22),
        (Prop::J, c.torsion, t.torsion),
        (Prop::S33, c.s33, t.s33),
        (Prop::S22, c.s22, t.s22),
        (Prop::Z33, c.z33, t.z33),
        (Prop::Z22, c.z22, t.z22),
    ]
    .into_iter()
    .filter_map(|(prop, computed, tab)| {
        tab.filter(|v| *v > 0.0).map(|tabulated| Check {
            prop,
            computed,
            tabulated,
            expected: expected(prop),
        })
    })
    .collect()
}
