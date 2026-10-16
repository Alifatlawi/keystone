# Benchmarks

`keystone-bench` (crate `crates/keystone-bench`, roadmap item P1) builds a set of generated
models, runs each one through model check, analysis, design and `.ksm` save/load, and reports
wall time per stage and peak memory. `history.jsonl` keeps the results over time.

## Running

```sh
cargo run --release -p keystone-bench                 # default set: 1k, 10k and 100k models
cargo run --release -p keystone-bench -- --quick      # 1k and 10k models only (CI, about 15 s)
cargo run --release -p keystone-bench -- --filter slab --json
cargo run --release -p keystone-bench -- --large      # also the 500k tall building (see limits)
cargo run --release -p keystone-bench -- --record     # append the results to bench/history.jsonl
cargo run --release -p keystone-bench -- --list       # models and their sizes
cargo run --release -p keystone-bench -- --solver skyline   # force an equation solver (auto, skyline, sparse)
```

Always use `--release`; a debug build prints a warning and `--record` refuses to run in one.
Each model runs in a child process of its own, so its peak memory is not inflated by the
models before it (`--in-process` turns this off for debugging). The benchmarks never run
during `cargo test`; the crate's tests only check model generation and sizes.

Other options: `--split` / `--no-split` (see "Stages"), `--out-dir DIR` and `--keep-files` for
the `.ksm` files the save stage writes (by default in the temp directory, deleted afterwards),
and `--history FILE` to record somewhere else.

## Models

All models are generated deterministically through the public model API.

| name | structure | equations |
|---|---|---|
| `frame-1k` | steel moment frame, 3 x 3 bays, 10 storeys | 960 |
| `frame-10k` | steel moment frame, 8 x 8 bays, 20 storeys | 9,720 |
| `slab-10k` | concrete building, 4 x 4 bays of 8 m, 12 storeys, slab meshed 4 x 4 per bay | 10,440 |
| `frame-100k` | steel moment frame, 16 x 16 bays, 58 storeys | 100,572 |
| `slab-100k` | concrete building, 8 x 8 bays, 14 storeys, slab meshed 6 x 6 per bay | 100,884 |
| `meshed-10k` | `slab-10k` drawn with one slab area per bay, meshed 4 x 4 at analysis time | 10,440 |
| `meshed-100k` | `slab-100k` drawn with one slab area per bay, meshed 6 x 6 at analysis time | 100,884 |
| `tall-500k` | the `slab-100k` floor plate, 70 storeys (`--large` only) | 504,420 |

The `meshed-*` models give the same analysis model as their `slab-*` twins (same equations
and profile; the slab areas carry an `AreaMesh` maximum size of bay / mesh), so the difference
in `prepare` is the cost of analysis-time area meshing. First run (2026-10-16, M3 Max, release):
meshed-10k 192 areas into 3,072 elements, `prepare` 24 ms against 18 ms, static 90 ms against
84 ms; meshed-100k 896 areas into 32,256 elements, `prepare` 243 ms against 154 ms, static
1.01 s against 0.98 s, peak memory 1,205 MB against 1,131 MB (the mesh and its node results).
Building the model takes 23 ms instead of 4.6 s (far fewer objects to name).

Every model has DEAD (self weight), SDL and LIVE patterns with their static cases and five
combinations (three strength combinations, a service one, and the envelope of the strength
ones); design uses all of them. The steel frames also have a 12-mode modal case. The slab
buildings have one rigid diaphragm per floor and beams that the analysis splits at the slab
joints along them.

## Stages

The solver has one public entry point (`keystone_solver::analyze`) that runs every case, so the
suite analyses the model several times with different case sets and takes differences:

| column | stage | measured as |
|---|---|---|
| `build` | generate the model | model API calls |
| `check` | model check | `Model::validate` |
| `prepare` | DOF map, element properties, frame splitting | `analyze` with no load cases |
| `asm+fact` | stiffness assembly, ordering, factorisation (+ one solve) | one-case `analyze` minus `prepare` |
| `solves` | other static solves, recovery, combinations | all-static `analyze` minus one-case `analyze` |
| `static` | all static cases and combinations | `analyze` with the static cases |
| `modal` | the modal case (prepare, assembly, factorisation, eigen) | `analyze` with the modal case only |
| `eigen` | mass assembly and the eigen solution | `modal` minus one-case `analyze` |
| `design` | steel (AISC 360-16) or concrete (ACI 318-19) design over every combination, as the app runs it: members in parallel, no calculation records kept | `keystone_session::design::run_design` |
| `save`, `load` | `.ksm` write and read | `keystone_io::save_model` / `load_model` |
| `peak MB` | peak resident memory of the model's process | `getrusage` max RSS (n/a on Windows) |

