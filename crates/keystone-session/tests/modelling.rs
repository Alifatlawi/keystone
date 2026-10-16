//! Modelling commands through the session: assignments (insertion point,
//! property modifiers, local axes), edit tools and quick draw. Each is one
//! undo step, refuses what it cannot do, and the analysis sees the result.

use keystone_core::edit::quick_draw::{BraceKind, GridPlane, grid_cell_at, grid_segment_near};
use keystone_core::edit::{AlignTarget, LabelOrder, LabelPattern};
use keystone_core::*;
use keystone_session::{LabelTargets, Session};
use std::collections::BTreeSet;

fn portal() -> Session {
    Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5))
}

fn case(s: &Session, name: &str) -> CaseId {
    s.model.cases.find(name).unwrap_or_else(|| panic!("case {name}"))
}

fn static_of(s: &mut Session, name: &str) -> keystone_solver::StaticResult {
    let id = case(s, name);
    let r = s.analyze().expect("analysis");
    match &r.cases[&id] {
        keystone_solver::CaseResult::Static(x) => x.clone(),
        _ => panic!("not static"),
    }
}

fn beams(s: &Session) -> BTreeSet<FrameId> {
    s.model.frames.iter().filter(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).collect()
}

/// The roof drift under the wind pattern.
fn drift(s: &mut Session) -> f64 {
    let r = static_of(s, "WIND");
    let roof = s.model.joint_at([0.0, 0.0, 7.0], 1e-6).unwrap();
    r.displacements[&roof][0]
}

fn steps(s: &Session) -> usize {
    s.history().descriptions.len()
}

#[test]
fn insertion_point_is_one_step_and_reaches_the_analysis() {
    let mut s = portal();
    let b = beams(&s);
    let plain = static_of(&mut s, "DEAD");
    let n = steps(&s);
    let ins = InsertionPoint { cardinal: CardinalPoint::TopCenter, ..Default::default() };
    let c = s.assign_insertion_point(&b, ins).unwrap().expect("changed");
    assert!(c.description.contains("cardinal point 8"), "{}", c.description);
    assert_eq!(steps(&s), n + 1);
    let shifted = static_of(&mut s, "DEAD");
    let f = *b.first().unwrap();
    // Hung below the joints, the beams of a moment frame pick up axial force
    // (the columns hold the ends of their top fibre).
    let (p0, p1) = (plain.frames[&f].forces[0][0], shifted.frames[&f].forces[0][0]);
    assert!((p1 - p0).abs() > 100.0, "beam axial force {p0} -> {p1}");
    s.undo();
    assert!(s.model.frames.values().all(|f| f.insertion.is_default()));
    // Offsets that collapse a frame are refused.
    let (pi, pj) = s.model.frame_endpoints(f);
    let bad = InsertionPoint { offset_j: [pi[0] - pj[0], 0.0, 0.0], ..Default::default() };
    assert!(s.assign_insertion_point(&BTreeSet::from([f]), bad).is_err());
    assert!(s.assign_insertion_point(&BTreeSet::new(), ins).is_err());
}

#[test]
fn cracked_beams_sway_more() {
    let mut s = portal();
    let b = beams(&s);
    let d0 = drift(&mut s);
    let cracked = PropertyModifiers { i33: 0.35, ..Default::default() };
    s.assign_frame_modifiers(&b, Some(cracked)).unwrap().expect("changed");
    assert!(b.iter().all(|f| s.model.frames[*f].modifiers == Some(cracked)));
    let d1 = drift(&mut s);
    assert!(d1 > 1.2 * d0, "cracked beams: drift {d1} vs {d0}");
    // Unit modifiers are stored as none.
    s.assign_frame_modifiers(&b, Some(PropertyModifiers::default())).unwrap();
    assert!(b.iter().all(|f| s.model.frames[*f].modifiers.is_none()));
    assert_eq!(drift(&mut s), d0);
    let negative = PropertyModifiers { area: -1.0, ..Default::default() };
    assert!(s.assign_frame_modifiers(&b, Some(negative)).is_err());
}

