use super::*;
use crate::model::storeys::{self, StoreySource};
use crate::templates;

/// A 1 x 1 bay frame (6 x 5 m) with `n` storeys of 3.5 m and its storeys.
fn building(n: usize) -> Model {
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, n, 3.5);
    let g = storeys::generate(&m, &StoreySource::GridZ, None).unwrap();
    m.set_storeys(g.storeys);
    m
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn levels_eq(m: &Model, want: &[f64]) {
    let l = m.floor_levels();
    assert_eq!(l.len(), want.len(), "{l:?} vs {want:?}");
    assert!(l.iter().zip(want).all(|(a, b)| close(*a, *b)), "{l:?} vs {want:?}");
    assert_eq!(m.grid.z.len(), want.len(), "Z grid lines follow the levels: {:?}", m.grid.z);
    assert!(m.grid.z.iter().zip(want).all(|(a, b)| close(*a, *b)), "{:?}", m.grid.z);
}

fn elevations(m: &Model) -> Vec<f64> {
    let mut z: Vec<f64> = m.joints.values().map(|j| (j.position[2] * 1e6).round() / 1e6).collect();
    z.sort_by(|a, b| a.total_cmp(b));
    z.dedup();
    z
}

fn joints_at(m: &Model, z: f64) -> usize {
    m.joints.values().filter(|j| close(j.position[2], z)).count()
}

fn frames_at(m: &Model, j: JointId) -> usize {
    m.frames.values().filter(|f| f.joint_i == j || f.joint_j == j).count()
}

