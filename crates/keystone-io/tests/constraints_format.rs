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
    m.frames[f].line_spring = Some(LineSpring::new([0.0, 2.0e7, 1.0e7], false));
    let f2 = m.frames.ids().nth(1).unwrap();
    m.frames[f2].line_spring = Some(LineSpring::new([0.0, 0.0, 3.0e7], true));
    let a = m.areas.ids().next().unwrap();
    m.areas[a].springs = Some(AreaSpring { normal: 5.0e7, in_plane: 1.0e6 });
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"constraints\"") && text.contains("\"line_spring\"") && text.contains("\"springs\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
    // Translational springs only: no rotational stiffness written.
    assert!(!text.contains("\"rotation\""));
    // Rotational line springs and automatic axes are kept.
    let mut spring = LineSpring::new([0.0, 1.0e7, 0.0], false);
    spring.rotation = [4.0e5, 0.0, 2.0e5];
    m.frames[f].line_spring = Some(spring);
    let c = m.constraints.ids().nth(1).unwrap();
    m.constraints[c].kind = ConstraintKind::Diaphragm { axis: ConstraintAxis::Auto };
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"rotation\"") && text.contains("\"Auto\""));
    assert_eq!(keystone_io::from_str(&text).unwrap(), m);
}

#[test]
fn spring_tables_only_with_springs() {
    // A 6 m beam on a vertical foundation k = 20000 kN/m² under 10 kN/m:
    // it settles q/k = 0.5 mm, the springs push back 10 kN/m (q2, local 2 =
    // Z), and the resultant is 60 kN up with no moment about the middle.
    let mut m = Model::new("springs");
    let mat = m.materials.insert(Material::steel("S", 355.0e6, 510.0e6));
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::General(SectionProperties { area: 0.01, torsion: 1e-5, i33: 1e-4, i22: 1e-5, ..Default::default() })));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([6.0, 0.0, 0.0]);
    m.joints[a].restraint = [true, true, false, true, false, true];
    let f = m.add_frame(a, b, sec);
    let (p, _) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e4));
    let u = UnitSystem::KN_M_C;
    // Simply supported first: no spring tables.
    let mut simple = m.clone();
    simple.joints[a].restraint[2] = true;
    simple.joints[b].restraint[2] = true;
    let r = keystone_solver::analyze(&simple).unwrap();
    let names: Vec<&str> = keystone_io::tables::results::all_tables(&simple, &r, &u).iter().map(|t| t.name).collect();
    assert!(!names.iter().any(|n| n.contains("pring")), "{names:?}");
    m.frames[f].line_spring = Some(LineSpring::new([0.0, 2.0e7, 0.0], false));
    let r = keystone_solver::analyze(&m).unwrap();
    let tables = keystone_io::tables::results::all_tables(&m, &r, &u);
    let names: Vec<&str> = tables.iter().map(|t| t.name).collect();
    let at = names.iter().position(|n| *n == "Area forces").unwrap();
    assert_eq!(&names[at + 1..at + 3], &["Line spring forces", "Spring resultants"]);
    let t = &tables[at + 1];
    assert!(t.headers[5].starts_with("q2 (kN/m)"), "{:?}", t.headers);
    assert!(t.rows.iter().all(|row| row[5] == "10" || row[5].starts_with("10.000") || row[5].starts_with("9.999")), "{:?}", t.rows);
    let res = &tables[at + 2];
    assert_eq!(res.rows.len(), 1);
    assert_eq!(res.rows[0][0], format!("Frame {}", m.frames[f].name));
    assert!(res.rows[0][5].starts_with("60") && res.rows[0][7] == "0", "{:?}", res.rows[0]);
}
