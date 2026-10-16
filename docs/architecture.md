# Keystone architecture and restructure plan

Keystone will grow from about 70k lines today to several hundred thousand: more analysis types, many design codes, loads by code, reports, an iPad app and a Python API. This document fixes the structure that growth goes into, the rules that keep it healthy, and the steps that move today's code there.

Status (2026-10-16): plan agreed; restructure under way after Phase 7. Done: step 1 (keystone-design by material and code), step 2 (keystone-solver), step 3 (keystone-core by concept; keystone-loads with combinations and notional loads; keystone-library skeleton) and step 4 (keystone-io). Old module paths are kept as compat re-exports marked `restructure compat` until the app imports are updated.

## 1. Rules

1. **The engine never knows about a screen.** Crates below the line in the dependency graph (section 3) never depend on egui, wgpu, SwiftUI or any UI type. This is what let the iPad build use the engine unchanged.
2. **Dependencies point one way: downwards.** A crate may use crates below it, never above or beside it unless the graph shows it. No cycles, no "just this once".
3. **One concept, one home.** A design code lives in one folder; a load code lives in one folder; a dialog lives in one file. If you can't say where something belongs, the structure is missing a box: add it here first.
4. **Every design or load code has the same skeleton** (section 5), so adding SBC, ECP, CSA or IS is filling in a known template, not inventing a layout.
5. **Code data are data.** Coefficients, tables, maps and section dimensions live in data tables (Rust tables or files under `data/`) with their source and licence noted, not scattered through formulas.
6. **Files stay readable.** Aim for under about 800 lines per file; split before 1,500. Large files make parallel work conflict and reviews slow.
7. **Public API through `lib.rs`.** Callers import from the crate root (`keystone_design::steel::aisc360::check_frame`), so internal moves don't ripple through the code base.
8. **Behaviour is pinned by tests.** Hand-calculation tests next to each code, benchmark models in `verification/`, file-format fixtures in `keystone-io`, and screenshot tests for the app. A restructure must leave all of them unchanged.
9. **Files on disk are versioned.** Every `.ksm` change keeps old files loading, through explicit, tested migrations.
10. **One way to change a model.** Every edit, whether from the desktop, iPad, CLI or Python, goes through the session's command layer, so undo, validation and dirty-tracking behave the same everywhere.

## 2. Target layout

```
Keystone/
  Cargo.toml                 workspace
  crates/
    keystone-core/           model data, units, ids, editing operations, model check
    keystone-library/        (new) built-in section and material libraries (data + loaders)
    keystone-loads/          (new) load generators by code: combinations, notional, seismic, wind, snow
    keystone-solver/         elements, assembly, equation solvers, analysis types, results
    keystone-design/         member design by material and code, traces, optimisation
    keystone-io/             .ksm format + migrations, tables, import/export
    keystone-session/        (new) model + undo history + results + design state + commands
    keystone-render/         (new) wgpu scene, meshes, picking, colours (shared by desktop and iPad)
    keystone-report/         (Phase 9) report model and PDF/Word export
    keystone-app/            desktop UI (egui) only
    keystone-cli/            command line
    keystone-ffi/            Swift bindings (UniFFI) for the iPad app
    keystone-python/         (Phase 9) Python API (pyo3)
  apps/
    ipad/                    Xcode project, SwiftUI app
  data/                      section tables, material tables, code tables (with SOURCES.md)
  verification/              benchmark models + expected results + runner
  docs/
    architecture.md          this file
    roadmap.md
    research/                SAP2000 and RFEM 6 inventories
    design/                  graphics and layout notes
    decisions/               short decision records (why X, not Y)
  xtask/                     (new) developer tasks: bless fixtures, build iPad engine, verification report
```

### 2.1 keystone-core

```
src/
  lib.rs
  ids.rs, pvec.rs, units.rs
  model/        mod.rs (Model), joint.rs, frame.rs, area.rs, grid.rs, options.rs
  properties/   material.rs, section/ (shapes, properties, outline), shell.rs
  loads/        patterns.rs, joint.rs, frame.rs, area.rs, cases.rs, combos.rs,
                spectrum.rs, time_function.rs
  groups/       member_set.rs (later groups.rs, selections.rs)
  edit/         move.rs, replicate.rs, divide.rs, merge.rs, extrude.rs, join.rs, delete.rs, mesh.rs
  check/        mod.rs (Issue, Severity, QuickFix), geometry.rs, connectivity.rs,
                mesh_quality.rs, definitions.rs
  templates/    one file per template
```
`combo_gen.rs` and `notional.rs` move to `keystone-loads` (they apply codes, not model structure).

### 2.2 keystone-loads (new)

```
src/
  lib.rs
  combinations/ en1990.rs, asce7.rs, (later sbc301.rs, ecp201.rs), common.rs
  notional.rs
  seismic/      common.rs (storeys, mass, periods, accidental torsion)
                asce7/, en1998/, (later sbc301/, ecp201/)
  wind/         common.rs, asce7/, en1991_1_4/, …
  snow/         asce7/, en1991_1_3/, …
  area_to_frame.rs   one-way, two-way, tributary distribution
```

