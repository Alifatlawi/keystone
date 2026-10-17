# Open questions for the owner and the engineer

Collected from the agents' reports and reviews (2026-10-16/17). Defaults chosen meanwhile are noted; nothing below blocks work, but each answer may change a default. Remove items as they are answered (and record the answer in the roadmap or a decision).

## For the owner (purchases, permissions, setup)

1. **SBC:** buy the English Code Requirements (SBC 301 ~SAR 450, 304 ~SAR 450, 306 ~SAR 400; DRM viewer) so values can be implemented from the binding text? (The free Arabic edition is not for design.)
2. **ECP:** buy ECP 203 (6th update 2025; 7th in preparation) and ECP 201 from HBRC, or wait for the 7th update?
3. **ASCE 7-22:** buy it (~US$250–300) to confirm values taken from secondary sources (Tables 1.5-2, 11.6-1/2, 12.3-2, 26.11-1 parameters, Fig. 27.3-1 roof Cp for 7-22, the −1.3 area-reduction breakpoint).
4. **Section tables licences:** no producer tables are shipped. Ask AISC for permission to embed the Shapes Database v16 with attribution? Ask ArcelorMittal / a European producer about IPE/HE/UPN/angles/hollow sections? Legal advice on EN profile dimensions as facts? CEN licence cost for EN 10365/10210-2/10219-2? Gulf producers (Emirates Steel, SABIC Hadeed, Qatar Steel)?
5. **GitHub CI minutes:** keep macOS/Windows jobs on every push, or only on `main` plus manual runs?
6. **National Annex:** which country's annex first, and is the document available? One annex per project (now) or per standard group (RFEM)?
7. **Windows test build** for the tester now that tester readiness is complete?

## For the engineer — loads and analysis

8. **Seismic mass φ (EN 1998-1 Table 4.2):** default 0.8 (storeys with correlated occupancies); should it be 1.0, or set per storey/pattern?
9. **Eurocode LIVE default:** imposed category B (offices) or A (residential)?
10. **Seismic choices:** period cap rules, torsion without a diaphragm as a force couple, EN spectrum β = 0.2; the EN example spectrum (agR 0.25 g, ground B, q = 4) and the ASCE example are placeholders — sensible? ASCE Cs Method 1: the multi-period spectrum is pasted from the hazard tool (design or MCER values) — enough, or link a response-spectrum function? Offer the proposed 2027 IBC S101 rule (Sa not above/below SDS at short periods), or keep ASCE 7-22 as written? Type 1 75 % strength criterion: the lateral strength of each frame/wall line is typed in — acceptable, or should it come from the design capacities? EN T1 = 2·√d: d from the mass-source weights applied horizontally at the storey joints (mean top displacement) — is that the "gravity loads" he expects?
11. **Wind:** ASCE roof pressures only with Case 1 (Fig. 27.3-8 shows walls only for Cases 2–4) — also Cases 2–4? With several roofs, variant k of every roof acts together (not all cross-combinations) — OK? Apply the −1.3 area reduction? EN multispan factors (Fig. 7.10) — how are spans defined? Envelope procedure on roof objects: in Load Case 2 (wind along the ridge) zone 2 is kept over its whole slope because 28.3.2.1 does not say from which edge the min(0.5·L, 2.5·he) distance runs there — or measure it from the eave? Zone 2T is split like zone 2 (the text names 2 and 2E only) — right? Load Case 2 roof pressures (2 on one slope, 3 on the other) give a horizontal force across the wind that the wall-only storey forces never had — expected?
12. **Snow:** ground snow load is a user input (no maps) — OK? Does hc cap ASCE windward drifts? ASCE unbalanced snow on hip roofs (no geometry in the code)? How is EN μs from an upper roof spread? EN drifted arrangements for hipped roofs (National Annex)?
13. **Floor loads to beams:** side without a beam → lever rule (one-/two-way) or nearest beam (tributary); auto-update before analysis; should Replicate/Mirror copy load areas; concave cells two-way → tributary fallback or refuse.
14. **Free loads:** values per projected area by default? "Every area hit" loads every stacked floor (RFEM) unless an acting range is set — or only the first hit? Curvature strain sign like SAP ψ2/ψ3 — matches his expectation for an RFEM-style precamber?
15. **Combinations:** ASD 9 with 0.1S, default 100/30 for US, design skipping auxiliary SRSS; ASCE 7-22 12.5.4 — 100 % + 30 % for corner columns shared by X and Y braced frames in the demo building?
16. **Storeys and cuts:** storey stiffness = V / mean drift (ETABS uses the centre of mass); section cuts for time history (not yet); vertical cuts through rigid diaphragms miss constraint forces (as SAP2000).
17. **Shells:** wall cracked-stiffness presets reduce the membrane terms (also axial stiffness, as RFEM) while ACI keeps 1.0 Ag — OK? EN 0.5 on all terms for slabs and walls — intended reading of EN 1998-1 4.3.1(7)?

## For the engineer — modelling and UI

18. **Grids:** X lettered and Y numbered (default) or the reverse? Z lines with storey names instead of Z1, Z2? Bubbles at the start or end? Glue joints to grid lines on by default? Needed: inclined/spherical grids, loads in a user coordinate system, quick draw along rotated grids?
19. **Supports and hinges:** unstable hinge types assigned with a warning (RFEM) or refused (SAP2000)? Deleting a type keeps the values (now) or removes the supports (RFEM)? Rollers in X/Y hold torsion?
20. **Result signs:** values keep SAP's sign convention (local 2 up); RFEM's member z points down — which Vz/Mz signs does he expect? Reactions shown as reactions (now) or as support forces (RFEM)? Supports in "extremes of each object" mode: only Fz?
21. **Dialogs:** generator windows (seismic, wind, snow) — ask before losing unsaved inputs? Design preferences — OK/Cancel instead of live editing? Object names (node/member/surface) also in window titles and menus for EN projects?
22. **Units:** default decimals right (kN 2, kN-m 2, MPa 1, section mm 1, displacement mm 2, cm⁴ 2)? N-mm users: section properties in mm⁴? Units saved per model (now) or per user (RFEM)?
23. **Sections:** tapered members — design refused for now (needs AISC DG25 / EN 1993 6.3.4); one taper over several frames; segments referencing named sections? Section Designer: switch the parametric angle to principal axes (I23; changes results of existing models with angles)? Stale designed properties after a material edit — flag in the model check? Parametric RHS uses the cold-formed corner radius by default (hot-finished needs ~1.5t)? Rect names width × depth?
24. **Selection:** similar floors only in plan views (ETABS) or everywhere (now)? Properties-panel edits also on similar floors? Copy group membership when copying storeys? Lasso: clockwise = window, or a modifier key?
25. **DXF backgrounds:** embedded in the model file (now) or linked to the DXF? Background and dimension edits as undo steps?
26. **Model review:** thresholds (load and material plausibility, mass ratio, equilibrium tolerance) are agent defaults — review.
27. **Modelling conventions:** cardinal points left/right seen from end i; joint local-axes angle order (A about 3, B about −2, C about 1); reactions at rotated joints in global axes (SAP can report local) — add a local option?
28. **Design inputs:** per-standard cover defaults, EN exposure classes, imperfection/notional pattern sharing, seismic imperfections, the automatic m rule, two bar layers; EC2 xu/d limits with NDPs; EC3 LTB method choice per NA.
29. **Materials:** EN fy basis, Gulf defaults, SBC 304 Ec, ECP grades, aggregate effect on Ecm, rebar reference.
