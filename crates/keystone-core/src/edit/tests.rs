use super::*;
use crate::loads::PatternType;
use crate::properties::material::Material;
use crate::model::Severity;
use crate::properties::section::{FrameSection, SectionShape};
use crate::{ShellKind, ShellSection};

struct Fx {
    m: Model,
    sec: SectionId,
    shell: ShellSectionId,
    pat: PatternId,
}

fn fx() -> Fx {
    let mut m = Model::new("t");
    let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
    let shell = m.shell_sections.insert(ShellSection::new("SL", mat, ShellKind::Shell, 0.2));
    let pat = m.add_pattern("D", PatternType::Dead, 0.0);
    Fx { m, sec, shell, pat }
}

fn assert_valid(m: &Model) {
    let errs: Vec<_> = m.validate().into_iter().filter(|i| i.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "{errs:?}");
}

fn near(a: V3, b: V3) -> bool {
    distance(a, b) < 1e-9
}

fn all_frames(m: &Model) -> Selection {
    Selection { frames: m.frames.ids().collect(), ..Default::default() }
}

fn portal(f: &mut Fx) -> Selection {
    let (m, s) = (&mut f.m, f.sec);
    let c1 = m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 3.0], s);
    m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 3.0], s);
    let b = m.add_frame_between([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], s);
    m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Gravity, 10e3));
    m.add_frame_load(f.pat, c1, FrameLoadKind::uniform(LoadDirection::GlobalX, 2e3));
    let base = m.joint_at([0.0; 3], 1e-9).unwrap();
    m.joints[base].restraint = [true; 6];
    all_frames(m)
}

#[test]
fn replicate_portal_shares_column_joints() {
    let mut f = fx();
    let mut sel = portal(&mut f);
    sel.joints.extend(f.m.joints.ids());
    let out = replicate_linear(&mut f.m, &sel, [4.0, 0.0, 0.0], 3, &ReplicateOptions::default());
    // 4 bays -> 5 column lines x 2 levels, 5 columns + 4 beams.
    assert_eq!(f.m.joints.len(), 10);
    assert_eq!(f.m.frames.len(), 9);
    assert_eq!(out.frames.len(), 6);
    assert_eq!(out.joints.len(), 8); // distinct joints at x = 4..16, two levels
    let beams = f
        .m
        .frame_loads
        .iter()
        .filter(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, .. }))
        .count();
    assert_eq!(beams, 4);
    let fixed = f.m.joints.values().filter(|j| j.restraint == [true; 6]).count();
    assert_eq!(fixed, 4); // the base joint at x = 0 copied to x = 4 (OR-ed), 8 and 12
    assert_valid(&f.m);
}

#[test]
fn replicate_copies_weld_membership_only() {
    let mut f = fx();
    let mut sel = portal(&mut f);
    sel.joints.extend(f.m.joints.ids());
    let body = f.m.constraints.insert(crate::JointConstraint { name: "B".into(), kind: crate::ConstraintKind::Body { dofs: [true; 6] } });
    let weld = f.m.constraints.insert(crate::JointConstraint { name: "W".into(), kind: crate::ConstraintKind::Weld { dofs: [true; 6], tolerance: 0.01 } });
    let top = f.m.joint_at([0.0, 0.0, 3.0], 1e-9).unwrap();
    f.m.joints[top].constraints = vec![body, weld];
    replicate_linear(&mut f.m, &sel, [0.0, 5.0, 0.0], 1, &ReplicateOptions::default());
    let copy = f.m.joint_at([0.0, 5.0, 3.0], 1e-9).unwrap();
    assert_eq!(f.m.joints[copy].constraints, vec![weld]);
    assert_eq!(f.m.constraint_joints(body), vec![top]);
}

