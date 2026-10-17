//! Tests of the editing tools: disconnect/connect, add point to area edge,
//! align, trim/extend, change labels and quick draw.

use super::quick_draw::*;
use super::*;
use crate::loads::{AreaLoadKind, PatternType};
use crate::model::{Releases, restraint};
use crate::properties::{FrameSection, Material, SectionShape, ShellKind, ShellSection};

fn base() -> (Model, SectionId, ShellSectionId) {
    let mut m = Model::new("tools");
    let mat = m.materials.insert(Material::steel("S", 355e6, 490e6));
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
    let ss = m.shell_sections.insert(ShellSection::new("SL", mat, ShellKind::Shell, 0.2));
    (m, sec, ss)
}

#[test]
fn disconnect_and_connect_joints() {
    let (mut m, sec, _) = base();
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 3.0]);
    let c = m.add_joint([5.0, 0.0, 3.0]);
    let col = m.add_frame(a, b, sec);
    let beam = m.add_frame(b, c, sec);
    m.joints[b].restraint = restraint::PINNED;
    m.joints[b].spring = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let g = m.add_group("G", &crate::groups::group::ObjectSet { joints: [b].into(), ..Default::default() });
    let new = disconnect_joints(&mut m, &BTreeSet::from([b]));
    assert_eq!(new.len(), 1);
    let nb = new[0];
    assert_eq!(m.frames[col].joint_j, b, "the first object keeps the joint");
    assert_eq!(m.frames[beam].joint_i, nb);
    assert_eq!(m.joints[nb].position, m.joints[b].position);
    assert_eq!(m.joints[nb].restraint, restraint::PINNED, "restraint copied");
    assert_eq!(m.joints[nb].spring, [0.0; 6], "springs stay on the original");
    assert!(m.groups[g].objects.joints.contains(&nb));
    // A joint with one object is left alone.
    assert!(disconnect_joints(&mut m, &BTreeSet::from([a])).is_empty());
    // Connect merges them back.
    let removed = connect_joints(&mut m, &BTreeSet::from([b, nb]), 1e-6);
    assert_eq!(removed, 1);
    assert_eq!(m.frames[beam].joint_i, b);
    assert!(!m.joints.contains(nb));
    // Connect only merges the joints given.
    let other = m.add_joint([5.0, 0.0, 3.0]);
    assert_eq!(connect_joints(&mut m, &BTreeSet::from([b, a]), 1e-6), 0);
    assert!(m.joints.contains(other));
}

#[test]
fn add_point_to_area_edge_splits_quads_and_grows_triangles() {
    let (mut m, _, ss) = base();
    let j: Vec<JointId> = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0], [0.0, 3.0, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
    let quad = m.add_area(j.clone(), ss);
    let (pat, _) = m.add_pattern_with_case("D", PatternType::Dead, 0.0);
    m.add_area_load(pat, quad, AreaLoadKind::Uniform { direction: crate::loads::LoadDirection::Gravity, value: 5e3 });
    m.areas[quad].modifiers = Some(crate::properties::ShellModifiers { m11: 0.5, ..Default::default() });
    let p = m.add_joint([1.0, 0.0, 0.0]); // on edge 0-1, nearer corner 3 than corner 2
    let far = m.add_joint([9.0, 9.0, 0.0]);
    let n = add_points_to_area_edges(&mut m, &BTreeSet::from([quad]), &BTreeSet::from([p, far]));
    assert_eq!(n, 1);
    assert_eq!(m.areas.len(), 2);
    let total: f64 = m.areas.ids().map(|a| polygon_area(&m.area_points(a))).sum();
    assert!((total - 12.0).abs() < 1e-12);
    assert!(m.areas.values().all(|a| a.joints.contains(&p) && a.modifiers == m.areas[quad].modifiers));
    assert_eq!(m.areas[quad].joints, vec![j[0], p, j[3]], "split along the shorter diagonal p-3");
    assert_eq!(m.area_loads.len(), 2, "loads copied to the new piece");
    assert!(m.validate().iter().all(|i| i.severity != crate::model::Severity::Error));
    // The triangle grows into a quadrilateral.
    let q = m.add_joint([0.0, 1.5, 0.0]);
    assert_eq!(add_points_to_area_edges(&mut m, &BTreeSet::from([quad]), &BTreeSet::from([q])), 1);
    assert_eq!(m.areas[quad].joints, vec![j[0], p, j[3], q]);
    // A meshed quadrilateral becomes a pentagon instead of being split.
    let other = m.areas.ids().find(|&a| a != quad).unwrap();
    m.areas[other].mesh = Some(crate::model::AreaMesh::new(crate::model::MeshMethod::MaxSize { size: 0.5 }));
    let r = m.add_joint([4.0, 1.0, 0.0]);
    assert_eq!(add_points_to_area_edges(&mut m, &BTreeSet::from([other]), &BTreeSet::from([r])), 1);
    assert_eq!(m.areas.len(), 2);
    assert_eq!(m.areas[other].joints.len(), 5);
    assert!(m.validate().iter().all(|i| i.severity != crate::model::Severity::Error), "{:?}", m.validate());
}

