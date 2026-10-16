use super::*;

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