#[test]
fn replicate_without_loads_or_assignments() {
    let mut f = fx();
    let mut sel = portal(&mut f);
    sel.joints.extend(f.m.joints.ids());
    let n = f.m.frame_loads.len();
    let opts = ReplicateOptions { copy_joint_assignments: false, copy_loads: false, copy_groups: false, copy_load_areas: false };
    replicate_linear(&mut f.m, &sel, [0.0, 5.0, 0.0], 1, &opts);
    assert_eq!(f.m.frames.len(), 6);
    assert_eq!(f.m.frame_loads.len(), n);
    assert_eq!(f.m.joints.values().filter(|j| j.is_supported()).count(), 1);
}

#[test]
fn replicate_copies_group_membership_on_request() {
    use crate::groups::ObjectSet;
    let mut f = fx();
    let sel = portal(&mut f);
    let frames: Vec<FrameId> = sel.frames.iter().copied().collect();
    let cols = f.m.add_group("COLS", &ObjectSet { frames: frames[..1].iter().copied().collect(), ..Default::default() });
    let other = f.m.add_group("OTHER", &ObjectSet::default());
    // Default: the copies join no group (as CSI's programs).
    let out = replicate_linear(&mut f.m, &sel, [0.0, 5.0, 0.0], 1, &ReplicateOptions::default());
    assert_eq!(f.m.groups[cols].objects.frames.len(), 1);
    assert!(out.frames.iter().all(|&c| f.m.groups_of(crate::groups::ObjectRef::Frame(c)).is_empty()));
    // With the option: the copy of the grouped frame joins its group, twice for two copies.
    let opts = ReplicateOptions { copy_groups: true, ..Default::default() };
    let out = replicate_linear(&mut f.m, &sel, [0.0, 10.0, 0.0], 2, &opts);
    assert_eq!(out.frames.len(), 2 * sel.frames.len());
    assert_eq!(f.m.groups[cols].objects.frames.len(), 3);
    let a = f.m.frame_endpoints(frames[0]).0;
    for k in [10.0, 20.0] {
        let j = f.m.joint_at([a[0], a[1] + k, a[2]], 1e-9).unwrap();
        assert!(f.m.groups[cols].objects.frames.iter().any(|&c| f.m.frames[c].joint_i == j || f.m.frames[c].joint_j == j));
    }
    assert!(f.m.groups[other].objects.is_empty());
}

#[test]
fn radial_beam_four_times_returns_to_start() {
    let mut f = fx();
    let b = f.m.add_frame_between([1.0, 0.0, 0.0], [2.0, 0.0, 0.0], f.sec);
    f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::GlobalX, 5.0));
    f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Gravity, 7.0));
    f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Local2, 3.0));
    let sel = all_frames(&f.m);
    let out = replicate_radial(&mut f.m, &sel, [0.0; 3], Axis::Z, 90.0, 4, &ReplicateOptions::default());
    assert_eq!(f.m.frames.len(), 4);
    assert_eq!(f.m.joints.len(), 8);
    assert_eq!(out.frames.len(), 3); // the 360 degree copy coincides with the original
    let c = f
        .m
        .frame_between(f.m.joint_at([0.0, 1.0, 0.0], 1e-9).unwrap(), f.m.joint_at([0.0, 2.0, 0.0], 1e-9).unwrap())
        .unwrap();
    let ys: Vec<_> = f.m.frame_loads.iter().filter(|l| l.frame == c).collect();
    assert!(ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::GlobalY, value_start, .. } if (value_start - 5.0).abs() < 1e-9)));
    assert!(ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, value_start, .. } if value_start == 7.0)));
    assert!(ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Local2, value_start, .. } if value_start == 3.0)));
    assert!(!ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::GlobalX, .. })));
    assert_valid(&f.m);
}