#[test]
fn align_joints_to_coordinate_line_and_plane() {
    let (mut m, _, _) = base();
    let a = m.add_joint([1.0, 2.0, 3.0]);
    let b = m.add_joint([4.0, -1.0, 2.9]);
    let both = BTreeSet::from([a, b]);
    assert_eq!(align_joints(&mut m, &both, AlignTarget::Coordinate { axis: 2, value: 3.0 }).unwrap(), 1);
    assert_eq!(m.joints[b].position, [4.0, -1.0, 3.0]);
    align_joints(&mut m, &both, AlignTarget::Line { a: [0.0, 0.0, 0.0], b: [1.0, 0.0, 0.0] }).unwrap();
    assert_eq!(m.joints[a].position, [1.0, 0.0, 0.0]);
    align_joints(&mut m, &both, AlignTarget::Plane { point: [2.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0] }).unwrap();
    assert_eq!(m.joints[a].position, [2.0, 0.0, 0.0]);
    assert!(align_joints(&mut m, &both, AlignTarget::Plane { point: [0.0; 3], normal: [0.0; 3] }).is_err());
}

#[test]
fn trim_and_extend_to_a_target() {
    let (mut m, sec, _) = base();
    let target = m.add_frame_between([5.0, 0.0, 0.0], [5.0, 0.0, 4.0], sec);
    let short = m.add_frame_between([0.0, 0.0, 2.0], [4.0, 0.0, 2.0], sec);
    let long = m.add_frame_between([0.0, 0.0, 3.0], [7.0, 0.0, 3.0], sec);
    let parallel = m.add_frame_between([6.0, 0.0, 0.0], [6.0, 0.0, 4.0], sec);
    let beyond = m.add_frame_between([0.0, 0.0, 6.0], [3.0, 0.0, 6.0], sec);
    let old_end = m.frames[long].joint_j;
    let r = trim_extend_frames(&mut m, &BTreeSet::from([short, long, parallel, beyond, target]), target);
    assert_eq!(r.changed, vec![short, long]);
    assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
    assert_eq!(m.frame_endpoints(short).1, [5.0, 0.0, 2.0], "extended");
    assert_eq!(m.frame_endpoints(long).1, [5.0, 0.0, 3.0], "trimmed");
    assert!(!m.joints.contains(old_end), "the free end joint is removed");
    // The target is not split.
    assert_eq!(m.frame_endpoints(target), ([5.0, 0.0, 0.0], [5.0, 0.0, 4.0]));
}

