# Keystone roadmap: SAP2000-class analysis with RFEM-class usability

Goal: the analysis depth and trustworthiness engineers expect from SAP2000, combined with the modelling, design and reporting experience engineers praise in Dlubal RFEM 6. Everything is an independent implementation: original code, wording, icons and visuals. We adopt *workflow ideas*, never another product's text, art or branding.

**Research basis (2026-10-16).** Two page-by-page inventories, kept in `docs/research/` and paraphrased in our own words with a source reference per item:
- [`sap2000-inventory.md`](research/sap2000-inventory.md): 633 pages of CSI's public SAP2000 help crawled (about 150 read in full), the 556-page Analysis Reference table of contents, and release notes v24.0–v27.1.
- [`rfem6-inventory.md`](research/rfem6-inventory.md): the Dlubal RFEM 6 online manuals and add-on manuals, plus the 2026 "What's New" posts.

- [`engineer-feedback.md`](research/engineer-feedback.md): what engineers praise and complain about in SAP2000, RFEM 6 and competitors, plus the Middle East market (thin evidence; confidence marked per finding).

Items marked unverified there are leads, not facts. The best primary source is still practising engineers: ask experienced users for their top five pain points and favourite features in each program, and re-rank this list.

Status below reflects branch `phase7` on 2026-10-16.

## What Keystone has today

| Area | Status |
|---|---|
| Elements | 3D frame (Euler-Bernoulli / Timoshenko, end releases, rigid end offsets), 4-node flat shell (incompatible-mode membrane + MITC4 plate, triangles as collapsed quads, drilling stiffness), grounded joint springs, joint masses, rigid floor diaphragms |
| Analysis | Linear static; P-Delta (iterated, used by opting-in cases; instability detected and reported); modal (subspace iteration); response spectrum (CQC/SRSS/ABS modal, SRSS/ABS/100-30 directional); linear time history (exact modal integration, or Newmark/HHT-α with Rayleigh damping); combinations (linear, envelope, absolute, SRSS, nested); active-DOF presets; mass source; frames meshed automatically at analysis time where other objects connect to them |
| Solver | Skyline LDLᵀ with reverse Cuthill-McKee ordering; element matrices computed in parallel (assembly is serial); mechanism and ill-conditioning warnings per joint and DOF |
| Loads | Joint forces; support settlement; frame loads (uniform, trapezoidal over part of the span, point, temperature) in local, global or gravity directions; area loads (uniform, temperature); self-weight; spectrum functions (user, ASCE 7, EN 1998-1); time functions with accelerogram import |
| Combinations | EN 1990 and ASCE 7-22 generators (combination wizard): design situations, ψ-factors by category, both signs of reversible actions, reviewable before adding |
| Modelling | Grids (Cartesian); templates (beam, portal, truss, 3D frame, slab building); draw joints, frames, areas; Move, Replicate (linear, radial, mirror), Divide, Join, Merge, Extrude, Remove unused joints; area division that keeps edge beams whole; section lists; CSV section import (no section library ships yet) |
| Model check | 15 issue kinds (coincident joints, duplicates, overlaps, crossings, unconnected objects, missing supports, unsupported parts, warped / distorted areas, poor aspect ratio, short frames, unused patterns, empty cases); one-click fixes as undoable edits |
| Design | AISC 360-16 (LRFD/ASD) for I-shapes, channels, HSS, bars, single and double angles and tees; EN 1993-1-1 steel; ACI 318-19 and EN 1992-1-1 rectangular beams (design or check of provided bars) and rectangular/circular columns (biaxial N–M); AISC Direct Analysis Method with notional loads; full calculation traces with formula, substituted values and clause; member sets designed as one member; iterative steel optimisation with an analysis-vs-design loop; member deflection and storey drift checks |
| Design in the app | Design menu with steel and concrete submenus; preferences, design combinations and per-member overwrites saved in the model file; checks run in the background; members coloured by ratio in solid and wireframe views; ratio labels and legend; design results table; check-sheet window per member with combination and station pickers; deflection and drift windows |
| Workbench | SAP-familiar menus (128 commands, 15 still marked Planned), original icon toolbars, up to four tiled windows, status bar with point command bar, right-click info window, fly-through |
| RFEM-style tools | Navigator (Data / Display / Views / Results), docked table editor (selection-synchronised, editable with undo, spreadsheet paste, filters), properties panel with multi-edit and "varies", model check view, snaps, work planes, guide lines, formulas and named parameters in numeric fields, saved views, clipping planes and section box, partial views, scalable undo with a clickable history |
| Graphics | GPU solid view (real section profiles, slabs with thickness, reverse-Z depth, MSAA, picking), wireframe, perspective, colour by section / material / type / design ratio, shell contours with legend, deformed shape and mode animation |
| Files | `.ksm` JSON (versioned, SI units, atomic save, format pinned by fixture tests); results to CSV / JSON |
| iPad | Engine compiled for iPad and called from a test SwiftUI app through UniFFI (`crates/keystone-ffi`, `apps/ipad/`); results identical to the Mac on all verification models |
| CLI | `keystone new / check / run / design` (full model check; design and serviceability tables as CSV/JSON) |
| Verification | 511 automated tests: closed-form and benchmark solver checks (Timoshenko plate tables, Scordelis–Lo roof, exact SDOF dynamics, direct analysis against the exact sway solution), hand-calculated AISC, EC3, ACI and EC2 examples, file format, CLI, and 47 GPU screenshot tests of the app. CI runs clippy and tests on Linux and Windows and the screenshot tests on macOS |

