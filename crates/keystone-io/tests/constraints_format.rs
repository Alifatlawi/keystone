//! Joint constraints, line springs and area springs are an additive part of
//! the `.ksm` format: saved with the model when present, absent (and the
//! file unchanged) otherwise.

use keystone_core::templates::slab_building;
use keystone_core::*;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

#[test]
fn files_without_constraints_or_springs_are_unchanged() {
    let m = keystone_io::from_str(FIXTURE).unwrap();
    assert!(m.constraints.is_empty());
    assert!(m.joints.values().all(|j| j.constraints.is_empty()));
    assert!(m.frames.values().all(|f| f.line_spring.is_none()));
    assert!(m.areas.values().all(|a| a.springs.is_none()));
    let text = keystone_io::to_string(&m).unwrap();
    for key in ["\"constraints\"", "\"line_spring\"", "\"springs\""] {
        assert!(!text.contains(key), "{key}");
    }
    // Reading and writing again gives the same text.
    assert_eq!(keystone_io::to_string(&keystone_io::from_str(&text).unwrap()).unwrap(), text);
}

#[test]
fn constraint_forces_table_only_with_constraints() {
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    let u = UnitSystem::KN_M_C;
    let r = keystone_solver::analyze(&m).unwrap();
    let names: Vec<&str> = keystone_io::tables::results::all_tables(&m, &r, &u).iter().map(|t| t.name).collect();
    assert!(!names.contains(&"Joint constraint forces"));
    let c = m.constraints.insert(JointConstraint { name: "E".into(), kind: ConstraintKind::Equal { dofs: [true, false, false, false, false, false] } });
    let tops: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.position[2] > 3.0).map(|(id, _)| id).collect();
    for j in tops {
        m.joints[j].constraints.push(c);
    }
    let r = keystone_solver::analyze(&m).unwrap();
    let tables = keystone_io::tables::results::all_tables(&m, &r, &u);
    let t = tables.iter().find(|t| t.name == "Joint constraint forces").expect("table");
    assert!(!t.rows.is_empty());
    assert_eq!(tables[3].name, "Joint constraint forces");
}

#[test]
fn constraints_and_springs_round_trip() {
    let mut m = slab_building(2, 6.0, 1, 5.0, 2, 3.0, 2);
    let kinds = [
        ConstraintKind::Body { dofs: [true, true, false, false, false, true] },
        ConstraintKind::Diaphragm { axis: ConstraintAxis::X },
        ConstraintKind::Plate { axis: ConstraintAxis::Z },
        ConstraintKind::Rod { axis: ConstraintAxis::Y },
        ConstraintKind::Beam { axis: ConstraintAxis::X },
        ConstraintKind::Equal { dofs: [true; 6] },
        ConstraintKind::Local { dofs: [false, false, true, false, false, false] },
        ConstraintKind::Weld { dofs: [true; 6], tolerance: 0.002 },
    ];
    let joints: Vec<JointId> = m.joints.ids().take(6).collect();
    for (k, kind) in kinds.iter().enumerate() {
        let c = m.constraints.insert(JointConstraint { name: format!("C{k}"), kind: *kind });
        m.joints[joints[k % 6]].constraints.push(c);
        m.joints[joints[(k + 1) % 6]].constraints.push(c);
    }
    let f = m.frames.ids().next().unwrap();
    m.frames[f].line_spring = Some(LineSpring { stiffness: [0.0, 2.0e7, 1.0e7], global: false });
    let f2 = m.frames.ids().nth(1).unwrap();
    m.frames[f2].line_spring = Some(LineSpring { stiffness: [0.0, 0.0, 3.0e7], global: true });
    let a = m.areas.ids().next().unwrap();
    m.areas[a].springs = Some(AreaSpring { normal: 5.0e7, in_plane: 1.0e6 });
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"constraints\"") && text.contains("\"line_spring\"") && text.contains("\"springs\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
