//! The verification models (the ones `scripts/check-baseline.sh` runs through
//! this CLI) analysed with both equation solvers: results agree within the
//! tolerances of the solver's parity tests, warnings and errors are the same.

#[path = "../../keystone-solver/tests/parity/mod.rs"]
mod parity;

use std::path::Path;

#[test]
fn verification_models_agree_with_both_solvers() {
    for name in ["portal", "building", "slab"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../verification/{name}.ksm"));
        let model = keystone_io::load_model(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let r = parity::analyze(&model).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(r.stats.equations > 0);
    }
}
