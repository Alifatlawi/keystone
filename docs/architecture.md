# Keystone architecture and restructure plan

Keystone will grow from about 70k lines today to several hundred thousand: more analysis types, many design codes, loads by code, reports, an iPad app and a Python API. This document fixes the structure that growth goes into, the rules that keep it healthy, and the steps that move today's code there.

Status (2026-10-16): **restructure complete** (steps 0–8; the remaining CI work of step 9 continues separately). Done: step 1 (keystone-design by material and code), step 2 (keystone-solver), step 3 (keystone-core by concept; keystone-loads with combinations and notional loads; keystone-library skeleton), step 4 (keystone-io), step 5 (keystone-app split into dialogs, tables, panels, viewport, drawing and design folders), step 6 (keystone-render), step 7 (keystone-session, used by the desktop app, the CLI and the iPad bridge) and step 8 (`data/` with its sourcing rules, the `verification/` runner with expected results; the session gained autosave with crash recovery and the anonymised performance report). The temporary compat re-exports of the old module paths are removed: every crate imports from the new paths. The trees below show the code as it is; "later" marks what is planned but not there yet.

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
    keystone-library/        built-in section and material libraries (table formats, loaders, search)
    keystone-loads/          (new) load generators by code: combinations, notional, seismic, wind, snow
    keystone-solver/         elements, assembly, equation solvers, analysis types, results
    keystone-design/         member design by material and code, traces, optimisation
    keystone-io/             .ksm format + migrations, tables, import/export
    keystone-session/        (new) model + undo history + results + design state + commands
    keystone-render/         (new) wgpu scene, meshes, picking, colours (shared by desktop and iPad)
    keystone-report/         report model, page layout, PDF and Word (.docx) export (Phase 9)
    keystone-app/            desktop UI (egui) only
    keystone-cli/            command line
    keystone-ffi/            Swift bindings (UniFFI) for the iPad app
    keystone-python/         (Phase 9) Python API (pyo3)
    keystone-bench/          benchmark suite (generated models, timings in bench/history.jsonl)
  apps/
    ipad/                    Xcode project, SwiftUI app
  data/                      section tables, material tables, code tables (with SOURCES.md and licences)
    codes/                   NDP sets per code edition: <code>/<edition>/<annex>.toml (README.md: how to add an annex)
  verification/              benchmark models + expected/<model>.json; runner: keystone-session/tests/verification.rs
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
  ids.rs, pvec.rs, units.rs, expr.rs (numeric expressions of input fields and table cells)
  model/        mod.rs (Model), table_sets.rs (TableSet, TableFilter: named table sets, P9-2), joint.rs, frame.rs, area.rs, area_edges.rs (AreaEdge, LineSupport,
                LineHinge, EdgeAxes, presets; Model::set_area_edge / edge_targets /
                inherit_area_edges), area_mesh.rs (AreaMesh, MeshMethod:
                analysis-time meshing settings per area and as the model default), grid.rs (GridSystem:
                the global grid's x/y/z ordinates plus LineStyle labels, hidden lines and bubble ends
                found by ordinate, and further GridDef systems: name, origin, rotation about Z,
                `tilt` (inclined Cartesian grids: about the turned Y′ and X″; `axes`, `z_dir`,
                `level_lines` on the system's own levels), Cartesian or cylindrical lines; also the
                user coordinate systems (`user_axes`, `csys` / `csys_names` for the cursor);
                parse_pattern / parse_bays "0, 4*6, 7.5", plan lines and arcs, line planes for views
                (`GridPlane::v` = normal × u), glue_joints; files without the new data are written
                exactly as before), coord_system.rs (CoordSystem: named origin and angles Z, Y′, X″,
                `GridSystem::coordinate_systems`; `system_rotation`, UserAxes; `Model::load_axes`,
                `joint_load_values`, `rename_load_system`, `load_system_users`,
                `missing_load_systems`), options.rs,
                axes.rs (frame and joint local axes, AxesReference, CardinalPoint, InsertionPoint,
                frame_eccentricity: the geometry solver, renderer and edit tools share),
                curve.rs (curved frames: FrameCurve { rise, segments } on Frame::curve, Arc,
                CurveSegments count / largest angle, arcs through three points or about a centre,
                split, segment_angles: local axes carried along the arc)
                storeys/ (mod.rs: Storey (with "similar to" master), StoreySource, generate,
                floor_levels, similar_group, check_similar; levels.rs: base, level
                tolerance and clustering shared with the seismic and wind generators;
                stack.rs: FloorStack (basements, ground, typical, top storeys), parse_heights
                ("4.5, 6x3.2, 3"), default level names Base / B1 / Ground / Level n / Roof),
                section_cuts.rs (SectionCut: by group or plane, origin, axes),
                result_lines.rs (ResultLine: end points, projection axis, areas,
                LineQuantity),
                standards.rs (ProjectStandards: region, National Annex, combination standard,
                design code editions, seismic mass as a MassPreset, spectrum type, AxisNaming, UnitTemplate),
                terms.rs (TERMS: the one SAP2000 ↔ RFEM/EN name table per TermKind: member forces,
                section properties, joint-local and global DOFs, joint loads in local axes, member
                and joint/area local axes, bending axes, member planes, object names; unique in both
                directions within a kind; AxisNaming::term / name / forces / local_dofs /
                global_dofs / local_loads / member_axis / local_axis / object, sap_name),
                openings.rs (Opening; area_openings, opening_areas, area_net, area_size,
                opening_overlaps, mesh_cut_areas, auto_mesh; the model check's opening problems)
  polygon.rs    plane polygons: PolygonPlane (Newell plane, 2D axes), area and centroid,
                point in polygon, is_simple, overlap_moments (exact overlap of two polygons),
                polygon_problem (why corners cannot be an area or opening)
                constraints.rs (JointConstraint, ConstraintKind: body, diaphragm, plate, rod,
                beam, equal, local, weld; ConstraintAxis with Auto, resolve / auto_axis;
                their constraint equations `terms` and balance check
                `imbalance`; LineSpring, AreaSpring)
  properties/   mod.rs, material.rs, section.rs (shapes, properties, outline), designer/ (Section Designer:
                mod.rs, mesh.rs, fe.rs), taper.rs (Taper,
                TaperSegment, TaperVariation, InertiaVariation, TaperLayout: tapered sections), shell.rs,
                ribbed.rs (RibbedSlab, RibKind, TSection, OrthoStiffness: ribbed, waffle and
                hollow-block sections, orthotropic stiffness, weight, code notes),
                supports.rs (SupportType: per DOF free / fixed / spring, support axes;
                SupportPreset), hinges.rs (ReleaseType, ReleasePreset, release_messages),
                presets.rs (StiffnessPreset: ACI 318-19 Table 6.6.3.1.1(a), EN 1998-1
                4.3.1(7); thickness_presets)
  loads/        mod.rs, patterns.rs, actions.rs (ActionCategory, ImposedCategory, SnowSite: the
                action category a pattern stores, `LoadPattern::action`), combination_settings.rs
                (CombinationSettings: the combination wizard's saved state), joint.rs, frame.rs,
                free.rs (FreeLoad: free loads and their projection, clipping and quadrature),
                opening.rs (OpeningLoad, OpeningDistribution, edge_loads: a pressure over an
                opening as line loads on its edges, bisector split or constant),
                assign.rs (Model::assign_joint_loads / _displacements / _frame_loads /
                _area_loads with AssignMode add, replace, delete),
                area.rs, cases.rs (LoadCase with description and "to solve"; MassTarget of modal
                cases), combos.rs, mass_source.rs (MassPreset: EN 1998-1 ψE = φ·ψ2 and ASCE 7-22
                12.7.2 pattern factors, resolved at analysis time),
                spectrum.rs (Asce7Spectrum with optional R/Ie/Cd; Ec8Spectrum with γI, β, horizontal
                or vertical, elastic or design; values table), time_function.rs (RecordUnit), seismic.rs, wind.rs and snow.rs (seismic, wind and
                snow load definitions saved with the model: inputs, snow roofs, and the generated
                pattern/case ids),
                load_area.rs (floor load areas: polygon of joints, distribution, loads per
                pattern, uniform or LinearPressure; GeneratedBy, the mark on frame and joint
                loads a generator wrote), generated.rs (LoadOwner: which generator owns a
                load; disconnect)
  groups/       lock.rs (locked groups: lock_violation compares the model before and after an
                edit: objects of a locked group changed or deleted, or the joints its frames,
                areas and load areas connect moved or deleted; loads and membership free),
                mod.rs, member_set.rs, group.rs (Group (locked flag), ObjectSet, ObjectRef; membership kept
                through deletes, merges, splits), rules.rs (SelectionRule, Condition, RuleContext;
                and/or/not evaluation, label wildcards) + rules/tests.rs
  edit/         mod.rs, move_objects.rs, replicate.rs (ReplicateOptions::copy_groups: copies join
                the groups of their originals), similar.rs (corresponding_objects /
                with_corresponding: the objects of the same kind at the same plan position and
                relative height on the storeys of a FloorScope), divide.rs, merge.rs, extrude.rs,
                join.rs, delete.rs, mesh.rs, connect.rs (disconnect / connect joints),
                curved.rs (add_curved_frame, set_curve_segments, straighten_frames, curve_frames),
                area_edge.rs (add point to area edge), align.rs, trim.rs (trim / extend to a target),
                labels.rs (change labels by pattern), quick_draw.rs (grid segments and cells on a GridPlane or a LinePlane of any grid system,
                frames, braces, secondary beams, areas), tests.rs, tools_tests.rs
  check/        mod.rs (Issue, Severity, QuickFix, IssueKind::advice, ModelIssue::to_message),
                geometry.rs, connectivity.rs, mesh_quality.rs, definitions.rs, tests.rs
  message.rs    Message (severity, text, likely cause, what to do, objects, Topic to open),
                named_objects (links names in a text to joints, frames and areas)
  templates/    mod.rs, one file per template (blank, continuous_beam, portal_frame_2d,
                pratt_truss_2d, slab_building, space_frame, mixed_building: the concrete podium
                under a braced steel frame, the demo model), standards.rs (apply_standards: a
                template's units, action categories, spectra and seismic mass per standard)
                frames, braces, secondary beams, areas), floors.rs (LevelMap and InnerJoints:
                the model moves with its floor levels; move_floor_levels, insert_storeys
                (keep heights / keep elevations, copy a storey into the new ones),
                delete_storey (with or without its objects), copy_storey and copy_to_floors
                (FloorScope one / similar / all; replication stretched along Z to the target
                storey's height), ensure_level_lines, split_frames_at_level, storey copies with
                load areas and joint loads) + floors_tests.rs, tests.rs, tools_tests.rs,
                load_copy_tests.rs
  check/        mod.rs (Issue, Severity, QuickFix), geometry.rs, connectivity.rs,
                mesh_quality.rs, definitions.rs, tests.rs
  templates/    mod.rs, one file per template (blank, continuous_beam, portal_frame_2d,
                pratt_truss_2d, slab_building, space_frame; blank_on / space_frame_on take
                given grid lines and floor levels)
```
**Actions and combination settings (T-E).** A `LoadPattern` stores an optional `action` (`ActionCategory`: permanent, prestress, EN 1990 imposed category A–H, ASCE live / roof live, snow by site, wind, temperature, seismic, accidental, other); without one, `ActionCategory::default_for(kind)` gives it, so older files are unchanged. ψ values are code data and stay in `keystone-loads`. `Model::combination_settings` (`CombinationSettings`, left out of files when unset) is the combination wizard's saved state: the standard (EN 1990 or ASCE 7-22), the options of each (design situations, NDP factors and ψ table, SDS, ρ, Ω0, the seismic direction rule), one `CaseAction` per case (category, both signs, used, action group, seismic direction), the action groups (`ActionGroup`: cases acting together or alternatives) and the ids of the combinations it generated (deleting a case or combination updates them). The single-pattern case's category always comes from its pattern (one source of truth). The templates carry no combinations of their own (the core holds no code rules): every front end that creates a model from a template (New model window, start-up model, `keystone new`, the iPad bridge) passes it through `keystone_loads::combinations::with_code_combinations` (re-exported by `keystone-session`), which saves `us_template_settings` (ASCE 7-22 LRFD, SDS from the ASCE 7 spectrum of the response spectrum cases, X and Y seismic cases 100 % + 30 %) and generates the combinations. Tests pinned to the fixed combinations the templates had before (1.4D, 1.2D+1.6L, ENVELOPE, 1.2D+1.0W+L) call `templates::legacy_test_combinations`, which rebuilds them with the same ids; the committed `verification/*.ksm` models keep their combinations.

**Project standards and display units (T-A).** `Model::standards` (`ProjectStandards`, left out of files when unset) records which standards a project follows, as RFEM's Base Data › Standards I does: the region (Eurocode with a National Annex, US, and the framework-only Saudi SBC and Egyptian ECP), the combination standard, the steel and concrete design code editions (by designation, so the core needs no design types), the seismic mass as the T-H mass source preset (`Option<MassPreset>`: EN 1998-1 with the storey occupancy of Table 4.2, φ = 0.8 by default; ASCE 7-22 12.7.2; `None` keeps the model's mass source), the spectrum type, the axis naming preference (EN y/z or SAP 2/3, with the mapping table `AXIS_NAMES`) and the unit template. Only the CEN recommended NDPs are available; other annexes are listed but cannot be chosen until their values are entered from the published annex. The defaults follow from it in the crate that owns each rule: `templates::apply_standards` (units, EN imposed categories, EN 1998-1 spectra as `Ec8Spectrum` with q in the function, and `ProjectStandards::apply_seismic_mass`, which sets `MassSource::preset`: one mass mechanism, resolved at analysis time), `keystone_loads::combinations::with_standard_combinations` / `standard_template_settings` (EN 1990 with 100 % + 30 % seismic directions, or the ASCE 7-22 template settings; none without a combination standard), `keystone_design::DesignSettings::for_standards` / `apply_standards` (code, edition and NDP set; unimplemented editions and unavailable annexes are reported, not applied) and `keystone_library::materials::StarterSet::for_standards`. The template functions are unchanged, so tests and verification models built from them keep their results.

`UnitSystem` (display units, storage stays SI) has, besides force, length and temperature, optional units for section dimensions, section properties, displacements and rotations (unset: mm, cm-based properties, mm, mrad for metric systems; in, in, in, rad for US systems) and optional decimal places per `UnitCategory`; only what was set is written, so older files are byte-identical. New quantities: `SectionDimension`, `SectionArea`, `WarpingConstant`, `Displacement`, `Rotation`; `SectionModulus` and `Inertia` are now in the section property unit (cm³, cm^4). `UnitSystem::format` / `format_with_unit` is the on-screen formatter: fixed decimals per category (defaults per unit, e.g. 2 for kN, 3 for m, 1 for mm section dimensions, 2 for mm displacements, 1 for MPa), four significant digits for quantities without a category, never exponent notation and never "-0" (`units::fmt_fixed`, `units::fmt_sig`). CSV export and the CLI keep `keystone_io::tables::results::fmt_num` (six significant digits) and their former units: the table builders take `impl Into<TableFmt>`, where a `&UnitSystem` means `Style::Export` and `TableFmt::display` gives the on-screen style (displacements and rotations in their own units, fixed decimals; `all_tables_in`, `modal_periods_in`, …).

**Load types (T-F).** `FrameLoadKind` has `PointMoment` (about a local or global axis, right-hand rule) and `TemperatureGradient` (ΔT = T(+face) − T(−face) across local 2 or 3) besides distributed, point and uniform temperature loads. `FrameLoad::absolute` stores the distances as metres from joint i instead of fractions (they stay put when the frame's length changes); every consumer reads positions through `FrameLoad::relative_kind(length)`, and dividing or joining frames keeps absolute loads in metres on the new pieces. `FrameLoad::projected` makes a distributed load in a global direction a load per projected length: the analysis applies value × |e₁ × d| per true length (`LoadDirection::projected_length_factor`; gravity on a rafter at α: cos α). `AreaLoadKind` has `Linear` (the plane through three points with three values) and `Hydrostatic` (γ·(level − Z) below a level); `AreaLoad::projected` is the area analogue (|n·d|). `JointLoad::local` gives the values in the joint's local axes (`JointLoad::global_values`). All new fields are skipped in files when unset, so older files and results are unchanged. In the solver, `ElemLoads::moment` carries concentrated moments (fixed-end forces from the cantilever flexibilities, rigid zones straight to the joint, section forces and the elastic-foundation chain include them) and `ElemLoads::curvature` the free thermal curvature −α·ΔT/h (h from the section outline): it enters the fixed-end forces as an imposed curvature and the drawn deflection as curvature M/EI + κ. Varying area loads go to each shell as corner values (`ShellLoads::nodal`) integrated with the shape functions, exact for linear loads. The review's load resultants sum them independently (projection factors, couples, varying loads over small triangles).

**Strain loads.** `FrameLoadKind::Strain { strain: FrameStrain, value }`: `Axial` (ε), `Elongation` (Δ in m: ε = Δ / Σ flexible lengths of the object's pieces), `Curvature2` / `Curvature3` (κ in the sign of the curvature a positive M2 / M3 causes). The solver adds E·A·ε to `ElemLoads::thermal_force` and κ to `ElemLoads::curvature` (about 3: +κ to d²u2/ds²; about 2: −κ to d²u3/ds²), so fixed-end forces, section forces, deflections and line springs reuse the temperature paths. Divide shares Δ by length, join adds it, mirror flips the curvature whose bending plane contains the flipped axis. `Quantity::Curvature` (1/length) displays κ.

**Free loads.** `Model::free_loads` (`PVec<FreeLoad>`, left out of files when empty): pattern, plane (`FreePlane`: XY, YZ, XZ; projection along the normal), shape (`FreeShape`: point, line, rectangle, circle, polygon, in plane coordinates), two values, `FreeVariation` (uniform, linear between two plane points, radial), direction (`FREE_DIRECTIONS`: global or `Local3`), `projected`, listed areas (empty: every area hit), optional `range` along the projection axis and a comment. Deleting areas takes them out of the lists (a load whose listed areas are all gone is deleted); dividing an area lists its pieces. `keystone_core::loads::free` holds the geometry shared by the solver and the review: `targets` (areas projected on the plane with their openings and mean plane; edge-on areas left out), `point_hits` and `line_pieces` (a location reached by several areas at the same point in space, such as a shared edge, goes to one of them; stacked areas each take it), `surface_samples` (the load clipped against a convex piece, Sutherland–Hodgman, integrated by Dunavant's degree-5 rule on the load's triangles: circles fan from the centre so a radial load is linear on each), `line_samples` (3-point Gauss), and `applied_forces` (point forces on each area net of openings, for the model review). The solver (`analysis/free_loads.rs`) projects each target area's shell elements on the plane, clips the load against each element (two triangles for a quadrilateral), evaluates the element shape functions at the samples (bilinear by Newton inversion, barycentric for triangles, which equal the collapsed quadrilateral's) and adds Nᵢ·q·dA·g to `ShellLoads::forces` (consistent nodal forces per element, subtracted in the element's fixed-end vector), with 1/|n·w| for loads per true area and the element's own length ratio for lines. Warnings: no area hit, part off the areas (note), overlapping areas loaded twice.

**Loads in a user coordinate system (batch 9).** `JointLoad::system`, `FrameLoad::system`, `AreaLoad::system` and `FreeLoad::system` name a grid or coordinate system (left out of files when global; `GridSystem::user_axes` resolves a name, `Model::load_axes` gives `None` for global or a missing name, which `Model::validate` reports as an error so the analysis never silently uses global). `LoadDirection::vector_in(axes)` maps X, Y, Z to the system's axes (gravity stays global −Z, local directions are untouched); `projected_length_factor_in` / `projected_area_factor_in` and `FrameLoad` / `AreaLoad::intensity_factor_in` take the axes; joint loads turn with `JointLoad::global_values_in` (joint local axes first). Every consumer takes the global path when the system is `None`, so old models analyse bit-identically: the solver (`direction_components_in`, `push_dist_in`, area pressures), the review (`direction(d, rot, axes)`), the combination generator's seismic direction, the viewport arrows. Free loads carry a `FreeFrame` (plane + optional `UserAxes`): `to2`, `to3`, `w_of`, `local_vector`, `direction_vector`; `FreeTarget::frame` keeps it, so `lift` and `length_factor` work in the system's plane; the solver projects the elements with it. Replicate maps directions in the system (`Xform::in_system`: A·M·Aᵀ) and keeps the system. The windows rename systems in the loads (`coord_systems::apply_renames`, two steps for swapped names) and refuse deleting a system that loads use.

**Free load options (Phase 8).** `FreeLoad::rotation` (degrees, rectangles: about the rectangle's centre, right-hand rule about the positive projection axis; `plane_angle` turns it into an angle from u to v, negated for XZ where u × v = −Y; `outline` rotates the corners, so clipping, totals and drawing follow), `FreeLoad::moment` (a concentrated moment about a global axis or the surface normal, `FREE_MOMENT_AXES`, `moment_vector`) and `FreeLoad::load_areas` (floor load areas it acts on; the load acts on the listed areas and load areas, with both lists empty on every area hit; `acts_on_areas`). All three are left out of files when unset. In the solver a free moment at a point of an element is split: the part about the element normal becomes in-plane nodal forces F_c = ½·M·(−∂N_c/∂y, ∂N_c/∂x) (virtual work on the membrane rotation ½(∂v/∂x − ∂u/∂y): ΣF = 0 and the moment is exactly M), the part about in-plane axes goes to the nodal rotations by the shape functions (`ShellLoads::moments`); the drilling rotation takes nothing. The review adds `applied_moments` as couples. Free loads on floor load areas are carried by `keystone_loads::area_to_frame::free`: `FreeLoad::load_area_forces` gives quadrature point forces on the load area (degree-5 rule on triangles subdivided 4³ times; lines in eight pieces with 3-point Gauss), points in openings are dropped, and `receivers_at` sends each force where a point load goes under the area's method (one-way: the two sides the strip through the point reaches, lever rule; two-way: the nearest side line, at the foot; tributary: the nearest frame stretch). Concentrated free loads become frame point loads (exact); lines and surfaces are spread linearly onto evenly spaced nodes along each frame (4–40 per frame, span/40) and written as piecewise linear distributed loads (totals exact, first moments exact except within the end node spacing). They are generated loads of the load area (`GeneratedBy::LoadArea`), regenerated with it and stale-checked. Moments on load areas are reported and left out.

**Joint patterns (Phase 8).** `Model::joint_patterns` (`Arena<JointPatternId, JointPattern>`, left out of files when empty): name, optional `PatternFormula` (A·x + B·y + C·z + D with `PatternRestriction` none / zero negative / zero positive; `hydrostatic(γ, level)`), joints' own values (`values`, saved as `[joint, value]` pairs) and a comment. `Model::assign_joint_pattern` writes a formula's values to joints (replace, add to the current value, delete); deleted joints leave the values, merged joints pass theirs on; `delete_joint_pattern` deletes the loads using it. `FrameLoad::joint_pattern` and `AreaLoad::joint_pattern` make a load's value a multiplier of the pattern (kinds per `takes_joint_pattern`: area uniform pressure, temperature, thickness gradient and strains; frame temperature, gradient, axial strain and curvature, not a change of length). The value anywhere: at a model joint its value (own or formula); on an area `joint_pattern_on_area` (the formula when no corner has its own value, so mesh nodes get the exact formula; otherwise interpolated from the corners: barycentric, bilinear, mean value coordinates); on a frame `joint_pattern_on_frame` (formula, or linear between the end joints). The solver puts pressures into `ShellLoads::nodal` (corner values × pattern, interpolated by the shape functions), temperatures and strains into `ShellLoads::strain` per corner, and scales frame temperatures, gradients and strains per analysis piece by the pattern at the piece's middle (exact nodal loads for a linear field on prismatic members). The review sums pressures by pattern over fan triangles. App: Define › Joint patterns… (also Assign › Joint › Joint patterns…: assign to the selected joints, values at the selection), "Distribution: by joint pattern" in the frame and area load windows (the value becomes a multiplier), tables show the multiplier and "× joint pattern 'name'".

**Shell strain loads (Phase 8).** `AreaLoadKind::TemperatureGradient { delta }` (ΔT = T(+3) − T(−3): κ11 = κ22 = α·ΔT/t) and `AreaLoadKind::Strain { strain: ShellStrain, value }` (ε11, ε22, γ12 engineering, κ11, κ22, κ12 with the sign of the curvature a positive M causes: positive M11 puts the +3 face in tension). `ShellLoads::strain` holds [ε11, ε22, γ12, κ11, κ22, κ12] at each corner, interpolated by the shape functions: membrane consistent loads −∫Bᵀ·Dm·ε0 dA (with the incompatible modes condensed like the uniform temperature), plate −∫Bbᵀ·Db·κ0 dA, recovery Dm·(ε − ε0) and Db·(κ − κ0). Hand checks: restrained plate σ = −E·ε/(1 − ν) (both ways), F11 = −E·t·ε/(1 − ν²) and F22 = ν·F11 (ε11 alone), F12 = −G·t·γ, M = −E·t³·κ/(12·(1 − ν)), ΔT gradient; a free plate under κ curls to w = −κ·r²/2 without forces. Uniform area temperatures without a pattern keep the `delta_t` path (results unchanged).

**Member loads on a list of frames (Phase 8).** `FrameLoad::list` (left out of files when unset): copies of one load on several frames share a list number (`Model::assign_frame_loads_listed`; the frame load window's "One load on the list of N frames", on by default for several frames). `Model::frame_load_entries` groups them (same list and same contents, `FrameLoad::same_contents`) into one table row and one properties line ("on frames 1-4", `frame_list_text`); editing a row edits every copy (`edit_frame_load_entry`), deleting deletes all, `set_frame_load_entry_frames` / `split_frame_load_entry` change or dissolve the list. The analysis, divide (pieces keep the list), join and the review see ordinary per-frame loads; replicate gives each copy a new list. RFEM's "reference to list of members" (positions measured along the whole chain) is not this: each frame is loaded separately (RFEM's default).

**Dynamics settings (T-H).** A modal case (`LoadCaseKind::Modal`) has an optional `MassTarget` (ratio and X/Y/Z): `Prepared::modal` then solves up to 12 modes, doubles the number until the cumulative effective mass reaches the target in every checked direction that has mass, the maximum (`modes`) is reached or no more modes exist, keeps only the modes needed (`MassTarget::modes_needed`) and warns when the target is missed. Without a target the solve is the one before (results unchanged). Every `LoadCase` has a `description` and a `solve` flag (left out of files while empty / on); `Model::cases_to_analyse` adds the cases a combination uses and the modal case of an analysed RS or modal time history case, and the driver analyses only those (with a note naming how many were skipped). `MassSource` gained `pattern_self_weight` (the self-weight multiplier of the mass patterns is converted too; off with the "element self mass + applied loads" basis, so self weight cannot count twice; on for older files) and `preset: Option<MassPreset>`: the pattern factors are then derived at analysis time from each pattern's action category (`MassPreset::rows`: factor, rule text, clause) — EN 1998-1 G at 1 and imposed loads at φ·ψ2 with ψ2 from the combination settings (or EN 1990 recommended values) and φ of Table 4.2 for categories A–C, ASCE 7-22 dead at 1, storage live (category E) at 0.25, a chosen partitions pattern at 1 and optionally 20 % snow. The rules live in core (not `keystone-loads`) because the solver resolves them and does not depend on the load generators. Spectrum functions are newtype variants (`Asce7(Asce7Spectrum)`, `Eurocode8(Ec8Spectrum)`), which keeps the JSON of older files; new fields are left out while at their defaults (γI = 1, β = 0.2, horizontal, no R/Ie). The EN 1998 lateral force generator builds its design spectrum as an `Ec8Spectrum` with agR and γI, so both paths share one formula.

**Messages (U2).** Everything that tells the user something is wrong is a `message::Message`: what is wrong (naming the objects), the likely cause, what to do, the joints, frames and areas involved (`ObjectRef`, for Select buttons) and the `Topic` whose window fixes it. The solver, the model check (`ModelIssue::to_message`, advice per `IssueKind`), the review, the desktop messages window and the CLI (`Message::lines`) all use it; `Display` gives the full text.

**Curved frames.** `Frame::curve` (`model::curve::FrameCurve`, left out of files when unset) makes a frame a circular arc between its joints: `rise` is the vector from the chord's midpoint to the arc's midpoint (translations keep it, rotations and mirrors map it as a vector, moving one joint keeps the bulge: it is re-projected normal to the new chord), `segments` a count or a largest angle (default 5°). `Model::frame_points` / `frame_segments` (start, end, rotation about local 1 of each straight segment) / `frame_point_at` / `frame_param_of` / `frame_arc` are the one geometry the solver, renderer, review, section cuts and app share; `frame_length` of a curved frame is the length of its chain of segments, so load positions, stations and self weight agree with the analysed shape. Local axes: the usual rules (default vertical plane, angle, advanced reference) at the arc's middle tangent, carried along the arc by its rotation about the normal (`segment_angles`), so local 2 keeps its place relative to the curve on every segment. The solver (`Prepared::curve_nodes`) makes each segment point an analysis node: a model joint lying there, or a generated node (`GeneratedJoint::owner = NodeOwner::Frame(id, t)`, after the area mesh's generated joints from `Prepared::curve_node_start`; it joins the diaphragm both ends share, its masses and loads lump to the ends by t, messages name it "segment point of curved frame F"); the pieces are the segments, so loads, stations and results per object reuse the frame mesh machinery; curved frames are not split by joints between segment points and their insertion points are not applied (warned). `StaticResult::frame_nodes` (skipped in files) keeps the generated nodes' displacements for modal time history. The renderer draws one instance per segment (`SceneMeshes::frame_starts`: where it starts along the object, for the deflections) and the pick scene one primitive per segment (window selection tests the whole chain). Design refuses curved frames (`common::curved_refusal`); floor load areas leave them out of straight sides.

**Frame and joint geometry.** `Frame` carries `angle`, an optional `axes_reference` (advanced orientation), an `insertion` (cardinal point, joint offsets, whether the analysis transforms the stiffness) and optional assigned `modifiers`; `Area` optional `modifiers` (`ShellModifiers`); `Joint` optional `local_axes` (angles A, B, C). All are left out of files while default, so older files and their results are unchanged. Joint constraints live in `Model::constraints` with membership in `Joint::constraints` (like `Joint::diaphragm`; edit tools carry it); frames have an optional `line_spring`, areas optional `springs`; also left out of files while unset. `Model::spring_supported_joints` and `has_supports` count line and area springs as supports. `Frame::local_angle` resolves the reference into an angle about local 1 (callers pass it to `local_axes`); `Model::frame_eccentricity` gives the global vectors from the joints to the centroid line and `Model::frame_drawn_line` the line the section is drawn along.

**Ribbed, waffle and hollow-block sections.** `ShellSection::ribs` (`RibbedSlab`, left out of files when `None`): kind (one-way, waffle, hollow block), rib depth below the topping, widths at top and bottom, spacing (and `spacing_2` for waffle), block weight per area (hollow block), rib angle from the area's local 1 axis (degrees about local 3). The section's `thickness` is the topping. `RibbedSlab::stiffness` gives an `OrthoStiffness` (membrane, bending 3×3, transverse shear 2×2 per unit width in the rib axes; formulas and sources in the module notes and `research/verified-facts.md`), `rotated(angle)` turns it into element axes (D′ = Tᵀ·D·T). `ShellSection::weight_per_area` / `mass_per_area` / `depth` / `type_label` are what the solver, the model review and the app use (solid sections: unit weight × thickness, the same expression as before). `code_notes` lists the EN 1992-1-1 5.3.1(6) and ACI 318-19 9.8.1 limits a geometry misses (advice in the section window, not an error); `validate` the impossible ones (model validation).

**Line supports and line hinges on area edges.** `Area::edges` (`Vec<AreaEdge>`, left out of files when empty): an edge is named by two joints of the area (either order) and has an optional `LineSupport` (`[DofSupport; 6]` in `EdgeAxes::Global` or `Edge`; springs per unit length) and an optional `LineHinge` (`[DofSupport; 4]` for u1, u2, u3, φ1 in edge axes: fixed = connected, free = released). Edge axes: 1 along the edge, 3 the area's normal, 2 = 3 × 1. The analysis finds the nodes geometrically (on the segment between the joints), so added edge points keep the assignment; merges, Disconnect and storey splits remap the joints (`Area::remap_edge_joints`), replication maps them, Divide areas passes them to the pieces lying on the edge (`inherit_area_edges`). `Model::edge_targets(areas, joints)` is the Assign window's rule (edges whose two end joints are selected, or every edge). `line_supported_joints` makes the model check and `has_supports` count them. Session: `Session::assign_area_edges` (one undo step).

**Support and release types (T-G).** `Model::support_types` (`SupportType`: per DOF `DofSupport::{Free, Fixed, Spring(k)}` and optional support axes A, B, C) and `Model::release_types` (`ReleaseType`: `Releases` for both ends) are named type objects as in RFEM. Assigning one writes its values into the joint's `restraint`, `spring` and `local_axes` (or the frame's `releases`), which stay what the analysis reads, and tags the object (`Joint::support`, `Frame::release_type`). A tag counts only while the values still equal the type's (`Model::support_type_of`, `release_type_of`): a hand edit leaves the type and a later type edit leaves that object alone. Presets (`SupportPreset`, `ReleasePreset`) become model types the first time they are assigned; `types_from_existing_supports` / `_releases` give untyped objects types without changing a value. `Releases` carries partial-fixity springs `spring_i` / `spring_j` (used only on released components) and `instabilities()` (P, V2, V3 or T free at both ends; M3 free at both ends with V2 free at one; M2 with V3), turned into `Message`s by `release_messages`. Everything is left out of files while unset. `StiffnessPreset` maps ACI 318-19 Table 6.6.3.1.1(a) and EN 1998-1 4.3.1(7) onto `PropertyModifiers` (I22, I33; EN also As2, As3), `ShellModifiers` (slabs m11 m22 m12; walls f11 f22 f12, the in-plane terms) and shell-section membrane / bending factors.

Paths: `keystone_core::check::check`, `keystone_core::edit::{divide_frame, mesh::divide_area, …}`, `keystone_core::groups::member_set::create_member_set`, `keystone_core::groups::{Group, ObjectSet, SelectionRule, Condition}`, `keystone_core::properties::shell::ShellSection` (the common types are also re-exported at the crate root). The combination generators and notional loads live in `keystone-loads` (they apply codes, not model structure).

**Openings in groups, tables and copies; opening loads; curved area edges (batch 9).** `ObjectRef::Opening` / `ObjectSet::openings` (left out of files when empty) make openings group members: `group_objects`, locks (`lock_violation` compares them and their corner joints), rules (`points`, `name`), `delete_openings` prunes groups and drops the opening loads. `edit::Selection::openings` (with `all_joints` taking their corners) and `Selection::with_area_openings(model, any)`: replicate (all three kinds, copy storey, copy to floors) copies the openings cutting any selected area (`copy_opening`: no repeat, must cut an area, no overlap, unmeshed cut areas get `auto_mesh`), with their opening loads under `copy_loads` (global directions transformed as area loads) and their groups under `copy_groups`; `move_objects` moves the openings that cut only selected areas. `Model::opening_loads` (`PVec<OpeningLoad>`, left out of files when empty): `edge_loads` gives `EdgeLoad` pieces (piecewise linear N/m along each edge, unit direction) — the tributary depth of a convex polygon is the lower envelope min over j of dⱼ/(1 − nⱼ·nₖ), evaluated at its kinks; the solver (`analysis/opening_loads.rs`) finds the analysis nodes of the cut areas' shells on each edge and adds ∫w·N (Simpson on each linear part) to `CaseLoads::joint`, warning when an edge has no nodes; the review sums the pieces as line loads. `Area::curves: Vec<Option<FrameCurve>>` (empty and unwritten while straight; `curve(k)`, `is_curved`, `set_curve`); `Model::area_outline_points` / `area_outline` (corners with the arc points between them, `arc_divisions`: the arc's segments or arc length / element size), `area_is_polygon` (more than four corners, curved, or cut: drawn and picked by triangles), `area_net` and `area_size` by the outline; the model check requires curved areas to be meshed; divide-area leaves them alone, add-point-to-edge only splits straight edges (inserting a straight entry), merge drops the arcs when corners merge away, mirror maps edge k to n − 1 − k. The mesher (`area_mesh/mod.rs`) builds each area's boundary from the outline (arc points are pool points without joints, `AreaWork::edge_ends` / `arc_chord` keep the corner joints of each boundary edge for "restrain edges" and give arc chords one segment), and `arc_counts` takes the finest division over the areas sharing an edge.

**Openings.** `Model::openings` (left out of files when empty) holds `Opening`s: closed plane polygons of joints. An opening is not a property of an area: it subtracts from every area in its plane that it overlaps (RFEM's approach, so one opening may cut several panels and areas keep their corners). The areas it cuts are derived from the geometry every time (`Model::area_openings`, `opening_areas`; coplanar within the merge tolerance or 10⁻⁶ of the size, overlap by `polygon::overlap_moments`, Green's theorem over the parts of each outline inside the other, shared edges in the same direction once). `Model::area_net` gives gross area, opening area and the centroid of what remains (the review's load resultants, the panels' net area). The model check requires areas cut by openings to be meshed and reports overlapping openings (an error), openings covering an area, and openings cutting nothing (a warning). Deleting a corner joint deletes the opening; merging joints remaps it.

**Automatic names (P3).** `Arena::next_numeric_name` ("1", "2", … for joints, frames and areas: one more than the largest purely numeric name) is constant time: the arena keeps the largest numeric value and how many items carry it, updated by `insert`, `remove` and `get_mut` (the item handed out is remembered with its old value and settled at the next operation, since it may be renamed through the reference), and rebuilt by one scan after `iter_mut`, `retain`, or when the last item with the largest value is removed or renamed down. It is not serialised (files are unchanged) and is rebuilt on first use after loading. The changing operations of `Arena` therefore require `T: Named`. Names are exactly those of the former full scan (randomised edit sequences compared in `ids.rs` tests); building a 500k-equation model went from 117 s to 27 ms.

**Section properties** (`properties/section.rs`): `SectionShape::properties` computes A, J, I33, I22, shear areas, S and Z from the dimensions: plate shapes as sets of rectangles (plastic neutral axis by bisection), round shapes and rounded tubes in closed form. A rectangular `Tube` has an optional outside `corner_radius` (serde default 0 and not written when 0, so files and results of square tubes are unchanged bit for bit); with a radius the section is the rounded outer rectangle less the rounded inner one (inside radius ro − (tf + tw)/2), A, I, Z exact, S = I/(half depth), J by Bredt on the rounded mid-line, shear areas scaled by the area ratio; this reproduces the AISC HSS tables (ro = 2·tdes) within 1 %. `profile` draws the same outline (arcs split into a quarter of `PROFILE_SEGMENTS`). Design codes take the gross properties from here; plate slenderness uses the code's flat-width rules (B − 3t), not the radius.

**Section Designer** (`properties/designer/`: `mod.rs` model and integrals, `mesh.rs` conforming Delaunay triangulation, `fe.rs` torsion and shear finite elements). `SectionShape::Designed(Box<DesignedSection>)`: `parts` (`DesignPart`: `PartGeometry::Polygon { points, holes }` or `Shape { shape, placement }` with offset of the shape's centroid, rotation counter-clockwise as drawn and mirror; `opening`; optional `material`), `rebars` (`RebarPoint`), `rebar_material`, `rebar_in_properties`, and `computed: DesignedProperties`, stored in the file because the properties need the model's materials (`Model::compute_designed`; the app recomputes on Apply). Coordinates `[y, z]` along local 2 and 3. The parts become loops (curves of standard shapes as `PROPERTY_SEGMENTS` = 128 chords per circle), every loop edge a constraint of a planar straight-line graph (split at crossings and touching points), triangulated by incremental Delaunay with Lawson flips and constraint recovery by midpoint / concentric-shell splitting; each triangle's centroid gives its part (openings cut all, the later solid part wins an overlap). A, centroid, I33, I22, I23 are exact triangle integrals (E-weighted: transformed section), principal axes with 2' within 45° of 2, S = I/c, Z by bisection of the equal-area line with exact clipping of triangles; `mass_area` / `weight_area` carry the density ratios. With a target size (≈ mean wall thickness 2A/perimeter) a lattice fills the interior and nested uniform refinements give the finite element meshes: quadratic triangles, warping function (Neumann problem, one node per connected part held at zero) for J = Ip − ωᵀKω, Trefftz shear centre and Cw about it, Pilkey's shear functions with ν = 0 for As2, As3; multigrid-preconditioned CG (symmetric Gauss–Seidel, exact P2 prolongation, profile Cholesky in RCM order on the starting mesh), refined until J changes < 0.1 % (at most 3 times). `SectionShape::product_of_inertia` (I23, 0 for every other shape), `mass_area`, `weight_area`, `design_shape` (a designed section of one unrotated standard shape counts as that shape for design; otherwise `keystone_design::common::designed_refusal`). The solver's `ElementProps::with_product(E·I23)` turns EI and GAs into principal values with `principal_angle`; the element stiffness is Rᵀ·K'·R, span loads and free curvatures go to the principal axes for the fixed-end forces and come back with Rᵀ, curvatures for deflections use the inverse tensor (`ElementProps::curvatures`), so end and section forces, loads and deflections stay in the local axes; property modifiers scale I23 by √(m33·m22). Sections without I23 take the old paths bit for bit. Designed sections cannot be tapered.

**Tapered sections** (`properties/taper.rs`): `FrameSection::taper` (left out of files when absent) makes a section non-prismatic. `shape` is the shape at joint i; each `TaperSegment` goes to an `end` shape (from the previous end, or from a `start` of its own: a step) over a `length` (relative, or metres with `absolute`) with a `TaperVariation`: `Dimensions` (every dimension linear, properties of the interpolated shape, `interpolate_shape`; both ends the same kind) or `Properties { i33, i22 }` (SAP2000: A, As, J, S, Z linear; I^(1/n) linear for n = 1, 2, 3). `Taper::layout(shape, clear_length)` places the segments (absolute first, relative share the rest; `squeezed` when the absolute ones exceed the member) as a `TaperLayout` with `properties_at`, `shape_at`, `outline_at`, `breaks` and `area_integral`. The solver lays a section out along the clear length (member less end offsets; inside an offset the end shape holds); `Model::frame_eccentricity` puts the centroid line between the centroids of the end shapes; `section_usage` and the steel weight use ∫A dx. Everything that reads `shape` alone sees the start shape; the design crates refuse tapered sections (`keystone_design::common::tapered_refusal`).

Rolled shapes (`ISection`, `Channel`, `Tee`, `Angle`, `DoubleAngle`, `DoubleChannel`) have a `root_radius` (serde default 0, not written when 0). With r > 0 the fillets (`Fillet`: an r × r square less a quarter disc, area (1 − π/4)·r², centroid 0.2234·r from the corner, ∫u² = (1 − 5π/16)·r⁴, closed-form area and first moment up to a cut for the plastic neutral axis) join the rectangles in `PartSet`, so A, I, S and Z are exact for the filleted outline; J uses `fillet_torsion` (T junctions: El Darwish and Johnston, AISC Design Guide 9; L junctions: Roark), shear areas stay those of the plates. With r = 0 the old `RectSet` path and plate J formulas run unchanged (bit-identical, tested against a copy of the old code). `profile` replaces the re-entrant corners by fillet arcs (`round_corners`). Measured on the AISC Shapes Database v16.0 (r = kdes − tf): W shapes A, I, S, Z within 1.5 %, J within 1.2 % (plates only: J −19 % worst). `AsymmetricI` (welded, unequal flanges; mono-symmetric shear centre) and `DoubleChannel` (back to back, with a gap) are plate shapes like the others; steel design rejects them for now (`SteelShape::from_shape`). `Model::section_usage` gives the members, total length and nominal mass (A·ρ·L) of a section.

### 2.2 keystone-loads

```
src/
  lib.rs
  combinations/ mod.rs, common.rs (Action, Generated, the engine: action groups, seismic
                directions), en1990.rs, asce7.rs, model.rs (case defaults, case_actions from the
                saved settings, apply / regenerate / with_code_combinations, generated_ids),
                tests.rs   (later sbc301.rs, ecp201.rs)
  notional.rs
  combinations/ mod.rs, common.rs, en1990.rs, asce7.rs, imperfection.rs (sway imperfection
                cases in the EN 1990 ULS combinations), tests.rs   (later sbc301.rs, ecp201.rs)
  notional.rs   AISC 360 notional load patterns (ratio · gravity per joint, at analysis time)
  imperfection.rs  EN 1993-1-1 5.3.2 sway imperfection φ = φ0·αh·αm (h and m from the model),
                as notional patterns "IMP-<gravity>-<dir>" with ratio φ
  seismic/      mod.rs (compute, generate, combination_hint), generate.rs (patterns, cases),
                common/ (storeys.rs: levels and masses from the mass source; period.rs: modal
                periods and mode shapes; distribution.rs (Ax per storey); trace.rs;
                irregularity.rs: W5 indicators with the 7-22 TIR scheme, Ax of 12.8.4.3),
                asce7/ (elf.rs: Ta by Ct·hn^x, 0.1N or Cq·hn/√Cw, 12.8.1.3 capped SDS;
                tables.rs), en1998/ (lateral_force.rs: δ factor, wall Ct; tables.rs),
                user.rs (user coefficient V = C·W with exponent k; user storey forces)
                later sbc301/, ecp201/
  trace.rs      calculation traces (formula, substituted values, clause), shared by seismic and wind
  wind/         mod.rs (compute, generate), generate.rs (patterns, cases, face-centre resultant
                and torsion as joint moment or couple), common/ (storeys.rs: levels, tributary
                walls, loaded widths; mod.rs: storey forces, Fig. 27.3-8 / Fig. 7.1 patterns),
                asce7/ (tables.rs: Kz, Ke, Cp, GCpi, Table 26.11-1; gust.rs: G, Gf; mwfrs.rs),
                en1991_1_4/ (tables.rs: Table 4.1, Table 7.1, 7.2.2(3); profile.rs: vb, cr, Iv,
                qp, Fig. 7.4 reference heights; structural.rs: cs·cd by Annex B; walls.rs:
                zones D/E, Fig. 7.1 torsion; roof.rs: zones F–J, Tables 7.2–7.4),
                asce7/roof.rs (Fig. 27.3-1 roof Cp), asce7/envelope.rs (Chapter 28 envelope
                procedure: GCpf of Figs. 28.3-1/28.3-2, end zones, torsional cases),
                common/roof.rs (zones — rectangles or polygons — placed on areas, load areas
                and frames as normal pressures, friction zones as tangential area loads; the
                same-sign interpolation; convex clipping), en1991_1_4/roof.rs also hipped roofs
                (Table 7.5), friction (7.5) and parapet net pressures (7.4.1, trace only)
                later sbc301/, ecp201/
  snow/         mod.rs (compute: roofs → arrangements → loads on areas, load areas and frames;
                patches; drift faces of parapets and projections; generate; SNOW_GROUP),
                roof.rs (ridge axis; the cross-section as a chain of slopes: flat, monopitch,
                duopitch, multi-span with valleys and sawtooth steps, curved on one circle;
                hipped roofs from the eave rectangle and ridge; faces), profile.rs (load across a
                roof: piecewise linear in the plan coordinate across the ridge, plus plan
                patches: polygons with a load linear along u or v), en1991_1_3.rs (Table 5.2
                with A1 incl. μ3, μ4; 5.3.2–5.3.6, 6.2), asce7.rs (7.3, 7.4, 7.4.2, 7.4.3, 7.3.3,
                7.5, 7.6.1–7.6.4 incl. domes, 7.7.1, 7.8, 7.9, 7.10, Tables 7.3-1/7.3-3),
                edges.rs (EN 6.3 overhanging snow and 6.4 snow guards as line loads),
                generate.rs (patterns, cases, projected loads, load area update)
  earth/        mod.rs (compute: wall sets → side of each wall, σ′v, K·σ′v, K·q, water; profiles,
                resultants per metre, trace; loads per pattern), coefficients.rs (K0 by EN 1997-1
                9.5.2, Rankine, Coulomb with δ and β, input checks), generate.rs (patterns, cases)
  area_to_frame/ floor loads to beams: mod.rs (algorithms and decisions), geometry.rs (plane
                frame, clipping), layout.rs (sides and the stretches frames carry), methods.rs
                (one-way strips, two-way bisector regions, tributary sampling), distribute.rs
                (frame pieces, lever rule for sides without a frame, warnings), free.rs (free
                loads on load areas: point forces to the receivers of each method), openings.rs (the
                part under openings: triangles, what each method takes away, summing a side's
                pieces), generate.rs
                (compute, apply, is_stale), cells.rs (cells of a beam grid), tests.rs,
                tests_linear.rs (hand values of linear pressures)
  live_reduction/ live load reduction per member: mod.rs (LiveReduction settings, PatternUse of
                patterns and cases, compute → Reductions with a trace per member), asce7.rs
                (4.7.2–4.7.6, 4.8.2, Table 4.7-1 ElementKind), en1991_1_1.rs (αA, αn),
                tributary.rs (floor pieces, levels, beam areas from area_to_frame::distribute,
                column Voronoi cells and column lines, cantilever detection), tests.rs
  pattern_live/ pattern (skip) live loads: mod.rs (units, levels, support lines, spans,
                arrangements → Plan), generate.rs (apply: patterns, cases, envelope, the
                envelope in the combinations; remove), tests.rs
```
**Combinations (T-E).** The generators take `Action`s (case, category, signs, optional action group with its relation, optional seismic direction). `build_groups` turns them into variable actions whose options are sets of cases: a group acting together is one option (and its negative), a group of alternatives or the ungrouped cases of an alternative category (wind, temperature, accidental, seismic per direction) offer one case per option. `seismic_options` combines X and Y seismic cases by the selected rule: alternatives, 100 % + 30 % both ways (EN 1998-1 4.3.3.5.1(3), ASCE 7-22 12.5.1.2; static cases in both signs give 8 options per pair) or SRSS (EN 1998-1 4.3.3.5.1(2)), which is an auxiliary `Srss` combination (`Generated::aux`, placeholder ids from `AUX_BASE` that `add_to_model` replaces with the real ones) used as the seismic action. ASCE 7-22 uses strength-level snow (1.0S, 0.3S, 0.15S in LRFD; 0.7S, 0.525S, 0.1S in ASD) and the 7-22 numbering (LRFD 1–7, ASD 1–10). `apply` writes single-pattern categories back to the patterns, saves the settings and records the generated ids; `regenerate` reproduces the combinations from the saved settings (Load combinations › Regenerate, wizard › Replace generated).

Floor load areas overlapping openings in their plane distribute only the remaining area (`area_to_frame/openings.rs`): the part under the openings is cut into triangles (`keystone_solver::polygons`), and each method takes exactly that part's share away from the sides it would have loaded: two-way the chord of each triangle across a side's bisector region (piecewise linear, exact), one-way the chord along each strip shared between the strip's ends by the lever rule (sampled four times between breakpoints; the two ends together exact), tributary the triangles' pieces in each sampling cell deposited with a negative sign. A side's pieces are then summed into one piecewise linear load, and a warning names the openings and the area left out.

**Snow loads.** `Model::snow` (`SnowLoads`, left out of files when unset) holds the code inputs, the roofs (area, load area and frame ids, ridge axis, sliding and surface options, an optional step to a taller part) and the generated pattern and case ids; deleted objects, patterns and cases are forgotten. `keystone_loads::snow` finds each roof's geometry from its objects, builds one load profile across each roof per arrangement and places it on the objects (areas: uniform or linear projected area loads; load areas: uniform projected loads; frames: projected trapezoids along rafters, the integral over the tributary width on purlins). Where a profile changes inside a shell area the area gets free rectangular loads instead (`PatternLoads::free`: one per piece of the profile over the area, plane XY, projected, listed on that area; owned by the generated pattern like its other loads). Floor load areas (`PatternLoads::load_areas` holds whole `LoadAreaLoad`s) get a uniform load, a `LinearPressure` along the roof axis where the profile or a patch is linear over them (exact through the floor-load distribution), and free rectangles or patch polygons listing them (`FreeLoad::load_areas`) where the load changes inside them or a patch covers part of them. Generated patterns own all their loads (replaced as a whole, also on load areas, which are then distributed again). The generated cases default to the action group `SNOW_GROUP` whose relation defaults to alternatives (`combinations::default_relation`).

**Snow extras (batch 9).** A `Profile` may also carry `lines` (`EdgeLoad`: a plan line along u or v with a vertical and a horizontal load per metre) and `radial` (`Radial`: the pieces give the load at plan radius r about a vertical axis, times a downwind-sector factor). `snow::edges` turns `SnowRoof::overhang` (edges) and `SnowRoof::guards` (`SnowGuard`: edge and plan offset) into EN 6.3/6.4 lines of the undrifted arrangement, using `RoofGeometry::faces` (a face falls towards an edge when its plan downhill direction is the edge's outward normal); `En1991Snow::overhang_k` is the National Annex k. `place_line` splits a line among areas and load areas with `line_cover` (each piece to the first object holding it, so a shared edge is loaded once) and gives purlins whose tributary strip holds it a uniform load (shared at strip borders) and crossing rafters point loads. Domes are a `Shape::Dome` with `RoofGeometry::dome` (`Dome`: sphere, eave ring), found last in `roof::geometry` by a least-squares sphere (points on three levels or more, eave ring level, no more than a hemisphere); ASCE builds radial profiles from the curved-roof knots (crown, Cs = 1 end, 30°, 70°, eaves) in plan radius, one unbalanced pattern per `SnowRoof::dome_directions` (default 4, left out of files then). `place_radial` integrates the load over each facet's plan (edge-midpoint rule on 256 sub-triangles per triangle) and writes the linear field with the same resultant and first moments (area `Linear` loads, load-area `LinearPressure`), storing the placed total in `Radial::on_plan` for `pattern_total`; `Profile::radial_circle_total` is the analytic total over the full circle. EN and wind refuse domes with the reason.

**Roof shapes, patches and obstructions (Phase 8, roofs).** `snow::roof::geometry` builds the cross-section across a ridge from the objects (areas and rafters give straight pieces, purlins points; pieces on one line join; overlaps at different heights are refused with both names) and recognises flat, monopitch, duopitch, multi-span (every joint a ridge, a valley or a sawtooth step; `RoofGeometry::valleys` with the high points each valley fills from), curved (three or more facets turning one way with their corners on one circle; `RoofGeometry::arc`) and, when no cross-section fits, hipped roofs (`RoofGeometry::hip`; every object on one of the four planes). `faces()` gives the plane parts in plan for both kinds. A snow `Profile` may carry `patches` (plan polygons with a load linear along u or v) added to its pieces: hipped-roof slopes, partial loads span by span, drifts at parapets and projections (`snow::drift_faces`). `place_patch` puts a patch on areas it covers (area load) or partly covers (free polygon or rectangle load on that area), on load areas it covers with a uniform or linear load (a free load listing the load area where it covers part of it), and on rafters and purlins exactly when it is a rectangle (refused otherwise). New definition inputs, all left out of files at their defaults: `SnowRoof::obstructions` (`Obstruction`: parapet along a `RoofEdge` or a projection rectangle, height), `SnowRoof::partial` (`PartialLoading`: members along X or Y, support lines — filled from the roof's frames when empty), `RoofStep::upper_roof` (another roof of the definition: ASCE 7.9 sliding snow, EN μs helper), `En1991Snow::mu4_max`. Wind: `Zone::poly` (hipped-roof zones) and `Zone::friction`/`wind` (EN 7.5 friction zones, applied as global horizontal area loads; internal pressure is not subtracted from them), `RoofOptions::parapet_solidity` and `friction`, `Asce7Wind::procedure` (`Asce7Procedure::Envelope(Asce7Envelope)`: storey forces of Chapter 28 with `WindStoreyForce::envelope_torsion` for Load Cases 3/4 and `ForceSet::EnvelopeTorsional`). With roofs, `envelope::compute` returns `EnvelopeParams` and leaves the roof's horizontal part out of the top storey (minus it where 28.3.3 governs); `envelope::check_roof` accepts flat and equal-slope gable roofs with the definition's θ and ridge, `envelope::roof_zones` places zones 2/3/2E/3E (2T/3T) per wind sense, windward corner and basic/torsional case, and `common::with_envelope_roof_patterns` gives every Load Case 1–4 pattern its `RoofCase` (variant 0/1 corner ±, 2/3 torsional) × ±GCpi. Friction zones also load floor load areas (`RoofLoads::load_areas_global`, global loads carried to the beams) and rafters/purlins (line loads over the tributary true width). `wind::roof_pressures` refuses shapes a code has no rule for, with the reason (EN multispan, ASCE hipped and curved, vaulted roofs).

**Seismic and wind options (Phase 8).** All new inputs are optional and left out of files at their defaults, so older models and their results are unchanged. `Asce7Elf` gains the period systems `StoreyCount` (Ta = 0.1N, 12.8-9) and `ShearWalls` (Ta = Cq·hn/√Cw, 12.8-10/12.8-11, walls per direction in `ShearWalls`), `sds_cap` (12.8.1.3) and `amplify_torsion` with the stored `ax` per storey and direction. Ax (12.8.4.3) needs displacements computed with Ax = 1, so `seismic::compute` takes it from the analysis of the generated cases only when the definition in the model stored no Ax (the loads were made with Ax = 1); generation stores the factors, later previews reuse them. `StoreyForce::amplification` carries Ax into the torsional moment. `SeismicLoads::orthogonal` adds the 100 % + 30 % cases after the directional ones (`generate::orthogonal_slots`; the 30 % part without accidental torsion, as the mean of the ±e patterns when torsion is in the patterns); they have no single direction, so the combination wizard treats them as alternatives. `En1998Lf` gains `ShearWalls` with `walls` (Ct of 4.7/4.8) and `delta` (`DeltaFactor`, 4.3.3.2.4: the lateral forces × δ, torsion must be None). ASCE equation numbers in 12.8 follow 7-22 (one higher than 7-16 from 12.8-2 on). Second pass: `Asce7Elf::cs_method` (`CsMethod::TwoPeriod` default, `MultiPeriod(MultiPeriodSpectrum)` for Method 1, `elf::multi_period_sa`, `response_coefficient_method1`), `Asce7Elf::strength` (`LateralStrength`: direction, plan position, strength, optional storey; `elf::strength_shares` for the Type 1 75 % criterion, which also blocks 12.8.1.3), `seismic::vertical_sds` / `combination_hint` give the capped SDS for Ev, and `En1998PeriodSystem::TopDisplacement { d }` (T1 = 2·√d; `common::period::gravity_as_lateral` runs a linear static analysis of a copy of the model, its own cases switched off and combinations dropped, with mass × g at the storey joints).

**Response spectrum code rules and user seismic loads (Phase 8, batch 10).** `LoadCaseKind::ResponseSpectrum::rules` (`SpectrumRules`, left out of files when off): `scaling: Option<BaseShearScaling>` (V per direction given or `None` = from the seismic definition, `ratio` = share of V, `DisplacementScaling` CodeMinimum / Unscaled / AsForces) and `torsion: bool`. The seismic generator records per direction what it wrote in `SeismicLoads::generated` (`GeneratedDirection`: V, W, governing equation, `minimum` = Cs set by ASCE 7-22 Eq. 12.8-7, and the torsion-only pattern), and `SeismicLoads::spectrum_torsion` adds torsion-only patterns (`{prefix}X-T`) when the moments are in the lateral patterns; both are left out of files at their defaults. The solver (`analysis/spectrum.rs`) computes per horizontal direction Vt (modal combination of the modes' base reactions under that direction's excitation), the force and displacement factors and, in the driver, the static result of the torsion pattern (stiffness of the modal case); `combine_spectrum` multiplies each direction's modally combined response by its factor (displacement values by the displacement factor, via `StaticResult::displacement_mask`) and adds |torsion| before the directional combination. `SpectrumResult::rules` (`SpectrumRulesResult`: per direction Vt, V, factors, torsion pattern; trace lines; the torsion static results, not written) lets section cuts and storey results apply the same (`Adjust::from_result`). A case without rules takes the old path bit for bit (no `rules` in the result file). Errors, not silent results, when V or the torsion pattern is missing. Cd/Ie is not applied to the case: the drift check applies it. The app sets `SpectrumRules::for_code` on new cases from the project region (US and Saudi: scaling and torsion; Eurocode: torsion; otherwise none). `SeismicCode::UserCoefficient` and `UserForces` (`keystone_loads::seismic::user`) produce `DirectionResult`s like the codes (period 0 = none); `StoreyForce::moment` carries user moments and the offset of a given point, applied with the lateral pattern by `add_moment`.

`WindLoads::roofs` (`WindRoof`: areas, load areas, frames with a plan tributary width, ridge axis) and `roof_options` (`RoofOptions`: internal pressure both signs, EN cpi pair, `ZoneFit`, parapet height) add roof pressures. The roof geometry is the snow module's (`snow::roof::geometry`). Each code returns, per wind direction and sign, one list of plan zones per variant (ASCE: the two windward values or the −0.18 band case; EN: positive/negative face cases, the four duopitch combinations, flat I = ±0.2) with net pressures; `common::roof::place` applies a zone set to the roof's objects as −p·n per true area or length in global components (load areas: local 3, their upward normal), so no local-axis convention is assumed. An area or load area carries one pressure: where a zone edge with a change of pressure crosses it, `ZoneFit` refuses with the coordinate to divide at (default), takes the largest pressure or the area-weighted mean; rafters and purlins get exact piecewise line loads. With roofs, the full-load pattern of each direction is replaced by one pattern per wind sign × variant × internal sign, carrying the wall storey forces with that sign plus the roof loads; cases 2–4, the minimum and the EN torsion patterns stay walls only. Those cases must not be reversed, so `wind::one_sign_case` makes the combination wizard use them with one sign (`combinations::default_case_action`, `case_actions`). ASCE parapets (27.3-3) add qp·Kd·2.5·hp·B to the top storey force; EN parapets act through Table 7.2 hp/h and ze = h + hp.

**Pattern live loads (Phase 8, gap L2).** `Model::live_patterns: Vec<LivePatternSet>` (`keystone_core::loads::pattern_live`, not written when empty): per source live pattern the rule, checkerboard, floors (each / all), factor and whether to use the envelope in the combinations, plus what was made (patterns, cases, envelope, replaced combinations). `keystone_loads::pattern_live::compute` splits the source pattern's loads into units (load area entries, shell area loads, the pattern's own frame loads), groups them into levels, finds the support lines per level (columns reaching it, supported joints) and the span of each unit along X and Y (inside span k, or on a line = both neighbours), and lists the arrangements (deduplicated, never equal to the full load). `apply` undoes the previous run on a copy (combinations get the source case back, old patterns and cases deleted), computes the plan there, writes one pattern (same type and category as the source) and case per arrangement with copies of the loaded units' loads (loads without a span in every arrangement), redistributes load areas, builds the envelope (`ComboType::Envelope`: source case ×1, arrangements × factor; its id kept on regeneration) and replaces `Case(source)` by `Combo(envelope)` in the other combinations. The generated patterns belong to `LoadOwner::PatternLive(source)` (read-only, Disconnect forgets them and keeps the envelope as an ordinary combination). Live load reduction treats the arrangement cases as live cases (their patterns keep the source's category); tributary areas skip generated patterns.

Floor load areas (`Model::load_areas`) have no stiffness: `area_to_frame` writes ordinary frame distributed loads (and joint loads for sides without a frame) marked `GeneratedBy::LoadArea(id)`, which the solver, tables and load display treat like any other load. Updating replaces exactly the marked loads (ids of load areas and patterns kept); the session updates them in every load area command and, when `is_stale` finds them out of date, before an analysis.

**Linear pressures and generated-load ownership (Phase 8, floor loads continued).** `LoadAreaLoad::linear` (`LinearPressure`: three points with three values, RFEM's linear surface load; `along_axis` builds "linear in X/Y/Z") is left out of files when unset. `distribute_field` distributes a load area for a linear field restricted to its plane (`methods::Field`, `p = c + g·x` in plane coordinates); the methods weight what each point sends (one-way: simple-span end shares c(2pA + pB)/6, c(pA + 2pB)/6; two-way: h·p(mid-height); tributary: area × p(centroid); openings likewise) and return quadratic `Piece`s (`b` = mid-length bubble, 0 for linear pieces so uniform loads use the old arithmetic), which `distribute` turns into statically equivalent linear `RelPiece`s (`Piece::linear_parts`). Uniform loads reuse the unit distribution; each linear load gets its own. `keystone_core::LoadOwner` names who owns a load (`Model::load_owner`, `pattern_owner`, `load_owners`); the app's tables (`schema::row_owner`), inspector and paste refuse to edit generated loads, and `keystone_core::disconnect` / `Session::disconnect_generated` turn them into ordinary loads in one undo step. Replication copies selected load areas (`edit::Selection::load_areas`, `ReplicateOptions::copy_load_areas`, transforming span direction, global directions, local 3 and linear fields); the callers (Replicate window, `Session::copy_floor`, `insert_floors`) regenerate the floor loads in the same step. `TableId::LoadAreas` edits load areas in the table editor; `State::edit_table` redistributes after its edits and makes storey renames follow (`Model::follow_storey_renames`: grid storey ranges, Z labels, masters).

**Earth and water pressure (Phase 8, batch 10).** `Model::earth` (`keystone_core::earth::EarthPressureLoads`, left out of files when unset) holds wall sets (`WallSet`: areas, `PressureSide` Outside / Inside / +3 / −3, optional `Soil` — γ, γ′, φ′, β, `EarthCoefficient` AtRest{ocr} / Rankine / Coulomb{δ} / Given{k}, ground level, surcharge — and the water table or fluid level with γw), one `PatternSpec` (name, action category) per `PressureKind` (Earth, Surcharge, Groundwater, Fluid), `surcharge_apart`, `create_cases` and the generated pattern and case ids; deleted areas, patterns and cases are forgotten. `keystone_loads::earth::compute` finds each wall's local 3 (Newell normal of its joints) and the side of the soil (inside/outside from the area-weighted centre of the set's areas, falling back to the model's joint centre, otherwise an error asking for ±3), builds the profiles (soil K·σ′v with a kink at the water table, surcharge K·q from the ground down, water) and the loads: soil and surcharge as `AreaLoadKind::ZProfile` (new: (Z, value) pairs from the top down, linear between, held beyond the ends, two points at one Z = a step; `z_profile_value` takes the lower value at a step, `z_profile_value_above` the upper), water as `AreaLoadKind::Hydrostatic`, both along local 3 with the sign pointing away from the soil. The solver evaluates a ZProfile at each element corner from the element's side (above the corner when the element's centre is higher), so steps on mesh lines are exact; every other kind takes the old path bit for bit. `generate::apply` reuses patterns by the new or the previous name and cases by the pattern they run (ids and combinations stay), deletes kinds no longer loaded, and stores the definition; `LoadOwner::Earth` makes the loads read-only, `disconnect` releases them. `Session::preview_earth_pressure`, `generate_earth_pressure` (one undo step), `remove_earth_pressure`; the app's `EarthDialog` (Define › Earth and water pressure…) previews resultants, a stacked pressure diagram and the trace (`TraceUnit::UnitWeight`, `Angle` added). Tables show a ZProfile read-only (values; heights in Options); replication moves its heights with the copy.

### 2.2a keystone-library

```
src/
  lib.rs
  sections/     mod.rs (ShapeKind, SectionEntry, Tabulated, TableMeta, SectionTable, PropertySource),
                format.rs (Keystone table format: parse / write), csv.rs, aisc.rs (AISC Shapes Database
                CSV export → table; r = kdes − tf for W, HP, WT), library.rs (BUILT_IN tables via
                include_str!, Library, Query, Suggestion and Library::suggest (type-ahead),
                user_library_dir with the remembered folder choice, save_table), names.rs
                (parametric names: RHS/SHS/CHS/Rect/FL/SQ/RD/L, producer series prefixes),
                compare.rs (computed vs tabulated, expected per family, with fillets)
  materials/    mod.rs (GradeKind, Status, RowUnits, GradeEntry, MaterialLibrary::built_in, Query,
                changes, reset_to_library, StarterSet, apply_starter_set), parse.rs (material table
                format, joins thickness ranges to their grades)
  later:        rebar sizes, user material library folder
tests/          library.rs (format round trip, every family, search, user folder, AISC converter,
                parametric names, type-ahead, template, folder choice),
                materials.rs (every row parses, EN 1992 Table 3.1 and ACI Ec against their formulas,
                thickness lookup, search, change tracking, starter sets),
                aisc_accuracy.rs (ignored: runs on the user's own AISC export, KEYSTONE_AISC_CSV)
```
Tables live in `data/sections/<family>/<source>.csv` with a `#` header naming source, edition, licence and units; only tables whose licence clearly allows redistribution are built in (today Keystone's own solid bars; findings in `data/SOURCES.md`). Users import producer tables they are licensed to use into their section library folder (`KEYSTONE_SECTION_LIBRARY`, else the per-user application-data folder), which `Library::with_dir` loads beside the built-in ones. An entry becomes a `SectionShape` with nominal dimensions (Keystone computes the properties, with the root fillets when the table gives `r` for parallel-flange shapes, AISC W, HP and WT with r = kdes − tf; rectangular hollow sections keep their corner radius, AISC HSS with tdes and ro = 2·tdes) or, on request, a General section with the tabulated values. `format::TEMPLATE` is a blank table with every column explained. `Library::suggest` is the Name field's type-ahead: entries whose name matches (exact name first), and the parametric shape of a name that defines its geometry (`names::parse_parametric`, dimensions in mm or in; hollow sections get the EN 10219 cold-formed corner radius, 2·t in inches), never a producer table's dimensions. The desktop's Define > Frame sections (`keystone-app/src/dialogs/frame_sections.rs`: type-ahead, drawing, properties, used by) and Add from library… (`section_library.rs`: first-run "Get section tables" panel, import, folder choice) use it.

Material grades live in `data/materials/*.csv` (format in its README: per-row standard, edition, source, units and status). A `GradeEntry` carries a ready `Material` whose optional `grade: MaterialGrade` (in keystone-core) holds the library id and the code data that go beyond the elastic constants (cube strength, fctm, εcu, rebar k/εuk/class, fy,max, thickness ranges). The analysis reads only the plain fields, so grade data never change results by themselves; files without grades are read and written exactly as before. The EN 1993-1-1 check (`steel/en1993/check.rs`, `thickness_strengths`) takes fy/fu of the thickest element from the ranges when the material still has the grade's values. Front ends: Define > Materials (`dialogs/materials.rs`) and its Add from library… window (`dialogs/material_library.rs`); File > New model applies a `StarterSet` to the template.

### 2.3 keystone-solver

```
src/
  lib.rs, error.rs
  elements/     mod.rs, frame.rs (+ frame/foundation.rs: frames on an elastic foundation;
                frame/taper.rs: tapered elements, VaryingSection, element_props),
                shell/ (mod.rs, membrane.rs, plate.rs)   later link.rs, solid.rs, cable.rs
  assembly/     mod.rs, dofmap.rs (joint DOF maps, floor diaphragms and joint constraints, weld
                groups, equation numbering), assemble.rs
  linalg/       mod.rs, factorization.rs (Factorization trait, SymmetricMatrix, solver choice, pivot checks),
                skyline.rs (reference solver), sparse.rs (sparse pattern, supernodal LDLᵀ), ordering.rs (RCM),
                eigen.rs    later lanczos.rs (P4), iterative.rs (P6)
  analysis/     mod.rs, driver.rs (analyze, analysis_mesh), prepared.rs, loads.rs, linear_static.rs, pdelta.rs,
                direct_analysis.rs, modal.rs, spectrum.rs (with the case rules: scaling to V,
                accidental torsion), time_history.rs, frame_mesh.rs, combos.rs,
                free_loads.rs (free loads integrated over the analysis mesh),
                opening_loads.rs (opening loads as forces on the mesh nodes along the opening edges),
                area_edges.rs (line supports and hinges on area edges: edge nodes, node axes,
                hinge nodes and their ties),
                area_mesh/ (mod.rs: build, joints and edge constraints; regions.rs: points of
                interest, lines in areas, cutting into regions; divide.rs: sub-edge divisions,
                balancing, meshing a region; mapped.rs; unstructured.rs (also faces with holes);
                cdt.rs: constrained Delaunay triangulation; planar.rs: faces of a plane graph
                with holes and loose edges; geometry.rs; tests.rs)
                rigidity.rs (centres of rigidity by unit loads: rigid diaphragms, storeys with the floor made rigid),
                diagnose.rs (mechanism and ill-conditioning messages: what is connected at the joint)
                later buckling.rs, nonlinear/, staged.rs, moving_load.rs
  results/      mod.rs, static_result.rs, modal.rs, envelopes.rs, mesh.rs (AnalysisMesh, MeshedArea,
                MeshNodeId, ElementQuality, QualityBand, MeshedAreaResult)
  polygons.rs   plane regions with holes: split / difference / intersection of a polygon by
                cutting polygons (openings), triangulate (the CDT); used by the floor loads
                and the renderer
  post/         mod.rs, section_cuts.rs (cut geometry, forces per case, spectrum and
                combination; linear_response for any linear result), result_lines.rs
                (result line segments, diagrams, integrals), storeys.rs (storey results,
                centre-of-mass drift, column lines and drift statistics shared with the
                drift check)
```
**Eccentric frames and rotated joints.** An eccentric frame (insertion point other than the centroid, or joint offsets) is an element on its centroid line whose `FrameElement::transformation` includes rigid links to the joints (translation rows get −R·[r]×), so every user of the transformation (stiffness, fixed-end forces, end forces, reactions, P-Delta, modes, time history) connects it eccentrically and end/section forces are those of the centroid axis; pieces of a frame split by the analysis-time mesh get the links interpolated along it. A joint with local axes gets equations for its local DOFs; each global DOF map is the combination u_g = Σ R[l][g]·u_l (at most three terms, like diaphragm slaves), its springs enter as Rᵀ·diag(k)·R, imposed displacements are local, and its reactions are projected onto the supported local directions and reported in global axes. Area modifiers scale the shell's constitutive matrices (`ShellElement::apply_modifiers`), on every element of a meshed area. Models without these assignments take the old code paths, bit for bit.

**Shell drilling stiffness.** The flat shell has no physical stiffness for the rotation θz about its normal. `ShellElement::add_drilling` adds ½·kd·Σₙ (θzₙ − ω₀)² per element, ω₀ = ½(∂v/∂x − ∂u/∂y) the in-plane rotation of the bilinear membrane field at the element centre, kd = 10⁻⁴ × the mean bending rotational diagonal (unchanged). Until 2026-10 the penalty was kd·θz alone, which resists a rigid rotation about the normal: every slab node turned by a rigid diaphragm (or by a column's torsion) pushed a moment to ground, so about 0.3 % of a storey torque never reached the supports (a 4 × 4 slab on four columns: 0.297 %; a moment on a slab joint without frames: all of it) and the torsional modes were too stiff (slab verification model T3 −0.9 %). Coupled to ω₀, the element is in equilibrium for any kd (`shell_slab_in_torsion_is_in_equilibrium`, `moment_about_a_shell_normal_reaches_the_supports`). Scale study (kd factor 10⁻⁴ / 10⁻² / 1): Scordelis–Lo roof 20 × 20 1.008 / 1.002 / 0.982 of 0.3024; in-plane cantilever of Shell elements, tip deflection over beam theory, 10 × 1 elements 0.996 / 0.993 / 0.746, 40 × 4 0.998 / 0.997 / 0.973 (membrane locking grows with kd); a beam framing into a wall edge in its plane turns 2.3·10⁵ / 2.3·10³ / 25 times the wall (the drilling stiffness is no moment connection at any useful value). 10⁻⁴ keeps in-plane behaviour as before; in-plane moment connections of frames to shells must be modelled by extending the beam into the wall or with a body constraint, as in SAP2000. The membrane resultants F11, F22, F12 leave out the small skew-symmetric shear the coupled penalty carries (1.2·10⁻⁶ of the shear in the shear-wall cut test), so section cuts through elements are exact to that level and cuts through nodes exactly.

`AnalysisResults::warnings` are `Message`s (serialised as severity, text, cause, help); a mechanism (`AnalysisError::Unstable`, `Buckled`) carries the message `diagnose.rs` built at its joint (unconnected joint, every frame pinned there, a direction no joint supports, or a general mechanism with the frames around it) and `AnalysisError::message(model)` gives every error as a message.

Public: `elements`, `linalg`, `polygons`, `post`, `results` (also glob re-exported at the root) and `analyze`, `analyze_with` (with `AnalysisInputs`: what the analysis takes from the design code a front end has selected, today the AISC 360 C2.3 Pns = Fy·Ae of slender-element steel sections for τb of the direct analysis method, which `keystone_design::SteelDesignSettings::analysis_inputs` computes and the session and the optimiser pass; changing the steel code does not mark existing results stale), `analysis_mesh`, `centres_of_rigidity`, `gravity_joint_loads`, `joint_masses`, `pattern_joint_forces`, `AnalysisError`. `analysis` and `assembly` are private. Frame local axes are `keystone_solver::elements::frame::local_axes`; shell axes and resultant labels are in `keystone_solver::elements::shell`.
**Joint constraints** (`assembly/dofmap.rs`). Floor diaphragms and the joint constraints are one master–slave elimination. Each is a `ConstraintSet` (kind, name, nodes; a weld becomes one Body set per group of joints within its tolerance, found by a sorted sweep and union-find). Its master sits at the centre of mass of its joints (`joint_masses`, X mass; the centroid without mass) and gets equations, after all joint equations, for the master DOFs its joints' constrained DOFs need (the kind's `terms` with a lever arm above the merge tolerance and stiffness behind them; a floor diaphragm always UX, UY, RZ). A constrained DOF's map is the combination Σ c·master (at most three terms: u = u₀ + θ₀ × r restricted to the kind). Order: joint equations (RCM), master equations (floor diaphragms first, then constraints by id), Local-constrained local DOFs of joints with local axes, the local-to-global combination of those joints, the other constrained DOFs, edge constraints. Floor diaphragms keep their zero lever-arm terms and numbering, so their results are bit-identical. Restrained DOFs stay out of constraints (warned), a DOF already taken stays with the first constraint (warned), joints with local axes join Local constraints only. Loads (Tᵀf) and lumped masses (Σ c²·m per equation: products of inertia about the master are not kept) go through the maps. `Prepared::slaved` / `constrained` mark the DOFs; `recover_raw` reports `StaticResult::constraint_forces` (nodal − load − support, in the constrained DOFs; joint constraints only, so result files of diaphragm models are unchanged) and, at a constrained DOF with a spring, takes the spring's own force −K·u as its reaction. `Master::source` tells floor diaphragms (used by `centres_of_rigidity`) from constraints; messages name "constraint X master". Plane section cuts take −Σ (constraint forces on the summed side's joints) of a constraint that crosses them. An `Auto` axis (`ConstraintAxis::Auto`) is resolved before the sets are built by `Model::resolved_constraint_kind` (core: `ConstraintKind::resolve` / `auto_axis`, principal second moments of the model joints' positions by Jacobi rotations; the nearest global axis, a note when ambiguous or turned), which the model check and the review's balance use too, so all three see the same kind; an unresolved Auto counts as Z. Generated joints of meshed areas (`GeneratedJoint::constraints`: the non-weld constraints shared by all corners of an area, corners without local axes) join the sets after the model joints; their forces are `StaticResult::generated_constraint_forces` and their membership `AnalysisMesh::generated_constraints`.

**Tapered elements** (`elements/frame/taper.rs`). A frame whose section has a taper gets `FrameElement::varying` (`VaryingSection`: the section's `TaperLayout`, material, modifiers and where the element lies along the object, so pieces of the analysis-time mesh take their part of the taper); `props` then hold the means over the flexible part, and the direct analysis method's factors on `props` scale the whole profile (`props_at`). Stiffness: exact flexibility method, 1/∫ds/EA, 1/∫ds/GJ and per bending plane F = [[∫(l−s)²/EI + ∫1/GAs, ∫(l−s)/EI], [·, ∫1/EI]], K_jj = F⁻¹ and the rest by equilibrium; integrals by 8-point Gauss–Legendre on pieces split at segment ends and where EA, EI33 or EI22 change by more than 2× (`VaryingSection::pieces`), precomputed for the flexible span. Fixed-end forces: the cantilever's tip translation and rotation ∫M_c(l−s)/EI + ∫V_c/GAs and ∫M_c/EI (pieces also split at every load discontinuity), the thermal gradient's curvature scaled by h_ref/h(s) (h_ref the start shape's depth, which `loads.rs` uses). Geometric stiffness: P·∫θ_aθ_b with the exact bending slopes under unit end displacements (cumulative integrals of 1/EI and s/EI at the Gauss points by the spectral integration matrix of the 8-point rule); for a constant EI these are the Hermite cubics, so the matrix is the consistent one. Deflections integrate M/EI(s); masses are lumped by the lever rule (`end_masses`), self weight is piecewise linear (`weight_pieces`), the restrained thermal force α·l/∫ds/EA. Foundation chains of tapered elements give each sub-element its own stiffness. A constant taper reproduces the prismatic element to 1e-12; prismatic sections take the old code paths bit for bit. The render crate sweeps a tapered frame through its shapes (`mesh_builder::tapered_profiles`, `swept_prototype`; one batch per section, frame length and end offsets).

**Partial fixity.** `FrameElement::release_springs` holds the spring of each released component (zero: fully released). `condense` treats a released component with a spring as an internal DOF joined to the joint by the spring and eliminates it: the same update as a full release with d = K_cc + k_s in place of K_cc, applied to every row and column (k_s → 0 gives the release, k_s → ∞ the rigid end). The foundation recovery adds k_s to the released block and k_s·u_joint to its right-hand side. Verified against slope deflection (`tests/supports_and_releases.rs`).

**Line and area springs.** A frame with a `LineSpring` gets an `elements::frame::Foundation` (3×3 stiffness per length in local axes, from local or global directions): `local_matrices` assembles `pieces` equal sub-elements (beam stiffness of length h plus ∫Nᵀ k N with linear axial and Hermite transverse shape functions, 4-point Gauss) and condenses them node by node (block tridiagonal) to the 12×12 flexible-part stiffness and fixed-end forces, then releases and rigid offsets as for any element. `foundation_results` recovers the flexible-end displacements (released DOFs from the flexible part's equilibrium), the interior nodes by back-substitution, sub-element end forces, section forces with the distributed reaction −k·u(s) (Gauss) and deflections (curvature integrated per piece); `recover_raw` uses it for stations (the sub-element nodes are stations too) and adds the foundation's reactions to the base reaction. Pieces: h ≤ 0.3/β, β = max((k/4EI)^¼, √(k₁/EA)), 1 to 200. **Rotational line springs** (`LineSpring::rotation`, `Foundation::kr`): ∫Rᵀ k_r R with the rotations of the same shape functions (`rotation_shape`: twist linear, θ3 = du2/ds, θ2 = −du3/ds of the cubics), added only when k_r ≠ 0 (translational foundations bit-identical); their distributed moments −k_r·θ(s) enter the section forces next to the point moments; extra pieces h ≤ 0.1/√(kt/GJ) (linear twist) and 0.3/√(kr/EI). `FoundationResults::per_length` gives the foundation's force per length at each station (−k·u with the refined translation, −k_r·θ), which `recover_raw` collects into `StaticResult::line_springs` (per frame, with the resultant summed with the base reaction); `area_spring_results` recomputes −w·K·u per element node for `StaticResult::area_springs` (mean per element in its local axes, resultant). Both enter `flatten` / `with_values` (combinations, spectra, time histories) and are not written while empty; `keystone_solver::resultant_about` moves a resultant's moments to a point; the tables are `keystone_io::tables::results::{line_spring_forces, area_spring_forces, spring_resultants}`. Area springs are lumped per element to `Prepared::area_springs` (node, 3×3 global: Rᵀ·diag(k_in, k_in, k_n)·R·∫Nᵢ dA), assembled after the joint springs, counted in the stiffness checks and reported as joint (or mesh joint) reactions. Models without them take the old paths.
**Orthotropic shells.** `ShellProps::ortho` (`OrthoProps`: membrane, bending and shear matrices in element axes, mass and weight per area) replaces the isotropic `dm`, `db` and the scalar `ds` (a 2×2 `ds_matrix`, scaled by v13/v23 as √(vᵢvⱼ)); `None` leaves the isotropic code path untouched (bit-identical). `Prepared::new` builds it from `ShellSection::ribs` with the rib angle, and `thickness` becomes the overall depth (temperature gradients).

**Line supports and hinges on area edges** (`analysis/area_edges.rs`, built in `Prepared::new` after the shells when `Model::has_area_edges`). Edge nodes: every element edge of the area with both nodes on the segment, each node getting half its length. Supports: springs become a 6×6 global stiffness per node (`Prepared::line_spring`; assembled after the area springs, noted for the DOF stiffness check, reported as reactions like area springs); restraints collect the restrained directions per node (its own restraint included) and pick node axes in which they are coordinate axes (`joint_rot` of a generated node or of a model joint without own axes, springs or settlements; else every touched axis is held with a warning); `Prepared::restraint` returns the combined restraint. Hinges: per (area, edge node) a new node `NodeOwner::Hinge(area, line node)` replaces the line node in the area's elements; its released directions (orthonormal per translation/rotation) are its DOF slots and get equations in the numbering where they have stiffness (or a spring); `tie_hinge_nodes` (after the edge constraints) makes each global DOF the line node's map plus the released directions' components (at most three terms; more, e.g. an oblique release at a diaphragm joint, keeps the line's map with a warning), `keep_hinge_ties` stores the equations for the hinge springs (assembled on them). Reactions: the hinge node's element forces are added to the line node before reactions are taken; prescribed displacements are copied to it; its mass goes to the line node (`lump_to_joints`) and its released equations have no rigid-body influence (modal participation).

**Line and area springs.** A frame with a `LineSpring` gets an `elements::frame::Foundation` (3×3 stiffness per length in local axes, from local or global directions): `local_matrices` assembles `pieces` equal sub-elements (beam stiffness of length h plus ∫Nᵀ k N with linear axial and Hermite transverse shape functions, 4-point Gauss) and condenses them node by node (block tridiagonal) to the 12×12 flexible-part stiffness and fixed-end forces, then releases and rigid offsets as for any element. `foundation_results` recovers the flexible-end displacements (released DOFs from the flexible part's equilibrium), the interior nodes by back-substitution, sub-element end forces, section forces with the distributed reaction −k·u(s) (Gauss) and deflections (curvature integrated per piece); `recover_raw` uses it for stations (the sub-element nodes are stations too) and adds the foundation's reactions to the base reaction. Pieces: h ≤ 0.3/β, β = max((k/4EI)^¼, √(k₁/EA)), 1 to 200. Area springs are lumped per element to `Prepared::area_springs` (node, 3×3 global: Rᵀ·diag(k_in, k_in, k_n)·R·∫Nᵢ dA), assembled after the joint springs, counted in the stiffness checks and reported as joint (or mesh joint) reactions. Models without them take the old paths.

**Section cuts and storey results (post-processing).** A `SectionCut` of the model is resolved into contributions (`post::section_cuts::prepare`, with the analysis mesh of meshed areas): frame ends at cut joints (station forces), frames crossed between stations (forces interpolated, moments carried on by the shear), area element corners at cut joints (the elements' nodal forces, `AreaResult::nodal`: global forces on the element at each corner, one per area joint or four per mesh element; combinable like every result value but not written to result files) and area elements crossed between corners (stress resultants integrated with three Gauss points). The resultant is the force the summed side exerts on the rest. Static cases are evaluated directly; response spectrum cases mode by mode and combined by `analysis::spectrum::spectrum_peaks` (the case's own modal and directional rules, shared with `response_spectrum`); combinations apply their rules to the six components. Storey results cut each storey at its bottom and add masses (`joint_masses`), centres of rigidity (`centres_of_rigidity`: Fx, Fy, Mz on each diaphragm master, one factorisation, `solve_many`) and drifts (`post::storeys::column_lines`/`drift_stats`, which the design drift check calls too). Storey results also give the centre of mass's displacement and drift (`FloorPoint`: rigid fit of a diaphragm's joints, or the mass-weighted mean of a level's joints; the bottom read at the upper centre of mass) through `section_cuts::linear_response`, which evaluates any six values linear in a static result for cases, spectrum cases (per mode) and combinations; and centres of rigidity of every storey (`storey_centres_of_rigidity`: a storey without a rigid diaphragm gets a temporary one on a model copy, one factorisation each). Floor diaphragm forces (`StaticResult::diaphragm_forces`, keyed by `MeshNodeId`, `#[serde(skip)]`) are recovered with the joint constraint forces; plane cuts add −Σ of them on the summed side of a diaphragm that crosses the cut. Result lines (`post::result_lines`) are resolved like cuts into segments per analysis element (elements beside an edge the line runs along share the segment with weight ½), sampled at five points per segment and integrated with three Gauss points; `Model::result_lines` and `Model::storey_stiffness` are ignored by `history::analysis_unchanged`, so their commands keep the results. The session's storey and cut commands use `Session::edit_keeping_results` (and undo between states that differ only in storeys and cuts keeps the results), since the analysis does not depend on them.


**Analysis-time meshing.** Two kinds, both leaving the model's objects whole and reporting results per object. *Frames* (`frame_mesh.rs`): a frame is split into pieces at joints lying on it that something else uses; results are stations along the object. *Areas* (`area_mesh/`): an area whose mesh setting (`Area::mesh`, else `AnalysisOptions::area_mesh`; "none" by default) is not "none" is divided into shell elements:
1. Points of interest go into one pool merged within the merge tolerance: corners, used joints on edges or inside, the ends and crossings of lines lying in the area (frames, other areas' edges, grid lines for "auto"). Lines crossing from boundary to boundary cut the area into regions; lines ending inside and joints inside stay as constraints of their region.
2. Each region edge is split at every pool point on it, from any area, into sub-edges. A sub-edge gets one number of segments, the largest any region using it asks for, so neighbouring meshes have the same joints on shared edges (conforming). Convex four-sided regions without constraints are mapped once the counts of opposite sides are balanced (the smaller side is raised, at most to 3 × its wish + 4; otherwise the region is meshed freely). Free regions want even counts.
3. Mapped regions: node (i, j) where the lines joining the i-th nodes of opposite sides cross, in the bilinear parameters of the corners (with even divisions exactly `edit::divide_area`). Free regions: coarse boundary (every other node) and a square lattice of twice the size, a constrained Delaunay triangulation (Lawson insertion, Sloan constraint recovery, constrained Delaunay flips), greedy pairing into quadrilaterals by shape, every quadrilateral split into four and every triangle into three through the given edge midpoints, Laplacian smoothing that never worsens an element. With an odd count left the split is skipped (quadrilateral-dominant with a few triangles, warned).
4. Pool points that are model joints stay those joints; the other nodes are *generated joints*, node indices after the model joints in `Prepared` (`positions`, `generated`; `restraint()`, `diaphragm()`, `node_name()` "~n (mesh of area A)"). They get the diaphragm all corners of their area share and, with "restrain edges", the restraints both corners of their edge share. Frames are split at generated joints on them like at any used joint.
5. A generated joint on an edge of an unmeshed area (one element) gets an edge constraint: its DOF maps are (1 − t)·map(a) + t·map(b) of the edge's joints (`DofMap` combinations of at most three equations; terms of the same equation merge), so it has no equations of its own, its mass goes to a and b, and the sparse pattern and skyline profile follow from the maps as for diaphragms.
*Openings* (see 2.1): the edges of every opening cutting a meshed area are added to its lines (clipped to it; opening corners are used joints, so they stay model joints and mesh nodes). An area with openings is not cut by the boundary-to-boundary rule of step 1 but into the faces of the plane graph of its boundary and lines (`planar.rs`: every edge walked once each way turning right, edges with the same face on both sides taken out as *loose* edges (constraints of the face they lie in), outlines of pieces inside a face made its holes); faces inside an opening are dropped, joints inside openings ignored. Faces with holes are meshed by the free mesher (hole chains even like the boundary, lattice points and the kept triangles outside the holes, hole edges constrained), so no element lies in an opening and the element area is the net area exactly; frames along an opening's edges are split at the mesh nodes on them. A face whose outline touches itself at one point (an opening touching an edge or another opening at a corner) is an error. Areas without openings take the old path bit for bit.
6. Results: `AreaResult::forces` keeps one row per area joint (for a meshed area the mean of the elements meeting there), `AreaResult::mesh` (only for meshed areas, not written otherwise) the node displacements and element corner resultants; `StaticResult::generated_reactions`; `AnalysisResults::mesh` the geometry with element quality (aspect, equiangle skew, warp, Jacobian ratio, `QualityBand`) and a summary; `AnalysisStats::area_elements`, `mesh_joints`. All new fields are skipped when empty, so models without meshed areas give byte-identical results and files. `joint_masses`, `gravity_joint_loads` and `pattern_joint_forces` share generated joints' values to the area's corners by mean value coordinates (totals and first moments kept).

**Equation solvers (`linalg`, roadmap P2).** Every analysis assembles a `SymmetricMatrix` in the storage of the model's solver, factorises it once and solves through the `Factorization` trait (`solve`, `solve_many`, `diagnostics`: ill-conditioning warnings per equation and the pivot `Inertia`). Users: static and P-Delta cases and the direct analysis method (`Prepared::factorize`), modal cases (subspace iteration calls `solve_many` once per iteration; response spectrum and modal time history use its modes), and direct integration time history (its effective stiffness K·(1+α)(1+a₁β) + (a₀ + …)M is built on the same storage and factorised once).
- **Skyline** (`skyline.rs`): LDLᵀ in the equation order of reverse Cuthill-McKee (`ordering.rs`, also used to number the equations for both solvers), one thread; the reference.
- **Sparse** (`sparse.rs`): the upper triangle in compressed columns, built directly from the joint connectivity (every equation pair of joints that share an element, diaphragm master equations included; no skyline is built). Factorised by the [`faer`](https://codeberg.org/sarah-quinones/faer) crate, version pinned (`=0.24.4`, pure Rust): approximate minimum degree ordering, supernodal (or, for very sparse factors, simplicial) LDLᵀ with multithreaded dense kernels, blocked multi-RHS solves. The ordering and symbolic factorisation are made once per model (`Prepared::sparse_structure`) and reused by every factorisation with that pattern (P-Delta iterations, time history). Element matrices are computed in parallel; the scatter into the sparse storage runs in parallel by blocks of columns (P3, `assembly::assemble_all`, from 2,000 elements): each block takes the elements that reach its columns in element order and makes only the additions into its own columns, so every entry receives the same additions in the same order as a one-thread scatter (tested bit for bit). `solve_many` solves fixed blocks of four right-hand sides, so results do not depend on the number of threads (checked bit for bit with 1 to 16 threads on the 10k-equation benchmark models).
- **Choice** (`SolverKind::choose`): `AnalysisOptions::equation_solver` is `Auto` (default), `Skyline` or `Sparse`. `Auto` uses the skyline below 1,000 equations, where both take the same time (measured, see `bench/README.md`), and the sparse solver from there on (15 times faster at 10k equations, 35 times for a frame and 240 times for a slab building at 100k). The option is not written to `.ksm` files while it is `Auto`.
- **Diagnostics.** `faer` stops only on an exactly zero or non-finite pivot. The skyline's checks are therefore applied to the sparse factor's D, in elimination order, mapped back to equations: a zero or negative pivot, or one that lost 11 digits against the original diagonal, is a mechanism (`Unstable`, or `Buckled` in a P-Delta state); 6 digits give an ill-conditioning warning; the count of negative pivots (inertia) is available for Sturm checks. Pivots depend on the elimination order, so the two solvers can name different DOFs of the same mechanism (the sway mechanism of a pinned portal: skyline "joint 4 RY", sparse "joint 2 UX"). To keep messages as they were, when the sparse solver finds a problem on a system whose skyline profile is at most 25 million numbers (200 MB, a few seconds), the analysis factorises again with the skyline and reports (and solves with) that. Above that size the sparse solver's own findings are reported: the same checks, at a DOF of the same mechanism or ill-conditioned region, possibly a different one than the skyline would name.
- **Agreement.** Results of the two solvers agree to round-off: static, P-Delta and direct integration results to about 1e-11 relative (worst 2e-9 on thin-plate shell forces), checked by running every solver test with both (`tests/parity`). Modal results agree to the subspace iteration's convergence (eigenvalues 1e-8, vectors of the highest modes 1e-5), except that a mode shape's sign is arbitrary and may differ between solvers (the sign follows round-off in the projected eigenproblem), as may the split of repeated eigenvalues into modes. Design results can report the other end of a symmetric member when two stations tie, and the design ratio labels of the 3D view (which give priority to the higher ratio, in exact comparison) can pick another of two members with equal ratios.

### 2.4 keystone-design

```
src/
  lib.rs
  common/       mod.rs, status.rs (CheckStatus, EnvelopeSide), trace.rs, settings.rs (DesignSettings),
                edition.rs (CodeFamily, CodeEdition, AnnexId, DesignStandard, ClauseRef),
                registry.rs (implemented editions and their engines, superseded editions),
                ndp.rs (NDP sets from data/codes), profile.rs (CodeProfile),
                member_rows.rs, member_sets.rs, dispatch.rs, optimize.rs,
                progress.rs (DesignProgress, run_with: counting and cancelling whole-model runs),
                envelope.rs (DesignMode, envelope_basis, steel_settings: envelope design),
                live_reduction.rs (ReducedBasis, reduced_results: the live load cases'
                member forces × the members' factors, combinations evaluated again;
                trace_section for the check sheet),
                serviceability/ (mod.rs, deflection.rs, drift.rs, settings.rs)
  steel/
    mod.rs
    section.rs  shared section geometry for steel checks
    aisc360/    mod.rs (360-16 registration), edition.rs (Spec: 360-16 / 360-22), params.rs,
                classify.rs, tension.rs, shear_lag.rs (Table D3.1 HSS cases), compression.rs,
                flexure/ (mod.rs, i_shapes.rs, tubes.rs, bars.rs), shear.rs, interaction.rs,
                angles.rs (single/double angles, tees; E6 connectors), h2.rs (H2-1 for any shape),
                torsion.rs (H3: HSS, DG9 warping torsion), sidesway.rs (storey Δ2nd/Δ1st, B2),
                check.rs, trace.rs
    aisc360_22/ mod.rs (360-22 registration, what changed, public 360-22 functions),
                materials.rs (Table A3.1 from data/codes/aisc360/2022/)
    en1993/     mod.rs, params.rs, classify.rs, effective.rs, resistance.rs, buckling.rs, check.rs,
                angles.rs (single angles, tees, double angles: own driver and check sheet),
                sheet/ (mod.rs, classification.rs, cross_section.rs, flexural.rs,
                lateral_torsional.rs, interaction.rs)
  concrete/
    mod.rs
    section.rs  shared strain-compatibility column section (SectionLaw)
    diagram.rs  column interaction-diagram data (ColumnInteraction)
    flange.rs   T- and L-beams: the flange (Tee section, slab areas, given), effective widths per code, zero-moment lengths
    aci318/     mod.rs, params.rs, beam.rs, column.rs, sway.rs (6.6.4.6 storey δs), check.rs, trace.rs (+ trace/tests.rs)
    en1992/     mod.rs, params.rs, beam.rs, column.rs, section.rs, check.rs, trace.rs
```
Paths: the crate root re-exports the commonly used items (`check_steel_model`, `design_concrete_model`, `ConcreteResults`, `CheckStatus`, `EnvelopeSide`, `DesignSettings`, `CodeEdition`, `DesignStandard`, …); modules are reached by their full path (`keystone_design::common::trace`, `keystone_design::steel::en1993`, `keystone_design::concrete::aci318::BeamMode`). Tests are named by material and code: `tests/steel_aisc360_*.rs`, `tests/concrete_en1992_*.rs`, `tests/common_*.rs`.

**AISC torsion, H2, E6 and the storey ratio.** `SteelDesignParams` gained four inputs, all left out of files at their defaults so old models design as before: `torsion` (off), `warping` (`WarpingRestraint`, free at both ends), `interaction` (`InteractionMethod::H1`) and `connectors` (`Option<Connectors>`, spacing and kind). With torsion on, `check::check_frame_with` adds per station either H3.1/H3.2 for HSS (`torsion::hss_torsional_strength` once per member; above Tr = 0.2Tc the H1 interaction is replaced by H3-6, the larger Vr/Vc of the two axes as 360-22 states) or H3.3 for open shapes when the result carries torque: `torsion::twist_derivatives` solves GJ·φ′ − ECw·φ‴ = T(x) exactly for the analysis torque diagram (linear between stations, jumps at point-load stations found from the frame loads, the value before the load extrapolated), with the end warping conditions; `open_torsion_check` adds σw = E·Wno·φ″, τw = E·Sw·φ‴/t and τt = G·t·φ′ (pure torsion only for angles, tees, double angles and bars) to the flexural and axial stresses and checks them against φ·min(Fy, Mn33/S33) (H3-7/H3-9) and φ·0.6Fy (H3-8). Results: `GoverningPoint::torsion`, `MemberCapacity::torsion`, `MemberCheck::max_torsion` (skipped in JSON when absent), and "H3-6" or "H3-x torsion (H3.3)" as the governing equation. The trace gets a torsion section and shows the twist derivatives as a·φ′, a²·φ″, a³·φ‴ (free of units). `h2::h2_general` evaluates H2-1 at the section corners (flange and stem tips of tees and double angles, the resultant moment of round shapes) with Fcb = Mc/S at each point, so each flexural term is ±Mr/Mc. E6 lives in `compression_with`: a double angle with connectors gets the modified slenderness about axis 2 (`CompressionStrength::built_up`), and an E6.2(a) violation is a member note. `sidesway::storey_amplification` computes the storey ratio from `keystone_solver::post::storeys`: Δ2nd/Δ1st where every P-Delta case of a source has a first-order twin (same loads, no P-Delta; combinations superposed from the twins), otherwise B2 of A-8-6/A-8-7 for first-order sources with H/ΔH from the lateral result with the largest storey shear in that direction (shear ≥ 1 % of the storey load; the smallest H/ΔH picked sources that drift there only by torsion) and RM = 0.85 by default; limits 1.7 (two runs, direct analysis method) or 1.5 (nominal stiffness). The session computes it for the steel design combinations (`Session::sidesway_report`) and the model review shows it as `stability.sidesway`.

**Concrete design input (T-I).** `ConcreteDesignParams` (shared by ACI 318 and EN 1992) holds the nominal cover to the links per face (`nominal_cover: Option<NominalCover>`, EN cnom / ACI specified cover), the link and bar diameters, and optional rebar grades (`rebar_material`, `link_material`: model materials of kind Rebar whose fy replaces the numeric `fy`/`fyt`). The engines read the axis distances `cover_top/bottom/side`; every entry point (`design_frame_with`, `trace_frame_at` of both codes) first calls `params.resolved(model)`, which derives a = cnom + (Øw + Ø/2) (beams in check mode use the provided top/bottom bars) and takes fy from the grade, so the engines are unchanged. `nominal_cover: None` means axis distances given directly: settings from files written before T-I. Files: `ConcreteDesignSettings` is (de)serialised through `ConcreteDesignSettingsFile`; a missing field reads as `None` except for the former default (60 mm with Ø10/Ø20), which reads as the default 40 mm nominal cover (bit-identical axis distance) and is written back in the old form, so the reference file and the design results of old models are unchanged (`tests/concrete_cover_migration.rs`, with an ignored dump used to compare results and check sheets before and after). Check sheets show c = cnom + Øw + Ø/2 when a nominal cover is given. A missing or unusable grade falls back to the number with a note in the results.

**Concrete T-beams, sets, sway and second order (2026-10-17).** New `ConcreteDesignParams` fields, all left out of files at their defaults (so existing files and results are unchanged): `flange` (`FlangeInput`: none, from the slab, given), `statically_determinate` (ACI 9.6.1.2), `sway_magnification` (ACI 6.6.4.6, `Off` by default) with `beta_ds`, and `second_order` (EN 5.8.5, nominal curvature by default); `Ec2Ndp::gamma_ce` (5.8.6(3)) is a new NDP of the recommended set (revision 2). `BeamGeometry` now describes the web (`b` = bw) plus an optional `SlabFlange` and the spans; `beam_geometry_in(model, frame, …)` finds the slab flange, the code engines turn it into be (ACI, once per member) or beff (EN, per station from the zero-moment region of the station's result, `flange::zero_moment_length`). Concrete whole-model and single-frame runs go through `common::member_sets::design_concrete_frames_aci/ec2` (sets designed as one member, as for steel), and `concrete_frame_result` gives the check sheet the stations of a set. ACI sway magnification needs the other columns of the storey: `design_frame_with`/`trace_frame_at_with` take the design settings (`None` from the public per-frame functions: the frame's own parameters are used for every column of the storey); `sway::column_sway` splits the combination into its static cases (linear additions only) and computes the storey sums per result. EN columns with torsion above 6.31 evaluate N–M with the bars less ΣAsl (`design_column`'s `select(asl_t)`).

**Code editions (decision 0004).** A design code is a `CodeFamily` (AISC 360, ACI 318, EN 1993-1-1, EN 1992-1-1); a `CodeEdition` is one edition of it ("AISC 360-16", "EN 1993-1-1:2005"), stored in files by that designation. Each code module declares the edition it implements (`EDITION`) and a `REGISTRATION` with its engine (function pointers for checking a model, one frame and tracing a station), listed in `common::registry::REGISTRY`; `common::dispatch` finds the engine of the edition selected in the settings there. A new edition is a new module registered beside the old one, never a change in place. Where two editions share most clauses, one implementation may serve both, parameterised by the edition, as long as the older edition's results stay bit for bit the same: AISC 360-16 and 360-22 run the code of `steel/aisc360/` with the edition in the calculation context (`aisc360::Tr` carries an `edition::Spec`), the clauses that changed branch on it, and `steel/aisc360_22/` holds the 360-22 registration, its list of changes and its data (E3). Results of a new edition with the same result type use the existing `SteelCheckResults` variant (the `Aisc360_16` variant holds AISC 360 checks of either edition; each trace names its edition).
- Settings: `SteelDesignSettings::standard` and `DesignSettings::concrete_standard` hold a `DesignStandard` (edition + NDP set). Absent means the family's *legacy* edition (`CodeFamily::legacy_edition`: AISC 360-16, ACI 318-19, EN 1993-1-1:2005, EN 1992-1-1:2004) with recommended NDPs, now and in later versions, so old files keep their results; the legacy standard is not written. Editions the program does not implement are refused when reading, never designed to another edition.
- Traces carry their edition (`CheckTrace::edition`); `clause_refs()` qualifies the short clause tags ("AISC 360-16 F2-1"). `DesignSettings::steel_label()/concrete_label()` give the stamped standard ("EN 1993-1-1:2005 + NDPs: recommended (modified)"), shown in check-sheet headers and the design results table (`DesignRun::standard`).
- `DesignSettings::code_profile()` (also `DesignSession::code_profile()`) lists the selected codes for reports; `CodeProfile::warnings()` and `registry::edition_warnings()` name editions superseded by newer ones (data table `registry::SUPERSEDED`); when the newer edition is implemented the note says it is available ("AISC 360-22 is available: select it as the edition.").
- **Parallel design (P3).** Whole-model runs (`check_steel_model`, `design_concrete_model`, the engines' `check_model` / `design_model`) design members with rayon and collect in frame order; member sets are prepared and checked once each (in parallel) before the frames. The optimiser selects its groups in parallel (each on the current model with only its own sections changed). A member's result depends on that member alone, so results are bit-identical to designing the members one by one (`tests/common_parallel_design.rs` compares the JSON of every member for each code).
- **Progress and cancel (U5).** `common::progress::run_with` runs a whole-model design on a rayon pool of its own whose threads know the run's `DesignProgress`; the model-wide drivers wrap each member in `progress::member` (in `member_sets::design_frames` for steel, the concrete engines' loops), which counts it and, after `cancel`, unwinds the run with a `Cancelled` payload (no panic hook). Results are bit-identical with or without progress.
- **EN 1993-1-1 angles, tees and double angles.** `en1993::check::check_frame_with` and `trace_frame_at` hand these shapes to `en1993/angles.rs` before anything else, so the I/H, channel, hollow and bar paths are untouched. Its driver produces the same `Ec3MemberCheck` (section, member, classes, effective, trace); single angles are designed about u-u/v-v (moments resolved; `FlexuralBuckling`/`SectionResistance` "y"/"z" slots hold u/v), tees and double angles about local 3/2. One implementation computes and records (`angles::Rec`, like `aisc360::Tr`). New `Ec3Params` fields `angle_web_member` (BB.1.2) and `connector_spacing` (6.4.4) are left out of files while off/zero; `moment_factor_bounds` uses the principal diagrams of single angles. Class 4 in bending is refused.
- **Envelope design (U5).** `DesignSettings::mode` (not written while `Enumeration`). `envelope_basis` reduces the selected sources per frame and station to four envelope combinations added to a copy of the model, whose sides are the eight sign corners of P, M2, M3 (shears and torsion at their largest magnitude; moments as magnitudes for steel, signed extremes for concrete). For EN 1993-1-1 `steel_settings` gives every frame the smallest C1 and the largest Cmy, Cmz, CmLT of the user's combinations (`en1993::check::moment_factor_bounds`, new `Ec3Params::cm`), since those factors are not monotone in the moments. The session's `DesignRun::envelope` keeps that model and results; check sheets, tables and the CLI name the envelope combinations through `DesignRun::basis` / `source_name`.
- **Live load reduction (Phase 8, gap L1).** `DesignSettings::live_reduction: Option<keystone_loads::live_reduction::LiveReduction>` (not written when off). The factors are load-code rules, so they live in `keystone_loads::live_reduction` (design now depends on loads, as section 3 allows); `compute` gives `Reductions` (per member the area, floors, L0, KLL or ψ0, the factors of floor, garage and roof live cases and a trace; the cases reduced and how). The session's `run_design` builds a `ReducedBasis` first (`reduced_results`: a copy of the results where the reduced frames' forces in the reducible live cases are multiplied — axial force only for columns by default — and every combination's results of those frames are evaluated again with the solver's `evaluate_combinations` on frames-only case results; all other values bit-identical) and designs (or builds the envelope) from it; `DesignRun::live_reduction` keeps it, `basis()` returns it, `trace()` puts the reduction section first, rows carry `MemberRow::live_reduction`. Deflection and drift checks use the analysis results (no reduction).
- **Calculation records (`Traces`).** A record (`CheckTrace`) takes about 50 kB per member; `Traces::Skip` (`check_steel_model_with`, `design_concrete_model_with`) builds none. Designing one member again (`check_steel_frame`, `design_concrete_frame`) with the same results, sources and settings gives its full result with the record a kept run would have had. The session's runs skip them (below); the public functions without `_with` keep them.
- NDPs are data: `data/codes/<family>/<edition>/<annex>.toml` with source, licence and revision, embedded by `common::ndp` and read into the code's NDP type (`Ec3Ndp`, `Ec2Ndp`; every field required, no unknown keys). Choosing a set copies its values into the settings (`apply_ndp_set`); the project may change single values and `ndp_changes()` lists them.

### 2.5 keystone-io

```
src/
  lib.rs
  format/       mod.rs, ksm.rs (read/write), version.rs, migrations/ (mod.rs, v1_legacy.rs)
  tables/       mod.rs, results.rs (Table, TableFmt and Style: Export (CLI CSV, unchanged),
                Display (on screen) or Exchange (screen units, six digits: spreadsheet export)),
                design.rs,
                input/ (the input tables, moved from the desktop in P9-2 so the CLI uses them:
                mod.rs, table_id.rs (TableId/ResultTable with stable keys "joint-loads",
                sheet names, INPUT, all(), has_ids), columns.rs, rows.rs, cells.rs, objects.rs
                (RowKey::stable_id, Ctx::by_id), edit.rs (set_cell, validate, edit_model: the
                follow-ups of a table edit: floor load areas distributed again, cut areas
                meshed, storey renames followed), parse.rs (cells, TSV and CSV), paste.rs
                (plan_rows / plan_rows_since: rows matched by ID, else name; cells that read as
                before are left alone)),
                exchange.rs (export of tables and table sets with filters to .xlsx / CSV,
                import planning with a per-row change list, apply_import), xlsx.rs (minimal
                SpreadsheetML writer and reader)
  zip.rs        zip writer (shared with the .docx export) and central-directory reader
  import/       mod.rs, sections_csv.rs, dxf.rs (ASCII DXF to flat 2D geometry for background
                layers: entities, blocks, layers, $INSUNITS, import report)   later ifc.rs, s2k.rs
  export/       mod.rs (placeholder)                 later json.rs
```
**Tables and spreadsheets (P9-2).** Every number column of every table names its unit in the header (a test walks every table of the mixed building; identifiers, counts and ratios are named as such, load values have a Unit column). Rows of named objects (joints, frames, areas, openings, member sets, groups, materials, sections, patterns, floor load areas, cases, combinations, storeys, section cuts) carry their **stable ID**, the arena id that an object keeps through renames, edits and saving and that is never reused: copies from the table editor, exports and imports have an `ID` column, and a pasted or imported row with an ID updates (and renames) that object instead of adding a new one. IDs that are not in the model, repeated, or whose object has another existing name fall back to the name, with a note. Loads, area edges and generated loads have no IDs (loads are matched by pattern and object, in order). Exports use the screen's units with six significant digits; a cell left as exported never changes the model (compared with the model before the import, so values with more digits and references to rows another sheet renamed survive a round trip). An import plans every sheet on a copy of the model in dependency order (`IMPORT_ORDER`), lists added, changed (before → after) and renamed rows and the rows not applied with the reason, and `apply_import` replays it inside one undoable edit; rows missing from a sheet are kept. Named **table sets** (`keystone_core::TableSet`: table keys plus a `TableFilter` of group, load cases/combinations and text) are saved in `Model::table_sets`; built-in sets are "input", "results" and "all". The CLI's `keystone tables list | export | import | set` uses the same code.
A `Document` also carries a front end's `workspace` (an opaque JSON value, written as the file's optional `workspace` section only when present: `document_to_string_with`, `save_document_with`), so files without one are byte-identical. `load_model`, `save_model`, `load_document`, … are re-exported at the crate root; tables are `keystone_io::tables::results::…` and `keystone_io::tables::design::…`. `serde_json` is built with `float_roundtrip`, so every number reads back exactly as written and saving and opening a model never changes it (the default parser could be one bit off; tested in `tests/file_format.rs`; loading a 195 MB file takes as long as before).

### 2.6 keystone-session

```
src/
  lib.rs        Session (model, path, dirty, history limit, selection, results, analysis job,
                revisions, design), new / open / from_document_str / with_design,
                replace_model, save_as, set_units, display_name, next_revision
  history.rs    edit, amend_last (a follow-up joined to the last undo step), undo, redo,
                jump_to, history (HistoryInfo), Changed; every edit is checked against the
                locked groups (refuse_locked undoes it; take_lock_refusal gives the message)
  selection.rs  Selection (object ids), prune, to_edit
  analysis.rs   analyze (synchronous), start_analysis / poll_analysis (background job), set_results,
                analysis_error (the last failure, valid while the model is unchanged)
  design.rs     DesignKind, DesignRun (envelope, basis, source_name), RunOutput, run_design,
                run_design_with_progress, DesignProgressInfo, member_count, RowSummary,
                DesignSession (settings, steel/concrete runs, job, deflection and drift results),
                run_design / start_design / design_to_start / poll_design / clear_design,
                design_progress / cancel_design (DesignPoll::Cancelled keeps the previous run),
                valid_run(s), row_of, check_deflections, check_drift
  commands.rs   named commands: delete_selection, assign_restraint, assign_frame_section,
                assign_shell_section, remove_unused_joints, join_frames,
                create_member_set, dissolve_member_sets, generate_member_sets
  modelling.rs  assign_insertion_point, assign_frame_modifiers, assign_area_modifiers,
                assign_frame_axes, assign_joint_axes; disconnect_joints, connect_joints,
                add_points_to_area_edges, align_joints, trim_extend_frames, change_labels
                (LabelTargets); quick_draw_frame / _braces / _secondary_beams / _area
  openings.rs   EdgeShape, edge_arc, set_area_edges (curved edges by radius), add_circular_area,
                polygon_problem (plane, simple, distinct corners), add_area (any simple polygon;
                the automatic mesh above 4 corners), add_opening, add_opening_in_areas
                (OpeningShape: rectangle or circle at the centroid), delete_openings, auto_mesh
  constraints.rs set_joint_constraints, assign_joint_constraint (ConstraintAssign: Add,
                Remove, Replace), clear_joint_constraints, assign_line_springs,
                assign_area_springs
  named_sets.rs named frame and area modifier sets (add / edit / delete / assign; the model
                side is keystone_core::properties::named_sets: objects tagged with the set
                while their modifiers match, edits followed, deletes keep the values)
  supports.rs   support types (add / edit / delete / assign, assign_support_preset,
                remove_supports, support_types_from_joints) and release types (same,
                ReleaseCommand with stability warnings)
  groups.rs     group commands, each one undo step that keeps the analysis results
                (history::analysis_unchanged ignores storeys, section cuts, groups and saved
                selections) (create_group, rename_group, set_group_color, delete_groups,
                add_to_group, remove_from_group, add/remove_selection…), saved selections
                (save_selection_rule, delete_selection_rules), set_group_locked, current group
                (set_current_group, current_group, join_current_group: objects_created_since a
                mark join it in the drawing's undo step), evaluate_rule (design conditions
                from the valid runs), select_objects / select_group / select_by_rule with
                SelectMode (Replace, Add, Remove; not undo steps)
  demo.rs       demonstration models built through the session: build_mixed_building (template,
                seismic and wind loads, LRFD and Ω0 combinations made by the wizard's engine from
                saved combination settings, design settings, rounds of
                steel optimisation and load regeneration, design, drift, deflection, review),
                MixedBuildOptions, MixedBuildReport (`keystone new mixed --complete`)
  seismic.rs    preview_seismic_loads, generate_seismic_loads, remove_seismic_loads
  result_lines.rs add / change / delete result lines (results kept), result_line_results
  storeys.rs    preview_storeys, set_storeys, generate_storeys; floors: apply_floor_table
                (levels move, the model with them, one undo step), insert_floors, delete_floor,
                copy_floor, object_mark / objects_since / copy_drawn_to_floors (drawing on
                similar or all floors, amended into the drawing's undo step); add / change /
                delete section cuts; section_cut_results, storey_results (with centres of rigidity)
  wind.rs       preview_wind_loads, generate_wind_loads, remove_wind_loads
  snow.rs       preview_snow_loads, generate_snow_loads, remove_snow_loads
  pattern_live.rs preview_pattern_live_loads, generate_pattern_live_loads,
                remove_pattern_live_loads (each one undo step)
  project.rs    set_project_info, set_report_settings (one undo step each, results kept; empty
                project information and the default report are not stored)
  definitions.rs File › New from an existing model: definitions_of (standards, units, materials,
                sections, section lists, patterns, cases, combinations and wizard settings,
                spectra, time functions, support/release types, named property sets,
                diaphragms, constraints, joint patterns without values, parameters, analysis
                options; grid and storeys and the report layout on request; no geometry, no
                object loads or groups, no generated seismic/wind/snow/earth definitions),
                copied_items (the list with counts shown before creating), design_of (design
                settings pruned to the new model), Session::start_from_definitions
  floor_loads.rs preview_floor_loads, floor_loads_stale, add_load_areas, change_load_areas,
                delete_load_areas, update_floor_loads, update_floor_loads_if_stale (called by
                analyze / start_analysis)
  freshness.rs  ResultsState (NotAnalysed, Current, OutOfDate { kept }), DesignState,
                Session::results_state / design_state / out_of_date_notes (out-of-date badges)
  recovery.rs   Autosave (enabled, interval, dir), autosave_tick / autosave_due_in / wait_autosave,
                write_recovery_now, delete_recovery, recovery_path, check_recovery,
                unsaved_recoveries, restore_recovery, discard_recovery, format_time
  profile.rs    Timings, Stage, peak_rss_bytes, profile_summary (anonymised performance report),
                Session::performance_timings / performance_report
  review/       model review (W1): mod.rs (Status, Category, ReviewItem, ReviewOptions, ModelReview,
                review(), Session::model_review / model_review_with / analyze_and_review /
                design_basis), loads.rs (applied-load resultants summed from the load definitions,
                floor areas, load sanity), balance.rs (public: load_balance, the Σ loads = Σ reactions
                row of every static case and linear combination, BALANCE_LIMIT 0.1 %), equilibrium.rs, modal.rs, stability.rs, hand_check.rs
                (seismic V = Cs·W, wind patterns, gravity per column), hygiene.rs, service.rs,
                compliance.rs (public: the code compliance record, Compliance / ComplianceCheck /
                Topic / ComplianceOptions; review items of category Compliance),
                basis.rs (design criteria and assumptions, W2 start), format.rs (text, Markdown,
                JSON), tests.rs
tests/          session.rs, recovery.rs, profile.rs, verification.rs (runs verification/*.ksm),
                seismic.rs, wind.rs, floor_loads.rs, review.rs, groups.rs (rule counts on the
                verification models), mixed.rs (the demo building: builder, review, design, drift)
examples/       mixed_building.rs (writes the finished demo building, verification/mixed.ksm)
```
What the desktop app's `State` held that is not UI, so the desktop, iPad, CLI and Python all share it:
- the model and its path / dirty flag;
- the front end's workspace saved with the model (`Session::workspace`, `set_workspace`: the desktop's saved views, guide lines and work plane), written on save and into recovery files;
- undo history (structurally shared snapshots, descriptions, limit);
- analysis results and the background analysis job;
- design state: the settings saved with the model, the steel and concrete runs, the design job and the serviceability results;
- selection (as object ids, since every front end selects);
- **commands:** every model-changing action goes through `Session::edit(description, closure)` (one undoable step) or a named command built on it, returning `Changed { description, results_cleared }` (or `None` when nothing changed, or a `CommandError` with the reason). The desktop menu, iPad buttons, CLI and Python call these.

Background jobs take a plain `notify` callback (the desktop passes "request a repaint"), so the crate has no UI dependency and builds for iOS (`cargo check -p keystone-session --target aarch64-apple-ios`).

**Autosave and crash recovery (U1).** `Session::autosave` is off by default; the desktop app turns it on (`KeystoneApp::start`, which `main` calls with the user's settings, and `with_recovery`, used by tests; 60 s or `KEYSTONE_AUTOSAVE_SECONDS`, 0 = off), the CLI and the iPad bridge leave it off. The app calls `autosave_tick` every frame: when the model has unsaved changes the recovery file lacks and the interval has passed, a background thread serialises an O(1) clone of the model and writes it atomically (temporary file, rename). The recovery file is plain `.ksm` text: `.<name>.ksm.recovery` beside a saved model, or `untitled-<pid>-<n>.ksm.recovery` in the per-user recovery folder (`KEYSTONE_RECOVERY_DIR`, else `~/Library/Application Support/Keystone/Recovery` on macOS/iPadOS, `%LOCALAPPDATA%\Keystone\Recovery` on Windows, `$XDG_DATA_HOME/keystone/recovery` elsewhere). It is deleted on save (old and new path), when the model is closed after Save or Discard, and on Discard of a recovery offer; a deletion drops a write still in flight. On opening a model whose recovery file is newer (`check_recovery`), or on start-up with an unsaved model's file from a process that no longer runs (`unsaved_recoveries`), the app asks "Restore unsaved changes from <time>?" (on start-up with Home showing, as Home's amber banner with Restore / Discard instead of the prompt); an unreadable recovery file is ignored with a status message.

**Design records.** `run_design` checks the members without calculation records (`Traces::Skip`, P3: the steel design of a 48,000-member frame no longer doubles peak memory); `DesignRun::trace(model, results, frame)` returns the record, rebuilding it by designing that one member again with the run's settings and sources (identical to the kept record, tested on the verification models). The check sheet caches it per (frame, source, revisions).

**Model review (W1).** `Session::model_review()` returns a checklist of `ReviewItem`s (id, category, status pass/note/warning/fail, title, message in display units, values in SI, object references) in seven categories: equilibrium per static case, load sanity, mass and modal, stability and conditioning, hand-check estimates, model hygiene, drift and deflection. Equilibrium compares the solver's base reactions with applied loads summed *independently* from the load definitions (`review::loads::pattern_resultant`: joint, frame trapezoid and point, area, self weight with the weight modifiers the analysis applies (section × frame for frames, the area's own for areas), notional; generated floor, seismic and wind loads are ordinary loads), forces and moments about the plan centre at the base; joint loads without a load path (unconnected joints, inactive directions) are named. The other checks reuse the solver's `joint_masses`, the model check, the seismic and wind generators (`compute`, the W5 `indicators`) and the session's deflection and drift results. A failed analysis is kept per model revision (`Session::analysis_error`) so a mechanism appears as a failing item with its joint. With joint constraints, the reactions include the net force and moment of constraints whose forces do not balance (Equal, Rod or Local between offset joints), and an item per static case checks that each constraint's forces balance (`ConstraintKind::imbalance_work`). Thresholds are `ReviewOptions`; every range that is not a code value is labelled a plausibility range or practice target. `Session::design_basis()` builds the design criteria and assumptions record (codes and editions, units, materials, sections, supports, patterns, cases, combinations, mass source, analysis options and solver, design settings, assumptions) as Markdown or text. Front ends: Analyze > Model review… (`dialogs/model_review.rs`) and `keystone review <model> [--json] [--markdown file]`.

**Code compliance (P9-3).** `review::compliance::compliance(model, ComplianceInputs { results, drift, seismic_only }, &ComplianceOptions)` (also `Session::compliance()`) collects the checks a plan checker redoes, each a `ComplianceCheck` (topic, code edition such as `ASCE_7_22` / `EN_1998_1` or `NOT_A_CODE`, clause, title, inputs and result as `ReviewValue`s in SI, limit with its comparison, status, message, objects), from what the program computes elsewhere and with no rule of its own beyond the code's limits: `keystone_loads::seismic::indicators` (Type 1 TIR, soft storey 1a/1b) and `asce7::elf::strength_shares` (75 % criterion), θ per storey and direction from `keystone_solver::post::storey_results` of the generated static seismic cases (else the spectrum cases): Px is the storey cut's vertical force of the gravity sources (`gravity_sources`: the dead, superimposed dead and live linear cases at 1.0, each pattern once, or `ComplianceOptions::gravity`), Δ the largest column-line drift, Vx the storey shear of the case; ASCE 12.8.7 θ = Px·Δe/(Vx·h) against 0.10 and θmax = 0.5/(β·Cd) ≤ 0.25, EN 4.4.2.2 θ = Ptot·q·de/(Vtot·h) against 0.1/0.2/0.3; the seismic drift check (`DriftCheck`, one line per storey); spectrum scaling from `SpectrumRulesResult` (or, for unscaled cases, the combined base reaction against V of the seismic loads); modal mass; `balance::load_balance`. The model review calls it with `seismic_only` and shows one item per seismic topic (`Category::Compliance`); the report prints the whole record. Code values come from `docs/research/verified-facts.md` and `research/calculation-package.md`; what is not evaluated is listed in `Compliance::notes`.

**Out-of-date state (P9-3).** The session keeps `analysed_rev`, the model revision its last results describe: `set_results` sets it, `poll_analysis` sets the revision the background job analysed, an edit that keeps the results moves it along. `results_state()` is `NotAnalysed`, `Current` or `OutOfDate { kept }` (kept: results of a background analysis that finished after an edit); `design_state(kind)` compares the run with the current results. Front ends show `out_of_date_notes()`; the report stamps the state on the cover and first in result, check and design chapters.

**Performance report (U6).** `profile::profile_summary(model, timings)` gives counts (objects, loads, cases by type), analysis size, time per stage, peak memory and the platform, never names, coordinates, sections or load values. `Session::performance_report` fills it from the last analysis (`analysis` stage, equations, profile, equation solver and factor size, modes, P-Delta iterations, warnings) and the valid design runs; the app shows it under Tools > Performance report… with Copy JSON and Save…. `keystone-bench` uses the same `Timings` and `profile_summary`, so benchmark records and user reports have the same fields.

The desktop keeps camera, tools, windows, views, snaps, display options, the status line and the design windows (pure UI state). Its `State` holds `session: Session` plus those fields and dereferences to the session, so `state.model` and `state.selection` read the session; the `State` wrappers (`edit`, `undo`, `apply`, `run_analysis`, …) call the session and then update the status line and result view. The CLI (`run`, `design`, `check`, `review`) and the iPad bridge (`KeystoneModel` wraps a `Mutex<Session>`) use the same session for loading, analysis and design.

### 2.6a keystone-report

```
src/
  lib.rs        build_report, write_pdf, pdf_from_layout, write_docx, layout, today, png (PNG
                encoder, used by File › Export picture…)
  doc.rs        the report model: Report (title, header and footer texts, author, PageSetup,
                Cover, contents flag, chapters), Chapter, Block (Heading = numbered sub-chapter,
                Paragraph, Note, KeyValues, Table, Figure, Image), Table (caption, headers with
                units, formatted cells, Align, RowStyle), Figure (vector lines, polygons and text
                labels; the Word export rasterises drawings without the labels)
  build/        the report of a Session with ReportSettings: mod.rs (Ctx, BuildOptions, cover,
                project information, chapter order, group filters), model_data.rs (design basis,
                model summary, materials, sections, supports, loads, cases, combinations from the
                session's design criteria record, units moved into the headers), figure.rs (model
                drawing: elevation, plan or isometric with support symbols), results.rs (summary per
                case, Σ loads = Σ reactions from review::balance, extremes with object and case, full
                tables from keystone_io::tables::results in the display style, modal), design.rs
                (valid steel/concrete runs: standard, counts, governing members, every member),
                compliance.rs (Code compliance: the session's compliance record per topic),
                sheets.rs (Check sheets: calculation records as Quantity / Clause / Calculation /
                Result tables, the trace rendered in display units as the app's check sheet),
                diagrams.rs (Result diagrams: deformed shape and M3 on the tension side, labelled)
  layout/       pages of positioned items (Item: Text, Line, Rect, Polygon, Image; Page, PageKind,
                OutlineEntry, Layout): mod.rs, flow.rs (paginator: cover, contents with page numbers,
                chapters, keep-with-next, header and footer "Page x of y"), table.rs (column widths,
                smaller font, column groups with the first column repeated), text.rs (wrap)
  fonts.rs      DejaVu Sans Condensed regular/bold embedded from data/fonts (metrics with ttf-parser,
                glyph-emptying subsets that keep glyph ids)
  pdf/          mod.rs (pages, Type0/CIDFontType2 Identity-H fonts with ToUnicode, images,
                bookmarks, document info), objects.rs (object writer, xref, Flate streams)
  docx/         mod.rs (WordprocessingML: heading styles, TOC field updated on open, repeated table
                headers, header/footer with PAGE/NUMPAGES, cover without header), zip.rs, png.rs
                (PNG writer, rasterised drawing)
tests/          report.rs (portal report parsed back with lopdf: pages, fonts, text; contents pages;
                no exponent notation; filters; table splitting; Word chapters)
```
Project information (`Model::project`, `keystone_core::ProjectInfo`) and the report settings (`Model::report`, `ReportSettings`: page size, orientation, every chapter once with include, load cases and combinations, group, full tables) are optional model fields in `keystone_core::model::project`, left out of the file when unset; the session sets them with `set_project_info` / `set_report_settings` (one undo step, results kept: `history::analysis_unchanged` ignores both). The builder reads only through the session, so the desktop (File › Report…), the CLI (`keystone report <model> -o out.pdf|.docx`) and later Python print the same report. The PDF and Word writers are Keystone's own (`docs/research/reports.md`: the PDF crates leave layout, tables and page breaks to the caller anyway); numbers come formatted from the model's display units and decimals (never exponent notation).

### 2.7 keystone-render

```
src/
  lib.rs          ViewRenderer (try_new, render_window, free_window, end_frame), GfxCaps,
                  RenderedView, GfxStats, globals
  input.rs        SceneInput and its parts: ColorMode, RenderSelection, VisibilityMask,
                  ClipPlanes, CameraMatrices, ViewColors, GridLine, Ray
  scene.rs        GPU scene (SceneResults, selection flags and keys)
  mesh_builder.rs CPU-side frame/shell geometry (no GPU calls); colours by section, material,
                  object type or group (ColorMode::Group: first group of the list, member sets
                  included, UNGROUPED grey; group_override for a chosen subset); ColorOverride
                  holds per-frame and per-area colours (design ratios: frames only); area_triangles (polygon areas
                  and areas less their openings, drawn as triangle instances)
  pipeline.rs, targets.rs   wgpu pipelines, offscreen MSAA colour + reverse-Z depth targets
  picking.rs      CPU ray, box, lasso and polygon picking (region_select / region_hit: window =
                  every point inside and, for a non-convex outline, no edge leaving it;
                  crossing = also touching or holding the region) (BVH over frames and areas; polygon areas and areas
                  with openings by their triangles, so an opening is empty)
  screen.rs       toolkit-free screen point, rectangle and Region (box, outline or several
                  outlines (a ring): even-odd containment, segment touching and outline crossing;
                  clockwise on screen = window, counter-clockwise = crossing); ClickShape:
                  rhomboid, ellipse and ring from three clicks (first side or radius to the
                  right = window)
  colormap.rs     result colour maps (ContourPalette: classic, viridis, blue–white–red;
                  ViewRenderer::set_contour_palette rewrites the ramp texture in place)
```
Depends on `wgpu` (the exact version eframe uses), `glam`, `bytemuck` and keystone-core/solver only; no egui. With `SceneInput::mesh` (the analysis mesh and a key) the scene draws meshed areas as one instance per mesh element; generated joints follow the model joints in the deflection buffer, and `SceneResults::mesh_contour` gives contour values per element corner, so deformed shapes and contours follow the mesh. A front end describes each view with a plain `SceneInput` (model, results, selection, visibility mask, clip planes, camera matrices, colours) and gets a texture back. The desktop registers it with egui and draws labels, joints, loads and diagrams as painter overlays (`keystone-app/src/render_glue.rs` builds the `SceneInput`); the iPad can draw it into a `CAMetalLayer`.

### 2.8 keystone-app (desktop UI only)

```
src/
  app.rs, lib.rs, main.rs, render_glue.rs, widgets.rs (number fields, pickers, ListButton for
                the actions under a list, two_columns: two columns with a rule as tall as the
                taller column), util.rs,
  theme.rs      the look in one place: spacing tokens, text sizes (small 11, body 13, titles
                15.5), named colours of the light (default) and dark themes, widget outlines;
                apply() at the first frame (also adds DejaVu Sans Condensed from data/fonts as the
                last fallback font: cm⁴, cm⁶, ✕, ≤), section_heading / hint helpers (docs/design/ui-review-phase9.md);
                util::dialog opens windows centred over the workspace; widgets::num_cell / num_header
                right-align numbers in tables (units in the headers)
  colours.rs    result colours of Options › Colours… (P9-3): ContourPalette (from keystone-render
                colormap: classic, viridis, blue–white–red centred on zero) and RatioScheme (classic,
                colour-blind safe) with ratio_rgb / ratio_bands, DesignStatus (fail, near limit, pass,
                not supported, not designed) and status_rgb; State::colours, saved per user in the
                settings (contour_palette, ratio_colours); unit tests check lightness order,
                deuteranope separation and contrast (docs/research/results-run-ux.md)
  widgets/      footer.rs (the footer of every window: edit_footer OK / Cancel / Apply with
                "Changes not applied yet" or the error, action_footer for windows that act on
                the selection, close_footer; Unsaved + Pending: the Apply changes / Discard
                changes / Keep editing prompt for a close or list switch with unapplied edits;
                window_body: content above the footer that scrolls when the window would not fit;
                footer buttons at the bottom right (OK, Cancel, Apply), footer_row for others)
  settings/     per-user settings kept between runs (P9-2): mod.rs (Settings: recent models,
                show Home at start-up, New model standards and units, theme, the command
                search's recently used commands; unknown keys kept; SettingsStore: settings.json
                in KEYSTONE_SETTINGS_DIR, else %APPDATA%\Keystone, ~/Library/Application
                Support/Keystone or $XDG_CONFIG_HOME/keystone; atomic writes, a broken file kept as
                settings.json.bad and the defaults used; `user()` for main, `from_env()` for tests
                and with_recovery: in memory unless KEYSTONE_SETTINGS_DIR is set), recent.rs (the
                list: newest first, pinned first and never aged out, 30 unpinned kept, same file
                once (case-insensitive on Windows), filter, relocate, relative dates),
                preview.rs (GPU-free line previews of frames and area edges from the default 3D
                direction, ≤ 1500 segments, kept in previews.json by file modification time,
                made on open/save or by a background Loader for older entries)
  home/         Home, the start page (P9-2; ux-benchmark.md section (a)): mod.rs (HomePage, actions,
                examples from KEYSTONE_EXAMPLES_DIR / examples beside the program /
                Documents\Keystone\Examples / the repository's verification folder, File › Open
                recent (recent_menu: 10 entries numbered 1…9, 0, Clear list), the drag-and-drop
                hint, theme saved and restored (settings_frame), show in folder), ui.rs (header,
                recovery banner, start tiles: New model with the last standards and units, Open,
                Open an example, New from an existing model; recent models with preview, folder,
                relative date, File not found + Locate…, hover actions Pin / Folder / Remove,
                right-click menu, search, Up/Down/Enter; "Show Home when Keystone starts").
                Home replaces the workbench (no toolbars or panels) while open; File › Home
                (Ctrl+Shift+H) toggles it; Esc closes it when there is a model to go back to
  palette/      the command search (P9-2): mod.rs (Ctrl+K or Ctrl+Shift+P, Help › Search
                commands…: every command of the command table with its menu path and shortcut,
                open windows (brought to the front), model windows and recent models; disabled
                commands greyed with the reason; Up/Down/Enter/Esc; recently used commands kept
                in the settings and listed first; window_layer), matching.rs (word, word-start
                and letters-in-order matching over label and menu path, ranking, highlights)
  terms.rs      labels in the project's naming (model.standards.axis_naming; SAP without
                standards) from keystone_core::terms: forces, DOFs, section properties, object
                names, load directions per member or joint/area axes, on-screen table headers
                (copies and CSV keep the built headers), force names inside sentences
  building.rs   PostCache: section cut, result line and storey results and the Σ loads check per model/results revision
  selection.rs  the floor scope applied to selecting and assigning (State::on_other_floors,
                select_region_objects, click_select, assign_targets: the selection plus its
                counterparts, cached; every Assign window and the section/support commands use
                it), the group brush (set_group_brush, brush: one undo step per click or
                region), colour by group (group_colours, cached per revision and shown groups),
                find by label (find_objects, find_and_show, marker_point), FE elements and
                nodes by number (MeshFind, find_mesh_object, MeshMarker), select in plane
                through three points (plane_rule, select_in_plane) or a polygon boundary
                (in_plane_polygon, select_in_plane_polygon), PolygonDraft (also the clicks of
                the three-click shapes), joint colours by group (ColorOverride::joint)
  state.rs      State = Session + UI state (tool, camera, view, display, status, aids, design windows);
                ViewPlane: 3D, global plans/elevations by index, and SystemLine (a plan or a vertical
                plane through any line of a further grid system: plane(), contains(), camera_angles())
  layout/       mod.rs, commands.rs, menus.rs, toolbars.rs, icons.rs, status_bar.rs, windows.rs,
                info_popup.rs
  viewport/     mod.rs, camera.rs, input.rs, overlays.rs, labels.rs, colors.rs, diagrams.rs, area_edges.rs (line supports and hinge pins along area edges), free_loads.rs (free loads on the areas they load),
                grid.rs (view_grid: lines, bubbles at the chosen end, dimension strings and level labels
                of every visible grid system in the current view; grid_points for snapping),
                results.rs, load_areas.rs (floor load areas, tributary map, cell picking),
                line_select.rs (Select › Intersecting line), quick_draw.rs (Draw › Quick draw:
                grid segment or cell under the pointer on a LinePlane: the window's plan or
                elevation of any grid system, or in 3D the work plane when it is a grid plane;
                preview, apply),
                line_select.rs (Select › Intersecting line), region_select.rs (box, lasso
                (Select › Lasso or Alt+drag) and polygon (Select › Polygon) selection through
                keystone_render::screen::Region, the group brush on clicks and regions, the
                find marker arrows, the colour-by-group legend), result_lines.rs (lines and
                their diagrams on the view; Draw › Result line), section_cuts.rs (cuts on the view
                with their forces; Draw › Section cut),
                mesh.rs (Display › Analysis mesh by quality, contours and deformed shape on the mesh),
                openings.rs (openings hatched and coloured by group, hover and box selection; fill
                triangles of polygon areas, curved areas and areas with openings per model
                revision; opening loads drawn along the edges),
                value_labels.rs (which result values get a label: extremes of each object, of the
                model, or all; placing without overlap), result_labels.rs (labels on deformed shapes
                and contours, the extremes panel whose rows select their object, the Σ loads box),
                view_cube.rs (the view cube of 3D windows: faces, edges and corners turn the camera,
                drag orbits, home and 90° turn buttons; hidden in plans and elevations; panel_rect
                keeps legends left of it), probes.rs (P9-3: the value under the pointer in static
                result views (member force at x, contour value at the point as drawn incl. mesh
                elements, joint displacement, reaction), pinned numbered probes (State::probes;
                pin on click or P) that follow the result shown, corner_weights / value_at
                interpolation, DiagramWindow for the member diagrams)
  panels/       mod.rs, navigator/ (mod.rs, tree.rs (incl. the "Groups and selections" and "Building" (storeys, section
                cuts) folders and floor load areas, seismic and wind loads under Load definitions,
                each shown when the model has any), data.rs, display.rs, objects.rs, views.rs (groups
                and saved selections as visibilities), results.rs (Results tab: results tree per
                axis naming, value label options, Σ check), commands.rs; tree.rs also has Supports,
                Member releases and Loads by pattern), properties.rs, inspector.rs, floor_loads.rs (load area rows)
  dialogs/      mod.rs, one file per dialog: about.rs, grid.rs (Define › Grid systems…: systems, Label |
                Spacing | Ordinate table per direction, pattern line, preview, glue), materials.rs (+ material_library.rs), frame_sections.rs
                (Name type-ahead, drawing, properties in mm/cm units, used by), section_drawing.rs (section
                drawn to scale with dimensions and callouts; dimension and property units), section_designer.rs
                (Define › Section Designer…: parts, drawing with grid and snapping, properties), section_lists.rs,
                section_library.rs (Add from library…, Get section tables panel), shell_sections.rs (+ shell_ribs.rs:
                slab type, rib geometry, module drawing, code notes), area_edges.rs (Assign › Area ›
                Area edges…: line supports and hinges), diaphragms.rs,
                load_patterns.rs, load_cases.rs, combinations.rs, combo_wizard.rs, notional_loads.rs,
                seismic_loads.rs, wind_loads.rs, snow_loads.rs (Define › Snow loads…), floor_loads.rs (Define › Floor load areas…),
                loads.rs (Assign › Joint / Frame / Area loads…: load sketch, pattern, add / replace /
                delete, Apply & Next; also opened from the assign tools' loads sections; the
                Coordinate system row), coord_systems.rs (Define › Coordinate systems…; the load
                windows' `system_combo`; the rename/delete rules shared with the grid window),
                free_loads.rs (Assign › Free loads…: shape tabs, sketch, list with delete),
                spectra.rs,
                time_functions.rs, time_history_plot.rs, plots.rs, analysis_options.rs,
                area_mesh.rs (Assign › Area mesh…), openings.rs (Edit › Edit areas › Add opening to
                selected areas…; Assign › Opening loads…), curved_areas.rs (Edit › Edit areas ›
                Curved edges…, Draw › Circular area…), modelling.rs (Assign › Insertion point,
                area_mesh.rs (Assign › Area mesh…), constraints.rs (Define › Joint constraints…,
                Assign › Joint › Constraints…, Frame › Line springs…, Area › Area springs…),
                supports.rs (Assign › Supports…: quick types with drawn symbols, type list,
                per-DOF editor, support axes), releases.rs (Assign › Releases…: release types,
                partial fixity, inline stability check),
                modelling.rs (Assign › Insertion point,
                Property modifiers, Frame / Joint local axes; Edit › Align joints, Trim/extend,
                Change labels),
                edit_dialogs.rs, model_check.rs, model_review.rs (Analyze > Model review…),
                new_model.rs (Standards beside the structure template; new_model_for_standards;
                starts with the last standards and units from the settings),
                new_from_existing.rs (File › New from an existing model…: source, what is copied
                with counts, optional grid/storeys and report layout, what is not copied),
                project_info.rs (File › Project information…), report.rs (File › Report…: chapter
                tree, chapter options, paper, outline, Export PDF… / Export Word…; settings applied
                with the model; out-of-date notes and whether the last exported file still
                matches) and report_preview.rs (laid-out report pages painted with egui),
                picture.rs (File › Export picture…: the window's screenshot two frames after the
                file is chosen, cropped to the model view, written as PNG),
                project_standards.rs (the standards table shared with New model; Define › Project
                standards…), units.rs (Options › Units and decimals…), history.rs, messages.rs
                (analysis messages: cause, what to do,
                Select and Open buttons),
                performance.rs (Tools > Performance report…), recovery.rs (restore prompt),
                run_panel.rs (Analyze › Run panel…, Ctrl+F5: model check before the run with Show,
                "Run anyway" on errors, cases by kind, progress, summary of the last run with Σ loads
                against Σ reactions, largest displacement, first periods, messages; F5 unchanged),
                member_diagram.rs (Display › Member diagrams… or a double-click on a frame: the six
                forces and the deflection of one frame on one x axis, pointer or locked x, values
                table with extremes; not modal),
                storeys.rs (Define › Storeys (floors)…: floor table, insert / delete with
                confirmation, copy storey, generators), floor_stack.rs (floor stack input and
                elevation preview shared by New model and Storeys), result_lines.rs (Define ›
                Result lines…: line, projection, result, areas, diagram and values),
                section_cuts.rs (Define ›
                Section cuts…),
                storey_plot.rs (Display › Building › Storey response plot…),
                background.rs (View › Background layers…: import DXF, units, placement, DXF
                layers), dimensions.rs (Draw › Dimension › Edit dimensions…; the Measure window),
                groups.rs (Define › Groups…; select / show / hide helpers; Assign by clicking;
                lock, current group), named_sets.rs (Define › Named property sets…: frame and
                area modifier sets edited as a copy, assign to the selection),
                find.rs (Select › Find by label…, Ctrl+F), select_by.rs (Select ›
                By group, property, label, box, plane), selection_rules.rs (Select › Rule-based
                selection…)
  tables/       mod.rs, editor.rs (copy carries the ID column), editor_ui.rs (toolbar Export ›
                This table to Excel/CSV, Table sets…; Import…), exchange_ui.rs (table sets
                window: built-in and saved sets, tables by category, group / load case / text
                filter, export to Excel or CSV, save and delete; import preview window with the
                change list and the rows not applied, applied as one undo step, planned again
                when the model changed), results.rs, results_window.rs, parse.rs and paste.rs
                (re-exports), schema/ (mod.rs: re-exports keystone_io::tables::input plus the
                desktop-selection helpers)
  drawing/      mod.rs (WorkPlaneMode incl. Grid { system, axis, line }: a grid system's
                level or the vertical plane along one of its lines; Picking incl. GridOrigin),
                snaps.rs (curved frames: ends, arc middle, segments), work_plane.rs
                (grid_work_plane), guides.rs, expr.rs (re-export of keystone_core::expr), ui.rs (work plane window, curve tool
                options), geometry.rs, points.rs, paint.rs, curve.rs (curved frame tool: three
                points or centre/start/end, preview; plane_at / plane_rectangle / tool_rectangle:
                rectangles along the drawing plane for the rectangle area and opening tools)
  design/       mod.rs, display.rs, props.rs, sheet.rs, summary.rs, table.rs, windows.rs,
                service.rs, interaction.rs  (windows.rs: preferences incl. the cover fields,
                cover sketch, rebar grade and per-code axis names, reused by props.rs),
                overview.rs (P9-3: Design › Design overview…: members by status with Select, ratio
                bands, the 20 highest ratios); display.rs colours rows by ratio or by status
                (DesignDisplay::by_status) in the chosen RatioScheme
  views/        mod.rs, ui.rs (saved views, clipping, partial views), angles.rs (View › Set view
                angles…: plan angle, elevation, projection, presets, sketch), file.rs (saved views,
                guide lines, work plane, background layers and dimensions as the model file's
                workspace section)
  background/   mod.rs (background layers: DXF drawing + placement (unit, plane and level, base
                point, model point, rotation, scale), DXF layer styles, Prepared geometry in plane
                coordinates with snap points, faint drawing in matching views)
  dimensions/   mod.rs (dimension objects on joints or points: linear, angular, radius, level;
                geometry, picking, drawing), measure.rs (Tools › Measure math and texts), tests.rs
```

## 3. Dependencies

Each crate may depend only on the crates listed for it.

| Crate | May depend on | UI types allowed |
|---|---|---|
| keystone-core | (external: serde, imbl) | no |
| keystone-library | core | no |
| keystone-solver | core (+ nalgebra, rayon, faer) | no |
| keystone-loads | core, library, solver (e.g. periods for seismic loads) | no |
| keystone-design | core, library, solver, loads (+ toml for the embedded code data, rayon) | no |
| keystone-io | core, library, solver, loads, design | no |
| keystone-session | core, library, solver, loads, design, io (+ serde_json, libc on Unix for peak memory and local time) | no |
| keystone-report | core, solver, design, io, session (+ ttf-parser, miniz_oxide, crc32fast; lopdf in tests only). Above the session, not below it as first planned: the design runs, the design criteria record and the Σ loads check it prints live there | no |
| keystone-render | core, solver, design (+ wgpu, glam) | wgpu only, no egui or SwiftUI |
| keystone-app | session, report, render and everything below (+ eframe/egui) | yes |
| keystone-cli | session, report and everything below | no |
| keystone-ffi | session and everything below (+ uniffi) | no |
| keystone-python | session and everything below (+ pyo3) | no |

Everything up to keystone-session (and keystone-report, which has no UI types either) is "the engine": it builds for Mac, Windows, Linux, iPad and later WebAssembly without changes.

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
| 8 | `data/`, `verification/` runner (a cargo test in keystone-session for now, `xtask verify` later), `docs/decisions/` with the first records; README and roadmap updated; with it, session autosave/recovery (U1) and the performance report (U6) | lead (done) | 7 |
| 9 | CI: per-crate caching, the iOS engine build check (macOS, main and manual only), screenshot compare | lead | 8 |

Steps 1–4 run sequentially in one worktree, because each updates imports in the crates above. Step 5 runs in parallel because it only touches app files. Step 7 is the riskiest (it changes how the app holds state), so it comes last, alone.

**Estimated effort:** steps 0–6 about one day of agent work; step 7 about one day; steps 8–9 half a day.

## 5. Templates for adding a code

**Design code** (`keystone-design/src/<material>/<code>/`):
- `params.rs`: nationally determined parameters / φ factors with defaults, all overridable, serialisable; for codes with NDPs an NDP type whose recommended values are a data file `data/codes/<code>/<edition>/recommended.toml` (equal to the defaults, tested).
- `classify.rs` or `section.rs`: section classification / properties used by the code.
- one file per check family (`tension.rs`, `compression.rs`, `flexure.rs`, `shear.rs`, `interaction.rs`, …).
- `check.rs`: member check driver (stations, combinations, governing point).
- `trace.rs`: calculation trace with clause references.
- `tests/<material>_<code>_*.rs`: hand calculations with the working in comments; one end-to-end test on a `verification/` model.
- `mod.rs`: `EDITION` and `REGISTRATION` (edition, title, engine), listed in `common/registry.rs`; settings in `common/settings.rs` and, when the results have a new type, a variant in `common/dispatch.rs`; the superseded-editions table in `common/registry.rs` gets the old edition's successor. Nothing else changes.

**Load code** (`keystone-loads/src/<kind>/<code>/`):
- `params.rs` (site and building parameters), `tables.rs` (coefficients with sources), `generate.rs` (patterns and loads), `trace.rs` (how each value was obtained), tests against worked examples.

**Element** (`keystone-solver/src/elements/<name>.rs`): stiffness, mass, geometric stiffness, load vectors and recovery, plus benchmark tests in `tests/` (patch tests, closed-form or published benchmarks).

### 2.9 Dialog behaviour and terminology (T-K)

**Windows.** A window that edits model data works on a copy (`draft`). The
footer is the same everywhere (`widgets::edit_footer`): **OK** applies and
closes, **Cancel** discards and closes, **Apply** applies and stays open;
each apply is one undo step (one `state.edit` / session command, or
`Session::amend_last` when a second command belongs to the same step:
save + assign a support or release type, frame + area modifiers). The
title-bar close and switching to another item of the window's list never
drop unapplied edits: `widgets::Unsaved` keeps the request and the window
shows *'name' has changes that are not applied* with Apply changes /
Discard changes / Keep editing. Cancel is the explicit discard and does not
ask. Windows that act on the selection (assign, springs, mesh, openings,
modelling tools) have OK / Cancel / Apply (load dialogs: OK / Cancel /
Apply & Next); generators keep their verb buttons (Generate, Add to model);
windows that only show something have the title-bar close (and Close where
they had one). List editors follow one pattern: `dirty` (draft ≠ model),
`request(Pending)`, `perform`, `apply -> bool`, `prompt`, `finish(footer,
open)`.

**Names.** One table, `keystone_core::terms::TERMS`, holds both
conventions; the app reads it through `crate::terms` with the project's
`AxisNaming`. Only on-screen text changes; files, results, CSV export,
copied table text and the command line keep the SAP2000 names, and values
and signs are the same in both namings. Check sheets name axes by design
code (T-I), not by this preference.

| What | SAP2000 | EN / RFEM 6 |
|---|---|---|
| Objects | joint, frame, area; restraints; end releases; frame / shell section | node, member, surface; nodal supports; member hinges; section / thickness |
| Member forces | P, V2, V3, T, M2, M3 | N, Vz, Vy, MT, Mz, My |
| Member local axes | 1, 2, 3 (planes 1-2, 1-3; bending 3-3 major, 2-2 minor) | x, z, y (planes x-z, x-y; y-y major, z-z minor) |
| Joint / area local axes | 1, 2, 3 | x, y, z |
| Section properties | A, As2, As3, I33, I22, J, Cw, S33, S22, Z33, Z22, r33, r22 | A, Az, Ay, Iy, Iz, It, Iw, Wel,y, Wel,z, Wpl,y, Wpl,z, iy, iz |
| DOFs, joint local | U1 U2 U3 R1 R2 R3 | ux uy uz φx φy φz |
| DOFs, global | UX UY UZ RX RY RZ | uX uY uZ φX φY φZ |
| Joint loads, local | F1 F2 F3 M1 M2 M3 | Px Py Pz Mx My Mz |

## 6. Decisions recorded

- **Response spectrum rules live on the case, the static base shear on the seismic definition** (2026-10-18): the solver cannot call the load generators (dependency direction), so the generator records V, the governing equation and the torsion pattern per direction in the model, and the solver reads them at analysis time — always the loads the model actually carries. Accidental torsion uses the static distribution's Fi (EN 1998-1 4.3.3.3.3 states it; the reference programs use spectrum storey forces), added per direction before the directional combination, unscaled. Missing inputs stop the analysis with what to do rather than giving unscaled results.
- **One repository** for engine, desktop, CLI and iPad: atomic changes, one CI, no version drift (2026-10-16).
- **Rust engine shared with the iPad app**, SwiftUI for the iPad UI, UniFFI bindings: results identical across platforms (proved by the iPad test, 2026-10-16).
- **The `.ksm` format stays JSON** with an explicit version and migrations; a table-based text format comes in Phase 9 alongside it.
- **Design codes are selectable by edition** (decision 0004): editions side by side behind the registry, the edition stored with the model and stamped on check sheets, NDPs as versioned data per edition and annex (2026-10-16, E1/E2).
- **AISC 360-22 beside 360-16 in one parameterised implementation** (E3, 2026-10-16): the two editions differ in a handful of member clauses, so copying the code would double the AISC module for a few branches; the 360-16 tests and baseline outputs prove the older edition unchanged.
- **Dialogs edit a copy; nothing unapplied is dropped silently** (T-K, 2026-10-17): OK / Cancel / Apply in RFEM's order, one undo step per apply, a prompt on close or list switch with unapplied edits; terminology from one SAP ↔ EN table chosen by the project's axis naming, on screen only.
- **No separate layers** (2026-10-17): RFEM 6's CAD layers (current layer for new objects, visible / locked, own colour; an add-on there) overlap Keystone's groups (named sets with a colour), visibilities (show only / hide by group, rule or selection, saved views) and colour by group. A second membership concept would make engineers keep two parallel classifications. What layers add beyond that, locking objects against edits and "new objects go to the current group", are open items for groups, not a new object type. DXF background layers (View › Background layers…) are a separate drawing aid for tracing, not a way to classify model objects.
- **Generated loads are owned, read-only and disconnected as a whole** (2026-10-17): RFEM 6 shows a load wizard's loads in another colour, refuses edits and offers "Disconnect Loads", which converts them into ordinary loads; whether the wizard object survives is not documented. Keystone: a floor load area owns its marked loads, the snow/wind/seismic generators own whole patterns (`LoadOwner`). Disconnecting a load area removes it (its loads stand on their own and must not be distributed twice); disconnecting a generator empties its pattern/case lists but keeps its inputs (generating again makes new patterns beside the old). Granularity is the owner (all loads of one load area, or one generator), not a single load.
- **Linear load area pressures as statically equivalent linear parts** (2026-10-17): a linear pressure gives quadratic line loads on the beams, but frame loads are linear. Each quadratic piece is split into linear parts with the same force and first moment (1 to 16 parts, the shape within about 1 % of the peak), so reactions and the bending moments at part ends are exact; a uniform pressure is untouched (same arithmetic as before).
- **Grid storey ranges per grid system** (2026-10-17): ETABS limits a whole grid system to a story range; no per-line range was found in CSI or Dlubal documentation. `GridDef::storeys` / `GridSystem::storeys` name the bottom and top storeys (names follow renames; a deleted name lifts the limit). Lines that should stop at a storey go into their own grid system.
- **Load coordinate systems by name, gravity global, inclined grids Cartesian only** (2026-10-18): a load names its system (as the storey ranges name storeys): renames follow, deleting a used system is refused, a missing one stops the analysis (never silently global). Angles in SAP2000's order (Z, Y′, X″), right-hand rule. Gravity stays global −Z in every system (SAP2000 allows gravity only with Global). An inclined grid is a Cartesian system with `tilt` (RFEM's inclined grid is an orthogonal grid turned about three axes; RFEM's cylindrical grid turns about Z), drawn on its own levels and in its own views, never in global plans; storey ranges stay for level grids. A coordinate system is shown to the cursor as a grid system without lines (`CoordSystem::as_grid`), so the status bar and typed points need no second code path.
- **Group locks are checked on the model, not per command** (2026-10-17): RFEM locks layers, SAP2000 only the whole model. Keystone locks groups; instead of teaching every command about locks, `Session::edit` compares the locked groups' objects before and after each edit (`keystone_core::groups::lock_violation`) and undoes a refused edit, so every command, table edit and future front end is covered. Loads by pattern stay editable (they are separate objects, and generated floor, wind, seismic and snow loads must follow the model before an analysis); group membership stays editable (SAP2000 leaves groups free when the model is locked). The current group is session state (not saved), like the active section.
- **Named property sets are assigned now, used by staged construction later** (2026-10-17): in SAP2000 named frame/area/cable modifier and frame release sets act only in staged construction. Without staged construction, Keystone assigns them to selections (objects keep the values and a tag, like support and release types) so the sets are useful and saved; named frame end releases are the existing release types.
- **Similar floors act on selecting and assigning** (2026-10-17): ETABS's "one / similar / all stories" choice applies to drawing, selecting and assigning; Keystone applies it in every window (ETABS: plan views only), because drawing already did and the counterparts are shown selected in 3D. Correspondence: same kind, same plan position, same relative height in the storey (the storey stretch of drawing on similar floors). Selections bring the counterparts along (visible, so assignments follow the selection); assign commands also take the counterparts of a selection made with "this floor only" before the scope was changed; the properties panel edits only the selection.
- **Own DXF reader for background layers** (2026-10-17): `keystone_io::import::dxf` reads the ASCII DXF entity subset a plan needs (about 1k lines, no new dependencies). The `dxf` crate (ixmilia/dxf-rs, MIT, maintained) was considered: its newest release (0.6.2, 2026-10-03) was under two weeks old, and it brings chrono, image, num, uuid, itertools and encoding_rs plus build-time code generation for a reader of six entity types. Binary DXF is refused with a message (rare for plans); DWG is not readable without a licensed library, so the message asks for a DXF export. Revisit for Phase 9 DXF export/import of model objects. Background layers keep the parsed drawing in the model file's workspace (self-contained models), not a link to the DXF file.
- **Sparse direct solver from `faer`** (pinned version, pure Rust), with Keystone's own pivot checks; the skyline stays as the reference and for small systems (decision 0007, 2026-10-16).
