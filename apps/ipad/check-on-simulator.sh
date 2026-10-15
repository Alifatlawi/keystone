#!/usr/bin/env bash
# Headless iPad simulator check: builds the app, runs it with -autorun, copies
# its results out, runs the same models on the Mac through keystone-ffi, and
# compares the numbers. Never opens the Simulator window.
#
# Usage: apps/ipad/check-on-simulator.sh [simulator-udid]
#   Without a UDID a device named "Keystone Spike iPad" is created (iPad Pro 13-inch).
# Run build-engine.sh first.
#
# Environment: CARGO_TARGET_DIR, CARGO_BUILD_JOBS (default 2), REPEATS (default 5),
#              SHUTDOWN=0 to leave the simulator running, SHOTS=0 to skip screenshots.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
REPEATS="${REPEATS:-5}"
BUNDLE=dev.keystone.Keystone
OUT="$HERE/build/check"
MODELS=(portal building slab)

[ -d "$HERE/build/KeystoneEngine.xcframework" ] || { echo "run build-engine.sh first" >&2; exit 1; }

DEV="${1:-}"
if [ -z "$DEV" ]; then
    DEV=$(xcrun simctl list devices | sed -n 's/^ *Keystone Spike iPad (\([0-9A-F-]*\)).*/\1/p' | head -1)
    if [ -z "$DEV" ]; then
        RUNTIME=$(xcrun simctl list runtimes | sed -n 's/^iOS .* - \(com\.apple\.CoreSimulator\.SimRuntime\.iOS-[0-9-]*\)$/\1/p' | tail -1)
        DEV=$(xcrun simctl create "Keystone Spike iPad" "iPad Pro 13-inch (M5)" "$RUNTIME")
    fi
fi
echo "==> simulator $DEV"

echo "==> app (Release, iphonesimulator)"
xcodebuild -project "$HERE/Keystone.xcodeproj" -scheme Keystone -configuration Release \
    -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
    -derivedDataPath "$HERE/build/DerivedData" build -quiet
APP="$HERE/build/DerivedData/Build/Products/Release-iphonesimulator/Keystone.app"

xcrun simctl boot "$DEV" 2>/dev/null || true
xcrun simctl bootstatus "$DEV" -b >/dev/null
xcrun simctl install "$DEV" "$APP"
xcrun simctl status_bar "$DEV" override --time "10:30" --batteryLevel 100 --batteryState charged --wifiBars 3

run_app() {
    local data
    xcrun simctl terminate "$DEV" "$BUNDLE" 2>/dev/null || true
    xcrun simctl launch "$DEV" "$BUNDLE" -autorun -repeats "$REPEATS" "$@" >/dev/null
    data=$(xcrun simctl get_app_container "$DEV" "$BUNDLE" data)
    for _ in $(seq 1 150); do
        [ -f "$data/Documents/autorun.done" ] && break
        sleep 2
    done
    [ -f "$data/Documents/autorun.done" ] || { echo "app did not finish" >&2; exit 1; }
    sleep 2 # let the final frame render
    echo "$data"
}

echo "==> autorun on the simulator"
DATA=$(run_app)
rm -rf "$OUT"
mkdir -p "$OUT/sim" "$OUT/mac"
cp "$DATA/Documents/autorun.json" "$DATA/Documents/autorun.log" "$OUT/sim/"
cp "$DATA/Documents/results/"*.json "$OUT/sim/"
cat "$OUT/sim/autorun.log"

if [ "${SHOTS:-1}" != 0 ]; then
    mkdir -p "$HERE/screenshots"
    for m in "${MODELS[@]}"; do
        run_app -select "$m" >/dev/null
        xcrun simctl io "$DEV" screenshot "$HERE/screenshots/$m.png" >/dev/null 2>&1
        echo "    screenshot screenshots/$m.png"
    done
fi

echo "==> the same models on the Mac (keystone-ffi, release)"
cd "$ROOT"
cargo build -q --release -p keystone-ffi --example engine_bench
BENCH="$CARGO_TARGET_DIR/release/examples/engine_bench"
for m in "${MODELS[@]}"; do
    "$BENCH" "$HERE/Keystone/Models/$m.ksm" "$OUT/mac/$m.json" "$REPEATS" | tee -a "$OUT/mac/bench.log"
done

echo "==> simulator vs Mac"
for m in "${MODELS[@]}"; do
    echo "-- $m"
    python3 -I "$HERE/compare-results.py" "$OUT/sim/$m.json" "$OUT/mac/$m.json"
done

if [ "${SHUTDOWN:-1}" != 0 ]; then
    xcrun simctl shutdown "$DEV"
fi
echo "results in $OUT"