fn no_errors(m: &Model) {
    let errors: Vec<_> = m.validate().into_iter().filter(|i| i.severity == crate::model::Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert!(m.frames.ids().all(|f| m.frame_length(f) > 1e-6), "no zero-length frames");
}

#[test]
fn level_map_moves_levels_and_inner_joints() {
    let mut map = LevelMap { old: vec![0.0, 3.0, 6.0], new: vec![0.0, 4.0, 7.0], inner: InnerJoints::Proportional, tol: 1e-6 };
    assert!(close(map.map(0.0), 0.0) && close(map.map(3.0), 4.0) && close(map.map(6.0), 7.0));
    assert!(close(map.map(-1.0), -1.0), "below the base: moves with the base");
    assert!(close(map.map(8.0), 9.0), "above the top: moves with the top");
    assert!(close(map.map(1.5), 2.0), "mid-height stays at mid-height");
    assert!(close(map.map(4.5), 5.5), "storey above is shifted, same height");
    map.inner = InnerJoints::FixedToBottom;
    assert!(close(map.map(1.0), 1.0));
    map.inner = InnerJoints::FixedToTop;
    assert!(close(map.map(2.5), 3.5), "0.5 below the floor above stays 0.5 below it");
    // A storey that becomes shorter than the fixed distance falls back to proportional.
    let short = LevelMap { old: vec![0.0, 4.0], new: vec![0.0, 1.0], inner: InnerJoints::FixedToBottom, tol: 1e-6 };
    assert!(close(short.map(3.0), 0.75));
    // A collapsing storey (deleted) puts its inner joints on its bottom.
    let gone = LevelMap { old: vec![0.0, 3.0, 6.0], new: vec![0.0, 0.0, 3.0], inner: InnerJoints::Proportional, tol: 1e-6 };
    assert!(close(gone.map(1.0), 0.0) && close(gone.map(3.0), 0.0) && close(gone.map(4.0), 1.0));
}

#[test]
fn changing_a_storey_height_moves_everything_above() {
    let mut m = building(3);
    let n_frames = m.frames.len();
    // A splice joint 1 m above Level 1 on one column of storey 2.
    let col = m.frames.iter().find(|(_, f)| close(m.joints[f.joint_i].position[2], 3.5) && close(m.joints[f.joint_j].position[2], 7.0)).map(|(id, _)| id).unwrap();
    let (ci, cj, sec) = (m.frames[col].joint_i, m.frames[col].joint_j, m.frames[col].section);
    let p = m.joints[ci].position;
    let sp = m.add_joint([p[0], p[1], 4.5]);
    m.delete_frames(&[col].into());
    m.add_frame(ci, sp, sec);
    m.add_frame(sp, cj, sec);
    let splice = m.joints.iter().find(|(_, j)| close(j.position[2], 4.5)).map(|(id, _)| id).unwrap();
    let mut cut_model = m.clone();
    // Storey 2 from 3.5 m to 4.2 m: levels 0, 3.5, 7.7, 11.2.
    move_floor_levels(&mut m, &[0.0, 3.5, 7.7, 11.2], InnerJoints::Proportional, true).unwrap();
    levels_eq(&m, &[0.0, 3.5, 7.7, 11.2]);
    assert_eq!(elevations(&m), vec![0.0, 3.5, 3.5 + 4.2 / 3.5, 7.7, 11.2]);
    assert_eq!(m.frames.len(), n_frames + 1);
    let st = m.storeys_bottom_up();
    assert!(close(st[1].1.height, 4.2) && close(st[2].1.height, 3.5) && st[2].1.name == "Storey 3");
    no_errors(&m);
    // Fixed to the floor below: the splice stays 1 m above Level 1.
    let mut fixed = cut_model.clone();
    move_floor_levels(&mut fixed, &[0.0, 3.5, 7.7, 11.2], InnerJoints::FixedToBottom, true).unwrap();
    assert!(close(fixed.joints[splice].position[2], 4.5));
    // Without moving the model only the levels and their grid lines change.
    move_floor_levels(&mut cut_model, &[0.0, 3.5, 7.7, 11.2], InnerJoints::Proportional, false).unwrap();
    levels_eq(&cut_model, &[0.0, 3.5, 7.7, 11.2]);
    assert_eq!(elevations(&cut_model), vec![0.0, 3.5, 4.5, 7.0, 10.5]);
    // A new base elevation moves the whole building.
    let mut low = building(2);
    move_floor_levels(&mut low, &[-1.0, 2.5, 6.0], InnerJoints::Proportional, true).unwrap();
    assert_eq!(elevations(&low), vec![-1.0, 2.5, 6.0]);
    assert!(move_floor_levels(&mut low, &[0.0, 0.0, 3.0], InnerJoints::Proportional, true).is_err(), "zero height");
    assert!(move_floor_levels(&mut low, &[0.0, 3.0], InnerJoints::Proportional, true).is_err(), "one level missing");
}

#[test]
fn moving_levels_moves_cuts_grid_lines_and_generator_levels() {
    let mut m = building(2);
    m.grid.z.push(5.0); // a Z line between the floors
    m.grid.z.sort_by(|a, b| a.total_cmp(b));
    m.section_cuts.insert(crate::model::SectionCut::horizontal("C1", 1.75));
    let mut eq = crate::loads::seismic::SeismicLoads::new(crate::loads::seismic::SeismicCode::Asce7_22(Default::default()));
    eq.levels = LevelSource::User(vec![3.5, 7.0]);
    eq.base_elevation = Some(0.0);
    m.seismic = Some(eq);
    move_floor_levels(&mut m, &[0.0, 4.5, 8.0], InnerJoints::Proportional, true).unwrap();
    assert_eq!(m.grid.z.len(), 4);
    assert!(close(m.grid.z[2], 4.5 + 1.5), "{:?}", m.grid.z);
    let cut = m.section_cuts.values().next().unwrap();
    let crate::model::CutDefinition::Plane { point, .. } = cut.definition else { panic!() };
    assert!(close(point[2], 2.25));
    let s = m.seismic.as_ref().unwrap();
    assert_eq!(s.levels, LevelSource::User(vec![4.5, 8.0]));
    assert_eq!(s.base_elevation, Some(0.0));
}

#[test]
fn inserting_a_storey_with_kept_heights() {
    // 3 storeys; insert 3 m above Level 1 (level 1) as a copy of the storey below.
    let base = building(3);
    let mut m = base.clone();
    let new = insert_storeys(&mut m, 1, &[3.0], &["New".into()], InsertMode::KeepHeights, Some(0)).unwrap();
    levels_eq(&m, &[0.0, 3.5, 6.5, 10.0, 13.5]);
    assert_eq!(m.storeys_bottom_up().iter().map(|(_, s)| s.name.as_str()).collect::<Vec<_>>(), ["Storey 1", "New", "Storey 2", "Storey 3"]);
    assert_eq!(m.frames.len(), base.frames.len() + 8, "4 columns and 4 beams copied");
    assert_eq!(new.frames.len(), 8);
    assert_eq!(m.joints.len(), base.joints.len() + 4);
    assert_eq!(elevations(&m), vec![0.0, 3.5, 6.5, 10.0, 13.5]);
    for z in [3.5, 6.5, 10.0] {
        for (id, j) in m.joints.iter() {
            if close(j.position[2], z) {
                assert_eq!(frames_at(&m, id), 4, "column below, column above and two beams at z = {z}");
            }
        }
    }
    // Copied beams carry the loads of the originals, unscaled.
    let loads = |m: &Model| m.frame_loads.len();
    assert_eq!(loads(&m), loads(&base) + 8);
    no_errors(&m);

    // Without copying: the new storey is empty, the storey above stands on new joints.
    let mut e = base.clone();
    insert_storeys(&mut e, 1, &[3.0], &["New".into()], InsertMode::KeepHeights, None).unwrap();
    assert_eq!(e.frames.len(), base.frames.len());
    assert_eq!(joints_at(&e, 6.5), 4);
    for (id, j) in e.joints.iter() {
        if close(j.position[2], 6.5) {
            assert_eq!(frames_at(&e, id), 1, "only the column above");
        }
    }

    // On the base: the supports stay at the base; the copy of the storey above stands on them.
    let mut b = base.clone();
    insert_storeys(&mut b, 0, &[4.0], &["Podium".into()], InsertMode::KeepHeights, Some(0)).unwrap();
    levels_eq(&b, &[0.0, 4.0, 7.5, 11.0, 14.5]);
    let supported: Vec<f64> = b.joints.values().filter(|j| j.is_supported()).map(|j| j.position[2]).collect();
    assert_eq!(supported.len(), 4);
    assert!(supported.iter().all(|&z| close(z, 0.0)));
    assert_eq!(b.frames.len(), base.frames.len() + 8);
    no_errors(&b);

    // Two storeys on top of the roof as copies of the top storey.
    let mut t = base.clone();
    insert_storeys(&mut t, 3, &[3.0, 3.0], &["P1".into(), "P2".into()], InsertMode::KeepHeights, Some(2)).unwrap();
    levels_eq(&t, &[0.0, 3.5, 7.0, 10.5, 13.5, 16.5]);
    assert_eq!(t.frames.len(), base.frames.len() + 16);
    no_errors(&t);

    // Errors: a name in use, no height.
    assert!(insert_storeys(&mut base.clone(), 1, &[3.0], &["Storey 2".into()], InsertMode::KeepHeights, None).is_err());
    assert!(insert_storeys(&mut base.clone(), 1, &[], &[], InsertMode::KeepHeights, None).is_err());
}

#[test]
fn inserting_a_level_with_kept_elevations() {
    let base = building(3);
    let mut m = base.clone();
    insert_storeys(&mut m, 1, &[1.5], &["Mezzanine".into()], InsertMode::KeepElevations, None).unwrap();
    levels_eq(&m, &[0.0, 3.5, 5.0, 7.0, 10.5]);
    // Nothing moves; the columns crossing the new level are divided on it.
    assert_eq!(elevations(&m), vec![0.0, 3.5, 5.0, 7.0, 10.5]);
    assert_eq!(m.frames.len(), base.frames.len() + 4);
    let st = m.storeys_bottom_up();
    assert!(close(st[1].1.height, 1.5) && close(st[2].1.height, 2.0));
    assert!(insert_storeys(&mut m.clone(), 1, &[4.0], &["X".into()], InsertMode::KeepElevations, None).is_err(), "outside the storey");
}

#[test]
fn deleting_a_storey() {
    let base = building(3);
    // The middle storey with its objects: the top storey comes down.
    let mut m = base.clone();
    delete_storey(&mut m, 1, false).unwrap();
    levels_eq(&m, &[0.0, 3.5, 7.0]);
    assert_eq!(m.frames.len(), 16);
    assert_eq!(m.joints.len(), 12);
    assert_eq!(elevations(&m), vec![0.0, 3.5, 7.0]);
    assert_eq!(m.storeys_bottom_up().iter().map(|(_, s)| s.name.as_str()).collect::<Vec<_>>(), ["Storey 1", "Storey 3"]);
    for (id, j) in m.joints.iter() {
        if close(j.position[2], 3.5) {
            assert_eq!(frames_at(&m, id), 4);
        }
    }
    no_errors(&m);
    // The lowest storey: the supports stay.
    let mut b = base.clone();
    delete_storey(&mut b, 0, false).unwrap();
    levels_eq(&b, &[0.0, 3.5, 7.0]);
    assert_eq!(b.joints.values().filter(|j| j.is_supported()).count(), 4);
    assert!(b.joints.values().filter(|j| j.is_supported()).all(|j| close(j.position[2], 0.0)));
    assert_eq!(b.frames.len(), 16);
    no_errors(&b);
    // The top storey.
    let mut t = base.clone();
    delete_storey(&mut t, 2, false).unwrap();
    levels_eq(&t, &[0.0, 3.5, 7.0]);
    assert_eq!(t.frames.len(), 16);
    // Keeping the objects removes only the level.
    let mut k = base.clone();
    delete_storey(&mut k, 1, true).unwrap();
    assert_eq!(k.floor_levels(), vec![0.0, 3.5, 10.5]);
    assert_eq!(k.storeys_bottom_up()[1].1.height, 7.0);
    assert_eq!(elevations(&k), elevations(&base));
    assert_eq!(k.frames.len(), base.frames.len());
}

#[test]
fn copying_a_storey_to_others() {
    // Ground storey 4.5 m, then 3 x 3 m.
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, 4, 3.0);
    let ids: Vec<JointId> = m.joints.ids().collect();
    for id in ids {
        let z = m.joints[id].position[2];
        if z > 0.0 {
            m.joints[id].position[2] = z + 1.5;
        }
    }
    m.grid.z = vec![0.0, 4.5, 7.5, 10.5, 13.5];
    let g = storeys::generate(&m, &StoreySource::GridZ, None).unwrap();
    m.set_storeys(g.storeys);
    // A brace in storey 2 (7.5 → 10.5).
    let a = m.joints.iter().find(|(_, j)| close(j.position[2], 7.5)).map(|(id, _)| id).unwrap();
    let pa = m.joints[a].position;
    let b = m.joints.iter().find(|(_, j)| close(j.position[2], 10.5) && !close(j.position[0], pa[0]) && close(j.position[1], pa[1])).map(|(id, _)| id).unwrap();
    let section = m.frames.values().next().unwrap().section;
    m.add_frame(a, b, section);
    let before = m.frames.len();
    let new = copy_storey(&mut m, 2, &[0, 3], &ReplicateOptions::default()).unwrap();
    // Columns and beams exist already: only the braces are new.
    assert_eq!(new.frames.len(), 2);
    assert_eq!(m.frames.len(), before + 2);
    let lens: Vec<f64> = new.frames.iter().map(|&f| m.frame_length(f)).collect();
    assert!(lens.iter().any(|&l| close(l, (36.0f64 + 4.5 * 4.5).sqrt())), "stretched to the 4.5 m ground storey: {lens:?}");
    assert!(lens.iter().any(|&l| close(l, (36.0f64 + 9.0).sqrt())));
    assert_eq!(m.joints.len(), 20, "copies meet the existing joints");
    // Bad indices.
    assert!(copy_storey(&mut m, 9, &[0], &ReplicateOptions::default()).is_err());
}

