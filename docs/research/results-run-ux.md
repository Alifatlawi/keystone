# Results, run panel and design overview: UX research

Date: 2026-10-21. Web research for the results/run/design batch. It extends `ux-benchmark.md` sections 6–8 and (c) and does not repeat them. Everything here is in our own words. Hex values are palette data from the named open sources (licences in §4.5). Items marked **(unverified)** come from tutorials, forum posts or memory and not from official documentation.

---

## 1. Values on hover, pinned probes and the member diagram window

### How RFEM does it (preferred UX)
- **Member result diagram window.** You pick one or more members, and a separate window shows one diagram per result type chosen in its own navigator: deformations, internal forces, stresses, strains, support forces [1, 2].
  - The member numbers sit in the upper-left corner and can be edited in place [1].
  - Moving the mouse along the diagram reads the values at the current x. The x is measured from the member start and shown in the upper-right corner. You can type an x, and a "fixed" check box locks the pointer there [1].
  - A side panel lists the values at the member ends, at the extremes and at the division points. A "maximum values only" switch cuts the list down to the extremes. Another toolbar switch shows or hides the vertical ordinate lines at the maxima [1, 2].
  - Smoothing: a switch toggles the true diagram against smoothed ranges. The ranges are defined in a table and can be constant or linear, for example to round off moment peaks over supports [2, 3].
- **Values in the main view** come from the Results navigator. You choose which values appear on members and surfaces, with options for the result symbol, the grid or mesh point number, and a label frame or background. A filter can hide values inside a band (for example |m| < 50 kNm). User-defined surface result points add your own probe locations [4, 5].
- I found no official RFEM 6 page that describes a hover tooltip carrying result values **(unverified either way)**. RFEM leans on placed labels and the diagram window rather than on transient tooltips.

### How SAP2000 / ETABS do it
- With force diagrams shown, right-click a frame to open a per-object diagram form. It repeats the case/combination selector, the step or envelope choice, and the result type and component [6].
  - "Scroll for values": dragging across the plots reads the values at that station, or you type a location.
  - "Show Max" jumps to the station with the largest absolute value; I-end and J-end buttons jump to the ends. No values are given inside end offsets [6].
  - From experience, the frame form stacks several panels: equivalent loads, resultant shear, resultant moment, and deflection with absolute/relative options **(unverified; not in the public help we reached)** [7].
- The window is modal-feeling and covers the model (already noted in ux-benchmark §7).
- STAAD-style hover tooltips with a chosen set of result items exist in other programs (ux-benchmark S41).

### What engineers expect in a member diagram readout
- The case/combination (or envelope max/min) is visible and can be switched without closing the window.
- Components:
  - N (axial), Vy/Vz (V2/V3), T, My/Mz (M2/M3);
  - local deflections uy/uz, plus the absolute or relative-to-chord choice.
- For each component: the value at the pointer x, the max and min with their x, and the end values.
- x shown in length units and as x/L.
- Units in every header. Sign convention stated (tension positive, sagging positive, and so on).
- Copy to the clipboard or the report.

### Recommendation for Keystone
1. Hover label in result views:
   - one line per active component, for example "M3 = −142.6 kN·m @ x = 2.35 m (0.47 L)";
   - for contours: the contour value and the element/point ID;
   - for joints: u, θ and the reactions when it is a support.

   Delay about 300 ms. It never covers the cursor tip (offset down-right, per [16]).
2. Click pins a numbered probe and Esc clears probes. The probe list goes in a small panel with columns ID | object | x | component | value | unit, and "Send to report".
3. Member diagram strip (docked, not modal), RFEM-style:
   - stacked plots N, V2, V3, T, M2, M3, plus deflection;
   - a shared x cursor, a typed x and a "lock" check box;
   - Max/Min/Ends jump buttons, and a case selector plus an envelope toggle at the top;
   - the values table on the right: x | N | V2 | V3 | T | M2 | M3 | u2 | u3, right-aligned, units in the headers.
4. Mark max/min on each plot with a small tick and its value. Optionally hide values inside a ±threshold band, like RFEM's filter.

---

## 2. Run panel: checks before the run and the summary after it

