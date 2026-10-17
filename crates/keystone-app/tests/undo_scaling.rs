//! Undo snapshots share structure with the live model, so a small edit costs
//! about the same on a 5k-frame model as on a 50k-frame one.

use keystone_app::state::State;
use keystone_core::templates::blank;
use keystone_core::*;
use std::time::{Duration, Instant};

/// A regular space frame of `n` x `n` bays and `stories` storeys, built
/// directly through the arenas (the naming helpers are linear per call).
fn grid_model(n: usize, stories: usize) -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(blank(n, 6.0, n, 6.0, stories, 3.5));
    let section = m.sections.first_id().unwrap();
    let pattern = m.patterns.first_id().unwrap();
    let mut ids = vec![vec![vec![JointId(0); stories + 1]; n + 1]; n + 1];
    let mut name = 0;
    for (i, plane) in ids.iter_mut().enumerate() {
        for (j, col) in plane.iter_mut().enumerate() {
            for (k, id) in col.iter_mut().enumerate() {
                name += 1;
                *id = m.joints.insert(Joint::new(name.to_string(), [i as f64 * 6.0, j as f64 * 6.0, k as f64 * 3.5]));
            }
            m.joints[col[0]].restraint = restraint::FIXED;
        }
    }
    let mut name = 0;
    let mut frame = |m: &mut Model, a: JointId, b: JointId| {
        name += 1;
        let f = m.frames.insert(Frame {
            name: name.to_string(),
            joint_i: a,
            joint_j: b,
            section,
            angle: 0.0,
            releases: Releases::NONE,
            offsets: EndOffsets::default(),
            auto_select: None,
            insertion: Default::default(),
            modifiers: None,
            axes_reference: None,
            line_spring: None,
            release_type: None,
            modifier_set: None,
            curve: None,
        });
        m.frame_loads.push(FrameLoad {
            pattern,
            frame: f,
            kind: FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e3),
            generated: None,
            absolute: false,
            projected: false,
            joint_pattern: None,
            list: None,
            system: None,
        });
    };
    for i in 0..=n {
        for j in 0..=n {
            for k in 0..stories {
                frame(&mut m, ids[i][j][k], ids[i][j][k + 1]);
            }
        }
    }
    for k in 1..=stories {
        for j in 0..=n {
            for i in 0..n {
                frame(&mut m, ids[i][j][k], ids[i + 1][j][k]);
            }
        }
        for i in 0..=n {
            for j in 0..n {
                frame(&mut m, ids[i][j][k], ids[i][j + 1][k]);
            }
        }
    }
    m
}

/// Mean time of one undoable "move a joint" edit, over `edits` edits, then
/// checks that undoing all of them restores the original model.
fn time_edits(model: Model, edits: usize) -> Duration {
    let joints: Vec<JointId> = model.joints.ids().collect();
    let mut state = State::new(model.clone());
    let start = Instant::now();
    for k in 0..edits {
        let j = joints[(k * 7919) % joints.len()];
        state.edit("Moved joint", |m| m.joints[j].position[0] += 0.01);
    }
    let elapsed = start.elapsed();
    assert_eq!(state.history().current, edits);
    state.jump_to(0);
    assert!(state.model == model);
    elapsed / edits as u32
}

/// What one snapshot cost before the model became persistent: a copy of
/// every joint, frame and frame load.
fn time_deep_copy(model: &Model) -> Duration {
    let start = Instant::now();
    let joints: Vec<(JointId, Joint)> = model.joints.iter().map(|(id, j)| (id, j.clone())).collect();
    let frames: Vec<(FrameId, Frame)> = model.frames.iter().map(|(id, f)| (id, f.clone())).collect();
    let loads: Vec<FrameLoad> = model.frame_loads.iter().cloned().collect();
    std::hint::black_box((&joints, &frames, &loads));
    start.elapsed()
}

#[test]
fn edit_cost_does_not_grow_with_model_size() {
    let small = grid_model(11, 12);
    let large = grid_model(20, 40);
    assert!(small.frames.len() > 4_500 && large.frames.len() > 50_000);
    let size_ratio = large.frames.len() as f64 / small.frames.len() as f64;

    // Best of several runs keeps the test stable on a busy machine.
    let measure = |m: &Model| (0..5).map(|_| time_edits(m.clone(), 100)).min().unwrap();
    let t_small = measure(&small);
    let t_large = measure(&large);
    let deep = (0..3).map(|_| time_deep_copy(&large)).min().unwrap();
    println!("per edit: {t_small:?} at {} frames, {t_large:?} at {} frames", small.frames.len(), large.frames.len());
    println!("one deep copy of the {}-frame model: {deep:?}", large.frames.len());

    // A whole-model snapshot per edit would cost at least a deep copy.
    assert!(t_large * 10 < deep, "an edit ({t_large:?}) costs about as much as a deep copy ({deep:?})");
    // Snapshots share structure: ten times the model is far less than ten
    // times the cost (whole-model snapshots scaled at least linearly).
    let time_ratio = t_large.as_secs_f64() / t_small.as_secs_f64();
    assert!(time_ratio < 0.6 * size_ratio, "edit time grew {time_ratio:.1}x for a {size_ratio:.1}x larger model");
}
