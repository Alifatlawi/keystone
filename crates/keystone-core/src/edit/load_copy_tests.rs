//! Floor load areas and joint loads copied by Replicate (linear, radial,
//! mirror) and by copying storeys; columns divided when a level is inserted
//! keeping the elevations; Z grid line labels following moved levels.

use super::*;
use crate::loads::{Distribution, LinearPressure, LoadAreaLoad};
use crate::model::storeys::{self, StoreySource};
use crate::templates;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A 1 × 1 bay frame (6 × 5 m) with `n` storeys of 3.5 m and its storeys.
fn building(n: usize) -> Model {
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, n, 3.5);
    let g = storeys::generate(&m, &StoreySource::GridZ, None).unwrap();
    m.set_storeys(g.storeys);
    m
}

fn corners(m: &Model, z: f64) -> Vec<JointId> {
    [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], z], 1e-9).unwrap()).collect()
}

fn floor_area(m: &mut Model, z: f64, d: Distribution, loads: Vec<LoadAreaLoad>) -> LoadAreaId {
    let c = corners(m, z);
    m.add_load_area(c, d, loads)
}

fn live(m: &mut Model) -> PatternId {
    m.patterns.find("LIVE").unwrap_or_else(|| m.add_pattern("LIVE", crate::PatternType::Live, 0.0))
}

fn level_frames(m: &Model, z: f64) -> BTreeSet<FrameId> {
    m.frames.iter().filter(|(_, f)| close(m.joints[f.joint_i].position[2], z) && close(m.joints[f.joint_j].position[2], z)).map(|(id, _)| id).collect()
}

#[test]
fn replicate_copies_load_areas_with_their_loads() {
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
    let p = live(&mut m);
    let field = LinearPressure::along_axis(0, 0.0, 2e3, 6.0, 8e3);
    let id = floor_area(&mut m, 3.5, Distribution::OneWay { angle: 0.0 }, vec![LoadAreaLoad::uniform(p, 3e3, LoadDirection::Gravity), LoadAreaLoad::varying(p, field, LoadDirection::Gravity)]);
    let sel = Selection { frames: level_frames(&m, 3.5), load_areas: [id].into(), ..Default::default() };
    // Linear: two copies 7 m apart along X; the linear field moves with them.
    let new = replicate_linear(&mut m, &sel, [7.0, 0.0, 0.0], 2, &ReplicateOptions::default());
    assert_eq!(new.load_areas.len(), 2);
    assert_eq!(m.load_areas.len(), 3);
    let far = m.load_areas.values().find(|a| a.joints.iter().all(|&j| m.joints[j].position[0] >= 14.0 - 1e-9)).expect("the second copy");
    assert_eq!(far.distribution, Distribution::OneWay { angle: 0.0 });
    assert_eq!(far.loads[0], LoadAreaLoad::uniform(p, 3e3, LoadDirection::Gravity));
    let f = far.loads[1].linear.unwrap();
    assert!(close(f.value_at([14.0, 0.0, 3.5]).unwrap(), 2e3) && close(f.value_at([20.0, 2.0, 3.5]).unwrap(), 8e3), "{f:?}");
    // Copies already there are not made twice; the option turns copying off.
    let again = replicate_linear(&mut m, &sel, [7.0, 0.0, 0.0], 1, &ReplicateOptions::default());
    assert!(again.load_areas.is_empty() && m.load_areas.len() == 3);
    let off = ReplicateOptions { copy_load_areas: false, ..Default::default() };
    assert!(replicate_linear(&mut m, &sel, [0.0, 9.0, 0.0], 1, &off).load_areas.is_empty());
    assert_eq!(m.load_areas.len(), 3);
}

