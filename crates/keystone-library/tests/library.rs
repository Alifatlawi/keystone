//! Section library: table format (load, write, read back), conversion of each
//! family to a Keystone shape, computed against tabulated properties, the
//! AISC export converter, search and the user library folder.

use keystone_core::{Material, Model, SectionShape};
use keystone_library::sections::compare::{Prop, SIGNIFICANT, compare};
use keystone_library::sections::library::{BUILT_IN, built_in_tables, file_stem_for, save_table};
use keystone_library::sections::{aisc, format};
use keystone_library::{
    Library, MassUnit, Origin, PropertySource, Query, SectionEntry, SectionTable, ShapeKind, TableMeta,
};
use std::path::PathBuf;

const EXAMPLE: &str = include_str!("fixtures/example-sections.csv");

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-30)
}

fn example() -> SectionTable {
    format::parse(EXAMPLE, "example", None)
        .expect("fixture parses")
        .table
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("keystone-library-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn loader_reads_header_rows_and_reports_bad_rows() {
    let p = format::parse(EXAMPLE, "example", None).unwrap();
    let m = &p.table.meta;
    assert_eq!(m.title, "Example sections (test data)");
    assert_eq!(m.edition, "test");
    assert_eq!(m.length_unit, keystone_core::units::LengthUnit::Mm);
    assert_eq!(m.mass_unit, MassUnit::KgPerM);
    assert!(
        m.notes.starts_with("One row per family") && m.notes.contains("5381.20"),
        "{}",
        m.notes
    );
    assert_eq!(p.table.entries.len(), 11);
    // Bad rows are skipped with their line number and the reason.
    assert_eq!(p.skipped.len(), 3, "{:?}", p.skipped);
    assert_eq!(p.skipped[0].0, 23);
    assert!(p.skipped[0].1.contains("unknown shape 'ZZ'"));
    assert!(p.skipped[1].1.contains("missing value for bf"));
    assert!(p.skipped[2].1.contains("invalid dimensions"));
    let e = &p.table.entries[0];
    assert_eq!((e.name.as_str(), e.series.as_str()), ("EX-I 300", "EX-I"));
    assert_eq!(e.root_radius, Some(0.015));
    assert_eq!(e.mass, Some(42.2));
    assert!(close(e.tabulated.area.unwrap(), 5381.2e-6, 1e-12));
    assert!(p.table.entries[2].sloped_flanges && !e.sloped_flanges);
}

#[test]
fn header_requirements() {
    let body = "name,shape,d,bf\nA,RECT,10,5\n";
    let full = "# source: s\n# edition: e\n# licence: l\n# length_unit: mm\n";
    assert!(format::parse(&format!("{full}{body}"), "t", None).is_ok());
    for (drop, why) in [
        ("# source: s\n", "source"),
        ("# licence: l\n", "licence"),
        ("# length_unit: mm\n", "length unit"),
    ] {
        let err =
            format::parse(&format!("{}{body}", full.replace(drop, "")), "t", None).unwrap_err();
        assert!(err.contains(why), "{err}");
    }
    let err = format::parse(
        &format!("# keystone-section-table: 2\n{full}{body}"),
        "t",
        None,
    )
    .unwrap_err();
    assert!(err.contains("version"), "{err}");
    let err = format::parse(
        &format!("{}{body}", full.replace("mm", "furlong")),
        "t",
        None,
    )
    .unwrap_err();
    assert!(err.contains("furlong"), "{err}");
    let err = format::parse(&format!("{full}shape,d\nRECT,1\n"), "t", None).unwrap_err();
    assert!(err.contains("'name'"), "{err}");
    // A plain CSV takes its header values from the defaults (the import window).
    let mut defaults = TableMeta::new("x", "Mine");
    defaults.source = "my office".into();
    defaults.edition = "2026".into();
    defaults.licence = "own data".into();
    defaults.length_unit = keystone_core::units::LengthUnit::Cm;
    let t = format::parse(body, "plain", Some(&defaults)).unwrap().table;
    assert_eq!(t.meta.title, "Mine");
    assert_eq!(t.meta.id, "plain");
    assert!(close(t.entries[0].depth(), 0.1, 1e-12));
}

#[test]
fn each_family_converts_to_its_shape() {
    let t = example();
    let get = |name: &str| {
        t.entries
            .iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let mm = 1e-3;
    assert_eq!(
        get("EX-I 300").shape,
        SectionShape::ISection {
            depth: 300.0 * mm,
            flange_width: 150.0 * mm,
            flange_thickness: 10.7 * mm,
            web_thickness: 7.1 * mm
        }
    );
    assert_eq!(
        get("EX-C 200").shape,
        SectionShape::Channel {
            depth: 200.0 * mm,
            flange_width: 75.0 * mm,
            flange_thickness: 11.5 * mm,
            web_thickness: 8.5 * mm
        }
    );
    assert_eq!(
        get("EX-T 150").shape,
        SectionShape::Tee {
            depth: 150.0 * mm,
            flange_width: 150.0 * mm,
            flange_thickness: 14.0 * mm,
            web_thickness: 10.0 * mm
        }
    );
    assert_eq!(
        get("EX-L 100x75x8").shape,
        SectionShape::Angle {
            depth: 100.0 * mm,
            width: 75.0 * mm,
            flange_thickness: 8.0 * mm,
            web_thickness: 8.0 * mm
        }
    );
    // tf is the horizontal leg, tw the vertical leg.
    assert_eq!(
        get("EX-L 100x75 mixed").shape,
        SectionShape::Angle {
            depth: 100.0 * mm,
            width: 75.0 * mm,
            flange_thickness: 7.0 * mm,
            web_thickness: 9.0 * mm
        }
    );
    assert_eq!(
        get("EX-2L 100x75x8 s10").shape,
        SectionShape::DoubleAngle {
            depth: 100.0 * mm,
            width: 75.0 * mm,
            flange_thickness: 8.0 * mm,
            web_thickness: 8.0 * mm,
            separation: 10.0 * mm
        }
    );
    assert_eq!(
        get("EX-RHS 200x100x8").shape,
        SectionShape::Tube {
            depth: 200.0 * mm,
            width: 100.0 * mm,
            flange_thickness: 8.0 * mm,
            web_thickness: 8.0 * mm,
            corner_radius: 0.0
        }
    );
    assert_eq!(
        get("EX-CHS 219.1x8.2").shape,
        SectionShape::Pipe {
            diameter: 219.1 * mm,
            thickness: 8.2 * mm
        }
    );
    assert_eq!(
        get("EX-FL 100x10").shape,
        SectionShape::Rectangle {
            depth: 100.0 * mm,
            width: 10.0 * mm
        }
    );
    assert_eq!(
        get("EX-RD 20").shape,
        SectionShape::Circle {
            diameter: 20.0 * mm
        }
    );
    let kinds: Vec<ShapeKind> = t.entries.iter().map(|e| e.kind()).collect();
    for k in ShapeKind::ALL {
        assert!(kinds.contains(&k), "no {k:?} in the fixture");
        assert_eq!(ShapeKind::from_code(k.code()), Some(k));
    }
    for e in &t.entries {
        assert!(e.shape.validate().is_ok(), "{}", e.name);
    }
}

#[test]
fn write_and_read_back() {
    let t = example();
    let text = format::write(&t);
    let back = format::parse(&text, "example", None).unwrap();
    assert!(back.skipped.is_empty(), "{:?}", back.skipped);
    assert_eq!(back.table.meta.title, t.meta.title);
    assert_eq!(back.table.meta.source, t.meta.source);
    assert_eq!(back.table.meta.notes, t.meta.notes);
    assert_eq!(back.table.entries, t.entries);
    // Writing again gives the same text.
    assert_eq!(format::write(&back.table), text);
    // In inches and lb/ft too.
    let mut inch = t.clone();
    inch.meta.length_unit = keystone_core::units::LengthUnit::In;
    inch.meta.mass_unit = MassUnit::LbPerFt;
    let back = format::parse(&format::write(&inch), "example", None)
        .unwrap()
        .table;
    for (a, b) in inch.entries.iter().zip(&back.entries) {
        assert_eq!(a.name, b.name);
        assert!(close(a.depth(), b.depth(), 1e-9));
        assert!(close(a.properties().i33, b.properties().i33, 1e-8));
        assert_eq!(a.mass.is_some(), b.mass.is_some());
        if let (Some(x), Some(y)) = (a.mass, b.mass) {
            assert!(close(x, y, 1e-9));
        }
    }
}

#[test]
fn computed_against_tabulated() {
    let t = example();
    let get = |name: &str| t.entries.iter().find(|e| e.name == name).unwrap();
    // Exact shapes: the tabulated values are the closed-form ones.
    for name in [
        "EX-FL 100x10",
        "EX-RD 20",
        "EX-L 100x75x8",
        "EX-2L 100x75x8 s10",
    ] {
        let checks = compare(get(name));
        assert!(!checks.is_empty());
        for c in checks {
            assert!(
                c.difference().abs() < 1e-5,
                "{name} {}: {}",
                c.prop.label(),
                c.difference()
            );
            assert!(c.as_expected() && !c.significant());
        }
    }
    // The I section's tabulated area includes the four root fillets, which
    // Keystone does not model: 3.6 % low, within the expected 10 %.
    let c = compare(get("EX-I 300"));
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].prop, Prop::Area);
    assert!(
        close(c[0].difference(), 5188.06 / 5381.2 - 1.0, 1e-9),
        "{}",
        c[0].difference()
    );
    assert!(c[0].as_expected() && c[0].difference().abs() < SIGNIFICANT);
}