#[test]
fn area_modifiers_and_axes_assignments() {
    let mut s = Session::new(templates::slab_building(1, 6.0, 1, 6.0, 1, 3.5, 2));
    let areas: BTreeSet<AreaId> = s.model.areas.ids().collect();
    let soft = ShellModifiers { m11: 0.25, m22: 0.25, m12: 0.25, ..ShellModifiers::ONE };
    s.assign_area_modifiers(&areas, Some(soft)).unwrap().expect("changed");
    assert!(areas.iter().all(|a| s.model.areas[*a].modifiers == Some(soft)));
    assert!(s.assign_area_modifiers(&BTreeSet::new(), Some(soft)).is_err());
    s.analyze().expect("analysis with modified areas");

    let frames: BTreeSet<FrameId> = s.model.frames.ids().take(2).collect();
    let r = AxesReference { plane: AxesPlane::Plane13, target: AxesTarget::Point([3.0, 3.0, 0.0]) };
    s.assign_frame_axes(&frames, 0.0, Some(r)).unwrap().expect("changed");
    assert!(frames.iter().all(|f| s.model.frames[*f].axes_reference == Some(r)));
    assert!(s.assign_frame_axes(&frames, f64::NAN, None).is_err());

    let joints: BTreeSet<JointId> = s.model.joints.iter().filter(|(_, j)| j.is_supported()).map(|(id, _)| id).collect();
    s.assign_joint_axes(&joints, Some([30.0, 0.0, 0.0])).unwrap().expect("changed");
    assert!(joints.iter().all(|j| s.model.joints[*j].local_axes == Some([30.0, 0.0, 0.0])));
    // Fixed supports turned about Z still fix everything: same results.
    s.analyze().expect("analysis with rotated supports");
    s.assign_joint_axes(&joints, Some([0.0; 3])).unwrap();
    assert!(joints.iter().all(|j| s.model.joints[*j].local_axes.is_none()), "zero angles are global axes");
}

/// Quick draw braces stiffen the portal; each brace layout is one undo step.
#[test]
fn quick_braces_stiffen_the_frame() {
    let mut s = portal();
    let d0 = drift(&mut s);
    let sec = s.model.sections.find("COL").unwrap();
    let plane = GridPlane { axis: 1, level: 0.0 };
    let mut n = steps(&s);
    for (x, kind) in [(3.0, BraceKind::X), (9.0, BraceKind::InvertedV)] {
        let cell = grid_cell_at(&s.model.grid, plane, [x, 0.0, 1.0]).unwrap();
        s.quick_draw_braces(&cell, kind, sec, Releases::PINNED).unwrap().expect("braces");
        n += 1;
        assert_eq!(steps(&s), n);
    }
    // Drawing the same braces again changes nothing.
    let cell = grid_cell_at(&s.model.grid, plane, [3.0, 0.0, 1.0]).unwrap();
    assert!(s.quick_draw_braces(&cell, BraceKind::X, sec, Releases::PINNED).unwrap().is_none());
    let d1 = drift(&mut s);
    assert!(d1 < 0.5 * d0, "braced drift {d1} vs {d0}");
    // A frame on a grid segment, and an area in a cell.
    let (a, b) = grid_segment_near(&s.model.grid, plane, [3.0, 0.0, 6.9], 0.5).unwrap();
    assert!(s.quick_draw_frame(a, b, sec).unwrap().is_none(), "the roof beam exists");
}

/// Secondary beams framing into girders are connected by the analysis-time
/// frame mesh: their load reaches the supports.
#[test]
fn secondary_beams_carry_load_to_the_girders() {
    let mut s = Session::new(templates::space_frame(1, 6.0, 1, 8.0, 1, 4.0));
    let sec = s.model.sections.find("BEAM").unwrap();
    let plan = GridPlane { axis: 2, level: 4.0 };
    let cell = grid_cell_at(&s.model.grid, plan, [3.0, 4.0, 4.0]).unwrap();
    let girders = s.model.frames.len();
    s.quick_draw_secondary_beams(&cell, 3, true, sec, Releases::PINNED).unwrap().expect("beams");
    assert_eq!(s.model.frames.len(), girders + 3, "no girder was split");
    let new: Vec<FrameId> = s.model.frames.ids().skip(girders).collect();
    let pat = s.model.patterns.find("DEAD").unwrap();
    s.edit("load secondary beams", |m| {
        for &f in &new {
            m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, 5.0e3));
        }
    });
    let before: f64 = {
        let mut probe = Session::new(templates::space_frame(1, 6.0, 1, 8.0, 1, 4.0));
        static_of(&mut probe, "DEAD").base_reaction[2]
    };
    let r = static_of(&mut s, "DEAD");
    // Self weight of the new beams plus 3 × 6 m × 5 kN/m.
    let w = s.model.sections[sec].properties().area * s.model.materials[s.model.sections[sec].material].unit_weight;
    let expected = before + 3.0 * 6.0 * (5.0e3 + w);
    assert!((r.base_reaction[2] - expected).abs() < 1e-6 * expected, "{} vs {expected}", r.base_reaction[2]);
    // The secondary beams are simply supported: midspan moment wL²/8.
    let mid = r.frames[&new[1]].forces[r.frames[&new[1]].forces.len() / 2][5];
    let wl = (5.0e3 + w) * 36.0 / 8.0;
    assert!((mid - wl).abs() < 1e-6 * wl, "{mid} vs {wl}");
    assert!(s.quick_draw_secondary_beams(&cell, 0, true, sec, Releases::PINNED).is_err());
}

