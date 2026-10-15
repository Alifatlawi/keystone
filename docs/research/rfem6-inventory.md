# RFEM 6 / RSTAB 9 feature inventory (research notes)

> Research notes for Keystone planning, collected 2026-10-16 from public documentation. Descriptions are paraphrased in our own words; nothing here is copied product text. Use these notes for *capability coverage* only; Keystone's wording, icons and visuals stay original. Items marked unverified / (S) / (U) must be checked against the source before relying on them.


## How to read this

All descriptions are my own wording from fetched pages.

**URL shorthand.** Each bullet ends with a page ID. Expand it according to the manual:
- `RF:nnnnnn` = https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/nnnnnn
- `SD:` = .../rfem-6-steel-design/ ; `CD:` = .../rfem-6-concrete-design/ ; `TD:` = .../rfem-6-timber-design/ ; `AD:` = .../rfem-6-aluminum-design/
- `DYN:` = .../rfem-6-rstab-9-dynamic-analysis/ ; `STB:` = .../rfem-6-structure-stability/ ; `CSA:` = .../rfem-6-construction-stages-analysis-for-rfem-6/
- `BM:` = .../rfem-6-building-model/ ; `ML:` = .../rfem-6-multilayer-surface-laminate-clt/ ; `TW:` = .../rfem-6-rstab-9-torsional-warping-7-dof/
- `SJ:` = .../rfem-6-steel-joints/ ; `GEO:` = .../rfem-6-geotechnical-analysis/ ; `FF:` = .../rfem-6-form-finding/ ; `RW:` = .../rwind-3/ ; `IF:` = .../rfem-6-interfaces/
- `KB:nnnnnn` = https://www.dlubal.com/en/support-and-learning/support/knowledge-base/nnnnnn ; `CM:` = https://community.dlubal.com/t/ (monthly "What's New" posts)

**Verification marks.**
- (V) = I fetched the page and read its content.
- (S) = seen only in search-result snippets.
- (U) = unverified, or the page was thin or contradictory.

**Caveats.**
- The manual's root and table-of-contents URLs return no chapter list. The IDs were collected through search, so the inventory is verified page by page, not as a complete TOC walk.
- The "SAP2000 lacks" list uses my general knowledge of SAP2000. I did not verify SAP2000 in this pass.
- The manual's date stamps run to Oct 2026; the latest What's New post is 09/2026.

---

## 1. User interface and navigation

### 1.1 Navigator (RF:000016, V)
- Docked tree on the left. You can float it by dragging the title bar and re-dock by double-clicking the title or dragging to the frame.
- Three tabs sit at the bottom edge: **Data**, **Display**, **Views**. A fourth, **Results**, appears after calculation.
- Selection is synchronised in both directions between the navigator and the work window.
- Entries are colour-coded in the Data tab:
  - black = normal
  - red = incorrectly defined
  - blue = unused
  - purple = generated, not directly editable
  - grey = object on a locked layer
- Double-clicking a leaf opens its edit dialog.
- The right-click menu offers create/modify actions, input-error info and reference info.
- **Display tab:** clearing a checkbox hides that object class or attribute.
- **Views tab:** holds user-defined views, visibilities, partial views and groups, plus automatically generated visibilities.
- **Results tab:** its entries depend on whether you are looking at analysis results or design results.
- Clicking a property row (a cross-section, a thickness) selects every object using it (RF:000218, V).

### 1.2 Dlubal Center and projects (RF:000010, V)
- A project navigator manages projects. One is "current", shown in bold, and new models default to it.
- Projects have a description and a directory path.
- You can create a project under a parent, connect an existing folder (including network drives, with optional subfolders as subprojects), rename it, disconnect it without deleting files, or delete it (recoverable from the recycle bin).
- A filter bar sits above the model overview and can filter models by several criteria.
- Models are shown in per-application tabs, with a preview-size slider, an icon or list switch and selectable list columns.
- A model's right-click menu can copy, move or rename it, and can delete its results or printout reports without opening it.
- A detail panel shows a preview, model and file info, and creator and last-editor names.
- New models start from a base-data dialog.
- (S) Load models and blocks can be saved to or loaded from the Center library (RF:005808).
- (S) The 03/2026 post mentions API-script filters in the Center (CM:3072).

### 1.3 Graphics control (RF:000020, V)
- **Mouse selection:**
  - Click selects and Ctrl+click adds.
  - Shift+click deselects.
  - Double-click opens the edit dialog.
- **Mouse manipulation:**
  - Dragging moves objects; Ctrl+drag copies them.
  - Right-click opens a context menu in the graphic, the navigator and tables.
  - Holding the right button and dragging gives a zoom window.
  - The wheel zooms toward the pointer.
  - Wheel-drag pans.
  - Ctrl+wheel-drag, or wheel plus right button, rotates.
  - Alt plus wheel rotates about a selected node.
- **ViewCube:** click or drag it to change view; middle-click restores the default axonometric view.
- **View buttons:**
  - fit the whole model
  - axonometric
  - user viewpoint
  - perspective
  - ±X, −Y and Z views
- **Shortcuts:** graphics commands can be assigned keys in the Customize dialog, with a reset button.
- **Render modes:**
  - wireframe (surfaces drawn as dashed outlines)
  - transparent
  - solid (blocks pick-through)
  - a list button switches quickly between them
- Not documented on the page: clipping and a selection box.

### 1.4 Views, visibilities and partial views
- **Overview (RF:000073, V):**
  - Views = saved display settings.
  - Visibilities = filters that show a subset, for example surfaces in one plane or members of one cross-section.
  - Both are managed in the Navigator's Views tab.
- **User-defined views (RF:000074, V):**
  - A saved view stores angle, zoom, model parts and navigator display settings.
  - Controls: New, Redefine, Delete, and an auto-update toggle.
  - To change what a view contains: turn auto-update off, adjust the display, Redefine, then turn auto-update on again.
  - Standard-angle buttons are available.
  - A user-defined coordinate system can be chosen as the view orientation.
  - Viewpoint dialog: edit angles α, β, γ, save the viewpoint and re-apply it from a toolbar button.
