> Audit of Keystone's windows against RFEM 6 and SAP2000, 2026-10-16, after the first tester session (grid and materials feedback). Paraphrased; sources cited.

# Keystone modelling and definition UI audit against RFEM 6 (primary) and SAP2000 (secondary)

Date: 2026-10-16. Branch `phase8` (HEAD b0c7b55). Read-only audit; no project files changed.

## Sources

**Keystone code read:**
- `layout/commands.rs` and `layout/menus.rs`
- dialogs: materials, grid, new_model, frame_sections, section_library, shell_sections, load_patterns, load_cases, combinations, combo_wizard, analysis_options, notional_loads, wind_loads (labels), spectra and time_functions (labels)
- `panels/inspector.rs`, the navigator tree, `design/windows.rs` (preferences)
- core: `properties/material.rs`, `loads/*`, `model/grid.rs`, `units.rs`, `templates/mod.rs`
- `keystone-loads` combinations
- `data/` README and SOURCES files, `docs/roadmap.md`

**Screenshots viewed** (`target/baseline/shots/`): 02, 05, 07, 09, 10, 11, 20, 21, 39, 53b, combo_wizard_01, design_04, design_18, props_01, nav_02, nav_11, te_11, section_library_01, seismic_03.

**Gap in the screenshots:** none show materials, load patterns, load cases (except the time history case), combinations, analysis options or grid. Those were audited from code only.

**RFEM 6 manual pages.** All were fetched live on 2026-10-16. Base URL `https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/` plus the ID:
- 000034 Materials; 000077 Material library
- 000035 Cross-sections; 000078 Section library
- 000036 Thicknesses
- 000006 Nodal supports; 000051 Member hinges
- 000221 Building grids
- 000366 Base data; 000021 Standards I; 000369 Settings
- 000014 Units and decimal places
- 000250 Load cases; 000251 Actions; 000252 Design situations; 000253 Action combinations
- 000245 Combination base; 000254 Load combinations; 000256 Combination wizard; 000261 Result combinations
- 000255 Static analysis settings
- 004065 Result table manager; 001107 Values on surfaces
- 000269 Member loads

**RFEM dynamic analysis manual** (`…/online-manuals/rfem-6-rstab-9-dynamic-analysis/` plus the ID): 000359 and 000330 (modal settings, masses), 002685 (mode selection), 002687 (spectra).

**SAP2000 help:** `https://docs.csiamerica.com/help-files/sap/` plus the path cited, taken from `docs/research/sap2000-inventory.md`.

**Effort scale:** S = under a day of agent work; M = 1–3 days; L = more than 3 days or needs an owner decision.

---

## 0. The pattern behind the two findings already reported

**Keystone is a SAP2000/US-default program wearing an RFEM-style shell.** Every default is American:
- A992 steel: fy 345 MPa, fu 450 MPa, E 200 GPa.
- Concrete: E = 4700√f'c, f'c labels, 2400 kg/m³.
- 1.4D and 1.2D+1.6L template combinations.
- AISC 360-16 as the steel code.
- SAP2/3 axis names.

**Nothing at model creation asks which standards apply.** Our tester prefers RFEM, so he probably works to Eurocodes. He will meet these US defaults in every window.

**RFEM decides this up front, once per model** (Base Data → Standards I, 000021): one standard group plus National Annex drives the action categories, the combination rules, the material and section libraries and the design codes.

The single most valuable fix is a **project "Standards" choice in New model**. It should feed the defaults of every window audited below. That is P1-1.

---

## 1. Inventory: Keystone windows an engineer touches in a building job

| Workflow | Keystone entry point | Form |
|---|---|---|
| Start | File › New model… | Dialog: units preset, 5 templates (uniform bays only) |
| Grid | Define › Grid… | 3 comma lists of absolute ordinates (X, Y, Z); no labels |
| Materials | Define › Materials… | List + form; Add steel / concrete / aluminum; no library |
| Frame sections | Define › Frame sections… (+ Add from library…, CSV import) | 10 parametric shapes; dimensions in model length units; property grid; no drawing in this window (the library window has one) |
| Shell sections | Define › Shell sections… | Shell / Membrane / Plate, thickness, 2 stiffness modifiers |
| Supports | Assign › Joint supports (4 presets); inspector "Restraints" and "Springs" | Per-DOF checkboxes |
| Releases | Inspector "End releases" (P V2 V3 T M2 M3 checkboxes) | No named types; no partial fixity |
| Local axes, insertion point, modifiers | Assign › … dialogs | OK |
| Load patterns | Define › Load patterns… | Name, Type (US list), self-weight multiplier |
| Loads | Inspector panel only (Assign menu says "Releases, springs, masses and loads: inspector panel") | Frame: uniform, trapezoid, point force, temperature; relative distance. Area: uniform, temperature. Joint: 6 components |
| Load cases | Define › Load cases… | Static (pattern × factor, P-Delta opt-in), modal (n modes), RS, TH |
| Combinations | Define › Load combinations… (+ "Add basic US/Eurocode combos") | Items × factor; Linear / Envelope / Abs / SRSS |
| Combination wizard | Define › Combination wizard… | EN 1990 / ASCE 7-22 categories per case, NDPs, ψ table, preview; good |
| Generators | Define › Seismic, Wind, Notional (AISC only), Floor load areas | Good, with calculation traces |
| Spectra, time functions | Define › … | EC8, ASCE 7, user; plot |
| Analysis options | Analyze › Analysis options… | DOF presets, stations, solver, global P-Delta, mass source |
| Design preferences | Design › Steel/Concrete preferences… | Code, edition, NDP set, defaults; per-member overwrites in properties |
| Results | Display menu, navigator Results tab, Results tables, table editor | Values without units, 6 significant figures |
| Navigation | Navigator (Data / Display / Views / Results), properties panel, table editor | Strong |

