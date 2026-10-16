//! Presets for property input: common slab and wall thicknesses, and
//! cracked-section stiffness factors from the design standards, applied
//! through the existing property modifiers.
//!
//! Sources of the stiffness factors:
//! * ACI 318-19 Table 6.6.3.1.1(a) (the same values as ACI 318-14 Table
//!   6.6.3.1.1(a)): moments of inertia permitted for elastic analysis at
//!   factored load level: columns 0.70 Ig, walls uncracked 0.70 Ig, walls
//!   cracked 0.35 Ig, beams 0.35 Ig, flat plates and flat slabs 0.25 Ig; the
//!   area stays 1.0 Ag. Meant for strength (factored) analyses. Not presets
//!   here: 6.6.3.1.2 (0.5 Ig for all members in a factored lateral
//!   analysis) and 6.6.3.2.2 (1.4 times these values for immediate lateral
//!   deflections under service loads).
//! * EN 1998-1:2004 4.3.1(7): "unless a more accurate analysis of the
//!   cracked elements is performed, the elastic flexural and shear stiffness
//!   properties of concrete and masonry elements may be taken to be equal to
//!   one-half of the corresponding stiffness of the uncracked elements": a
//!   seismic-analysis rule. EN 1992-1-1 gives no general factor; using 0.5
//!   in other design situations is engineering judgement and is labelled so.
//!
//! How a factor maps onto the modifiers:
//! * frames: the bending factor goes on I22 and I33 (ACI: A, As and J stay
//!   1.0; EN: "flexural and shear" also puts 0.5 on As2 and As3);
//! * slabs (areas): the bending terms m11, m22, m12;
//! * walls (areas): ACI's wall I is the in-plane bending stiffness, which in
//!   a shell model comes from the membrane terms, so the factor goes on f11,
//!   f22 and f12 (RFEM applies the wall factors to the in-plane stiffness the
//!   same way). This also reduces the wall's axial stiffness, which ACI keeps
//!   at 1.0 Ag: slightly more flexible under gravity than the table intends.

use super::{PropertyModifiers, ShellModifiers};
/// Common slab and wall thicknesses in metres: round millimetres for metric
/// units, whole inches for US units (the values a designer picks from).
pub fn thickness_presets(metric: bool) -> Vec<f64> {
    if metric {
        [100.0, 120.0, 150.0, 160.0, 180.0, 200.0, 220.0, 250.0, 300.0, 350.0, 400.0, 500.0].iter().map(|mm| mm * 1.0e-3).collect()
    } else {
        [4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 14.0, 16.0, 18.0, 24.0].iter().map(|inch| inch * 0.0254).collect()
    }
}

/// What a stiffness preset is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Beam,
    Column,
    Wall,
    Slab,
    /// Any concrete element (EN 1998-1 4.3.1(7)).
    Any,
}

/// A cracked-section stiffness preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StiffnessPreset {
    AciBeam,
    AciColumn,
    AciWallUncracked,
    AciWallCracked,
    AciFlatSlab,
    En1998Cracked,
}

impl StiffnessPreset {
    pub const ALL: [StiffnessPreset; 6] =
        [Self::AciBeam, Self::AciColumn, Self::AciWallUncracked, Self::AciWallCracked, Self::AciFlatSlab, Self::En1998Cracked];

    /// The stiffness factor on the gross section.
    pub fn factor(self) -> f64 {
        match self {
            Self::AciBeam | Self::AciWallCracked => 0.35,
            Self::AciColumn | Self::AciWallUncracked => 0.70,
            Self::AciFlatSlab => 0.25,
            Self::En1998Cracked => 0.5,
        }
    }

    pub fn element(self) -> Element {
        match self {
            Self::AciBeam => Element::Beam,
            Self::AciColumn => Element::Column,
            Self::AciWallUncracked | Self::AciWallCracked => Element::Wall,
            Self::AciFlatSlab => Element::Slab,
            Self::En1998Cracked => Element::Any,
        }
    }