### RFEM
- **Plausibility check** (Tools menu or toolbar) at three depths [8, 9, 10]:
  - normal: completeness of entries and correct references;
  - with warnings (the default): also detailed checks such as nodes at identical coordinates;
  - statistics only: a model summary.

  It can also generate the FE mesh. Each message has "Go to table", which jumps to the faulty row [10].
- **Separate model-check tools** [11]:
  - identical nodes, grouped and with a tolerance (useful after CAD import);
  - overlapping lines or members;
  - crossing members that are not connected, which can be fixed with standard nodes (splitting) or node-on-member (no split).

  Dlubal recommends running them first when a model turns out unstable [12].
- **After the run**, the "Summary" table lists, per load case, the sum of loads against the sum of support forces and the global resultants. The deviation in each direction should stay under 1 % (RSTAB 9 manual). A larger deviation points to large stiffness contrasts, insufficient stability or non-convergence [13, 14]. The support-force sign is the force into the support, not the reaction [13].

### SAP2000 / ETABS
- **"Set Load Cases to Run"** form [15]:
  - each case shows its status (Not Run, Could Not Start, Not Finished, Finished) and an action (Run / Do Not Run, per case or for all);
  - you can delete the results of single cases;
  - an option keeps the analysis monitor always visible.
- **The analysis monitor** shows messages as the run progresses and saves them to the .LOG text file [15, 17]. The log carries:
  - the total number of equilibrium equations;
  - numerical-problem warnings with the joint, DOF and diagonal value;
  - "analysis complete" [17, 18].
- **Newer versions** also keep a messages table, more concise than the log [19].

### What a good post-run summary shows
Our synthesis:
- the cases solved or failed, the time per stage and in total, and the number of equations (and the bandwidth or fill-in if cheap);
- warnings and errors counted by severity, each linked to its objects;
- per case: ΣF of loads against ΣF of reactions in X, Y, Z, with the deviation in % (flag it when above about 1 %, after [13]);
- the maximum displacement with its node, and for modal cases the first periods and the mass participation.

### Recommendation for Keystone
1. Pre-run check with three levels, mirroring the RFEM depth idea:
   - Quick: completeness and references; always on and blocking.
   - Standard: adds coincident nodes within a tolerance, overlapping members, crossing unconnected members, zero-length members, free nodes, missing supports or mechanisms (no support in a direction), cases without loads, and unused sections.
   - Statistics: counts, total length, weight.

   Each message names its objects and has "Select" and "Fix" buttons (merge, split, connect).
2. Case list with checkbox, status (Not run / Running / Done / Failed / Out of date), last time and "delete results".
3. Summary card after the run:
   - "12 cases solved in 3.4 s · 4 812 equations · 0 errors · 2 warnings";
   - an equilibrium table per case (ΣFx, ΣFy, ΣFz, loads against reactions, and Δ %);
   - max |u| with its node, and the modal T1..T3 with mass participation.

   Show residuals with the rule in §6.3.

---

## 3. Design overview by status

### RFEM
- **Ratios on members** come from the control-panel colour scale [20, 21]:
  - shown as an envelope of all checks, or by limit state and design type;
  - "without diagram" is recommended for a quick overview of critical areas.
- **Tables "Design ratios by members"** [20, 22]:
  - columns: set (if designed), member, x of the maximum, stress point, design situation, governing loading, check type (cross-section, stability, serviceability), the ratio with a bar, and a description with the clause;
  - filters: governing check only ("Max"), limit-state buttons, user threshold (for example > 0.9);
  - double-click opens the check details with intermediate values [20, 22].
- How RFEM 6 visually marks objects that were not designed or cannot be designed is not documented in the pages we found **(unverified)**.

### SAP2000 / ETABS
- **Steel design display.** Members are coloured by P-M ratio using five user-set break values. The values must be increasing, and the last may be above or below 1.0 [23]. Besides the ratio colours:
  - members whose design procedure differs from the active postprocessor are drawn in the inverse of the background;
  - members not yet designed get a dedicated "not yet designed" colour;
  - members with no computable ratio (for example axial stress above the Euler stress) take the fifth colour [23].