**What is already better than many tools:**
- The combination wizard (preview, NDP and ψ tables, 6.10 / 6.10a,b).
- The seismic and wind generators with calculation traces.
- Model review, rule-based selections and the table editor.
- The section library with computed-versus-tabulated comparison.

**Most of the gaps below are about defaults, units, presets and persistence, not missing engines.**

---

## 2. Prioritised gaps

### P1: an engineer would stop or be confused in a first session

#### P1-1. No project standards and region choice; everything defaults to US practice
**Now:**
- `new_model.rs` asks only for units and a template.
- Templates create:
  - `Material::steel("STEEL", 345e6, 450e6)` (A992).
  - `Material::concrete("CONC", 28e6)`.
  - Combinations 1.4D, 1.2D+1.6L and ENVELOPE, even with kN-m units (`templates/mod.rs:37-72`; shown in the nav_11 results list).
- The steel design default is AISC 360-16 (props_01).

**RFEM:**
- Base Data has a Main tab: name, model type 2D/3D, initial building grid (4 presets).
- It also has a Standards I tab: one row per standard group with National Annex and Edition. Rows cover load case classification and the combination wizard, the load wizards, and one design code per material. An Edit button shows the γ and ψ factors (000366, 000021).
- Unit templates are metric or imperial (000014).

**SAP2000:** the New Model form has units and templates. Code-dependent defaults (material library region, design codes) come from Options › Preferences (`Menus/Options/…`).

**Fix:** add a "Standards" step to New model:
- **Region preset** (Eurocode CEN / EC + UK NA / US ASCE 7 + AISC/ACI / later SBC, ECP).
- **Combination standard and National Annex.**
- **Steel and concrete design codes.**
- **Units preset.**

Store it on the model as `model.standards`. Use it for:
- default materials (S355 / C30/37 / B500B against A992 / 4 ksi / Gr 60);
- template combinations (run the wizard rather than hard-coded 1.4D);
- pattern categories;
- design preferences;
- spectrum type in the seismic dialog;
- axis naming (see P2-14).

