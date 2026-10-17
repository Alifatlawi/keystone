//! User coordinate systems and loads entered in them in the model file:
//! old files write no system anywhere; the new data round-trip.

use keystone_core::*;
use std::path::PathBuf;

fn verification(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name);
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn old_files_have_no_systems() {
    for name in ["portal.ksm", "building.ksm", "slab.ksm", "mixed.ksm"] {
        let text = verification(name);
        let model = keystone_io::from_str(&text).unwrap();
        assert!(model.grid.coordinate_systems.is_empty());
        let again = keystone_io::to_string(&model).unwrap();
        // ("system" also names a seismic structural system in mixed.ksm.)
        assert_eq!(again.matches("\"system\"").count(), text.matches("\"system\"").count(), "{name}");
        assert!(!again.contains("coordinate_systems"), "{name}");
    }
}

#[test]
fn systems_and_loads_in_them_round_trip() {
    let mut m = keystone_io::from_str(&verification("slab.ksm")).unwrap();
    let mut s = CoordSystem::new("Roof", [2.0, 1.0, 6.0], [30.0, 0.0, 20.0]);
    s.comment = "pitch 20°".into();
    m.grid.coordinate_systems.push(s);
    let p = m.patterns.ids().next().unwrap();
    let j = m.joints.ids().next().unwrap();
    let mut jl = JointLoad::new(p, j, [1.0, 2.0, 3.0, 0.0, 0.0, 4.0]);
    jl.system = Some("Roof".into());
    m.joint_loads.push(jl);
    if let Some(a) = m.areas.ids().next() {
        let mut al = AreaLoad::new(p, a, AreaLoadKind::Uniform { direction: LoadDirection::GlobalZ, value: 2.0e3 });
        al.system = Some("Roof".into());
        m.area_loads.push(al);
    }
    let mut fl = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [1.0, 1.0] }, [5.0e3, 0.0], LoadDirection::GlobalZ);
    fl.system = Some("Roof".into());
    m.free_loads.push(fl);
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"coordinate_systems\"") && text.contains("\"system\": \"Roof\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back.grid, m.grid);
    assert_eq!(back.joint_loads, m.joint_loads);
    assert_eq!(back.area_loads, m.area_loads);
    assert_eq!(back.free_loads, m.free_loads);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
