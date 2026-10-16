# verification/

Benchmark models with their expected results: the seed of Keystone's verification manual.
Every model here is analysed and designed on every test run, and its key results must match
`expected/<model>.json`.

| Model | What it is | Analysis | Design |
|---|---|---|---|
| `portal.ksm` | 2D moment frame, 3 bays × 4 storeys: 20 joints, 28 frames (48 equations) | dead, live, wind; modal; three combinations and an envelope | AISC 360-16 LRFD steel |
| `building.ksm` | 3D steel building frame: 96 joints, 200 frames (480 equations) | dead, live; modal; response spectrum X and Y; two combinations and an envelope | AISC 360-16 LRFD steel |
| `slab.ksm` | building with meshed shell slabs: 363 joints, 87 frames, 288 areas, 3 rigid diaphragms (1,062 equations) | dead, live; modal; response spectrum X and Y; two combinations and an envelope | AISC 360-16 LRFD steel |
| `mixed.ksm` | the demo building: reinforced-concrete podium (2 storeys) under a chevron-braced steel frame (5 storeys), 4 × 3 bays, 260 joints, 597 frames, 84 slab areas meshed at analysis time (4,032 shells), 7 rigid diaphragms (13,146 equations). Written by `cargo run --release -p keystone-session --example mixed_building -- verification/mixed.ksm` (`keystone_session::demo`); the largest model here: about 45 s of the runner in a debug build, 3 s in release | dead, live, roof live; modal (5 modes, > 90 % mass); response spectrum X and Y; ASCE 7-22 ELF seismic (4 cases) and wind (14 cases); 103 LRFD combinations, 16 with Ω0, envelopes, a service combination | AISC 360-16 LRFD steel (optimised sections), ACI 318-19 concrete |

These models also pin behaviour during refactoring: `scripts/check-baseline.sh` compares the
full `keystone run --json` and `keystone design --json` output on them with a recorded baseline.

## Running

```
cargo test -p keystone-session --test verification
```

The runner (`crates/keystone-session/tests/verification.rs`) opens each `*.ksm` file in this
folder through a `Session` (the same path the desktop app, the CLI and the iPad app use), runs
the analysis, then the steel and the concrete design with the settings saved in the file, and
compares with `expected/<model>.json`. A model without an expected file fails the test.

## What is compared

| Key | Value |
|---|---|
| `analysis.equations`, `frame_elements`, `warnings` | counts, exact |
| `analysis.cases.<name>` (static) | `max_displacement`: largest joint translation (vector length, m); `base_reaction`: sum of support reactions [Fx, Fy, Fz, Mx, My, Mz] about the origin (N, N·m) |
| `analysis.cases.<name>` (modal) | number of modes and the first six periods (s) |
| `analysis.cases.<name>` (response spectrum, time history) and `analysis.combinations.<name>` | `max_displacement` over the max and min envelopes; `base_reaction_max`, `base_reaction_min` |
| `design.steel`, `design.concrete` | code, members checked / failing / not checked, largest ratio; or `skipped` with the reason |

**Tolerances:** relative 1e-9 for analysis and design values. The components of a vector (base
reactions, periods) are compared relative to the largest component of that vector, so a
component that is zero in theory passes when it is round-off. Counts, codes and names must
match exactly. A model that needs a looser tolerance says so in its row above, with the reason.

## Where the expected values come from

The first expected files were recorded from the program at the end of the restructure (the
same code that produced the baseline outputs the restructure was checked against), so today
they pin behaviour; they are not yet independent results. The roadmap's verification manual
adds, per model, the independent reference (hand calculation, closed-form solution, published
benchmark or another program's output) and the difference to it. Closed-form checks of single
elements and small structures are in `crates/keystone-solver/tests/` and
`crates/keystone-design/tests/` (see the main README).

## Adding a model

1. Save the model as `verification/<name>.ksm` (design settings included, if it is designed).
   Keep it small enough that the whole runner stays under a few seconds.
2. Record its results:
   `KEYSTONE_BLESS_VERIFICATION=1 cargo test -p keystone-session --test verification`.
   This rewrites every expected file; `git diff verification/expected` must show only the new
   file.
3. Check the new values against an independent reference where one exists and note it in the
   table above (what the model checks, the reference, any looser tolerance and why).
4. Add the model to the `cli` loop in `scripts/check-baseline.sh` if it should also pin the full
   CLI output.

## Changing expected results

Expected values change only when the program's results change on purpose (a fix, a new
feature that changes a default). Re-bless as above, review `git diff verification/expected`,
and explain every changed value in the commit message. A change that only reorders
floating-point operations (for example a new equation solver) must stay within the tolerances
without re-blessing.