## Key findings from the research

- **The table database is SAP2000's backbone.** Every input and output is a table: interactive database editing, Excel and Access round-trip, a text model format built on the same tables, import logs. This matters more than the number of CAD formats.
- **SAP2000's breadth is in elements and analysis.** Plane, axisymmetric and solid elements; cables and tendons; 13 nonlinear link types; nine constraint types plus symmetry constraints; hinges (P-M-M, fiber); buckling, Ritz vectors, nonlinear static and staged construction, FNA, steady state, PSD and moving loads. The licence-tier split (which features are in Basic / Plus / Advanced / Ultimate) comes from an earlier reading of CSI's comparison page; the latest pass could not re-confirm the check marks.
- **SAP2000 also has small conveniences that engineers rely on:** Model Alive (re-analyses after every edit), Lock model after analysis, virtual work diagrams (which members contribute to a deflection), section cuts, developed elevations, quick draw of braces and secondary beams, batch runs of several models, video export, and an advanced report writer.
- **Design is wide on codes, narrow on element types.** Many code editions (US, Canada, Eurocode, Australia, Korea, Vietnam and more, with new editions every release), steel optimisation targets for drift and period, floor-vibration checks, but no connection or foundation design. Saudi SBC and Egyptian ECP were not in CSI's design-code list when we checked: an opportunity for Keystone.
- **RFEM 6's strengths are usability and design integration.** One navigator with status colours (red = invalid, blue = unused); rule-based object selections that double as visibilities, result filters and report filters; lines-then-surfaces topology with NURBS and automatic intersections; snow, wind and area-to-member load wizards; design situations and reusable design "types" (effective lengths, supports) assigned in the model; a live printout report whose images stay linked to the model; result smoothing, result sections and result diagrams with a locked pointer.
- **RFEM has whole add-ons SAP2000 lacks:** steel joints, concrete footings with punching, timber and CLT with fire, stability analysis that feeds effective lengths into design, construction stages and creep in the same model, imperfections as their own cases, structure modifications per case, CFD wind, geotechnical soil solids, parts lists with cost and CO₂.
- **What engineers complain about** (engineer-feedback research; evidence thin, see confidence labels): SAP2000's steep learning curve (most repeated), cost, messy Revit/BIM transfer with silent failures, crashes that corrupt files, vague error messages; RFEM 6's file size and memory with many combinations (full results stored per combination), slow design with hundreds of combinations, features missing after the RFEM 5 → 6 change, and add-on pricing. ETABS/SAFE dominate Saudi and Egyptian job ads; selecting a foreign code in them does not give ECP-compliant results, and native SBC/ECP support was not found.
- **Keep from SAP2000:** analysis depth, the clean pattern → case → combination model, rich links and supports, an open API and database tables, and above all predictable, deterministic behaviour with clear messages.

## Phases

Each phase ends with merged, verified work: automated tests against hand calculations or published benchmarks, screenshot review of every new screen, clippy clean, CI green.

### Phase 6: Workbench v2 (RFEM-style usability on the familiar layout): done
Delivered: navigator, docked table editor with spreadsheet paste, properties panel, model check, drawing aids (snaps, work planes, guide lines, formulas and parameters), saved views, clipping and partial views, scalable undo with history, whole beams with analysis-time frame meshing.

