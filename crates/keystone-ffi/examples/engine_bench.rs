//! Runs a model through the exported API exactly as the iPad app does:
//! load, analyse `repeats` times, design, and write the results JSON.
//!
//! cargo run --release -p keystone-ffi --example engine_bench -- model.ksm results.json [repeats]

use keystone_ffi::load_model;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: engine_bench <model.ksm> <results.json> [repeats]");
        std::process::exit(2);
    }
    let repeats: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(5).max(1);
    let t = Instant::now();
    let text = std::fs::read_to_string(&args[1]).expect("read model");
    let model = load_model(text).expect("load model");
    let load_ms = t.elapsed().as_secs_f64() * 1e3;
    let mut total = Vec::new();
    let mut last = None;
    for _ in 0..repeats {
        let a = model.run_analysis().expect("analysis");
        total.push(a.total_ms);
        last = Some(a);
    }
    let a = last.expect("at least one run");
    let d = model.run_design().expect("design");
    std::fs::write(&args[2], model.results_json().expect("results")).expect("write results");
    total.sort_by(f64::total_cmp);
    let median = total[total.len() / 2];
    let s = model.summary();
    println!(
        "{}: {} joints, {} frames, {} areas, {} equations | load {load_ms:.1} ms | analysis median \
         {median:.1} ms of {repeats} (solver {:.1} ms) | max displacement {:.4} mm at {} ({}) | \
         design checked {}, failing {}, max ratio {} in {:.1} ms",
        args[1],
        s.joints,
        s.frames,
        s.areas,
        a.equations,
        a.solver_ms,
        a.max_displacement * 1e3,
        a.max_displacement_joint,
        a.max_displacement_source,
        d.members_checked,
        d.failing,
        d.max_ratio.map_or("-".into(), |r| format!("{r:.3}")),
        d.design_ms,
    );
}