The one-case analysis costs one more factorisation, so it runs by default only for models up
to 30k equations (`--split` forces it, `--no-split` skips it). Without it the table shows
`(…)` in `asm+fact`: assembly, factorisation and every static solve together, which for large
models is almost all factorisation. `solver` is the equation solver the analysis used
(`EquationSolver::Auto` picks the skyline below 1,000 equations, the sparse solver above;
`--solver` forces one) and `fact MB` the memory of its largest factor (8 bytes per stored
number). `profile` and `sky MB` are what a skyline of the same equation numbering stores,
whichever solver ran, for comparison.

The JSON records add `peak_rss_after_mb` (the process peak after each stage: the stage that
raises it is the one that needed the memory), counts, `frame_elements`, `mean_column_height`
of the skyline, `solver`, `factor_entries` and `factor_mb`, members designed and the `.ksm`
size.

**Stages the solver could expose later** (would replace the differences with exact times, and
also make the eigen time exact): preparation (`Prepared::new`), stiffness assembly, equation
ordering, factorisation, one solve, stress recovery per case, combination evaluation, mass
assembly and the eigen iteration. A small `analyze_with_profile(model, &mut dyn FnMut(stage,
elapsed))` hook in `keystone-solver` would be enough. P2 did not add it; measured once by hand
on the sparse solver at 100k equations: pattern and symbolic factorisation (AMD) 70–140 ms,
assembly 30–120 ms, numeric factorisation 0.25 s (slab building) to 1.65 s (frame).

## History and comparing

`--record` appends one JSON line per model to `bench/history.jsonl` with the date (UTC), commit
hash, whether the working tree had uncommitted changes, and the machine (CPU, cores, memory,
OS). Compare runs with `jq`, for example:

```sh
# static analysis time of frame-100k over time
jq -r 'select(.name=="frame-100k") | [.date, .commit, .machine.cpu, .stages_ms.static_all] | @tsv' bench/history.jsonl
# peak memory of every model in the last run
tail -n 5 bench/history.jsonl | jq -r '[.name, .analysis.equations, .peak_rss_mb] | @tsv'
```

Only compare numbers from the same machine. Record from a quiet machine (no builds running),
on a committed tree, with the default set; add `--large` lines separately when needed.

For CI, `cargo run --release -p keystone-bench -- --quick --json` takes a few seconds after the
build and can be added as a non-blocking step whose output is kept as an artefact; shared CI
runners are too noisy to gate on timings, so the history is recorded locally.

## Limits

`tall-500k` is behind `--large`. With the skyline its profile would be about five times that
of `slab-100k` (same floor plate, five times the height): about 9 GB and 18 minutes per
factorisation (see the baseline below). With the sparse solver (P2) it runs; see the P2
results below.

## P3: parallel design and assembly, constant-time naming (2026-10-16, Apple M3 Max; other agents' builds were running)

Before (the P3 starting point, commit 98ebce5; design measured as `check_steel_model` / `design_concrete_model` with every calculation record kept):

```
model           eq  profile  sky MB   solver  fact MB   build   check  prepare  asm+fact  solves  static  modal  eigen  design   save    load  peak MB
------------------------------------------------------------------------------------------------------------------------------------------------------
frame-1k       960    90264       1  skyline        1  0.53ms  0.03ms      3ms       3ms     4ms     9ms   27ms   21ms    27ms    1ms  0.83ms       45
frame-10k     9720     4.0M      31   sparse       19    45ms  0.36ms     22ms      59ms    49ms   129ms  556ms  476ms   293ms    6ms     6ms      426
slab-10k     10440     5.9M      45   sparse        6    46ms  0.94ms     19ms      44ms    26ms    89ms      -      -   3.98s    6ms     5ms      164
frame-100k  100572   156.5M    1194   sparse      698   5.52s     4ms    230ms   (2.56s)       -   2.79s  7.62s      -   3.09s   74ms    65ms     5034
slab-100k   100884   239.1M    1824   sparse       94   4.60s    10ms    159ms   (793ms)       -   952ms      -      -  20.75s   47ms    46ms     1087
tall-500k   504420  3006.4M   22937   sparse      482    117s    50ms    802ms   (4.21s)       -   5.01s      -      -  61.58s  300ms   246ms     5585
```

After (commit 86503c9):

