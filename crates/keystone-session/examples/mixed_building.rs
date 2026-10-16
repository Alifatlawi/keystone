//! Builds the finished mixed steel–concrete demo building and saves it:
//!
//! `cargo run --release -p keystone-session --example mixed_building -- verification/mixed.ksm`
//!
//! The same as `keystone new mixed <file> --complete` (see
//! `keystone_session::demo`).

use keystone_session::demo::{MixedBuildOptions, build_mixed_building};
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("usage: mixed_building <out.ksm>");
        return ExitCode::FAILURE;
    };
    let t0 = Instant::now();
    let (mut session, report) = match build_mixed_building(&MixedBuildOptions::default()) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    for line in report.lines() {
        println!("{line}");
    }
    if let Err(e) = session.save_as(&out) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    println!("wrote {out} in {:.1} s", t0.elapsed().as_secs_f64());
    ExitCode::SUCCESS
}
