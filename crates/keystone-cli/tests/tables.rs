//! `keystone tables`: list, export to Excel and CSV, import an edited
//! workbook, and table sets, on a copy of the verification portal frame.

use keystone_io::tables::xlsx;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn keystone(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_keystone")).args(args).output().expect("run keystone")
}

fn ok(args: &[&str]) -> String {
    let o = keystone(args);
    assert!(o.status.success(), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn temp_model(name: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("keystone_cli_tables_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let portal = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verification/portal.ksm");
    let path = d.join("portal.ksm");
    std::fs::copy(portal, &path).unwrap();
    (d, path)
}

#[test]
fn export_edit_and_import_a_workbook() {
    let (dir, model) = temp_model("roundtrip");
    let m = model.to_str().unwrap();
    let list = ok(&["tables", "list", m]);
    assert!(list.contains("joints") && list.contains("frame-forces") && list.contains("All input tables"), "{list}");

    // The input tables, with their IDs.
    let book = dir.join("tables.xlsx");
    let out = ok(&["tables", "export", m, "-o", book.to_str().unwrap()]);
    assert!(out.contains("wrote"), "{out}");
    let mut sheets = xlsx::read(&std::fs::read(&book).unwrap()).unwrap();
    assert_eq!(sheets[0].0, "About");
    let joints = sheets.iter_mut().find(|s| s.0 == "Joints").unwrap();
    assert_eq!(joints.1[0][0], "ID");
    let name = joints.1[0].iter().position(|h| h == "Name").unwrap();
    let x = joints.1[0].iter().position(|h| h.starts_with("X (")).unwrap();
    let old = joints.1[1][name].clone();
    joints.1[1][name] = "BASE-1".into();
    joints.1[2][x] = "0.5".into();
    let edited: Vec<(String, Vec<String>, Vec<Vec<String>>)> = sheets.iter().map(|(n, rows)| (n.clone(), rows[0].clone(), rows[1..].to_vec())).collect();
    let sheets_out: Vec<xlsx::Sheet> = edited.iter().map(|(n, h, r)| xlsx::Sheet { name: n, headers: h, rows: r, numeric: &[] }).collect();
    std::fs::write(&book, xlsx::write(&sheets_out)).unwrap();

    // A dry run lists the changes and keeps the file.
    let before = std::fs::read(&model).unwrap();
    let dry = ok(&["tables", "import", m, book.to_str().unwrap(), "--dry-run"]);
    assert!(dry.contains("Joints: 2 updated, 0 added (1 renamed)"), "{dry}");
    assert!(dry.contains(&format!("{old} renamed to BASE-1")), "{dry}");
    assert_eq!(std::fs::read(&model).unwrap(), before);

    // The import renames the joint (its frames keep it) and moves the other.
    let done = ok(&["tables", "import", m, book.to_str().unwrap()]);
    assert!(done.contains("applied 2 change(s)"), "{done}");
    let after = keystone_io::load_model(&model).unwrap();
    let j = after.joints.find("BASE-1").expect("renamed joint");
    assert!(after.joints.find(&old).is_none());
    assert!(after.frames.values().any(|f| f.joint_i == j || f.joint_j == j));
    assert!(after.joints.values().any(|j| (j.position[0] - 0.5).abs() < 1e-12));
    // Importing the same workbook again changes nothing.
    assert!(ok(&["tables", "import", m, book.to_str().unwrap()]).contains("nothing to change"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn table_sets_and_csv_export() {
    let (dir, model) = temp_model("sets");
    let m = model.to_str().unwrap();
    ok(&["tables", "set", m, "Supports", "--tables", "joints,reactions"]);
    assert!(ok(&["tables", "list", m]).contains("Supports"));
    let csv = dir.join("csv");
    let out = ok(&["tables", "export", m, "--set", "Supports", "-o", csv.to_str().unwrap()]);
    assert!(out.contains("wrote 2 CSV tables"), "{out}");
    let reactions = std::fs::read_to_string(csv.join("reactions.csv")).unwrap();
    assert!(reactions.starts_with('\u{feff}'));
    let header = reactions.lines().next().unwrap();
    assert!(header.contains("F1 (") && header.contains("M1 ("), "{header}");
    // Unknown names are errors.
    assert!(!keystone(&["tables", "export", m, "--tables", "nonsense"]).status.success());
    assert!(!keystone(&["tables", "export", m, "--group", "nonsense"]).status.success());
    ok(&["tables", "set", m, "Supports", "--delete"]);
    assert!(!ok(&["tables", "list", m]).contains("Supports"));
    std::fs::remove_dir_all(dir).ok();
}
