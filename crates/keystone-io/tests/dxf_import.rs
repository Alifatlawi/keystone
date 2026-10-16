//! DXF reading: a small hand-written office plan (`fixtures/dxf/plan.dxf`,
//! millimetres) with one of each entity Keystone reads, blocks (nested
//! colours and layers, rotation, scale, arrays), a mirrored arc, a dimension
//! block, skipped entities, and the files that are refused.

use keystone_io::import::dxf::*;
use std::path::PathBuf;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dxf/plan.dxf")
}

fn plan() -> DxfImport {
    read_dxf_file(&fixture()).expect("the fixture reads")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn on_layer<'a>(d: &'a DxfDrawing, name: &str) -> Vec<&'a DxfEntity> {
    let k = d.layer_index(name).unwrap_or_else(|| panic!("layer {name}")) as u32;
    d.entities.iter().filter(|e| e.layer == k).collect()
}

#[test]
fn header_and_layers() {
    let d = plan().drawing;
    assert_eq!(d.insunits, 4);
    assert_eq!(insunits_metres(d.insunits), Some(0.001));
    assert_eq!(insunits_name(4), "millimetres");
    assert_eq!(insunits_metres(0), None);
    assert_eq!(insunits_metres(1), Some(0.0254));
    assert_eq!(insunits_metres(2), Some(0.3048));
    let names: Vec<&str> = d.layers.iter().map(|l| l.name.as_str()).collect();
    // Table layers first, then layers only used by objects.
    assert_eq!(names, ["0", "WALLS", "COLUMNS", "TEXT", "FURNITURE", "DIMS"]);
    let l = |n: &str| &d.layers[d.layer_index(n).unwrap()];
    assert_eq!(l("WALLS").color, 1);
    assert!(l("TEXT").off && l("TEXT").color == 7);
    assert!(l("FURNITURE").frozen && !l("FURNITURE").off);
    assert_eq!(l("DIMS").color, 7);
}

#[test]
fn every_entity_type() {
    let imp = plan();
    let d = &imp.drawing;
    // 12 model-space objects, 5 column inserts of 2 objects each, a dimension of 2.
    assert_eq!(d.entities.len(), 24, "{:#?}", imp.report);

    let walls = on_layer(d, "WALLS");
    assert!(walls.iter().any(|e| e.geom == DxfGeom::Line([0.0, 0.0, 12000.0, 0.0])));
    // Closed LWPOLYLINE.
    assert!(walls.iter().any(|e| matches!(&e.geom, DxfGeom::Polyline { v, closed: true } if v.len() == 4 && v[2] == [12000.0, 8000.0, 0.0])));
    // LWPOLYLINE with a bulge and its own colour.
    let bulged = walls.iter().find(|e| e.color == Some(4)).expect("coloured polyline");
    assert_eq!(bulged.geom, DxfGeom::Polyline { v: vec![[12000.0, 4000.0, 0.0], [14000.0, 4000.0, 1.0], [16000.0, 4000.0, 0.0]], closed: false });
    // POLYLINE with VERTEX records.
    assert!(walls.iter().any(|e| e.geom == DxfGeom::Polyline { v: vec![[0.0, 9000.0, 0.0], [6000.0, 9000.0, 0.0], [6000.0, 10000.0, 0.0]], closed: false }));
    // ARC and the mirrored ARC (extrusion -Z): centre (12000, 8000), from 270° to 360°.
    assert!(walls.iter().any(|e| e.geom == DxfGeom::Arc([0.0, 8000.0, 900.0, 270.0, 360.0])));
    let mirrored = walls.iter().find_map(|e| match e.geom {
        DxfGeom::Arc(a) if a[0] > 0.0 => Some(a),
        _ => None,
    });
    let a = mirrored.expect("mirrored arc");
    assert!(close(a[0], 12000.0) && close(a[1], 8000.0) && close(a[2], 900.0), "{a:?}");
    assert!(close(a[3], 270.0) && (close(a[4], 0.0) || close(a[4], 360.0)), "{a:?}");

    let columns = on_layer(d, "COLUMNS");
    assert!(columns.iter().any(|e| e.geom == DxfGeom::Circle([6000.0, 4000.0, 250.0])));
    assert!(columns.iter().any(|e| e.geom == DxfGeom::Point([6000.0, 8000.0])));
    // The block's square is on layer 0 with colour BYBLOCK: it takes the
    // insert's layer (COLUMNS) and colour (2 for the first insert).
    let squares: Vec<&Vec<[f64; 3]>> = columns
        .iter()
        .filter_map(|e| match &e.geom {
            DxfGeom::Polyline { v, closed: true } => Some(v),
            _ => None,
        })
        .collect();
    assert_eq!(squares.len(), 5);
    assert!(columns.iter().any(|e| e.color == Some(2) && matches!(&e.geom, DxfGeom::Polyline { v, .. } if v[0] == [-200.0, -200.0, 0.0])));
    // Rotated 90° and scaled 2 at (12000, 8000): corner (-200,-200) -> (12000 + 400, 8000 - 400).
    let big = squares.iter().find(|v| (v[0][0] - 12400.0).abs() < 1e-6).expect("rotated, scaled column");
    assert!(close(big[0][1], 7600.0), "{big:?}");
    // The array: columns at x = 0, 6000, 12000 along y = 4000.
    for x in [0.0, 6000.0, 12000.0] {
        assert!(squares.iter().any(|v| close(v[0][0], x - 200.0) && close(v[0][1], 3800.0)), "array column at {x}");
    }
    // Each insert's diagonal stays on COLUMNS with the layer colour.
    assert_eq!(columns.iter().filter(|e| matches!(e.geom, DxfGeom::Line(_))).count(), 5);

    let text = on_layer(d, "TEXT");
    assert!(text.iter().any(|e| matches!(&e.geom, DxfGeom::Text { text, height, anchor: 0, .. } if text == "Office Ø" && *height == 250.0)));
    // MTEXT: formatting removed, attachment 5 = middle centre.
    assert!(text.iter().any(|e| matches!(&e.geom, DxfGeom::Text { text, anchor: 4, .. } if text == "Store\nroom")));

    // The ellipse as a closed polyline through its vertices (6000 ± 1000, 2000 ± 500).
    let furniture = on_layer(d, "FURNITURE");
    let ell = furniture.iter().find_map(|e| match &e.geom {
        DxfGeom::Polyline { v, closed: true } => Some(v),
        _ => None,
    });
    let ell = ell.expect("ellipse");
    assert!(ell.iter().any(|p| close(p[0], 7000.0) && close(p[1], 2000.0)));
    assert!(ell.iter().all(|p| ((p[0] - 6000.0) / 1000.0).powi(2) + ((p[1] - 2000.0) / 500.0).powi(2) - 1.0 < 1e-9));

    // The dimension's block: its line and text.
    let dims = on_layer(d, "DIMS");
    assert_eq!(dims.len(), 2);
    assert!(dims.iter().any(|e| matches!(&e.geom, DxfGeom::Text { text, .. } if text == "6000")));

    // Report: read and skipped by type.
    let r = &imp.report;
    assert_eq!(r.read.get("INSERT"), Some(&3));
    assert_eq!(r.read.get("DIMENSION"), Some(&1));
    assert_eq!(r.read.get("MTEXT"), Some(&1));
    assert_eq!(r.skipped.get("HATCH"), Some(&1));
    assert_eq!(r.skipped.get("paper space objects"), Some(&1));
    assert!(r.notes[0].contains("millimetres"));
    assert!(r.summary().contains("skipped: HATCH 1"), "{}", r.summary());

    let (lo, hi) = d.bounds().unwrap();
    assert_eq!(lo, [-900.0, -500.0]);
    assert_eq!(hi, [16000.0, 10000.0]);
}