Moved to later phases: dock-layout persistence and extra OS windows (Phase 9); saving views, guide lines and work planes in the model file (Phase 8).

### Phase 7: Design in the app: nearly done
Done:
- [x] Combination wizard (EN 1990 design situations, ASCE 7-22 strength and allowable stress) generating reviewable combinations.
- [x] Steel (AISC 360-16, EN 1993-1-1) and concrete (ACI 318-19) checks in the UI; ratio colouring in solid and wireframe views; design results table.
- [x] Calculation traces (formula, substituted values, clause) for all three codes, shown in a check-sheet window per member.
- [x] Design preferences, design combinations and per-member overwrites, saved in the model file.
- [x] Auto-select section lists and iterative optimisation using the saved preferences.
- [x] Member deflection and storey drift checks with input windows and tables.
- [x] **EN 1992-1-1 concrete:** rectangular beams (bending with the xu/d limit, shear with a variable strut angle, torsion) and rectangular/circular columns (N–M2–M3 by strain compatibility, imperfections, nominal-curvature second order), NDPs with recommended values, traces and check sheets.
- [x] **Concrete beams with a utilisation ratio:** a check mode for the provided bars (ACI 318-19 and EN 1992-1-1), coloured by the ratio.
- [x] **Direct Analysis Method (AISC C):** 0.8·τb·EI and 0.8·EA for steel members in static P-Delta cases (τb iterated from αPr/Pns, or τb = 1 with the extra 0.001·Yi), ASD α = 1.6 on the P-Delta forces, K = 1 in design; notional load patterns (0.002·Yi per joint, computed at analysis time from a gravity pattern) linked to the ASCE 7 combination generator.
- [x] **More steel shapes:** single angles (E5, F10 principal axes, H2), tees and double angles (E4, F9), G3, shear lag factor U (D3).
- [x] **Interactive redesign loop:** Design > Verify analysis vs design sections lists the auto-select members whose design section differs from the section analysed; the optimisation window re-analyses and repeats until they match (capped, cancelable, one undo step) or makes one design pass, and keeps the final analysis.
- [x] **Design groups / member sets:** member sets saved in the model file (continuity checked, model-check issues), commands to create from the selection, dissolve and generate from collinear frames, a member sets table; steel design (AISC 360-16, EN 1993-1-1) of a set as one member with lengths, Cb / C1 and demands over the set and one ratio and check sheet for its frames; optimisation gives a set one section. Concrete design is still per frame.
- [x] **Navigator design nodes:** a Design branch in the Data tab (steel design, concrete design, member sets, frames with overwrites, frames not supported by the code) that selects its frames, with preferences, overwrites and check sheet in the context menu.
- [x] **Serviceability inputs** saved in the model file; columns coloured by storey drift ratio.
- [x] **CLI:** `keystone design` (analysis, steel and concrete design, deflection and drift, CSV/JSON tables) and `keystone check` running the full model check.
- [x] **Remembered constants checked:** ASCE 7 ASD seismic factors match the derivation from E = ρQE + 0.2·SDS·D (one source prints the rounded 0.10·SDS). EC3 C1 by the quarter-point formula is within about 1–2 % of published SN003 values for common cases, but read 2–3 % high (unconservative) for linear moments with ψ ≈ −0.25 to −0.75 (fixed, see below).
- [x] **EC3 C1:** linear moment diagrams use NCCI SN003b-EN-EU Table 3.1 (k = 1), interpolated in ψ; other diagrams keep the quarter-point expression, scaled down so it never exceeds the published value of the linear diagram between the same end moments; the check sheet states the method.
- [x] **Concrete column interaction diagram:** "Interaction diagram…" in the column check sheet (ACI 318-19 and EN 1992-1-1) plots the P–M design strength curve at the governing moment direction (through the pure axial capacities, with the capacity point of the governing demand) or the M2–M3 contour at the governing axial force, with the demands of every design combination and the governing one highlighted.
- [x] **Display polish:** stresses and moduli shown in MPa (SI with metre lengths), ksi/psi (US) or kgf/cm², tonf/cm² by a stress display rule in the unit system (surface loads stay in force/length²); result tables, properties, tooltips and diagram labels show round-off as 0 (never −0); 3D ratio labels keep a gap, skip members seen end-on and never overlap (highest ratios placed first).

