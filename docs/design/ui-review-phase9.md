# UI design review (Phase 9, batch 1)

Status: review done 2026-10-21; the systemic fixes, the per-window fixes marked "fixed", the view cube and View › Set view angles are on the branch of this batch. Open items are listed at the end.

The first tester is a practising structural engineer who prefers RFEM 6. This review looks at the desktop app window by window and fixes what makes it feel unfinished, with one place for the look (`crates/keystone-app/src/theme.rs`) instead of hand-tuning windows. Everything here is our own design: no other program's colours, icons, wording or layouts are copied.

## 1. What engineers like about a calm analysis UI (research, in our words)

From public material on RFEM 6 (Dlubal's online manual and wiki: the interface chapter, "switching views", the view cube FAQ) and general desktop guidelines (Microsoft's dialog button guidance, design-system spacing scales, WCAG contrast):

- **One calm light theme.** Light grey panels, white fields and tables, one accent colour for selection and active states. Colour is kept for meaning (results, errors, selection), not decoration.
- **A fixed layout people learn once.** Menu and toolbar on top, a navigator tree on the left (data, display, views, results), the work window in the middle, tables docked below, properties on the right, a status bar with hints on the left and coordinates / units / snaps on the right.
- **Readable dialogs.** A list of items on the left, the selected item's fields on the right, a sketch of what the numbers mean, the same footer everywhere (OK, Cancel, Apply at the bottom right; Windows puts the affirmative button first).
- **Navigation aids in the work window.** A view cube in the top-right corner: click a face, edge or corner to look from there, drag to rotate, a way back to the default view. An axis triad. Views can also be typed in (angles).
- **General desktop rules that apply here:**
  - one spacing scale (multiples of 4: 2, 4, 8, 12, 16) so gaps repeat;
  - few text sizes (small notes, body, section headings, window titles), nothing under about 10.5 points;
  - labels and fields on a grid (label column, field column);
  - text contrast at least 4.5:1 (7:1 for body text is comfortable), controls that look like controls (a visible outline), disabled states that look disabled but stay readable;
  - consistent button order and placement;
  - empty states that say what to do next; hints close to the field they explain.

## 2. How the review was done

All 409 screenshot tests were rendered before any change (`KEYSTONE_UI_SHOTS=<dir> cargo test -p keystone-app -- --ignored --test-threads=1`, dark theme as the test harness uses) and read window by window: main window and workbench (`wb_*`, `extruded_*`), navigator (`nav_*`), properties (`props_*`), tables (`te_*`), New model and standards (`standards_*`, `02_new_model_dialog`), grid systems (`grid_*`), materials, frame sections (`frame_sections_*`), load patterns / cases / combinations (`load_patterns_01_categories`, `combo_wizard_*`), supports and releases (`supports_dialog`, `releases_dialog`), seismic, wind and snow loads (`seismic_*`, `wind_*`, `snow_*`), analysis messages (`ux_01_mechanism_message`), model review (`review_*`), design windows and check sheets (`design_*`), results display (`mesh_05_m11_contour`, `te_08_results_reactions`), recovery prompt. Then the same after the changes, compared pixel by pixel.

## 3. Issues, by priority