#[test]
fn rotated_and_mirrored_load_areas_keep_span_and_load_directions() {
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
    let p = live(&mut m);
    let id = floor_area(
        &mut m,
        3.5,
        Distribution::OneWay { angle: 30.0 },
        vec![LoadAreaLoad::uniform(p, 1e3, LoadDirection::GlobalX), LoadAreaLoad::uniform(p, 2e3, LoadDirection::Local3)],
    );
    let sel = Selection { frames: level_frames(&m, 3.5), load_areas: [id].into(), ..Default::default() };
    // 90° about the vertical axis through (0, 0): span 30° → 120° ≡ −60°;
    // a load along X now acts along Y.
    let r = replicate_radial(&mut m, &sel, [0.0, 0.0, 0.0], Axis::Z, 90.0, 1, &ReplicateOptions::default());
    let rot = &m.load_areas[*r.load_areas.iter().next().unwrap()];
    assert_eq!(rot.distribution, Distribution::OneWay { angle: -60.0 });
    assert_eq!(rot.loads[0].direction, LoadDirection::GlobalY);
    assert!(close(rot.loads[0].value, 1e3));
    assert_eq!(rot.loads[1].direction, LoadDirection::Local3);
    assert!(close(rot.loads[1].value, 2e3));
    // Mirror in the plane x = −1: span 30° → −30°, X loads reverse, the
    // upward normal stays upward.
    let mi = replicate_mirror(&mut m, &sel, MirrorPlane { point: [-1.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0] }, &ReplicateOptions::default());
    let mir = &m.load_areas[*mi.load_areas.iter().next().unwrap()];
    assert_eq!(mir.distribution, Distribution::OneWay { angle: -30.0 });
    assert!(mir.loads[0].direction == LoadDirection::GlobalX && close(mir.loads[0].value, -1e3));
    assert!(mir.loads[1].direction == LoadDirection::Local3 && close(mir.loads[1].value, 2e3));
    // Mirror in a horizontal plane (z = 10): the floor's upper face now
    // faces down, so a pressure along its (upward) normal changes sign.
    let down = replicate_mirror(&mut m, &sel, MirrorPlane { point: [0.0, 0.0, 10.0], normal: [0.0, 0.0, 1.0] }, &ReplicateOptions::default());
    let dn = &m.load_areas[*down.load_areas.iter().next().unwrap()];
    assert!(dn.loads[1].direction == LoadDirection::Local3 && close(dn.loads[1].value, -2e3), "{:?}", dn.loads[1]);
    assert!(m.validate().iter().all(|i| i.severity != crate::Severity::Error));
}

#[test]
fn copying_a_storey_copies_its_load_areas_and_joint_loads() {
    let mut m = building(3);
    let p = live(&mut m);
    floor_area(&mut m, 3.5, Distribution::TwoWay, vec![LoadAreaLoad::uniform(p, 3e3, LoadDirection::Gravity)]);
    let j = m.joint_at([6.0, 5.0, 3.5], 1e-9).unwrap();
    m.joint_loads.push(JointLoad::new(p, j, [0.0, 0.0, -10e3, 0.0, 0.0, 0.0]));
    // A load on the floor below is not part of the storey.
    let base = m.joint_at([0.0, 0.0, 0.0], 1e-9).unwrap();
    m.joint_loads.push(JointLoad::new(p, base, [1e3, 0.0, 0.0, 0.0, 0.0, 0.0]));
    let new = copy_storey(&mut m, 0, &[1, 2], &ReplicateOptions::default()).unwrap();
    assert_eq!(new.load_areas.len(), 2, "one load area per target floor");
    for z in [3.5, 7.0, 10.5] {
        let c: BTreeSet<JointId> = corners(&m, z).into_iter().collect();
        assert_eq!(m.load_areas.values().filter(|a| a.joints.iter().copied().collect::<BTreeSet<_>>() == c).count(), 1, "z = {z}");
        let jz = m.joint_at([6.0, 5.0, z], 1e-9).unwrap();
        assert_eq!(m.joint_loads.iter().filter(|l| l.joint == jz).count(), 1, "z = {z}");
    }
    assert_eq!(m.joint_loads.iter().filter(|l| close(l.values[0], 1e3)).count(), 1, "the base load stays alone");
    // Copying again doubles nothing.
    let again = copy_storey(&mut m, 0, &[1, 2], &ReplicateOptions::default()).unwrap();
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(m.load_areas.len(), 3);
    assert_eq!(m.joint_loads.len(), 4);
}

#[test]
fn inserting_a_level_keeping_elevations_divides_the_columns() {
    let mut m = building(2);
    let p = live(&mut m);
    // A column load and a brace across the storey.
    let col = m.frames.iter().find(|(_, f)| close(m.joints[f.joint_i].position[2], 0.0) && close(m.joints[f.joint_j].position[2], 3.5)).map(|(id, _)| id).unwrap();
    m.frame_loads.push(crate::FrameLoad::new(p, col, crate::FrameLoadKind::uniform(LoadDirection::GlobalX, 1e3)));
    let (a, b) = (m.joint_at([0.0, 0.0, 0.0], 1e-9).unwrap(), m.joint_at([6.0, 0.0, 3.5], 1e-9).unwrap());
    let sec = m.frames[col].section;
    m.add_frame(a, b, sec);
    let frames = m.frames.len();
    let new = insert_storeys(&mut m, 0, &[1.5], &["Mezzanine".into()], InsertMode::KeepElevations, None).unwrap();
    // Four columns and the brace cross z = 1.5.
    assert_eq!(new.frames.len(), 5);
    assert_eq!(m.frames.len(), frames + 5);
    assert_eq!(new.joints.len(), 5);
    assert!(new.joints.iter().all(|&j| close(m.joints[j].position[2], 1.5)));
    // The column's load is shared by its pieces (1 kN/m over 3.5 m in all).
    let total: f64 = m
        .frame_loads
        .iter()
        .filter(|l| matches!(l.kind, crate::FrameLoadKind::Distributed { direction: LoadDirection::GlobalX, .. }))
        .map(|l| match l.relative_kind(m.frame_length(l.frame)) {
            crate::FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => 0.5 * (value_start + value_end) * (end - start) * m.frame_length(l.frame),
            _ => 0.0,
        })
        .sum();
    assert!(close(total, 3.5e3), "{total}");
    assert!(frames_crossing_level(&m, 1.5).is_empty());
    // A wall crossing a level is reported, not divided.
    let mut w = building(2);
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 0.0, 3.5], [0.0, 0.0, 3.5]].iter().map(|p| w.joint_at(*p, 1e-9).unwrap()).collect();
    let shell = w.shell_sections.first_id().unwrap_or_else(|| {
        let mat = w.materials.first_id().unwrap();
        w.shell_sections.insert(crate::ShellSection::new("WALL", mat, crate::ShellKind::Shell, 0.2))
    });
    w.add_area(js, shell);
    assert_eq!(areas_crossing_level(&w, 1.5).len(), 1);
}

