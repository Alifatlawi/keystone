use super::*;
use crate::loads::{FrameLoadKind, LoadDirection, PatternType};
use crate::properties::material::Material;
use crate::properties::section::{FrameSection, SectionShape};
use crate::{JointConstraint, LineSpring, ShellKind, ShellSection};
use crate::templates;

struct Fx {
    m: Model,
    sec: SectionId,
    shell: ShellSectionId,
}

fn fx() -> Fx {
    let mut m = Model::new("t");
    let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
    let shell = m.shell_sections.insert(ShellSection::new("SL", mat, ShellKind::Shell, 0.2));
    Fx { m, sec, shell }
}

fn count(issues: &[ModelIssue], kind: IssueKind) -> usize {
    issues.iter().filter(|i| i.kind == kind).count()
}

fn run(m: &Model) -> Vec<ModelIssue> {
    check(m, &CheckOptions::default())
}

/// A supported 4 m beam from (0,0,0) to (4,0,0): a clean base model.
fn beam(f: &mut Fx) -> (JointId, JointId, FrameId) {
    let fr = f.m.add_frame_between([0.0; 3], [4.0, 0.0, 0.0], f.sec);
    let (a, b) = f.m.frame_endpoints(fr);
    let (ja, jb) = (f.m.joint_at(a, 1e-9).unwrap(), f.m.joint_at(b, 1e-9).unwrap());
    f.m.joints[ja].restraint = [true; 6];
    (ja, jb, fr)
}

fn quad(f: &mut Fx, p: [[f64; 3]; 4]) -> AreaId {
    let j: Vec<JointId> = p.iter().map(|&q| f.m.add_joint(q)).collect();
    f.m.add_area(j, f.shell)
}

fn supported_quad(f: &mut Fx, p: [[f64; 3]; 4]) -> AreaId {
    let a = quad(f, p);
    let j = f.m.areas[a].joints[0];
    f.m.joints[j].restraint = [true; 6];
    a
}

#[test]
fn clean_model_has_no_issues() {
    let mut f = fx();
    beam(&mut f);
    let issues = run(&f.m);
    assert!(issues.iter().all(|i| i.severity == Severity::Info), "{issues:?}");
}

#[test]
fn wraps_validate() {
    let mut f = fx();
    let (_, _, fr) = beam(&mut f);
    f.m.frames[fr].section = SectionId(99);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::Definition), 1);
    assert_eq!(issues[0].severity, Severity::Error);
}

#[test]
fn coincident_joints_are_grouped_and_mergeable() {
    let mut f = fx();
    beam(&mut f);
    let extra = f.m.add_joint([4.0, 0.0, 1e-9]);
    let third = f.m.add_joint([4.0, 1e-9, 0.0]);
    let far = f.m.add_joint([9.0, 0.0, 0.0]);
    f.m.add_frame(extra, far, f.sec);
    f.m.add_frame(third, far, f.sec);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::CoincidentJoints), 1);
    let issue = issues.iter().find(|i| i.kind == IssueKind::CoincidentJoints).unwrap();
    assert_eq!(issue.objects.len(), 3);
    issue.fix.as_ref().unwrap().apply(&mut f.m);
    assert_eq!(count(&run(&f.m), IssueKind::CoincidentJoints), 0);
    assert_eq!(f.m.joints.len(), 3);
}

#[test]
fn duplicate_frames_and_areas() {
    let mut f = fx();
    let (a, b, fr) = beam(&mut f);
    f.m.add_frame(b, a, f.sec);
    let ar = supported_quad(&mut f, [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]);
    let joints = f.m.areas[ar].joints.clone();
    f.m.add_area(joints.iter().rev().copied().collect(), f.shell);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::DuplicateFrames), 1);
    assert_eq!(count(&issues, IssueKind::DuplicateAreas), 1);
    // Duplicates do not also count as overlaps.
    assert_eq!(count(&issues, IssueKind::OverlappingFrames), 0);
    for i in &issues {
        if let Some(fix) = &i.fix {
            fix.apply(&mut f.m);
        }
    }
    assert_eq!(f.m.frames.len(), 1);
    assert!(f.m.frames.contains(fr));
    assert_eq!(f.m.areas.len(), 1);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::DuplicateFrames) + count(&issues, IssueKind::DuplicateAreas), 0);
}