| # | Where (screenshots) | What is wrong | Fix | Status |
|---|---|---|---|---|
| 1 | Every window with notes or hints, the navigator's secondary text, inspector notes (`mesh_01_dialog`, `constraints_02_define`, `standards_01_new_model_eurocode`, `combo_wizard_01_en1990`, `te_08_results_reactions`, `nav_01_data_tree`) | Notes use the toolkit's "small" text at **9 points**: unreadable on a normal screen, and 166 places use it | Small text 11 points in the theme | fixed (theme) |
| 2 | Whole app | No theme of our own: toolkit defaults. In the light theme fields and buttons have no outline (they disappear on the light panels); errors in pure red (255, 0, 0) and warnings in bright orange glare; window titles at 18 points shout | `theme.rs`: named colours for both themes (panel, window, field, stripe, text, line, control outline, accent, warn, error, ok), outlines on fields / buttons / check boxes, softer shadows, 3-point corner radius, title 15.5 points; colours checked for contrast in a unit test (text ≥ 7:1, errors ≥ 4.5:1) | fixed (theme) |
| 3 | Real app start-up | The app follows the OS theme; on a dark OS the tester gets a dark app. The model windows are always black (also in a light app) | Light theme by default (`main.rs`); Options › Colours… offers Light / Dark / As the system; the model window background follows the theme (black in dark, near-white in light) until a colour is chosen there | fixed |
| 4 | Every editing window (`frame_sections_01_drawing`, `grid_01_window`, `constraints_02_define`, `load_patterns_01_categories`) | Footer buttons at the **left**, while generators (combination wizard) put theirs at the right; "Close" also at the left | One footer at the bottom right in the order OK, Cancel, Apply (Close alone at the right); the "Changes not applied yet" / error text at the left | fixed (`widgets/footer.rs`) |
| 5 | Supports, Releases (`supports_dialog`, `releases_dialog`) | The window grows by a few pixels on every frame until it fills the workspace (a vertical separator in a row takes all the height offered, and the note under the row pushes the window further): a tall, mostly empty window, and typing into it while it grows can be lost | `widgets::two_columns`: two columns with a rule as tall as the taller column | fixed for both |
| 6 | All windows | Window margin 6 points: content touches the frame | 10 points | fixed (theme) |
| 7 | Frame sections, Materials (`frame_sections_01_drawing`) | The buttons under the list (Add section, Section Designer…, Add from library…, Import…, Copy, Delete) have ragged widths | `widgets::ListButton`: buttons as wide as the list column | fixed |
| 8 | Status bar (every screenshot) | "kN, m, C ▾ Units": the label comes after its box | "Units kN, m, C ▾", label weak | fixed |
| 9 | Frame sections, time functions, properties panel | Three dots "..." and ">" in "Import from CSV...", "Choose file...", "Define > Shell sections..." where the rest of the app uses "…" and "›" | Same characters everywhere | fixed |
| 10 | 3D windows | No view cube; orientation only from the small triad | View cube (section 4) | fixed (new) |
| 11 | View menu | Set view angles… listed as "Planned" | The window (section 5) | fixed (new) |
| 12 | Result and design legends (`mesh_05_m11_contour`, `design_08_check_sheet_beam`) | Would sit under the new cube in the top-right corner | Panels at the top right move left of the cube in 3D windows (`view_cube::panel_rect`) | fixed |
| 12a | New model (`02_new_model_dialog`, `standards_01_new_model_eurocode`) | Next › / Create at the left, unlike every other footer | Same footer row at the bottom right | fixed |
| 12b | Properties panel with a joint selected (`te_*`) | One long unit note ("Spring: … Mass: …") sets the panel's width; with readable small text it grew 43 points and the docked table editor's tab bar lost its last tab behind "Collapse" | The note on two lines | fixed |
| 13 | Model review (`review_01_window`) | Round-off noise in the equilibrium messages: "moments … 0.0000000000004657 kN-m", "forces 0.000000000001237 kN" (residuals of 1e-13 shown as numbers) | Treat residuals below ~1e-9 of the load scale as 0 in `keystone-session/src/review/equilibrium.rs` (text only) | fixed (batch 3: `round_off` in `equilibrium.rs`, values and text) |
| 14 | Model review | Category headings in saturated red / orange / green; FAIL / WARN badges were 9 points (now 11) | Use the theme's error / warn / ok colours | open |
| 15 | All dialogs | Windows open at the top left of the workspace, over the navigator; a calm UI opens dialogs centred over the work window | Default position centred in `util::dialog` | fixed (batch 3: `util::dialog` centres a new window over the workspace once egui has sized it; a window opened while another is where it would go opens beside it (or both tile from the top left); tool windows used with clicks in the model (Measure, Object information) use `util::dialog_placed`) |
| 16 | Seismic, wind, snow previews (`seismic_01_asce7_preview`, `wind_01_asce7_preview`) | Numeric columns are left-aligned and carry the unit in every cell | Right-align numbers, unit in the header | fixed (batch 3: `widgets::num_cell` / `num_header`) |
| 17 | Generators and design preferences (`seismic_01_asce7_preview`, `design_04_ec3_preferences`) | Verb buttons sit in the body (Generate in the middle of the right column; Close next to a note) instead of a footer | The same footer row (`widgets::footer_row`) with Generate / Close at the right | open (T-K open item: generators edit live) |
| 18 | Frame sections properties (`frame_sections_01_drawing`) | "cm^4" next to "cm²": the UI font has no superscript 4 or 6 | Bundle a font with ⁴ and ⁶, or draw the exponent | fixed (batch 3: DejaVu Sans Condensed as the last fallback font; labels cm⁴, cm⁶) |
| 19 | Other rows with a vertical rule (frame sections, grid systems, materials, seismic, wind, snow, earth pressure) | Same fill-height rule as #5; stable today because nothing follows the row, but fragile | Move them to `widgets::two_columns` | open |
| 20 | Analysis messages (`ux_01_mechanism_message`) | Cause and fix lines are italic grey blocks; the severity is a coloured word only | A small severity icon, cause and fix as labelled rows | open |

