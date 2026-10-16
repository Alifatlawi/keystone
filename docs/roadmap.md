# Keystone roadmap: SAP2000-class analysis with RFEM-class usability

Goal: the analysis depth and trustworthiness engineers expect from SAP2000, combined with the modelling, design and reporting experience engineers praise in Dlubal RFEM 6. Everything is an independent implementation: original code, wording, icons and visuals. We adopt *workflow ideas*, never another product's text, art or branding.

**Research basis (2026-10-16).** Two page-by-page inventories, kept in `docs/research/` and paraphrased in our own words with a source reference per item:
- [`sap2000-inventory.md`](research/sap2000-inventory.md): 633 pages of CSI's public SAP2000 help crawled (about 150 read in full), the 556-page Analysis Reference table of contents, and release notes v24.0–v27.1.
- [`rfem6-inventory.md`](research/rfem6-inventory.md): the Dlubal RFEM 6 online manuals and add-on manuals, plus the 2026 "What's New" posts.

- [`verified-facts.md`](research/verified-facts.md): code timelines, technical changes, review expectations and SBC/ECP access checked in primary sources (corrects the file below).
- [`future-research.md`](research/future-research.md): design-code editions and timelines, industry trends, how engineers work beyond the solver, and Middle East practice.
- [`engineer-feedback.md`](research/engineer-feedback.md): what engineers praise and complain about in SAP2000, RFEM 6 and competitors, plus the Middle East market (thin evidence; confidence marked per finding).

Items marked unverified there are leads, not facts. The best primary source is still practising engineers: ask experienced users for their top five pain points and favourite features in each program, and re-rank this list.

Status below reflects branch `phase7` on 2026-10-16.

## What Keystone has today

