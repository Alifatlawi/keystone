//! Accuracy of Keystone's computed properties against the AISC Shapes
//! Database, which Keystone does not ship. Run it with your own copy (the
//! "Database v16.0" sheet saved as CSV):
//!
//! `KEYSTONE_AISC_CSV=/path/aisc-shapes-v16.csv cargo test -p keystone-library --test aisc_accuracy -- --ignored --nocapture`
//!
//! It prints, per series and property, the mean and largest difference and
//! the number above 5 %, and checks every value against
//! `sections::compare::expected` (the figures are in `data/sections/README.md`).

use keystone_library::TableMeta;
use keystone_library::sections::compare::compare;
use keystone_library::sections::{aisc, format};
use std::collections::BTreeMap;

#[derive(Default)]
struct Stat {
    n: usize,
    sum: f64,
    max: f64,
    at: String,
    outside: usize,
    significant: usize,
}

#[test]
#[ignore = "needs the user's own AISC Shapes Database export in KEYSTONE_AISC_CSV"]
fn aisc_shapes_database_accuracy() {
    let Ok(path) = std::env::var("KEYSTONE_AISC_CSV") else {
        eprintln!("KEYSTONE_AISC_CSV not set: nothing to check");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("read the AISC CSV");
    assert!(aisc::looks_like_aisc(&text));
    let mut meta = TableMeta::new("aisc-v16", "AISC Shapes Database");
    meta.source = "AISC Shapes Database (user's copy)".into();
    meta.edition = "v16.0".into();
    meta.licence = "user's own copy; not redistributed".into();
    let (table, skipped) = aisc::convert(&text, meta).expect("convert");
    println!(
        "{} sections converted, {} rows skipped",
        table.entries.len(),
        skipped.len()
    );
    for (line, why) in skipped.iter().take(5) {
        println!("  skipped line {line}: {why}");
    }
    // The Keystone file written from it reads back to the same entries.
    let again = format::parse(&format::write(&table), "aisc-v16", None)
        .expect("round trip")
        .table;
    assert_eq!(again.entries.len(), table.entries.len());
    for (a, b) in table.entries.iter().zip(&again.entries) {
        assert_eq!(
            (&a.name, &a.series, a.sloped_flanges),
            (&b.name, &b.series, b.sloped_flanges)
        );
        let (pa, pb) = (a.properties(), b.properties());
        assert!(
            (pa.i33 / pb.i33 - 1.0).abs() < 1e-8 && (pa.i22 / pb.i22 - 1.0).abs() < 1e-8,
            "{}",
            a.name
        );
    }

    let mut stats: BTreeMap<(String, &str), Stat> = BTreeMap::new();
    let mut outside = Vec::new();
    for e in &table.entries {
        for c in compare(e) {
            let s = stats.entry((e.series.clone(), c.prop.label())).or_default();
            let d = c.difference();
            s.n += 1;
            s.sum += d;
            s.significant += usize::from(c.significant());
            if d.abs() > s.max {
                s.max = d.abs();
                s.at = e.name.clone();
            }
            if !c.as_expected() {
                s.outside += 1;
                outside.push(format!(
                    "{} {}: {:+.1} % (expected {:.0} %)",
                    e.name,
                    c.prop.label(),
                    100.0 * d,
                    100.0 * c.expected
                ));
            }
        }
    }
    println!(
        "{:<10} {:<4} {:>5} {:>8} {:>8}  {:<26} {:>6} {:>7}",
        "series", "prop", "n", "mean %", "max |%|", "at", "> 5 %", "outside"
    );
    for ((series, prop), s) in &stats {
        println!(
            "{series:<10} {prop:<4} {:>5} {:>8.2} {:>8.2}  {:<26} {:>6} {:>7}",
            s.n,
            100.0 * s.sum / s.n as f64,
            100.0 * s.max,
            s.at,
            s.significant,
            s.outside
        );
    }
    for o in outside.iter().take(40) {
        println!("  outside: {o}");
    }
    let total: usize = stats.values().map(|s| s.n).sum();
    println!(
        "{} of {total} values outside the expected range",
        outside.len()
    );
    assert!(
        outside.is_empty(),
        "{} values outside the expected range",
        outside.len()
    );
}
