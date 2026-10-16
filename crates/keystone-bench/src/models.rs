//! Deterministic benchmark models.
//!
//! Every model is built through the public model API (`Model::add_joint`,
//! `add_frame`, `add_area`, ...) so the build stage measures the same calls the
//! app, the templates and the file importers use. Sizes are chosen so the
//! number of equations lands close to a round target; [`nominal_equations`]
//! gives the exact count without running the analysis.

use keystone_core::{
    AreaLoadKind, ComboType, Diaphragm, FrameLoadKind, FrameSection, JointId, LoadCase,
    LoadCaseKind, LoadDirection, Material, Model, PatternFactor, PatternType, ResultSource,
    SectionId, SectionShape, ShellKind, ShellSection, restraint,
};

/// The structural system of a benchmark model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Steel moment frame: columns at every grid point, beams both ways, fixed bases.
    SteelFrame {
        bays_x: usize,
        bays_y: usize,
        storeys: usize,
    },
    /// Concrete building: columns and beams on the grid, a shell slab on every
    /// floor meshed `mesh` x `mesh` per bay, one rigid diaphragm per floor.
    SlabBuilding {
        bays_x: usize,
        bays_y: usize,
        storeys: usize,
        mesh: usize,
    },
    /// The same building drawn with one slab area per bay, meshed `mesh` x
    /// `mesh` at analysis time (`AreaMesh` maximum size = bay / mesh): the
    /// same analysis model, so the difference to `SlabBuilding` is the cost
    /// of the automatic meshing.
    MeshedSlabBuilding {
        bays_x: usize,
        bays_y: usize,
        storeys: usize,
        mesh: usize,
    },
}

/// One named benchmark model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    pub name: &'static str,
    pub kind: Kind,
    /// Round size the model aims at (equations).
    pub target_equations: usize,
    /// Part of the `--quick` set (run in CI).
    pub quick: bool,
    /// Only run with `--large`.
    pub large: bool,
}

impl Spec {
    pub fn describe(&self) -> String {
        match self.kind {
            Kind::SteelFrame {
                bays_x,
                bays_y,
                storeys,
            } => {
                format!("steel frame {bays_x}x{bays_y} bays, {storeys} storeys")
            }
            Kind::SlabBuilding {
                bays_x,
                bays_y,
                storeys,
                mesh,
            } => {
                format!(
                    "concrete slab building {bays_x}x{bays_y} bays, {storeys} storeys, mesh {mesh}x{mesh}"
                )
            }
            Kind::MeshedSlabBuilding {
                bays_x,
                bays_y,
                storeys,
                mesh,
            } => {
                format!(
                    "concrete slab building {bays_x}x{bays_y} bays, {storeys} storeys, one area per bay meshed {mesh}x{mesh} at analysis time"
                )
            }
        }
    }
}

/// Every benchmark model, smallest first.
pub const SPECS: &[Spec] = &[
    Spec {
        name: "frame-1k",
        kind: Kind::SteelFrame {
            bays_x: 3,
            bays_y: 3,
            storeys: 10,
        },
        target_equations: 1_000,
        quick: true,
        large: false,
    },
    Spec {
        name: "frame-10k",
        kind: Kind::SteelFrame {
            bays_x: 8,
            bays_y: 8,
            storeys: 20,
        },
        target_equations: 10_000,
        quick: true,
        large: false,
    },
    Spec {
        name: "slab-10k",
        kind: Kind::SlabBuilding {
            bays_x: 4,
            bays_y: 4,
            storeys: 12,
            mesh: 4,
        },
        target_equations: 10_000,
        quick: true,
        large: false,
    },
    Spec {
        name: "meshed-10k",
        kind: Kind::MeshedSlabBuilding {
            bays_x: 4,
            bays_y: 4,
            storeys: 12,
            mesh: 4,
        },
        target_equations: 10_000,
        quick: false,
        large: false,
    },
    Spec {
        name: "frame-100k",
        kind: Kind::SteelFrame {
            bays_x: 16,
            bays_y: 16,
            storeys: 58,
        },
        target_equations: 100_000,
        quick: false,
        large: false,
    },
    Spec {
        name: "slab-100k",
        kind: Kind::SlabBuilding {
            bays_x: 8,
            bays_y: 8,
            storeys: 14,
            mesh: 6,
        },
        target_equations: 100_000,
        quick: false,
        large: false,
    },
    Spec {
        name: "meshed-100k",
        kind: Kind::MeshedSlabBuilding {
            bays_x: 8,
            bays_y: 8,
            storeys: 14,
            mesh: 6,
        },
        target_equations: 100_000,
        quick: false,
        large: false,
    },
    // Same floor plate as slab-100k, five times the height: the skyline band
    // is set by the floor, so its memory and time grow about linearly from there.
    Spec {
        name: "tall-500k",
        kind: Kind::SlabBuilding {
            bays_x: 8,
            bays_y: 8,
            storeys: 70,
            mesh: 6,
        },
        target_equations: 500_000,
        quick: false,
        large: true,
    },
];

pub fn spec(name: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.name == name)
}

