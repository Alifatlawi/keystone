# UX benchmark of structural analysis programs: what Keystone should build

Date: 2026-10-21. Research agent, read-only on the repo. Everything below is written in our own words. It describes **interaction patterns**. Keystone must not copy any product's names, icons, wording or exact layouts. Sources are numbered `[S#]` and listed at the end (85 sources).

Keystone context, taken from `docs/STATUS.md`, `docs/roadmap.md`, `docs/design/graphics-and-layout.md`, `docs/research/*` and the Phase 9 UI review on the batch branch (`docs/design/ui-review-phase9.md` at `fef5787`):
- **Already has:** a data-driven command table behind the menus and toolbars; a navigator (Data / Display / Views / Results); a docked table editor synchronised with the selection; a properties panel with multi-edit and "varies"; a model check with one-click fixes; snaps, work planes, guide lines, and formulas in numeric fields.
- **Also has:** saved views, clipping and section box; a clickable undo history; a status-bar point command bar; a right-click info window; up to four tiled windows; templates and project standards in New model; the RFEM-style grid table.
- **Loads and design:** load generators with traces; analysis messages with Select / Open buttons; section cuts and result lines; colour by design ratio; check sheets with clauses; an optimisation loop; recovery after a crash.
- **In progress:** a report editor, a view cube, and a light theme by default (Phase 9 batch 1).
- **Missing:** a start page, recent files, a command palette, in-app help (F1 or a user guide), example models in the app, saved dock layouts, extra OS windows, custom shortcuts, Model Alive, and load display per combination (U7).

Ratings used below: **Priority** High / Medium / Low. **Effort** S (under a day of agent work), M (1–3 days), L (more than 3 days).

---

## 1. First launch, start page, project and file management

### What the best programs do
- **The start page stays up until a model opens.** STAAD.Pro's start page shows at launch and whenever no model is open [S38].
  - It is split into areas for opening, new models, archive, sharing, converters and help.
  - Hovering a recent file shows its details and three actions: pin to top, remove from list, open containing folder.
  - Moved or deleted files are flagged with an icon. You can remove them one at a time or all at once [S38, S39].
  - The help area gathers the manual, knowledge base, forum, tutorials and release notes in one place [S38].
- **Revit's newer home page (default since 2025.2) is the most modern reference** [S65, S66]:
  - recent models and families as a thumbnail grid or a list;
  - search, filters by date and type, and pinning;
  - a version column; files from other versions greyed out so they are not upgraded by accident;
  - a switch back to the old page for people who dislike change.
- **Dlubal moved project management into a separate hub** [S1, S2]. It holds projects, model templates, reusable blocks, connection templates, scripts and the licence account, and can stay open as its own window. It is powerful but heavy: a second application just to find a file.
- **VS Code's welcome page** has Start (new / open), Recent, and walkthroughs. A checkbox controls whether it appears at start-up, and it can be reopened from Help [S71].
- **Robot starts by asking what you want to build** [S42]. Picking a structure type from the start panel loads a layout made for that job.
- **SAP2000 has no real start page.** New Model is a dialog with template pictures (blank, grid only, beam, trusses, frames, slab, shells, stairs, tanks and more). You can start from a previous file to inherit its units and definitions, and project information is reached from the same dialog [S24].
- **Midas's start page mainly links to the vendor website** [S64]. That is a marketing surface, not a working one.

### What is clumsy
- Start pages filled with marketing and online news that slow down or hang start-up when offline. STAAD warns that a long recent list slows start-up [S39].
- Recent lists without thumbnails or context. "Building_v7_final2" tells you nothing.
- A separate project-manager application (Dlubal) for something that should take one click.
- New-model dialogs that set units forever. In SAP2000 the start units become the model's base units [S24].

### Recommendation for Keystone (missing today)
**Build a Home page.** It is the full workspace when no model is open, and is also reachable from File › Home and with Ctrl+Shift+H. **Priority High, effort M.** The detailed design is in section (a) at the end.

Also:
- **File › Open recent submenu** (10 entries, same data as Home) and **drag-and-drop of `.ksm` files** onto the window. High, S.
- **"New from an existing model":** copy standards, units, materials, sections, load patterns and combinations, but no geometry. This is the SAP2000 idea that offices use for their house standards [S24]. Medium, S.
- **Office templates:** save any model as a template (definitions plus optional geometry) into a user template folder that Home lists. Medium, S.
- **Windows taskbar jump list** with the recent models. Low, S.

---

## 2. Model setup: units, standards, grids, storeys, templates

### What the best programs do
- **Standards decided up front.** RFEM's new-model base data has a standards tab. One choice (code family plus national annex) drives:
  - the combination wizard and load wizards;
  - the material and section defaults;
  - the design codes.

  The same dialog sets gravity, which way Z points and tolerances, and can be reopened at any time from the navigator [S3, S4].
- **Grid and level wizards.** Tekla Structural Designer has wizards for rectangular and radial grids [S51] and a construction-levels dialog.
  - You can insert a level above or below another and give a height or a storey spacing.
  - You can also create a level in 3D from a picked point [S52].
- **Grid-only start.** SAP2000's grid-only option opens a quick grid form and you draw from there [S24].
- **Similar-storey drawing.** ETABS's status-bar control switches drawing between one storey, similar storeys and all storeys [S34]. This is one of the most loved building-modelling features.

### What is clumsy
- Units that cannot be changed later without confusion. Mixed SI/US naming.
- Grids typed as absolute coordinates instead of spacings (Keystone fixed this in T-D).
- Setup dialogs that ask everything before the engineer has seen anything.

### Recommendation for Keystone
Keystone already has the standards choice (T-A), the grid table with spacing patterns (T-D), floors/storeys, similar floors for select/assign, and templates. The gaps are flow and presentation:
1. **Turn New model into a three-step sheet with a live preview** on the right. **High, M.**
   - Step 1, Project: name, standards, units preset with an override.
   - Step 2, Geometry: blank, grid only, template.
   - Step 3, Grid and storeys: spacing patterns, storey heights.

   The preview is a small 3D sketch of the grid and storeys that updates as you type. The last-used standards and units are remembered, so most new models take one click.
2. **Show the active standards and units as a status-bar chip** ("EN 1990 · NA: — · kN, m"). Clicking it opens base data. **Medium, S.**
3. **Similar-storey drawing switch in the status bar.** Keystone has similar floors for select/assign; extend it to drawing in plan views. **High, S–M.**
4. **Template gallery with parametric previews.** Each template card shows a sketch, and its form updates the sketch live (bays, spans, storeys, sections). **Medium, M.**

---

## 3. Modelling: drawing, snapping, on-canvas editing, copy and array, selection, undo, keyboard input, command search

