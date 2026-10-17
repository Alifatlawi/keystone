//! Ribbed / waffle / hollow-block shell sections and line supports and
//! hinges on area edges are an additive part of the `.ksm` format: saved
//! when present, absent (and the file unchanged) otherwise.

use keystone_core::*;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

#[test]
fn files_without_ribs_or_edges_are_unchanged() {
    let m = keystone_io::from_str(FIXTURE).unwrap();
    assert!(m.shell_sections.values().all(|s| s.ribs.is_none()));
    assert!(m.areas.values().all(|a| a.edges.is_empty()));
    let text = keystone_io::to_string(&m).unwrap();
    for key in ["\"ribs\"", "\"edges\""] {
        assert!(!text.contains(key), "{key}");
    }
    assert_eq!(keystone_io::to_string(&keystone_io::from_str(&text).unwrap()).unwrap(), text);
}

#[test]
fn ribs_and_edges_round_trip() {
    let mut m = templates::slab_building(2, 6.0, 1, 5.0, 1, 3.0, 2);
    let mat = m.shell_sections.values().next().unwrap().material;
    let ribs = RibbedSlab { width_bottom: 0.1, angle: 90.0, ..RibbedSlab::hollow_block(0.25, 0.12, 0.52, 1.2e3) };
    let s = m.shell_sections.insert(ShellSection::ribbed("HB", mat, ShellKind::Shell, 0.07, ribs));
    m.shell_sections.insert(ShellSection::ribbed("W", mat, ShellKind::Shell, 0.08, RibbedSlab { spacing_2: 0.6, ..RibbedSlab::waffle(0.3, 0.15, 0.8) }));
    let a = m.areas.ids().next().unwrap();
    m.areas[a].section = s;
    let [j0, j1] = m.area_edge_joints(a)[0];
    let [_, j2] = m.area_edge_joints(a)[1];
    let spring = LineSupport { dofs: [DofSupport::Fixed, DofSupport::Fixed, DofSupport::Spring(2.0e7), DofSupport::Spring(1.0e5), DofSupport::Free, DofSupport::Free], axes: EdgeAxes::Edge };
    m.set_area_edge(a, [j0, j1], EdgeChange::Support(Some(spring)));
    m.set_area_edge(a, [j1, j2], EdgeChange::Hinge(Some(LineHinge { dofs: [DofSupport::Fixed, DofSupport::Fixed, DofSupport::Fixed, DofSupport::Spring(4.0e6)] })));
    m.set_area_edge(a, [j1, j2], EdgeChange::Support(Some(LineSupportPreset::Hinged.support())));
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"ribs\"") && text.contains("\"edges\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
