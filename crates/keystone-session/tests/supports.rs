//! Support and release type commands through the session: one undo step
//! each, refusals with reasons, stability warnings with cause and fix, and
//! the analysis sees the result.

use keystone_core::*;
use keystone_session::Session;
use std::collections::BTreeSet;

fn portal() -> Session {
    Session::new(templates::portal_frame_2d(2, 6.0, 1, 3.5))
}

fn bases(s: &Session) -> BTreeSet<JointId> {
    s.model.joints.iter().filter(|(_, j)| j.position[2] == 0.0).map(|(id, _)| id).collect()
}

fn beams(s: &Session) -> BTreeSet<FrameId> {
    s.model.frames.iter().filter(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).collect()
}

#[test]
fn preset_support_is_one_undo_step_and_creates_the_type_once() {
    let mut s = portal();
    let joints = bases(&s);
    let before = s.model.clone();
    s.assign_support_preset(&joints, SupportPreset::Pinned).unwrap().expect("changed");
    let id = s.model.support_types.find("Pinned").expect("type created");
    assert!(joints.iter().all(|&j| s.model.support_type_of(j) == Some(id)));
    assert!(joints.iter().all(|&j| s.model.joints[j].restraint == restraint::PINNED));
    // Again: no second type.
    s.assign_support_preset(&joints, SupportPreset::Pinned).unwrap();
    assert_eq!(s.model.support_types.len(), 1);
    s.undo();
    s.undo();
    assert_eq!(s.model, before);
    // Refusals.
    assert!(s.assign_support_preset(&BTreeSet::new(), SupportPreset::Fixed).is_err());
    let bad = SupportType { name: "Bad".into(), dofs: [DofSupport::Spring(-1.0); 6], axes: None };
    assert!(s.add_support_type(bad).is_err());
}

#[test]
fn editing_a_support_type_moves_its_joints_and_the_results() {
    let mut s = portal();
    let joints = bases(&s);
    s.assign_support_preset(&joints, SupportPreset::Fixed).unwrap();
    let id = s.model.support_types.find("Fixed").unwrap();
    let r_fixed = s.analyze().unwrap();
    let mut t = s.model.support_types[id].clone();
    t.name = "Base".into();
    for k in 3..6 {
        t.dofs[k] = DofSupport::Free;
    }
    s.edit_support_type(id, t).unwrap().expect("changed");
    assert!(joints.iter().all(|&j| s.model.joints[j].restraint == restraint::PINNED));
    let r_pinned = s.analyze().unwrap();
    assert_ne!(format!("{:?}", r_fixed.cases.values().next()), format!("{:?}", r_pinned.cases.values().next()));
    // Deleting the type keeps the joints' supports.
    s.delete_support_type(id).unwrap();
    assert!(joints.iter().all(|&j| s.model.joints[j].restraint == restraint::PINNED && s.model.joints[j].support.is_none()));
}

#[test]
fn double_torsion_release_warns_with_cause_and_fix() {
    let mut s = portal();
    let frames = beams(&s);
    let mut r = ReleasePreset::PinnedBoth.releases();
    r.i[3] = true;
    r.j[3] = true;
    s.add_release_type(ReleaseType { name: "Spinning".into(), releases: r }).unwrap();
    let id = s.model.release_types.find("Spinning").unwrap();
    let (changed, warnings) = s.assign_release_type(&frames, id).unwrap();
    assert!(changed.is_some());
    assert_eq!(warnings.len(), 1);
    let w = &warnings[0];
    assert!(w.text.contains("torsion T is released at both ends"), "{}", w.text);
    assert!(w.cause.as_deref().unwrap().contains("no torsional stiffness"));
    assert!(w.help.as_deref().unwrap().contains("Keep T at one end"));
    assert_eq!(w.objects.len(), frames.len());
    assert_eq!(w.open, Some(Topic::Releases));
    // The truss-bar preset is stable: no warning when assigned as a type.
    s.assign_release_preset(&frames, ReleasePreset::TrussBar).unwrap();
    let id = s.model.release_types.find("Truss bar").unwrap();
    let (_, warnings) = s.assign_release_type(&frames, id).unwrap();
    assert!(warnings.is_empty());
}

#[test]
fn partial_fixity_release_type_softens_the_beam_ends() {
    let mut s = portal();
    let frames = beams(&s);
    let mut r = Releases::NONE;
    r.i[5] = true;
    r.j[5] = true;
    r.spring_i[5] = 1.0e7;
    r.spring_j[5] = 1.0e7;
    s.add_release_type(ReleaseType { name: "Semi-rigid".into(), releases: r }).unwrap();
    let id = s.model.release_types.find("Semi-rigid").unwrap();
    let (_, warnings) = s.assign_release_type(&frames, id).unwrap();
    assert!(warnings.is_empty(), "springs hold the moments");
    assert!(frames.iter().all(|&f| s.model.release_type_of(f) == Some(id)));
    s.analyze().expect("semi-rigid frame analyses");
    // Types from existing releases: a frame released by hand gets a type.
    let other = s.model.frames.ids().find(|f| !frames.contains(f)).unwrap();
    s.edit("pin by hand", |m| m.frames[other].releases = Releases::PINNED);
    s.release_types_from_frames().unwrap();
    assert_eq!(s.model.release_type_of(other), s.model.release_types.find("Pinned both ends"));
}