### What the best programs do
- **Command search that also runs commands.** SCIA replaced its old command line with a search box in a fixed spot at the top centre [S54, S55, S56]:
  - Space jumps into it; a few letters find a command; Enter runs it.
  - A "where is it" action opens the menu and highlights the command, so search also teaches the menus.
  - Found commands can be dragged onto toolbars or given a hotkey.
  - While a command runs, typing goes straight into it.
- **Other search patterns worth borrowing:**
  - Fusion's S key opens a search box at the cursor, plus a personal shortcut box you build yourself [S68].
  - VS Code's palette covers every command, fuzzy-matches, keeps recently used commands at the top, and shows each command's shortcut [S70].
  - Blender's F3 search lists where each match lives in the menus [S74].
  - Grasshopper's double-click search places a component at the cursor, ranked by relevance, and can take an initial value after "=" [S73].
- **Typed values while drawing.**
  - SketchUp's measurement box: start a line, set a direction with the mouse, then just type the length (no click into a field) and press Enter. "3000,4000" sizes a rectangle [S77].
  - Rhino repeats the last command on Enter or Space, autocompletes command names and keeps a command history [S72].
- **Editable temporary dimensions.** In Revit, selecting an element shows dimensions to the nearest references. Click the number, type a value, and the element moves. The references can be dragged to another grid line, and a temporary dimension can be made permanent [S67].
- **Rule-based selections that are reused.** RFEM's object selections filter by type and properties (for example "members whose section equals X"). They are saved in the navigator and also used as visibility filters and report filters [S15].
- **Mixed-value multi-edit.** SCIA's properties panel shows "mixed" for values that differ, with a drop-down of the actual values; typing applies to all [S57]. Figma users show the limits: they want "keep each value but change this part" and a stable panel when selecting several instances [S76 forum notes].
- **Undo you can see.**
  - Blender's undo history shows the current state and lets you jump to any point.
  - "Adjust last operation" reopens the parameters of the command just run (for example change the array count after the fact) without undoing by hand [S75].
  - Fusion's timeline shows the model's history as editable steps [S69].
- **Status bar as a drawing aid.** RFEM's status bar shows hints on the left, snap / grid / object-snap / guide toggles in the middle, and the coordinate system and pointer position on the right [S6].

### What is clumsy
- Modal dialogs for every small change. You must close the dialog to see the model.
- Commands only in deep menus. SAP2000's learning curve is the complaint repeated most often in engineer feedback (Keystone's `engineer-feedback.md`).
- Copy and array tools that ask for vectors instead of picking points on the model.
- Selection that is lost after a command, with no "previous selection".

### Recommendation for Keystone
1. **Command palette** (Ctrl+K, and also Space when the viewport has focus). **High, S–M.** Keystone's single `Command` table (label, tooltip, shortcut, icon, enabled) makes this cheap.
   - It is one search box centred near the top, listing results with icon, label, menu path (as small text) and shortcut.
   - Recently used commands are listed first, and disabled commands show the reason.
   - A "show in menu" action on each result opens the menu and highlights the item.
   - Search scopes by prefix: `>` commands (default), `@` objects by label (reuses find by label), `#` tables, `?` help topics, `=` a quick calculator (formulas already exist).
   - Once a command is running, typing goes into the command bar.
2. **Typed input next to the cursor while drawing.** **High, M.**
   - A small panel at the cursor shows length and angle (or dX/dY/dZ). Typing a number fills the active field, Tab switches field, Enter commits. Mouse direction plus typed length works like SketchUp [S77].
   - Enter or Space with no command repeats the last command (Rhino [S72]).
   - It uses the existing point command bar internally, so it is one input path with two views.
3. **Editable dimensions on the selected object** (frames and joints in plan and elevation). **Medium, L.**
   - Show the length and the distances to the nearest grid lines; click a number, type, and the object moves or stretches.
   - Dragging the reference end picks another grid line.
   - Keystone already has dimension objects and a measure tool to build on.
4. **"Adjust last operation" panel** for Replicate, Divide, Extrude and Move. After the command, a small panel in the corner keeps its parameters editable and re-applies them as one undo step. **High, M.**
5. **Selection bar** always visible (in the status bar or above the viewport):
   - object-type filter toggles (joints, frames, areas, loads, dimensions);
   - previous selection (Ctrl+Shift+Z-style recall);
   - "select similar" (same section / material / storey / load);
   - the count selected.

   Keystone has selection rules, select-by, named sets and lasso; this makes them reachable without menus. **High, S.**
6. **Saved selections reused as visibility and report filters.** Selection rules already exist; wire them into partial views and the report editor (as RFEM does [S15]). **Medium, S–M.**
7. **Undo history panel with names and object counts** ("Replicate 12 frames ×3"). Keystone has the clickable history; add counts and a "selects affected objects" hover. **Low, S.**
8. **Shortcut editor and cheat sheet** (Options › Keyboard). Keystone plans custom shortcuts in P9-5. Show conflicts, export and import, and print a cheat sheet. **Medium, M.**

---

## 4. Properties and assignments

### What the best programs do
- **Panels over pop-up dialogs.**
  - SCIA's properties panel edits what is selected in place, with mixed values [S57].
  - Midas lets you drag a material or section from the tree onto members [S60].
  - Tekla SD's project workspace shows the selected element's properties next to the tree [S45].
- **Tables as an input method.** SAP2000's interactive database editing lets you pick tables, edit cells (formulas allowed), apply to the model and see it immediately, or round-trip to Excel [S25, S26]. CSI warns that renaming objects in that grid creates new objects [S25]. That is a trap to avoid.
- **Navigator status.** RFEM colours navigator items to show invalid (red) and unused (blue) objects (Keystone's `rfem6-inventory.md`). Ansys Mechanical puts a small status mark on every tree item: OK, under-defined, needs update, solved / not solved [S78]. You see at a glance what blocks the run.

### What is clumsy
- Assign dialogs that do not show the current value of the selection.
- No visual feedback after assigning (did it apply to all 40 members?).
- Property dialogs that block the view.

### Recommendation for Keystone
Keystone already has the properties panel with multi-edit and "varies", and the table editor with undo and paste. Next:
1. **The "varies" cell opens a list of the distinct values with counts** ("IPE 300 ×12, IPE 360 ×4"). Picking one selects those objects; typing sets all. **Medium, S.**
2. **Drag a section or material from the navigator onto objects in the view.** Hovering highlights the target, and with a selection it applies to the whole selection. **Medium, M.**
3. **Assignment toast:** after an assignment, a brief, non-modal message in the corner ("Section IPE 300 assigned to 16 frames · Undo"). **High, S.**
4. **Navigator health marks.** A small icon per item: invalid (red), unused (grey/blue), out of date after an edit (amber dot on Results), not analysed. A summary line at the top of the navigator ("2 problems") opens the model check. **Medium, S–M.**
5. **Colour by assignment while the assign dialog or properties panel is open.** For example, while editing releases, show release symbols; while editing sections, colour by section. **Medium, M.**

---

## 5. Loads: wizards, visualisation, checking

### What the best programs do
- **Wizards whose loads stay linked to the generator.** RFEM's load wizards turn area loads into member loads and apply snow, wind and moving loads [S13, S14].
  - Generated loads show over their defining objects and can only be edited by reopening the wizard.
  - "Disconnect" turns them into ordinary loads [S13]. Keystone already copies this idea (Disconnect for generated loads).
- **Load takedown you can see before analysis.** Tekla SD can decompose slab loads onto beams before running, and show the decomposed loads with or without values [S50].
- **Loads equal reactions.** Tekla's loading window lists, per case and combination, the total load and the total reaction, with a pass status when they agree [S49]. Keystone already shows Σ loads = Σ reactions (T-J).

### What is clumsy
- Showing loads one pattern at a time only, with no way to see a combination's factored loads (Keystone's own U7).
- Load arrows that overlap into a hedgehog with unreadable values.
- No quick way to ask "which members carry this load?"