- **The default breaks** are commonly seen as 0.5 / 0.7 / 0.9 / 1.0, coloured roughly cyan → green → yellow → orange → red **(unverified; the help page gives no defaults)** [23].
- **Display options.** The display can show only ratios above a threshold (example 0.90) or only selected frames. Right-click opens the per-member check details [24].
- **"Verify All Members Passed"** reports whether all members passed. CSI documents no count list, so the loop is: revise and re-run until it passes [25].
- **Other programs.** Some reports use a D/C limit of 0.95 rather than 1.0 [24]. STAAD offers user-defined unity-check colour bands [26].

### Recommendation for Keystone
1. **Status first**, with the counts as chips:
   - "Fail 3 · Near limit 11 · Pass 412 · Not designed 7 · Not supported 2 · Error 0";
   - clicking a chip selects and isolates those members.
2. **Ratio bands** with editable breaks. The default breaks are 0.5 / 0.7 / 0.9 / 1.0 plus a "limit" field (1.0 by default, can be set to 0.95). Show the count per band in the legend.
3. **Not designed / not supported** must never share a colour with pass: grey with a dash pattern, and the reason in the tooltip.
4. A "Verify all passed" command answers with counts and a list (better than CSI's yes/no).

---

## 4. Colour-blind-safe palettes

### 4.1 Why
- **Rainbow and jet maps:**
  - they create false boundaries (bright yellow/cyan bands);
  - their lightness is not monotonic;
  - they fail for colour-vision deficiency (about 8 % of men, 0.5 % of women of northern European origin) [27, 28].
- Crameri et al. (2020) show that rainbow and red–green maps distort data, and they recommend perceptually uniform, CVD-readable "scientific" maps [28].
- Okabe & Ito's Colour Universal Design set is the standard qualitative CVD-safe palette [29].

### 4.2 Contrast rules (WCAG 2.2)
- SC 1.4.3: text at least 4.5:1 (large text 3:1) [30].
- SC 1.4.11: graphical objects needed to understand the content (legend swatches, coloured members, status icons) at least 3:1 against adjacent colours [31].
- SC 1.4.1: colour must not be the only cue [32].

### 4.3 Concrete stops (sampled by us from the source data; interpolate linearly in sRGB or better in a linear/OKLab space)

**Sequential, magnitude (viridis, 9 stops, low → high), from matplotlib `_cm_listed` [33]:**
`#440154 #472D7B #3B528B #2C728E #21918C #27AD81 #5CC863 #AADC32 #FDE725`
- 11 stops: `#440154 #482576 #414487 #355F8D #2A788E #21918C #22A884 #42BE71 #7AD151 #BDDF26 #FDE725`

**Sequential alternative (cividis, made for CVD, 9 stops) [33, 34]:**
`#00224E #1A386F #434E6C #61656F #7D7C78 #9A9376 #BBAD6D #DDC858 #FEE838`
- Note: the matplotlib endpoints are #00224E and #FEE838. Some R ports print #00204D and #FFEA46.

**Diverging, signed values (Tol "BuRd", negative → 0 → positive, 9 stops) [35]:**
`#2166AC #4393C3 #92C5DE #D1E5F0 #F7F7F7 #FDDBC7 #F4A582 #D6604D #B2182B`
- Bad/undefined colour: #FFEE99.
- Tol's "sunset" diverging map (11 stops) is `#364B9A #4A7BB7 #6EA6CD #98CAE1 #C2E4EF #EAECCC #FEDA8B #FDB366 #F67E4B #DD3D2D #A50026` (bad #FFFFFF) [35]. Avoid it as the default: its amber stops sit close to Keystone's amber selection colour (#FF9F1A).
- Keep zero exactly on the white midpoint (symmetric limits ±max|v| by default).

**Status set (Okabe–Ito blue/orange plus Tol vibrant red plus neutral grey) [29, 35]:**

| Status | Hex | On #FFFFFF | On #16181C | Deutan sim. | Protan sim. |
|---|---|---|---|---|---|
| Pass | `#0072B2` | 5.2:1 | 3.4:1 | #3B67B1 | #5375B5 |
| Near limit / warning | `#E69F00` | 2.3:1 ✗ | 7.9:1 | #CAB411 | #B9A200 |
| Fail | `#CC3311` | 5.2:1 | 3.4:1 | #897900 | #635706 |
| Not designed | `#8C8C8C` + dash | 3.4:1 | 5.3:1 | same | same |

- How we checked: Machado et al. 2009 full-severity CVD simulation [36] and CIE76 ΔE.
- The smallest pair difference is 43 for normal vision, 28 for deutan (warn vs fail) and 39 for protan. That compares with 18 for the pure Okabe-Ito set that uses vermillion #D55E00 as fail. So #CC3311 is the better fail colour.
- Fail is also darker than warn under every simulation (L* 46 against 71), so lightness separates them.
- Orange is below 3:1 on white. On a light model background, draw status-coloured members with a 1 px dark outline (or thicker lines) and pair every status with an icon or shape.
- **Clash with the amber selection colour.** Keystone's selection amber #FF9F1A is close to warn #E69F00. In design/result views, draw selection as a halo plus outline (not a recolour), or use a non-hue selection style.

**Design-ratio bands** (ours, checked the same way; blue lightness ramp for pass, then a hue jump):

| Band | Colour |
|---|---|
| 0–0.5 | `#9ECAE1` |
| 0.5–0.7 | `#4292C6` |
| 0.7–0.9 | `#08519C` |
| 0.9–1.0 | `#E69F00` |
| > 1.0 | `#CC3311` |
| not designed | `#8C8C8C` dashed |

- The smallest neighbour difference is ΔE ≥ 26 for normal, deutan and protan vision, and 23 for tritan.
- The blues come from ColorBrewer "Blues" [37].

### 4.4 Rainbow
Keep it only as an opt-in "Classic" option, banded (7–12 steps), never the default [27, 28].

### 4.5 Licences of the palette data
- **viridis / cividis (matplotlib data):** viridis is a CC0 / public-domain dedication by Smith and van der Walt (credit appreciated) [38]. cividis is by Nuñez, Anderton & Renslow (PLoS ONE 2018) and is shipped in matplotlib under its BSD-style licence [34, 33]. Embedding the stop values is fine. Credit the authors in the About box.
- **Paul Tol schemes:** Tol's page states no explicit licence; it says the colours may be used as given or interpolated [35]. His reference code is "standard 3-clause BSD" [39]. BuRd/sunset/PRGn are Tol's tweaks of ColorBrewer schemes, so credit both.
- **ColorBrewer:** an Apache-style licence (Brewer, Harrower, Penn State, 2002) [37]. It needs an acknowledgment ("includes colour specifications developed by Cynthia Brewer") and does not allow using the "ColorBrewer" name for the product.
- **Okabe–Ito:** published colour values (2008) [29]. These are facts, and they are widely reused. Cite them.
- **Crameri Scientific colour maps** ("vik", "roma", "batlow"): MIT per the redistributing packages, Zenodo DOI 10.5281/zenodo.1243862 [40]. "vik" is a good alternative diverging map.

---

## 5. Fonts with superscript digits

We checked the font cmaps directly (glyph tables of the actual files, 2026-10-21) for ⁰ ¹ ² ³ ⁴–⁹ (U+2070, U+00B9, U+00B2, U+00B3, U+2074–U+2079), ⁻ (U+207B), the subscripts, −, ·, °, σ, τ, ε, Δ, Σ, ≤ ≥, ×, ⌀ (U+2300), thin space (U+2009) and narrow no-break space (U+202F):

| Font (file) | Missing from that list | Licence |
|---|---|---|
| DejaVu Sans Condensed, regular and bold (already bundled in `data/fonts`) | **none** | Bitstream Vera licence (MIT-like; renaming rules, no stand-alone sale) + Arev notice; DejaVu changes public domain [41] |
| Ubuntu-Light (egui 0.37 default) | ⁻ U+207B, U+2009, U+202F, ⌀ | Ubuntu Font Licence |
| Hack (egui monospace) | subscripts ₀ ₂ ₃ ₄, ⌀ | MIT / Bitstream Vera |
| Inter 4.x (Google Fonts variable file) | ⌀ | SIL OFL 1.1, reserved name "Inter" [42] |
| Noto Sans (Google Fonts variable file) | ≤ ≥ ⌀ | SIL OFL 1.1 |

- fileformat.info's database also lists DejaVu Sans / Condensed and Noto Sans as covering U+2074 and U+2076. Inter is not in that database [43].

**Verdict.** Keep **DejaVu Sans Condensed** as the coverage font. It is already bundled and licensed, and it is the only candidate with full coverage.
- Today it is the *lowest-priority* fallback (`theme.rs`). Ubuntu-Light therefore draws ² ³ ⁴ ⁶ itself, so all of these already render. But ⁻, thin spaces and ⌀ come from DejaVu, with slightly different metrics.
- To get one consistent look, make DejaVu Sans Condensed the *primary* proportional font. A later option is Inter (OFL, has tabular figures) as primary with DejaVu as fallback.
- Noto Sans would need a fallback for ≤ ≥.
- Inter and Noto ship mainly as variable fonts. Check that egui's rasteriser handles them, or use the static instances **(unverified for egui 0.37)**.

---

## 6. Dialog placement, numbers in tables, tiny residuals

### 6.1 Dialog placement (Windows UX guidelines, Win7-era but still referenced) [16]
- Show an owned window first "centred" on its owner. "Centred" means biased upward: 45 % of the free space above and 55 % below.
- On later openings, consider the last position relative to the owner. Modeless dialogs open on top of the owner.
- A contextual window opens near its source object without covering it, offset down-right for a mouse.
- Progress windows go to the lower right of the active monitor.
- Always keep the whole window inside the work area, shrinking it if needed. Save the size, position and monitor when closing.
- Win32's centring style centres on the owner's monitor work area (excluding the taskbar) [44].

### 6.2 Numbers in tables
- Right-align numeric columns and right-align their headers too. Use tabular figures, the same decimals within a column, and the unit once in the header (for example "M3 [kN·m]") instead of in every cell [45, 46, 47].
- Our addition: align on the decimal point when the precision is fixed per column, and use a true minus sign (U+2212) so negative numbers stay aligned.

### 6.3 Tiny residuals (round-off noise)
- Solvers print values such as 4.7E-10 or 1E-14 where the exact answer is zero [48, 49].
- RFEM judges equilibrium by the relative deviation (< 1 %), not the absolute residual [13].
- Recommendation:
  - show a value as "0" (or "≈ 0") when |v| < ε·scale, with ε = 1e-9 and scale = max |ΣF| of that case, or the largest component in the column;
  - give equilibrium as Δ % = |Σloads − Σreactions| / max(|Σloads|, tiny) × 100, rounded to 0.01 %;
  - keep the raw value in the tooltip and in exports.
- Never print "-0". Snap the sign of rounded zeros.

---

## 7. What batch P9-3 (agent B) built from this

- **Hover readout and probes** (`viewport/probes.rs`): in every static result view the value under the pointer is written beside it at once (member force at the pointer's x with "(0.47 L)", contour value at the point as drawn (mesh elements included), joint displacement, support reaction). "Pin values on click" (navigator Results tab) or the P key pins a numbered probe; probes keep their place and follow the result shown. The delayed object tooltip is not shown while the readout is.
- **Member diagrams** (`dialogs/member_diagram.rs`, Display › Member diagrams…, or a double-click on a frame in a result view): the six internal forces in the project's naming plus the deflection, stacked on one x axis, envelope max/min, the pointer reads all strips, a click or typed x locks the position, End i / Middle / End j buttons, a right-aligned table of the values at x with the largest and smallest values and their x. Not modal.
- **Run panel** (`dialogs/run_panel.rs`, Analyze › Run panel…, Ctrl+F5): the model check before the run with Show per issue, "Run anyway" when it finds errors, the cases by kind, a spinner with the time while it runs, and the last run's summary (size, equations, time, P-Delta, Σ loads Z against Σ reactions Z with the difference per static case, flagged above 1 %, the largest displacement with its joint, T1–T3 of each modal case, message counts). F5 still runs at once, unchanged: the check never blocks it (a mechanism must still reach the solver so its message can name the joint).
- **Design overview** (`design/overview.rs`, Design › Design overview…): members by status (fail, near the limit 0.90–1.00, pass, not supported, not designed; frames no design covers count as not designed), Select per status, ratio bands with bars, the 20 highest ratios with Check sheet…; Design › Colour members by status.
- **Palettes** (`keystone-render` `colormap::ContourPalette`, `colours.rs`): contours Classic / viridis / Tol BuRd (signed; the range is made symmetric about zero), design ratios Classic / colour-blind safe (Blues to 0.9, Okabe–Ito orange 0.9–1.0, Tol red above 1.0) chosen in Options › Colours… and saved per user. The classic scales stay the default (what engineers know from other programs); the owner decides whether to switch the default.
- **Font**: DejaVu Sans Condensed (already bundled for reports) added as the last fallback of egui's fonts, so cm⁴, cm⁶, ✕, ≤, ≥, φ render; section property units now read cm⁴ / cm⁶ (also in CSV headers; table import still reads cm^4).
- **UI review leftovers**: dialogs open centred over the workspace (slightly above the middle); numbers right-aligned with units in the headers in the seismic, wind and snow previews; equilibrium round-off below 1e-9 of the load scale reads 0 in the model review.

## Sources
1. Dlubal, RFEM 5 manual, Result diagrams (member pointer, x, fixed, values panel): https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-5/004332
2. Dlubal, RFEM 6 manual, Result diagrams: https://www.dlubal.com/en-US/downloads-and-information/documents/online-manuals/rfem-6/000484
3. Dlubal FAQ 005303 (smooth ranges): https://www.dlubal.com/en/support-and-learning/support/faq/005303
4. Dlubal, RFEM 6 manual, Values on surfaces: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/001107
5. Dlubal FAQ 005432 (additional surface result points): https://dlubal.com/en/support-and-learning/support/faq/005432
6. CSI help, Member force/stress diagram for frames, Diagrams for frame object: https://docs.csiamerica.com/help-files/csibridge/Home_tab/Display_panel/Show_Frame_Cable_Tendon_Force_Diagrams.htm
7. Canada College, SAP2000 statics tips (right-click diagram, Show Max): https://canadacollege.edu/comets/internship/Statics.SAP2000.Tips.pdf
8. Dlubal KB 000897, Plausibility check: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/000897
9. Dlubal, RFEM 6 manual, Checking input data: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000240
10. Dlubal, RFEM 6 manual, Plausibility check: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000436
11. Dlubal, RFEM 6 manual, Model check: https://dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000437
12. Dlubal FAQ 003045 (instability, model check): https://www.dlubal.com/en/support-and-learning/support/faq/003045
13. Dlubal, RSTAB 9 manual, Summary / check sums: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rstab-9/003420
14. Dlubal FAQ 002779 (sum of loads vs support forces): https://dlubal.com/en/img/034399
15. CSI help, Set Load Cases to Run: https://docs.csiamerica.com/help-files/sap/Menus/Analyze/Set_Load_Cases_to_Run_and_Run_Analysis.htm
16. Microsoft, Window management (UX guidelines): https://learn.microsoft.com/en-us/windows/win32/uxguide/win-window-mgt
17. CSI help, Analysis monitor: https://help.csiamerica.com/help/sap2000/26/26.0.0/SAP2000/WebHelp/Menus/Analyze/Analysis_Window.htm
18. Eng-Tips, SAP2000 log with equation count and warnings: https://eng-tips.com/threads/structural.344786
19. CSI wiki, Analysis messages log: https://web.wiki.csiamerica.com/wiki/x/1rUe
20. Dlubal, RFEM 6 manual, Design ratios: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000118
21. Dlubal, RFEM 6 Concrete Design manual, Design ratios on members: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6-concrete-design/000116
22. Dlubal, RFEM 6 manual, Design ratio result tables: https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000116
23. CSI ETABS help, Set output colors (steel ratio ranges, not yet designed): https://docs.csiamerica.com/help-files/etabs/Menus/Options/Graphics_Colors/Output_Colors.htm
24. CSI help, Display steel design results: https://docs.csiamerica.com/help-files/sap/Menus/Design/Steel_Frame_Design/SF_Display_Design_Info.htm
25. CSI ETABS help, Verify all members passed: https://docs.csiamerica.com/help-files/etabs/Menus/Design/Verify_All_Members_Passed.htm
26. Bentley STAAD.Pro help, Customizable unity-check colours: https://docs.bentley.com/LiveContent/web/STAAD.Pro%20Help-v13/en/GUID-05986488-6CD0-4679-A02F-EA1B912736AC.html
27. Borland, D. & Taylor, R. M. (2007). Rainbow color map (still) considered harmful. IEEE Computer Graphics and Applications 27(2), 14–17. https://doi.org/10.1109/MCG.2007.323435
28. Crameri, F., Shephard, G. E., Heron, P. J. (2020). The misuse of colour in science communication. Nature Communications 11, 5444. https://pmc.ncbi.nlm.nih.gov/articles/PMC7595127
29. Okabe, M. & Ito, K. (2008). Color Universal Design: how to make figures and presentations that are friendly to colorblind people. https://jfly.uni-koeln.de/color/
30. W3C, WCAG 2.2 SC 1.4.3 Contrast (Minimum): https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html
31. W3C, WCAG 2.2 SC 1.4.11 Non-text Contrast: https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html
32. W3C, WCAG 2.2 SC 1.4.1 Use of Color: https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html
33. matplotlib, `_cm_listed.py` (viridis, cividis data), v3.8.4: https://github.com/matplotlib/matplotlib/blob/v3.8.4/lib/matplotlib/_cm_listed.py
34. Nuñez, J. R., Anderton, C. R., Renslow, R. S. (2018). Optimizing colormaps with consideration for color vision deficiency. PLoS ONE 13(7): e0199239. https://doi.org/10.1371/journal.pone.0199239
35. Paul Tol, Colour schemes and templates: https://sronpersonalpages.nl/~pault/
36. Machado, G. M., Oliveira, M. M., Fernandes, L. A. F. (2009). A physiologically-based model for simulation of color vision deficiency. IEEE TVCG 15(6). https://doi.org/10.1109/TVCG.2009.113
37. ColorBrewer licence: https://colorbrewer2.org/export/LICENSE.txt
38. BIDS colormap (viridis, CC0), copy of the licence note in pyqtgraph: https://code.ascee.nl/ASCEE/pyqtgraph/src/branch/master/pyqtgraph/colors/maps/magma.csv and https://github.com/BIDS/colormap
39. tol_colors code with the BSD-3 notice (pyhdx copy): https://pyhdx.readthedocs.io/en/stable/reference/tol_colors/
40. cmcrameri (Scientific colour maps, MIT): https://pypi.org/project/cmcrameri/1.8/
41. DejaVu fonts licence: https://en.wikipedia.org/wiki/DejaVu_fonts and https://www.fontsquirrel.com/license/DejaVu-Sans
42. Inter typeface (OFL 1.1): https://en.wikipedia.org/wiki/Inter_(typeface)
43. fileformat.info, fonts supporting U+2074 / U+2076: https://www.fileformat.info/info/unicode/char/2074/fontsupport.htm
44. Microsoft, Dialog box styles (DS_CENTER): https://learn.microsoft.com/en-us/windows/win32/dlgbox/dialog-box-styles
45. EU Data visualisation guide, Table design: https://data.europa.eu/apps/data-visualisation-guide/table-design-scannability
46. Alberta Energy Regulator style guide, Tables (units in headings): https://style.aer.ca/style/formatting/figures-tables/tables/
47. Schwabish, 10 guidelines for better tables (summary): https://www.r-bloggers.com/2020/09/10-guidelines-to-better-table-design/
48. SAP2000 base reaction table with E-10 noise (Scribd copy): https://www.scribd.com/doc/256109324/Libro1
49. SAS Communities, floating-point round-off example: https://communities.sas.com/t5/SAS-Programming/not-getting-expected-answer-while-subtracting/m-p/811678
