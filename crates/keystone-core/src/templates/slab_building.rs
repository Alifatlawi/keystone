use super::*;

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