#[test]
fn radial_45_degrees_splits_load_into_components() {
    let mut f = fx();
    let b = f.m.add_frame_between([1.0, 0.0, 0.0], [2.0, 0.0, 0.0], f.sec);
    f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::GlobalX, 10.0));
    let sel = all_frames(&f.m);
    let out = replicate_radial(&mut f.m, &sel, [0.0; 3], Axis::Z, 45.0, 1, &ReplicateOptions::default());
    let nf = *out.frames.iter().next().unwrap();
    let h = 10.0 * 0.5f64.sqrt();
    let got: Vec<f64> = f
        .m
        .frame_loads
        .iter()
        .filter(|l| l.frame == nf)
        .filter_map(|l| match l.kind {
            FrameLoadKind::Distributed { value_start, .. } => Some(value_start),
            _ => None,
        })
        .collect();
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|g| (g - h).abs() < 1e-9));
}

#[test]
fn radial_about_x_rotates_local_axis_two() {
    let mut f = fx();
    let b = f.m.add_frame_between([0.0, 1.0, 0.0], [3.0, 1.0, 0.0], f.sec);
    f.m.frames[b].angle = 20.0;
    let sel = all_frames(&f.m);
    let out = replicate_radial(&mut f.m, &sel, [0.0; 3], Axis::X, 90.0, 1, &ReplicateOptions::default());
    let nf = *out.frames.iter().next().unwrap();
    let (pi, pj) = f.m.frame_endpoints(nf);
    assert!(near(pi, [0.0, 0.0, 1.0]) && near(pj, [3.0, 0.0, 1.0]));
    let (_, e2, _) = axes([0.0, 1.0, 0.0], [3.0, 1.0, 0.0], 20.0).unwrap();
    let want = Xform::rotate([0.0; 3], Axis::X, 90.0).vector(e2);
    let (_, got, _) = axes(pi, pj, f.m.frames[nf].angle).unwrap();
    assert!(near(want, got));
}

#[test]
fn mirror_inclined_member_reflects_endpoints_and_loads() {
    let mut f = fx();
    let b = f.m.add_frame_between([1.0, 0.0, 0.0], [3.0, 0.0, 4.0], f.sec);
    f.m.frames[b].angle = 30.0;
    f.m.frames[b].releases = crate::model::Releases::PINNED;
    f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::GlobalX, 5.0));
    f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Gravity, 2.0));
    f.m.add_frame_load(f.pat, b, FrameLoadKind::Point { direction: LoadDirection::Local3, at: 0.5, value: 4.0 });
    let sel = all_frames(&f.m);
    let plane = MirrorPlane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
    let out = replicate_mirror(&mut f.m, &sel, plane, &ReplicateOptions::default());
    assert_eq!(out.frames.len(), 1);
    let nf = *out.frames.iter().next().unwrap();
    let (pi, pj) = f.m.frame_endpoints(nf);
    assert!(near(pi, [-1.0, 0.0, 0.0]) && near(pj, [-3.0, 0.0, 4.0]));
    assert!((f.m.frames[nf].angle + 30.0).abs() < 1e-9, "{}", f.m.frames[nf].angle);
    assert_eq!(f.m.frames[nf].releases, crate::model::Releases::PINNED);
    let (a1, a2, a3) = axes([1.0, 0.0, 0.0], [3.0, 0.0, 4.0], 30.0).unwrap();
    let (b1, b2, b3) = axes(pi, pj, f.m.frames[nf].angle).unwrap();
    let r = Xform::mirror(plane);
    assert!(near(b1, r.vector(a1)) && near(b2, r.vector(a2)) && near(b3, scale(r.vector(a3), -1.0)));
    assert!(near(cross(b1, b2), b3));
    let loads: Vec<_> = f.m.frame_loads.iter().filter(|l| l.frame == nf).map(|l| l.kind.clone()).collect();
    assert!(loads.iter().any(|k| matches!(k, FrameLoadKind::Distributed { direction: LoadDirection::GlobalX, value_start, .. } if *value_start == -5.0)));
    assert!(loads.iter().any(|k| matches!(k, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, value_start, .. } if *value_start == 2.0)));
    assert!(loads.iter().any(|k| matches!(k, FrameLoadKind::Point { direction: LoadDirection::Local3, value, .. } if *value == -4.0)));
    assert_valid(&f.m);
}