    /// Menu label with the factor and the source.
    pub fn label(self) -> &'static str {
        match self {
            Self::AciBeam => "Beams, cracked 0.35 Ig (ACI 318-19 Table 6.6.3.1.1(a))",
            Self::AciColumn => "Columns 0.70 Ig (ACI 318-19 Table 6.6.3.1.1(a))",
            Self::AciWallUncracked => "Walls, uncracked 0.70 Ig (ACI 318-19 Table 6.6.3.1.1(a))",
            Self::AciWallCracked => "Walls, cracked 0.35 Ig (ACI 318-19 Table 6.6.3.1.1(a))",
            Self::AciFlatSlab => "Flat plates and slabs 0.25 Ig (ACI 318-19 Table 6.6.3.1.1(a))",
            Self::En1998Cracked => "Cracked 0.5 EI and shear (EN 1998-1 4.3.1(7))",
        }
    }

    /// The note shown with the preset: scope and judgement.
    pub fn note(self) -> &'static str {
        match self {
            Self::En1998Cracked => {
                "EN 1998-1 4.3.1(7) allows one-half of the uncracked flexural and shear stiffness in seismic analysis. \
                 Using it in other design situations is engineering judgement (EN 1992-1-1 gives no general factor)."
            }
            Self::AciWallCracked | Self::AciWallUncracked => {
                "ACI 318-19 Table 6.6.3.1.1(a), for strength (factored) analyses. On areas the factor goes on the in-plane \
                 terms f11, f22, f12 (the wall's in-plane bending), which also reduces its axial stiffness (ACI keeps 1.0 Ag)."
            }
            _ => {
                "ACI 318-19 Table 6.6.3.1.1(a), for strength (factored) analyses; A stays 1.0 Ag. For immediate lateral \
                 deflections under service loads 6.6.3.2.2 permits 1.4 times these values."
            }
        }
    }

    /// The presets that apply to frames.
    pub fn for_frames() -> impl Iterator<Item = StiffnessPreset> {
        Self::ALL.into_iter().filter(|p| p.frame_modifiers().is_some())
    }

    /// The presets that apply to areas.
    pub fn for_areas() -> impl Iterator<Item = StiffnessPreset> {
        Self::ALL.into_iter().filter(|p| p.area_modifiers().is_some())
    }

    /// Frame property modifiers for this preset (`None`: not a frame preset).
    pub fn frame_modifiers(self) -> Option<PropertyModifiers> {
        let f = self.factor();
        match self.element() {
            Element::Beam | Element::Column => Some(PropertyModifiers { i22: f, i33: f, ..PropertyModifiers::ONE }),
            Element::Any => Some(PropertyModifiers { i22: f, i33: f, as2: f, as3: f, ..PropertyModifiers::ONE }),
            Element::Wall | Element::Slab => None,
        }
    }

    /// Area stiffness modifiers for this preset (`None`: not an area preset).
    pub fn area_modifiers(self) -> Option<ShellModifiers> {
        let f = self.factor();
        let one = ShellModifiers::ONE;
        match self.element() {
            Element::Slab => Some(ShellModifiers { m11: f, m22: f, m12: f, ..one }),
            Element::Wall => Some(ShellModifiers { f11: f, f22: f, f12: f, ..one }),
            Element::Any => Some(ShellModifiers { f11: f, f22: f, f12: f, m11: f, m22: f, m12: f, v13: f, v23: f, ..one }),
            Element::Beam | Element::Column => None,
        }
    }

    /// Shell section factors (membrane, bending) for this preset.
    pub fn shell_section_factors(self) -> Option<(f64, f64)> {
        let f = self.factor();
        match self.element() {
            Element::Slab => Some((1.0, f)),
            Element::Wall => Some((f, 1.0)),
            Element::Any => Some((f, f)),
            Element::Beam | Element::Column => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_values() {
        let beam = StiffnessPreset::AciBeam.frame_modifiers().unwrap();
        assert_eq!((beam.i22, beam.i33, beam.area, beam.torsion, beam.as2), (0.35, 0.35, 1.0, 1.0, 1.0));
        let col = StiffnessPreset::AciColumn.frame_modifiers().unwrap();
        assert_eq!((col.i22, col.i33), (0.7, 0.7));
        let slab = StiffnessPreset::AciFlatSlab.area_modifiers().unwrap();
        assert_eq!((slab.m11, slab.m22, slab.m12, slab.f11), (0.25, 0.25, 0.25, 1.0));
        let wall = StiffnessPreset::AciWallCracked.area_modifiers().unwrap();
        assert_eq!((wall.f11, wall.f22, wall.f12, wall.m11), (0.35, 0.35, 0.35, 1.0));
        let en = StiffnessPreset::En1998Cracked.frame_modifiers().unwrap();
        assert_eq!((en.i33, en.as2, en.area), (0.5, 0.5, 1.0));
        assert_eq!(StiffnessPreset::for_frames().count(), 3);
        assert_eq!(StiffnessPreset::for_areas().count(), 4);
        assert_eq!(StiffnessPreset::AciFlatSlab.shell_section_factors(), Some((1.0, 0.25)));
        assert!(thickness_presets(true).iter().any(|&t| (t - 0.2).abs() < 1e-12));
        assert!(thickness_presets(false).iter().any(|&t| (t - 8.0 * 0.0254).abs() < 1e-12));
    }
}