Show it read-only in the title or status bar. Make it editable later in a "Model settings" window (RFEM's Base Data).

**Effort:** M.

#### P1-2. Materials: no standard grades; Eurocode values are wrong by default (engineering red flag)
**Now** (`materials.rs`, `properties/material.rs`):
- Three buttons: Add steel (345/450 MPa, E 200 GPa, α 1.17e-5), Add concrete (f'c 28 MPa, E = 4700√f'c, ρ = 2400 kg/m³), Add aluminum.
- The concrete label is "f'c" (ACI); the steel labels are "Fy" and "Fu".
- The mass-density unit shows "kN-s²/m^4" (`units.rs`), not kg/m³.
- `data/materials/` is empty.
- Edits live in a draft. Selecting another material or closing the window without pressing Apply **silently discards them**.

**Engineering red flags for a Eurocode user:**
- **Concrete E.** 4700·√30 = 25.7 GPa, but EN 1992-1-1 Table 3.1 gives Ecm = 22·(fcm/10)^0.3 = 32.8 GPa for C30/37. Lateral stiffness is about 22 % low: drifts about 28 % high and periods about 13 % long, so seismic base shear also shifts.
- **Concrete self-weight.** 2400 × 9.81 = 23.5 kN/m³, but EN 1991-1-1 Table A.1 gives 25 kN/m³ for reinforced concrete. Slab self-weight is 6 % low. The screenshot shows 4.707 kN/m² for a 200 mm slab instead of 5.0.
- **Steel.**
  - E = 210 GPa and α = 12×10⁻⁶ /K in EN 1993-1-1 3.2.6.
  - S355 fu = 490 MPa (t ≤ 40 mm, EN 1993-1-1 Table 3.1).
  - fy must drop for thick parts (335 MPa for 40 < t ≤ 80 mm). The EN 1993 checks read `sec.fy` with no thickness rule, which is unconservative for HEM / heavy UC flanges.

**RFEM:**
- Typing "S355" or "C30/37" in the Name field pulls the grade from the library. A Library button opens a 3-pane browser: Filter (region, material type, standard, with superseded standards hidden) → Series → Material, plus full-text search.
- Library materials are locked unless "User-defined material" is ticked.
- Tabs: Material properties (every value used in design), Stiffness modification, temperature-dependent properties (000034, 000077).

**SAP2000:**
- Add Material Property by Region / Standard / Type / Grade from the CSiMaterialLibrary (`Menus/Define/Material/Define_Materials`).
- Types: concrete, steel, aluminum, cold-formed, rebar, tendon.

**Fix:**
- Ship our own grade tables in `data/materials/`. Grade strengths are code facts entered clause by clause, as the `data/` rules already allow for NDPs:
  - EN 10025-2 S235 / S275 / S355 / S460 with thickness bands.
  - EN 1992 C12/15 … C90/105, with Ecm, fcm, fctm, εcu from Table 3.1.
  - B500A/B/C.
  - ASTM A992, A36, A500 Gr B/C, A572 Gr 50; ACI f'c 3–10 ksi; A615 Gr 60/80.
- Add an "Add from library…" picker (Region › Standard › Type › Grade, search box) and a type-to-match Name field.
- Make code-dependent defaults follow P1-1.
- Rename labels per code: fck / fyk / fu (EC) against f'c / Fy / Fu (US).
- Show mass density in kg/m³ (t/m³) in SI presets.
- Add a "Rebar" grade that design preferences reference instead of a bare fyk number.
- Replace the silent draft loss with OK / Cancel / Apply, or a "discard changes?" prompt. The same draft pattern exists in sections, shell sections, cases and combinations.

**Effort:** M (data + picker), S (labels and defaults).

#### P1-3. Frame sections: no standard rolled profiles ship (owner decision needed)
**Now:**
- The library has only Keystone's own solid bars (RD/SQ/FL).
- AISC and European tables are user-imported, deliberately, for licence reasons (`data/SOURCES.md`).
- Template sections are "COL", "BEAM", "PIPE", invented I-shapes in metres.

**RFEM:**
- Typing "ipe 240" in the Name field lists IPE 240 under each standard.
- The library has a grid of shape buttons, series sorted by standard, manufacturer and region, favourites, and a "Presetting rolled section" button for parametric shapes (000035, 000078).

**SAP2000:** ships AISC, Euro, BS and other section databases (`Section_Properties/Frame_Sections/Frame_Section_Databases`).

**Impact:**
- The first thing a Eurocode engineer types is "IPE 300" or "HEB 200". Today the answer is "import a table you are licensed to use".
- Most engineers do not have a CSV of EN 10365 and will stop here.

**Options for the owner (this is a business and legal call, not a coding one):**
- (a) Obtain a licence (ArcelorMittal, a national standards body or AISC).
- (b) Build our own table from facts: the dimensions h, b, tw, tf, r of each profile, keyed in independently, with properties computed by Keystone. The EU sui generis database-right risk recorded in SOURCES.md applies, so get legal advice.
- (c) A guided first-run "Get section tables" flow: links to the free AISC database and the ArcelorMittal catalogue, the converter already built, and a one-click import into the user library. Add a type-ahead Name field over whatever tables are present.

(c) is S–M and should be done regardless. (a) and (b) are owner decisions.

**Effort:** S–M for (c); L for (a) or (b).

#### P1-4. Units of section data and results are unreadable
**Now:**
- Section dimensions use the model length unit. The dialog shows "Flange thickness 0.019 m" (11_sections_dialog).
- Properties show as `2.41868e-4 m^4` and `1.49647e-6 m^4`.
- Displacements show in metres with scientific notation: `-1.94533e-5`, `-0.00100401` (09_tables).
- Rotations show in rad.
- Graphic labels have 6 significant figures and **no units**: `-25.2931`, `Fx=4.82894 Fy=-2.4476 Fz=237.141` (05_moment_m3, 07_reactions).
- `fmt_num` switches to `e` notation below 1e-3.
- There is no Displacement quantity: everything is Length.
- Independent units are deferred to Phase 9 (U9).

**RFEM:**
- "Units and Decimal Places": per category (including separate section dimensions, section properties, displacements and rotations) choose unit and decimals.
- Metric and imperial templates; a "0,00" button in almost every dialog (000014).
- Table extremes are colour-coded (004065).

**SAP2000:** Options › Set display units, then "Displacement" and "Section dimensions" separately in the Advanced units form [unverified form name].

**Fix (cheap and very visible):** add quantities `SectionDimension`, `SectionProperty`, `Displacement` and `Rotation` with their own units in each preset:

| Quantity | SI presets | US presets |
|---|---|---|
| Section dimensions | mm | in |
| Section properties | cm², cm⁴, cm³ (or mm⁴×10⁶) | in², in⁴, in³ |
| Displacements | mm | in |
| Rotations | mrad | rad |

Also:
- Use fixed decimals per quantity, not significant figures, and never `e` notation in the UI (keep full precision in CSV).
- Put units on every viewport label, or one "Units: kN, kNm" caption in the diagram title.
- Pull U9 "independent units" forward from Phase 9 to now, at least as a per-quantity table.

**Effort:** M.

#### P1-5. Grid dialog is far weaker than RFEM's (already reported; detail for the fix)
**Now:**
- `grid.rs` has three comma-separated lists of absolute ordinates, silently sorted and de-duplicated.
- No labels, no `n*spacing` syntax, no spacings (only absolute values), no preview.
- `GridSystem` has only `x`, `y`, `z` vectors, so labels are always automatic A, B, C / 1, 2, 3.
- New model offers uniform bays only.

**RFEM (000221):**
- Coordinates as first value plus pattern "4*5000" ("four more lines at 5,000"), with a tooltip explaining the syntax.
- Auto labels, editable.
- Origin at a node, at typed coordinates or picked.
- Lock, show lines / points / labels / dimensions, line extensions, specific grids (inclined, cylindrical, rotated).
- 4 preset grids offered in Base Data.

**SAP2000:**
- Quick Grid Lines (number and spacing per direction).
- Define Grid System Data as a spreadsheet: Grid ID, ordinate, line type, visible, bubble location, with "Display grids as Ordinates / Spacing" (`Menus/Define/Coordinate_Grid_System/*`).

**Fix:**
- A table per direction with columns Label | Spacing | Ordinate (edit either; the other updates), plus Visible and bubble end.
- An "Add n × spacing" row helper, and accept "3*6, 4.5" in a text box.
- A live plan/elevation preview with dimensions.
- Story table for Z (name, height, elevation), linked to Storeys.
- New model: the same table, so non-uniform bays are possible at creation.
- Model change: `GridSystem` gains labels and visibility; keep the old files readable.

**Effort:** M. (A worktree may already be on this. Check before assigning.)

#### P1-6. Load patterns: US-only types, no Eurocode action category, ψ factors invisible, wizard settings not saved
**Now:**
- `PatternType` is Dead / Superimposed dead / Live / Roof live / Snow / Wind / Seismic / Temperature / Other / Notional.
- The EN 1990 imposed category (A–H) and snow altitude exist **only inside the combination wizard's in-memory rows** (`combo_wizard.rs` `Row`). They are not saved in the model.
- On the next session the wizard re-defaults every Live to "Imposed B offices". "Replace generated" then silently regenerates with category B even if the engineer chose A, E or C last time. ψ for C/D/E (0.7/0.7/1.0 ψ0; 0.6/0.6/0.8 ψ2) differ from B, which matters for quasi-permanent SLS and seismic mass.
- New patterns get type Other with self-weight 0.

**RFEM:**
- The action category is chosen on the load case itself, with the standard named in the header (e.g. "Imposed loads – category A: domestic, residential areas").
- ψ and γ are not editable in the case. They show in the Action Combinations tab with columns Factor | Name | Leading | γ | ψ (000250, 000253).
- Actions group cases as Simultaneously / Alternatively / Differently; wind cases are always alternative (000251).
- Design situations are saved objects, preset as 1 ULS + 3 SLS for EN 1990 and 2 for ASCE 7 (000252).

**SAP2000:** the pattern type (Dead, Super Dead, Live, Reduce Live, Quake, Wind, Snow, …) drives the auto design combos (`Load_Pattern/Define_Load_Patterns`).

**Fix:**
- Store the action category on the pattern (or case) in the model. Offer the category list of the project standard (P1-1): EN gives G, P, QI A…H, Qs (≤1000 m / >1000 m / Nordic), Qw, QT, AE, A; ASCE 7 gives D, L, Lr, S, R, W, E.
- Show ψ0/ψ1/ψ2 read-only next to the category in the pattern dialog.
- Default the self-weight multiplier to 1 for the first permanent pattern and 0 otherwise. Warn inline when the sum over patterns ≠ 1 (model review already checks this; surface it in the dialog).
- Save the wizard's design situations and options in the model, as RFEM does: "combination wizard settings" stored, with Regenerate when cases change.
- Add an "Actions" grouping: simultaneous / alternative, for Live pattern arrangements and multiple wind directions.

**Effort:** M.

#### P1-7. "Add basic US / Eurocode combos" buttons and template combinations are code-incorrect (red flag)
**Now:** `combinations.rs::generate_combos` puts every Live, Roof live **and Snow** case into one combination at full factor:
- EC: 1.35G + 1.5·(all Q together), with no ψ0 and no leading-action rule.
- US: 1.2D + 1.6·(L + Lr + S). ASCE 7 2.3.1 combination 2 is 1.2D + 1.6L + 0.5(Lr or S or R).

Templates always add 1.4D and 1.2D+1.6L.

**Fix:**
- Delete the two buttons and point to the wizard: "Generate from standard…".
- Make templates call the wizard with the project standard from P1-1.

**Effort:** S.

#### P1-8. Concrete design "cover" means axis distance (red flag)
**Now:**
- Concrete preferences fields "Cover to top bars", "Cover to bottom bars" and "Side cover" are defined in the tooltip as the distance to the **centre** of the bars (`design/windows.rs` ~l.531-535).
- Engineers enter nominal cover cnom (to the link surface, EN 1992-1-1 4.4.1, or ACI clear cover).
- Typing "30 mm" overstates d by roughly φlink + φ/2 ≈ 18 mm, which is unconservative in flexure and shear.

**RFEM:** concrete cover is entered as cnom per member or surface in the concrete design add-on [unverified page ID; standard practice].

**Fix:**
- Input "Nominal cover cnom (to links)", link diameter and bar diameter.
- Display the derived axis distance and d.
- Migrate old files by keeping their values as axis distances, flagged.

**Effort:** S.

#### P1-9. Loads are hard to find; no load dialog; frame point moments missing
**Now:**
- The Assign menu has no load commands. A note says "Releases, springs, masses and loads: inspector panel".
- In the properties panel, "Assign tools" is collapsed (02 and 39 screenshots).
- Frame loads: uniform, trapezoid (relative positions only), point force (relative), temperature.
  - No point moment.
  - No absolute distances.
  - No "projected length" for global loads on inclined members (snow and roof loads on rafters must be pre-multiplied by cos α by hand).
- Area loads: uniform and temperature only.

**RFEM member load dialog (000269):**
- Load types: force, moment, temperature, ….
- 12 distributions: uniform, total, concentrated 1 / n× / 2×2 / 2×, trapezoidal, tapered, parabolic, varying, varying in Z.
- Directions XL/YL/ZL (true length) and XP/YP/ZP (projected).
- % or absolute toggle for distances, a live sketch, and "Apply & Next".

**SAP2000:** Assign › Frame Loads › Distributed / Point, with relative or absolute distance and global projected options (`Menus/Assign/Frame/…`).

**Fix:**
- Assign › Joint loads… / Frame loads… / Area loads… open a load dialog. It can be the inspector form in a window, with a sketch.
- Add a point moment, an absolute/relative toggle and a projected-length checkbox for global directions.
- Area loads: linearly varying (hydrostatic soil or water on walls); see P2-6.

**Effort:** M.

---

### P2: expected professional feature missing

#### P2-1. Frame section definition depth
**Now:**
- 10 shapes, no root radius, no section drawing in the Frame sections window.
- Properties are shown in m-units (P1-4). No statistics (members using it, total weight).
- No mirror or rotation of the section, no asymmetric (welded) I, no double channel, no cold-formed C / Z / hat.
- No concrete T / L beams (for slab-beam action), no tapered or haunched members.
- The README measures J −3 % mean / −19 % worst for W shapes and minor-axis properties of sloped-flange shapes up to +34 % off.

**RFEM (000035):**
- Section values tab (A, Ay, Az, IT, Iy, Iz, Iω, α).
- Drawing that highlights points and lines.
- Statistics tab with "Total weight".
- Rotation α′ / mirror; manufacturing type (drives buckling curves).
- Parametric thin-walled / massive sections, built-up combinations.

**SAP2000:** I, channel, tee, angle, double angle, double channel, box, pipe, circle, rectangle, trapezoid, cold-formed C / Z / hat, built-up I with cover plates, precast I/U, non-prismatic, Section Designer (`Frame_Sections/*`).

**Fix:**
- Add the root radius `r` to I / C / T (fixes the J error and is needed for EC3 class c/t).
- Reuse the library window's outline drawing in the Frame sections window.
- Add a "Used by N members, total mass" line, an asymmetric I, double channel and cold-formed C / Z.
- Add a "Manufacturing: hot-rolled / welded / cold-formed / hot-finished" field. It replaces the global "Hollow sections: cold formed" preference in EC3 (design_04).
- Concrete T-beam: later, with Section Designer (Phase 8 roadmap).

**Effort:** M (r, drawing, statistics, manufacturing); L (new shapes, tapered).

#### P2-2. Shell sections and thickness
**Now:** Shell / Membrane / Plate, a thickness and two modifiers. No thin/thick (Kirchhoff/Mindlin) choice, no orthotropic (ribbed, hollow-core, composite deck), no variable thickness, no cracked-stiffness presets.

**RFEM (000036):**
- Types: Uniform, Variable, Layers, Shape Orthotropy, Stiffness Matrix, Wall shear-free.
- The name is generated from the parameters (e.g. "Uniform | d: 200 mm | C30/37").
- Mindlin is the default plate theory (000255).

**SAP2000:** shell thin / thick, plate, membrane, layered (`Area_Sections/*`).

**Fix:**
- Thin/thick option and an auto-name.
- Modifier presets with the cited source: "Cracked slab 0.25 / wall 0.35–0.7 (ACI 318-19 Table 6.6.3.1.1)" and "EN 1998-1 4.3.1(7) 0.5".
- Shape orthotropy for one-way ribbed slabs (later).

**Effort:** S (presets, name, thin/thick UI if the solver supports it); M for orthotropy.

#### P2-3. Supports
**Now:**
- 4 presets on the Assign menu: Fixed, Pinned, Roller (uz only) and Free.
- In the inspector, a separate "Restraints" checkbox row and a "Springs" section.
- No named support types, nothing in the navigator listing supports by type, no nonlinear (lift-off).

**RFEM (000006):**
- One "Nodal support" type object holds per-DOF fixed / spring / nonlinearity (fail if negative, etc.), coordinate system, "stiffness via fictitious column", and a symbol showing fixed DOFs.
- Types are listed in the navigator and assigned graphically.

**Fix:**
- Named support types (Fixed, Pinned, Roller X′/Y′/Z, user) combining restraint and springs, assigned from the Assign menu or navigator.
- A "Supports" node in the navigator with counts per type.
- A "fictitious column" helper (spring from the column's E·I/L).
- Nonlinear supports are Phase 10.

**Effort:** M.

#### P2-4. Member releases and hinges
**Now:**
- Checkbox grid P V2 V3 T M2 M3 per end, presets "Pinned both ends" and "None".
- No partial fixity springs, no named hinge types.
- No inline warning for unstable patterns (torsion released at both ends; the model review catches it later).

**RFEM (000051):**
- Member hinge types with a spring per component, nonlinear "fixed if positive N", plastic hinge.
- Advice to avoid huge or tiny springs.

**SAP2000:** releases with partial fixity springs (`Menus/Assign/Frame/Releases_Partial_Fixity`).

**Fix:**
- Partial fixity spring values.
- Named hinge types ("Pinned beam end: M2 + M3 released").
- An inline warning when T is released at both ends, or when V and M on the same axis are both released.

**Effort:** S–M.

#### P2-5. Load cases, modal, mass source
**Now:**
- Static cases have patterns × factors and a P-Delta opt-in.
- Modal cases have a fixed "Number of modes" (template 12). There is no target of 90 % mass participation and no inline participation readout.
- The template mass source is DEAD only. EN 1998-1 3.2.4 needs G + ψE,i·Q; ASCE 7 12.7.2 needs 25 % storage live, partitions and so on.

**RFEM:**
- Load case: To Solve, analysis type and settings per case, self-weight factors X/Y/Z, comment (000250).
- Modal settings: user-defined n, "Automatic, to reach effective modal mass factors", or "to maximum frequency". Mass matrix diagonal / consistent; mass conversion "Z-components of loads". The Selection of Modes tab shows f_me sums and cites EN 1998-1 4.3.3.3.1 (dynamic manual 000359, 002685).
- Masses can come from a "Seismic/Mass combination" design situation (000335).

**Fix:**
- Modal: "Number of modes: fixed / until Σ mass ≥ 90 % in X and Y (EN 1998 4.3.3.3.1 / ASCE 12.9.1.1) / up to f max". After the run, show Σ participation in the case list and the model review with pass/fail.
- Mass source: per-standard presets (EN: G + ψ2·φ·Q by category from P1-6; ASCE: D + 0.25·storage + partitions) with factors visible.
- Per-case description and "to solve" flag.

**Effort:** M.

#### P2-6. Load types an engineer needs early
**Missing, compared with RFEM 000269 and SAP2000 `R:p325-332`:**
- point moments on frames;
- partial uniform with absolute distances;
- projected-length loads;
- area loads varying linearly or hydrostatically (basement walls, tanks);
- support settlement (imposed joint displacement);
- temperature gradient through depth (ΔT top/bottom);
- strain / prestrain loads.

Several are in the Phase 8 roadmap list. Rank point moments, projected loads, hydrostatic area loads and settlements first.

**Effort:** M.

#### P2-7. Combinations window and wizard
**Now:**
- The manual window is a pick list per row × factor. No syntax input, no leading-action marker, no design-situation grouping.
- The wizard (combo_wizard_01) is good but:
  - Settings are not persisted (P1-6).
  - No EQU (Set A) or GEO (Set C) sets.
  - Separate response spectrum cases RSX and RSY are treated as alternatives. EN 1998-1 4.3.3.5.1 needs EEdx "+" 0.3EEdy (and vice versa) or SRSS when the directions are separate cases. This is fine only if both directions are in one RS case with the 100/30 directional rule; the template uses separate RSX / RSY.
  - No "reduce number of combinations" option.

**RFEM:**
- Syntax input "1.35*LC1 + 1.5*LC2".
- Leading action marked in Assignment.
- Combination names by action category ("1.35G + 1.50QI A + 0.75Qs").
- Result combinations with "+" / "or" operators and SRSS.
- Spectral settings "SRSS | Scaled Sum 30 %".
- Wizard options include favourable permanent and reduced combinations (000245, 000254, 000256, 000261; dynamic manual 002687).

**SAP2000:** Range Add combo; Add Code-Generated User Combos (`Load_Combination/*`).

**Fix:**
- Syntax line in the combinations window.
- Wizard: "Seismic directions: alternative / 100-30 / SRSS" for separate directional cases.
- EQU / GEO sets.
- Store situations (P1-6).

**Effort:** M.

#### P2-8. Response spectrum functions
**Now:**
- The EC8 function has ag, ground type, type 1/2, q (21_spectrum_ec8).
- No γI (the seismic loads dialog has agR and γI: inconsistent), no lower-bound factor β = 0.2, no elastic/design toggle with damping η, no vertical spectrum, no table of values.
- ASCE: SDS, SD1, TL; R and Ie go in the case scale (hint only).
- Time-function import has no record unit choice (g, m/s², cm/s²).

**RFEM (dynamic manual 002687):**
- Parameter table Description | Symbol | Value | Unit | Reference: agR, importance class → γI, ag, q, β = 0.2, S, TB, TC, TD (locked to ground type unless "Other").
- Design or elastic spectrum; horizontal or vertical.
- Period/frequency and lin/log diagram toggles.

**Fix:** add γI, β, elastic/design and vertical; a values table with copy; a "Reference" column citing the clause; and a record-unit selector at import. For ASCE, offer R, Ie and Cd in the function so the case scale stays 1.

**Effort:** S–M.

#### P2-9. Analysis options
**Now:** one global P-Delta definition (pattern × factor) that cases opt into; DOF presets; solver choice; mass source.

**RFEM (000255):** named static analysis settings: SA1 linear, SA2 second order P-Δ, SA3 large deformation, method, iterations, increments. Each case or combination picks one. The combination wizard defaults to second order for combinations.

**Fix, near term:** make P-Delta "per combination" clearer: a combination-level option that auto-builds the needed nonlinear case, explained in the UI. Also an imperfection hint for EC3 users (P2-12).

**Effort:** M (depends on solver work).

#### P2-10. Design preferences: terminology and definitions
- Steel EC3 preferences use y-y / z-z (design_04). Sections, releases, forces and the AISC overwrites use 2 / 3, I33 / I22, M3 (props_01). See P2-14.
- "Hollow sections: Cold formed" is global; it should come from the section's manufacturing type (P2-1).
- Concrete fyk and fywk are bare numbers in preferences. They should reference a rebar material grade (B500B / Gr 60) from P1-2.
- No thickness-dependent fy (P1-2 red flag).

**Effort:** S–M.

#### P2-11. Results display
**Now:**
- Labels at every station, overlapping (07_reactions), no units, 6 significant figures.
- No "extremes only" option.
- No on-screen sum of reactions against applied loads. Model review has the check, but it is not in the result view.
- The results panel lists cases and combinations but no legend or scale for frame diagrams.

**RFEM (001107, 004065):**
- Values: "Extreme values only", on grid / mesh points, filters.
- Table manager with colour-coded extremes, criteria filters and saved table sets.

**Fix:**
- Label modes: none / extremes per member / all.
- Units in the diagram caption.
- A "Σ reactions = Σ loads" line in the reactions view.
- Decimal settings from P1-4.

**Effort:** M.

#### P2-12. Eurocode imperfections and notional loads
**Now:** Define › Notional loads is AISC 360-16 C2.2b only (0.002·Yi).

**RFEM:** imperfection cases (sway and bow) linked into combinations (inventory §2.6, 000068).

**Fix:** EN 1993-1-1 5.3.2 equivalent sway imperfection φ = φ0·αh·αm as horizontal forces from the gravity patterns, so EC3 users have the equivalent of the AISC button. Reuse the notional-load generator.

**Effort:** S–M.

#### P2-13. Navigator coverage
**Now:** Structure (joints, frames, areas), Properties, Load definitions (patterns, cases, combinations), Functions, Design, Groups.

**Missing:** supports by type, releases by type, loads per pattern (with counts), storeys, section cuts, floor load areas, generated seismic and wind sets.

**RFEM:** the navigator lists every type object (support types, hinges, thicknesses) and loads per load case (000016).

**Fix:** add these nodes with the existing select / show-only menu.

**Effort:** M.

#### P2-14. Axis and force terminology is mixed in one model
**Now:** SAP names (U1 / U2 / U3, R1–R3, P / V2 / V3 / T / M2 / M3, I33 / I22, "Output case") sit next to Eurocode y / z names (ky (y-y), kz (z-z) in EC3 preferences).

**RFEM:** N, Vy, Vz, MT, My, Mz; ux, uy, uz, φx…; Iy (major), Iz.

**Fix:** a display-naming option tied to the project standard (P1-1), "EN: y / z, N, My" or "SAP: 2 / 3, P, M3", used consistently in dialogs, tables and labels. The U14 text system is the natural home; do a mapping table now.

**Effort:** M (cross-cutting).

#### P2-15. Dialog behaviour: Apply-only drafts
- Materials, sections, shell sections, cases and combinations lose unsaved edits when another list item is selected or the window is closed.
- RFEM uses OK / Cancel / Apply and "Apply & Next".

**Fix:** a shared list+form helper that prompts "Apply changes to X?" or applies on switch, plus an OK button.

**Effort:** S–M.

---

### P3: polish

- **Spelling and wording for EU users:** "Aluminum" → "Aluminium" under UK spelling (U14). "Story height" / "Stories" in New model, but "Storeys" elsewhere: one spelling. "Output case" → "Load case / combination".
- **Roller label:** the Assign menu "Roller support" restrains only the vertical translation. Say "Roller (uz only)" and offer roller in X′ / Y′ as RFEM does (000006).
- **Releases header:** say "ticked = released". RFEM hinges invert the support convention and say so (000051).
- **Auto-names** as RFEM does ("Uniform d 200 mm | C30/37", "1.35G + 1.50QI A"). Keystone already names wizard combinations this way.
- **Self-weight readout** in the shell section dialog (good); add the same "mass per metre" to the frame section dialog.
- **Units button in dialogs** (RFEM "0,00") once P1-4 exists.
- **"Apply & Next"** in load dialogs; "Copy" for materials (sections have it).
- **New model:** project info (name, description, engineer), model type 2D XZ / 2D XY / 3D (RFEM 000366; Keystone has DOF presets only in Analysis options).
- **Gravity constant:** Keystone uses 9.81 (fine). RFEM defaults to 10 m/s² (000369). Show it in model settings so an RFEM user comparing results understands a 2 % difference in mass conversions.

---

## 3. Engineering red flags (summary)

| # | Where | Issue | Effect |
|---|---|---|---|
| 1 | Material defaults | Concrete E = 4700√f'c used for every code | EC stiffness about 22 % low; drift, period and seismic forces off |
| 2 | Material defaults | Concrete 2400 kg/m³ → 23.5 kN/m³ against 25 kN/m³ (EN 1991-1-1 A.1) | Self-weight 6 % low |
| 3 | Material defaults / EC3 | Steel E 200 GPa (EC: 210), fu 450 (S355: 490), no thickness reduction of fy (t > 40 mm) | Small stiffness difference; **unconservative fy for thick flanges** |
| 4 | Combinations window | "Add basic US / Eurocode combos" put all Live, Roof live and Snow at full factor together; templates hard-code 1.4D and 1.2D+1.6L | Not code combinations; wrong code for EC users |
| 5 | Combination wizard | Imposed category and other settings not saved; reopen defaults Live → category B | Silent ψ change on regenerate |
| 6 | Combination wizard / RS | Separate RSX / RSY cases are alternatives; no 100/30 or SRSS of orthogonal components | Seismic demand under-combined (EN 1998-1 4.3.3.5.1; ASCE 12.5) unless the user puts both directions in one RS case |
| 7 | Concrete preferences | "Cover" is axis distance to the bar centre | Unconservative d if the engineer enters cnom |
| 8 | Mass source (templates) | DEAD only | Seismic mass low for EC (ψE·Q) and ASCE (storage live, partitions) |
| 9 | Modal case | Fixed 12 modes, no 90 % participation target or warning | Missed modes in RS analysis |
| 10 | Frame loads | No projected-length option for global loads on inclined members | Roof snow on rafters over-applied unless converted by hand |
| 11 | Units | Section properties in m⁴; displacements in m with e-notation; labels without units | Misreading (orders of magnitude) |
| 12 | EC8 spectrum | No γI and no β lower bound in the function (the seismic loads dialog has γI) | Inconsistent seismic input between ELF and RS |
| 13 | Section shapes | No root radius: J −19 % worst on W; minor-axis properties of sloped-flange shapes up to +34 % | LTB and torsion slightly off; minor-axis unconservative for S / C shapes |

---

## 4. Recommended order of fixes: parallel batches without file conflicts

**Sequencing rule:** Batch A lands first (core units and standards model fields, small). Then B–H run in parallel, each owning the files listed.

### Batch A: foundations (first, 1 agent, M)
**Covers:**
- P1-1: model-level standards. Add `model.standards`: region, combination standard + NA, design codes; serialised with defaults that keep old files unchanged.
- P1-4 core: new quantities `SectionDimension`, `SectionProperty`, `Displacement`, `Rotation` in `units.rs` with per-preset units; `fmt_num` replacement with fixed decimals per quantity.
- P2-14 mapping table for axis names (data only).

**Files:**
- `keystone-core/src/units.rs`
- new `keystone-core/src/model/standards.rs`
- `keystone-io/src/tables/results.rs` (formatter)
- `keystone-io` format migration
- `dialogs/new_model.rs` (Standards step) and `keystone-core/src/templates/*`, both shared with Batch B, so Batch A owns them

**Template changes (part of this batch):**
- default materials from the standards;
- combinations from the wizard;
- mass source preset.

### Then in parallel

**Batch B: materials (M).** Covers P1-2 and red flags 1–3:
- `data/materials/*.csv` (EN 10025-2 with thickness bands, EN 1992 Table 3.1, B500, ASTM, ACI) plus SOURCES rows;
- `keystone-library/src/materials/`;
- `dialogs/materials.rs` (library picker, type-to-match name, code labels, kg/m³, OK / Cancel);
- `properties/material.rs` (EC constructors: Ecm formula, 25 kN/m³, E 210 GPa);
- EC3 thickness-dependent fy hook in `keystone-design/src/steel/en1993/` (read-only use of the grade's bands).

**Batch C: sections (M).** Covers P2-1 and P1-3(c):
- `dialogs/frame_sections.rs` (drawing reused from `section_library.rs`, statistics, manufacturing type, mm / cm units);
- `dialogs/section_library.rs` (first-run "get tables" flow, type-ahead);
- `keystone-core/src/properties/section*` (root radius r for I / C / T; new shapes later).

Owner decision on (a) or (b) runs in parallel.

**Batch D: grid and New model geometry (M).** Covers P1-5:
- `dialogs/grid.rs`, `keystone-core/src/model/grid.rs` (labels, visibility), `viewport/grid.rs` (labels);
- grid table widget in `widgets.rs` (new function only);
- the New-model grid table goes in as a small follow-up edit after A merges `new_model.rs`.

Check the open worktrees first: the grid dialog may already be in flight.

**Batch E: actions, combinations (M).** Covers P1-6, P1-7, P2-7 and red flags 4–6:
- `keystone-core/src/loads/patterns.rs` (action category field);
- `dialogs/load_patterns.rs` (category, ψ readout, self-weight hint);
- `dialogs/combinations.rs` (remove basic buttons, syntax line);
- `dialogs/combo_wizard.rs` plus `keystone-loads/src/combinations/*` (persisted situations, 100/30 seismic, EQU / GEO).

**Batch F: loads input (M).** Covers P1-9 and P2-6 and red flag 10:
- `keystone-core/src/loads/frame.rs`, `loads/area.rs` (point moment, absolute distances, projected flag, linear / hydrostatic area load, joint displacement);
- solver load assembly for them;
- new `dialogs/loads.rs` (Assign › Joint / Frame / Area loads… with sketch);
- `panels/inspector.rs` load forms;
- Assign menu entries in `layout/menus.rs` and `commands.rs`. This is the only batch touching those two files, so put supports and releases menu entries (Batch G) here too or sequence them.

**Batch G: supports, releases, shells (M).** Covers P2-2, P2-3, P2-4:
- `dialogs/shell_sections.rs`, `properties/shell.rs` (thin / thick, presets, auto-name);
- new `dialogs/supports.rs` and `dialogs/hinges.rs` (named types), `model/joint.rs`, `model/frame.rs` (partial fixity);
- inspector restraint and release sections. These are in `panels/inspector.rs`, shared with F, so either F owns the whole inspector file or G goes after F.

**Batch H: dynamics and analysis (M).** Covers P2-5, P2-8, P2-9 and red flags 8, 9, 12:
- `dialogs/load_cases.rs` (modal target, to-solve, description);
- `dialogs/spectra.rs`, `dialogs/time_functions.rs` (record units);
- `dialogs/analysis_options.rs` (mass source presets);
- `keystone-solver` modal (auto modes to a mass target).

**Batch I: design preferences (S–M).** Covers P1-8, P2-10, P2-12 and red flag 7:
- `design/windows.rs`, `design/props.rs` (cnom + link and bar diameters → axis distance; rebar grade reference; manufacturing from the section);
- EC sway imperfection generator next to `keystone-loads/src/notional.rs` and `dialogs/notional_loads.rs`.

**Batch J: results and navigator (M), after A.** Covers P2-11 and P2-13:
- `viewport/labels.rs`, `viewport/results.rs` (label modes, units caption, Σ reactions);
- `tables/results_window.rs`;
- `panels/navigator/*` (supports, loads per pattern, storeys, cuts).

**Batch K: dialog behaviour and terminology (S–M), last.** Covers P2-15, P2-14 application and P3 items. It touches every list+form dialog, so run it after B–I have merged.

### Suggested order for the next tester session
1. A
2. B, E and D (what he already hit, plus the combination red flags)
3. C(c), F and I
4. H, G and J
5. K