#[test]
fn z_line_labels_follow_moved_levels() {
    let mut m = building(3);
    let mut g = m.grid.global();
    g.lines[2][2].label = "Level 2".into();
    m.grid.set_global(&g);
    assert_eq!(m.grid.label(2, 2), "Level 2");
    // Storey 1 grows from 3.5 to 4 m: level 2 moves from 7.0 to 7.5.
    move_floor_levels(&mut m, &[0.0, 4.0, 7.5, 11.0], InnerJoints::Proportional, true).unwrap();
    assert!(close(m.grid.z[2], 7.5));
    assert_eq!(m.grid.label(2, 2), "Level 2", "the label moved with its line");
    // Only the levels (not the model) move: the same.
    move_floor_levels(&mut m, &[0.0, 4.0, 8.0, 11.0], InnerJoints::Proportional, false).unwrap();
    assert_eq!(m.grid.label(2, 2), "Level 2");
    // Inserting a storey below with the heights kept shifts it up.
    insert_storeys(&mut m, 0, &[3.0], &["Basement".into()], InsertMode::KeepHeights, None).unwrap();
    let k = m.grid.z.iter().position(|&z| close(z, 11.0)).unwrap();
    assert_eq!(m.grid.label(2, k), "Level 2");
}

#[test]
fn grid_storey_ranges_and_storey_names_on_z_lines() {
    use crate::{GridDef, GridSystem, StoreyRange};
    let mut m = building(3);
    let names: Vec<String> = m.storeys_bottom_up().into_iter().map(|(_, s)| s.name.clone()).collect();
    // From storey 2 (3.5 → 7.0) to storey 3 (7.0 → 10.5), either way round.
    let r = StoreyRange { bottom: names[1].clone(), top: names[2].clone() };
    assert_eq!(m.storey_range_z(&r), Some((3.5, 10.5)));
    let rev = StoreyRange { bottom: names[2].clone(), top: names[1].clone() };
    assert_eq!(m.storey_range_z(&rev), Some((3.5, 10.5)));
    assert_eq!(m.storey_range_z(&StoreyRange { bottom: "NOPE".into(), top: names[2].clone() }), None, "a deleted storey lifts the limit");
    // Ranges are kept by the file and left out when unset.
    let plain = serde_json::to_string(&m.grid).unwrap();
    assert!(!plain.contains("storeys"));
    m.grid.storeys = Some(r.clone());
    let mut wing = GridDef::cartesian("Wing", &[0.0, 4.0], &[0.0, 3.0], &[]);
    wing.storeys = Some(r.clone());
    m.grid.systems.push(wing);
    let text = serde_json::to_string(&m.grid).unwrap();
    assert_eq!(serde_json::from_str::<GridSystem>(&text).unwrap(), m.grid);
    assert_eq!(m.grid.global().storeys, Some(r.clone()), "the global grid's range goes through the grid window");
    // Z lines labelled with the storey names (base keeps its label) …
    assert_eq!(m.label_level_lines_with_storeys(), 3);
    assert_eq!(m.grid.label(2, 0), "Z1");
    assert_eq!(m.grid.label(2, 2), names[1]);
    assert_eq!(m.label_level_lines_with_storeys(), 0, "already labelled");
    // … follow a renamed storey, as do the grid storey ranges and masters.
    m.follow_storey_renames(&[(names[1].clone(), "Level 2".into())]);
    assert_eq!(m.grid.label(2, 2), "Level 2");
    assert_eq!(m.grid.storeys.as_ref().unwrap().bottom, "Level 2");
    assert_eq!(m.grid.systems[0].storeys.as_ref().unwrap().bottom, "Level 2");
}