```
model           eq  profile  sky MB   solver  fact MB   build   check  prepare  asm+fact  solves  static  modal  eigen  design   save   load  peak MB
-----------------------------------------------------------------------------------------------------------------------------------------------------
frame-1k       960    90264       1  skyline        1  0.20ms  0.03ms      3ms       3ms     5ms    10ms   25ms   20ms    10ms    1ms    1ms       24
frame-10k     9720     4.0M      31   sparse       19  0.36ms  0.39ms     22ms      64ms    34ms   120ms  468ms  382ms    20ms    7ms    6ms      202
slab-10k     10440     5.9M      45   sparse        6  0.64ms  0.89ms     19ms      38ms    20ms    77ms      -      -   346ms    5ms    5ms      130
frame-100k  100572   156.5M    1194   sparse      698     3ms     4ms    228ms   (2.32s)       -   2.55s  7.01s      -   163ms   82ms   63ms     2950
slab-100k   100884   239.1M    1824   sparse       94     6ms    10ms    160ms   (660ms)       -   820ms      -      -   1.68s   54ms   47ms     1003
tall-500k   504420  3006.4M   22937   sparse      482    27ms    52ms    767ms   (3.51s)       -   4.28s      -      -   5.43s  297ms  254ms     4820
```

- **Build:** linear again (automatic names kept by the arena, `Arena::next_numeric_name` no longer scans every name): tall-500k 117 s to 27 ms, frame-100k 5.5 s to 3 ms.
- **Design:** members in parallel and no calculation records kept (about 50 kB each; the check sheet rebuilds the one it shows by designing that member again, with the same result): frame-100k steel 3.1 s to 0.16 s, slab-100k concrete 20.8 s to 1.7 s, tall-500k 62 s to 5.4 s. The design stage no longer raises the peak: frame-100k peak after the static stage 2.69 GB, after design 2.69 GB (before: 5.03 GB); the frame's peak (2.95 GB) is now the modal stage.
- **Assembly:** the sparse scatter runs by column blocks in parallel, bit-identical to one thread: stiffness assembly with element matrices 31 to 13 ms at 100k equations, 0.77 to 0.27 s at 500k; together with the rest the static time of tall-500k went from 5.0 s to 4.3 s.
- `peak_rss_after_mb` per stage (MB), before → after: frame-100k static 2687 → 2694, design 5034 → 2694; slab-100k design 1087 → 1003; tall-500k static 4757 → 4626, design 5585 → 4820.

## P2: sparse solver (2026-10-16, commit 20d7b4e, Apple M3 Max; another build was running)

```
model           eq  profile  sky MB   solver  fact MB   build   check  prepare  asm+fact  solves  static  modal  eigen  design  save  load  peak MB
---------------------------------------------------------------------------------------------------------------------------------------------------
frame-1k       960    90264       1  skyline        1  0.49ms  0.06ms      3ms       3ms     4ms     9ms   24ms   18ms    26ms   1ms   1ms       43
frame-10k     9720     4.0M      31   sparse       19    44ms  0.36ms     21ms      60ms    33ms   114ms  455ms  374ms   276ms  21ms   6ms      425
slab-10k     10440     5.9M      45   sparse        6    45ms  0.88ms     17ms      40ms    20ms    78ms      -      -   3.86s   5ms   5ms      146
frame-100k  100572   156.5M    1194   sparse      698   5.16s     4ms    224ms   (2.27s)       -   2.50s  6.96s      -   3.05s  74ms  60ms     5184
slab-100k   100884   239.1M    1824   sparse       94   4.36s    10ms    158ms   (780ms)       -   938ms      -      -  20.55s  56ms  46ms     1091
tall-500k   504420  3006.4M   22937   sparse      482    115s    48ms    742ms   (3.91s)       -   4.65s      -      -  58.43s  247ms 228ms     5175
```

- Static analysis at 100k equations: 88 s to 2.5 s (frame) and 222 s to 0.94 s (slab building);
  at 10k: 0.54 s to 0.11 s and 1.1 s to 78 ms. The 500k building runs in 4.7 s with a 482 MB
  factor (its skyline would hold 23 GB).
- `fact MB` against `sky MB`: AMD fill is low for the slab buildings (94 MB against 1.8 GB) and
  high for the 3D frame (698 MB against 1.2 GB); nested dissection would help the frames.
- Peak memory is now set by stored results and design (frame-100k: 2.7 GB after the static
  stage, 5.2 GB after steel design), not by the factor.
- Where the automatic choice switches (`AUTO_SPARSE_FROM`, 1,000 equations): all static
  cases of small generated models with each solver (best of 7, ms):

  | model | equations | skyline | sparse |
  |---|---|---|---|
  | frame 2x2x4 | 216 | 2.5 | 2.6 |
  | frame 3x3x6 | 576 | 5.0 | 5.3 |
  | frame 3x3x10 | 960 | 7.8 | 7.6 |
  | frame 4x4x10 | 1,500 | 14.9 | 11.5 |
  | frame 6x6x12 | 3,528 | 70 | 28 |
  | slab 2x2x3/4 | 738 | 7.7 | 7.8 |
  | slab 2x2x5/4 | 1,230 | 13.9 | 10.8 |
  | slab 3x3x5/4 | 2,550 | 46 | 21 |
  | slab 4x4x6/4 | 5,220 | 210 | 40 |

  Below about 1,000 equations the factorisation is a millisecond or less and both take the same
  time; the skyline is kept there as the reference.

