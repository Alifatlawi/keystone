# Keystone roadmap — SAP2000-class analysis with RFEM-class usability

Goal: the analysis depth and trustworthiness engineers expect from SAP2000, combined with the modelling, design and reporting experience engineers praise in Dlubal RFEM 6. Everything is an independent implementation: original code, wording, icons and visuals; we adopt *workflow ideas*, never another product's text, art or branding.

Research basis (2026-10-16): public CSI product pages (features, compare-levels matrix, design-codes list, release notes up to v27.1), public Dlubal pages (FAQ, customer reviews, videos), and engineering background knowledge. Items not confirmed by a fetched source are treated as leads, not facts. The best primary source is practising engineers — e.g. ask experienced users for their top five pain points and delights in each program and re-rank this list.

## What Keystone has today

| Area | Status |
|---|---|
| Elements | 3D frame (Timoshenko, releases, rigid offsets), 4-node shell (membrane + MITC4 plate, triangles), joint springs, rigid floor diaphragms |
| Analysis | Linear static, P-Delta, modal (subspace), response spectrum (CQC/SRSS/ABS, SRSS/ABS/100-30), linear time history (exact modal + Newmark/HHT), combinations (linear, envelope, abs, SRSS, nested) |
| Loads | Joint, frame (uniform/trapezoid/point/temperature), area (pressure/gravity/temperature), self-weight, support settlement, spectrum functions (ASCE 7, EC8, user), time functions |
| Modelling | Grids, plan/elevation/3D views, draw joints/frames/areas, area division with edge-frame splitting, move/replicate (linear, radial, mirror)/divide/merge/extrude engine, CSV section import |
| Design engines | AISC 360-16 steel (LRFD/ASD), ACI 318-19 concrete beams and columns (biaxial P–M), EN 1993-1-1 (in progress) — engines only, no UI yet |
| Graphics | GPU solid view (real section shapes, slabs with thickness, depth, lighting, picking), wireframe mode, contours with legend, deformed/mode animation |
| UI | Familiar workbench in progress: tiled windows, full menu set, original icon toolbars, black viewport, status bar, right-click info, fly-through |
| Verification | ~175 automated tests against closed-form solutions and benchmarks (Timoshenko plates, Scordelis–Lo roof, exact SDOF dynamics, hand design calculations) |

## Key findings

- **SAP2000's tiers gate analysis, not design.** Basic (≤1500 nodes) has static, P-Delta, modal, response spectrum, all design modules, tables, reports and API. Plus adds solids, moving loads, linear modal time history, buckling, PSD/steady-state, single-stage construction. Advanced adds every nonlinear capability (hinges, pushover, nonlinear links, catenary cables, layered shells, FNA, direct integration, large displacement). Ultimate adds wave loads, multi-stage construction and creep/shrinkage.
- **The table database is SAP2000's backbone.** All input and output as editable tables with Excel round-trip and a text model format built on the same tables — more important than the number of CAD formats.
- **Design is wide on codes, narrow on element types.** About 60 code editions (US, Canada, Eurocode, UK, Australia/NZ, China, India, Korea, Russia, Turkey, Mexico, Italy, Vietnam…) but no connection, slab-reinforcement layout or foundation design. **Saudi SBC and Egyptian ECP are not in CSI's list** — an opportunity for Keystone.
- **RFEM 6's strengths are usability.** One object-tree navigator, a docked table editor synchronised with 3D selection, a properties panel instead of modal dialogs, lines-then-surfaces topology with automatic intersections, formulas in input fields, design assigned inside the model tree with utilisation colouring and detailed check printouts, and a live report editor.
- **Keep from SAP2000:** analysis depth, the clean pattern → case → combination model, rich links/supports, bridge tooling, open API + database tables, and above all predictable, deterministic behaviour with clear messages.

## Phases

Each phase ends with merged, verified work: automated tests against hand calculations or published benchmarks, screenshot review of every new screen, clippy clean.

### Phase 6 — Workbench v2 (RFEM-style usability on the familiar layout) — done
Delivered: navigator, docked table editor with Excel paste, properties panel, model check, drawing aids (snaps, work planes, guide lines, formulas/parameters), saved views/clipping/partial views, scalable undo with history, whole beams with analysis-time frame meshing. Still open: dock layout persistence and extra OS windows; saving saved views in the model file.

