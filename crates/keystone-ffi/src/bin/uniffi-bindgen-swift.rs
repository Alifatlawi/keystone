//! Generates the Swift bindings, C header and modulemap from the compiled library.
//! Built only with `--features bindgen` (see apps/ipad/build-engine.sh).

fn main() {
    uniffi::uniffi_bindgen_swift()
}