#[test]
fn overlapping_collinear_frames() {
    let mut f = fx();
    beam(&mut f);
    f.m.add_frame_between([2.0, 0.0, 0.0], [6.0, 0.0, 0.0], f.sec);
    // Touching end to end is fine.
    f.m.add_frame_between([6.0, 0.0, 0.0], [8.0, 0.0, 0.0], f.sec);
    // Same line but separate.
    f.m.add_frame_between([10.0, 0.0, 0.0], [12.0, 0.0, 0.0], f.sec);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::OverlappingFrames), 1, "{issues:?}");
    assert_eq!(count(&issues, IssueKind::CrossingFrames), 0);
}

#[test]
fn crossing_without_shared_joint() {
    let mut f = fx();
    beam(&mut f);
    f.m.add_frame_between([2.0, -1.0, 0.0], [2.0, 1.0, 0.0], f.sec); // X crossing
    f.m.add_frame_between([1.0, 0.0, 1.0], [1.0, 0.0, 3.0], f.sec); // does not touch
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::CrossingFrames), 1);
    let fix = issues.iter().find(|i| i.kind == IssueKind::CrossingFrames).unwrap().fix.clone().unwrap();
    fix.apply(&mut f.m);
    assert_eq!(count(&run(&f.m), IssueKind::CrossingFrames), 0);
    assert_eq!(f.m.frames.len(), 5);
}

#[test]
fn t_junction_without_joint_is_reported_but_shared_joint_is_not() {
    let mut f = fx();
    beam(&mut f);
    f.m.add_frame_between([2.0, 0.0, 0.0], [2.0, 0.0, 3.0], f.sec); // ends on the beam's span
    assert_eq!(count(&run(&f.m), IssueKind::CrossingFrames), 1);
    let mut g = fx();
    beam(&mut g);
    g.m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 3.0], g.sec); // shares the end joint
    assert_eq!(count(&run(&g.m), IssueKind::CrossingFrames), 0);
}

#[test]
fn crossing_check_can_be_disabled() {
    let mut f = fx();
    beam(&mut f);
    f.m.add_frame_between([2.0, -1.0, 0.0], [2.0, 1.0, 0.0], f.sec);
    let opts = CheckOptions { crossings: false, ..Default::default() };
    assert_eq!(count(&check(&f.m, &opts), IssueKind::CrossingFrames), 0);
}

#[test]
fn unconnected_joints() {
    let mut f = fx();
    beam(&mut f);
    let lone = f.m.add_joint([0.0, 5.0, 0.0]);
    let loaded = f.m.add_joint([0.0, 6.0, 0.0]);
    let supported = f.m.add_joint([0.0, 7.0, 0.0]);
    f.m.joints[supported].restraint = [true; 6];
    let p = f.m.add_pattern("D", PatternType::Dead, 0.0);
    f.m.add_joint_load(p, loaded, [0.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::UnconnectedJoints), 1);
    let i = issues.iter().find(|i| i.kind == IssueKind::UnconnectedJoints).unwrap();
    assert_eq!(i.objects, vec![ObjectRef::Joint(lone)]);
    i.fix.as_ref().unwrap().apply(&mut f.m);
    assert!(!f.m.joints.contains(lone) && f.m.joints.contains(loaded) && f.m.joints.contains(supported));
}

#[test]
fn missing_supports_and_unsupported_parts() {
    let mut f = fx();
    f.m.add_frame_between([0.0; 3], [4.0, 0.0, 0.0], f.sec);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::NoSupports), 1);
    assert_eq!(count(&issues, IssueKind::UnsupportedPart), 0);
    // Add a supported part; the first one is now floating.
    let fr = f.m.add_frame_between([0.0, 10.0, 0.0], [4.0, 10.0, 0.0], f.sec);
    let (p, _) = f.m.frame_endpoints(fr);
    let a = f.m.joint_at(p, 1e-9).unwrap();
    f.m.joints[a].restraint = [true; 6];
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::NoSupports), 0);
    assert_eq!(count(&issues, IssueKind::UnsupportedPart), 1);
    let part = issues.iter().find(|i| i.kind == IssueKind::UnsupportedPart).unwrap();
    assert_eq!(part.objects.len(), 2);
    assert_eq!(part.severity, Severity::Error);
}