Still to do:
- [ ] **Steel:** AISC torsion; H2 for other shapes; E6 connector checks of double angles; storey-wise Δ2nd/Δ1st ratio for C2.2b(4); angles, tees and double angles in EN 1993-1-1.
- [ ] **Concrete:** T and L beams; member sets for concrete; ACI sway magnification; EN 1992-1-1 nominal-stiffness method and torsion reinforcement of columns.
- [ ] **Review with a practising engineer:** check sheets, assumptions marked in code comments (circular-column shear in EC2, default φef, torsion wall thickness limit, F10/F9 equation numbers).

### Restructure (between Phase 7 and Phase 8)
Reorganise the code for growth without changing behaviour; full plan in [`architecture.md`](architecture.md).
- Engine crates into folders: design by material and code (`steel/aisc360`, `steel/en1993`, `concrete/aci318`, `concrete/en1992`, `common/`), solver (`elements/`, `assembly/`, `linalg/`, `analysis/`, `results/`), core (`model/`, `properties/`, `edit/`, `check/`), io (`format/` with versioned migrations, `tables/`, `import/`, `export/`).
- New crates: `keystone-loads` (combinations, notional loads; seismic/wind/snow land here in Phase 8), `keystone-library` (section and material data), `keystone-render` (renderer shared by desktop and iPad), `keystone-session` (model, undo, results, design state and commands shared by desktop, iPad, CLI and Python).
- Split the app's large files (dialogs, table schema, navigator, viewport) into one file per dialog / panel.
- `data/`, a `verification/` runner and an `xtask` helper; decision records in `docs/decisions/`.
- **Speed benchmark suite** (see the performance track): models of about 1k, 10k, 100k and 500k equations with timings and peak memory recorded on every push.
- Proof of no change: same tests, unchanged file-format fixtures, byte-identical CLI output on the verification models, pixel-identical CI screenshots.

### Phase 8: Loads and modelling depth
**Loads**
- Automatic seismic (equivalent lateral force) and wind loads: ASCE 7, EN 1998 / EN 1991-1-4, Saudi SBC, Egyptian ECP, as pluggable code tables.
- Snow and wind wizards for roofs (RFEM style), with generated loads shown read-only until "disconnected" into ordinary loads.
- Area-to-frame load distribution (one-way, two-way, tributary / Voronoi) and SAP's "uniform to frame".
- Strain and deformation loads, target-force loads, joint patterns (spatially varying temperature or pressure), temperature gradients through depth.
- Free loads not attached to objects (concentrated, line, rectangular, circular).

**Meshing and topology**
- Area meshing at analysis time (by size, by grid lines, around openings), edge constraints between mismatched meshes.
- Lines-then-surfaces topology with automatic intersections; openings; curved edges.
- Mesh quality display and per-object refinement.

**Constraints, supports and connectivity**
- Body, equal, local, weld, plate, rod and beam constraints; symmetry constraints; rigid links.
- Line and area springs (elastic foundations), joint local axes, panel zones.
- Insertion points (cardinal points), non-prismatic members, frame property modifiers by assignment, named property sets.

**Organisation and selection**
- Groups; rule-based object selections (RFEM style, with and/or conditions) usable as visibilities and filters; layers.
- Select by coordinate range, by plane, by label, by group; lasso and polygon selection; find by number.
- Change labels; find and replace in tables.

**Geometry tools**
- Cylindrical and user coordinate systems; multiple grids; dimensions and a measure tool.
- Quick draw in grid cells, quick draw of braces and secondary beams, rectangular areas, curved frames.
- Disconnect / connect joints, add point to area edge, align, trim / extend.
- Section Designer (arbitrary sections, moment–curvature, P-M-M surfaces); a built-in steel shape library from public dimension data.
- DXF background layers for tracing; parametric blocks.
- Save views, guide lines and work planes in the model file.

**Building tools**
- Storeys as objects: storey forces, centres of mass and rigidity, drifts per storey (RFEM Building Model).
- Section cuts and result sections (storey shears, wall forces, forces along a line through a slab).