### 2.3 keystone-solver

```
src/
  lib.rs, error.rs
  elements/     frame.rs, shell/ (membrane.rs, plate.rs, mod.rs)   later link.rs, solid.rs, cable.rs
  assembly/     dofmap.rs (incl. diaphragms, later constraints), assemble.rs
  linalg/       skyline.rs, ordering.rs        later sparse.rs (supernodal), eigen.rs
  analysis/     linear_static.rs, pdelta.rs, direct_analysis.rs, modal.rs, spectrum.rs,
                time_history/ (modal.rs, direct.rs), frame_mesh.rs, combos.rs
                later buckling.rs, nonlinear/, staged.rs, moving_load.rs
  results/      static.rs, modal.rs, envelopes.rs, recovery.rs
```

### 2.4 keystone-design

```
src/
  lib.rs
  common/       trace.rs, settings.rs (DesignSettings), member_rows.rs, member_sets.rs,
                dispatch.rs, optimize.rs, serviceability/ (deflection.rs, drift.rs, settings.rs)
  steel/
    section.rs  shared section geometry for steel checks
    aisc360/    params.rs, classify.rs, tension.rs, compression.rs, flexure.rs, shear.rs,
                interaction.rs, angles.rs (single/double angles, tees), check.rs, trace.rs
    en1993/     params.rs, classify.rs, effective.rs, resistance.rs, buckling.rs, check.rs, sheet.rs
  concrete/
    section.rs  shared strain-compatibility column section (SectionLaw)
    aci318/     params.rs, beam.rs, column.rs, interaction.rs, check.rs, trace.rs
    en1992/     params.rs, beam.rs, column.rs, section.rs, check.rs, trace.rs
```
`strength.rs` (3,280 lines) splits into tension / compression / flexure / shear. `ec3/sheet.rs` (3,072 lines) splits per check family. Tests move to `tests/steel_aisc360_*.rs`, `tests/concrete_en1992_*.rs` and so on.

### 2.5 keystone-io

```
src/
  lib.rs
  format/       ksm.rs (read/write), version.rs, migrations/ (v1_legacy.rs, …)
  tables/       results.rs, design.rs, input.rs
  import/       sections_csv.rs   later dxf.rs, ifc.rs, s2k.rs
  export/       csv.rs, json.rs   later xlsx.rs
```

### 2.6 keystone-session (new)

What the desktop app's `State` holds today that is not UI, so the desktop, iPad, CLI and Python all share it:
- the model and its path / dirty flag;
- undo history (structurally shared snapshots, descriptions, limit);
- analysis results and the background analysis job;
- design state: saved settings live in the model; the session holds the runs, results and serviceability results;
- selection (as object ids, since every front end selects);
- **commands:** every model-changing action as a function `fn(&mut Session, args) -> Result<Description>`, recorded in history. The desktop menu, iPad buttons, CLI and Python call these.

The desktop keeps camera, tools, windows, views, snaps and display options (pure UI state).

### 2.7 keystone-render (new)

Today `crates/keystone-app/src/render/` uses `eframe::egui_wgpu` types plus app types (`Selection`, `ColorMode`, `Visibility`, `Camera`). Target: depends on `wgpu`, `glam` and keystone-core/solver/design only. It takes a plain `SceneInput` (model, results, colours per object, visibility mask, clip planes, camera matrices) and draws into any wgpu texture. Desktop wraps it in an egui paint callback; the iPad draws it into a `CAMetalLayer`.

### 2.8 keystone-app (desktop UI only)

```
src/
  app.rs, lib.rs, main.rs
  layout/       commands.rs, menus.rs, toolbars.rs, icons.rs, status_bar.rs, windows.rs, info_popup.rs
  viewport/     mod.rs, camera.rs, input.rs, overlays.rs, labels.rs
  panels/       navigator/ (data.rs, display.rs, views.rs, results.rs), properties.rs, inspector.rs
  dialogs/      one file per dialog: grid.rs, materials.rs, frame_sections.rs, shell_sections.rs,
                load_patterns.rs, load_cases.rs, combinations.rs, spectra.rs, time_functions.rs,
                analysis_options.rs, …
  tables/       editor.rs, parse.rs, paste.rs, schema/ (one file per table family)
  drawing/      snaps.rs, work_plane.rs, guides.rs, expr.rs, ui.rs
  design/       (today design_ui/) display.rs, props.rs, sheet.rs, windows.rs, service.rs, interaction.rs
  views/        saved views, clipping, partial views
  widgets.rs, util.rs
```

## 3. Dependencies

Each crate may depend only on the crates listed for it.

