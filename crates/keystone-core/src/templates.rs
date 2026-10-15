//! Starter models: quick templates for common structure types.

use crate::ids::*;
use crate::loads::*;
use crate::material::Material;
use crate::model::*;
use crate::mesh::divide_area;
use crate::section::{FrameSection, SectionShape};
use crate::shell::{AreaLoadKind, Diaphragm, ShellKind, ShellSection};
use crate::spectrum::{SpectrumFunction, SpectrumKind};

struct Defaults {
    column: SectionId,
    beam: SectionId,
    brace: SectionId,
    dead: PatternId,
    live: PatternId,
    dead_case: CaseId,
    live_case: CaseId,
}

fn add_defaults(m: &mut Model) -> Defaults {
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    m.materials.insert(Material::concrete("CONC", 28.0e6));
    let column = m.sections.insert(FrameSection::new(
        "COL",
        steel,
        SectionShape::ISection { depth: 0.30, flange_width: 0.30, flange_thickness: 0.019, web_thickness: 0.011 },
    ));
    let beam = m.sections.insert(FrameSection::new(
        "BEAM",
        steel,
        SectionShape::ISection { depth: 0.40, flange_width: 0.18, flange_thickness: 0.0135, web_thickness: 0.0086 },
    ));
    let brace = m.sections.insert(FrameSection::new(
        "PIPE",
        steel,
        SectionShape::Pipe { diameter: 0.114, thickness: 0.006 },
    ));
    let (dead, dead_case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let (live, live_case) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 12, use_pdelta: false } });
    m.options.mass_source.patterns = vec![PatternFactor { pattern: dead, factor: 1.0 }];
    Defaults { column, beam, brace, dead, live, dead_case, live_case }
}

fn add_gravity_combos(m: &mut Model, d: &Defaults) {
    let c1 = m.add_combo("1.4D", ComboType::LinearAdd, &[(ResultSource::Case(d.dead_case), 1.4)]);
    let c2 = m.add_combo(
        "1.2D+1.6L",
        ComboType::LinearAdd,
        &[(ResultSource::Case(d.dead_case), 1.2), (ResultSource::Case(d.live_case), 1.6)],
    );
    m.add_combo(
        "ENVELOPE",
        ComboType::Envelope,
        &[(ResultSource::Combo(c1), 1.0), (ResultSource::Combo(c2), 1.0)],
    );
}

/// Continuous beam along global X with the given span lengths (m).
pub fn continuous_beam(spans: &[f64]) -> Model {
    let mut m = Model::new("Continuous beam");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let d = add_defaults(&mut m);
    let mut x = vec![0.0];
    for s in spans {
        x.push(x.last().unwrap() + s);
    }
    m.grid = GridSystem { x: x.clone(), y: vec![0.0], z: vec![0.0] };
    let joints: Vec<JointId> = x.iter().map(|&xi| m.add_joint([xi, 0.0, 0.0])).collect();
    for (k, &j) in joints.iter().enumerate() {
        m.joints[j].restraint = if k == 0 { restraint::PINNED } else { restraint::ROLLER_Z };
    }
    for w in joints.windows(2) {
        let f = m.add_frame(w[0], w[1], d.beam);
        m.add_frame_load(d.dead, f, FrameLoadKind::uniform(LoadDirection::Gravity, 5.0e3));
        m.add_frame_load(d.live, f, FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3));
    }
    add_gravity_combos(&mut m, &d);
    m
}

