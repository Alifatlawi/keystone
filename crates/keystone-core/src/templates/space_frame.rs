use super::*;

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