### Phase 9: Results, reporting and interoperability
- **Results:** values on surfaces, result smoothing choices, result diagrams per member with a locked pointer, virtual work diagram, energy plots, parts list (quantities and weight).
- **Reports:** a live report editor (structure tree, tables and views that refresh with the model, templates, per-chapter filters), check sheets with clause references, export to PDF and Word; Export picture (planned command), video export of animations.
- **Tables:** named table sets with value filters; full table database export and Excel round-trip; a documented table-based text model format next to `.ksm`.
- **Exchange:** DXF/DWG and IFC import and export; OBJ; SAP2000 `.s2k` text import for interoperability; links to common BIM tools later.
- **Automation:** Python API driving the same command layer as the UI; script console (planned command); batch runs of several models.
- **Workbench:** Set view angles (planned command), dock-layout persistence, extra OS windows for multi-monitor work, customisable shortcuts, a view cube, transparent render mode, Model Alive option (re-run linear analysis after every edit), lock model after analysis, autosave.

### Phase 10: Stability and nonlinear analysis (SAP2000 "Advanced" scope)
- **Stability:** linear buckling analysis (planned command), with critical load factors and effective lengths fed into design, shown per member with the derivation and always overridable (engineers dispute automatic effective lengths); imperfection cases (sway and bow) linked into combinations.
- **Modal and spectrum:** Ritz vectors; static-correction (missing-mass) modes; more modal combination rules (GMC, NRC) and CQC3 directional combination.
- **Nonlinear static:** load and displacement control, large displacement, tension-only and compression-only members, nonlinear supports (lift-off, partial activity), event-to-event and Newton-Raphson solution control with convergence plots.
- **Hinges and pushover:** frame hinges (ASCE 41 / user, fiber P-M-M), pushover with capacity curves (ATC-40, FEMA 440, EC8 N2 target displacement), step-by-step hinge display.
- **Links:** gap, hook, multilinear elastic and plastic, Wen plasticity, viscous and viscoelastic dampers, rubber and friction-pendulum isolators, frequency-dependent links.
- **Nonlinear dynamics:** fast nonlinear analysis (FNA) and nonlinear direct integration; layered nonlinear shells; nonlinear materials (von Mises and others).
- Structure modifications assigned per case or combination (RFEM style), hyperstatic case.

### Phase 11: Construction and special structures (SAP2000 "Plus" / "Ultimate" scope)
- Solid, plane-stress / plane-strain and axisymmetric elements.
- Catenary cables; tendons with losses.
- Moving loads: lanes, vehicles (AASHTO, EN 1991-2), influence lines and surfaces; moving loads on slabs (RFEM style).
- Staged construction with time-dependent creep, shrinkage and ageing.
- Steady-state and power-spectral-density analysis; wave, current and buoyancy loads.
- Later and optional: warping torsion (7th DOF), membrane form-finding, geotechnical soil solids.

### Phase 12: Regional codes and more design
- Saudi SBC (loading, concrete, steel), Egyptian ECP, Eurocode national annexes, Canadian CSA, Indian IS, British BS, Australian AS.
- Cold-formed steel, aluminium and timber design; floor-vibration checks.
- Concrete slab and shell reinforcement design, punching shear, isolated and combined footings designed from the superstructure's reactions in the same model (engineers today chain SAP2000 → Excel → SAFE), crack width.
- Steel connection design (RFEM steel joints) and fire design are long-term options.

### Phase 13: Production hardening
- **Performance:** finish the performance and algorithms track below (P4–P5), with published benchmark numbers.
- **Verification and documentation:** a published verification manual (textbook problems, NAFEMS-style benchmarks, cross-checks with other programs), user guide (planned command), tutorials.
- **Distribution:** installers for Windows, macOS and Linux; update channel; crash recovery; a project manager for model files.

**Count:** after Phase 7 and the restructure, six phases (8–13) remain. After Phase 8 Keystone should cover most everyday building work: frames, slabs, seismic and wind loads, steel and concrete design. After Phase 9, reports make it usable for submissions. Full SAP2000 breadth needs all six, and the design-code list keeps growing after that. The limiting factor is verification effort, not coding speed.

## Parallel tracks

These run alongside the phases; each item names the phase it should land in.

### Performance and algorithms
Rust gives C++-class speed and safe parallelism, but speed comes from algorithms. Today's equation solver (skyline LDLᵀ with reverse Cuthill-McKee ordering) is fast for small and medium models (480 equations in about 21 ms, 1,062 in about 58 ms) but scales poorly to large 3D models with meshed slabs, where SAP2000's sparse solver is faster. Factorisations are already reused across load cases, and element matrices are computed in parallel.

