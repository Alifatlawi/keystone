//! Tributary areas and reduction factors found from a model, checked by hand.

use super::*;
use keystone_core::{Distribution, LoadAreaLoad, LoadDirection, Model, PatternType, templates};

/// A 2 × 2 bay, three-storey frame (bays 8 m in X, 6 m in Y, storeys 3.5 m)
/// whose floors are two-way floor load areas with a live load of 2.4 kPa.
fn building() -> Model {
    let mut m = templates::space_frame(2, 8.0, 2, 6.0, 3, 3.5);
    let live = m.patterns.find("LIVE").unwrap();
    m.frame_loads.retain(|l| l.pattern != live);
    for k in 1..=3 {
        let z = 3.5 * k as f64;
        for (x0, y0) in [(0.0, 0.0), (8.0, 0.0), (0.0, 6.0), (8.0, 6.0)] {
            let j: Vec<_> = [[x0, y0], [x0 + 8.0, y0], [x0 + 8.0, y0 + 6.0], [x0, y0 + 6.0]]
                .iter()
                .map(|q| m.joint_at([q[0], q[1], z], 1e-6).unwrap())
                .collect();
            m.add_load_area(j, Distribution::TwoWay, vec![LoadAreaLoad::uniform(live, 2400.0, LoadDirection::Gravity)]);
        }
    }
    m
}

fn column(m: &Model, x: f64, y: f64, z_bottom: f64) -> FrameId {
    let jb = m.joint_at([x, y, z_bottom], 1e-6).unwrap();
    let jt = m.joint_at([x, y, z_bottom + 3.5], 1e-6).unwrap();
    m.frames.iter().find(|(_, f)| f.joint_i == jb && f.joint_j == jt).map(|(id, _)| id).unwrap()
}

