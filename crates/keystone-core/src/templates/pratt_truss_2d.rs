use super::*;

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