### Recommendation for Keystone
1. **Load view toolbar** above the viewport when load display is on. **High, M** (U7).
   - Pick a pattern, case or combination (combinations show factored loads, scaled together).
   - Toggles for values, units and arrow scale, and a filter by load type.
   - Arrow scaling is set per load type so small loads still show.
   - Labels avoid overlaps the same way design-ratio labels already do.
2. **Load summary panel** (docked, beside the tables): per pattern, the total in X/Y/Z and the centroid, plus per storey for buildings. After analysis it adds reactions and the difference, with a green or red mark. **High, S–M.**
3. **Hover a load to see its source** (pattern, generator, area it came from). Click opens the generator. **Medium, S.**
4. **Floor load takedown preview** (tributary areas coloured, loads on beams) before analysis, using the existing floor-load areas. **Medium, M.**

---

## 6. Analysis: running, progress, warnings, checks before the run

### What the best programs do
- **Checks before the run, at chosen depth.** RFEM's plausibility check has three levels [S16]:
  - completeness only;
  - with warnings (for example coincident nodes);
  - statistics only (dimensions, weight, counts).

  It can generate the mesh, and its errors can be fixed in a table.
- **A live progress view.** RFEM's progress window shows a convergence chart while the solver runs, and the chart can be reviewed after the run [S17].
- **Run logs.**
  - ETABS's run log lists times, solver, model size and warnings with suggested checks [S32].
  - CSI's analysis message log is kept as a table with type, case and operation [S31].
  - SAP2000 locks the model after analysis [S28]. Model Alive re-analyses after every change, which is useful for small models [S27].
- **Messages beside progress.** Midas's message window shows progress and errors together [S60].

### What is clumsy
- "Structure unstable or ill-conditioned" with no objects named (CSI forums, `engineer-feedback.md`). Keystone already solved most of this with U2 messages that name and link their objects.
- A run log you have to dig for; messages that scroll past.
- Locking the model after analysis with no clear way back (see `engineer-feedback.md`).

### Recommendation for Keystone
1. **Run panel** in place of a bare "Run". It is a docked or floating panel with **High, M**:
   - cases to run, with checkboxes and their last run state;
   - a quick model check run automatically first. Errors block the run with a "Show" link; warnings go on a "Run anyway" line;
   - a progress row per case (assembly, factorisation, modes, combinations) with time, and a cancel button;
   - when done, a summary: equations, time, peak memory, Σ loads vs Σ reactions per case, the first natural periods, and the count of messages by severity. Each message has the existing Select / Open buttons.
2. **Stale-results indicator:** after any edit, result views get a subtle "out of date" stripe and the status bar shows "Results out of date · Run (F5)". This is better than SAP-style locking. Offer optional locking (planned P9-5) for review sessions. **High, S.**
3. **Model Alive switch** (re-run linear static after each edit), limited to small models by an equation-count threshold, with a clear indicator. Planned for P9-5; keep it opt-in. **Medium, M.**
4. **Messages panel as a dockable tab** (not only a window), keeping messages across runs with a timestamp and a run number (as CSI does [S31]). **Medium, S.**

---

## 7. Results: diagrams, contours, animation, values on hover, linked tables, filters, cuts, combinations, comparison

### What the best programs do
- **A pointer that reads a member diagram.** RFEM's member result diagram reads values at the pointer position; you can type an x-position and lock the pointer there. A switch toggles the true diagram against smoothed ranges [S8, S9].
- **Result sections.** RFEM's result sections are temporary or saved planes or lines that cut surfaces and draw diagrams along the cut [S18]. SAP2000's drawn section cuts show integrated forces that refresh after moving the cut [S29].
- **Results in hover tooltips.** STAAD.Pro's structural tooltips show input or results for the object under the cursor for the active case. You choose which items appear and how long the delay is, and envelopes are available [S41].
- **Tables linked to the view.** In RFEM, picking a result-table row marks the object in the model, and the reverse [S20]. CSI tables can be filtered by case and pattern [S26].
- **Design results as data.** Robot shows short results and a messages tab, then a detailed per-member view and a full calculation note [S43, S44].