#[test]
fn drawing_on_similar_and_all_floors() {
    let mut m = building(4);
    let mut st: Vec<Storey> = m.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    // Storeys 3 and 4 are similar to storey 2 (the master); storey 1 stands alone.
    st[2].similar_to = Some("Storey 2".into());
    st[3].similar_to = Some("Storey 2".into());
    crate::model::storeys::check_similar(&st).unwrap();
    m.set_storeys(st.clone());
    assert_eq!(similar_group(&st, 1), vec![2, 3]);
    assert_eq!(similar_group(&st, 3), vec![1, 2]);
    assert!(similar_group(&st, 0).is_empty());
    // A secondary beam drawn on the floor of storey 3 (z = 10.5).
    let section = m.frames.values().next().unwrap().section;
    let draw = |m: &mut Model| {
        let f = m.add_frame_between([3.0, 0.0, 10.5], [3.0, 5.0, 10.5], section);
        Selection { frames: [f].into(), ..Default::default() }
    };
    let mut s = m.clone();
    let sel = draw(&mut s);
    let copies = copy_to_floors(&mut s, &sel, FloorScope::Similar);
    assert_eq!(copies.frames.len(), 2);
    let zs: Vec<f64> = copies.frames.iter().map(|&f| s.frame_endpoints(f).0[2]).collect();
    assert!(zs.iter().any(|&z| close(z, 7.0)) && zs.iter().any(|&z| close(z, 14.0)), "{zs:?}");
    let mut a = m.clone();
    let sel = draw(&mut a);
    assert_eq!(copy_to_floors(&mut a, &sel, FloorScope::All).frames.len(), 3, "every other storey, never the base");
    let mut o = m.clone();
    let sel = draw(&mut o);
    assert!(copy_to_floors(&mut o, &sel, FloorScope::One).is_empty());
    // A joint drawn on a floor is copied with its assignments.
    let mut j = m.clone();
    let id = j.add_joint([3.0, 2.5, 7.0]);
    j.joints[id].mass[0] = 100.0;
    let c = copy_to_floors(&mut j, &Selection { joints: [id].into(), ..Default::default() }, FloorScope::Similar);
    assert_eq!(c.joints.len(), 2);
    assert!(c.joints.iter().all(|&k| j.joints[k].mass[0] == 100.0));
    // Similar references are checked.
    let mut bad = st.clone();
    bad[0].similar_to = Some("Storey 3".into());
    assert!(crate::model::storeys::check_similar(&bad).is_err(), "Storey 3 is not a master");
    bad[0].similar_to = Some("Nope".into());
    assert!(crate::model::storeys::check_similar(&bad).is_err());
    assert_eq!(storey_of_points(&[0.0, 3.0, 6.0], &[3.0], 1e-6), Some(0));
    assert_eq!(storey_of_points(&[0.0, 3.0, 6.0], &[0.0], 1e-6), None, "the base belongs to no storey");
    assert_eq!(storey_of_points(&[0.0, 3.0, 6.0], &[3.0, 6.0], 1e-6), Some(1));
}