| Step | Work | When |
|---|---|---|
| **P1** | **Benchmark suite:** generated models of about 1k, 10k, 100k and 500k equations (frames, meshed slabs, a tall building); time per stage (assembly, ordering, factorisation, solves, eigen, recovery, design) and peak memory; run on every push and kept as a history | Restructure |
| **P2** | **Sparse direct solver:** supernodal or multifrontal LDLᵀ (the `faer` crate or our own), fill-reducing ordering (approximate minimum degree / nested dissection) instead of RCM, parallel factorisation; skyline kept as a reference for tests. Same answers to round-off, checked on every verification model | Phase 8, before analysis-time slab meshing multiplies model sizes |
| **P3** | **Parallel assembly** into the sparse matrix; parallel stress recovery and output stations; parallel design checks and combinations | Phase 8 |
| **P4** | **Eigen solver:** shift-invert block Lanczos (or LOBPCG) on the sparse factorisation instead of subspace iteration for many modes; Ritz vectors (Phase 10); static-correction modes | Phase 10 |
| **P5** | **Nonlinear solution:** Newton-Raphson with line search, arc-length for snap-through, event-to-event for hinges, reuse of the symbolic factorisation between iterations; fast nonlinear analysis (FNA) in modal coordinates | Phase 10 |
| **P6** | **Very large models:** preconditioned iterative solver (PCG with incomplete Cholesky or algebraic multigrid) as an option above about 1M equations; memory-lean results (lazy recovery, compact storage, streaming time histories) | Phase 13 |
| **P7** | **Live re-analysis ("Model Alive"):** reuse ordering and symbolic factorisation while topology is unchanged; re-solve only changed load cases | Phase 9 |
| **P8** | **Graphics at scale:** GPU instancing and level of detail for 100k+ members, GPU wireframe mode, incremental scene updates after edits | Phase 9 |
| **P9** | **Element quality:** MITC3+ triangles, improved drilling stiffness, optional DKMQ thin-plate element; benchmarked against published shell problems | Phase 8–10 |

Targets, to be fixed once P1 gives baselines: a 100k-equation linear static model solved in seconds on a laptop; the interface never blocks during analysis or design; memory within an iPad's limits for typical buildings.

### iPad app
The engine already runs on iPad with results identical to the Mac (`apps/ipad/`, proved 2026-10-16).

| Step | Work | When |
|---|---|---|
| **I1** | Shared `keystone-render` drawing the 3D model into a Metal layer; model and results viewer (open `.ksm` from Files / iCloud, deformed shapes, diagrams, design ratios) | after the restructure |
| **I2** | Check sheets, tables and reports on iPad; the iPadOS menu bar with Keystone's command set | Phase 9 |
| **I3** | Touch and Apple Pencil modelling: draw frames and areas with snapping, properties panel, undo via the shared session | Phase 9–10 |
| **I4** | Run analysis and design on the device with progress and background continuation; memory limits tested on real iPads | Phase 9–10 |
| **I5** | TestFlight beta, then App Store (needs the Apple Developer Program) | when I1–I3 are solid |

### Verification and trust
- Every new element, analysis type and design clause ships with hand-calculation or benchmark tests (already the rule).
- Grow `verification/` into a **verification manual**: textbook and published benchmark problems with expected values and Keystone's results, generated automatically from the test models (Phase 9 draft, Phase 13 published).
- Cross-checks against results engineers trust (published examples; where possible the same model in other programs).
- **Practising-engineer review:** every design code and load code is reviewed by an engineer before it is called finished, starting with the Phase 7 check sheets.
- Regional codes (Saudi SBC, Egyptian ECP) are implemented only from the official documents, never from memory.