### What is clumsy
- Rainbow contour palettes that invent boundaries and fail for colour-blind users (about 8 % of men) [S84].
- Results only in modal windows (SAP2000's right-click diagram window covers the model).
- Comparing two cases needs two windows set up by hand.

### Recommendation for Keystone
Keystone already has diagrams, contours with a legend, mode animation, section cuts, result lines, a results tree, extremes and labels. Next:
1. **Hover readout everywhere** in result views. **High, M.**
   - The value under the cursor appears as a small label at the cursor: the member diagram value at that x, the contour value at that point, the joint displacement.
   - Click pins a probe (a numbered marker with a label) and Esc clears it. Pinned probes are listed in a small panel and can be sent to the report.
   - Shift+click on a member opens an inline diagram strip under the view (not a modal window). It has a slider for x, typed x, and lock, like RFEM's locked pointer [S8].
2. **Result comparison mode:** split the active window into two synchronised cameras (case A | case B, or A − B as a difference contour with a diverging palette). The tiled windows already exist; add camera linking and a difference result. **Medium, M.**
3. **Perceptually uniform palettes.** **High, S.**
   - Sequential default (viridis or cividis family) for magnitudes, diverging (blue–white–red, colour-blind safe) for signed values.
   - Rainbow kept only as an option, with steps (banded) rather than smooth.
   - The legend shows units, the extremes with their objects (click jumps there) and the number of bands.
4. **Result filter:** "show only where |value| > x", or the top N members, dimming the rest. Combine it with saved selections. **Medium, S–M.**
5. **Animation controls** (play/pause, speed, scale, loop) as a slim bar over the viewport, plus GIF/MP4 export (P9-2 video export). **Medium, M.**
6. **Linked result tables:** clicking a row frames the object; a "follow selection" toggle filters rows to the selection; a "visible only" toggle. **Medium, S** (sync exists for model tables).

---

## 8. Design: overview, drill-down, optimisation, what-if

### What the best programs do
- **A status view before ratios.** Tekla SD's review view colours each member by design status: error, out of scope, fail, warning, pass, not yet designed [S46].
  - A separate ratio view uses up to ten user-set colour bands, which may go above 1.0 [S47].
  - A third view shows span-to-depth ratios.
- **Drill-down from the table to the formulas.** RFEM colours design ratios along members, and a table row opens the design details [S19]:
  - formulas with an option to show intermediate steps;
  - checks named by limit state and clause.
- **Interactive design and what-if.**
  - ETABS: right-click a member while design results are shown, change overwrites, and see the new ratios and a detailed report for a chosen combination and station [S35, S36].
  - Tekla SD interactive concrete design: change bars, see the effect, accept or cancel [S48].
- **Group results in two depths.** Robot's code-group verification gives short results and full notes [S44].

### What is clumsy
- Ratio colours without a "not designed / out of scope" state. Grey members look like "fine".
- Check sheets that are pages of text without structure, and no link from a clause back to the model.
- Optimisation as a black box.

### Recommendation for Keystone
Keystone has ratio colouring, check sheets with traces and clauses, member sets, optimisation and an interaction diagram. Next:
1. **Design overview panel** (docked):
   - counts by status (fail / warning / pass / not designed / not supported, with the reason);
   - a histogram of ratios;
   - the 20 highest members (click selects and frames);
   - a filter by code, member type and storey.

   The view colours status first, and the legend switches to ratio bands that users can edit (default bands like 0–0.5–0.8–0.95–1.0–above, with the fail colour reserved for ratios above 1). **High, M.**
2. **Check-sheet structure:** a collapsible tree (limit state › check › clause) with the governing check opened, each line showing formula › substituted values › result › clause. Toggle "summary / full". Copy as text and send to the report. **High, M** (traces exist; this is presentation).
3. **What-if in the check sheet:** a section drop-down (and bars for concrete) at the top of the sheet. Changing it re-checks the member at once with the current forces and shows old against new ratio. "Apply" writes it as one undo step and marks results out of date (a re-analysis is needed for stiffness changes, said plainly). **High, M.**
4. **Optimisation log:** each iteration's changed members and the governing ratio, shown as a small chart. **Medium, S.**

---

## 9. Reports

### What the best programs do
- **Live reports.**
  - RFEM's printout report runs beside the model and updates as the model changes. Graphics are sent from the view, and report setups are saved as templates that can be copied between computers [S10, S11, S12].
  - SCIA's engineering report has live pictures with a validity status (current or out of date). Selected reports can be regenerated automatically after each analysis [S58, S59].
- **Tables chosen once and reused.** CSI's choose-tables form selects tables for display, print and export with filters by case [S26].

### What is clumsy
- Reports that go stale without telling you.
- Graphics that are screenshots instead of re-renderable views.
- Report setups that cannot be reused across projects.

### Recommendation for Keystone (report editor in progress, P9-1)
1. **Every report item stores its recipe, not its output.** That means a table set plus filter, or a saved view plus result plus selection. The item shows a "current / out of date" badge, and Refresh rebuilds it. **High, L** (part of P9-1).
2. **"Add to report" in every context menu** (view, table, check sheet, probe). It goes into the current chapter with a brief confirmation. **High, S** once the report exists.
3. **Report templates** (chapters, filters, title block from project information) saved to a user folder and listed on Home. **Medium, M.**
4. **Preview at page size** with page breaks shown, and a table of contents updated live. **Medium, M.**

---

## 10. Visual design language

### What the best programs do
- **Dark and light.** RFEM's model background defaults to black. Screen and print colours are kept separately with a sync button, and the dark or light theme is switched in the status-bar area [S22]. Dlubal warns that changing the background can hide objects [S22].
- **Vector icons for high-DPI screens.** Midas moved its icons to vector graphics in 2024–2026 so they stay sharp on high-DPI screens [S62, S63]. Keystone's icons are already procedural vectors: an advantage.
- **Phase-based layouts.**
  - STAAD.Pro organises the whole UI by workflow phase (modelling, post-processing, design, reports). The workflow panel can be unpinned once learned [S40].
  - Robot uses predefined layouts per task [S42].
  - SCIA 24 added UI templates (predefined layouts) [S54].
- **Hide the chrome.** Figma's UI3 has resizable, collapsible panels and a "minimise UI" switch that gives the whole canvas to the work; the properties panel comes back when you select something [S76].
- **Platform type guidance.** Windows asks for one font, a fixed type ramp, nothing below 12 px, and semibold for titles [S81, S82].
- **Contrast.** WCAG asks 3:1 for control outlines, focus rings and graphical parts [S83].

### What is clumsy
- Saturated toolbars with dozens of tiny multicoloured icons. Text at 9 points (Keystone fixed this).
- A model-window colour that ignores the theme.
- Selection colours that clash with result colours (yellow selection on a yellow contour).

### Recommendation for Keystone
See section (c) for the full direction. In short: keep light by default with dark as an option (done in P9-1), one accent colour, a model selection colour that never appears in result palettes, a bundled UI font with tabular figures and superscripts, line icons on the existing 20 px grid, compact density by default with a comfortable option, and:
1. **Workspaces:** named dock layouts (Modelling, Loads, Results, Design, Report) switched from a tab strip at the top right. Each remembers its panels and display options. Users can save their own. Uses dock-layout persistence (P9-5; `egui_dock` [S85] or `egui_tiles`). **Medium, M.**
2. **Focus mode** (Tab or F11): hide all panels except the viewport and status bar; the properties panel floats in when something is selected. **Medium, S.**
3. **Extra OS windows** for tables, report and a second model window on another monitor (P9-5). RFEM users move the navigator, tables and report to a second screen [S21]. **Medium, M.**
4. **Accessibility:** contrast tests (already in `theme.rs`), visible keyboard focus, every icon button with a text label for screen readers (egui's AccessKit support), and colour never the only signal (ratio labels and status icons as well as colour). **Medium, S.**

---

## 11. Onboarding and help

### What the best programs do
- **Rich tooltips.** AutoCAD and Inventor show a short tooltip first, then after a delay a longer one with an image or a short video. The delay can be set or the long part turned off [S79, S80].
- **Search that teaches.** SCIA's search shows where a command lives in the menus and links to its help page [S55, S56].
- **Free example models.** Dlubal publishes example models, filterable, tied to free online courses [S23]. CSI's knowledge base has short "watch and learn" videos, tutorials and verification problems [S37].
- **Start-page learning.** STAAD's start page links tutorials and learning paths [S38]. VS Code's walkthroughs are step lists that tick off as you do them [S71].

### What is clumsy
- Help that opens a 500-page manual at its first page.
- Videos that skip steps. CSI itself warns its videos omit steps [S37].
- Tutorials that go out of date because they are separate from the product.

### Recommendation for Keystone (missing today)
1. **F1 context help** opens the help topic for the window, field or command under the cursor (a local, offline HTML help set built from Markdown in the repo, with a search index). Every dialog gets a "?" in its title bar. **High, M** for the mechanism, plus ongoing writing.
2. **Two-stage tooltips:** the short label at once; after about 1 s more, an extended panel with one sentence, the shortcut, and a small diagram where it helps (support types, releases, local axes, load directions are where pictures matter). The diagrams are drawn with the same procedural painter as the icons, so they stay crisp and themed. An option sets the delay or turns the extended part off. **Medium, M.**
3. **Example models in Home** from Keystone's own verification models. Each has a one-paragraph description, the expected hand-calculated values, and "open and run". This doubles as proof of correctness, which engineers value. **High, S.**
4. **Guided first model:** a checklist walkthrough on Home (create grid › draw frames › supports › loads › run › results › design › report) that ticks off as the user does each step in the real UI and highlights the next control. Not a video. **Medium, M.**
5. **"What's new" page** on Home, kept locally per version from the changelog, with links that open the new commands. **Low, S.**

---

## (a) Keystone start page ("Home"): design

**Purpose:** get the engineer into the right model in one click, offline, in under a second. Teach without nagging.

**When it shows**
- At launch, unless the app was started with a file (double-click, command line or drag-drop) or the user turned it off.
- When the last model closes.
- Any time from File › Home (Ctrl+Shift+H), as a page in the main area. Panels such as the navigator are hidden while Home is up.

**Layout** (light theme, uses the same tokens as the workbench):

```
┌──────────────────────────────────────────────────────────────────────────┐
│ Keystone                                  [search models, commands…  ]   │
├────────────┬─────────────────────────────────────────────────────────────┤
│ Home       │ ! Recovered work: "Tower B.ksm" (12 min unsaved)            │
│ Recent     │   [Restore] [Compare] [Discard]          (only if present)  │
│ Templates  │                                                             │
│ Examples   │ Start                                                       │
│ Learn      │ [+ New model ] [Open… ] [From template ] [Import DXF/S2K ]  │
│            │  EN · kN, m  ▾  (last-used standards, units; click = change)│
│            │                                                             │
│            │ Recent                         [grid|list]   [filter ▾]     │
│            │ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐                 │
│            │ │ thumb  │ │ thumb  │ │ thumb  │ │ thumb  │  ← pinned first │
│            │ │        │ │        │ │        │ │        │                 │
│            │ └────────┘ └────────┘ └────────┘ └────────┘                 │
│            │  Tower B    Hall 2     Footbridge Warehouse                 │
│            │  2 h ago    yesterday  3 days     12 Oct                    │
│            │  EN · ✓ run · max 0.92  US · not run …                      │
│            │                                                             │
│ ───────    │ Learn: Guided first model (3/8 done) · Shortcuts · New in   │
│ Settings   │ 0.2 · Help (F1)                                             │
│ v0.2.0     │                                                             │
└────────────┴─────────────────────────────────────────────────────────────┘
```

**Contents and behaviour**
- **Recovery banner** (top, amber), only when recovery files exist (U1 already writes them). Restore / Discard, plus "Compare" to open the recovered copy beside the saved file. It replaces today's start-up prompt and does not block.
- **Start row:**
  - New model opens the three-step New model sheet (section 2). The chip under it shows the last-used standards and units, so pressing Enter creates a model at once.
  - Open… is the system file dialog.
  - From template opens the gallery.
  - Import opens DXF now, and S2K/IFC when P9-3 lands.
- **Recent models** (the core):
  - **Cards:** a 16:10 thumbnail, the file name, its folder (small, shortened in the middle), relative time, the standards chip, and a state line ("not analysed" / "analysed" / "design max ratio 0.92", in the fail colour when above 1).
  - **Hover actions:** pin, show in folder, remove from list, open a copy.
  - **Right-click menu:** also "open without results" (fast) and "copy path".
  - **Missing files** are greyed with "Locate…" and "Remove". A "Remove missing" item sits in the filter menu (STAAD [S39]).
  - **Version guard:** files written by a newer Keystone are marked "newer format" and open read-only after a warning (Revit's grey-out idea [S65]).
  - **Views:** grid or list. The list adds columns for size (joints, frames, areas), standards and modified date, sortable.
  - **Search** filters by name, folder or standards. The top search box also finds commands, so Home doubles as a palette.
  - **Keyboard:** arrow keys move between cards, Enter opens, Delete removes from the list, Ctrl+P pins, and Ctrl+1…9 open the first nine.
  - **Storage:** the list lives in the per-user config (path, last opened, pinned, cached summary). There are 30 entries by default, and pinned entries never age out.
- **Thumbnails:**
  - On every save, render the model offscreen with the existing GPU path: a fixed 3D view (the home view of the view cube), neutral colours, no results, 480×300.
  - Write a PNG to `%LOCALAPPDATA%\Keystone\thumbnails\<hash of path>.png`, and add a small (≤ 40 kB) base64 preview to the `.ksm` workspace section so it travels with the file.
  - The summary (counts, analysed, max ratio) is cached beside it, so Home never parses big models.
  - With no GPU, use the wireframe painter. With no thumbnail, show a generated placeholder (grid symbol plus initials).
- **Templates tab:** a gallery of the built-in templates plus user templates (any model saved as a template). Each card has a sketch and a short description, and opens its parametric form.
- **Examples tab:** the verification models as examples, each with a description, expected values and "open and run".
- **Learn tab:**
  - the guided first model checklist;
  - a printable keyboard sheet;
  - "New in this version" (local);
  - local help (F1 content);
  - links to the website, opened only on click. Nothing is fetched at start-up.
- **Settings:** show Home at start-up (default on), number of recent entries, clear the list, theme.
- **Performance and privacy:** no network at start-up; the page draws in one frame from cached data; opening a model shows progress in the status bar and keeps Home responsive.

**Priority High, effort M** (about 2–3 agent days including thumbnails and tests: recent-list persistence, missing-file handling, keyboard navigation, screenshot tests in both themes).

---

## (b) The 15 highest-impact UX improvements, in order

| # | Improvement | Why it matters | Priority / effort | Status in Keystone |
|---|---|---|---|---|
| 1 | **Home page with recent models, thumbnails, recovery banner, templates, examples** | First impression; daily time saver; today the app opens straight into New model | High / M | Missing |
| 2 | **Command palette** (Ctrl+K / Space): commands with path and shortcut, recent first, "show in menu", object and table search | Biggest single fix for SAP-style learning-curve complaints; cheap thanks to the Command table | High / S–M | Missing |
| 3 | **Hover readout and pinned probes in result views**, plus an inline member diagram strip with a typed or locked position | Engineers read numbers constantly; removes modal diagram windows | High / M | Labels and extremes exist; hover readout to verify (none found in code) |
| 4 | **Typed input at the cursor while drawing**, repeat last command on Enter/Space | Keyboard-first modelling; precision without dialogs | High / M | Point command bar exists |
| 5 | **Run panel**: automatic pre-check, per-case progress, cancel, summary with Σ loads vs reactions, linked messages; stale-results stripe | Trust and speed at the most anxious moment | High / M | Messages with Select/Open exist |
| 6 | **Design overview**: status colours first, editable ratio bands, histogram, top-20 list | Answers "is the building OK?" in one look | High / M | Ratio colours, table exist |
| 7 | **What-if section change inside the check sheet**, and a structured clause tree | Where design time is spent; RFEM/ETABS-level depth with less friction | High / M | Check sheets and traces exist |
| 8 | **Load view toolbar** (pattern / case / combination, factored), load summary panel | Closes U7; catches load errors before analysis | High / M | Partly (per-pattern display) |
| 9 | **Live report items with "out of date" badges** and "Add to report" everywhere | Reports are the deliverable; stale output is the risk | High / L | In progress (P9-1) |
| 10 | **F1 context help and two-stage tooltips with diagrams** | Onboarding without leaving the app | High / M | Missing (user guide is "Planned") |
| 11 | **"Adjust last operation" panel** for Replicate / Divide / Extrude / Move | Removes undo-redo-retry loops | High / M | Missing |
| 12 | **Selection bar**: type filters, previous selection, select similar, count | Selection is half of modelling | High / S | Rules, select-by, named sets exist (menu-only) |
| 13 | **Perceptually uniform, colour-blind-safe result palettes**; legends that jump to extremes | Correct reading of results; accessibility | High / S | Contours with legend exist |
| 14 | **Workspaces** (saved dock layouts per phase), focus mode, extra OS windows | Fits big monitors and dual screens; calmer UI | Medium / M | Planned P9-5 |
| 15 | **Example models from the verification set and a guided first model** | Learning plus proof of correctness, a selling point against black boxes | High / S–M | Verification models exist, not exposed in the UI |

Runners-up: navigator health marks (Medium S–M), similar-storey drawing (High S–M), the three-step New model with preview (High M), assignment toasts (High S), drag-and-drop of sections from the navigator (Medium M), a shortcut editor (Medium M), Model Alive (Medium M), result comparison A | B or A − B (Medium M).

---

## (c) Visual design direction

**Character:** "calm instrument". The UI recedes and the model and numbers lead. Colour is kept for meaning: selection, state, results. Engineers stare at this for eight hours, so it must be low glare, dense but legible, and predictable.

**Palette** (tokens in `theme.rs`, both themes with the same roles):
- **Neutrals:** a cool grey ramp.
  - Light theme: app background #F3F4F6, panels #FAFAFB, fields #FFFFFF, lines #D5D8DD, text #1C1F24 (more than 12:1), weak text #5B6270 (above 4.5:1).
  - Dark theme: background #16181C, panels #1E2126, fields #262A30, text #E6E8EB.
  - **Why:** neutral greys do not tint the result colours, and cool greys read as technical without the blue cast that is RFEM's signature.
- **Accent (UI only):** one deep teal, around #0E7C86 light / #3FB6BF dark, used for focus, active tabs, primary buttons and toggles. **Why:** distinct from the blues most competitors use, so Keystone is recognisable; it holds 4.5:1 on white; and it is not a result colour.
- **Model selection:** a high-visibility orange-amber (#FF9F1A) outline plus a soft halo, and hover a lighter amber. **Why:** it must never appear in a result palette, so the result palettes avoid this hue band, and it works on both black and near-white model backgrounds.
- **State colours** (text and icons, never fills over large areas): error #C2302B, warning #A86200, OK #2E7D4F, info = accent. They are always paired with an icon or shape, never colour alone.
- **Results:**
  - sequential = a viridis/cividis-type ramp for magnitudes;
  - diverging = a blue ↔ light ↔ red ramp checked for colour-blind users, for signed values (moments, stresses);
  - banded by default (7–12 bands) so values can be read from the legend.

  Design ratio uses neutral-to-teal shades up to 0.8, amber for 0.8–1.0, and a strong red-magenta above 1.0, so failures pop even for red-green colour-blind users. A grey hatch means "not designed". **Why:** rainbow maps mislead and exclude [S84], and Tekla-style status-first colouring makes "not designed" impossible to confuse with "pass" [S46].

**Typography**
- **One bundled sans with tabular figures and real superscripts.** Inter or Noto Sans, both under the SIL Open Font License. This fixes the review's missing cm⁴ / cm⁶ glyphs (issue #18). Use tabular (fixed-width) figures in tables, properties and labels so columns of numbers line up.
- **Sizes as in the Phase 9 theme:** small 11, body 13, titles 15.5. Nothing under 11. Semibold, not bold, for headings, following the Windows ramp advice [S81, S82].
- **Numbers:** right-aligned, units in the column header, a thin space before units in labels, and engineering-friendly decimals per unit group (already in the unit system).

**Icons**
- Line icons on the existing 20 px grid with a 1.5 px stroke and rounded joins. They are monochrome in the text colour, plus at most one accent element showing what the command acts on (the new frame in "Draw frame", the load arrow in "Frame load").
- Use structural symbols engineers already read: support triangles, hinge circles, load arrows, grid bubbles. Draw them from our own geometry, never traced from another product.
- Procedural drawing keeps them sharp at any DPI (Midas had to redo its icons for high-DPI screens [S62, S63]) and lets the same painter draw tooltip diagrams.
- Toolbars: fewer, larger targets (28 px buttons) grouped by phase; rarely used commands live in the palette and the menus.

**Density and layout**
- **Compact by default:** 22–24 px rows, 4-based spacing (2/4/8/12/16), a 10 px window margin. A "comfortable" option for touch and laptops (+4 px rows).
- **Fixed, learnable arrangement:** menu and toolbar on top, navigator on the left, viewport in the centre with the view cube top right, properties on the right, tables at the bottom, status bar with hints on the left and coordinates, units, standards and snaps on the right.
- All panels can collapse; focus mode hides them all; workspaces save arrangements per phase.
- **Dialogs:** centred over the viewport (review issue #15), list on the left and fields on the right, a sketch where geometry matters, the footer OK / Cancel / Apply at the bottom right (done).
- **High-DPI:** follow the OS scale (egui pixels-per-point), test at 100 / 150 / 200 %, and keep model line widths in physical pixels so 4K screens do not get hairlines.

**Why this direction:** it addresses what engineers complain about (learning curve, dated UIs, clutter), it keeps the RFEM-like calm the first tester prefers without copying Dlubal's look, it gives Keystone its own visual identity (teal accent, amber selection, line icons), and it is cheap to keep consistent because every colour, size and spacing is a named token already tested for contrast.

---

## Sources

Structural programs: Dlubal RFEM 6 / RSTAB 9
- S1. RFEM 6 manual, Dlubal Center: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000010
- S2. Dlubal wiki, project management (project manager to Dlubal Center): https://www.dlubal.com/en/solutions/online-services/structural-analysis-wiki/000049
- S3. RFEM 6 manual, base data: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000365
- S4. RFEM 6 new model, base data, standards tab (image page): https://www.dlubal.com/en/img/025228
- S5. Dlubal videos on the RFEM 6 user interface: https://Dlubal.com/en/support-and-learning/learning/videos/002898 and https://Dlubal.com/en/support-and-learning/learning/videos/004435
- S6. RFEM 5 manual, status bar: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-5/004194
- S7. RFEM 6 navigator visibility control (image page): https://www.dlubal.com/en/img/055633
- S8. RFEM 6 manual, result diagrams (pointer, lock, smoothing): https://www.dlubal.com/en-US/downloads-and-information/documents/online-manuals/rfem-6/000484
- S9. Dlubal knowledge base, result smoothing: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001818
- S10. Dlubal knowledge base, printout report as a parallel live application: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001683
- S11. Dlubal knowledge base, printout report templates: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001822
- S12. RFEM 6 tutorial, printing graphics to the report: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6-tutorial-structural-analysis/000212
- S13. RFEM 6 manual, load wizards: https://dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000070
- S14. Dlubal knowledge base, load application in RFEM 6: https://dlubal.com/en/support-and-learning/support/knowledge-base/001715
- S15. Dlubal knowledge base, object selections: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001785
- S16. RFEM 6 manual, plausibility check: https://dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000240
- S17. RFEM 6 manual, calculation diagram / convergence: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/003793
- S18. RFEM 6 manual, result sections: https://dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000084
- S19. RFEM 6 design result display: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6-concrete-design/000589 and https://dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6-steel-joints/002151
- S20. Dlubal FAQ, table and graphic selection synchronisation: https://dlubal.com/en/support-and-learning/support/faq/001472
- S21. RFEM 5 manual, tables (docking and undocking): https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-5/004193
- S22. Dlubal FAQs, background colour and dark/light theme: https://dlubal.com/en/support-and-learning/support/faq/005621 and https://dlubal.com/en/support-and-learning/support/faq/005360
- S23. Dlubal models to download (example): https://dlubal.com/en/downloads-and-information/examples-and-tutorials/models-to-download/003418

CSI: SAP2000, ETABS, SAFE
- S24. SAP2000 help, New Model form: https://docs.csiamerica.com/help-files/sap/Menus/File/New_Model.htm
- S25. SAP2000 help, interactive database editing: https://docs.csiamerica.com/help-files/sap/Menus/Edit/Interactive_Database_Editing_Form.htm
- S26. SAP2000 help, choose tables: https://docs.csiamerica.com/help-files/sap/Database_Tables/Choose_Tables_For_Form.htm
- S27. SAP2000 help, Model Alive: https://docs.csiamerica.com/help-files/sap/Menus/Analyze/Model_Alive.htm
- S28. SAP2000 help, locking and unlocking the model: https://docs.csiamerica.com/help-files/sap/Menus/Options/Locking_and_Unlocking_the_Model.htm
- S29. SAP2000 help, drawn section cuts: https://docs.csiamerica.com/help-files/sap/Menus/Draw/Draw_Section_Cuts.htm
- S30. SAP2000 v27.1.0 release notes (list sorting): https://www.csiamerica.com/software/SAP2000/27/ReleaseNotesSAP2000v2710.pdf
- S31. CSI knowledge base, analysis messages log: https://web.wiki.csiamerica.com/wiki/x/1rUe
- S32. ETABS help, last analysis run log: https://docs.csiamerica.com/help-files/etabs/Menus/Analyze/Last_Analysis_Run_Log.htm
- S33. ETABS help, model explorer: https://docs.csiamerica.com/help-files/etabs/Keyboard_Commands_and_Special_Features/Model_Explorer.htm
- S34. ETABS help, drawing beams/columns/braces (similar stories): https://docs.csiamerica.com/help-files/etabs/Menus/Draw/Drawing_Beam_Column_Brace_Objects.htm
- S35. ETABS help, interactive steel frame design: https://docs.csiamerica.com/help-files/etabs/Menus/Design/Steel_Frame_Design/SF_Interactive_Steel_Frame_Design.htm
- S36. ETABS help, display design info: https://docs.csiamerica.com/help-files/etabs/Menus/Design/Display_Design_Info.htm
- S37. CSI knowledge base and videos: https://wiki.csiamerica.com and https://web.wiki.csiamerica.com/wiki/spaces/videos

Bentley STAAD.Pro
- S38. STAAD.Pro help v2024, start page: https://docs.bentley.com/LiveContent/web/STAAD.Pro%20Help-v2024/en/topics/User_Interface/c-stspst_Start_Page.html
- S39. STAAD.Pro help, removing missing files from the recent list: https://docs.bentley.com/LiveContent/web/STAAD.Pro%20Help-v20/en/GUID-BD9314D5-324D-423E-95D0-AD924DE49173.html
- S40. STAAD.Pro help, workflows: https://docs.bentley.com/LiveContent/web/STAAD.Pro%20Help-v13/en/GUID-0E9A64F6-3D80-434E-8A0F-0938278474CF.html
- S41. STAAD.Pro help v2024, structural tooltip options: https://docs.bentley.com/LiveContent/web/STAAD.Pro%20Help-v2024/en/topics/User_Interface/r-stpst-dbox_Tool_Tip_Options.html

Autodesk Robot Structural Analysis
- S42. Robot help, structure type and start layouts: https://help.autodesk.com/cloudhelp/2015/ENU/Robot/files/GUID-3ED2AEB1-A7DB-47A5-BE91-395E73B1AAE5.htm and https://help.autodesk.com/cloudhelp/2015/DEU/Robot/files/GUID-46E4C7AF-43AB-4A5D-A93B-B469055BDF7D.htm
- S43. Robot help, simplified results: https://help.autodesk.com/cloudhelp/2015/ENU/Robot/files/GUID-66D5F2BA-4B32-4BD7-8442-825B93A480BF.htm
- S44. Robot help, code group verification: https://help.autodesk.com/cloudhelp/2015/ENU/Robot/files/GUID-64805C4A-C7C7-4254-ACB2-230C7416D022.htm

Tekla Structural Designer
- S45. Project workspace: https://support.tekla.com/doc/tekla-structural-designer/2025/bas_overview_of_the_project_workspace
- S46. Review member design (status and ratio views): https://support.tekla.com/doc/tekla-structural-designer/2025/rev_reviewmemberdesign
- S47. Custom utilisation ratio bands: https://support.tekla.com/article/is-it-possible-to-add-or-amend-the-ratio-divisions-used-when-viewing-a-ratio-command-on-the-review
- S48. Interactive concrete member design: https://support.tekla.com/doc/tekla-structural-designer/2025/chb_interactiveconcretememberdesign
- S49. Loading window (load against reaction status): https://support.tekla.com/doc/tekla-structural-designer/2025/bas_viewloadstatus
- S50. Decompose panel loads: https://support.tekla.com/doc/tekla-structural-designer/2024/loa_decompose_loads
- S51. Create grid lines (rectangular and sector wizards): https://support.tekla.com/doc/tekla-structural-designer/2020/mod_creategridlines
- S52. Construction levels: https://support.tekla.com/doc/tekla-structural-designer/2025/mod_insertconstructionlevels
- S53. Keyboard shortcuts: https://support.tekla.com/doc/tekla-structural-designer/2025/bas_keyboardshortcuts

SCIA Engineer
- S54. FAQ, old against new interface: https://www.scia.net/en/support/faq/scia-engineer/interface-gui/differences-old-versus-new-interface
- S55. Help 22.0, command search box: https://help.scia.net/22.0/en/tools/gui/scia_spotlight.htm
- S56. FAQ, command search and input panel: https://www.scia.net/en/support/faq/scia-engineer/interface-gui/scia-spotlight-and-input-panel
- S57. Help 24.0, selections against editing of properties (mixed values): https://help.scia.net/24.0/en/modelling/basics/basictools/selections_versus_editing_of_properties.htm
- S58. FAQ, engineering report features (regeneration after analysis): https://www.scia.net/en/support/faq/scia-engineer/output-engineering-report/additional-features-engineering-report
- S59. Help 19.1, report pictures (live pictures, validity): https://help.scia.net/19.1/en/tum/engineeringreport/document_pictures.htm

Midas
- S60. midas Civil GUI features: https://midasuser.com/en/product/civil/features/gui
- S61. Civil NX frameworks configuration: https://support.midasuser.com/hc/en-us/articles/13437262359193-Frameworks-Configuration
- S62. Civil NX 2024 V1.1 release note (vector icons): https://support.midasuser.com/hc/en-us/articles/27909737911065--CIVIL-NX-2024-V1-1-Release-Note
- S63. Gen NX 2026 V1.1 release note (high-resolution interface): https://support.midasuser.com/hc/en-us/articles/51785283785113--GEN-NX-2026-V1-1-Release-Note
- S64. Gen NX framework (start page): https://support.midasuser.com/hc/en-us/articles/29060347338265-Frame-Work

Non-structural reference UIs
- S65. Revit 2025 new home page (IMAGINiT): https://resources.imaginit.com/how-tos/revit-2025-new-home-page
- S66. Revit 2026 home screen (Ascent): https://resources.ascented.com/revit/revit-2026-how-to-make-the-home-screen-work-for-you
- S67. Revit help, temporary dimensions: https://help.autodesk.com/cloudhelp/2023/ENU/RevitLT-DocumentPresent/files/GUID-74FFB00B-FB29-44B7-8FEA-613DBE010AD4.htm
- S68. Fusion blog, the S key: https://www.autodesk.com/products/fusion-360/blog/quick-tip-the-s-key/
- S69. Fusion help, parametric timeline: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-TIMELINE.htm
- S70. VS Code UX guidelines, command palette: https://code.visualstudio.com/api/ux-guidelines/command-palette
- S71. VS Code getting started (welcome page, walkthroughs): https://code.visualstudio.com/docs/getstarted/getting-started
- S72. Rhino guide, the Rhino interface (command line, repeat, autocomplete): https://www.rhino3d.com/docs/guides/modeling/rhino-windows-interface-introduction/
- S73. Grasshopper canvas search (overview): https://www.studiomatrx.org/students/computational-parametric-design/the-grasshopper-canvas
- S74. Blender manual, menu search: https://docs.blender.org/manual/en/3.1/interface/controls/templates/operator_search.html
- S75. Blender manual, undo/redo, undo history, adjust last operation: https://docs.blender.org/manual/id/4.3/interface/undo_redo.html
- S76. Figma help, navigating UI3, and Figma's UI3 design blog: https://help.figma.com/hc/articles/23954856027159 and https://www.figma.com/blog/our-approach-to-designing-ui3/ (mixed-selection limits: https://forum.figma.com/suggest-a-feature-11/nested-property-hidden-with-multiple-selection-27022/index11.html)
- S77. SketchUp forum, typing values in the measurements box: https://forums.sketchup.com/t/beginner-question-set-measurements/190442
- S78. Ansys Mechanical help, tree outline status conventions: https://ansyshelp.ansys.com/public/views/secured/corp/v251/en/wb_sim/ds_Outline_Conventions.html
- S79. AutoCAD LT help, tooltips and extended tooltips: https://help.autodesk.com/cloudhelp/2019/ENU/AutoCAD-LT/files/GUID-0DBFCEE4-2C57-4711-849D-9BE271495CA1.htm (delay setting: https://www.autodesk.com/blogs/autocad/autocad-2017-tooltip-delay/)
- S80. Inventor API, progressive tooltip: https://help.autodesk.com/cloudhelp/2025/ENU/Inventor-API/files/ProgressiveToolTip.htm

Design guidance and libraries
- S81. Microsoft, typography in Windows apps: https://learn.microsoft.com/en-us/windows/apps/design/style/typography
- S82. Fluent 2, typography: https://fluent2.microsoft.design/typography
- S83. WCAG 2.2 non-text contrast (explainer, and W3C Understanding document): https://tabnav.com/academy/wcag/success-criterion-1.4.11 and https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html
- S84. Rainbow colour maps and alternatives (EGU blog, Crameri; Stoelzle and Stein, HESS 2021): https://blogs.egu.eu/divisions/gd/2017/08/23/the-rainbow-colour-map/ and https://hess.copernicus.org/articles/25/4549/2021/
- S85. egui_dock (docking for egui): https://docs.rs/egui_dock/

**Confidence notes:**
- Several vendor pages are for older releases (Robot 2015 help, RFEM 5 status bar and tables, Tekla 2020 grids). The patterns are stable, but exact menus may differ today.
- SCIA pages returned HTTP 403 to direct fetches; their content comes from search summaries of the official pages.
- I found no evidence of a CSI ribbon redesign or dark mode in v26–v27 release notes; the only UI change noted is list sorting (S30).
- No hover result readout was found in Keystone's viewport code. Verify before treating item 3 as wholly new.