## 4. View cube (decision)

- **Where:** top-right corner of every **3D** model window (100-point square; the cube's side is 50 points). Plan and elevation windows do not show it: their direction is fixed by the view plane, and the axes triad (bottom left) already says which way the axes point. It is also hidden while flying through the model and in windows too small for it. Options › Colours… and the navigator's Display tab ("View cube (3D windows)") turn it off for all windows.
- **Names in the project's axis convention (Z up):** Top +Z, Bottom −Z, Front −Y (the side the XZ elevation is seen from), Back +Y, Right +X (the side of the YZ elevation), Left −X. A face click gives exactly the angles of the plan / elevations (`ViewPlane::camera_angles`); straight down the yaw is −90° (X right, Y up, as in a plan).
- **Regions:** each face is split 3 × 3 (the outer 22 % of each side belongs to the edges and corners), so there are 26 targets: 6 faces, 12 edges (views from between two sides), 8 corners (three-quarter views). The hovered region is filled with the accent colour, across faces for edges and corners, and named in a tooltip ("Top front right corner: look along −X +Y −Z").
- **Buttons:** home (the default three-quarter view from the front right, zoomed to fit) at the top left of the square, turn 90° left / right at the bottom.
- **Interaction:** a click turns the camera over a quarter of a second (instant when animations are off, as in the tests); a drag on the cube orbits the view. The cube is a widget above the model window, so the pointer over it does not hover, pick or box-select the model, and a press on it activates its window.
- **Code:** `viewport/view_cube.rs` (hit test → `CubeRegion` → camera angles, drawing, turn animation); unit tests cover face / edge / corner hits from several directions, every visible region being clickable, the standard angles and the short way round.

## 5. View › Set view angles…

Plan angle (azimuth of the eye from +X towards +Y), elevation (−90° … 90°), projection (parallel / perspective with field of view), presets (four three-quarter views and the six sides), and a plan + side sketch of where the eye is. The camera keeps Z up, so there is no roll. The window edits a copy (OK / Cancel / Apply, "Changes not applied yet"); while nothing is typed in, its fields follow the active window's view. Applying to a plan or elevation window turns it into a 3D window. Code: `views/angles.rs`.

## 6. The theme in short (`theme.rs`)

- Spacing tokens 2 / 4 / 8 / 12 / 16, grid gaps 12 × 5, window margin 10; row spacing stays 3 points (long panels such as the concrete design overwrites must still fit on a 900-point screen).
- Text: small 11, body 13, monospace 12.5, titles 15.5; section headings are strong body text with 6 points above (`theme::section_heading`), notes are small weak wrapped text (`theme::hint`).
- Colours: `theme::LIGHT` and `theme::DARK` with the same roles; `theme::colors(ui)` for code that draws.
- `theme::apply` changes only the fields it names, so the test harness's settings (no animations, no blinking cursor) stay. The screenshot tests run in the dark theme (the harness default), so the recorded baseline stays comparable; `tests/view_cube.rs` adds light-theme screenshots (`light_01_main_window`, `light_02_frame_sections`, `light_03_set_view_angles`).
