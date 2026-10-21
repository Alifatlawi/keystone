# Phase 9 priorities after the 2026-10-21 research round

Three research reports (written in our own words, sources listed in each) re-ranked what is left of Phase 9 and pulled a few items forward from later phases. This note is the synthesis; the batch plan in `docs/STATUS.md` follows it.

- [`sap2000-pain-points.md`](sap2000-pain-points.md): what engineers dislike about SAP2000 / ETABS (≈120 sources; CSI release notes read in full, forum threads through search summaries).
- [`ux-benchmark.md`](ux-benchmark.md): the best interaction ideas per workflow step across RFEM 6, ETABS, Robot, SCIA, Midas, Tekla Structural Designer, STAAD and non-structural reference UIs (85 sources).
- [`regional-market.md`](regional-market.md): how engineers in Saudi Arabia, Egypt, Iraq, Jordan and the Gulf work (107 sources, Arabic primary sources included).

## What all three agree on

1. **One model from frame to slab to footing.** The ETABS → SAFE hand-off is the most discussed failure (lost loads, doubled drop-panel loads, lost modifiers). Slab and footing design is Phase 12 core; start it right after Phase 9.
2. **The calculation package is the deliverable.** Engineers redo irregularity checks, the stability coefficient θ, drift with Cd/Ie and spectrum scaling in Excel; Saudi permits go through third-party review against SBC; Jordan prescribes a calculation-note form. → a compliance chapter (clauses, inputs, results, pass/fail) in the model review and the report, with the code edition stamped.
3. **Excel escapes.** Results leave by copy-paste or scripts, in database units, and links break on renames. → units in every table header, Excel round-trip keyed on stable object identifiers.
4. **Design assumptions must be visible.** The complaints are hidden Lb, K and bracing assumptions more than formulas. → draw brace points and Lb/K/Cb on each member with where each value came from; "explain this number" everywhere.
5. **Learning curve and finding things.** → Home page with recent models, command palette, tooltips with pictures, example models.
6. **Migration and trust.** → `.s2k` (and `.e2k`) import with an automatic results comparison; a public verification manual; changelog flags when a fix changes results of an opened model.
7. **Regional gap.** CSI ships no Saudi, Egyptian, Iraqi or Gulf code. Needs permission and the official documents (owner, decision 0006) for SBC/ECP; meanwhile: tonne-force units (t, t/m², kg/cm²), bilingual Arabic/English report text, edition stamps.

Strengths to keep and advertise: instability diagnosis that names the joint, calculation traces, autosave and recovery, deterministic results, properties multi-edit, tables linked to the view, the grid table.

## Pulled forward

- Per-case stiffness modifiers (strength vs service models; Phase 10 → Phase 9, batch P9-4).
- Tonne-force units and Arabic text in reports (Phase 12 localisation → Phase 9, batch P9-5).

## Pushed back

- IFC and OBJ exchange (little demand in the evidence; after the migration kit).
- Video export, extra OS windows (Phase 9 end or later).

## Batches (2 coding agents each on the Windows PC)

| Batch | Agent A | Agent B |
|---|---|---|
| P9-1 (done) | Reports: project info, report editor, PDF + Word | UI review, theme, view cube, Set view angles |
| P9-2 | Home page, recent models, File › Open recent, drag-and-drop, new from an existing model, command palette | Tables: units in every header, named table sets, full table export, Excel round-trip on stable object identifiers |
| P9-3 | Calculation package: compliance chapter (irregularities, θ, drift with Cd/Ie, spectrum scaling, Σ checks) in model review and report; check sheets with clauses; report pictures (3D view, diagrams); out-of-date badges; Export picture | Results and run UX: values on hover, pinned probes, member diagram popup, run panel with pre-check and summary, design overview by status, colour-blind-safe palettes; bundled font with superscripts; UI review leftovers (centred dialogs, number alignment, theme saved, round-off noise in review text) |
| P9-4 | Migration kit: `.s2k` import with automatic results comparison; DXF export and DXF to objects | Visible design assumptions (brace points, Lb/K/Cb drawn with their source, explain this number); per-case stiffness modifiers |
| P9-5 | Python API on the command layer, script console, batch runs | Results extras: automatic wall piers/spandrels, column and beam schedules to Excel/DXF, parts list, von Mises/Tresca, peak-moment averaging; tonne-force units; Arabic text in reports |
| P9-6 | Workbench rest: typed input at the cursor, adjust last operation, dock layouts, shortcuts; IFC / OBJ | Second UI pass with the tester's feedback; feature-gap rest (templates, project info block extras) |
