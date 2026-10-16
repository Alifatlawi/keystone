//! Grid systems in the model file: files written before grid labels,
//! line styles and further grid systems existed load unchanged and are
//! written back with their grid exactly as before; the new data round-trips.

use keystone_core::*;
use std::path::PathBuf;

fn verification(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name);
    std::fs::read_to_string(path).unwrap()
}

/// The text of the `"grid": {…}` object of a model file.
fn grid_text(file: &str) -> &str {
    let start = file.find("\"grid\": {").expect("a grid");
    let end = start + file[start..].find("\n    },").expect("end of grid") + 6;
    &file[start..end]
}

#[test]
fn old_files_write_their_grid_byte_for_byte() {
    for name in ["portal.ksm", "building.ksm", "slab.ksm", "mixed.ksm"] {
        let text = verification(name);
        let model = keystone_io::from_str(&text).unwrap();
        assert!(model.grid.styles.is_empty() && model.grid.systems.is_empty());
        let again = keystone_io::to_string(&model).unwrap();
        assert_eq!(grid_text(&again), grid_text(&text), "{name}");
        assert!(!grid_text(&again).contains("styles") && !grid_text(&again).contains("systems"));
    }
}

#[test]
fn labels_styles_and_systems_round_trip() {
    let mut m = keystone_io::from_str(&verification("building.ksm")).unwrap();
    let mut g = m.grid.global();
    g.lines[0][0].label = "1".into();
    g.lines[1][1].visible = false;
    g.lines[1][1].bubble = BubbleEnd::End;
    m.grid.set_global(&g);
    m.grid.dimensions = true;
    let mut wing = GridDef::cartesian("Wing", &[0.0, 6.0], &[0.0, 4.0], &[0.0, 3.5]);
    wing.origin = [20.0, 3.0, 0.0];
    wing.rotation = -22.5;
    m.grid.systems.push(wing);
    m.grid.systems.push(GridDef::cylindrical("Ring", &[5.0, 10.0], &[0.0, 45.0, 90.0], &[]));
    let text = keystone_io::to_string(&m).unwrap();
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back.grid, m.grid);
    assert_eq!(back.grid.all(), m.grid.all());
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
