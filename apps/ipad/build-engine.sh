#!/usr/bin/env bash
# Builds the Keystone Rust engine for iPad and generates its Swift bindings.
#
# Output:
#   apps/ipad/build/KeystoneEngine.xcframework   static library, device + simulator slices
#   apps/ipad/Keystone/Generated/keystone_ffi.swift   UniFFI Swift bindings
#   apps/ipad/Keystone/Models/*.ksm   example models bundled with the app
#
# Environment (optional):
#   CARGO_TARGET_DIR   cargo target directory (default: <repo>/target)
#   CARGO_BUILD_JOBS   parallel compile jobs (default: 2, keeps the machine responsive)
#   PROFILE            cargo profile for the iOS libraries (default: release)
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# Must match IPHONEOS_DEPLOYMENT_TARGET in the Xcode project.
export IPHONEOS_DEPLOYMENT_TARGET=17.0
PROFILE="${PROFILE:-release}"
PROFILE_DIR="$PROFILE"
[ "$PROFILE" = dev ] && PROFILE_DIR=debug

TARGETS=(aarch64-apple-ios aarch64-apple-ios-sim)
OUT="$HERE/build"
GEN="$HERE/Keystone/Generated"
LIB=libkeystone_ffi.a

cd "$ROOT"

if command -v rustup >/dev/null; then
    rustup target add "${TARGETS[@]}" >/dev/null 2>&1
fi

# 1. Static libraries for the iPad (device) and the simulator on Apple silicon.
for t in "${TARGETS[@]}"; do
    echo "==> engine for $t ($PROFILE)"
    cargo rustc -p keystone-ffi --lib --profile "$PROFILE" --target "$t" --crate-type staticlib
done

# 2. Swift bindings, C header and modulemap, read from the compiled library's metadata.
echo "==> Swift bindings"
rm -rf "$OUT/bindings"
cargo run -q -p keystone-ffi --features bindgen --bin uniffi-bindgen-swift -- \
    "$CARGO_TARGET_DIR/aarch64-apple-ios/$PROFILE_DIR/$LIB" "$OUT/bindings" \
    --swift-sources --headers --modulemap \
    --module-name keystone_ffiFFI --modulemap-filename module.modulemap
mkdir -p "$GEN" "$OUT/headers"
cp "$OUT/bindings/keystone_ffi.swift" "$GEN/"
rm -rf "$OUT/headers"/*
cp "$OUT/bindings/keystone_ffiFFI.h" "$OUT/bindings/module.modulemap" "$OUT/headers/"

# 3. XCFramework with both slices.
echo "==> KeystoneEngine.xcframework"
rm -rf "$OUT/KeystoneEngine.xcframework"
args=()
for t in "${TARGETS[@]}"; do
    args+=(-library "$CARGO_TARGET_DIR/$t/$PROFILE_DIR/$LIB" -headers "$OUT/headers")
done
xcodebuild -create-xcframework "${args[@]}" -output "$OUT/KeystoneEngine.xcframework" >/dev/null

for t in "${TARGETS[@]}"; do
    size=$(du -h "$CARGO_TARGET_DIR/$t/$PROFILE_DIR/$LIB" | cut -f1)
    echo "    $t: $LIB $size"
done

# 4. Example models bundled with the app: the verification portal frame and
#    two larger models from the command line templates.
echo "==> example models"
MODELS="$HERE/Keystone/Models"
mkdir -p "$MODELS"
cp "$ROOT/verification/portal.ksm" "$MODELS/portal.ksm"
for t in building slab; do
    cargo run -q --release -p keystone-cli -- new "$t" "$MODELS/$t.ksm" >/dev/null
done
ls "$MODELS"

echo "done: $OUT/KeystoneEngine.xcframework, $GEN/keystone_ffi.swift"
