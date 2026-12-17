# Keystone

Keystone is a structural analysis program for civil and structural engineers, written in Rust.
Its scope is the class of general-purpose finite-element programs used for buildings, bridges,
towers and industrial structures. It is an independent implementation, not affiliated with any
commercial product.

![A seven-storey mixed steel and concrete building in Keystone, members coloured by design ratio (AISC 360-16 and ACI 318-19)](docs/images/design-ratios.png)

| | |
|---|---|
| ![Slab bending moment contours in 3D and plan](docs/images/slab-contours.png)<br>Shell results: M11 contours in 3D and plan | ![Check sheet of a steel beam with the calculation trace](docs/images/check-sheet.png)<br>Check sheet with the full calculation trace |
| ![Member diagrams window with values along a beam](docs/images/member-diagrams.png)<br>Member diagrams with values under the pointer | ![Report editor with chapter tree and page preview](docs/images/report.png)<br>Report editor with live preview, PDF and Word export |
| ![EN 1991-1-4 wind load generator with storey forces](docs/images/wind-loads.png)<br>Wind loads by EN 1991-1-4 or ASCE 7-22, storey by storey | ![Grid systems window with spacing pattern and plan preview](docs/images/grid-systems.png)<br>Grid systems from spacing patterns |

<sub>These screenshots come from the off-screen UI tests in `crates/keystone-app/tests`.</sub>

## What Keystone does today

| Area | Capability |
|---|---|
| Modelling | 3D joints and frame members, curved and tapered members, grid systems with a grid table (spacing patterns such as `3*6, 7.5`, rotated and cylindrical grids), floors, plan and elevation views, drawing tools, DXF background layers with tracing, templates (beam, 2D frame, truss, 3D building, slab building) |
| Materials | Steel, concrete, aluminum and custom isotropic materials |
| Sections | I/W, channel, tee, angle, tube, pipe, rectangle, circle and general sections, with computed A, J, I, As, S and Z; section tables; a Section Designer for any polygon shape (torsion and warping by finite elements); property modifiers |
| Members | Euler-Bernoulli or Timoshenko 3D beam-columns, end releases (static condensation), rigid end offsets, local-axis rotation |
| Shells | 4-node flat shell (incompatible-mode membrane + MITC4 plate); shell, membrane and plate sections; area loads (pressure, gravity, temperature); area division that keeps edge beams whole (the analysis connects them to the new joints) |
| Diaphragms | Rigid floor diaphragms: joints of a floor move together in plane (two translations and a rotation about Z) |
| Supports | Restraints, grounded springs, support settlement, additional joint masses |
| Loads | Joint forces and moments; uniform, trapezoidal and point member loads in local or global directions; gravity; self-weight; temperature; floor and free surface loads; generators for wind and snow (EN 1991, ASCE 7-22), equivalent static seismic forces and earth and water pressure (EN 1997-1); live load reduction and pattern live loads |
| Analysis | Linear static; P-Delta (iterated geometric stiffness, used by the cases that opt in); modal analysis (subspace iteration) with periods and mass participation |
| Seismic | Response spectrum analysis: user-defined, ASCE 7 and EN 1998-1 (elastic or design, ground types A–E, types 1/2) spectra; CQC, SRSS or absolute modal combination; SRSS, absolute or 100%+30% directional combination |
| Time history | Linear time history by modal superposition (exact integration of each mode for loads linear within a step) or direct integration (Newmark / HHT-alpha with Rayleigh damping); ground accelerations in X, Y, Z and time-varying load patterns; time functions (sine, ramp, points, equally spaced tables) with accelerogram import from text files; envelopes of every result, joint displacement and base reaction histories, and a time history plot |
| Combinations | Linear add, envelope, absolute add and SRSS, nestable; a combination wizard for EN 1990 and ASCE 7-22 (strength, allowable stress, serviceability, seismic and accidental situations) |
| Design | AISC 360-16 and AISC 360-22 (LRFD/ASD) and EN 1993-1-1 steel checks, ACI 318-19 and EN 1992-1-1 concrete beams (required steel or utilisation of given bars) and columns, each with a full calculation trace (formula, substituted values, clause); steel optimisation from auto-select section lists; member deflection and storey drift checks. In the app: preferences and overwrites saved with the model, members coloured by ratio, a design results table and a check sheet per member |
| Workbench | SAP-familiar menus and tiled windows, plus a Home page with recent models, command search (Ctrl+K), a navigator, docked table editor (editable, with spreadsheet paste), properties panel, model check with one-click fixes, snaps, work planes, guide lines, dimensions and a measure tool, formulas in input fields, saved views, clipping planes and undo history |
| Results | Deformed shapes, mode animation, P/V2/V3/T/M2/M3 diagrams, reactions, values under the pointer and pinned probes, a member diagram window, colour-blind-safe palettes, tables, and CSV/JSON export |
| Tables | Every input table exports to Excel (.xlsx) or CSV, with saved table sets and filters, and imports back from Excel or CSV with a preview of the changes (one undo step) |
| Reports | Project information and a report editor with a chapter tree and live preview; PDF and Word (.docx) export; a calculation package with code compliance (clause, inputs, result and code edition), check sheets and result diagrams |
| Units | Everything is stored in SI and shown in any of 10 unit systems (kN-m, N-mm, kip-in, kip-ft, …) |

## Build and run

```sh
# Desktop application
cargo run --release -p keystone-app -- verification/portal.ksm

# Command line
cargo run --release -p keystone-cli -- new building model.ksm
cargo run --release -p keystone-cli -- run model.ksm --units "kN,m,C" --json
cargo run --release -p keystone-cli -- check model.ksm
```