#[test]
fn warped_area() {
    let mut f = fx();
    supported_quad(&mut f, [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.5], [0.0, 2.0, 0.0]]);
    supported_quad(&mut f, [[5.0, 0.0, 0.0], [7.0, 0.0, 0.0], [7.0, 2.0, 0.0], [5.0, 2.0, 0.0]]);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::WarpedArea), 1, "{issues:?}");
}

#[test]
fn short_frames_relative_to_model_size() {
    let mut f = fx();
    beam(&mut f);
    f.m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 0.0005], f.sec);
    f.m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 0.5], f.sec);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::ShortFrame), 1);
}

#[test]
fn mesh_quality() {
    let mut f = fx();
    // Good square, then a 25:1 strip, a rhombus with a 10 degree corner, a concave quad and a sliver triangle.
    supported_quad(&mut f, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]);
    quad(&mut f, [[10.0, 0.0, 0.0], [35.0, 0.0, 0.0], [35.0, 1.0, 0.0], [10.0, 1.0, 0.0]]);
    let s = 10f64.to_radians();
    quad(&mut f, [[0.0, 10.0, 0.0], [2.0, 10.0, 0.0], [2.0 + 2.0 * s.cos(), 10.0 + 2.0 * s.sin(), 0.0], [2.0 * s.cos(), 10.0 + 2.0 * s.sin(), 0.0]]);
    quad(&mut f, [[0.0, 20.0, 0.0], [2.0, 20.0, 0.0], [0.5, 20.5, 0.0], [0.0, 22.0, 0.0]]);
    let j: Vec<JointId> = [[20.0, 20.0, 0.0], [24.0, 20.0, 0.0], [12.0, 20.4, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
    f.m.add_area(j, f.shell);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::WarpedArea), 0);
    let distorted: Vec<_> = issues.iter().filter(|i| i.kind == IssueKind::DistortedArea).collect();
    assert_eq!(distorted.len(), 3, "{issues:?}");
    assert_eq!(distorted.iter().filter(|i| i.severity == Severity::Error).count(), 1);
    assert_eq!(count(&issues, IssueKind::PoorAspectRatio), 2, "{issues:?}");
}

#[test]
fn unused_patterns_and_empty_cases() {
    let mut f = fx();
    let (_, _, fr) = beam(&mut f);
    f.m.add_pattern_with_case("D", PatternType::Dead, 1.0);
    let live = f.m.add_pattern("L", PatternType::Live, 0.0); // loaded, no case
    f.m.add_frame_load(live, fr, FrameLoadKind::uniform(LoadDirection::Gravity, 1e3));
    f.m.add_pattern_with_case("W", PatternType::Wind, 0.0); // case without loads
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::UnusedPattern), 1);
    assert_eq!(count(&issues, IssueKind::EmptyCase), 1);
    assert!(issues.iter().all(|i| i.severity == Severity::Info), "{issues:?}");
    let up = issues.iter().find(|i| i.kind == IssueKind::UnusedPattern).unwrap();
    assert_eq!(up.objects, vec![ObjectRef::Frame(fr)]);
}

#[test]
fn templates_have_no_errors_or_warnings() {
    let models = [
        ("continuous_beam", templates::continuous_beam(&[5.0, 6.0, 5.0])),
        ("portal", templates::portal_frame_2d(3, 6.0, 4, 3.5)),
        ("truss", templates::pratt_truss_2d(8, 3.0, 3.0)),
        ("space_frame", templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5)),
        ("slab_building", templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)),
        ("slab_building_unmeshed", templates::slab_building(3, 6.0, 3, 6.0, 2, 3.5, 1)),
    ];
    for (name, m) in models {
        let bad: Vec<_> = run(&m).into_iter().filter(|i| i.severity != Severity::Info).collect();
        assert!(bad.is_empty(), "{name}: {bad:?}");
    }
    // A blank grid has no elements: only that remark is expected.
    let blank = run(&templates::blank(3, 6.0, 3, 6.0, 2, 3.0));
    assert!(blank.iter().all(|i| i.kind == IssueKind::Definition || i.severity == Severity::Info), "{blank:?}");
}

/// `Model::add_frame` numbers frames by scanning all names, which is quadratic.
fn fast_frame(m: &mut Model, i: JointId, j: JointId, section: SectionId) {
    m.frames.insert(crate::model::Frame {
        name: "f".into(),
        joint_i: i,
        joint_j: j,
        section,
        angle: 0.0,
        releases: Default::default(),
        offsets: Default::default(),
        auto_select: None,
        insertion: Default::default(),
        modifiers: None,
        axes_reference: None,
        line_spring: None,
        release_type: None,
        modifier_set: None,
        curve: None,
    });
}