#[test]
fn change_labels_by_pattern() {
    let (mut m, sec, _) = base();
    let f1 = m.add_frame_between([6.0, 0.0, 3.0], [12.0, 0.0, 3.0], sec);
    let f2 = m.add_frame_between([0.0, 0.0, 3.0], [6.0, 0.0, 3.0], sec);
    let f3 = m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 3.0], sec);
    let pattern = LabelPattern { prefix: "B".into(), start: 101, step: 1, order: LabelOrder::Coordinates };
    assert_eq!(relabel_frames(&mut m, &BTreeSet::from([f1, f2]), &pattern).unwrap(), 2);
    assert_eq!((m.frames[f2].name.as_str(), m.frames[f1].name.as_str()), ("B101", "B102"), "by X");
    // A clash with a frame that is not renamed is refused.
    let clash = LabelPattern { prefix: String::new(), start: 3, step: 1, order: LabelOrder::Creation };
    assert_eq!(m.frames[f3].name, "3");
    assert!(relabel_frames(&mut m, &BTreeSet::from([f1]), &clash).is_err());
    assert_eq!(m.frames[f1].name, "B102", "nothing renamed");
    // Swapping names within the renamed set is fine.
    let swap = LabelPattern { prefix: "B".into(), start: 101, step: 1, order: LabelOrder::Creation };
    relabel_frames(&mut m, &BTreeSet::from([f1, f2]), &swap).unwrap();
    assert_eq!((m.frames[f1].name.as_str(), m.frames[f2].name.as_str()), ("B101", "B102"));
    let joints: BTreeSet<JointId> = m.joints.ids().collect();
    let j = LabelPattern { prefix: "J".into(), start: 10, step: 10, order: LabelOrder::Creation };
    assert_eq!(relabel_joints(&mut m, &joints, &j).unwrap(), joints.len());
    assert_eq!(m.joints[*joints.first().unwrap()].name, "J10");
    assert_eq!(m.joints.next_numeric_name(), "1");
}

#[test]
fn quick_draw_frames_braces_beams_and_areas() {
    let (mut m, sec, ss) = base();
    m.grid = crate::model::GridSystem { x: vec![0.0, 6.0], y: vec![0.0, 8.0], z: vec![0.0, 4.0], ..Default::default() };
    let elev = GridPlane { axis: 1, level: 0.0 };
    let cell = grid_cell_at(&m.grid, elev, [3.0, 0.0, 2.0]).unwrap();
    // Columns and beam by segments; drawing one twice adds nothing.
    for p in [[0.1, 0.0, 2.0], [5.9, 0.0, 2.0], [3.0, 0.0, 3.9], [3.0, 0.0, 3.95]] {
        if let Some((a, b)) = grid_segment_near(&m.grid, elev, p, 0.5) {
            quick_frame(&mut m, a, b, sec, Releases::NONE);
        }
    }
    assert_eq!(m.frames.len(), 3);
    let x = quick_braces(&mut m, &cell, BraceKind::X, sec, Releases::PINNED);
    assert_eq!(x.len(), 2);
    assert!(x.iter().all(|&f| m.frames[f].releases == Releases::PINNED));
    let chevron = quick_braces(&mut m, &cell, BraceKind::InvertedV, sec, Releases::PINNED);
    let apex = m.joint_at([3.0, 0.0, 4.0], 1e-9).expect("apex joint at the beam's midpoint");
    assert!(chevron.iter().all(|&f| m.frames[f].joint_j == apex));
    let beam = m.frames.iter().find(|(_, f)| m.joints[f.joint_i].position[2] == 4.0 && m.joints[f.joint_j].position[2] == 4.0).unwrap().0;
    assert_ne!(m.frames[beam].joint_i, apex, "the beam is not split");
    assert_eq!(quick_braces(&mut m, &cell, BraceKind::DiagonalUp, sec, Releases::PINNED).len(), 0, "exists already");
    // Secondary beams in the plan cell at z = 4: 3 beams along X, framing into the Y edges.
    let plan = GridPlane { axis: 2, level: 4.0 };
    let pc = grid_cell_at(&m.grid, plan, [1.0, 1.0, 4.0]).unwrap();
    let sb = quick_secondary_beams(&mut m, &pc, 3, true, sec, Releases::PINNED);
    assert_eq!(sb.len(), 3);
    let ys: Vec<f64> = sb.iter().map(|&f| m.frame_endpoints(f).0[1]).collect();
    assert_eq!(ys, vec![2.0, 4.0, 6.0]);
    assert!(sb.iter().all(|&f| (m.frame_length(f) - 6.0).abs() < 1e-12));
    // Areas in cells; again nothing twice.
    assert!(quick_area(&mut m, &pc, ss).is_some());
    assert!(quick_area(&mut m, &pc, ss).is_none());
}