fn beam(m: &Model, a: [f64; 3], b: [f64; 3]) -> FrameId {
    let (ja, jb) = (m.joint_at(a, 1e-6).unwrap(), m.joint_at(b, 1e-6).unwrap());
    m.frames.iter().find(|(_, f)| (f.joint_i == ja && f.joint_j == jb) || (f.joint_i == jb && f.joint_j == ja)).map(|(id, _)| id).unwrap()
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn tributary_areas_of_columns_and_beams() {
    let m = building();
    let (t, notes) = tributaries(&m, &LiveReduction::default());
    assert!(notes.is_empty(), "{notes:?}");
    // Interior column at the base: cell 8 × 6 m on each of three floors.
    let c = &t[&column(&m, 8.0, 6.0, 0.0)];
    assert_eq!((c.role, c.floors, c.kind), (MemberRole::Column, 3, asce7::ElementKind::Column));
    assert!(close(c.area, 144.0, 1e-6), "{}", c.area);
    assert!(close(c.l0, 2400.0, 1e-9));
    // The same column in the top storey: one floor.
    let c = &t[&column(&m, 8.0, 6.0, 7.0)];
    assert_eq!(c.floors, 1);
    assert!(close(c.area, 48.0, 1e-6));
    // Edge (4 × ... ) and corner columns: half and quarter cells, no cantilever.
    let e = &t[&column(&m, 8.0, 0.0, 0.0)];
    assert!(close(e.area, 72.0, 1e-6) && e.kind == asce7::ElementKind::Column, "{e:?}");
    let k = &t[&column(&m, 0.0, 0.0, 0.0)];
    assert!(close(k.area, 36.0, 1e-6) && k.kind == asce7::ElementKind::Column, "{k:?}");
    // Two-way 8 × 6 m panels: the 6 m side takes the triangle 6²/4 = 9 m²,
    // the 8 m side the trapezoid (48 − 2·9)/2 = 15 m².
    let b = &t[&beam(&m, [0.0, 6.0, 3.5], [8.0, 6.0, 3.5])];
    assert_eq!((b.role, b.floors, b.kind), (MemberRole::Beam, 1, asce7::ElementKind::Beam));
    assert!(close(b.area, 30.0, 1e-6), "{}", b.area);
    assert!(close(t[&beam(&m, [0.0, 0.0, 3.5], [8.0, 0.0, 3.5])].area, 15.0, 1e-6));
    assert!(close(t[&beam(&m, [8.0, 0.0, 3.5], [8.0, 6.0, 3.5])].area, 18.0, 1e-6));
}

#[test]
fn asce7_factors_from_the_model() {
    let m = building();
    let r = compute(&m, &LiveReduction::default());
    let live_case = m.cases.find("LIVE").unwrap();
    let dead_case = m.cases.find("DEAD").unwrap();
    assert_eq!(r.cases.get(&live_case), Some(&PatternUse::Floor));
    assert!(!r.cases.contains_key(&dead_case));
    // Interior base column: KLL·AT = 4·144 = 576 m², 0.25 + 4.57/24 = 0.4404 (≥ 0.40, three floors).
    let c = column(&m, 8.0, 6.0, 0.0);
    assert!(close(r.factor(c, live_case), 0.25 + 4.57 / 24.0, 1e-12));
    assert_eq!(r.factor(c, dead_case), 1.0);
    // Top storey: 4·48 = 192 m²: 0.25 + 4.57/√192 = 0.5798.
    assert!(close(r.factor(column(&m, 8.0, 6.0, 7.0), live_case), 0.25 + 4.57 / 192f64.sqrt(), 1e-12));
    // Corner column: 4·36 = 144 m²: 0.25 + 4.57/12 = 0.6308.
    assert!(close(r.factor(column(&m, 0.0, 0.0, 0.0), live_case), 0.25 + 4.57 / 12.0, 1e-12));
    // Interior beam: KLL = 2, 2·30 = 60 m²: 0.25 + 4.57/√60 = 0.8400.
    assert!(close(r.factor(beam(&m, [0.0, 6.0, 3.5], [8.0, 6.0, 3.5]), live_case), 0.25 + 4.57 / 60f64.sqrt(), 1e-12));
    // Edge beam: 2·15 = 30 m² < 37.16 m²: not reduced.
    assert_eq!(r.factor(beam(&m, [0.0, 0.0, 3.5], [8.0, 0.0, 3.5]), live_case), 1.0);
    // Values given per member win.
    let mut s = LiveReduction::default();
    s.members.insert(c, MemberInput { area: Some(37.2), floors: Some(1), ..MemberInput::default() });
    let r = compute(&m, &s);
    assert!(close(r.factor(c, live_case), 0.25 + 4.57 / 148.8f64.sqrt(), 1e-12));
    assert!(r.members[&c].given);
    s.members.insert(c, MemberInput { factor: Some(0.7), ..MemberInput::default() });
    assert_eq!(compute(&m, &s).factor(c, live_case), 0.7);
    // Columns switched off.
    s.columns = false;
    assert_eq!(compute(&m, &s).factor(c, live_case), 1.0);
    // An excluded pattern makes the case unreduced.
    let s = LiveReduction { excluded: vec![m.patterns.find("LIVE").unwrap()], ..LiveReduction::default() };
    assert!(compute(&m, &s).cases.is_empty());
}

#[test]
fn en1991_factors_from_the_model() {
    let m = building();
    let live_case = m.cases.find("LIVE").unwrap();
    let s = LiveReduction::for_code(ReductionCode::En1991_1_1);
    let r = compute(&m, &s);
    // Base column, n = 3, ψ0 = 0.7 (category B): (2 + 0.7)/3 = 0.9.
    assert!(close(r.factor(column(&m, 8.0, 6.0, 0.0), live_case), 0.9, 1e-12));
    // Top column, n = 1: no αn.
    assert_eq!(r.factor(column(&m, 8.0, 6.0, 7.0), live_case), 1.0);
    // Interior beam, A = 30 m²: 5/7·0.7 + 10/30 = 0.8333.
    assert!(close(r.factor(beam(&m, [0.0, 6.0, 3.5], [8.0, 6.0, 3.5]), live_case), 0.5 + 10.0 / 30.0, 1e-12));
    // Columns by αA instead: A = 144 m² → 0.5 + 10/144.
    let s = LiveReduction { en_columns: EnColumnRule::Area, ..s };
    assert!(close(compute(&m, &s).factor(column(&m, 8.0, 6.0, 0.0), live_case), 0.5 + 10.0 / 144.0, 1e-12));
}

#[test]
fn mixed_cases_and_cantilevers() {
    let mut m = building();
    let live = m.patterns.find("LIVE").unwrap();
    let dead = m.patterns.find("DEAD").unwrap();
    m.cases.insert(keystone_core::LoadCase::new(
        "D+L",
        keystone_core::LoadCaseKind::LinearStatic {
            loads: vec![keystone_core::PatternFactor { pattern: dead, factor: 1.0 }, keystone_core::PatternFactor { pattern: live, factor: 1.0 }],
            use_pdelta: false,
        },
    ));
    let r = compute(&m, &LiveReduction::default());
    assert!(r.notes.iter().any(|n| n.contains("D+L") && n.contains("not reduced")), "{:?}", r.notes);
    assert!(!r.cases.contains_key(&m.cases.find("D+L").unwrap()));

    // A 2 m cantilever slab along the south edge of the top floor (y = −2..0):
    // the edge columns there become "edge columns with cantilever slabs"
    // (KLL = 3), the corner columns KLL = 2, and the edge beams KLL = 1.
    let z = 10.5;
    let mut corners = Vec::new();
    for x in [0.0, 8.0, 16.0] {
        corners.push(m.add_joint([x, -2.0, z]));
    }
    for (a, b) in [(0.0, 8.0), (8.0, 16.0)] {
        let ja = m.joint_at([a, 0.0, z], 1e-6).unwrap();
        let jb = m.joint_at([b, 0.0, z], 1e-6).unwrap();
        let ka = m.joint_at([a, -2.0, z], 1e-6).unwrap();
        let kb = m.joint_at([b, -2.0, z], 1e-6).unwrap();
        m.add_load_area(vec![ka, kb, jb, ja], Distribution::OneWay { angle: 90.0 }, vec![LoadAreaLoad::uniform(live, 2400.0, LoadDirection::Gravity)]);
    }
    let (t, _) = tributaries(&m, &LiveReduction::default());
    let edge = &t[&column(&m, 8.0, 0.0, 7.0)];
    assert_eq!(edge.kind, asce7::ElementKind::EdgeColumnCantilever, "{edge:?}");
    // Cell 8 m wide: 8 × 3 on the floor + 8 × 2 of cantilever.
    assert!(close(edge.area, 40.0, 1e-6), "{}", edge.area);
    assert_eq!(t[&column(&m, 0.0, 0.0, 7.0)].kind, asce7::ElementKind::CornerColumnCantilever);
    assert_eq!(t[&column(&m, 8.0, 6.0, 7.0)].kind, asce7::ElementKind::Column);
    let b = &t[&beam(&m, [0.0, 0.0, z], [8.0, 0.0, z])];
    assert_eq!(b.kind, asce7::ElementKind::Other, "{b:?}");
    let _ = PatternType::Live;
}
