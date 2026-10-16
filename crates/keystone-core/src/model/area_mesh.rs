//! Automatic area meshing settings.
//!
//! An area object stays one object in the model. At analysis time the solver
//! divides it into shell elements as these settings say (see
//! `keystone_solver`'s `analysis/area_mesh` module); results are reported per
//! area object again. Each area may carry its own setting; areas without one
//! use the default in [`crate::AnalysisOptions::area_mesh`]. The default of
//! that default is [`MeshMethod::None`]: every area is one element, as before
//! analysis-time meshing existed, so older models give the same results.

use serde::{Deserialize, Serialize};

/// How an area object is divided into shell elements for the analysis.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum MeshMethod {
    /// No meshing: the area is one shell element (it must have 3 or 4 joints).
    #[default]
    None,
    /// Elements no longer than `size` (m) along every edge.
    MaxSize { size: f64 },
    /// A fixed number of elements: `n12` along edges 1–2 and 3–4 and `n23`
    /// along edges 2–3 and 4–1 of a 4-sided area; `n12` along every edge of a
    /// triangle or polygon.
    Divisions { n12: u32, n23: u32 },
    /// Like [`MeshMethod::MaxSize`], and also cut along the grid lines that
    /// cross the area, so the mesh follows the grid (and the columns and beams
    /// placed on it).
    Auto { size: f64 },
}

impl MeshMethod {
    pub const NAMES: [&'static str; 4] = ["None", "Maximum element size", "Number of divisions", "From grid, frames and areas"];

    /// Index into [`Self::NAMES`].
    pub fn index(&self) -> usize {
        match self {
            Self::None => 0,
            Self::MaxSize { .. } => 1,
            Self::Divisions { .. } => 2,
            Self::Auto { .. } => 3,
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Short description for tables and the properties panel ("max 0.5 m", "4 × 3").
    pub fn describe(&self) -> String {
        match *self {
            Self::None => "none".into(),
            Self::MaxSize { size } => format!("max {} m", trim(size)),
            Self::Divisions { n12, n23 } => format!("{n12} × {n23}"),
            Self::Auto { size } => format!("auto, max {} m", trim(size)),
        }
    }

    /// The target element size, if the method has one.
    pub fn size(&self) -> Option<f64> {
        match *self {
            Self::MaxSize { size } | Self::Auto { size } => Some(size),
            _ => None,
        }
    }

    /// A problem with the values, if any (sizes must be positive, counts at least 1).
    pub fn problem(&self) -> Option<String> {
        match *self {
            Self::MaxSize { size } | Self::Auto { size } if !(size > 0.0 && size.is_finite()) => {
                Some(format!("the maximum element size must be positive (is {size})"))
            }
            Self::Divisions { n12, n23 } if n12 == 0 || n23 == 0 => Some("the number of divisions must be at least 1".into()),
            Self::Divisions { n12, n23 } if n12 > 1000 || n23 > 1000 => Some("at most 1000 divisions per edge".into()),
            _ => None,
        }
    }
}

fn trim(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Meshing of one area (or the model default).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AreaMesh {
    pub method: MeshMethod,
    /// Restrain the joints the mesh creates on an edge in every DOF in which
    /// both corner joints of that edge are restrained (a slab simply supported
    /// along its edges; leave it off for a slab on corner columns).
    #[serde(default, skip_serializing_if = "is_false")]
    pub restrain_edges: bool,
}

impl AreaMesh {
    pub const NONE: AreaMesh = AreaMesh { method: MeshMethod::None, restrain_edges: false };

    pub fn new(method: MeshMethod) -> Self {
        Self { method, restrain_edges: false }
    }

    /// True for "no meshing" without other settings (the default, not written to files).
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }

    pub fn describe(&self) -> String {
        let mut s = self.method.describe();
        if self.restrain_edges && !self.method.is_none() {
            s.push_str(", edges restrained");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Material, Model, Severity, ShellKind, ShellSection};

    #[test]
    fn defaults_are_not_written_and_polygons_need_meshing() {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::concrete("C", 30e6));
        let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
        let pts = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 2.0, 0.0], [2.0, 2.0, 0.0], [2.0, 4.0, 0.0], [0.0, 4.0, 0.0]];
        let js = pts.iter().map(|&p| m.add_joint(p)).collect();
        let a = m.add_area(js, ss);
        let text = serde_json::to_string(&m).unwrap();
        assert!(!text.contains("\"mesh\"") && !text.contains("area_mesh"), "{text}");
        let errors = |m: &Model| m.validate().into_iter().filter(|i| i.severity == Severity::Error).count();
        assert_eq!(errors(&m), 1, "an unmeshed L-shaped area is an error");
        m.options.area_mesh = AreaMesh::new(MeshMethod::MaxSize { size: 0.5 });
        assert_eq!(errors(&m), 0);
        m.options.area_mesh = AreaMesh::NONE;
        m.areas[a].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: 4, n23: 4 }, restrain_edges: true });
        assert_eq!(errors(&m), 0);
        assert_eq!(m.area_mesh(a).method, MeshMethod::Divisions { n12: 4, n23: 4 });
        let back: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.0 }));
        assert!(errors(&m) >= 1);
        assert_eq!(MeshMethod::Auto { size: 0.25 }.describe(), "auto, max 0.25 m");
    }
}