#[test]
fn hollow_section_corner_radius_column() {
    // `r` on an RHS row is the outside corner radius (part of the shape, not
    // an informative root radius); blank means square corners.
    let text = "# source: test\n# edition: 1\n# licence: test\n# length_unit: mm\n\
                series,name,shape,d,bf,t,r,A\n\
                T,SQ,RHS,200,100,8,,4544\n\
                T,RD,RHS,200,100,8,16,4379.17\n";
    let t = format::parse(text, "rhs", None).unwrap().table;
    let radius = |e: &SectionEntry| match e.shape {
        SectionShape::Tube { corner_radius, .. } => corner_radius,
        _ => panic!("expected a tube"),
    };
    assert_eq!(radius(&t.entries[0]), 0.0);
    assert!(close(radius(&t.entries[1]), 0.016, 1e-12));
    assert!(t.entries.iter().all(|e| e.root_radius.is_none()));
    // Square: 2·(0.2 + 0.1)·0.008 − 4·0.008² = 0.004544 m²; rounded
    // (ro = 16, ri = 8 mm): 0.0043792 m², both as tabulated.
    for e in &t.entries {
        let c = compare(e);
        assert!(c[0].difference().abs() < 1e-5, "{}: {}", e.name, c[0].difference());
    }
    // Written back with the radius in `r`, read back the same.
    let written = format::write(&t);
    assert!(written.contains("RHS,200,100,,,8,,,16,"), "{written}");
    let back = format::parse(&written, "rhs", None).unwrap().table;
    assert_eq!(back.entries, t.entries);
}