| Crate | May depend on | UI types allowed |
|---|---|---|
| keystone-core | (external: serde, imbl) | no |
| keystone-library | core | no |
| keystone-solver | core | no |
| keystone-loads | core, library, solver (e.g. periods for seismic loads) | no |
| keystone-design | core, library, solver, loads | no |
| keystone-io | core, library, solver, loads, design | no |
| keystone-report | core, solver, design, io | no |
| keystone-session | core, library, solver, loads, design, io, report | no |
| keystone-render | core, solver, design (+ wgpu, glam) | wgpu only, no egui or SwiftUI |
| keystone-app | session, render and everything below (+ eframe/egui) | yes |
| keystone-cli | session and everything below | no |
| keystone-ffi | session and everything below (+ uniffi) | no |
| keystone-python | session and everything below (+ pyo3) | no |

Everything up to keystone-session is "the engine": it builds for Mac, Windows, Linux, iPad and later WebAssembly without changes.

## 4. How the restructure is done

**Rule: nothing changes behaviour.** Files move, modules get split and imports get updated. No formulas, defaults or UI behaviour change in the same commits.

**Proof that nothing changed:**
- Same test count before and after (`cargo test --workspace -- --list` saved before step 1), all passing.
- `format_v1.ksm` and the legacy fixture unchanged (no re-blessing allowed during the restructure).
- `keystone run --json` and `keystone design --json` on the three `verification/` models give byte-identical output before and after.
- CI screenshots compared pixel by pixel with the last run before the restructure (a small compare script in `xtask`).

**Steps** (each one or more commits; CI green after each):

| Step | Work | Who | Depends on |
|---|---|---|---|
| 0 | Baseline: save test list, CLI outputs, screenshot set; add `xtask` with the compare commands | lead | Phase 7 merged |
| 1 | **keystone-design** into `common/`, `steel/aisc360`, `steel/en1993`, `concrete/aci318`, `concrete/en1992`; split `strength.rs` and `ec3/sheet.rs`; rename tests | agent A | 0 |
| 2 | **keystone-solver** into `elements/`, `assembly/`, `linalg/`, `analysis/`, `results/` | agent A | 1 |
| 3 | **keystone-core** into `model/`, `properties/`, `loads/`, `edit/`, `check/`, `templates/`; create **keystone-loads** with `combinations/` and `notional.rs` moved in | agent A | 2 |
| 4 | **keystone-io** into `format/` (with explicit migrations), `tables/`, `import/`, `export/` | agent A | 3 |
| 5 | **keystone-app** big files split: `dialogs/`, `tables/schema/`, `panels/navigator/`, `viewport/`, `design/` | agent B (parallel with 1–4; app imports fixed after A's steps) | 0 |
| 6 | **keystone-render** extracted from the app behind `SceneInput` | agent B | 5 |
| 7 | **keystone-session** extracted from `State`; desktop, CLI and ffi switched to it | one agent | 4, 6 |
| 8 | `data/`, `verification/` runner (`xtask verify`), `docs/decisions/` with the first records; README and roadmap updated | lead | 7 |
| 9 | CI: per-crate caching, the iOS engine build check (macOS, main and manual only), screenshot compare | lead | 8 |

Steps 1–4 run sequentially in one worktree, because each updates imports in the crates above. Step 5 runs in parallel because it only touches app files. Step 7 is the riskiest (it changes how the app holds state), so it comes last, alone.

**Estimated effort:** steps 0–6 about one day of agent work; step 7 about one day; steps 8–9 half a day.

## 5. Templates for adding a code

**Design code** (`keystone-design/src/<material>/<code>/`):
- `params.rs`: nationally determined parameters / φ factors with defaults, all overridable, serialisable.
- `classify.rs` or `section.rs`: section classification / properties used by the code.
- one file per check family (`tension.rs`, `compression.rs`, `flexure.rs`, `shear.rs`, `interaction.rs`, …).
- `check.rs`: member check driver (stations, combinations, governing point).
- `trace.rs`: calculation trace with clause references.
- `tests/<material>_<code>_*.rs`: hand calculations with the working in comments; one end-to-end test on a `verification/` model.
- registration in `common/dispatch.rs` and `common/settings.rs`; nothing else changes.

**Load code** (`keystone-loads/src/<kind>/<code>/`):
- `params.rs` (site and building parameters), `tables.rs` (coefficients with sources), `generate.rs` (patterns and loads), `trace.rs` (how each value was obtained), tests against worked examples.

**Element** (`keystone-solver/src/elements/<name>.rs`): stiffness, mass, geometric stiffness, load vectors and recovery, plus benchmark tests in `tests/` (patch tests, closed-form or published benchmarks).

## 6. Decisions recorded

- **One repository** for engine, desktop, CLI and iPad: atomic changes, one CI, no version drift (2026-10-16).
- **Rust engine shared with the iPad app**, SwiftUI for the iPad UI, UniFFI bindings: results identical across platforms (proved by the iPad test, 2026-10-16).
- **The `.ksm` format stays JSON** with an explicit version and migrations; a table-based text format comes in Phase 9 alongside it.
