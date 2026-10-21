#!/usr/bin/env bash
# Restructure guard: verifies that the current code behaves exactly like the
# baseline recorded before the restructure (target/baseline, made from main).
#
#   scripts/check-baseline.sh            tests + CLI outputs
#   scripts/check-baseline.sh --ui       also renders all screenshots and compares them
#   scripts/check-baseline.sh --ui ui_walkthrough load_dialogs
#                                        renders only the screenshots of these test files
#                                        (crates/keystone-app/tests/<name>.rs) and compares those
#   scripts/check-baseline.sh --record   (re)records the baseline from the current code
#
# Test names may move between modules; the check compares the multiset of test
# function names and the totals, so moving code is fine but losing a test is not.
#
# CLI outputs are compared exactly by default. With KEYSTONE_BASELINE_RTOL set
# (for example 1e-9, when a change such as a new equation solver is expected to
# move results in the last digits) numbers are compared with a tolerance instead:
#   - JSON (full precision): |a - b| <= RTOL * max(|a|, |b|), or <= ATOL * scale,
#     where scale is the largest |value| of the same quantity in the file (the
#     same key path with ids and array indices dropped), so values that are
#     round-off of zero pass. KEYSTONE_BASELINE_ATOL defaults to RTOL.
#   - CSV and the printed tables (6 significant digits): the same, and also
#     within one unit of the last printed digit (a value next to a rounding
#     boundary may print differently); scale per CSV column / table column.
#   - Text that is not a number, keys and row counts must match exactly.
# The largest relative difference seen is reported. Screenshots are always
# compared as before (displayed values are rounded).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
# python3 on macOS; on Windows "python3" can be the Microsoft Store stub, so take
# the first interpreter that actually runs (or $PYTHON).
PY="${PYTHON:-}"
if [[ -z "$PY" ]]; then
  for c in python3 python; do "$c" -c "" >/dev/null 2>&1 && PY=$c && break; done
fi
B="${KEYSTONE_BASELINE:-$PWD/target/baseline}"
T="${CARGO_TARGET_DIR:-target}"
W=$(mktemp -d)
fail=0

echo "== clippy"
cargo clippy -q --workspace --all-targets -- -D warnings

echo "== tests"
cargo test -q --workspace --no-fail-fast 2>&1 | tee "$W/test.log" | grep -E "FAILED|panicked" && fail=1 || true

if [[ -f "$B/tests.txt" ]]; then # no baseline yet (first --record on a machine): nothing to compare
names() { sed -E 's/: test$//; s/.*:://' | sort; }
cargo test -q --workspace -- --list 2>/dev/null | grep -E ": test$" | names > "$W/now.txt"
names < "$B/tests.txt" > "$W/base.txt"
missing=$(comm -23 "$W/base.txt" "$W/now.txt"); added=$(comm -13 "$W/base.txt" "$W/now.txt")
if [[ -n "$missing" ]]; then echo "!! tests missing compared with the baseline:"; echo "$missing" | head -40; fail=1
else echo "   $(wc -l < "$W/now.txt" | tr -d ' ') tests; every baseline test is still there"; fi
[[ -n "$added" ]] && echo "   new tests (not in the baseline): $(echo "$added" | wc -l | tr -d ' ')" || true
cargo test -q -p keystone-app -- --ignored --list 2>/dev/null | grep -E ": test$" | names > "$W/ui_now.txt"
names < "$B/ui_tests.txt" > "$W/ui_base.txt"
ui_missing=$(comm -23 "$W/ui_base.txt" "$W/ui_now.txt"); ui_added=$(comm -13 "$W/ui_base.txt" "$W/ui_now.txt")
if [[ -n "$ui_missing" ]]; then echo "!! UI tests missing compared with the baseline:"; echo "$ui_missing" | head -20; fail=1; fi
[[ -n "$ui_added" ]] && echo "   new UI tests (not in the baseline): $(echo "$ui_added" | tr '\n' ' ')" || true
else echo "   no baseline in $B yet: test lists not compared"; fi