/// Plane moment frame in the XZ plane with fixed bases.
pub fn portal_frame_2d(bays: usize, bay_width: f64, stories: usize, story_height: f64) -> Model {
    let mut m = Model::new("2D moment frame");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let d = add_defaults(&mut m);
    m.grid = GridSystem::uniform(bays, bay_width, 0, 1.0, stories, story_height);
    m.grid.y = vec![0.0];
    let (wind, wind_case) = m.add_pattern_with_case("WIND", PatternType::Wind, 0.0);
    let mut grid = vec![vec![JointId(0); stories + 1]; bays + 1];
    for (i, col) in grid.iter_mut().enumerate() {
        for (k, j) in col.iter_mut().enumerate() {
            *j = m.add_joint([i as f64 * bay_width, 0.0, k as f64 * story_height]);
        }
        m.joints[col[0]].restraint = restraint::FIXED;
    }
    for i in 0..=bays {
        for k in 0..stories {
            m.add_frame(grid[i][k], grid[i][k + 1], d.column);
        }
    }
    for k in 1..=stories {
        for i in 0..bays {
            let f = m.add_frame(grid[i][k], grid[i + 1][k], d.beam);
            m.add_frame_load(d.dead, f, FrameLoadKind::uniform(LoadDirection::Gravity, 12.0e3));
            m.add_frame_load(d.live, f, FrameLoadKind::uniform(LoadDirection::Gravity, 9.0e3));
        }
        m.add_joint_load(wind, grid[0][k], [10.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    add_gravity_combos(&mut m, &d);
    m.add_combo(
        "1.2D+1.0W+L",
        ComboType::LinearAdd,
        &[
            (ResultSource::Case(d.dead_case), 1.2),
            (ResultSource::Case(wind_case), 1.0),
            (ResultSource::Case(d.live_case), 1.0),
        ],
    );
    m
}

/// Pratt truss in the XZ plane with pin-ended members.
pub fn pratt_truss_2d(panels: usize, panel_length: f64, height: f64) -> Model {
    let panels = panels.max(2);
    let mut m = Model::new("Pratt truss");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let d = add_defaults(&mut m);
    m.grid = GridSystem::uniform(panels, panel_length, 0, 1.0, 1, height);
    m.grid.y = vec![0.0];
    let bottom: Vec<JointId> =
        (0..=panels).map(|i| m.add_joint([i as f64 * panel_length, 0.0, 0.0])).collect();
    let top: Vec<JointId> =
        (0..=panels).map(|i| m.add_joint([i as f64 * panel_length, 0.0, height])).collect();
    m.joints[bottom[0]].restraint = [true, false, true, false, false, false];
    m.joints[bottom[panels]].restraint = restraint::ROLLER_Z;
    let mut members = Vec::new();
    for i in 0..panels {
        members.push(m.add_frame(bottom[i], bottom[i + 1], d.brace));
        members.push(m.add_frame(top[i], top[i + 1], d.brace));
    }
    for i in 0..=panels {
        members.push(m.add_frame(bottom[i], top[i], d.brace));
    }
    let mid = panels / 2;
    for i in 0..panels {
        // Diagonals slope down toward mid-span (tension under gravity).
        let f = if i < mid { m.add_frame(top[i], bottom[i + 1], d.brace) } else { m.add_frame(bottom[i], top[i + 1], d.brace) };
        members.push(f);
    }
    for f in members {
        m.frames[f].releases = Releases::PINNED;
    }
    for &j in &top[1..panels] {
        m.add_joint_load(d.dead, j, [0.0, 0.0, -20.0e3, 0.0, 0.0, 0.0]);
        m.add_joint_load(d.live, j, [0.0, 0.0, -30.0e3, 0.0, 0.0, 0.0]);
    }
    add_gravity_combos(&mut m, &d);
    m
}

/// Regular 3D building frame: columns at every grid intersection, beams both ways.
pub fn space_frame(nx: usize, dx: f64, ny: usize, dy: f64, stories: usize, dz: f64) -> Model {
    let mut m = Model::new("3D building frame");
    let d = add_defaults(&mut m);
    m.grid = GridSystem::uniform(nx, dx, ny, dy, stories, dz);
    let mut ids = vec![vec![vec![JointId(0); stories + 1]; ny + 1]; nx + 1];
    for (i, plane) in ids.iter_mut().enumerate() {
        for (j, col) in plane.iter_mut().enumerate() {
            for (k, id) in col.iter_mut().enumerate() {
                *id = m.add_joint([i as f64 * dx, j as f64 * dy, k as f64 * dz]);
            }
            m.joints[col[0]].restraint = restraint::FIXED;
        }
    }
    for i in 0..=nx {
        for j in 0..=ny {
            for k in 0..stories {
                m.add_frame(ids[i][j][k], ids[i][j][k + 1], d.column);
            }
        }
    }
    for k in 1..=stories {
        for j in 0..=ny {
            for i in 0..nx {
                let f = m.add_frame(ids[i][j][k], ids[i + 1][j][k], d.beam);
                m.add_frame_load(d.dead, f, FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3));
                m.add_frame_load(d.live, f, FrameLoadKind::uniform(LoadDirection::Gravity, 8.0e3));
            }
        }
        for i in 0..=nx {
            for j in 0..ny {
                let f = m.add_frame(ids[i][j][k], ids[i][j + 1][k], d.beam);
                m.add_frame_load(d.dead, f, FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3));
                m.add_frame_load(d.live, f, FrameLoadKind::uniform(LoadDirection::Gravity, 8.0e3));
            }
        }
    }
    add_gravity_combos(&mut m, &d);
    add_spectrum_cases(&mut m);
    m
}

/// Concrete slab building: the `space_frame` layout plus a 0.2 m shell slab in every
/// bay of every floor (each divided `mesh` x `mesh`), area loads and one rigid
/// diaphragm per floor. Each beam spans one bay as a single frame; the analysis
/// connects it to the slab mesh joints along it.
pub fn slab_building(nx: usize, dx: f64, ny: usize, dy: f64, stories: usize, dz: f64, mesh: usize) -> Model {
    let mut m = Model::new("Slab building");
    let d = add_defaults(&mut m);
    let conc = m.materials.find("CONC").expect("default concrete material");
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", conc, ShellKind::Shell, 0.2));
    m.grid = GridSystem::uniform(nx, dx, ny, dy, stories, dz);
    let mut ids = vec![vec![vec![JointId(0); stories + 1]; ny + 1]; nx + 1];
    for (i, plane) in ids.iter_mut().enumerate() {
        for (j, col) in plane.iter_mut().enumerate() {
            for (k, id) in col.iter_mut().enumerate() {
                *id = m.add_joint([i as f64 * dx, j as f64 * dy, k as f64 * dz]);
            }
            m.joints[col[0]].restraint = restraint::FIXED;
        }
    }
    for i in 0..=nx {
        for j in 0..=ny {
            for k in 0..stories {
                m.add_frame(ids[i][j][k], ids[i][j][k + 1], d.column);
            }
        }
    }
    for k in 1..=stories {
        for j in 0..=ny {
            for i in 0..nx {
                m.add_frame(ids[i][j][k], ids[i + 1][j][k], d.beam);
            }
        }
        for i in 0..=nx {
            for j in 0..ny {
                m.add_frame(ids[i][j][k], ids[i][j + 1][k], d.beam);
            }
        }
        let mut bays = Vec::new();
        for i in 0..nx {
            for j in 0..ny {
                let a = m.add_area(
                    vec![ids[i][j][k], ids[i + 1][j][k], ids[i + 1][j + 1][k], ids[i][j + 1][k]],
                    slab,
                );
                m.add_area_load(d.dead, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1.5e3 });
                m.add_area_load(d.live, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 2.0e3 });
                bays.push(a);
            }
        }
        for a in bays {
            divide_area(&mut m, a, mesh, mesh);
        }
        let dia = m.diaphragms.insert(Diaphragm { name: format!("D{k}") });
        let z = k as f64 * dz;
        for (_, jt) in m.joints.iter_mut() {
            if (jt.position[2] - z).abs() < 1e-6 {
                jt.diaphragm = Some(dia);
            }
        }
    }
    add_gravity_combos(&mut m, &d);
    add_spectrum_cases(&mut m);
    m
}