### Desktop app controls

- **Navigate:** the mouse wheel zooms, middle-drag pans and right-drag rotates (in 3D view).
- **Select:** click an object, or drag a box. Dragging left→right selects objects fully inside the box; dragging right→left also selects objects the box crosses.
- **Shortcuts:**
  - `S` select tool, `F` draw frames, `J` add joints
  - `Esc` cancels the current action, `Del` deletes the selection
  - `F5` runs the analysis
  - `PgUp`/`PgDn` step between grid planes
  - `Cmd/Ctrl` + `Z`, `S`, `O`, `N` for undo, save, open and new
- **Assigning properties and loads:** the right-hand panel acts on the current selection. After an analysis, the same panel switches between deformed shape, force diagrams, reactions and mode shapes.

## Architecture

```
crates/
  keystone-core    model data: model/ (joints, frames, areas, grids, options), properties/, loads/ (patterns, cases,
                   combinations, spectra, time functions), groups/ (member sets), edit/ (editing operations), check/
                   (model check), templates/, units
  keystone-library built-in section and material libraries (data and loaders)
  keystone-loads   load generators by code: combinations (EN 1990, ASCE 7), wind, snow, seismic, earth pressure,
                   live load reduction, pattern live loads, notional loads
  keystone-solver  frame and shell elements, sparse supernodal LDLᵀ (faer, AMD ordering) with the skyline solver as
                   the reference, P-Delta, modal, response spectrum, time history, combinations
  keystone-design  member design by material and code: steel/ (section, aisc360/, en1993/), concrete/ (section,
                   diagram, aci318/, en1992/), common/ (traces, settings, dispatch, member sets, optimisation, serviceability)
  keystone-io      .ksm model files (JSON, SI units), input and result tables, Excel/CSV export and import
  keystone-session editing session: model, undo history, analysis and design state (shared by app, CLI and iPad)
  keystone-report  reports: layout and PDF and Word (.docx) export
  keystone-render  wgpu 3D view: scene, meshes, picking and colours (shared by desktop and iPad)
  keystone-cli     headless `keystone` command
  keystone-app     egui/wgpu desktop application
  keystone-ffi     engine bindings for Swift (iPad) via UniFFI
  keystone-bench   benchmark suite: generated models, time per stage and peak memory
```

### Conventions

- **Local axes:** local 1 runs from joint i to joint j. Local 2 lies in the vertical plane and points upward; for vertical members it points along +X. Local 3 = 1 × 2.
- **Section forces:** P is positive in tension. V2, V3, T, M2 and M3 act on the positive face of the cut in the positive local directions, so a simply supported beam under gravity has positive M3.
- **Releases:** a release removes that end force by condensing it out of the element stiffness. Rigid end zones are treated as kinematic offsets.

## Verification

The `crates/keystone-solver/tests/verification.rs` suite compares results with closed-form solutions:

- Cantilever with shear deformation
- Fixed-fixed beam
- Beam made simply supported by releases
- Point load on a span
- Statically determinate truss
- Portal frame sway
- Torsion of a cantilever
- Restrained thermal expansion
- Support settlement
- Spring support
- Rigid end offsets
- Cantilever and simply supported beam frequencies against Euler-Bernoulli theory
- Mass participation summing to 100%
- P-Delta against the exact second-order cantilever solution, plus detection of buckling
- Response spectrum: exact single-mass response, a two-mass column against hand CQC/SRSS, directional combinations, and combinations with D ± E
- Linear time history (`crates/keystone-solver/tests/time_history.rs`):
  - Suddenly applied load: peak 2F/k undamped and the closed-form damped peak (modal and direct)
  - Harmonic base acceleration at and away from resonance against the steady-state amplification
  - Free vibration after a pulse at the natural period
  - Modal superposition against Newmark and HHT-alpha direct integration on a two-storey frame
  - A ground-motion envelope against the response spectrum of the same record
  - Time history envelopes in combinations, and a slowly applied member load reaching the static solution
- Global equilibrium and load combinations on a 3D frame
- Shells (`crates/keystone-solver/tests/shells.rs`):
  - Simply supported and clamped square plates under uniform load against Timoshenko's tables
  - Membrane cantilever against beam theory
  - Scordelis–Lo barrel roof
  - Thermal expansion of a membrane
  - Rigid diaphragm kinematics and modes
  - A divided slab on edge beams
- Design (`crates/keystone-design/tests/`): AISC 360, EN 1993-1-1 and ACI 318 strengths and interaction checks against hand calculations, calculation traces, optimisation and end-to-end checks of analysed models
- Benchmark models (`verification/`): every model is analysed and designed on each test run and its key results (displacements, base reactions, periods, design ratios) compared with `verification/expected/` to a relative 1e-9; see [`verification/README.md`](verification/README.md) for how to add a model

```sh
cargo test --workspace

# Off-screen UI tests that render with the GPU and save screenshots
# (CI runs these on macOS and uploads the screenshots as an artifact)
KEYSTONE_UI_SHOTS=./shots cargo test -p keystone-app -- --ignored --test-threads=1
```

## Roadmap

See [`docs/roadmap.md`](docs/roadmap.md) for the phase plan (Phases 6–8 are done; Phase 9, results, reporting and file exchange, is in progress) and [`docs/research/`](docs/research/) for the feature inventories it is based on.

## License

Keystone is free software under the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`).