| Area | Status |
|---|---|
| Elements | 3D frame (Euler-Bernoulli / Timoshenko, end releases, rigid end offsets), 4-node flat shell (incompatible-mode membrane + MITC4 plate, triangles as collapsed quads, drilling stiffness), grounded joint springs, joint masses, rigid floor diaphragms |
| Analysis | Linear static; P-Delta (iterated, used by opting-in cases; instability detected and reported); modal (subspace iteration); response spectrum (CQC/SRSS/ABS modal, SRSS/ABS/100-30 directional); linear time history (exact modal integration, or Newmark/HHT-α with Rayleigh damping); combinations (linear, envelope, absolute, SRSS, nested); active-DOF presets; mass source; frames meshed automatically at analysis time where other objects connect to them; areas meshed at analysis time (by size, divisions or the grid; conforming shared edges, edge constraints to unmeshed areas, element quality) |
| Solver | Skyline LDLᵀ with reverse Cuthill-McKee ordering; element matrices computed in parallel (assembly is serial); mechanism and ill-conditioning warnings per joint and DOF |
| Loads | Joint forces; support settlement; frame loads (uniform, trapezoidal over part of the span, point, temperature) in local, global or gravity directions; area loads (uniform, temperature); self-weight; spectrum functions (user, ASCE 7, EN 1998-1); time functions with accelerogram import |
| Combinations | EN 1990 and ASCE 7-22 generators (combination wizard): design situations, ψ-factors by category, both signs of reversible actions, reviewable before adding |
| Modelling | Grids (Cartesian); templates (beam, portal, truss, 3D frame, slab building); draw joints, frames, areas; Move, Replicate (linear, radial, mirror), Divide, Join, Merge, Extrude, Remove unused joints; area division that keeps edge beams whole; section lists; CSV section import; section library (Define > Frame sections > Add from library…: search, preview, multi-add; Keystone's own solid-bar table built in; producer tables such as the AISC Shapes Database imported by the user, since their licences do not allow shipping them) |
| Model check | 15 issue kinds (coincident joints, duplicates, overlaps, crossings, unconnected objects, missing supports, unsupported parts, warped / distorted areas, poor aspect ratio, short frames, unused patterns, empty cases); one-click fixes as undoable edits |
| Design | AISC 360-16 and 360-22 (LRFD/ASD) for I-shapes, channels, HSS, bars, single and double angles and tees; EN 1993-1-1 steel; ACI 318-19 and EN 1992-1-1 rectangular beams (design or check of provided bars) and rectangular/circular columns (biaxial N–M); AISC Direct Analysis Method with notional loads; full calculation traces with formula, substituted values and clause; member sets designed as one member; iterative steel optimisation with an analysis-vs-design loop; member deflection and storey drift checks |
| Design in the app | Design menu with steel and concrete submenus; preferences, design combinations and per-member overwrites saved in the model file; checks run in the background; members coloured by ratio in solid and wireframe views; ratio labels and legend; design results table; check-sheet window per member with combination and station pickers; deflection and drift windows |
| Workbench | SAP-familiar menus (about 180 commands, 5 still marked Planned: export picture, set view angles, buckling analysis, script console, user guide), original icon toolbars, up to four tiled windows, status bar with point command bar, right-click info window, fly-through |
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

### Phase 7: Design in the app: done (merged into `main` 2026-10-16; the open items below carry into Phase 8)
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

### Restructure (between Phase 7 and Phase 8): done
Reorganise the code for growth without changing behaviour; full plan in [`architecture.md`](architecture.md). Done 2026-10-16: tests, file-format fixtures, CLI output on the verification models and the app screenshots unchanged throughout (checked by `scripts/check-baseline.sh`); autosave/crash recovery (U1) and the performance report (U6) landed with the session. Decision records are in `docs/decisions/`. Still open from the plan: an `xtask` helper (the verification runner is a cargo test for now), with the remaining CI work (architecture step 9).
- Engine crates into folders: design by material and code (`steel/aisc360`, `steel/en1993`, `concrete/aci318`, `concrete/en1992`, `common/`), solver (`elements/`, `assembly/`, `linalg/`, `analysis/`, `results/`), core (`model/`, `properties/`, `edit/`, `check/`), io (`format/` with versioned migrations, `tables/`, `import/`, `export/`).
- New crates: `keystone-loads` (combinations, notional loads; seismic/wind/snow land here in Phase 8), `keystone-library` (section and material data), `keystone-render` (renderer shared by desktop and iPad), `keystone-session` (model, undo, results, design state and commands shared by desktop, iPad, CLI and Python).
- Split the app's large files (dialogs, table schema, navigator, viewport) into one file per dialog / panel.
- `data/` (rules: every table states its source, edition and licence; folders for sections, materials and codes) and a `verification/` runner (expected results per benchmark model, compared on every test run; `verification/README.md`).
- **Speed benchmark suite** (see the performance track): models of about 1k, 10k, 100k and 500k equations with timings and peak memory recorded on every push.
- Proof of no change: same tests, unchanged file-format fixtures, byte-identical CLI output on the verification models, pixel-identical CI screenshots.

### Phase 8: Loads and modelling depth
**Loads**
- Automatic seismic (equivalent lateral force) and wind loads: ASCE 7, EN 1998 / EN 1991-1-4, Saudi SBC, Egyptian ECP, as pluggable code tables.
  - [x] Seismic ELF, ASCE 7-22 12.8 and EN 1998-1 4.3.3.2 (`keystone_loads::seismic`, Define › Seismic loads…): storeys and weights from the mass source, approximate or modal period (bounded by Cu·Ta for ASCE), all Cs limits, k, height or mode-shape distribution, ±e accidental torsion as moments in the patterns or as separate torsion patterns, generated Quake patterns and cases regenerated in place, traces with clauses, SDS/ρ/Ω0 handed to the combination wizard (Ω0 combinations optional). Verified against FEMA P-2192-V1 (4.5, 5.5 Table 5-4, 7.4) and the JRC EC8 worked example (Tables 2.5.2, 2.6.2).
  - [ ] Seismic: ASCE 7-22 12.8.1.3 (SDS cap for short regular buildings), Ta = 0.1N and the Cw formula for walls, EN 1998-1 4.3.3.2.4 δ factor for planar models, 100 %/30 % orthogonal cases, SBC 301 and ECP 201.
  - [x] Wind on buildings (MWFRS storey forces), ASCE 7-22 Ch. 26–27 directional procedure and EN 1991-1-4 7.2.2 (`keystone_loads::wind`, Define › Wind loads…): levels with tributary walls and loaded widths (or given plan dimensions for planar frames); ASCE: Kz (2.41 expression, mean over each wall), Kzt, Kd in the pressure equation, Ke, G = 0.85 / G of 26.11.4 / Gf of 26.11.5, Cp by L/B, GCpi (cancels in storey forces), the four Fig. 27.3-8 cases with 0.15·B torsion and the 27.1.5 minimum as own patterns; EN: vb, terrain categories 0–IV, cr, Iv, qp, Fig. 7.4 reference heights (strips), Table 7.1 cpe,10 by h/d, qp(h) for the leeward wall, 7.2.2(3) correlation, cs·cd given or by Annex B, torsion by the Fig. 7.1 distribution; resultants at the face centre, torsion as a diaphragm moment or joint couple; generated Wind patterns and cases regenerated in place; traces with clauses; wind cases enter the combination wizard as W. Verified against Fanella Example 5.12 (ASCE 7-22, via ICC 2024 slides), Dlubal KB 002021, the SBE "Multi-Storey Steel Buildings Part 3" Appendix A (qp strips, cs·cd 0.773 / 0.884), JRC EUR 26566 and a STAAD.Pro G check.
  - [ ] Wind: roof pressures and roof uplift patterns (Fig. 27.3-1 roof Cp, EN 7.2.3–7.2.10), parapets, components and cladding, ASCE envelope procedure (Ch. 28) and flexible-building eccentricity (27.3-4), EN friction (7.5), cprob and national annexes (DE NA e = b/10?), pressures on wall areas of shell models, SBC 311 / ECP 201 wind. Check Table 26.11-1 â…zmin against the final ASCE 7-22 text (taken from the public-comment draft).
- Snow and wind wizards for roofs (RFEM style), with generated loads shown read-only until "disconnected" into ordinary loads.
- [x] **Floor loads to beams** (area-to-frame, SAP's "uniform to frame", RFEM's member loads from area loads; `keystone_loads::area_to_frame`): floor load areas (closed polygons of joints, or cells found automatically in a beam grid, level or sloped) with loads per pattern (gravity, global, normal; true or projected area). One-way strips (exact), two-way angle-bisector regions (45° on rectangles; convex cells, exact), tributary nearest-beam areas (exact for convex cells with beams all round, sampled otherwise, totals exact). Generated frame loads are marked, cut onto split beams and partial beams, regenerated in place (Update, and automatically before analysis when stale); a side without a beam sends its share to the joints at its ends (lever rule, warned) or, with tributary areas, to the nearest beams; warnings for shells covering the area (double counting) and beams inside it. Draw › Draw floor load area (cells or corners), Assign › Floor load areas in cells of selected frames, Define › Floor load areas…, tributary map, properties rows. Verified: rectangle one-way/two-way hand formulas, L-shaped cell symmetry and totals, beam end shears and midspan moments of a one-bay floor.
  - [ ] Floor loads: a load area table in the table editor; copying load areas with Replicate; "disconnect" into ordinary loads; non-uniform pressures (RFEM linear/varying).
- Strain and deformation loads, target-force loads, joint patterns (spatially varying temperature or pressure), temperature gradients through depth.
- Free loads not attached to objects (concentrated, line, rectangular, circular).

**Meshing and topology**
- [x] **Area meshing at analysis time** (`keystone_solver` `analysis/area_mesh/`, Assign › Area mesh…): areas stay single objects; per area or as the model default (none by default, so older models are unchanged) by maximum element size, by number of divisions, or "auto" (also cut along the grid lines crossing the area). Joints and frame ends on edges or inside an area, beams and other areas' edges lying in it, and edges shared with neighbouring areas are honoured; shared edges get one division (conforming meshes, the finer side wins); four-sided regions are meshed by mapping (identical to Edit › Divide for the same divisions), other regions (triangles, any simple polygon, transitions) by a constrained Delaunay triangulation paired into quadrilaterals and split into an all-quadrilateral mesh; beams on meshed edges are split at the new joints (frame meshing). Generated joints inherit the area's diaphragm and, optionally, the restraints of their edge's corners; generated joints on the edge of an unmeshed neighbour are tied to it by edge constraints (multi-point constraints in the DOF map). Results per area object (corner values) plus mesh node displacements and element corner resultants for contours and the deformed shape; reactions at generated joints; masses and loads of generated joints shared to model joints for storey weights and notional loads. Verified: simply supported and clamped plates from one area converge to Timoshenko (16 × 16: deflection 0.02 % and 0.18 %, moment 0.01 % and 0.4 %) and equal the hand-divided plate to 1e-9; slab on beams from one area equals Edit › Divide; Scordelis–Lo from one area per panel converges (6/12/24 panels: 10.2 %, 1.6 %, 0.9 %); conforming shared edges, edge-constraint patch test, L-shaped polygon, interior column and beam, auto mode on the grid, mass lumping, 60 random polygons.
- [x] **Mesh quality:** aspect ratio, equiangle skew, warp and Jacobian ratio of every generated element, bands good / fair / poor / invalid, a summary line in the analysis messages and CLI output, warnings for areas with poor elements; Display › Analysis mesh draws the mesh coloured by quality (before or after an analysis).
- [ ] Meshing: openings (not modelled yet); curved edges; lines-then-surfaces topology with automatic intersections; independent (non-conforming) meshes of meshed neighbours tied by edge constraints (today shared edges are always made conforming, and only joints on unmeshed neighbours are tied); "auto" cutting of concave areas by grid lines (they get a free mesh with the lines as constraints only when frames or area edges lie on them); drawing polygon areas in the app (the draw tool stops at 4 corners and the solid view draws polygon areas only as their mesh while results are shown); a spatial index for the features of very large numbers of meshed areas (the search is linear in frames and area edges per area: 90 ms for 896 areas).

**Constraints, supports and connectivity**
- Body, equal, local, weld, plate, rod and beam constraints; symmetry constraints; rigid links.
- Line and area springs (elastic foundations), panel zones.
- [x] **Insertion points** (SAP2000 cardinal points 1–11 and joint offsets; `keystone_core::model::axes`, Assign › Insertion point…): per frame, default centroid (not written to files, results bit-identical). 1–9 are the bottom/middle/top × left/centre/right points of the section's bounding box (seen from end i with +2 up, +3 right), 10 the centroid, 11 the shear centre (thin-walled formulas for channels, tees, angles and double angles). Joint offsets at each end in global or frame-local axes. The analysis connects the element's centroid line to the joints by rigid links built into the element transformation (u_end = u_joint + θ × r), so loads, end forces, reactions, P-Delta and modes all see the eccentric connection; "transform frame stiffness" off (SAP's "do not transform frame stiffness for offsets from centroid") keeps the joint line in the analysis and moves only the drawing. Sections are drawn and picked at their true position. Verified: top-of-steel cantilever pulled at its joint, u = PL/EA + Pe²L/EI, w = −PeL²/2EI, M = Pe; top-of-steel beam on two pins carries T = e·q·L²/(12(r² + e²)) and qL²/8 − T·e at midspan (both to 1e-9); joint offsets shorten the element (P(L − a)³/3EI).
- [x] **Property modifiers by assignment** (Assign › Property modifiers…): per frame (A, As2, As3, J, I22, I33, mass, weight) and per area (f11, f22, f12, m11, m22, m12, v13, v23, mass, weight), multiplied with the section's own modifiers, saved per object only when set. Area terms coupling components i and j are scaled by √(mᵢ·mⱼ). The direct analysis method's EA and EI factors multiply on top (P-Delta uses the modified stiffness). Properties panel shows them ("varies" over a mixed selection). Verified: I33 × 0.35 on a simply supported beam deflects 1/0.35 times as much (assigned 0.35, and section 0.5 × assigned 0.7), 4 × mass doubles the period, a plate with all bending and shear terms × 0.5 deflects twice as much.
- [x] **Frame local axes options** (Assign › Frame local axes…): besides the angle, an advanced orientation by a reference vector or point (the 1-2 or 1-3 plane contains it; the angle is then an additional rotation; a reference along the member falls back to the default). Verified against the equivalent angle.
- [x] **Joint local axes** (Assign › Joint local axes…): angles A about 3, B about −2, C about 1; restraints, springs and imposed displacements of the joint act along them (inclined supports), loads, masses and reported reactions stay global; such joints are left out of diaphragms (warned). Verified: a roller tilted 30° reacts normal to its plane with P/(2 cos 30°) and puts P/2·tan 30° into the beam; local springs give Rᵀ·diag(k)·R; a settlement along local 3 moves the joint normal to the plane.
- [ ] Non-prismatic members, named property sets; insertion points in the tables editor; reactions reported in joint local axes as an option; joint loads in joint local axes; anisotropic joint masses at rotated joints (lumped as their diagonal).

**Organisation and selection**
- [x] **Groups** (`keystone_core::groups::group`, Define › Groups…): named sets of joints, frames, areas, floor load areas and member sets with a colour, saved in the model (left out of the file when empty, so older files are unchanged); create from the selection, rename, recolour, delete, add/remove the selection (each one undo step), select, show only / hide / show again in the active window. Deleting objects removes them from groups; merged joints, split frames, divided areas and dissolved member sets keep their membership. API for later features: `Model::group_objects`, `group_frames` (with member-set frames, for section cuts, report chapters and design groups), `groups_of`, `add_to_group`, `remove_from_group`.
- [x] **Rule-based selections** (RFEM "object selections", `keystone_core::groups::rules`, Select › Rule-based selection…): object kinds plus conditions joined by and/or (and binds tighter), each optionally negated: frame section, shell section, material, orientation (vertical/horizontal/inclined within 1°), length range, elevation range, storey range (grid levels), 3D box (inside or touching), in a plane, label wildcards (`*`, `?`, several patterns), group membership, has a load in a pattern, joint support type, design status and ratio range (from the valid design runs). Evaluated live with a statistics line; used as a selection (select / add / deselect), as a visibility (show only / hide) and as a table filter; saved with the model as named selections (navigator, Views tab, table editor's object filter).
- [x] **More Select commands:** By group…, By property… (frame section, shell section, material), By label… (wildcards), By coordinate range / 3D box…, In plane… (three selected joints, the work plane or the view plane), Intersecting line, All of type (joints, frames, areas, floor load areas). Selection changes are not undo steps; group and saved-selection edits are.
- [ ] Groups: colour the model by group (needs a per-object colour override for areas in `keystone-render`), a groups table in the table editor, assign by clicking; replicate copying membership (SAP option).
- [ ] Layers; lasso and polygon selection; select in plane by picking three points in a window; find by number.
- [x] Change labels (Edit › Change labels…: prefix, first number, step; creation order or by position X, Y, Z; refused when a label would clash). Open: find and replace in tables.

**Geometry tools**
- Cylindrical and user coordinate systems; multiple grids; dimensions and a measure tool.
- [x] **Quick draw** (Draw › Quick draw…, tool key Q, `keystone_core::edit::quick_draw`): in a plan or elevation window, click a grid line segment for a frame between the two grid intersections, or a grid cell for braces (X, V, inverted V, single diagonal; pinned ends optional), secondary beams (n per cell, parallel to either axis, framing into the cell edges without splitting the girders: the analysis-time frame mesh connects them) or an area; a dashed preview shows exactly what a click adds; existing frames and areas are never duplicated; each click is one undo step. Verified: secondary beams carry their load to the supports (base reaction) and are simply supported (wL²/8).
- [ ] Rectangular areas, curved frames, quick draw in 3D windows on the work plane.
- [x] **Edit tools** (each one undo step): Disconnect (every object at a joint gets its own joint; restraint, local axes and diaphragm copied) and Connect (merge the selected coincident joints), Add point to area edge (meshed areas and triangles gain the corner, unmeshed quadrilaterals split along the shorter diagonal), Align joints (to a coordinate, onto a line or a plane), Trim/extend frames to a target frame (the end nearer the crossing moves; the target is not split).
- Section Designer (arbitrary sections, moment–curvature, P-M-M surfaces).
- ✅ **Section library** (2026-10-16): `keystone-library` table format (`data/sections/`, source/edition/licence header), loader, search, conversion of every family to Keystone shapes, computed against tabulated properties (expected differences per family measured on the AISC Shapes Database v16.0), AISC export converter, the app's Add from library… window. **No producer or standards table ships:** AISC's site terms (personal, internal, noncommercial), CEN copyright on EN 10365/10210/10219 and ArcelorMittal's terms (no redistribution without written consent) do not clearly allow it (`data/SOURCES.md`). Open: written permission from AISC and/or a European producer to embed their tables.
- ✅ **Hollow-section corner radii** (accuracy fix found by the section library work): the rectangular `Tube` shape has an outside corner radius (`corner_radius`, default 0 = square corners, so older files and results are unchanged); A, I, S, Z exact for rounded corners, J by Bredt on the rounded mid-line, outline drawn with arcs. AISC HSS convert with the design wall thickness and ro = 2·tdes: all 525 rectangular HSS of v16.0 now within 1 % (were up to +14 % on A, +26 % on I with square corners). Corner radius in the frame-section dialog, the sections table and the library tables (`r` column of `RHS` rows); steel check sheets show it; flat widths stay B − 3t (AISC B4.1(b), EN 1993 Table 5.2). Open: default radii for EN 10219 (cold-formed, 2–3t by thickness) and EN 10210 (hot-finished, 1.5t) tables that do not list them.
- DXF background layers for tracing; parametric blocks.
- Save views, guide lines and work planes in the model file.

**Building tools**
- [x] **Storeys as objects** (`keystone_core::model::storeys`, Define › Storeys…): named storeys (elevation, height, optional diaphragm) generated from the Z grid lines, the diaphragm levels, the joint elevations or a list of elevations, edited and applied as one undo step that keeps the analysis results; saved in the model (left out of files without them). The level rules are shared with the seismic and wind generators (`model::storeys::levels`), which take the storeys' levels and base when their level source is automatic: storeys equal to the derived levels give identical loads (tested on the building model, with and without diaphragms). The drift check and View › Show only storey use the storeys when defined.
- [x] **Storey results** (`keystone_solver::post::storeys`, Display › Building › Storey results / Storey response plot…): per storey and case or combination, the storey shear [Vx, Vy], axial force, overturning moments and torsion from a horizontal section cut at the storey bottom (part above summed); storey mass and centre of mass from the mass source (lumped like the seismic generator); centre of rigidity of rigid-diaphragm storeys by unit loads (Fx, Fy, Mz at the diaphragm on one factorisation, other floors free: x = xm − θ(Fy)/θ(Mz), y = ym + θ(Fx)/θ(Mz), the ETABS definition; exact Σk·x/Σk for one storey); drifts on column lines (max, mean, max/avg, ratio; the same code as the drift check, which now shares it); storey stiffness |V| / mean drift. Tables "Storey results" and "Storey mass and rigidity" (table editor, results window, CSV export) and a plot of shear and drift ratio against height. Verified: storey shears equal the ELF storey forces above, storey weights the seismic weights, drifts identical to the drift check, centre of mass and rigidity of a one-storey diaphragm by hand.
- [x] **Section cuts** (`keystone_solver::post::section_cuts`, Define › Section cuts…, Draw › Section cut): by group (its joints are the cut, its frames and areas the summed side; SAP2000's definition; optionally reversed) or by plane (point, normal, side; optionally limited to a drawn segment); resultant force and moment about the cut centroid or a point, in global axes or axes turned about Z, for every static case, response spectrum case (cut per mode, combined like the case) and combination (rules applied to the cut components, envelopes included). Frames cut at their ends use their end forces, frames crossed between stations interpolated forces with moments carried by the shear; area elements cut at their corners use their nodal forces (exact, also on analysis meshes), area elements crossed between corners integrate their stress resultants along the cut (RFEM result-section style; close to equilibrium). Cuts drawn on the views with their forces for the result shown; table "Section cut forces". Verified: portal frame cut against statics, cantilever cut between stations, building storey cuts equal the loads above, group cut equals plane cut, RS base cut equals the RS base reaction, linear and envelope combinations of cuts, shear-wall cuts (single and meshed areas) against statics.
- [ ] Building tools still open: section cuts for time history cases (needs per-step histories of member forces), diaphragm constraint forces in vertical cuts, centres of rigidity of flexible (non-diaphragm) storeys, storey drift at the centre of mass, cut by a polygon / result lines along slabs (RFEM result sections with diagrams), storeys and cuts in the navigator and the table editor (editable), developed elevations.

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
- Saudi SBC (loading, concrete, steel) and Egyptian ECP per the Regional track (after permission, R0), Eurocode national annexes, Canadian CSA, Indian IS, British BS, Australian AS.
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
Rust gives C++-class speed and safe parallelism, but speed comes from algorithms. Since P2 the analysis factorises with a sparse supernodal LDLᵀ (the `faer` crate, AMD ordering, multithreaded) from 1,000 equations and keeps the skyline LDLᵀ (reverse Cuthill-McKee) as the reference and for small models; a 100k-equation static analysis takes 1–2.5 s instead of 1.5–4 minutes. Factorisations are reused across load cases; element matrices, the sparse assembly and member design run in parallel (P3), with results bit-identical to one thread.

| Step | Work | When |
|---|---|---|
| **P1** ✅ | **Benchmark suite:** generated models of about 1k, 10k, 100k and 500k equations (frames, meshed slabs, a tall building); time per stage (assembly, ordering, factorisation, solves, eigen, recovery, design) and peak memory; run on every push and kept as a history | Restructure |
| **P2** ✅ | **Sparse direct solver:** supernodal LDLᵀ from the `faer` crate (pinned, decision 0007), approximate minimum degree ordering, parallel factorisation, behind a `Factorization` interface used by every analysis; skyline kept as the reference and for systems under 1,000 equations (analysis option to force either). Same answers to round-off, checked by running every solver test and the verification models with both. Open: nested dissection ordering (less fill for large 3D frames), a stage-timing hook for the benchmarks | Phase 8, before analysis-time slab meshing multiplies model sizes |
| **P3** | **Parallel assembly** into the sparse matrix; parallel stress recovery and output stations; parallel design checks and combinations. *Done (Phase 8):* parallel sparse scatter by column blocks (each entry gets its additions in element order: bit-identical to one thread); steel, concrete and member-set design and the optimiser's selection in parallel, results in frame order and bit-identical to member-by-member; design runs keep no calculation records (rebuilt per member on demand), so design no longer doubles peak memory; automatic object names in constant time (model building was quadratic); the performance report shows the equation solver and factor size, and Analysis options offers the solver choice. Open: parallel stress recovery, output stations and combinations | Phase 8 |
| **P4** | **Eigen solver:** shift-invert block Lanczos (or LOBPCG) on the sparse factorisation instead of subspace iteration for many modes; Ritz vectors (Phase 10); static-correction modes | Phase 10 |
| **P5** | **Nonlinear solution:** Newton-Raphson with line search, arc-length for snap-through, event-to-event for hinges, reuse of the symbolic factorisation between iterations; fast nonlinear analysis (FNA) in modal coordinates | Phase 10 |
| **P6** | **Very large models:** preconditioned iterative solver (PCG with incomplete Cholesky or algebraic multigrid) as an option above about 1M equations; memory-lean results (lazy recovery, compact storage, streaming time histories) | Phase 13 |
| **P7** | **Live re-analysis ("Model Alive"):** reuse ordering and symbolic factorisation while topology is unchanged; re-solve only changed load cases | Phase 9 |
| **P8** | **Graphics at scale:** GPU instancing and level of detail for 100k+ members, GPU wireframe mode, incremental scene updates after edits | Phase 9 |
| **P9** | **Element quality:** MITC3+ triangles, improved drilling stiffness, optional DKMQ thin-plate element; benchmarked against published shell problems. Mesh quality metrics (aspect, skew, warp, Jacobian ratio) exist since the analysis-time mesher; its free mesher produces all-quadrilateral meshes where every edge division is even, so the collapsed-quad triangles appear only in the odd-division fallback | Phase 8–10 |

**First benchmark (P1, 2026-10-16, M3 Max, `cargo run --release -p keystone-bench`):**

| Model | Equations | Static analysis | Modal (12 modes) | Design | Peak memory |
|---|---|---|---|---|---|
| frame-1k | 960 | 9 ms | 26 ms | 24 ms | 42 MB |
| frame-10k | 9,720 | 0.54 s | 1.0 s | 0.27 s | 408 MB |
| slab-10k | 10,440 | 1.1 s | – | 3.9 s | 194 MB |
| frame-100k | 100,572 | **88 s** | 105 s | 3.0 s | **5.4 GB** |
| slab-100k | 100,884 | **222 s** | – | 22 s | 3.0 GB |

- The skyline factorisation is over 99 % of static time at 100k equations and runs on one core: 10× the equations costs 180–200× the time, and its storage grows about 40× (1.2–1.8 GB). A 500k-equation building would need about 9 GB and 18 minutes per factorisation, so **P2 is needed before Phase 8's slab meshing** makes such models common.
- Found by P1 and to fix early in Phase 8: model building is quadratic (automatic object naming scans all existing names; 5.2 s to build a 100k model), steel design nearly doubles peak memory on the largest frame (U4/U5), and concrete design runs on one core at about 5 ms per member (P3). All three fixed by P3 (below).

**After P2 (2026-10-16, commit 20d7b4e, same machine; another build was running, so times are a little high):**

| Model | Equations | Solver | Static analysis | Modal (12 modes) | Factor (skyline) | Peak after static |
|---|---|---|---|---|---|---|
| frame-1k | 960 | skyline | 9 ms | 24 ms | 1 MB | 17 MB |
| frame-10k | 9,720 | sparse | 0.11 s (was 0.54 s) | 0.46 s (1.0 s) | 19 MB (31 MB) | 194 MB |
| slab-10k | 10,440 | sparse | 78 ms (1.1 s) | – | 6 MB (45 MB) | 104 MB |
| frame-100k | 100,572 | sparse | **2.5 s** (88 s) | 7.0 s (105 s) | 698 MB (1,194 MB) | 2.7 GB (2.9 GB) |
| slab-100k | 100,884 | sparse | **0.94 s** (222 s) | – | 94 MB (1,824 MB) | 0.94 GB (2.9 GB) |
| tall-500k | 504,420 | sparse | **4.7 s** (skyline: about 18 min, not run) | – | 482 MB (about 23 GB) | 4.7 GB |

- At 100k equations the static analysis is 35 times faster for the frame and 240 times for the slab building; the numeric factorisation is 1.65 s and 0.25 s of it, the ordering and symbolic analysis 0.1 s, assembly 0.03–0.12 s. The 500k tall building now runs (static in under 5 s); its 2 minutes of model building and 1 minute of concrete design are the remaining slow parts (the quadratic naming and single-threaded design noted above).
- Fill is low for the slab buildings (diaphragm floors, shells) but high for the 3D frame (AMD gives 87M factor entries against 157M for the skyline); a nested dissection ordering would reduce it, and `faer` accepts one (`SymmetricOrdering::Custom`).
- Peak memory is now dominated by results (every case and combination stored in full, U4) and steel design, not by the solver.

**After P3 (2026-10-16, commit 86503c9, same machine; other agents' builds were running, so times are a little noisy). Before: the P3 starting point (commit 98ebce5) run the same day:**

| Model | Build | Static analysis | Design | Peak memory |
|---|---|---|---|---|
| frame-1k | 0.20 ms (was 0.53 ms) | 10 ms (9 ms) | 10 ms (27 ms) | 24 MB (45 MB) |
| frame-10k | 0.36 ms (45 ms) | 0.12 s (0.13 s) | 20 ms (0.29 s) | 202 MB (426 MB) |
| slab-10k | 0.64 ms (46 ms) | 77 ms (89 ms) | 0.35 s (3.98 s) | 130 MB (164 MB) |
| frame-100k | 3 ms (5.5 s) | 2.55 s (2.79 s) | **0.16 s** (3.09 s) | **2.95 GB** (5.03 GB) |
| slab-100k | 6 ms (4.6 s) | 0.82 s (0.95 s) | **1.7 s** (20.8 s) | 1.00 GB (1.09 GB) |
| tall-500k | **27 ms** (117 s) | 4.28 s (5.01 s) | **5.4 s** (61.6 s) | 4.82 GB (5.59 GB) |

- Model building is linear again: 117 s to 27 ms for the 500k building (automatic names kept by the arena instead of a scan of every name per object).
- Design runs on all cores and keeps no calculation records (about 50 kB per member; the check sheet rebuilds the one it shows): steel design of frame-100k (48,314 members) 3.1 s to 0.16 s, and it adds nothing to peak memory (2.35 GB before); concrete design 12 times faster (slab-100k 20.8 s to 1.7 s, tall-500k 62 s to 5.4 s). frame-100k's peak (2.95 GB) is now set by the modal stage.
- Stiffness assembly with element matrices: 31 to 13 ms at 100k equations, 0.77 to 0.27 s at 500k (part of the static time above).
- Every change is bit-identical: names against the former algorithm on random edit sequences, design JSON of every member against member-by-member runs (each code), the assembled matrix bit for bit against the one-thread scatter, and the baseline check exact (tests, CLI outputs; screenshots except the Analysis options dialog with its new solver control).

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
- Grow `verification/` into a **verification manual**: textbook and published benchmark problems with expected values and Keystone's results, generated automatically from the test models (Phase 9 draft, Phase 13 published). Seeded in the restructure: each model's key results are in `verification/expected/` and compared on every test run (see `verification/README.md`).
- Cross-checks against results engineers trust (published examples; where possible the same model in other programs).
- **Practising-engineer review:** every design code and load code is reviewed by an engineer before it is called finished, starting with the Phase 7 check sheets.
- Regional codes (Saudi SBC, Egyptian ECP) are implemented only from the official documents, never from memory.

### Code editions (keeping the codes current)
Keystone implements AISC 360-16 and AISC 360-22 (E3), ACI 318-19 and the first-generation Eurocodes. Newer editions are out (verified): all second-generation Eurocodes have a common date of publication of **30 September 2027** and the first generation is withdrawn on **30 March 2028**; UK national annexes for EN 1992-1-1:2023 (March 2026) and EN 1993-1-1:2022 (July 2026) and the German NA to EN 1993-1-1 (April 2026) already exist; amendments prA1:2026 to both codes are in progress. ACI 318-25 was released 22 January 2025. SAP2000 v27 already ships EN 1992-1-1:2023 and ACI 318-25. Every code is selectable by edition; reports stamp the edition on every page (the most common plan-review comment is "outdated code").

| Step | Work | When |
|---|---|---|
| **E1** ✅ | **Edition-aware design architecture:** several editions of one code side by side, clause tags per edition, edition stamped in check sheets and reports, project-level code profile with an "out of date" warning. *Done (Phase 8):* `CodeEdition`/`DesignStandard` identifiers and a registry in `keystone-design/src/common/` through which the dispatch finds each edition's engine; the edition is stored per design in the model file (absent = the legacy edition, so old files are unchanged); traces carry their edition; check-sheet headers and the design results table show "AISC 360-16 LRFD" / "EN 1993-1-1:2005 + NDPs: recommended"; `DesignSettings::code_profile()` with superseded-edition warnings, shown as a note in the design preferences. Reports stamp it when W2 lands | Phase 8 (before any new edition) |
| **E2** ✅ | **NDP data pipeline:** nationally determined parameters as versioned data per edition and country, so national annexes arriving after 2027 load as data. *Done (Phase 8):* `data/codes/<code>/<edition>/<annex>.toml` with source, licence and revision, embedded at build time; the recommended sets of EN 1993-1-1:2005 and EN 1992-1-1:2004 equal the former built-in defaults bit for bit (tested); the preferences choose the NDP set, show where the values came from and which ones the project changed; `data/codes/README.md` says how to add an annex (UK/DE values only from the official documents) | Phase 8 |
| **E3** ✅ | **AISC 360-22** alongside 360-16: E4(d)/(e) bracing offset from the shear centre, F6/F7/F11 changes, G2.3 end-panel tension field; Chapter H interaction unchanged (from AISC's official comparison). *Done (Phase 8):* `steel::aisc360_22` registered beside 360-16; one AISC 360 implementation evaluates either edition (the calculation context carries the edition, the changed clauses branch on it), so 360-16 results are unchanged. Implemented from the 360-22 Specification and AISC's comparison: chapter E stress Fn; E4(d)/(e) with the bracing offsets ya/xa as member parameters (E4(f) not supported); F6-4 0.70; F7-2/F7-6 interpolation form; F7.3(c) slender HSS/box webs (Rpg·Fy·S, no flange local buckling); F7.4 and F11 renumbering with the 1.5/1.6 FySx caps; C2.3 Pns = Fy·Ae note for slender sections with an iterated τb; Table D3.1 HSS Cases 5/6 for both editions (`aisc360::shear_lag`); B4.1, G2.3 (no stiffened webs modelled) and Table A3.1 (data `data/codes/aisc360/2022/listed-materials.toml`) notes on the check sheet. Tests: hand calculations per changed clause (360-22 and 360-16 values), AISC Design Examples v16.0 E.1D, F.1-3B, F.7B, F.13 and I.13 reproduced, the verification building gives the same ratios in both editions (compact I-shapes and round HSS: no changed clause applies), screenshots of the 360-22 preferences and check sheet. The default edition stays 360-16; the note on 360-16 now says 360-22 is available. Open: the solver still takes Pns = Fy·Ag for τb (C2.3 of 360-22 asks for Fy·Ae of slender sections); the bracing offsets are not yet in the per-member overwrite panel | Phase 8 |
| **E4** | **ACI 318-25** alongside 318-19: φ in the compression-to-tension transition (21.2.2.3, affects column interaction), lower bound on Vc (22.5.5.1), perimeter-beam stirrups (9.7.7.1(c)), hooked and headed bar development, anchorage | H1 2027 |
| **E5** | **EN 1993-1-1:2022**: interaction by Method 2 in the main text (Method 1 lives on in CEN/TS 1993-1-101, an option for Germany), Annex C (mono-symmetric sections, torsion with bimoment), new lateral-torsional buckling curves, Class 3 elastic-plastic modulus, analysis methods M0–M5; UK and German NA data first | beta mid-2027, release before 30 Sep 2027 |
| **E6** | **EN 1992-1-1:2023**: shear without links and punching by the critical shear crack theory (control perimeter at 0.5·dv), new material strains, cracking model; UK NA data first | beta mid-2027, release before 30 Sep 2027 |
| **E7** | **EN 1990-1:2023 (+A1:2026)** combinations re-verified; **EN 1998-1-1/1-2** second generation (spectra, ductility classes, displacement-based method) | 2027–2028 |
| **E8** | Watch list, no code against drafts: ASCE 7-28 (expected 2028), next AISC 341 (2027); AISC 341-22/358-22 seismic detailing with Phase 10 | ongoing |

### Engineer workflow (beyond the solver)
From research on calculation submissions, plan checking and day-to-day practice.

| Step | Work | When |
|---|---|---|
| **W1** ✅ | **Reviewer-style model QA:** applied loads vs reactions per case with a hand-check estimate, mass participation, free joints and mechanisms, missing loads, unit sanity, support sanity; extends today's model check. *Done (Phase 8):* `Session::model_review()` (`keystone-session/src/review/`), Analyze > Model review… and `keystone review <model> [--json] [--markdown]`: equilibrium per static case against loads summed independently from the load definitions (forces and moments about the base centre, pass ≤ 0.01 %, fail > 1 %, lost joint loads named); load per floor area against plausibility ranges (dead 3–15, superimposed dead 0.5–6, live 1.5–10 kN/m², practice values, configurable), patterns without load, loads without a path, self-weight multipliers; mass × g against dead load (0.95–1.5), self weight counted twice in the mass source, cumulative mass participation against the usual 90 % target with the modes needed, torsional first mode; mechanisms, ill-conditioning and P-Delta with the joints linked; seismic V = Cs·W against the generated patterns and base shears, W5 indicators, wind patterns against the generator, gravity per column; model check summary, E and density plausibility, weight = mass·g, zero section properties, pinned joints, very short/long members, supports by type; deflection and drift results. Click selects and frames the objects; copy/save as Markdown | Phase 8 |
| **W2** | *Started (Phase 8): `Session::design_basis()`, the generated "Design criteria and assumptions" record (codes and editions with superseded-edition notes, seismic and wind code parameters, units, materials, sections, supports and constraints, load patterns with totals, floor load areas, cases, combinations, mass source, analysis options and solver, design settings, modelling assumptions), Markdown or text, in the model review window and `keystone review --markdown`.* **Calculation package export** (spec from the IStructE calculation-model certificate and the Massachusetts review guide: design criteria statement, inputs/assumptions/outputs record, checker workspace with category, independence, depth and sign-offs, representative independent calculations): cover, index, design basis and assumptions, code editions, list of every element covered, check sheets with clauses, revision pages and cloud marks | Phase 9 |
| **W3** | **Compare two model versions:** changed geometry, loads, sections and the resulting changes in reactions, ratios and drift (BIM tools compare models; analysis programs don't) | Phase 9 |
| **W4** | **Named revisions:** snapshots with a change reason, linked to the calculation package's revision pages; a response-letter helper listing affected pages after a re-run | Phase 9 |
| **W5** | **Code-trigger flags:** irregularities, redundancy, torsion, soft storey, fed into the calculation package. Started: torsional ratio δmax/δavg (with Ax) and storey stiffness ratios from the generated seismic cases, shown as indicators in the seismic dialog | Phase 8 (with seismic loads) |
| **W6** | **"Explain this result" and learning mode:** what produced a number, hand-check formula, expected range; optional "estimate first" mode for students | Phase 9 |
| **W7** | **Independent-check mode:** checker's view with spot-check list, hand-check templates and sign-off fields | Phase 9–10 |
| **W8** | **Rebar output:** reinforcement per member and zone, schedules and bar-bending tables with cover, laps and anchorage as inputs | Phase 9–12 |
| **W9** | **Quantities and embodied carbon:** steel tonnage, concrete volume, rebar weight, GWP from per-material factors and EPD data; later a CO₂ optimisation target (RFEM has one; ACI 318-25 adds a sustainability appendix; SE 2050) | quantities Phase 9, carbon after |
| **W10** | **Design-intent notes** on objects (engineering judgement), printed in the calculation package | Phase 9 |

### Regional (Saudi Arabia, Egypt, Gulf, Iraq)
| Step | Work | When |
|---|---|---|
| **R0** | **Permission before publishing** (decision 0006: implementation may proceed now; no release before permission): SBC is copyrighted (Arabic free, English sold; reproduction needs the National Committee's written permission); ask the SBC National Committee and HBRC (Egypt) what a commercial program may implement, and take legal advice | **release blocker** |
| **R1** | Edition-selectable SBC (2018 and 2024; 2024 mandatory for permits from 30 Jun 2025) and ECP 203 (6th update 2025, 7th in preparation). **Source documents:** the free Arabic SBC is a partial translation not for design; the binding English Code Requirements are paid (about SAR 400–450 per code, DRM viewer only) and must be bought; ECP codes are sold by HBRC | framework with E1; values after the documents are bought |
| **R2** | SBC 301 loads: city-based seismic and wind parameters and combinations (engineers write their own ETABS add-ons for this today) | Phase 8 |
| **R3** | SBC 304 concrete design (ACI-based with Saudi modifications) including durability and exposure checks (hot climate, sulfates, chlorides, sabkha) | Phase 8–12 |
| **R4** | ECP 203 concrete and ECP 201 loads/seismic as their own modules (never aliased to BS or ACI: different strain limits and factors) | Phase 12 |
| **R5** | Flat-slab design and punching (SBC 304 / ECP 203); raft and piled-raft foundations with soil springs (sabkha and weak soils drive Saudi foundation design) | Phases 8–12 |
| **R6** | Regional libraries: local steel sections, metric rebar sizes and grades. Status 2026-10-16: the section library and its user import are in place; no Gulf or Saudi section table with a licence allowing redistribution exists (local mills roll EN/BS profiles and publish copyrighted catalogues), so regional sections come by user import or a producer's permission; rebar sizes and grades still to do | Phase 8 (section library done; permission and rebar open) |
| **R7** | Gulf and Iraq: UAE (ACI/ASCE/IBC with Dubai's wind-factor rules), Qatar QCS 2014 seismic, Iraqi seismic code ISC 2014; later SBC's new steel-seismic and GFRP-bar codes | Phase 12+ |
| **R8** | Field research: Arabic engineering communities (YouTube, Facebook, Telegram), submission formats (Balady platform, technical inspection companies), pricing | before the regional beta |

### Usability and reliability (from engineer feedback)
| Item | Work | When |
|---|---|---|
| **U1** ✅ | **Autosave and crash recovery:** periodic background save to a recovery file, restore offer after a crash, atomic saves (already), never a corrupt model. Done: `keystone_session::recovery` writes `.<name>.ksm.recovery` beside the model (or the per-user recovery folder for unsaved models) at most every 60 s while there are unsaved changes, atomically from a background thread; the app offers Restore / Discard on opening or start-up; deleted on save and close; the CLI never writes one | Restructure / early Phase 8 |
| **U2** | **Specific error messages:** every analysis, design and import error names the objects involved, the likely cause and a fix (select them, open the dialog); instability messages show the mechanism | Phase 8, then every phase |
| **U3** | **Fast onboarding:** guided first model, example models per typical job, searchable command palette, in-app help per dialog, consistent tool placement | Phase 9 |
| **U4** | **Results that scale:** keep base case results and compute combinations and envelopes on demand with a cache, instead of storing full results per combination; never write results into the model file unless asked | Phase 8 (with P2/P3) |
| **U5** | **Design with hundreds of combinations:** real progress, cancel, enumeration and envelope modes without losing deflection results; parallel per member. *Progress (P3):* members are designed in parallel (bit-identical results) and runs keep no per-member calculation records, so a 48,000-member steel design takes 0.16 s and no extra memory. Open: progress and cancel for design runs (today a run reports only when it has finished), enumeration and envelope modes | Phase 8 |
| **U6** ✅ | **Performance report:** an exportable, anonymised profile (model size, timings per stage) users can send without sharing the model. Done: Tools > Performance report… (counts, equations, timings of the last analysis and design, peak memory; copy as JSON or save), built by `keystone_session::profile`, which the benchmark suite shares | Restructure (with P1) |
| **U7** | **Show loads for every combination type** in the graphic view | Phase 9 |
| **U8** | **Import with a report:** every import (CSV, DXF, IFC, `.s2k`/`.e2k`) lists what transferred, what was skipped and why, with repair suggestions; no silent failures | Phase 9 |
| **U9** | **Independent units:** choose force, length, stress and temperature units separately (presets stay) | Phase 9 |
| **U10** | **Light mode for small jobs:** quick beam/frame templates and a simplified workflow so a two-storey frame doesn't feel like a skyscraper project | Phase 9 |
| **U11** | **Work alongside existing tools:** SAP2000 `.s2k` and ETABS `.e2k` import (where technically and legally possible), result table export, so firms can add Keystone before replacing anything | Phase 9 |
| **U12** | **Stable API with versioning and a changelog** (Python API) | Phase 9 |
| **U13** | **Arabic interface and bilingual reports (right-to-left):** validate demand with engineers in Saudi Arabia and Egypt first | after Phase 9, if confirmed |
| **U14** | **Language and spelling preference:** all interface and report text in one translatable text system; English (UK) and English (US) spellings (storey/story, colour/color, optimise/optimize; code terms follow the selected design code, e.g. ASCE 7 "story drift"), and the base for Arabic (U13) | text system with Phase 9 reports; US spelling option right after |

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
- Timber, glass, layered and membrane structures (RFEM's reputation for special structures) as a differentiator after the building core; mass timber demand is growing (IBC 2024 tall timber types, EN 1995-1-1:2025 codifies CLT).
- Performance-based seismic design with a low-friction nonlinear response-history workflow (rarely used today because it is cumbersome).
- openBIM: IFC 4.3 (ISO 16739-1:2024) structural analysis entities, Speckle and Grasshopper links after the Python API.