- **Visibilities (RF:000075, V):**
  - Visibility by selected and related objects (including the definition objects, such as a line's nodes).
  - Visibility by selected objects only.
  - Hide selected objects.
  - Visibility by window: left-to-right takes enclosed objects, right-to-left also takes crossed ones.
  - Show previous visibility.
  - Show reverse visibility.
  - Cancel visibility mode.
  - Hidden objects can be shown faded; the intensity is set in program options.
  - A visibility can be saved by creating a user-defined view.
- **Generated visibilities** (V): RFEM auto-creates them for lines, members, surfaces and so on.
  - A filter list narrows them.
  - "Sum" and "Intersection" buttons combine multiple selected criteria.
  - Unticking "Activate" returns to showing everything.
- **Visibilities from object selections** (V): New, Edit, Add/Remove, Redefine, Select All, Invert, and a toggle for whether related objects are shown.
- **Partial views:** RF:000075 does not document them. (U) They appear to be covered by the "views and visibilities" concept; I could not find a separate page.

### 1.5 Selection (RF:000218, V; RF:000936, V)
- Selection colours for selected and pre-selected (hover) objects are customisable.
- **Add-to-selection mode:** a toggle that keeps clicks additive.
- **Window selection:** left-to-right selects fully enclosed objects; right-to-left also selects touched objects.
- **Alt+window:** selects lines or nodes lying in surfaces without moving the surfaces.
- **Area shapes:** rhomboid, ellipse, circular ring and lasso (the lasso is handy in isometric views).
- **Select in Plane:** defined by 3 points or a polygon.
- **Free Nodes:** selects nodes unused by other objects, which you can then delete.
- **Related Objects:** adds the lines and nodes of the selected surfaces.
- **Find via Number:** locates an object or an FE element by number, marked with an arrow.
- **Table selection:** clicking a table row selects the object, via the "Select object in graphic" button.
- **Selection from the navigator:** clicking a property row selects all objects sharing it.
- **Object Selections (OS):** rule-based sets (RF:000218, V).
  - Pick categories: basic objects, types, imperfections, load wizards, loads, guide objects.
  - Conditions use Equals or Does-Not-Equal against a template object (picked from a list or clicked in the model).
  - Rows combine with and/or.
  - A Statistics tab lists the matching objects.
  - The selection can be shown as a visibility.
  - A toggle controls whether "corresponding" objects, such as joints or loads, come along.
  - OS can be used inside dialogs, for example to deactivate members or supports, and in result-display filters.
  - The KB describes it as the successor to RFEM 5 "special selection" (KB:001785, S).
- **Layers (RF:006231, V; KB:002016, S):**
  - CAD-style layers control visibility and editability.
  - New objects go to the current layer.
  - Layer groups are hierarchical, created in the Layer Manager.
  - Layers are assigned to groups by drag-and-drop or the context menu; one layer can be in several groups.

### 1.6 Coordinate systems, work planes, grids, snaps, guide objects
- **User-defined coordinate systems (RF:000124, V):**
  - Types: Offset XYZ, 3 points, 2 points + angle, point + 3 angles.
  - Axes are named U, V, W.
  - A drop-down at the bottom left of the CAD toolbar switches the active system.
  - Used for node entry, loads, clipping, dimensions, guidelines, results and more.
- **Work plane (RF:000602, V):**
  - Parallel to XY, YZ or XZ, or tilted, or aligned to a line/member/surface axis through a coordinate system.
  - The origin can be entered or picked, and the plane can be dragged graphically.
  - Toolbar buttons set the plane quickly.
- **Grid and snap (RF:000602, V):**
  - Cartesian or polar grid.
  - Automatic or manual point count, per direction.
  - Spacing and line interval per direction.
  - Grid rotation within the plane.
  - Snap-to-grid is independent of grid visibility.
  - A separate grid per window is possible.
  - Snap sensitivity is set in Display Properties → General → Snap.
- **Object snaps (RF:000215, V):**
  - A master snap toggle plus one toggle per mode.
  - Modes: nodes, centres/focuses (centres of lines, curve focuses, centres of surfaces/solids), intersections, perpendicular, extension, parallel, tangent, circle quadrants, parts (n divisions), distance (absolute or relative).
  - Also: "snappable points only", guideline intersections, background-layer intersections, building-grid intersections, surface-thickness points.
  - Contour section points snap to corners and edges of a rendered cross-section.
- **Guidelines (RF:000605, V):**
  - Types: parallel to X/Y/Z, parallel to U/V/W, by 2 points, by point + angle, polar.
  - Offset from the work plane.
  - Auto-named, with optional labels (numbers, letters, names or custom).
  - Active checkbox, plus group-level activate/deactivate.
  - Lock (locked guidelines don't obstruct input).
  - "Glue nodes" so nodes defined on a guideline move with it.
  - Movement is limited to the guideline's own work plane.
  - Ctrl-copy.
- **Building grids (RF:000221, V):**
  - Line coordinates entered individually or as a pattern, with labels.
  - Placed at an existing or new node.
  - Lockable.
  - Can be included in the overall view.
  - Types: Cartesian, inclined, cylindrical, spherical.
  - Orientation options: rotated by 3 angles, directed to a node, parallel to two nodes, parallel to a line/member CS.
  - Line start/end extensions.
- **Background layers (RF:000601, V):**
  - DXF underlay with insertion point, rotation sequence, units, uniform or non-uniform scale, and active flag.
  - Object snap to the layer's lines.
- **Visual objects (RF:000600, V):** import .3ds, .stl and .obj geometry with scale and insertion controls.
- **Clipping:**
  - Clipping planes (RF:000216, V):
    - Four definition types.
    - Invert, drag corners to move/rotate, Ctrl for fixed steps.
    - Three preset global planes.
    - Option to hide clipped areas.
  - Clipping boxes (RF:000217, V): centred box with sizes, an asymmetric box via two points, and navigator on/off.
- **Dimensions (RF:000219, V):**
  - Linear, arc length, angular, radius, diameter, slope, elevation.
  - Display style with preview, HTML/sub/superscript in text, reference-plane and projection options, and offset set numerically or graphically.
  - Dimensions follow geometry changes.
  - They can be used on member results: "results on dimensioned members" shows deflection relative to the dimension's reference nodes.
- **Measure (RF:003183, V):**
  - Distance between two nodes or points.
  - Angle measurement.
  - Distance including deformation.
  - A "measure" helper next to dialog text boxes.
- **Auxiliary objects overview (RF:000214, V):** guide objects never affect analysis.

### 1.7 Tables (RF:002182 thin, V; RF:002206, V; RF:004066, V)
- Every object class has a table, the same data as the navigator, linked to the graphic.
- Excel-style editing: cut, copy and paste. A multi-cell paste overwrites following cells after a warning.
- Row operations: copy row (Ctrl++), empty row (Ctrl+−), insert row (Ctrl+I), delete row (Ctrl+R).
- F7 or "…" opens a cell's selection list or dialog.
- "Edit in dialog" button.
- Excel import/export:
  - Import into the current table only, with a header-row exclusion option.
  - Whole-workbook import requires the same sheet order.
  - Partial import by copy/paste of an Excel range.
  - Direct export to Excel or JSON.
  - File → Export → Tables for several tables at once.
- A table-dialog "list button" can export material and cross-section data.
- (U) RFEM 5 had Find/Replace (Ctrl+F/H). I did not confirm an RFEM 6 equivalent, and I could not confirm column sorting for input tables.
- **Result-table management (RF:004065, V):**
  - Result Table Manager with named table sets ("Default" plus user sets), which also drive printout reports.
  - Choose which tables, rows and columns appear.
  - Member force tables can show nodal values, user intermediate points and extremes.
  - Colour coding: yellow for nodal values, blue for per-force extremes, grey for overall extremes.
  - "According to criteria" value filters with and/or logic, separately for values and for min/max envelopes.

### 1.8 Units, settings, scripting, parameters
- **Units:**
  - A Units and Decimal Places dialog is available from many dialogs.
  - Settings convert on the fly.
  - They can be saved as a template (RF:000014, S).
- **Keyboard shortcuts:** customisable via Options → Customize (KB/FAQ 005463, S).
- **Global parameters (RF:002422, V):**
  - Named parameters with symbol, unit group, and either a value or a formula.
  - Parameters can drive blocks.
  - Opened from the table toolbar, the Edit Formula dialog or the Edit menu.
- **Formulas (RF:002423, S):** JavaScript-based, can reference object properties (for example another node's X).
- **Parameterised input and blocks (RF:002207, S):** changing a parameter re-evaluates the model. A KB article covers parameterised blocks (KB:001688, S).
- **Scripts (RF:003268, V):**
  - JavaScript with extensions.
  - Can create, edit or delete topology, load cases and loads.
  - Cannot open files, run calculations or read results (web services/API do that).
  - Helpers: run(), include(), the ^ operator, a vector/matrix library, unit suffixes.
  - Three-second default time limit, adjustable.
- **API and server:** Python/C# access and a local or network server (KB:001701, S). An MCP server ships with the install from 01/2026 (CM:2691, V).
- **Model optimisation with AI and parameters:** a manual exists (S, RF:003533). Details are (U).

---

## 2. Model objects

### 2.1 Basic objects
- **Structure overview (RF:000024, V):**
  - Basic objects (nodes, lines and so on) and their "types" appear as separate navigator categories.
  - Types are assigned in dialogs or graphically from the navigator.
  - Each type has New / Copy / Select All / Invert / Delete list buttons (RF:000019, V).
- **Nodes (RF:000037, V):**
  - Node types:
    - Standard
    - Between two nodes
    - Between two points
    - On line (does not split the line)
    - On member (does not split the member)
  - Reference: origin, previous node, or any node.
  - Coordinate systems: global or user-defined.
  - Coordinate types: Cartesian, cylindrical, polar.
  - Per-node tabs: support, mesh refinement, release, and "link to nearby objects" within a radius.
- **Lines (RF:000038, V):**
  - Line types: single, polyline, arc (3 nodes), circle, elliptical arc, ellipse, parabola, spline, NURBS.
  - Local-axis rotation: angle, help-node, or "inside".
  - Per-line tabs: member, nodes on line, support, mesh refinement, welded joints.
  - Cut-line settings are tied to a Cutting Pattern add-on, which is still in preparation.
- **Surfaces (RF:000040, V):**
  - Stiffness types: Standard, Without Thickness, Rigid, Membrane, Without Membrane Tension, Load Transfer, Bracing, Result Surface.
  - Geometry types:
    - plane
    - quadrangle (with arc/polyline/spline edges)
    - NURBS
    - trimmed
    - rotated
    - pipe (also conical)
    - spline with minimum curvature (terrain)
  - Tabs: load transfer (with distribution factors), bracing, result surface, hinges, support, releases, eccentricity, mesh refinement.
- **Solids (RF:000042, V):**
  - Types: Standard, Gas, Contact, Hole, Intersection, Soil.
  - Specific-direction options: 3 angles, toward nodes, or along a line/member/surface axis.
  - Integrated objects, either dependent on or independent of the solid mesh.
  - Deactivate for calculation (useful for stages).
  - Analytical area, volume, mass and centre of gravity.
  - Solid mesh refinement, including a layered mesh between parallel faces.
- **Openings (RF:000041, V):** from closed line chains or drawn graphically with shapes. Analytical area and centre are shown.
- **Member openings (RF:003624, S):** for the "Surface Model" member type, e.g. castellated beams.
- **Sets:**
  - Member sets (RF:000044, V): continuous or branched group, reverse direction, discontinuous warping, transverse stiffeners.
  - Surface sets (RF:000045, S): for joint loads and continuous design.
  - Solid sets (RF:000046, S) and line sets (U, content not read).

### 2.2 Member types (RF:006106, V)
- Beam, Rigid, Rib, Truss, Truss (only N), Buckling-Restrained Brace.
- Tension, Compression, Buckling, Cable, Rebar, Cable on Pulleys.
- Result Beam, Result Line.
- Load Transfer, Joist, Surface Model, Definable Stiffness.
- Coupling, Spring, Damper.
- **Member options:**
  - nodes on member
  - hinges
  - eccentricities
  - support along the member
  - transverse stiffeners
  - member openings
  - nonlinearity
  - result intermediate points
  - end modifications (graphical only)
  - load transfer
  - deactivate for calculation
  - cost estimation
  - CO2 estimation
- **Rib members:** flange width and integration width settings for T-beam action.
- **Result beams:** integration shapes with included/excluded objects.
- **Member nonlinearities (RF:000056, V):** 11 types, including failure if tension, failure if compression, with or without slippage, failure vs yielding at Nt or Nc, and slippage only.
- **Member hinges (RF:000051, V):**
  - Local, global or user axes.
  - Springs.
  - Nonlinear types: transfer positive/negative only, partial activity (complete, fixed after limit, tearing, yielding, spring ineffectiveness, slippage), diagram, friction, scaffolding diagram.
  - Scissor hinge for crossing continuous members.
  - Plastic hinge types: bilinear, diagram, FEMA 356 rigid, FEMA 356 elastic, with acceptance criteria.
- **Member supports (RF:000053, V):** elastic bedding with a uz nonlinearity (see also RF:000052-type pages, U).
- **Member springs (RF:004117, S).**
- **Line release types (RF:003589, S).**

### 2.3 Supports and links
- **Nodal supports (RF:000006, V):**
  - Predefined: pinned, fixed, roller, roller X', roller Y'.
  - Spring per degree of freedom.
  - Nonlinear: fail component, or fail the whole support.
  - Partial activity (complete, fixed after limit, tearing, yielding, failure, slippage), diagram, friction, scaffolding hinge.
  - Specific direction (rotated, toward nodes, parallel to a member).
  - "Stiffness via fictitious column" derives springs from a column not modelled in the structure.
  - Support dimensions feed concrete punching design.
- **Line supports (RF:000047, V):** global or local axes, springs, nonlinear options, fictitious-wall stiffness, partial activity, diagram, friction.
- **Surface supports (RF:000060, V):** translational plus shear springs. The "uz–failure" tab offers one-way, yielding, and friction-in-plane definitions.
- **Rigid links (RF:000082, V):**
  - Line-to-line, line-to-surface, diaphragm, rigid body.
  - Optional line hinge for semi-rigid links.
  - "Ignore effect of distance" option.
- **Line welded joints (RF:000050, S):** for weld stress checks only; no stiffness effect.

### 2.4 Cross-sections and materials
- **Cross-sections (RF:004142, S):**
  - Library parametric sections convertible to parametric.
  - RSECTION sections (.rsc); the old SHAPE-THIN workaround is to open the file in RSECTION and save it as .rsc.
  - Tapers interpolate section properties; the taper angle must stay under 0.1 rad.
  - Cross-section favourites were added 05/2026 (CM:3545, S).
- **Materials (RF:000034, V):**
  - Models: isotropic, orthotropic surfaces/solids, timber isotropic/orthotropic.
  - Nonlinear models require the add-on.
  - Material library with user-defined library and a shared network location.
  - Stiffness modification tab (E/G divisors/multipliers), temperature-dependent properties with Excel import.
  - Cost and CO2 estimation.
  - User texture.
- **Thicknesses (RF:000036, V):**
  - Uniform, Variable (plane surfaces), Layers, Shape Orthotropy, Stiffness Matrix.
  - Wall – Shear-Free (also X-only or Y-only).
  - Beam Panel, Glass Composition.
  - Cost and CO2 estimation.
  - Layer, beam-panel and glass types need add-ons.
  - 02/2026 added a thickness library (CM:2828, S).
- **Shape orthotropy:** RF:000087 (S).

### 2.5 Mesh (RF:000242, V; RF:000434, V; refinements S)
- **Global mesh settings:**
  - Target element length (default 50 cm).
  - Max node-to-line merge distance.
  - "Independent mesh preferred".
  - Member divisions for diagrams and for large-deformation/stability/dynamic analysis.
  - Max rectangle diagonal ratio.
  - Max out-of-plane inclination of an element.
  - Element shape: tri+quad, tri only, quad only.
  - Mapped mesh preference.
  - Solid refinement near close nodes, element-count cap, soil target length.
- **Element types:**
  - Beam: 12 DOF, with a geometric-nonlinear stiffness matrix.
  - Shell: MITC4 quadrilaterals and MITC3+ triangles.
  - Solid: tetrahedra, pentahedra, hexahedra.
- **Quality criteria:**
  - Each has a warning and a failure threshold and can be switched off.
  - A "Mesh Quality" display in Navigator → Display colours bad elements.
  - Mesh Statistics are in the Calculate menu (S).
- **Refinements (S):**
  - Types for nodal, line, surface and solid refinement.
  - Nodal refinement is circular/rectangular around a node.
  - Line refinement is by length, count or gradual.
  - Coarsening is also possible.
  - Pages: RF:000033, RF:000048, RF:000063, RF:000064.
  - FAQ: 005170 (S).

### 2.6 Special objects and imperfections
- **Imperfections (RF:000068, V; RF:000244 and RF:000246, S):**
  - Independent of load cases.
  - Imperfection cases hold local imperfections: member inclinations and initial bows.
  - Applied as equivalent geometry or equivalent loads.
  - Static-deformation type (S).
  - Initial sway via table (with the 7-DOF add-on; TW:003962, S).
  - 09/2026 added automatic imperfections (CM:4527, V title only).
- **Structure modifications (RF:000085, V):**
  - Stiffness scaling for materials, sections, members, surfaces, hinges and supports.
  - Separate tension/compression scaling for nonlinear materials ("Diagram" or "Elastic Segment").
  - Deactivate selected nonlinearities (tension-only, lift-off) for diagnosis.
  - Deactivate objects via an object selection.
  - Assigned per load case or combination.
  - Affects analysis only, not design.
- **Result points (RF:004116, V):** On Surface, Spatial (RWIND), In Solid (in preparation). Entered by coordinates or placed graphically (not in wireframe).
- **Parts lists (RF:000485, V):** members/surfaces/solids grouped by material and identical items, with mass and model total. Generated from the Calculate menu.
- **Cost / CO2 estimation:** appears as properties on materials, thicknesses and members (V). A dedicated add-on page was not opened (U).

---

## 3. Loads and combinations

### 3.1 Load cases (RF:000250, V)
- Number gaps are allowed.
- Names accept HTML formatting.
- A "To Calculate" flag.
- Analysis type per case: geometrically linear, second-order, or large deformation. Static-analysis settings can be edited per case (RF:000255, V).
- Self-weight with direction factors.
- Action category linked to the standard. "None" creates cases that stay out of combinations, e.g. stabilising loads for imperfections.
- Options: apply an imperfection case, apply a structure modification.
- Initial state from another case: Final State, Stiffness, or Strains with per-object scaling.

### 3.2 Load types
- **Member loads (RF:000269, V):** 19 types, including force, moment, mass, temperature (uniform and uneven), axial strain, axial displacement, precamber, initial and end prestress, displacement/rotation (influence lines), pipe content/pressure, rotary motion, coatings (contour and polygon) and form-finding.
  - Options: axes (local, principal, global, user-defined), true vs projected length, list-of-members reference, eccentricity with nine reference points plus centroid/shear centre.
- **Surface loads (RF:000270, V):** force (uniform, linear, radial), temperature, axial strain, precamber, rotary motion, mass, ponding, form-finding.
  - Options: true vs projected area, a Z-ordinate table for loads varying with Z.
- **Line loads (RF:000268, S).**
- **Opening loads (RF:000271, S).**
- **Solid loads (RF:000272, S).**
- **Nodal loads:** nodal load page not opened (U).
- **Imposed nodal deformations (RF:000282, S):** support settlement; only effective on nodes supported in that direction. Imposed line deformations also exist.
- **Free loads (S):** free concentrated, line, rectangular and circular loads.

### 3.3 Load wizards (RF:000070, V)
- Five wizards: area load to member load, snow, wind, moving load, support-reaction import.
- Generated loads can be shown separately (read-only). Edit re-opens the wizard dialog.
- "Disconnect Loads" converts wizard output into editable loads.
- Wizards can be switched off in base data.
- **Member loads from area loads (RF:000262, V):**
  - Voronoi-cell distribution.
  - Uniform, linear (3 nodes) or varying distribution.
  - Coordinate system choice; true or projected area.
  - Ignore new members.
  - Smooth concentrated load.
  - Options for eccentricity and tapered members.
  - Define area planes by corner nodes or by recognised cells, and exclude members.
  - Tolerances tab; show distribution areas.
- **Snow (RF:000264, V):**
  - Flat/mono-pitch or duopitch.
  - Roof corner nodes.
  - Partial areas (in the 01/2026 release).
  - Map-based or user-defined parameters, with a geo-zone tool.
  - Ce and Ct coefficients.
  - Snow overhang and snow guard (Eurocode).
  - Lock for new objects.
  - Alternative load cases for duopitch.
  - Results tab with μ and s.
  - Trapezoidal member loads only.
- **Wind (RF:000265, V):**
  - Building (walls + roof) or canopy.
  - Four wind directions.
  - Partial areas, map-based or user-defined.
  - Terrain category.
  - Directional and seasonal factors.
  - Internal pressure per direction.
  - AISC 7 torsion.
  - Separate w+/w− cases.
  - Results tab with cp and pressures.
  - Canopy roofs added 03/2026 (CM:3072, S).
- **Moving loads (RF:005807, V):**
  - On surfaces (line set trajectory) or members.
  - Lanes with eccentricity.
  - Moving step.
  - Offset and bumper zones.
  - Load model per lane with a factor and a distance.
  - Independent steps.
  - Auto-generates one load case per step with an action category.
  - Set the action type to "alternative" afterwards (S).
- **Load models (RF:005808, V):**
  - Several components per position.
  - Surface types: single, line, rectangular, circular, axle variants, infinite uniform.
  - Member types: punctual (1, n×, 2×, 2×2), trapezoidal, infinite.
  - Track gauge.
  - Library or file import.
- **Import support reactions (RF:004052, S).**
- **Wind simulation (RWIND):** see section 7.

### 3.4 Combinations and design situations
- **Base tab (RF:000245, V):**
  - Standard group, national annex and edition.
  - Combination wizard on/off.
  - Result combinations on/off, plus parentheses.
  - Naming by action category.
  - Auto-assign corresponding combinations.
  - Statistics.
- **Combination wizards (RF:000256, V):**
  - Several wizards, assigned per design situation.
  - Generate load combinations (the default, correct for nonlinear/second-order) or result combinations.
  - Static analysis settings per wizard.
  - Stability option (needs the Structure Stability add-on).
  - Imperfection cases with or without, or both.
  - Initial state, with or without.
  - Structure modification.
  - User-defined action combinations.
  - Favourable permanent actions.
  - "Reduce number of generated combinations" (keep only the max/min-driving cases).
  - Standard Options tab to neglect improbable constellations.
  - Initial State tab.
- **Design situations (RF:000252, V):**
  - EN 1990 presets: 1 ULS and 3 SLS situations.
  - ASCE 7 presets: strength and allowable stress.
  - Tabs: Main, Overview (combinations with factors, shown as an envelope), Different Materials.
  - Inclusive/exclusive load-case dependencies.
  - Active flag per situation.
- **Load combinations (RF:000254, V):**
  - To-solve flag.
  - Per-combination static analysis settings.
  - Assignment tab with factors and a marked leading action.
  - Text-syntax input.
  - Corresponding combinations tab (mainly for geotechnical foundation checks).
- **Result combinations (RF:000261, V):**
  - Types: General, Envelope-Permanent, Envelope-Transient, Superposition.
  - Operators "+" and "or".
  - SRSS and an equivalent linear option.
  - Sub-combinations.
  - Warned as unsuitable for nonlinear analysis.
- **Static analysis settings (RF:000255, V):**
  - Analysis types: first order, second order, large deformation.
  - Solvers: Newton-Raphson, NR+Picard, Picard, NR with post-critical, dynamic relaxation.
  - Maximum iterations, load increments, and a loading multiplication factor.
  - Instability handling: stability check by deformation rate, "try to calculate an unstable structure", ignore all nonlinearities.
  - Basic settings: permanent load ratio, direct vs iterative solver, Mindlin vs Kirchhoff plate theory, mass-to-load conversion.
  - Reactivation of failed members with a limit and exceptional handling.
  - Precision/tolerance tab.
  - Also: non-symmetric solver, Bourdon effect, save all increments, equilibrium for the undeformed structure.
  - They live in the Load Cases and Combinations dialog, not a separate calculation-parameters dialog (S).

---

## 4. Calculation and checking

- **Calculate menu (RF:000435, V):**
  - Calculate current loading.
  - Calculate all.
  - "To Calculate" dialog.
  - Cloud-calculation entries when enabled.
- **Calculation overview (RF:000239, V):** check input, generate and check the mesh, then calculate.
- **Plausibility check (RF:000436, V):** consistency check of model and load data from the Tools menu, with a "Go to Table" button.
- **Model check (RF:000437, V):**
  - Identical nodes: group them, merge them, re-check with another tolerance.
  - Crossing or unconnected lines/members: connect them with a standard node (which divides) or a node on line/member (which doesn't). Includes a visibility of the selected groups and an eccentricity option.
  - Overlapping lines/members: divide at overlaps.
- **Errors & Warnings table:** referenced from the stability and steel pages (V).
- **Performance:** parallel solving of combinations (KB:001716, V).
- **Cloud calculation (U):** only the menu mention is verified.

---

## 5. Results

- **Control Panel (RF:001106, V):**
  - Colour scale with 11 colours by default.
  - Editable colours and individual value sets (saved with the model).
  - Auto-fill of values from min/max.
  - Slider to cut ranges, and display of specific ranges only.
  - Custom colour sets.
  - Factors tab: display scaling per result category.
  - Objects tab: restrict results to all / current selection / numbers / an object selection / none. This also restricts the result tables.
- **Result smoothing (RF:001104, V):** five surface modes: constant on mesh elements, non-continuous, continuous within surfaces, within surface sets else surfaces (the default), within all surfaces. Plus subdivision depth and a separate solids tab.
- **Isobands vs isolines** and smooth colour transitions are set in Navigator → Results (S, FAQ 005798).
- **Values on surfaces (RF:001107, V):**
  - Show on grid and user points, FE points, or extremes only.
  - Symbols and numbering.
  - Result Value Filter sets with and/or criteria.
  - Separate screen and report styling.
  - Surface grid points are editable.
- **Results by member (RF:000481, V):**
  - Global and local deformations.
  - Principal vs input axes.
  - Plastic hinge ratios, internal forces, strains.
  - Results on couplings.
  - Hinge forces and deformations, contact forces.
  - Cross-section stress graphics (not available for combinations of design situations).
- **Results by surface (RF:000482, S):** based on FE node values, plus grid-point tables and a layer-side option.
- **Result diagrams (RF:000484, V):**
  - Opened via menu, context menu or toolbar.
  - Multi-object display, overlapped or envelope-only.
  - Pointer-following values, and a lock at an x location.
  - Smoothing ranges (user-defined regions with constant or linear distribution).
  - Saved diagram sets ("Quick View" preset, optional sync with navigator selection).
  - Inverse, vertical-axis and scale toggles.
- **Result sections (RF:000084, V):**
  - Two points + vector, or along existing lines.
  - Direction of display, assigned-to surfaces, projection direction.
  - Values at isoline intersections.
  - Shown or hidden in Navigator → Results.
  - 02/2026 added solid result sections on boundary surfaces (CM:2828, S).
- **Calculation diagrams (RF:003793, V):** basic, convergence, group and chained diagrams (loading/unloading hysteresis). Axis scaling is linear or log, and there is a table tab.
- **Clipping and visibilities during result review:** visibilities (V).
- **Dimensions on results:** see 1.6 (V).
- **Result objects / points:** see 2.6 (V).

---

## 6. Printout report and graphic output

- **Manager (RF:002454, V):**
  - Opens from the Edit menu, the toolbar, or the navigator.
  - Report list: create blank or copy, import and save as template.
  - Chapter tree mirrors the Data navigator.
  - Per-chapter title, page and sheet numbering with prefix/suffix.
  - Per-chapter filters: only assigned objects, object filter, result filter from the table set, ordering by object or loading.
  - Load-case selection lists.
  - To Display and Criteria tabs.
  - Include load increments.
  - Print setup, report language, Print, Save & Show, Apply.
  - Reset to default values.
- **Non-modal report (KB:001716, V):** you can keep working in the model while the report is open.
- **Report operations (RF:002453, V):** open by double-click, and create from the menu, toolbar or navigator.
- **Printer and page setup (RF:002453, V):** range, copies, orientation.
- **Templates (RF:002459, V):**
  - Preset templates (read-only) for analysis and each add-on.
  - User templates: new, copy, set as default, delete.
  - Export/import via the settings export.
- **Dynamic graphics (RF:002478, V):**
  - Images stay linked to the model and update automatically.
  - Move, copy, clone, properties.
  - "Edit report image" to change angle, area, section, selection, load case or result type without reprinting.
  - Lock individual images or all images for speed, with an Update Images button.
  - Multi-print editing with an Image Actions tab.
- **Insert external content (S, search snippet):** formatted text, rich text/HTML, MathML/LaTeX formulas and PDFs.
- **Links in printout reports:** 02/2026 (CM:2828, S).
- **Design-formula output (KB:001716, V):** design formulas with a reference to the clause of the standard appear in the report.
- **Graphic printout dialog (RF:002455, V):**
  - Print to printer, report or PDF.
  - Scale modes: fit, fixed, user area.
  - Print area, frame, title block, colour-scale placement, overview image, resolution up to 5000 px.
  - 3D PDF.
  - Distortion factors, display factors per result, text and symbol scaling.
  - Monochrome option.
- **Drawing sheets:** new in 09/2026 (CM:4527, V title only).
- **Table export:** Excel/JSON (V, see 1.7).

---

## 7. Add-ons

### 7.1 Steel Design
- **Objects to design and configuration (SD:000097, V):**
  - Tables: design situations, objects to design/exclude, materials, cross-sections.
  - Types for effective lengths, boundary conditions and local section reductions.
  - Assignment by dialog, by table, or by the object's design tab, plus graphical copy and "representatives".
  - Navigator → Display can show types for documentation.
- **Configurations per limit state (SD:000110, V):**
  - Ultimate (or Strength), Serviceability, Fire, Seismic.
  - Ultimate tabs: Members Basis / Stability / Plasticity, Surfaces, Standard Parameters.
  - Configurations are applied by assignment only; unassigned objects aren't checked.
  - Three configurations are preset (ULS, SLS, fire).
- **Serviceability configurations (SD:000122, S):** relative/absolute limits, characteristic/frequent/quasi-permanent, beam vs cantilever by design supports.
- **Design situations (SD:000106, V):** pick combinations to design, multiple situations of one type, different-materials option.
- **Global settings (SD:000266, V):**
  - Smoothing for surface stresses.
  - Design method: enumeration, envelope or mixed.
  - Slenderness limits.
  - Optimisation limit.
  - Result storage: full or max-only.
  - Results by design situation.
  - Open/closed section classification.
  - Keep stale results shown in red when inputs change.
- **Effective lengths (SD:000101, V):**
  - Stability checks selectable per failure mode.
  - Mcr by eigenvalue (default) or user-defined.
  - Nodal supports with springs, warping and eccentricity.
  - Segment-based factors, with member-set assignment.
  - Import from Structure Stability results.
- **Design supports and deflection (SD:000112, V):**
  - Segments define deflection beams and cantilevers.
  - Local deflection against deformed ends, precamber, and surface deflection with reference-plane choices.
  - Cold-formed local load introduction (web crippling, per EN 1993-1-3, AISI S100, CSA S136).
- **Results display (SD:000118, V):**
  - "Designs" navigator, with envelope modes.
  - "Without diagram" colouring on the frame.
  - Surface isosurfaces by layer side.
  - Adjustable design-type colours.
- **Standards:** listed only in product pages, not the manual (U). Hints from V pages: EN 1993, AISC 360, AISI S100, CSA S136.

### 7.2 Concrete Design
- **Design types (CD:000529, V):** effective lengths, durability, reinforcement directions, surface reinforcements; assigned by dialog, table or object tab; displayed via Navigator → Display.
- **Serviceability main settings (CD:002464, V):**
  - Stress limits.
  - Crack width: automatic limits per exposure class, manual limits, indirect (bar diameter/spacing) or direct calculation.
  - As,min for restraint, with kc options.
  - Deflection with limit checks, tension stiffening and a distribution coefficient.
  - Iterative SLS reinforcement design.
  - Crack-state detection per combination or envelope.
- **Direct deformation analysis in state II (CD:005936, S):** includes creep and shrinkage.
- **Other pages (S):** deflection control (CD:005935), surfaces (CD:004042), punching (CD:002675, 003717, 003724).
- **Concrete material nonlinear models** (damage): see 7.9 (V).
- **Status inconsistency:** one page says direct crack-width calculation is not yet available while another presents it as selectable (U).
- **Related items from What's New (S):** automatic surface reinforcement (07/2026), punching reinforcement with double-headed studs (04/2026).

### 7.3 Timber Design
- **Global settings (TD:000472, V):**
  - Skip serviceability.
  - Surface smoothing.
  - Enumeration / envelope / mixed.
  - Slenderness limits.
  - Optimisation limit.
  - Fire reference-plane shift.
  - Beam-panel components (beams, sheathing, connectors).
- **Fire configurations (TD:000470, S):**
  - Exposure duration (presets or custom) and exposed sides.
  - Surfaces: wall or ceiling, bonded CLT layers.
  - Charring parameters.
  - Runs only for situations typed as "Fire".
- **Standards per product pages (S):** EN 1995, SIA 265, NDS, CSA O86, GB 50005.
- **Effective lengths:** TD:000448 (S).
- **New in 01/2026:** timber panel wall and ceiling design (CM:2691, V).

### 7.4 Aluminum Design (AD:*, S)
- Pages seen: objects to design, materials, member sets (stability needs sets), effective lengths, ultimate and serviceability configurations, design supports and deflection, results, ratios on members.
- Standards list is inconsistent across pages (EN 1999, ADM, CSA S157, GB 50429). The list is (U).

### 7.5 Structure Stability (STB:005963, V)
- Linear eigenvalue (default).
- Incremental nonlinear, with or without a final eigenvalue analysis.
- Number of lowest eigenvalues (4 to 10 typical).
- Options: favourable tension effects, search beyond a critical factor, "calculate without loading" to locate the instability, minimum prestress for cables/membranes, torsion-rotation display threshold.
- Critical load factor interpretation and negative-factor warning (STB:005959, S; KB:001745, S).
- It feeds effective lengths into steel design (V).

### 7.6 Construction Stages (CSA:000621, V)
- Switch on in Base Data → Add-ons.
- Stages defined in the Construction Stages dialog, the navigator, or the Edit menu.
- Load cases are assigned to stages in the Load Cases and Combinations dialog.
- Objects are activated or deactivated per stage; new elements are added stress-free.
- Permanent load cases carry over, and non-permanent ones apply only in their own stage.
- Analysis runs via load combinations. The result-combination route is "under development" (S).
- Imperfections can be carried into later stages.

### 7.7 Time-Dependent Analysis (S)
- Creep, shrinkage and aging, for concrete creep only. Members and surfaces.
- Generalised Kelvin model.
- Linear time division only so far; logarithmic division is "under development".

### 7.8 Torsional Warping 7 DOF (TW:*, S)
- Seventh DOF for warping.
- A cross-section "deactivate warping stiffness" option.
- Warping transfers only between members of a continuous set.
- Restraints are set via member transverse stiffeners.
- Bimoment loads are not implemented.
- Initial sway via table.
- Isotropic materials only.

### 7.9 Nonlinear Material Behavior (RF:000076, V)
- Models: isotropic plastic (members, surfaces/solids), isotropic nonlinear elastic (members, surfaces/solids), isotropic damage, orthotropic plastic (Tsai-Wu), orthotropic plastic weld.
- Failure hypotheses: von Mises, Tresca, Drucker-Prager, Mohr-Coulomb.
- Stress-strain input: basic, bilinear, diagram, with end behaviour failure/yielding/continuous.
- Plate-thickness integration: Gauss-Lobatto, Simpson, trapezoid, 3 to 99 points.
- Reference element size for damage.
- Concrete damage models and masonry plastic models (the latter need the Masonry Design add-on).
- Recommended smoothing: "constant on mesh elements".
- Deactivation of nonlinear materials for diagnosis: 02/2026 (CM:2828, S).

### 7.10 Form-Finding (FF:003560 thin, V; FF:003572 and others, S)
- Form-finding load types on members and surfaces, in an exclusive "Prestress" load case.
- Updated Reference Strategy (Bletzinger/Ramm).
- Triangle elements recommended for membranes.
- Result used as the initial state for later analyses.
- Cutting-pattern display added in 01/2026 (V, title only).

### 7.11 Building Model (BM:005742, V)
- Stories by top/bottom elevation or story height.
- Story Generator from geometry.
- Four story-modelling planes: original stiffness, semi-rigid, rigid (nodes coupled to the centre of gravity), flexible/load-transfer-only.
- Elastic supports are automatic.
- Local 2D calculation of slab members.
- Global settings: ground floor Z0, effective vs clear height, neglected-opening warning, vertical result line.
- Floor sets are generated automatically (S).
- Three analysis types (walls global 3D, floors local 2D, combined) (S).
- Results by story: mass, centre of mass/rigidity, story forces, interstorey drifts (S).
- Shear walls and deep beams use result members (S).
- Integrated into the dynamic analysis spectral category (S).

### 7.12 Multilayer Surfaces (ML:*, S)
- Layered thickness type for CLT, glass and FRP.
- CLT composition library.
- Stiffness matrix generated from layers, with internal forces redistributed to layers for design.
- Integration methods page (ML:003731).
- Beam-panel type for timber panel walls.

### 7.13 Steel Joints (SJ:002153, S)
- Component categories: Modifications (member cut, plate cut, member and plate editors), Stiffening elements (plate, stiffener, cap plate, rib, haunch, inserted member), Connection elements (end plate, fin plate, cleat, end plate to plate, connecting plate, plate to plate, stub), Fasteners (up to ten components), Others.
- Component order matters.
- Own plausibility check, separating warnings (from standard guidelines) and blocking errors.
- Buckling analysis for joints (S).
- Ultimate configurations (S).
- Substitute FE joint model (S).

### 7.14 Concrete Foundations (S)
- Isolated footings (pocket, bucket, stepped).
- Punching with iterative control perimeter, soil-relief factor, β methods.
- Stepped foundations get two punching checks.
- Check IDs UL2400-2403.
- Standalone manual at /online-manuals/concrete-foundations/.
- Stepped foundations were added in 07/2026 (CM:3848, S).

### 7.15 Geotechnical Analysis (GEO:002446, 002447, S)
- Boreholes (layer tables, groundwater).
- Soil massifs generated from boreholes, remaining linked and regenerable, or converted to solid sets.
- "Soil" solid type.
- Elastic support coefficient import (GEO:005965).
- Pile resistance object (per the API docs, S).

### 7.16 Wind simulation / RWIND 3 (RW:005609, V)
- External CFD wind tunnel: export the load case, mesh, solve, and bring pressures back as loads.
- Imports STL/IFC/OBJ/VTP.
- Pressure, velocity, streamline and slice displays, streamline animation, transient flow.
- Wind rose (08/2026), point-cloud wind flows (05/2026) (S).
- Combine the resulting load cases in the normal combinations.

### 7.17 Dynamic analysis (DYN:*)
- **Modal (DYN:000326, V):**
  - Number of eigenvalues.
  - Import masses from load cases or combinations, using total load or Z only.
  - Manual masses on nodes, lines, members and surfaces.
  - Include axial forces and stiffness changes from a case or combination.
  - 05/2026 added modal values by FE node (S).
- **Response spectrum (DYN:000327, V; DYN:002687, V):**
  - Multi-modal analysis.
  - Spectrum definition: user table (period or frequency), user table with g-factor, generated from an accelerogram, or by standard.
  - Design vs elastic spectrum, horizontal or vertical, soil class, location-based values.
  - Excel import/export of spectrum tables.
  - Dynamic load pages: DYN:003634 (V).
- **Seismic result combinations (DYN:002954, V):** use the spectral envelope or chosen sub-results, with modal and directional combination rules (SRSS or scaled sum), and per-mode storage.
- **Time history (DYN:002256, V):**
  - Accelerogram or time-diagram loads.
  - Linear (modal or implicit Newmark) or nonlinear implicit Newmark.
  - Rayleigh or Lehr damping (S).
- **Pushover (DYN:002257, V):**
  - Capacity curve from a height-distributed lateral load.
  - Hinge positions and plastic limit states.
  - Storey drifts.
  - Compared with a demand spectrum.
  - EC8 N2 target displacement.
  - Requires the Modal Analysis licence.
- **Harmonic response (S):** mentioned by search results; the page was not opened (U).

### 7.18 Other add-ons (U)
- Masonry Design, Glass Design, Cutting Pattern (documented as "in preparation" on the Lines page), Tendons (tendon geometry page seen, DOC "tendons"), Optimization, and Components (beta in 05/2026, fully implemented in 06/2026) were seen only in snippets. I did not open their pages.

---

## 8. Interfaces and BIM (S unless noted)
- IFC import (2x3 and 4.0) and export (4.0, with Reference/Coordination or Structural Analysis view) (IF:004032).
- DXF import and export, including deformed mesh and dimension lines.
- Revit interface with conversion tables (IF:006124).
- Rhino/Grasshopper interface via the Dlubal API.
- Excel/JSON table exchange (V).
- API with Python and C# access, plus the MCP server (V, 01/2026).
- Digital Twin / sensor values with results: 02/2026 and 04/2026 posts (S).
- RSECTION merges the old SHAPE-THIN and SHAPE-MASSIVE (KB:001701, S).
- RSTAB 9 shares the same core. In the add-on manuals, RSTAB handles members and member sets only (V in SD and CD intros).

---

## 9. Release highlights seen in 2026 What's New posts (titles only, S)
- **01:** cutting pattern display, CAD lines, partial areas for snow/wind wizards, link generator, simplex method, MCP server.
- **02:** Digital Twins, solid result sections, thickness library, links in reports, deactivate nonlinear materials.
- **03:** canopy-roof wind generation, results on member cross-sections, parametric trapezoidal sheets.
- **04:** insulating glass, masonry design without a standard, sensor values, line-hinge setting, punching studs.
- **05:** modal values by node, streamline animation, point-cloud wind, cross-section favourites, Components beta.
- **06:** uniform line loads in load transfer, buckling-braced strut, transient wind flow, Components add-on.
- **07:** skewed members, Cable on Pulley, automatic surface reinforcement, Rebar cross-section, stepped foundations.
- **08:** wind rose, symmetric trapezoidal-sheet edges, surface-on-surface contact, cross-section class display, DXF export of surface results.
- **09:** ViewCube compass ring, drawing sheets, composite beam member type, wind-animation control panel, automatic imperfections.

---

## 10. The 30 most valuable everyday features and workflows

1. Object Selections as rule-based sets that double as visibilities, report filters and result filters (RF:000218).
2. Visibilities: selected/related, window in both directions, reverse and previous (RF:000075).
3. Navigator with live selection sync, Data/Display/Views/Results tabs, and status colours (RF:000016).
4. Result-display control: the Control Panel (value sets, colour sets) and the Objects tab restricting results and tables (RF:001106).
5. Result sections and result diagrams with a locked pointer and overlapped multi-object display (RF:000084, RF:000484).
6. Combination wizard with design situations per standard, an Overview envelope, and a "reduce combinations" option (RF:000256, RF:000252).
7. Design-configuration assignment as reusable types for effective lengths, boundaries and limits, assigned by number or graphically (SD:000097).
8. Printout report with live dynamic images, per-chapter filters, templates and locked images (RF:002454, RF:002478).
9. Model Check and Plausibility Check with "Go to Table" and tolerance-based re-check (RF:000436, RF:000437).
10. Clipping planes and boxes, which are far easier than hiding objects (RF:000216, RF:000217).
11. Guidelines and building grids combined with a rich set of object snaps (RF:000605, RF:000215).
12. User-defined coordinate systems, with U/V/W work planes tied to the CAD toolbar list (RF:000124, RF:000602).
13. Load wizards for snow and wind, with partial areas and a displayed read-only expansion (RF:000264, RF:000265).
14. Area-load to member-load wizard with Voronoi cells (RF:000262).
15. Moving-load wizard plus load models (RF:005807).
16. Excel round-trip of tables, including partial paste-in (RF:004066).
17. Result Table Manager sets with value-criteria filters (RF:004065).
18. Global parameters and formulas for parametric models (RF:002422).
19. Mesh quality display and the mesh-settings criteria (RF:000242).
20. Result smoothing choices per surface set, which remove spurious discontinuities (RF:001104).
21. Structure modifications that apply to load cases or combinations (RF:000085).
22. Imperfections as independent cases linked into combinations (RF:000068).
23. Member types as properties of lines, including result beams and ribs (RF:006106).
24. Layers and layer groups (RF:006231).
25. Graphics control: lasso/ring selection, Alt-rotation about a node, and rendered cross-sections (RF:000020).
26. Calculation diagrams with convergence and chained plots for nonlinear diagnosis (RF:003793).
27. Steel design envelope display, with the colour-on-frame mode (SD:000118).
28. Effective-length import from stability results (SD:000101).
29. Building Model stories with automatic floor sets and story result lines (BM:005742).
30. Static-analysis-settings dialog explaining each solver and instability option in one place (RF:000255).

---

## 11. RFEM features SAP2000 likely lacks

These rest on my general knowledge of SAP2000. I did not check SAP2000 documentation in this pass.

- Object-selection rules with and/or conditions that also serve as visibilities, report filters and result filters.
- Printout report with dynamic linked images, per-chapter filters and templates; also formula output that cites the standard.
- Voronoi-based area-load to member-load wizard.
- Built-in snow and wind load wizards with national-annex maps and partial areas.
- Moving-load wizard on surfaces with load-model library.
- Design-situation concept as the unit for envelope design across standards.
- Reusable "type" objects for design properties (effective lengths, boundary conditions), assignable by number or graphically.
- Structure-modification objects that bundle stiffness changes and are assigned to cases/combinations, as opposed to property modifiers set on individual objects.
- Imperfection cases as a separate category tied to combinations.
- Integrated NURBS surfaces and solids with Boolean-style intersection.
- Native stability add-on feeding effective lengths into design.
- CFD wind simulation (RWIND) coupled to load cases.
- Geotechnical borehole to soil-massif generation with 3D soil solids.
- Construction-stage activation of solids and surfaces, and time-dependent creep/shrinkage inside the same model.
- JavaScript formula engine and global parameters in any field.
- Digital twin / sensor-value coupling and an MCP server (2026).
- Steel joint component library with FE-based design; concrete footing design with punching.
- Timber/CLT design with fire (charring) configuration.
- Building Model story tooling with automatic floor sets.
- Parts lists with cost and CO2 estimation by material.

(SAP2000 does have comparable modal, response-spectrum, time-history and pushover tools, and bridge moving loads. Those are therefore not listed as gaps.)

---

## 12. Gaps in this pass
- RFEM 6 manual root and TOC pages return 404 or contain no chapter list, so the chapter inventory is search-driven.
- Not opened: line loads, opening loads, nodal loads, line/solid sets, member supports pages (other than 000053), most Types for Nodes/Lines/Surfaces/Solids pages (RF:000027 to RF:000031), Aluminum, Timber and Steel Joints detail pages, Masonry, Glass, Tendons, Cost/CO2, Optimization, Cloud calculation, the Results navigator pages, and the Dlubal Center library and blocks.
- Search snippets, not pages, were the source for add-on standards lists. Check product pages for the current standards lists.