#[test]
fn mirror_area_keeps_normal_on_reflected_side() {
    let mut f = fx();
    let js: Vec<JointId> =
        [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 2.0, 0.0], [1.0, 2.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
    let a = f.m.add_area(js, f.shell);
    f.m.add_area_load(f.pat, a, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: 3.0 });
    let sel = Selection { areas: BTreeSet::from([a]), ..Default::default() };
    let plane = MirrorPlane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
    let out = replicate_mirror(&mut f.m, &sel, plane, &ReplicateOptions::default());
    let na = *out.areas.iter().next().unwrap();
    let pts = f.m.area_points(na);
    let n = cross(sub(pts[1], pts[0]), sub(pts[3], pts[0]));
    assert!(n[2] > 0.0, "reflection across x=0 keeps the +Z normal");
    assert!(f
        .m
        .area_loads
        .iter()
        .any(|l| l.area == na && matches!(l.kind, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value } if value == -3.0)));
    assert_eq!(f.m.joints.len(), 8);
    assert_valid(&f.m);
}

#[test]
fn mirror_copies_joint_assignments_and_loads() {
    let mut f = fx();
    let j = f.m.add_joint([2.0, 1.0, 0.0]);
    f.m.joints[j].restraint = [true, true, true, false, false, false];
    f.m.joints[j].mass = [10.0; 6];
    f.m.add_joint_load(f.pat, j, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let sel = Selection { joints: BTreeSet::from([j]), ..Default::default() };
    let plane = MirrorPlane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
    let out = replicate_mirror(&mut f.m, &sel, plane, &ReplicateOptions::default());
    let nj = *out.joints.iter().next().unwrap();
    assert!(near(f.m.joints[nj].position, [-2.0, 1.0, 0.0]));
    assert_eq!(f.m.joints[nj].restraint, f.m.joints[j].restraint);
    assert_eq!(f.m.joints[nj].mass, [10.0; 6]);
    let l = f.m.joint_loads.iter().find(|l| l.joint == nj).unwrap();
    assert_eq!(l.values, [-1.0, 2.0, 3.0, 4.0, -5.0, -6.0]);
}

#[test]
fn merge_joints_repoints_and_sums() {
    let mut f = fx();
    let a = f.m.add_joint([0.0; 3]);
    let b = f.m.add_joint([5.0, 0.0, 0.0]);
    let c = f.m.add_joint([5.0, 0.0, 0.0]);
    let d = f.m.add_joint([5.0, 5.0, 0.0]);
    let e = f.m.add_joint([5.0, 0.0, 1e-9]);
    let f1 = f.m.add_frame(a, b, f.sec);
    let f2 = f.m.add_frame(c, d, f.sec);
    let f3 = f.m.add_frame(b, c, f.sec); // collapses
    f.m.add_frame_load(f.pat, f3, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0));
    f.m.joints[b].mass = [1.0; 6];
    f.m.joints[c].mass = [2.0; 6];
    f.m.joints[c].spring = [3.0; 6];
    f.m.joints[b].spring = [1.0; 6];
    f.m.joints[c].restraint = [true, false, false, false, false, false];
    f.m.joints[e].restraint = [false, true, false, false, false, false];
    f.m.add_joint_load(f.pat, c, [1.0; 6]);
    let diaph = f.m.diaphragms.insert(crate::Diaphragm { name: "D1".into() });
    f.m.joints[c].diaphragm = Some(diaph);
    let n = merge_joints(&mut f.m, 1e-6);
    assert_eq!(n, 2);
    assert_eq!(f.m.joints.len(), 3);
    assert!(f.m.frames.contains(f1) && f.m.frames.contains(f2) && !f.m.frames.contains(f3));
    assert_eq!(f.m.frames[f2].joint_i, b);
    assert!(f.m.frame_loads.is_empty());
    assert_eq!(f.m.joint_loads[0].joint, b);
    assert_eq!(f.m.joints[b].mass, [3.0; 6]);
    assert_eq!(f.m.joints[b].spring, [4.0; 6]);
    assert_eq!(f.m.joints[b].restraint, [true, true, false, false, false, false]);
    assert_eq!(f.m.joints[b].diaphragm, Some(diaph));
    assert_valid(&f.m);
}