#[test]
fn built_in_bars_table() {
    assert_eq!(BUILT_IN.len(), 1);
    let tables = built_in_tables();
    let bars = &tables[0];
    assert_eq!(bars.meta.origin, Origin::BuiltIn);
    assert!(bars.meta.licence.contains("Keystone's own"));
    assert_eq!(bars.entries.len(), 112);
    // Rows checked by hand.
    let find = |n: &str| {
        bars.entries
            .iter()
            .find(|e| e.name == n)
            .unwrap_or_else(|| panic!("{n}"))
    };
    let rd = find("RD 20"); // A = π·20²/4 = 314.159 mm², 2.466 kg/m
    assert!(close(rd.tabulated.area.unwrap(), 314.159e-6, 1e-6));
    assert!(close(rd.mass.unwrap(), 2.46615, 1e-5));
    let fl = find("FL 100x10"); // I33 = 10·100³/12 = 833 333 mm⁴
    assert_eq!(
        fl.shape,
        SectionShape::Rectangle {
            depth: 0.1,
            width: 0.01
        }
    );
    assert!(close(fl.tabulated.i33.unwrap(), 833333e-12, 1e-6));
    assert!(close(
        find("SQ 50").tabulated.z33.unwrap(),
        50.0f64.powi(3) / 4.0 * 1e-9,
        1e-6
    ));
    // Every tabulated value agrees with Keystone's computation.
    for e in &bars.entries {
        for c in compare(e) {
            assert!(
                c.as_expected(),
                "{} {}: {:+.3} %",
                e.name,
                c.prop.label(),
                100.0 * c.difference()
            );
        }
    }
}

