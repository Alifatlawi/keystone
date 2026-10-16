use super::*;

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
