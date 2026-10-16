//! The snow load definition is an additive part of the `.ksm` format: saved
//! with the model when present, absent (and the file unchanged) otherwise.
//! A generated model (projected area, load area and frame loads, the
//! definition with its pattern and case ids) round trips exactly.

use keystone_core::snow::*;
use keystone_core::templates::space_frame;
use keystone_core::*;

#[test]
fn snow_definition_and_generated_loads_round_trip() {
    let mut m = space_frame(2, 6.0, 1, 5.0, 1, 3.5);
    let without = keystone_io::to_string(&m).unwrap();
    assert!(!without.contains("\"snow\""));
    // A flat roof: one bay as a floor load area, the other bay's beams as purlins.
    let z = 3.5;
    let corners: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], z], 1e-6).unwrap()).collect();
    let la = m.add_load_area(corners, Distribution::TwoWay, vec![]);
    let purlins: Vec<FrameId> = m
        .frames
        .iter()
        .filter(|(_, f)| {
            let (a, b) = (m.joints[f.joint_i].position, m.joints[f.joint_j].position);
            a[2] == z && b[2] == z && a[1] == b[1] && a[0].min(b[0]) >= 6.0
        })
        .map(|(id, _)| id)
        .collect();
    assert_eq!(purlins.len(), 2);
    let roof = SnowRoof { name: "R1".into(), load_areas: vec![la], ..Default::default() };
    let roof2 = SnowRoof { name: "R2".into(), frames: purlins, frame_width: 5.0, ridge: RidgeAxis::X, obstructed: true, ..Default::default() };
    let def = SnowLoads { roofs: vec![roof, roof2], ..SnowLoads::new(SnowCode::En1991_1_3(En1991Snow { sk: 900.0, altitude: 1100.0, ..Default::default() })) };
    let (out, applied) = keystone_loads::snow::generate(&mut m, &def).unwrap();
    assert_eq!(out.patterns.len(), 1);
    assert_eq!(applied.load_area_loads, 1);
    assert_eq!(applied.frame_loads, 2);
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"snow\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    // ASCE 7-22 with a step.
    let mut us = m.clone();
    let s = us.snow.as_mut().unwrap();
    s.code = SnowCode::Asce7_22(Asce7Snow { risk_category: 3, w2: 0.4, rain_on_snow: false, ..Default::default() });
    s.roofs[0].step = Some(RoofStep { at_end: true, h: 2.5, b1: 12.0, mu_s: 0.0, ..Default::default() });
    s.roofs[0].simple_rafters = true;
    s.roofs[0].step.as_mut().unwrap().upper_roof = Some("R2".into());
    s.roofs[0].obstructions = vec![
        Obstruction { kind: ObstructionKind::Parapet(RoofEdge::MaxY), h: 1.1 },
        Obstruction { kind: ObstructionKind::Projection { from: [1.0, 1.0], to: [2.0, 3.0] }, h: 1.5 },
    ];
    s.roofs[1].partial = Some(PartialLoading { along_x: false, supports: vec![2.5, 5.0] });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&us).unwrap()).unwrap(), us);
}