### Usability and reliability (from engineer feedback)
| Item | Work | When |
|---|---|---|
| **U1** | **Autosave and crash recovery:** periodic background save to a recovery file, restore offer after a crash, atomic saves (already), never a corrupt model | Restructure / early Phase 8 |
| **U2** | **Specific error messages:** every analysis, design and import error names the objects involved, the likely cause and a fix (select them, open the dialog); instability messages show the mechanism | Phase 8, then every phase |
| **U3** | **Fast onboarding:** guided first model, example models per typical job, searchable command palette, in-app help per dialog, consistent tool placement | Phase 9 |
| **U4** | **Results that scale:** keep base case results and compute combinations and envelopes on demand with a cache, instead of storing full results per combination; never write results into the model file unless asked | Phase 8 (with P2/P3) |
| **U5** | **Design with hundreds of combinations:** real progress, cancel, enumeration and envelope modes without losing deflection results; parallel per member | Phase 8 |
| **U6** | **Performance report:** an exportable, anonymised profile (model size, timings per stage) users can send without sharing the model | Restructure (with P1) |
| **U7** | **Show loads for every combination type** in the graphic view | Phase 9 |
| **U8** | **Import with a report:** every import (CSV, DXF, IFC, `.s2k`/`.e2k`) lists what transferred, what was skipped and why, with repair suggestions; no silent failures | Phase 9 |
| **U9** | **Independent units:** choose force, length, stress and temperature units separately (presets stay) | Phase 9 |
| **U10** | **Light mode for small jobs:** quick beam/frame templates and a simplified workflow so a two-storey frame doesn't feel like a skyscraper project | Phase 9 |
| **U11** | **Work alongside existing tools:** SAP2000 `.s2k` and ETABS `.e2k` import (where technically and legally possible), result table export, so firms can add Keystone before replacing anything | Phase 9 |
| **U12** | **Stable API with versioning and a changelog** (Python API) | Phase 9 |
| **U13** | **Arabic interface and bilingual reports (right-to-left):** validate demand with engineers in Saudi Arabia and Egypt first | after Phase 9, if confirmed |

### Product
- **Beta:** free for a group of practising engineers (starting with our first reviewer's network) once Phase 8 is done; collect feedback in-app.
- **Pricing direction** (research 2026-10-16; list prices vary by region): SAP2000 ranges from about $3,000 (Basic perpetual) to about $17,900 (Ultimate) plus maintenance, or about $760/month leased; RFEM 6 starts around $4,800 plus add-ons; cloud tools around $50/month. Keystone plan: free student tier; standard around $49–99/month after Phase 9; tiers up to about $349/month at full scope; iPad included in every plan; regional pricing.
- **Shareable licences:** floating / easily shared seats so everyone in a firm can run analyses (firms report fighting over scarce CSI licences).
- **Community:** engage openly as Keystone's developers on engineering forums; never disguised marketing (forums call it out).
- **Transparent pricing:** one clear price page, core design checks included rather than sold as many add-ons (RFEM's add-on creep is its lowest-rated aspect).
- **Needed before selling:** a company, terms of use and liability wording, licence management, installers and updates, support channel, website and documentation.
- Never use another product's name, logo or icons in the product or marketing; "SAP2000-class analysis" describes capability only.

## How we work
- **Testing:** the full local suite (clippy, workspace tests and the GPU screenshot tests) on the development Mac is the gate before every merge; GitHub CI (Linux, Windows, macOS screenshots) runs on every push as a background second check, and its failures are fixed when they appear. Open decision: run the macOS and Windows CI jobs only on `main` and on demand to save free CI minutes (macOS counts 10×, Windows 2×).
- **Agents:** independent work runs in parallel agents in separate git worktrees, each with its own build directory; merges, conflict resolution and screenshot review stay with the lead.
- **Branches:** each phase on its own branch (`phase7`, …), merged into `main` only after the phase is verified and approved.
- **Commits:** only with approval; every phase ends with tests, screenshots and the roadmap updated.

## Keeping this plan current
- **After every merge:** tick the finished items in the phase checklist and update "What Keystone has today".
- **After every phase:** re-check `docs/research/` against the latest SAP2000 and RFEM release notes, re-rank the next phase with the engineers' feedback, and record major choices in `docs/decisions/`.
- **Every plan item states where it lands** (a phase or a track step), so nothing discussed is lost; ideas without a home go to the list below until they get one.
- Architecture rules and the folder layout live in [`architecture.md`](architecture.md); this roadmap says *what* and *when*, that file says *where* and *how*.

### Ideas waiting for a home
- Python scripting console inside the app (planned command; with keystone-python in Phase 9).
- WebAssembly build of the engine for a browser viewer (the engine has no platform code, so this is cheap once the session crate exists).
- Cloud runs for very large or many-variant analyses.
- AI assistance (model checking, explaining check sheets), reviewed carefully for engineering liability; an API that AI tools can drive (new AI start-ups in structural design appeared in 2026).
- Collaboration: shared models, comments and version history (cloud and collaboration rated weak for SAP2000 in comparisons).
- Timber, glass, layered and membrane structures (RFEM's reputation for special structures) as a differentiator after the building core.
