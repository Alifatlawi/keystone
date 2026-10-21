# Calculation package: research for batch P9-3 (2026-10-21)

How the reference programs present code-compliance results, check sheets and report pictures,
what plan checkers and third-party reviewers expect to find in a calculation package, and what
Keystone builds from it. Written in our own words from public manuals, knowledge-base articles
and review checklists (sources at the end); no text, identifiers or layouts copied. Earlier
report research: [`reports.md`](reports.md); the pain points behind this batch:
[`sap2000-pain-points.md`](sap2000-pain-points.md) items 3 and 6, E1–E3.

## 1. How RFEM 6 does it (preferred UX)

- **Design results go into the printout report as chapters of the add-on** (steel, concrete,
  timber, …): ratio tables by member, by section, by location, governing checks. Each chapter
  can be filtered by object, by result criteria, or by ratio ("only ratios above x").
- **Design check details** are the per-member calculation: the check type and its clause, the
  inputs (section and material values, buckling lengths, internal forces of the governing
  location and loading), the intermediate values and the final inequality. In the details
  window a switch adds the **formulas** to the printed details, so the report shows symbols,
  the equation and the substituted numbers. Interaction diagrams can be added beside them.
- **Graphics are report items:** a view of the model or of results is sent to the report from
  the view (print graphic), keeps its view settings and is placed in the chapter tree; the
  print preview lets the user arrange items, add text and graphics.
- **Seismic checks:** RFEM 6 prints the stability coefficient θ per storey for EN 1998-1
  4.4.2.2 and ASCE 7 12.8.7 from its building model add-on (storey shear, total gravity load,
  drift, θ, the 0.1 limit and the action needed). Its knowledge base explains both rules with
  the same variables as the codes.

## 2. How SAP2000 / ETABS do it

- **Database tables are the report.** Storey drifts, "story max over average drift" (the
  torsional irregularity ratio), modal participating mass ratios, base reactions and story
  forces are tables the engineer exports and then post-processes; the irregularity
  classification, θ, the drift limit with Cd/Ie and the response-spectrum scale factor are
  worked out in spreadsheets or add-ons (a whole market of "ETABS seismic check" tools exists
  for this; see `sap2000-pain-points.md` item 3).
- **Spectrum scaling is manual:** the engineer reads the modal base shear, divides the
  equivalent-lateral-force base shear by it and types the factor back into the load case, then
  re-runs.
- **Design details:** the steel and concrete design "details" window per member lists the
  element and its section and material properties, the design forces of the governing
  combination and station, then the demand/capacity ratio per check (axial, flexure,
  interaction with its equation number, shear, torsion). It is a page of text and numbers, not
  a formula derivation; it can be printed or copied.
- **Pictures:** File › Export or Print graphics writes the current window as a picture; reports
  and calculation notes are assembled in Word from those pictures and tables
  (`regional-market.md` §4.1 step 9).

## 3. Other programs worth copying

- **SCIA Engineer:** report pictures are "live": each keeps its recipe and shows a validity
  status (current or out of date after an edit); selected reports regenerate after a batch
  analysis.
- **RAM Structural System:** prints θ and θmax per storey and direction in a dedicated stability
  coefficient report, though the analysis itself does not use θ.
- **Midas Gen:** a torsional irregularity check table compares the maximum drift with 1.2 times
  the average and marks storeys "irregular".

## 4. What reviewers expect

From building-department checklists, a permit review record and practitioner articles:

1. **The basis of every number:** codes and editions, risk category, importance factor, R, Cd,
   Ω0, site parameters, the system and the analysis procedure. A drift sheet without the storey
   forces and storey shears behind it was sent back by a reviewer (Salem, Oregon permit record).
2. **The seismic checks a reviewer redoes first:** storey drift against the allowable with Cd/Ie
   applied, torsional irregularity (max / average drift), the stability coefficient θ against
   0.10 and θmax, spectrum-to-ELF base shear scaling, modal mass participation (90 % is the
   target reviewers in Saudi Arabia and the Gulf ask for), periods and number of modes.
3. **Equilibrium:** Σ applied loads = Σ reactions per case, the load path to the foundation.
4. **Member checks with clause references,** inputs, the governing combination and the result;
   failing members marked.
5. **Pictures:** the model, deformed shapes and force diagrams of the governing cases are
   expected in calculation notes (today they are screenshots pasted into Word).
6. **Stale output is a risk:** a report printed from results of an earlier model state is the
   failure mode reviewers and tools warn about (CalcTree, SCIA validity flags).

## 5. Code rules used (official text or verified secondary sources only)

Every rule below is one Keystone already implements somewhere or that is stated in
`verified-facts.md`; the compliance chapter only collects and prints them.

**ASCE 7-22**
- 12.8.6: δx = Cd·δxe/Ie; the drift check divides by the storey height and compares with the
  allowable ratio the user enters from Table 12.12-1 (Keystone does not pick the table value:
  it depends on risk category and system; the user types it).