#[test]
fn merge_collapses_quad_to_triangle() {
    let mut f = fx();
    let p: Vec<JointId> =
        [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [2.0, 2.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
    let a = f.m.add_area(p, f.shell);
    assert_eq!(merge_joints(&mut f.m, 1e-6), 1);
    assert_eq!(f.m.areas[a].joints.len(), 3);
    assert_valid(&f.m);
}

#[test]
fn move_objects_connects_to_existing() {
    let mut f = fx();
    let c1 = f.m.add_frame_between([0.0; 3], [0.0, 0.0, 3.0], f.sec);
    let b = f.m.add_frame_between([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], f.sec);
    let lone = f.m.add_frame_between([10.0, 0.0, 0.0], [10.0, 0.0, 3.0], f.sec);
    let sel = Selection { frames: BTreeSet::from([lone]), ..Default::default() };
    let merged = move_objects(&mut f.m, &sel, [-5.0, 0.0, 0.0]);
    assert_eq!(merged, 0); // now at x = 5, nothing coincident
    let merged = move_objects(&mut f.m, &sel, [-5.0, 0.0, 0.0]);
    assert_eq!(merged, 2);
    assert_eq!(f.m.joints.len(), 3);
    assert!(f.m.frames.contains(c1) && f.m.frames.contains(b) && f.m.frames.contains(lone));
    assert_eq!(f.m.frames[lone].joint_i, f.m.frames[c1].joint_i);
    assert_valid(&f.m);
}

#[test]
fn divide_frame_into_four_preserves_loads() {
    let mut f = fx();
    let fr = f.m.add_frame_between([0.0; 3], [8.0, 0.0, 0.0], f.sec);
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 0.1, end: 0.9, value_start: 2.0, value_end: 10.0 });
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.3, value: 9.0 });
    // Exact total: 0.5 * (2 + 10) * 0.8 * 8 = 38.4
    let parts = divide_frame(&mut f.m, fr, 4);
    assert_eq!(parts.len(), 4);
    assert_eq!(f.m.frames.len(), 4);
    assert_eq!(f.m.joints.len(), 5);
    for (k, p) in parts.iter().enumerate() {
        let (a, b) = f.m.frame_endpoints(*p);
        assert!(near(a, [2.0 * k as f64, 0.0, 0.0]) && near(b, [2.0 * (k + 1) as f64, 0.0, 0.0]), "{k}");
    }
    let total: f64 = f
        .m
        .frame_loads
        .iter()
        .filter_map(|l| match l.kind {
            FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => {
                Some(0.5 * (value_start + value_end) * (end - start) * f.m.frame_length(l.frame))
            }
            _ => None,
        })
        .sum();
    assert!((total - 38.4).abs() < 1e-9, "{total}");
    let points: Vec<f64> = f
        .m
        .frame_loads
        .iter()
        .filter_map(|l| match l.kind {
            FrameLoadKind::Point { at, .. } => {
                let (a, _) = f.m.frame_endpoints(l.frame);
                Some(a[0] + at * f.m.frame_length(l.frame))
            }
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 1);
    assert!((points[0] - 2.4).abs() < 1e-9);
    assert_valid(&f.m);
}