#[test]
fn frame_sections_from_entries() {
    let mut m = Model::new("t");
    let mat = m
        .materials
        .insert(Material::steel("TEST-STEEL", 3.55e8, 4.9e8));
    let t = example();
    let i = t.entries.iter().find(|e| e.name == "EX-I 300").unwrap();
    let s = i.to_frame_section(mat, PropertySource::Dimensions);
    assert_eq!((s.name.as_str(), s.material), ("EX-I 300", mat));
    assert_eq!(s.shape, i.shape);
    // Tabulated: a General section with the listed area, computed values elsewhere.
    let g = i.to_frame_section(mat, PropertySource::Tabulated);
    let SectionShape::General(p) = g.shape else {
        panic!("expected a General section")
    };
    assert!(close(p.area, 5381.2e-6, 1e-12));
    assert!(close(p.i33, i.properties().i33, 1e-12));
    // Nothing tabulated: the dimensioned shape.
    let plain = t.entries.iter().find(|e| e.name == "EX-I 200").unwrap();
    assert_eq!(
        plain.to_frame_section(mat, PropertySource::Tabulated).shape,
        plain.shape
    );
    // Estimated mass from the area when the table gives none.
    assert!(close(
        plain.mass_per_length(),
        plain.properties().area * 7850.0,
        1e-12
    ));
}

#[test]
fn search_and_filters() {
    let mut lib = Library::built_in();
    lib.add(format::parse(EXAMPLE, "example", None).unwrap());
    assert_eq!(lib.tables.len(), 2);
    assert_eq!(lib.len(), 112 + 11);
    assert!(
        lib.warnings[0].contains("3 rows skipped"),
        "{:?}",
        lib.warnings
    );
    let names = |q: &Query| {
        lib.search(q)
            .into_iter()
            .map(|r| lib.entry(r).name.clone())
            .collect::<Vec<_>>()
    };

    // Words in any order, case, spaces and x/× ignored.
    assert_eq!(
        names(&Query {
            text: "ex-i 300".into(),
            ..Default::default()
        }),
        ["EX-I 300"]
    );
    assert_eq!(
        names(&Query {
            text: "100×75 ex-l".into(),
            ..Default::default()
        })
        .len(),
        2
    );
    assert_eq!(
        names(&Query {
            text: "fl 100 x 10".into(),
            ..Default::default()
        }),
        ["FL 100x10", "EX-FL 100x10"]
    );
    // By table, series and family.
    assert_eq!(
        lib.search(&Query {
            table: Some(1),
            ..Default::default()
        })
        .len(),
        11
    );
    assert_eq!(
        names(&Query {
            series: Some("ex-rhs".into()),
            ..Default::default()
        }),
        ["EX-RHS 200x100x8"]
    );
    assert_eq!(
        lib.search(&Query {
            kind: Some(ShapeKind::Circle),
            ..Default::default()
        })
        .len(),
        23 + 1
    );
    // Depth (m) and mass (kg/m) ranges.
    let deep = names(&Query {
        kind: Some(ShapeKind::I),
        depth: (Some(0.25), None),
        ..Default::default()
    });
    assert_eq!(deep, ["EX-I 300"]);
    let light = Query {
        table: Some(0),
        mass: (None, Some(1.0)),
        ..Default::default()
    };
    assert!(
        lib.search(&light)
            .iter()
            .all(|&r| lib.entry(r).mass_per_length() <= 1.0)
    );
    assert_eq!(
        names(&light),
        ["RD 10", "RD 12", "SQ 10", "FL 20x5", "FL 20x6", "FL 25x5"]
    );
    // Lists for the filters.
    assert_eq!(lib.series(Some(0)), ["RD", "SQ", "FL"]);
    assert_eq!(
        lib.kinds(Some(0)),
        [ShapeKind::Rectangle, ShapeKind::Circle]
    );
    assert_eq!(lib.kinds(None).len(), 9);
    assert_eq!(lib.find("ex-c 200").map(|r| r.table), Some(1));
}