- 12.8.7: θ = Px·Δ·Ie/(Vx·hsx·Cd), the same as Px·Δe/(Vx·hsx) with the elastic drift (7-22
  writes it with the storey stiffness Vx/Δe); P-Delta may be neglected for θ ≤ 0.10;
  θmax = 0.5/(β·Cd) ≤ 0.25 with β = 1.0 when not computed (conservative); above θmax the
  structure is potentially unsafe. Px: total vertical design load at and above level x, no
  load factor above 1.0. Equation numbers are not printed (7-22 renumbered 12.8; not confirmed
  from the standard's text).
- Table 12.3-1 Type 1 (7-22): torsional irregularity where the maximum storey drift at one end
  exceeds 1.2 times the average of the drifts at the two ends (with accidental torsion, Ax = 1);
  requirements graded at 1.4 and 1.6. 7-22 has no separate "extreme" type 1b.
- 12.9.1.4.1: modal base shear below 100 % of the ELF base shear: forces × V/Vt (scaling up
  only). 12.9.1.4.2: drifts × Cs·W/Vt only where Cs comes from the S1 bound.
- 12.9.1.1: the modal analysis includes enough modes for 100 % mass participation, or 90 % in
  each direction where the residual mode is not used. Keystone's 90 % is labelled the
  practice target (as the review does today).

**EN 1998-1:2004**
- 4.4.2.2(2): θ = Ptot·dr/(Vtot·h) ≤ 0.10: second-order effects need not be considered;
  (3) 0.1 < θ ≤ 0.2: effects × 1/(1 − θ); (4) θ ≤ 0.3. dr is the design interstorey drift
  (ds = qd·de, 4.3.4).
- 4.4.3.2 (damage limitation) and the regularity criteria of 4.2.3 are **not** in the chapter
  yet: Keystone does not compute ν·dr against the 0.005/0.0075/0.010·h limits nor the
  regularity-in-plan criteria (r ≥ 3.33·eo, rx ≥ ls) today; adding them is new code work (open
  item, needs the clause text checked).

## 6. What Keystone builds (batch P9-3, agent A)

1. **Compliance checks** (`keystone_session::review::compliance`): one record of checks, each
   with the clause, the code edition, its inputs, the result, the limit and pass / fail, built
   from what the program already computes (storey results, the drift check, the spectrum
   scaling of the analysis, the modal results, the load balance). Shown as a category of the
   model review and printed as the report chapter "Code compliance".
2. **Check sheets in the report:** the calculation records of the governing members (or all
   members of a group) printed as sections with inputs, formula with substituted values, result
   and clause reference: the report chapter "Check sheets".
3. **Report pictures:** vector drawings of the model and of the deformed shape and moment
   diagram of a chosen case, made from the model and results (so they re-draw when the report is
   rebuilt, in the CLI too; SCIA's "live picture" idea without a stale picture to refresh);
   File › Export picture… writes the model view as on screen as a PNG.
4. **Out-of-date badges:** the status bar, the model review and the report window say when the
   results or the design are older than the model (and when the last exported report file no
   longer matches); the report stamps the state on its cover and first in every chapter printed
   from results.

## 7. Open questions (for the engineer)

1. **Px of θ:** the record takes the dead, superimposed dead and live cases at 1.0 (12.8.7: no
   factor above 1.0). Should live load be reduced (ψ2 for EN, the seismic mass for ASCE), or a
   named gravity combination be used by default?
2. **Δ of θ:** the largest drift over the storey's column lines (safe side). Should it be the
   drift at the centre of mass (12.8.6), with the edges only for Type 1 irregular buildings?
3. **β of θmax:** 1.0 (conservative). Is a storey shear capacity worth computing for it?
4. **Clause text to confirm** (not read from the standards): ASCE 7-22 12.9.1.1 and EN 1998-1
   4.3.3.3.1(3) for the 90 % modal mass rule; ASCE 7-22 Table 12.3-2 Type 2 (mass) and the
   other irregularity types, EN 1998-1 4.2.3 and 4.4.3.2 for checks the program could add.
5. The demonstration building's response spectrum cases are not scaled (Vt is 79 % of V): is
   that intended (spectrum cases not used for design) or should the builder switch scaling on?

## Sources

- Dlubal RFEM 6 online manuals: Steel Design, Concrete Design, Timber Design, Aluminium Design,
  chapter "Printout report" (dlubal.com/en/downloads-and-information/documents/online-manuals/
  rfem-6-steel-design/000120 and the same pages of the other add-ons); image pages "Print design
  check details" (dlubal.com/en/img/063982, /061608).
- Dlubal knowledge base: "ASCE 7-22 and P-Delta effects" (001877), "ASCE 7-16 and P-Delta
  effects" (001590), drift determination per ASCE 7-22 (001885), EN 1998 interstorey drift
  sensitivity (002042).
- SCIA Engineer help: "Sensitivity to 2nd order effects acc. EC-EN 1998 4.4.2.2(2)"
  (help.scia.net/19.1/en/sr/dynamic_analysis_troubleshooting/seismic_howto_theta.htm); "Report
  pictures" and "Refresh of results" (help.scia.net 19.1 and 22.0); FAQ "Additional features of
  the Engineering Report" (resources.scia.net).
- Bentley RAM Structural System help, "P-Delta Effects (Section 12.8.7)" (docs.bentley.com).
- Midas support, "Torsional Irregularity Check Table" (support.midasuser.com, article
  29838256106521).
- ideCAD help, "12.8.7 P-Delta effects" (help.idecad.com).
- STRUCTURE magazine, "ASCE 7-16 provisions for lateral drift determination" and "Seismic drift"
  (structuremag.org).
- Washoe County (Nevada) structural plan review checklist; City of Salem (Oregon) permit
  process record 3238196 (drift sheets returned for missing storey forces).
- Forum and practitioner pages on ETABS torsional irregularity checks (sepakistan.com topics
  2975 and 2653) — used only for how engineers work, not for code values.
- Code values: `verified-facts.md` (ASCE 7-22 Chapter 12 and EN 1998-1:2004 sections, read for
  the seismic generator and the spectrum scaling).