- Object-tree navigator (Data / Display / Views / Results) with per-node actions.
- Docked table editor per object class, selection-synchronised in both directions, editable with undo, Excel copy/paste, "selection only" filter — doubling as SAP-style interactive database tables.
- Properties panel for the current selection (multi-edit with "varies").
- Model check with a clickable issue list (duplicates, unconnected objects, missing supports, mesh quality).
- Work planes, guide lines, richer snapping; numeric fields accepting formulas and named parameters; command bar.
- Saved view presets, clipping planes and partial views (per storey / selection).
- Scalable undo/redo using structurally shared model snapshots (O(1) clone; ~6 µs per edit on a 51k-frame model) with a visible, clickable history.
- Dock layout persistence and extra OS windows for multi-monitor work.

### Phase 7 — Design in the app
- Design objects assigned in the model tree (members and member sets), per-code configurations, preferences and per-member overwrites.
- Combination wizard (EN 1990 design situations, ASCE 7 strength/service) generating reviewable combinations.
- Steel (AISC 360, EN 1993) and concrete (ACI 318, then EN 1992) checks in the UI; utilisation colouring on the solid view; result tables.
- Detailed check sheets: the engines return a structured trace (formula, substituted values, clause reference) shown per member and reused in reports.
- Auto-select section lists and optimisation; deflection and drift checks; Direct Analysis Method support.

### Phase 8 — Loads and modelling depth
- Automatic seismic and wind loads: ASCE 7, EN 1998 / EN 1991-1-4, Saudi SBC, Egyptian ECP (pluggable code tables).
- Area-to-frame load distribution (one-way / two-way), temperature gradients, strain loads.
- Analysis-time meshing (by size, by grid, around openings), edge constraints between mismatched meshes, lines-then-surfaces topology with automatic intersections.
- Constraints: body, equal, local, weld, plate; groups; section cuts (story shears, wall forces).
- Multiple coordinate systems (Cartesian, cylindrical), Section Designer (arbitrary sections, moment–curvature, PMM), non-prismatic members, insertion points.
- DXF/IFC background layers for tracing; parametric blocks.

### Phase 9 — Reporting and interoperability
- Live report editor (structure tree, tables and views that refresh with the model), export to PDF and Word.
- Full table database export / Excel round-trip; a documented text model format.
- DXF/DWG and IFC import/export; links to common BIM tools later.
- Python API driving the same command layer as the UI; plugins.

### Phase 10 — Nonlinear analysis (SAP2000 "Advanced" tier)
- Linear buckling and Ritz vectors; missing-mass correction and more modal combination rules for response spectrum.
- Nonlinear static (load/displacement control, large displacement), frame hinges (ASCE 41 / user, fiber PMM), pushover with capacity curves.
- Link elements: gap, hook, multilinear elastic/plastic, viscous/viscoelastic dampers, rubber and friction isolators.
- Fast nonlinear analysis (FNA) and nonlinear direct-integration time history; layered nonlinear shells.

### Phase 11 — Construction and special structures ("Plus"/"Ultimate" tiers)
- Solid elements; catenary cables; tendons with losses.
- Moving loads: lanes, vehicles (AASHTO, EN 1991-2), influence lines/surfaces.
- Staged construction with time-dependent creep, shrinkage and aging.
- Steady-state and power-spectral-density analysis; wave/current/buoyancy loads.

### Phase 12 — Regional and additional design codes
- Saudi SBC (loading, concrete, steel), Egyptian ECP, Eurocode national annexes, Canadian CSA, Indian IS, British BS, Australian AS.
- Cold-formed steel and aluminium design; concrete shell reinforcement design.

### Phase 13 — Production hardening
- Performance: 100k+ elements (sparse supernodal/multifrontal solver, parallel assembly, GPU wire mode), memory.
- Published verification manual (classic textbook problems, NAFEMS-style benchmarks, cross-checks), user documentation, installers for Windows/macOS/Linux, update channel.

**Count:** eight phases (6–13) after the current workbench. After phases 6–8 Keystone should cover most everyday building work (frames, slabs, seismic, steel and concrete design). Full SAP2000 Ultimate breadth needs all eight, and the design-code list keeps growing after that. The limiting factor is verification effort, not coding speed.