#[test]
fn divide_at_crossing_and_existing_joint() {
    let mut f = fx();
    let d1 = f.m.add_frame_between([0.0; 3], [4.0, 0.0, 4.0], f.sec);
    let d2 = f.m.add_frame_between([4.0, 0.0, 0.0], [0.0, 0.0, 4.0], f.sec);
    let beam = f.m.add_frame_between([0.0, 5.0, 0.0], [6.0, 5.0, 0.0], f.sec);
    f.m.add_joint([3.0, 5.0, 0.0]);
    let sel = BTreeSet::from([d1, d2, beam]);
    let created = divide_frames_at_intersections(&mut f.m, &sel);
    assert_eq!(created.len(), 3);
    assert_eq!(f.m.frames.len(), 6);
    let center = f.m.joint_at([2.0, 0.0, 2.0], 1e-9).unwrap();
    assert_eq!(f.m.frames.values().filter(|fr| fr.joint_i == center || fr.joint_j == center).count(), 4);
    let total: f64 = f.m.frames.ids().map(|x| f.m.frame_length(x)).sum();
    assert!((total - (2.0 * 32f64.sqrt() + 6.0)).abs() < 1e-9);
    assert_valid(&f.m);
    // Running again changes nothing.
    let sel = all_frames(&f.m).frames;
    assert!(divide_frames_at_intersections(&mut f.m, &sel).is_empty());
}

/// Resultant of every frame load in `pattern` on frames along global X from
/// x = 0: (distributed force, its moment about x = 0, point force, its
/// moment, temperature sum per frame-metre).
fn load_resultants(m: &Model) -> (f64, f64, f64, f64, f64) {
    let mut r = (0.0, 0.0, 0.0, 0.0, 0.0);
    for l in &m.frame_loads {
        let (a, _) = m.frame_endpoints(l.frame);
        let len = m.frame_length(l.frame);
        match l.relative_kind(len) {
            FrameLoadKind::Distributed { start, end, value_start: w0, value_end: w1, .. } => {
                let (x0, x1) = (a[0] + start * len, a[0] + end * len);
                let h = x1 - x0;
                r.0 += 0.5 * (w0 + w1) * h;
                // ∫ w(x)·x dx for a linear w over [x0, x1].
                r.1 += h * (w0 * (2.0 * x0 + x1) + w1 * (x0 + 2.0 * x1)) / 6.0;
            }
            FrameLoadKind::Point { at, value, .. } => {
                r.2 += value;
                r.3 += value * (a[0] + at * len);
            }
            FrameLoadKind::Temperature { delta } => r.4 += delta * len,
            FrameLoadKind::PointMoment { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. } => {}
        }
    }
    r
}

#[test]
fn join_restores_divided_frame_and_conserves_loads() {
    let mut f = fx();
    let fr = f.m.add_frame_between([0.0; 3], [8.0, 0.0, 0.0], f.sec);
    f.m.frames[fr].releases.i = [false, false, false, false, true, true];
    f.m.frames[fr].offsets = crate::model::EndOffsets { i: 0.2, j: 0.3, rigid_factor: 0.5 };
    let g = LoadDirection::Gravity;
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::Distributed { direction: g, start: 0.1, end: 0.9, value_start: 2.0, value_end: 10.0 });
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::uniform(g, 4.0));
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::Point { direction: g, at: 0.3, value: 9.0 });
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::Point { direction: g, at: 0.5, value: 5.0 });
    f.m.add_frame_load(f.pat, fr, FrameLoadKind::Temperature { delta: 25.0 });
    let before = load_resultants(&f.m);
    let parts = divide_frame(&mut f.m, fr, 4);
    assert_eq!(f.m.frames.len(), 4);
    let divided = load_resultants(&f.m);
    let removed = join_collinear_frames(&mut f.m, &parts.iter().copied().collect());
    assert_eq!(removed, 3);
    assert_eq!(f.m.frames.len(), 1);
    assert_eq!(f.m.joints.len(), 2, "interior joints are removed");
    let joined = &f.m.frames[fr];
    assert!((f.m.frame_length(fr) - 8.0).abs() < 1e-12);
    assert_eq!(joined.releases.i, [false, false, false, false, true, true]);
    assert_eq!(joined.releases.j, [false; 6]);
    assert_eq!(joined.offsets, crate::model::EndOffsets { i: 0.2, j: 0.3, rigid_factor: 0.5 });
    let after = load_resultants(&f.m);
    for (x, y, z) in [(before.0, divided.0, after.0), (before.1, divided.1, after.1), (before.2, divided.2, after.2), (before.3, divided.3, after.3), (before.4, divided.4, after.4)] {
        assert!((x - y).abs() < 1e-9 && (x - z).abs() < 1e-9, "{x} {y} {z}");
    }
    // The split pieces of each distributed load become one load again.
    let dist: Vec<_> = f.m.frame_loads.iter().filter(|l| matches!(l.kind, FrameLoadKind::Distributed { .. })).collect();
    assert_eq!(dist.len(), 2);
    assert_eq!(f.m.frame_loads.len(), 5);
    let trapezoid = dist
        .iter()
        .find_map(|l| match l.kind {
            FrameLoadKind::Distributed { start, end, value_start, value_end, .. } if value_start != value_end => {
                Some((start, end, value_start, value_end))
            }
            _ => None,
        })
        .unwrap();
    let (s, e, w0, w1) = trapezoid;
    assert!((s - 0.1).abs() < 1e-12 && (e - 0.9).abs() < 1e-12 && (w0 - 2.0).abs() < 1e-9 && (w1 - 10.0).abs() < 1e-9);
    assert_valid(&f.m);
}