/// Copies of loads entered in a user system keep the system and turn with
/// the copy: a load along X′ of a system turned 90° about Z (global Y)
/// copied by a 90° turn about Z points along global −X, which is +Y′.
#[test]
fn replicated_loads_in_a_user_system() {
    use crate::loads::{FrameLoad, FrameLoadKind, JointLoad, LoadDirection};
    let (mut m, sec, _) = base();
    m.grid.coordinate_systems.push(crate::model::CoordSystem::new("S", [0.0; 3], [90.0, 0.0, 0.0]));
    let (p, _) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    let a = m.add_joint([1.0, 0.0, 0.0]);
    let b = m.add_joint([4.0, 0.0, 0.0]);
    let f = m.add_frame(a, b, sec);
    let mut fl = FrameLoad::new(p, f, FrameLoadKind::uniform(LoadDirection::GlobalX, 2.0));
    fl.system = Some("S".into());
    m.frame_loads.push(fl);
    let mut jl = JointLoad::new(p, b, [3.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    jl.system = Some("S".into());
    m.joint_loads.push(jl);
    let sel = Selection { joints: [b].into(), frames: [f].into(), ..Default::default() };
    let out = replicate_radial(&mut m, &sel, [0.0; 3], Axis::Z, 90.0, 1, &ReplicateOptions::default());
    let nf = *out.frames.iter().next().unwrap();
    let copy: Vec<&FrameLoad> = m.frame_loads.iter().filter(|l| l.frame == nf).collect();
    assert_eq!(copy.len(), 1);
    assert_eq!(copy[0].system.as_deref(), Some("S"));
    match copy[0].kind {
        FrameLoadKind::Distributed { direction: LoadDirection::GlobalY, value_start, .. } => assert!((value_start - 2.0).abs() < 1e-12),
        ref k => panic!("{k:?}"),
    }
    // The joint copy at (0, 4, 0): 3 along global −X = +3 along Y′.
    let nb = m.joint_at([0.0, 4.0, 0.0], 1e-9).unwrap();
    let jc = m.joint_loads.iter().find(|l| l.joint == nb).unwrap();
    assert_eq!(jc.system.as_deref(), Some("S"));
    let g = m.joint_load_values(jc);
    assert!((g[0] + 3.0).abs() < 1e-12 && g[1].abs() < 1e-12, "{g:?}");
    assert!(jc.values[0].abs() < 1e-12 && (jc.values[1] - 3.0).abs() < 1e-12, "{:?}", jc.values);
}

/// Renaming a system renames it in the loads; the count of users tells
/// whether it may be deleted.
#[test]
fn load_system_rename_and_users() {
    use crate::loads::{JointLoad, LoadDirection};
    let (mut m, _, ss) = base();
    m.grid.coordinate_systems.push(crate::model::CoordSystem::new("S", [0.0; 3], [10.0, 0.0, 0.0]));
    let (p, _) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]].iter().map(|&q| m.add_joint(q)).collect();
    let area = m.add_area(js.clone(), ss);
    let mut jl = JointLoad::new(p, js[0], [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    jl.system = Some("S".into());
    m.joint_loads.push(jl);
    let mut al = crate::loads::AreaLoad::new(p, area, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: 1.0 });
    al.system = Some("S".into());
    m.area_loads.push(al);
    assert_eq!(m.load_system_users("S"), 2);
    assert_eq!(m.rename_load_system("S", "Roof"), 2);
    assert_eq!(m.load_system_users("S"), 0);
    assert!(m.missing_load_systems().iter().any(|(n, k)| n == "Roof" && *k == 2));
    m.grid.coordinate_systems[0].name = "Roof".into();
    assert!(m.missing_load_systems().is_empty());
    // Names must differ from the grid systems' and from Global.
    m.grid.coordinate_systems.push(crate::model::CoordSystem::new("global", [0.0; 3], [0.0; 3]));
    assert!(m.grid.check_system_names().is_err());
}