#[test]
fn grid_check_of_50k_frames_is_fast() {
    let mut f = fx();
    let n = 26usize;
    let mut ids = vec![JointId(0); n * n * n];
    for x in 0..n {
        for y in 0..n {
            for z in 0..n {
                ids[(x * n + y) * n + z] = f.m.joints.insert(crate::model::Joint::new("j", [x as f64 * 3.0, y as f64 * 3.0, z as f64 * 3.5]));
            }
        }
    }
    for x in 0..n {
        for y in 0..n {
            for z in 0..n {
                let a = ids[(x * n + y) * n + z];
                if z == 0 {
                    f.m.joints[a].restraint = [true; 6];
                }
                if x + 1 < n {
                    fast_frame(&mut f.m, a, ids[((x + 1) * n + y) * n + z], f.sec);
                }
                if y + 1 < n {
                    fast_frame(&mut f.m, a, ids[(x * n + y + 1) * n + z], f.sec);
                }
                if z + 1 < n {
                    fast_frame(&mut f.m, a, ids[(x * n + y) * n + z + 1], f.sec);
                }
            }
        }
    }
    assert!(f.m.frames.len() >= 50_000, "{}", f.m.frames.len());
    let t = std::time::Instant::now();
    let issues = run(&f.m);
    let secs = t.elapsed().as_secs_f64();
    println!("model check of {} frames, {} joints: {secs:.3} s", f.m.frames.len(), f.m.joints.len());
    assert!(issues.iter().all(|i| i.severity == Severity::Info), "{:?}", &issues[..issues.len().min(3)]);
    assert!(secs < 3.0, "took {secs} s");
}

#[test]
fn joint_constraints_connect_and_line_springs_support() {
    // A joint tied to the beam's tip only by a body constraint is connected;
    // a beam resting on line springs alone is supported.
    let mut f = fx();
    let (_, tip, fr) = beam(&mut f);
    let loose = f.m.add_joint([5.0, 0.0, 0.0]);
    let c = f.m.constraints.insert(JointConstraint { name: "B1".into(), kind: ConstraintKind::Body { dofs: [true; 6] } });
    f.m.joints[tip].constraints.push(c);
    f.m.joints[loose].constraints.push(c);
    assert_eq!(count(&run(&f.m), IssueKind::UnconnectedJoints), 0);
    assert_eq!(count(&run(&f.m), IssueKind::JointConstraint), 0);
    for j in f.m.joints.ids().collect::<Vec<_>>() {
        f.m.joints[j].restraint = [false; 6];
    }
    assert_eq!(count(&run(&f.m), IssueKind::NoSupports), 1);
    f.m.frames[fr].line_spring = Some(LineSpring { stiffness: [1.0e6, 1.0e6, 1.0e6], global: false });
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::NoSupports) + count(&issues, IssueKind::UnsupportedPart), 0, "{issues:?}");
}

#[test]
fn welded_joints_are_not_reported_as_coincident() {
    let mut f = fx();
    let (_, tip, _) = beam(&mut f);
    let twin = f.m.add_joint([4.0, 0.0, 0.0]);
    let top = f.m.add_joint([4.0, 0.0, 3.0]);
    f.m.add_frame(twin, top, f.sec);
    assert_eq!(count(&run(&f.m), IssueKind::CoincidentJoints), 1);
    let w = f.m.constraints.insert(JointConstraint { name: "W".into(), kind: ConstraintKind::Weld { dofs: [true; 6], tolerance: 0.01 } });
    f.m.joints[tip].constraints.push(w);
    f.m.joints[twin].constraints.push(w);
    let issues = run(&f.m);
    assert_eq!(count(&issues, IssueKind::CoincidentJoints), 0, "{issues:?}");
    assert_eq!(count(&issues, IssueKind::UnsupportedPart), 0, "{issues:?}");
    // A constraint with one joint ties nothing.
    let lone = f.m.constraints.insert(JointConstraint { name: "E".into(), kind: ConstraintKind::Equal { dofs: [true; 6] } });
    f.m.joints[tip].constraints.push(lone);
    assert_eq!(count(&run(&f.m), IssueKind::JointConstraint), 1);
}