/// Exact number of equations the analysis will set up for `spec`.
///
/// Frames: six per joint above the fixed base. Slab buildings: a joint on a
/// rigid diaphragm keeps UZ, RX and RY, and each diaphragm adds its master's
/// UX, UY and RZ.
pub fn nominal_equations(spec: &Spec) -> usize {
    match spec.kind {
        Kind::SteelFrame {
            bays_x,
            bays_y,
            storeys,
        } => 6 * (bays_x + 1) * (bays_y + 1) * storeys,
        Kind::SlabBuilding {
            bays_x,
            bays_y,
            storeys,
            mesh,
        }
        | Kind::MeshedSlabBuilding {
            bays_x,
            bays_y,
            storeys,
            mesh,
        } => {
            let floor = (bays_x * mesh + 1) * (bays_y * mesh + 1);
            storeys * (3 * floor + 3)
        }
    }
}

/// Builds the model of `spec`.
pub fn generate(spec: &Spec) -> Model {
    match spec.kind {
        Kind::SteelFrame {
            bays_x,
            bays_y,
            storeys,
        } => steel_frame(spec.name, bays_x, bays_y, storeys),
        Kind::SlabBuilding {
            bays_x,
            bays_y,
            storeys,
            mesh,
        } => slab_building(spec.name, bays_x, bays_y, storeys, mesh, false),
        Kind::MeshedSlabBuilding {
            bays_x,
            bays_y,
            storeys,
            mesh,
        } => slab_building(spec.name, bays_x, bays_y, storeys, mesh, true),
    }
}

/// Patterns and the static cases using them.
struct Gravity {
    superimposed: keystone_core::PatternId,
    live: keystone_core::PatternId,
}

/// DEAD (self weight), SDL and LIVE patterns with their cases and five
/// combinations: four linear ones and the envelope of the three strength ones.
fn add_gravity(m: &mut Model) -> Gravity {
    let (_, d) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let (superimposed, s) = m.add_pattern_with_case("SDL", PatternType::SuperDead, 0.0);
    let (live, l) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    let (d, s, l) = (
        ResultSource::Case(d),
        ResultSource::Case(s),
        ResultSource::Case(l),
    );
    let c1 = m.add_combo("ULS1", ComboType::LinearAdd, &[(d, 1.4), (s, 1.4)]);
    let c2 = m.add_combo(
        "ULS2",
        ComboType::LinearAdd,
        &[(d, 1.2), (s, 1.2), (l, 1.6)],
    );
    let c3 = m.add_combo(
        "ULS3",
        ComboType::LinearAdd,
        &[(d, 1.2), (s, 1.2), (l, 1.0)],
    );
    m.add_combo("SLS", ComboType::LinearAdd, &[(d, 1.0), (s, 1.0), (l, 1.0)]);
    m.add_combo(
        "ULS-ENV",
        ComboType::Envelope,
        &[
            (ResultSource::Combo(c1), 1.0),
            (ResultSource::Combo(c2), 1.0),
            (ResultSource::Combo(c3), 1.0),
        ],
    );
    m.options.mass_source.patterns = vec![
        PatternFactor {
            pattern: superimposed,
            factor: 1.0,
        },
        PatternFactor {
            pattern: live,
            factor: 0.3,
        },
    ];
    Gravity { superimposed, live }
}

fn steel_frame(name: &str, nx: usize, ny: usize, storeys: usize) -> Model {
    let (dx, dy, dz) = (8.0, 7.0, 3.6);
    let mut m = Model::new(format!("Benchmark {name}"));
    let steel = m
        .materials
        .insert(Material::steel("S355", 355.0e6, 490.0e6));
    let i_shape = |d: f64, b: f64, tf: f64, tw: f64| SectionShape::ISection {
        depth: d,
        flange_width: b,
        flange_thickness: tf,
        web_thickness: tw,
        root_radius: 0.0,
    };
    // Columns get lighter in three bands up the height.
    let columns: [SectionId; 3] = [
        m.sections.insert(FrameSection::new(
            "COL-A",
            steel,
            i_shape(0.50, 0.40, 0.040, 0.024),
        )),
        m.sections.insert(FrameSection::new(
            "COL-B",
            steel,
            i_shape(0.40, 0.35, 0.030, 0.018),
        )),
        m.sections.insert(FrameSection::new(
            "COL-C",
            steel,
            i_shape(0.30, 0.30, 0.019, 0.011),
        )),
    ];
    let beam = m.sections.insert(FrameSection::new(
        "BEAM",
        steel,
        i_shape(0.45, 0.19, 0.0146, 0.0094),
    ));
    let g = add_gravity(&mut m);
    m.cases.insert(LoadCase {
        name: "MODAL".into(),
        kind: LoadCaseKind::Modal {
            modes: 12,
            use_pdelta: false,
        },
    });

    let index = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
    let mut ids = Vec::with_capacity((nx + 1) * (ny + 1) * (storeys + 1));
    for k in 0..=storeys {
        for j in 0..=ny {
            for i in 0..=nx {
                let id = m.add_joint([i as f64 * dx, j as f64 * dy, k as f64 * dz]);
                if k == 0 {
                    m.joints[id].restraint = restraint::FIXED;
                }
                ids.push(id);
            }
        }
    }
    for k in 0..storeys {
        let section = columns[(3 * k / storeys.max(1)).min(2)];
        for j in 0..=ny {
            for i in 0..=nx {
                m.add_frame(ids[index(i, j, k)], ids[index(i, j, k + 1)], section);
            }
        }
    }
    let beam_between = |m: &mut Model, a: JointId, b: JointId| {
        let f = m.add_frame(a, b, beam);
        m.add_frame_load(
            g.superimposed,
            f,
            FrameLoadKind::uniform(LoadDirection::Gravity, 6.0e3),
        );
        m.add_frame_load(
            g.live,
            f,
            FrameLoadKind::uniform(LoadDirection::Gravity, 9.0e3),
        );
    };
    for k in 1..=storeys {
        for j in 0..=ny {
            for i in 0..nx {
                beam_between(&mut m, ids[index(i, j, k)], ids[index(i + 1, j, k)]);
            }
        }
        for i in 0..=nx {
            for j in 0..ny {
                beam_between(&mut m, ids[index(i, j, k)], ids[index(i, j + 1, k)]);
            }
        }
    }
    m
}