#[test]
fn join_respects_releases_sections_and_used_joints() {
    let mut f = fx();
    let a = f.m.add_frame_between([0.0; 3], [2.0, 0.0, 0.0], f.sec);
    let b = f.m.add_frame_between([2.0, 0.0, 0.0], [4.0, 0.0, 0.0], f.sec);
    let c = f.m.add_frame_between([4.0, 0.0, 0.0], [6.0, 0.0, 0.0], f.sec);
    let d = f.m.add_frame_between([6.0, 0.0, 0.0], [8.0, 0.0, 0.0], f.sec);
    // A support under the second joint: kept (the analysis connects it).
    let j2 = f.m.joint_at([2.0, 0.0, 0.0], 1e-9).unwrap();
    f.m.joints[j2].restraint = [false, false, true, false, false, false];
    // An interior release between c and d blocks that join.
    f.m.frames[c].releases.j[5] = true;
    let n = join_collinear_frames(&mut f.m, &BTreeSet::from([a, b, c, d]));
    assert_eq!(n, 2);
    assert_eq!(f.m.frames.len(), 2);
    assert!(f.m.joints.contains(j2));
    assert!((f.m.frame_length(a) - 6.0).abs() < 1e-12);
    assert!(f.m.frames[a].releases.j[5]);
    assert!(f.m.frames.contains(d));
    assert_eq!(f.m.joints.len(), 4);

    // A different section, or a non-collinear or reversed frame, is not joined.
    let mut f = fx();
    let other = f.m.sections.insert(FrameSection::new("C", f.m.sections[f.sec].material, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let p = f.m.add_frame_between([0.0; 3], [2.0, 0.0, 0.0], f.sec);
    let q = f.m.add_frame_between([2.0, 0.0, 0.0], [4.0, 0.0, 0.0], other);
    let r = f.m.add_frame_between([4.0, 0.0, 0.0], [6.0, 0.0, 1.0], other);
    let s = f.m.add_frame_between([8.0, 0.0, 2.0], [6.0, 0.0, 1.0], other);
    assert_eq!(join_collinear_frames(&mut f.m, &BTreeSet::from([p, q, r, s])), 0);
    assert_eq!(f.m.frames.len(), 4);
}

#[test]
fn join_stops_where_selected_members_meet_and_keeps_slab_joints() {
    let mut f = fx();
    // Two collinear beams with a column below their common joint.
    let b1 = f.m.add_frame_between([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], f.sec);
    let b2 = f.m.add_frame_between([4.0, 0.0, 3.0], [8.0, 0.0, 3.0], f.sec);
    let col = f.m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 3.0], f.sec);
    // Everything selected: the column ends at the joint, so it stays a boundary.
    assert_eq!(join_collinear_frames(&mut f.m, &BTreeSet::from([b1, b2, col])), 0);
    // Only the beams selected: they are joined across the column, which stays.
    assert_eq!(join_collinear_frames(&mut f.m, &BTreeSet::from([b1, b2])), 1);
    assert!(f.m.frame_endpoints(b1).1 == [8.0, 0.0, 3.0]);
    assert!(f.m.joint_at([4.0, 0.0, 3.0], 1e-9).is_some());

    // A slab divided with its edge beam split, then joined: the mesh joints stay.
    let mut f = fx();
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0], [0.0, 3.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
    let area = f.m.add_area(js.clone(), f.shell);
    let beam = f.m.add_frame(js[0], js[1], f.sec);
    f.m.add_frame_load(f.pat, beam, FrameLoadKind::uniform(LoadDirection::Gravity, 3.0));
    mesh::divide_area_with(&mut f.m, area, 4, 3, true);
    assert_eq!(f.m.frames.len(), 4);
    let joints = f.m.joints.len();
    let all = all_frames(&f.m).frames;
    assert_eq!(join_collinear_frames(&mut f.m, &all), 3);
    assert_eq!(f.m.frames.len(), 1);
    assert_eq!(f.m.joints.len(), joints);
    assert_eq!(f.m.frame_loads.len(), 1);
    assert_valid(&f.m);
}