#[test]
fn line_endings_and_code_pages() {
    let text = std::fs::read_to_string(fixture()).unwrap();
    // Windows line endings read the same.
    let crlf = text.replace('\n', "\r\n");
    assert_eq!(parse_dxf(&crlf).unwrap().drawing, plan().drawing);
    // A Latin-1 byte (older DXF code pages) is read, not refused.
    let latin1: Vec<u8> = text.replace("Office %%c", "B\u{fc}ro").chars().map(|c| c as u32 as u8).collect();
    let d = parse_dxf_bytes(&latin1).unwrap().drawing;
    let texts: Vec<&DxfGeom> = d.entities.iter().map(|e| &e.geom).filter(|g| matches!(g, DxfGeom::Text { .. })).collect();
    assert!(texts.iter().any(|g| matches!(g, DxfGeom::Text { text, .. } if text == "Büro")), "{texts:?}");
}

#[test]
fn refused_files() {
    let binary = b"AutoCAD Binary DXF\r\n\x1a\0\0\0\x02\0SECTION";
    assert_eq!(parse_dxf_bytes(binary).unwrap_err(), DxfError::Binary);
    let dwg = b"AC1032\0\0\0\0\0\0\x01";
    let e = parse_dxf_bytes(dwg).unwrap_err();
    assert!(matches!(&e, DxfError::Dwg(v) if v.contains("AutoCAD 2018")), "{e}");
    assert!(e.to_string().contains("ASCII DXF"));
    assert!(matches!(parse_dxf("hello\nworld\n"), Err(DxfError::NotDxf(_))));
    assert!(matches!(parse_dxf("0\nLINE\n"), Err(DxfError::NotDxf(_))));
    assert!(matches!(read_dxf_file(std::path::Path::new("/no/such/file.dxf")), Err(DxfError::Io(_))));
}

#[test]
fn drawing_round_trips_through_json() {
    let d = plan().drawing;
    let text = serde_json::to_string(&d).unwrap();
    let back: DxfDrawing = serde_json::from_str(&text).unwrap();
    assert_eq!(back, d);
    // Compact: geometry as number arrays, no colour when by layer.
    assert!(text.contains("{\"layer\":1,\"geom\":{\"line\":[0.0,0.0,12000.0,0.0]}}"), "{}", &text[..400.min(text.len())]);
}