## Baseline (2026-10-16, commit 45685c24b3, Apple M3 Max, 16 cores, 48 GB, macOS 26.6)

```
model           eq  profile  sky MB   build   check  prepare  asm+fact  solves  static  modal  eigen  design  save  load  peak MB
---------------------------------------------------------------------------------------------------------------------------------
frame-1k       960    90264       1  0.51ms  0.04ms      2ms       3ms     4ms     9ms   26ms   21ms    24ms   1ms   1ms       42
frame-10k     9720     4.0M      31    47ms  0.37ms     21ms     487ms    32ms   540ms  1.03s  524ms   271ms   7ms   6ms      408
slab-10k     10440     5.9M      45    43ms  0.88ms     20ms     1.10s    21ms   1.14s      -      -   3.92s   5ms   5ms      194
frame-100k  100572   156.5M    1194   5.23s     4ms    225ms  (87.80s)       -  88.02s   105s      -   3.02s  80ms  60ms     5421
slab-100k   100884   239.1M    1824   4.23s    10ms    150ms    (222s)       -    222s      -      -  22.40s  52ms  51ms     3023
```

What grows fastest (10k to 100k equations, ten times the size):
- **Skyline factorisation:** 180 times slower for the frames (0.49 s to 88 s) and 200 times for
  the slab buildings (1.1 s to 222 s). The mean skyline column height grows 3.8 times (414 to
  1,556) and 4.2 times (562 to 2,370), and the work grows with equations x height², so ten
  times the equations costs about 150 to 200 times the time. The factorisation runs on one core
  at about 2.5 to 2.8 GFlop/s; at 100k it is over 99 % of the static analysis. Solves, recovery
  and combinations stay small (about 30 ms at 10k). This is the case for P2: a sparse
  factorisation with a fill-reducing ordering, run in parallel.
- **Skyline memory:** profile 39 to 41 times larger (1.2 GB and 1.8 GB at 100k); the process
  peak after the static analysis is about 1.6 to 2.4 times the skyline itself (2.9 GB).
- **Modal:** at 100k the modal-only analysis takes 105 s, about 17 s more than the static one,
  so the 12-mode subspace iteration is small next to the factorisation (in a normal analysis
  the modal and static cases share one factorisation; the suite runs them separately).
- **Steel design memory:** the design stage raises the frame-100k peak from 2.9 GB to 5.4 GB
  (and frame-10k from 182 MB to 408 MB), more than the analysis; relevant to U4 and U5.
- **Concrete design time:** about 5 ms per member (3.9 s for 780 members, 22 s for 3,150),
  against 0.06 ms per steel member; it runs on one core.
- **Model build:** 5.2 s for frame-100k against 47 ms for frame-10k (110 times). Adding a joint
  or frame scans every existing name for the next free number (`Arena::next_numeric_name`), so
  building or importing a model through the API is quadratic. Easy to fix (keep a counter).
- Model check, preparation, and `.ksm` save and load (55 MB) stay well under a second.

`tall-500k` was not run: from the numbers above its skyline would hold about 1.2 billion
entries (about 9 GB, a process peak of about 15 GB) and each factorisation would take about
18 minutes, over the limits set for this suite (16 GB, a few minutes).

## Performance report (U6)

`keystone_session::profile::profile_summary(&Model, &Timings) -> serde_json::Value` (re-exported
as `keystone_bench::profile_summary`) produces the anonymised profile of the performance report:
counts (joints, frames by material, areas, diaphragms, sections, patterns, cases by type,
combinations, loads, options), analysis size (equations, profile, equation solver and factor size,
frame elements, modes), time
per stage, peak memory and the platform (OS, architecture, cores). It never contains names,
coordinates, section sizes or load values, so a user can send it without sharing the model;
tests in this crate and in `keystone-session` check that no model names appear in it.

`Timings`, `Stage`, `peak_rss_bytes` and `profile_summary` live in `keystone-session`'s `profile`
module; the suite re-uses them, so its records and the app's report have the same fields.

In the desktop app, **Tools > Performance report…** shows the summary of the open model, filled
by `Session::performance_report()` from the last analysis (stage `analysis`, the solver's own
time, with equations, profile, equation solver and factor size, frame elements, modes, P-Delta iterations and the number of
warnings) and the design runs still valid (`design_steel`, `design_concrete`, members designed),
plus the process's peak memory so far. The window can copy the JSON or save it to a file; nothing
is sent automatically. Once the solver exposes its stages separately (see above), the session's
jobs can fill the same stage names as the suite.