#[test]
fn edit_tools_are_undoable_steps() {
    let mut s = portal();
    let shared = s.model.joint_at([6.0, 0.0, 3.5], 1e-6).unwrap();
    let n = steps(&s);
    s.disconnect_joints(&BTreeSet::from([shared])).unwrap().expect("disconnected");
    let at: BTreeSet<JointId> =
        s.model.joints.iter().filter(|(_, j)| j.position == [6.0, 0.0, 3.5]).map(|(id, _)| id).collect();
    assert_eq!(at.len(), 4, "column below, column above, two beams");
    assert_eq!(steps(&s), n + 1);
    s.connect_joints(&at).unwrap().expect("connected");
    assert_eq!(s.model.joints.iter().filter(|(_, j)| j.position == [6.0, 0.0, 3.5]).count(), 1);
    assert!(s.connect_joints(&at.iter().copied().take(1).collect()).is_err());
    let free = s.model.joint_at([0.0, 0.0, 0.0], 1e-6).unwrap();
    assert!(s.disconnect_joints(&BTreeSet::from([free])).is_err(), "one object only");

    // Align the roof joints down by setting Z.
    let roof: BTreeSet<JointId> = s.model.joints.iter().filter(|(_, j)| j.position[2] == 7.0).map(|(id, _)| id).collect();
    s.align_joints(&roof, AlignTarget::Coordinate { axis: 2, value: 7.5 }).unwrap().expect("aligned");
    assert!(roof.iter().all(|j| s.model.joints[*j].position[2] == 7.5));
    assert!(s.align_joints(&roof, AlignTarget::Coordinate { axis: 2, value: 7.5 }).unwrap().is_none(), "already there");

    // Change labels of the beams.
    let b = beams(&s);
    let pattern = LabelPattern { prefix: "B".into(), start: 1, step: 1, order: LabelOrder::Coordinates };
    s.change_labels(&LabelTargets::Frames(b.clone()), &pattern).unwrap().expect("renamed");
    assert!(b.iter().all(|f| s.model.frames[*f].name.starts_with('B')));
    let clash = LabelPattern { prefix: "B".into(), start: 1, step: 1, order: LabelOrder::Creation };
    let one: BTreeSet<FrameId> = s.model.frames.ids().filter(|f| !b.contains(f)).take(1).collect();
    assert!(s.change_labels(&LabelTargets::Frames(one), &clash).is_err());

    // Trim/extend: a cantilever stub stopping short of the right column.
    let sec = s.model.sections.find("BEAM").unwrap();
    let stub = s.model.clone().frames.len();
    s.edit("stub", |m| {
        m.add_frame_between([0.0, 0.0, 5.0], [10.0, 0.0, 5.0], sec);
    });
    let stub_id = s.model.frames.ids().nth(stub).unwrap();
    let target = s.model.frames.iter().find(|(_, f)| {
        let (a, b) = (s.model.joints[f.joint_i].position, s.model.joints[f.joint_j].position);
        a[0] == 12.0 && b[0] == 12.0 && a[2] < 5.0 && b[2] > 5.0
    });
    let target = target.unwrap().0;
    s.trim_extend_frames(&BTreeSet::from([stub_id]), target).unwrap().expect("extended");
    assert_eq!(s.model.frame_endpoints(stub_id).1, [12.0, 0.0, 5.0]);
    s.analyze().expect("analysis after the edit tools");
}

#[test]
fn add_point_to_area_edge_through_the_session() {
    let mut s = Session::new(templates::slab_building(1, 6.0, 1, 6.0, 1, 3.5, 1));
    let area = s.model.areas.ids().next().unwrap();
    let pts = s.model.area_points(area);
    let mid = [(pts[0][0] + pts[1][0]) / 2.0, (pts[0][1] + pts[1][1]) / 2.0, pts[0][2]];
    let j = s.model.joint_at(mid, 1e-6).unwrap_or_else(|| {
        s.edit("joint", |m| {
            m.add_joint(mid);
        });
        s.model.joint_at(mid, 1e-6).unwrap()
    });
    let n = s.model.areas.len();
    s.add_points_to_area_edges(&BTreeSet::from([area]), &BTreeSet::from([j])).unwrap().expect("added");
    assert!(s.model.areas.len() == n + 1 || s.model.areas[area].joints.len() == 5);
    assert!(s.add_points_to_area_edges(&BTreeSet::from([area]), &BTreeSet::from([j])).is_err(), "already a corner");
    s.analyze().expect("analysis");
}