/// An ASCE 7 design spectrum and response spectrum cases in X and Y using the
/// model's modal case. The scale is 1/R with R = 8 (special moment frame).
fn add_spectrum_cases(m: &mut Model) {
    let Some(modal) = m.cases.find("MODAL") else { return };
    let f = m.spectra.insert(SpectrumFunction { name: "ASCE7".into(), kind: SpectrumKind::Asce7 { sds: 1.0, sd1: 0.6, tl: 8.0 } });
    for (name, direction) in [("RSX", 0), ("RSY", 1)] {
        m.cases.insert(LoadCase {
            name: name.into(),
            kind: LoadCaseKind::ResponseSpectrum {
                modal_case: modal,
                loads: vec![SpectrumLoad { direction, function: f, scale: 1.0 / 8.0 }],
                modal_combination: ModalCombination::Cqc,
                directional_combination: DirectionalCombination::Srss,
                damping: 0.05,
            },
        });
    }
}

/// An empty model with default materials, sections, patterns and cases.
pub fn blank(nx: usize, dx: f64, ny: usize, dy: f64, nz: usize, dz: f64) -> Model {
    let mut m = Model::new("Untitled");
    let d = add_defaults(&mut m);
    add_gravity_combos(&mut m, &d);
    m.grid = GridSystem::uniform(nx, dx, ny, dy, nz, dz);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_validate() {
        for m in [
            continuous_beam(&[6.0, 8.0, 6.0]),
            portal_frame_2d(3, 6.0, 4, 3.5),
            pratt_truss_2d(6, 4.0, 4.0),
            space_frame(2, 6.0, 2, 5.0, 3, 3.5),
            slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2),
        ] {
            let errors: Vec<_> = m.validate().into_iter().filter(|i| i.severity == Severity::Error).collect();
            assert!(errors.is_empty(), "{}: {errors:?}", m.title);
        }
    }

    #[test]
    fn space_frame_counts() {
        let m = space_frame(2, 6.0, 2, 5.0, 3, 3.5);
        assert_eq!(m.joints.len(), 3 * 3 * 4);
        // 9 columns x 3 stories + per story (3x2 + 3x2) beams
        assert_eq!(m.frames.len(), 27 + 3 * 12);
    }

    #[test]
    fn slab_building_counts() {
        let m = slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2);
        // 9 base joints + 5 x 5 joints per floor (2 bays x 2 mesh cells each way)
        assert_eq!(m.joints.len(), 9 + 2 * 25);
        // columns 9 x 2; per floor one beam per bay edge: x-direction 3 lines x 2 bays,
        // y-direction 3 lines x 2 bays (the slab mesh does not split them)
        assert_eq!(m.frames.len(), 18 + 2 * 12);
        assert_eq!(m.areas.len(), 2 * 4 * 4);
        assert_eq!(m.diaphragms.len(), 2);
    }
}