/// `auto`: one slab area per bay, meshed at analysis time; otherwise the
/// slab is drawn as `mesh` x `mesh` areas per bay.
fn slab_building(name: &str, nx: usize, ny: usize, storeys: usize, mesh: usize, auto: bool) -> Model {
    let (bay, dz) = (8.0, 3.5);
    let cell = bay / mesh as f64;
    let mut m = Model::new(format!("Benchmark {name}"));
    if auto {
        m.options.area_mesh = keystone_core::AreaMesh::new(keystone_core::MeshMethod::MaxSize { size: cell });
    }
    let conc = m.materials.insert(Material::concrete("C30", 30.0e6));
    let column = m.sections.insert(FrameSection::new(
        "C600",
        conc,
        SectionShape::Rectangle {
            depth: 0.6,
            width: 0.6,
        },
    ));
    let beam = m.sections.insert(FrameSection::new(
        "B600x350",
        conc,
        SectionShape::Rectangle {
            depth: 0.6,
            width: 0.35,
        },
    ));
    let slab = m
        .shell_sections
        .insert(ShellSection::new("SLAB220", conc, ShellKind::Shell, 0.22));
    let g = add_gravity(&mut m);

    // Floor joints on the mesh; columns stand at every bay corner.
    let (px, py) = (nx * mesh + 1, ny * mesh + 1);
    let mut below: Vec<Option<JointId>> = vec![None; px * py];
    for j in 0..=ny {
        for i in 0..=nx {
            let id = m.add_joint([i as f64 * bay, j as f64 * bay, 0.0]);
            m.joints[id].restraint = restraint::FIXED;
            below[j * mesh * px + i * mesh] = Some(id);
        }
    }
    for k in 1..=storeys {
        let z = k as f64 * dz;
        let dia = m.diaphragms.insert(Diaphragm {
            name: format!("D{k}"),
        });
        // With analysis-time meshing only the bay corners are joints.
        let mut floor = Vec::with_capacity(px * py);
        for b in 0..py {
            for a in 0..px {
                if auto && (a % mesh != 0 || b % mesh != 0) {
                    floor.push(JointId(u32::MAX));
                    continue;
                }
                let id = m.add_joint([a as f64 * cell, b as f64 * cell, z]);
                m.joints[id].diaphragm = Some(dia);
                floor.push(id);
            }
        }
        let step = if auto { mesh } else { 1 };
        for (p, base) in below.iter().enumerate() {
            if let Some(base) = base {
                m.add_frame(*base, floor[p], column);
            }
        }
        // One beam per bay edge; the analysis splits it at the slab joints along it.
        for j in 0..=ny {
            for i in 0..nx {
                let a = j * mesh * px + i * mesh;
                m.add_frame(floor[a], floor[a + mesh], beam);
            }
        }
        for i in 0..=nx {
            for j in 0..ny {
                let a = j * mesh * px + i * mesh;
                m.add_frame(floor[a], floor[a + mesh * px], beam);
            }
        }
        for b in (0..py - 1).step_by(step) {
            for a in (0..px - 1).step_by(step) {
                let p = b * px + a;
                let (s, sp) = (step, step * px);
                let area = m.add_area(
                    vec![floor[p], floor[p + s], floor[p + s + sp], floor[p + sp]],
                    slab,
                );
                m.add_area_load(
                    g.superimposed,
                    area,
                    AreaLoadKind::Uniform {
                        direction: LoadDirection::Gravity,
                        value: 1.5e3,
                    },
                );
                m.add_area_load(
                    g.live,
                    area,
                    AreaLoadKind::Uniform {
                        direction: LoadDirection::Gravity,
                        value: 3.0e3,
                    },
                );
            }
        }
        for (p, slot) in below.iter_mut().enumerate() {
            if slot.is_some() {
                *slot = Some(floor[p]);
            }
        }
    }
    m
}