echo "== CLI outputs"
cargo build -q --release -p keystone-cli
K="$T/release/keystone"
cli() { # cli <out dir>: analysis + design of the verification models into <out dir>
  for m in portal building slab; do
    "$K" run "verification/$m.ksm" --json --out "$1/${m}_results" 2>&1 | grep -v -e "wrote" -e " ms" > "$1/$m.run.txt" || true
    "$K" design "verification/$m.ksm" --json --out "$1/${m}_design" 2>&1 | grep -v -e "wrote" -e " ms" > "$1/$m.design.txt" || true
  done
}
if [[ "${1:-}" == "--record" ]]; then
  rm -rf "$B/cli" && mkdir -p "$B/cli" && cli "$B/cli"
  cargo test -q --workspace -- --list 2>/dev/null | grep -E ": test$" | sort > "$B/tests.txt"
  cargo test -q -p keystone-app -- --ignored --list 2>/dev/null | grep -E ": test$" | sort > "$B/ui_tests.txt" || { echo "!! no UI tests listed (did keystone-app tests compile?)"; exit 1; }
  rm -rf "$B/shots" && mkdir -p "$B/shots"
  KEYSTONE_UI_SHOTS="$B/shots" cargo test -q -p keystone-app --no-fail-fast -- --ignored --test-threads=1 > "$B/ui_record.log" 2>&1 \
    || echo "   some UI tests failed while recording; their screenshots are missing (see $B/ui_record.log)"
  git rev-parse --short HEAD > "$B/commit.txt"
  echo "baseline recorded at $(cat "$B/commit.txt"): $(ls "$B/shots" | wc -l | tr -d ' ') screenshots"; exit 0
fi
mkdir -p "$W/cli" && cli "$W/cli"
"$PY" scripts/compare-outputs.py "$B/cli" "$W/cli" || fail=1

if [[ "${1:-}" == "--ui" ]]; then
  echo "== screenshots"
  mkdir -p "$W/shots"
  shift
  only=""; targets=()
  for t in "$@"; do targets+=(--test "$t"); only=1; done
  KEYSTONE_UI_SHOTS="$W/shots" cargo test -q -p keystone-app --no-fail-fast ${targets[@]+"${targets[@]}"} -- --ignored --test-threads=1 2>&1 | grep -E "FAILED|panicked" && fail=1 || true
  "$PY" - "$B/shots" "$W/shots" "$only" <<'PY' || fail=1
import sys, os, glob
from PIL import Image, ImageChops
base, now, only = sys.argv[1], sys.argv[2], sys.argv[3]
bad = 0; compared = 0
for f in sorted(glob.glob(os.path.join(base, "*.png"))):
    n = os.path.basename(f); g = os.path.join(now, n)
    if not os.path.exists(g):
        if not only: print("!! missing screenshot", n); bad += 1
        continue
    compared += 1
    a, b = Image.open(f).convert("RGB"), Image.open(g).convert("RGB")
    if a.size != b.size: print("!! size differs:", n); bad += 1; continue
    w, h = a.size
    box = (0, 0, w, h - 24)  # the status bar shows timings; ignore it
    d = ImageChops.difference(a.crop(box), b.crop(box)).convert("L").point(lambda v: 255 if v > 24 else 0)
    if n.startswith("perf_"):  # performance report: timings and memory differ on every run
        continue
    bb = d.getbbox()
    if bb:
        area = (bb[2] - bb[0]) * (bb[3] - bb[1])
        if area <= 400:  # a tiny spot, typically a time display: look at it, but don't fail
            print("   note: small difference in", n, "region", bb, "(check it is only a timing)", g)
        else:
            print("!! screenshot differs:", n, "region", bb, g); bad += 1
new = sorted(set(os.listdir(now)) - set(os.listdir(base)))
if new: print("   new screenshots (not in the baseline): %d, in %s" % (len(new), now))
print("   %d screenshots compared, %d differ" % (compared, bad))
sys.exit(1 if bad else 0)
PY
fi

match="identical to"; [[ -n "${KEYSTONE_BASELINE_RTOL:-}" ]] && match="within RTOL $KEYSTONE_BASELINE_RTOL of"
[[ $fail == 0 ]] && echo "OK: $match the baseline" || { echo "FAILED: see above (work dir $W)"; exit 1; }