#[test]
fn openings_follow_their_storey() {
    let mut m = building(3);
    let opening_at = |m: &mut Model, z: f64| {
        let js: Vec<JointId> = [[2.0, 2.0], [4.0, 2.0], [4.0, 3.0], [2.0, 3.0]].iter().map(|p| m.add_joint([p[0], p[1], z])).collect();
        m.add_opening(js)
    };
    let low = opening_at(&mut m, 3.5);
    let high = opening_at(&mut m, 10.5);
    let mid = opening_at(&mut m, 7.0);
    // Inserting above Level 1 moves the upper openings up; the one on Level 1 stays.
    let mut i = m.clone();
    insert_storeys(&mut i, 1, &[3.0], &["New".into()], InsertMode::KeepHeights, None).unwrap();
    let z = |m: &Model, o: OpeningId| m.joints[m.openings[o].joints[0]].position[2];
    assert!(close(z(&i, low), 3.5) && close(z(&i, mid), 10.0) && close(z(&i, high), 13.5));
    // Deleting storey 2 deletes the opening of its floor and brings the top one down.
    delete_storey(&mut m, 1, false).unwrap();
    assert!(!m.openings.contains(mid));
    assert!(close(z(&m, low), 3.5) && close(z(&m, high), 7.0));
}

#[test]
fn level_lines_are_added() {
    let mut m = building(2);
    m.grid.z = vec![0.0];
    ensure_level_lines(&mut m);
    assert_eq!(m.grid.z, vec![0.0, 3.5, 7.0]);
}