#[test]
fn aisc_export_conversion() {
    // Invented rows in the AISC column layout (shuffled), with the metric
    // half repeating the names: only the first (U.S.) group is read.
    let csv = "\
Type,AISC_Manual_Label,T_F,W,A,d,bf,tw,tf,b,t,OD,Ht,B,tdes,Ix,Zx,Sx,Iy,Zy,Sy,J,A,d
W,TEST-W10,F,20,5.9,10,6,0.25,0.4,,,,,,,100,22,20,10,5,3,0.3,3800,254
S,TEST-S8,F,18,5.3,8,4,0.27,0.43,,,,,,,58,16,14.5,3.7,2.6,1.8,0.27,3400,203
M,TEST-M6,T,4.4,1.3,6,1.8,0.11,0.17,,,,,,,7.2,2.8,2.4,0.17,0.3,0.19,0.01,840,152
C,TEST-C6,F,10,2.9,6,2.2,0.31,0.34,,,,,,,15,6,5,0.7,0.6,0.4,0.08,1900,152
WT,TEST-WT5,F,10,2.9,5,6,0.25,0.4,,,,,,,6,2,1.5,5,2.5,1.5,0.15,1900,127
L,TEST-L4X3X1/2,F,11,3.25,3,,,,4,0.5,,,,,5,2.3,1.8,2.4,1.3,1.1,0.27,2100,76
2L,TEST-2L4X3X1/2X3/8LLBB,F,22,6.5,4,,,,3,0.5,,,,,10,4,3,6,3,2,,4200,102
2L,TEST-2L4X3X1/2SLBB,F,22,6.5,3,,,,4,0.5,,,,,4.8,2.6,2.2,11,5,3.6,,4200,76
HSS,TEST-HSS6X4X1/4,F,15,4.3,,,,,,,–,6,4,0.233,21,8.5,7,11,6,5.5,24,2800,
HSS,TEST-HSS5.000X0.250,F,12,3.4,,,,,,,5,,,0.233,9.4,5,3.8,9.4,5,3.8,19,2200,
PIPE,TEST-Pipe4STD,F,11,3,,,,,,,4.5,,,0.221,6.8,4,3,6.8,4,3,13.6,1900,
XX,TEST-XX,F,1,1,1,1,1,1,,,,,,,1,1,1,1,1,1,1,1,1
";
    assert!(aisc::looks_like_aisc(csv));
    assert!(!aisc::looks_like_aisc(EXAMPLE));
    let mut meta = TableMeta::new("aisc-test", "AISC test");
    meta.source = "test".into();
    meta.edition = "v0".into();
    meta.licence = "test".into();
    let (t, skipped) = aisc::convert(csv, meta).unwrap();
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(skipped[0].1.contains("unsupported type 'XX'"));
    assert_eq!(t.meta.length_unit, keystone_core::units::LengthUnit::In);
    assert_eq!(t.meta.mass_unit, MassUnit::LbPerFt);
    let get = |n: &str| {
        t.entries
            .iter()
            .find(|e| e.name == n)
            .unwrap_or_else(|| panic!("{n}"))
    };
    let inch = 0.0254;
    let w = get("TEST-W10");
    assert_eq!(
        w.shape,
        SectionShape::ISection {
            depth: 10.0 * inch,
            flange_width: 6.0 * inch,
            flange_thickness: 0.4 * inch,
            web_thickness: 0.25 * inch
        }
    );
    // The first A column (in²), not the metric one.
    assert!(close(w.tabulated.area.unwrap(), 5.9 * inch * inch, 1e-12));
    assert!(close(w.tabulated.i33.unwrap(), 100.0 * inch.powi(4), 1e-12));
    assert!(close(w.mass.unwrap(), 20.0 * 0.453_592_37 / 0.3048, 1e-12));
    assert_eq!((w.series.as_str(), w.sloped_flanges), ("W", false));
    assert!(get("TEST-S8").sloped_flanges && get("TEST-C6").sloped_flanges);
    assert!(
        get("TEST-M6").sloped_flanges,
        "M with T_F = T has sloped flanges"
    );
    assert!(matches!(get("TEST-C6").shape, SectionShape::Channel { .. }));
    assert!(matches!(get("TEST-WT5").shape, SectionShape::Tee { .. }));
    // Angle: long leg (b) vertical.
    assert_eq!(
        get("TEST-L4X3X1/2").shape,
        SectionShape::Angle {
            depth: 4.0 * inch,
            width: 3.0 * inch,
            flange_thickness: 0.5 * inch,
            web_thickness: 0.5 * inch
        }
    );
    // Double angles: d is the back-to-back leg; spacing from the label.
    let ll = get("TEST-2L4X3X1/2X3/8LLBB");
    assert_eq!(
        ll.shape,
        SectionShape::DoubleAngle {
            depth: 4.0 * inch,
            width: 3.0 * inch,
            flange_thickness: 0.5 * inch,
            web_thickness: 0.5 * inch,
            separation: 0.375 * inch
        }
    );
    let sl = get("TEST-2L4X3X1/2SLBB");
    assert!(
        matches!(sl.shape, SectionShape::DoubleAngle { depth, width, separation, .. }
        if close(depth, 3.0 * inch, 1e-12) && close(width, 4.0 * inch, 1e-12) && separation == 0.0)
    );
    // HSS: design wall thickness; round when OD is given.
    let hss = get("TEST-HSS6X4X1/4");
    assert_eq!(
        hss.shape,
        SectionShape::Tube {
            depth: 6.0 * inch,
            width: 4.0 * inch,
            flange_thickness: 0.233 * inch,
            web_thickness: 0.233 * inch,
            corner_radius: 2.0 * (0.233 * inch)
        }
    );
    assert_eq!(hss.series, "HSS");
    assert_eq!(
        get("TEST-HSS5.000X0.250").shape,
        SectionShape::Pipe {
            diameter: 5.0 * inch,
            thickness: 0.233 * inch
        }
    );
    assert_eq!(get("TEST-HSS5.000X0.250").series, "HSS round");
    assert_eq!(get("TEST-Pipe4STD").series, "Pipe");
    // The converted table writes and reads back.
    let back = format::parse(&format::write(&t), "aisc-test", None).unwrap();
    assert!(back.skipped.is_empty());
    assert_eq!(back.table.entries.len(), t.entries.len());
}

#[test]
fn user_library_folder() {
    let dir = temp_dir("user");
    // No folder yet: only the built-in tables.
    assert_eq!(Library::with_dir(Some(&dir)).tables.len(), 1);
    let mut t = example();
    t.meta.id = "My table/2026".into();
    assert_eq!(file_stem_for(&t.meta.id), "My-table-2026");
    let path = save_table(&dir, &t).unwrap();
    assert_eq!(path.file_name().unwrap(), "My-table-2026.csv");
    std::fs::write(dir.join("broken.csv"), "name,shape\nA,RECT\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "not a table").unwrap();
    let lib = Library::with_dir(Some(&dir));
    assert_eq!(lib.tables.len(), 2);
    let user = &lib.tables[1];
    assert_eq!(user.meta.origin, Origin::File(path.clone()));
    assert_eq!(user.meta.id, "My-table-2026");
    assert_eq!(user.entries, t.entries);
    assert!(
        lib.warnings
            .iter()
            .any(|w| w.contains("broken.csv") && w.contains("source")),
        "{:?}",
        lib.warnings
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