#[test]
fn extrude_joints_makes_columns() {
    let mut f = fx();
    let js: BTreeSet<JointId> =
        [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [8.0, 0.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
    let out = extrude_joints_to_frames(&mut f.m, &js, [0.0, 0.0, 3.0], 2, f.sec);
    assert_eq!(out.len(), 6);
    assert_eq!(f.m.joints.len(), 9);
    assert!(f.m.joint_at([4.0, 0.0, 6.0], 1e-9).is_some());
    assert_valid(&f.m);
}

#[test]
fn extrude_frames_makes_ccw_quads() {
    let mut f = fx();
    let a = f.m.add_frame_between([0.0; 3], [4.0, 0.0, 0.0], f.sec);
    let b = f.m.add_frame_between([4.0, 0.0, 0.0], [8.0, 0.0, 0.0], f.sec);
    let frames = BTreeSet::from([a, b]);
    let areas = extrude_frames_to_areas(&mut f.m, &frames, [0.0, 4.0, 0.0], 1, f.shell);
    assert_eq!(areas.len(), 2);
    assert_eq!(f.m.joints.len(), 6);
    let p = f.m.area_points(areas[0]);
    assert!(near(p[0], [0.0; 3]) && near(p[1], [4.0, 0.0, 0.0]) && near(p[2], [4.0, 4.0, 0.0]) && near(p[3], [0.0, 4.0, 0.0]));
    for a in &areas {
        let p = f.m.area_points(*a);
        let n = cross(sub(p[1], p[0]), sub(p[3], p[0]));
        assert!(n[2] > 0.0);
        assert!((polygon_area(&p) - 16.0).abs() < 1e-9);
    }
    let none = extrude_frames_to_areas(&mut f.m, &frames, [1.0, 0.0, 0.0], 1, f.shell);
    assert!(none.is_empty());
    assert_valid(&f.m);
}

#[test]
fn delete_objects_removes_everything_selected() {
    let mut f = fx();
    let sel = portal(&mut f);
    let del = Selection {
        frames: BTreeSet::from([*sel.frames.iter().next().unwrap()]),
        joints: BTreeSet::from([f.m.joint_at([4.0, 0.0, 3.0], 1e-9).unwrap()]),
        ..Default::default()
    };
    delete_objects(&mut f.m, &del);
    assert_eq!(f.m.joints.len(), 3);
    assert_eq!(f.m.frames.len(), 0); // the joint took its two frames with it
    assert_valid(&f.m);
}
