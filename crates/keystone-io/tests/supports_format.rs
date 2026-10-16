//! Support types, release types and partial fixity are an additive part of
//! the `.ksm` format: saved when present, absent (and the file unchanged)
//! otherwise.

use keystone_core::*;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

#[test]
fn files_without_types_are_unchanged() {
    let m = keystone_io::from_str(FIXTURE).unwrap();
    assert!(m.support_types.is_empty() && m.release_types.is_empty());
    let text = keystone_io::to_string(&m).unwrap();
    for key in ["\"support_types\"", "\"release_types\"", "\"support\"", "\"release_type\"", "\"spring_i\"", "\"spring_j\""] {
        assert!(!text.contains(key), "{key}");
    }
    assert_eq!(keystone_io::to_string(&keystone_io::from_str(&text).unwrap()).unwrap(), text);
}

#[test]
fn types_and_partial_fixity_round_trip() {
    let mut m = templates::portal_frame_2d(2, 6.0, 1, 3.5);
    let bases: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.position[2] == 0.0).map(|(id, _)| id).collect();
    // Supports from the template, given types: values (and results) unchanged.
    let before: Vec<([bool; 6], [f64; 6])> = bases.iter().map(|&j| (m.joints[j].restraint, m.joints[j].spring)).collect();
    let (created, tagged) = m.types_from_existing_supports();
    assert!(created >= 1 && tagged == bases.len());
    let after: Vec<([bool; 6], [f64; 6])> = bases.iter().map(|&j| (m.joints[j].restraint, m.joints[j].spring)).collect();
    assert_eq!(before, after);
    // A user type with a spring and rotated axes.
    let t = m.support_types.insert(SupportType {
        name: "Elastic".into(),
        dofs: [DofSupport::Fixed, DofSupport::Fixed, DofSupport::Spring(2.5e7), DofSupport::Free, DofSupport::Spring(1.0e6), DofSupport::Free],
        axes: Some([0.0, 15.0, 0.0]),
    });
    m.assign_support_type([bases[0]], t);
    // A release type with partial fixity.
    let mut r = ReleasePreset::PinnedEnd.releases();
    r.spring_j[5] = 3.0e6;
    let h = m.release_types.insert(ReleaseType { name: "Semi-rigid".into(), releases: r });
    let f = m.frames.first_id().unwrap();
    m.assign_release_type([f], h);

    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"support_types\"") && text.contains("\"release_types\"") && text.contains("\"spring_j\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.support_type_of(bases[0]), Some(t));
    assert_eq!(back.release_type_of(f), Some(h));
    assert_eq!(back.frames[f].releases.spring_j[5], 3.0e6);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
