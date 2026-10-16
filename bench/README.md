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
| `tall-500k` | the `slab-100k` floor plate, 70 storeys (`--large` only) | 504,420 |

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
| `design` | steel (AISC 360-16) or concrete (ACI 318-19) design over every combination | `check_steel_model` / `design_concrete_model` |
| `save`, `load` | `.ksm` write and read | `keystone_io::save_model` / `load_model` |
| `peak MB` | peak resident memory of the model's process | `getrusage` max RSS (n/a on Windows) |

The one-case analysis costs one more factorisation, so it runs by default only for models up
to 30k equations (`--split` forces it, `--no-split` skips it). Without it the table shows
`(…)` in `asm+fact`: assembly, factorisation and every static solve together, which for large
models is almost all factorisation. `profile` is the number of stored skyline entries and
`sky MB` their memory (8 bytes each).

The JSON records add `peak_rss_after_mb` (the process peak after each stage: the stage that
raises it is the one that needed the memory), counts, `frame_elements`, `mean_column_height`
of the skyline, members designed and the `.ksm` size.

**Stages the solver could expose later** (would replace the differences with exact times, and
also make the eigen time exact): preparation (`Prepared::new`), stiffness assembly, equation
ordering, factorisation, one solve, stress recovery per case, combination evaluation, mass
assembly and the eigen iteration. A small `analyze_with_profile(model, &mut dyn FnMut(stage,
elapsed))` hook in `keystone-solver` would be enough; P2 (sparse solver) is the natural time to
add it, since it introduces separate symbolic and numeric factorisation steps anyway.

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

`tall-500k` is behind `--large`. With the current skyline solver its profile is about five
times that of `slab-100k` (same floor plate, five times the height), so its matrix needs
roughly five times the memory and each factorisation roughly five times as long (see the
baseline below). It is meant for the sparse solver (P2), not for the skyline.

## Performance report (U6)

`keystone_bench::profile_summary(&Model, &Timings) -> serde_json::Value` produces the
anonymised profile behind the planned "performance report": counts (joints, frames by
material, areas, diaphragms, sections, patterns, cases by type, combinations, loads, options),
analysis size (equations, profile, frame elements, modes), time per stage, peak memory and the
platform (OS, architecture, cores). It never contains names, coordinates, section sizes or load
values, so a user can send it without sharing the model; a test checks that no model names
appear in it.

How the app can export it later:
1. Move `Timings` and `profile_summary` into `keystone-session` (or a small module the session
   uses) once the restructure creates it; the bench crate then re-uses them.
2. The session's analysis and design jobs fill a `Timings` as they run (the same stage names),
   from the solver's stage hook described above once it exists.
3. A "Help > Performance report…" command writes the JSON (with the program version) to a file
   the user chooses, shows it before saving, and offers to copy it; nothing is sent
   automatically.
