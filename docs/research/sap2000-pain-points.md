# What engineers dislike about SAP2000 / ETABS, and where Keystone can win

Research date 2026-10-21. Written in our own words; quotes are a few words at most. This builds on `docs/research/engineer-feedback.md` and `docs/research/feature-gaps.md` and does not repeat their feature checklists. Each item is checked against `docs/STATUS.md` and `docs/roadmap.md`.

## Method and limits (read first)

- **Sources used:** about 120 distinct pages (listed at the end). They are mostly Eng-Tips threads (about 85, read through search-engine summaries), CSI's own release notes for SAP2000 v25.3–v27.1 and ETABS v22.0–v22.7 (read in full from the PDFs), CSI knowledge-base pages, practitioner blogs, a STRUCTURE magazine article, an NCSEA Summit handout, vendor forums (Dlubal, Speckle), and comparison sites.
- **Blocked to our tools:** Reddit (search and fetch both refused: the site blocks our crawler), G2, Capterra, TrustRadius and SoftwareAdvice review bodies (HTTP 403), and Eng-Tips pages fetched directly (Cloudflare 403). We only saw review-site snippets: TrustRadius scores SAP2000 about 6.3–6.7/10 from 7–9 reviews and ETABS 9/10 from about 255 reviews. Pushshift-type Reddit archives refused or timed out. We found no YouTube comments or LinkedIn complaint posts in a usable form.
- **Search budget:** the session's web-search limit ran out after about 70 searches. The last few items rest on pages we had already found. Arabic-language communities (Facebook, Telegram groups) are still unresearched. They matter most for the Saudi/Egyptian market (roadmap R8).
- **How to read the evidence:** many Eng-Tips threads are 5–15 years old. Old pain is kept only when a newer thread or a recent CSI release note shows it still exists. CSI's release notes are the strongest evidence: a fix confirms that the problem was real and that users reported it.

Status tags: **[Has]** in Keystone today · **[Partial]** · **[Planned Pn]** in the roadmap at phase n · **[New]** not in STATUS/roadmap. Priority: **P1** next (Phase 9 or pull forward), **P2** soon, **P3** later.

---

## 1. Top 25 pain points (ranked by how often × how strongly they appear)

### 1. The CSI family is several programs, and the handoffs between them lose data (ETABS → SAFE, SAP2000 ↔ ETABS, CSiDetail, CSiCol)
- **Problem:** buildings are analysed in ETABS, but slabs and foundations are designed in SAFE. Moving the model and its loads across is the most-discussed workflow failure we found. Transfer loads go missing unless the right export option is picked or the model is locked. ETABS overwrites loads on overlapping areas while SAFE adds them, so drop panels and balconies come out wrong. Response-spectrum loads fail to export ("error in exporting loads from above"). Horizontal reactions arrive as nodal forces. Walls turn into beams on import, column orientation is misread, and transfer slabs show false uplift. SAP2000 and ETABS also split by job type: ETABS can't run a buckling analysis because its geometric stiffness is storey-based, and SAP2000 is "highly inefficient" for buildings. Firms therefore keep both, plus a converter that needs both installed.
- **Evidence:** Eng-Tips threads 380319, 373882, 376223, 450588, 385756, 247761, 468392, 253792. SAP2000 v27.1 release note 11936 (the SAFE .F2K export could fail and write no file). ETABS v22.1 note 10326 (floor export to SAFE dropped multi-… items). "SAP OR ETABS" 352162, "sap2000 vs etabs" 183989, structural steel software opinions 445143.
- **SAP2000/ETABS:** separate products, separate licences, file exports between them, and different load-summation rules.
- **Better elsewhere:** RFEM 6 designs members, surfaces (slabs) and foundations in one model through add-ons. RAM Concept is praised for slabs but is a separate program too.
- **Keystone opportunity:** **one model from frame to slab to footing, with no export step.** Slab strip and FE design, punching, and footings designed from the same model's reactions, in the same session. Also general FE and building tools in one program: storeys, diaphragms, piers and buckling together, so nobody has to choose "SAP or ETABS". Market this directly ("no SAFE export").
- **Status:** [Planned P12] (slab design, punching, footings "in the same model"). Building tools [Has]. **Priority P1:** pull the core of slab and footing design forward to right after Phase 9.

### 2. Getting numbers out: results go to Excel by copy-paste, Access or the API, and units get lost on the way
- **Problem:** engineers extract member forces, reactions and pier forces into Excel for their own checks and reports. The routes are Show Tables → Ctrl-C, an Access export queried from Excel for large models, or VBA through the OAPI. Exports use the *database* units, not the units on screen, which is a silent trap. Some results (averaged shell stresses) cannot be exported at all. Excel links break when members are renamed, people change or the export format shifts between versions. Interactive Excel table editing exists in SAP2000 but users said it was missing in ETABS.
- **Evidence:** Eng-Tips 148279, 388555 (database vs present units), 495485, 461888, 521067, 501997 (reusing combination tables through Excel). CalcTree blog (failure modes: stale results, unit errors, brittle lookups, scripts breaking after updates). Medium article on Excel-driven ETABS modelling. Excel add-ons such as ExcelCrib's column companion.
- **Better elsewhere:** RFEM tables are editable and export to Excel, but the brittle-link problem is universal.
- **Keystone opportunity:** tables that carry units in every header and in every copy. "Copy as Excel" pastes numbers with units in the header, never raw base units. Named table sets with saved filters. Built-in queries such as "governing combination per member", "max per storey per member type" and "envelope with the case that governs". A live, two-way Excel/CSV round-trip keyed on **stable object IDs**, so renaming never breaks a link. Results flagged stale when the model changes.
- **Status:** tables and spreadsheet paste [Has]. Named table sets, Excel round-trip, full export [Planned P9 (P9-2)]. Stable IDs T2 [Planned P9]. Stale flags [New]. **P1.**

### 3. Code-compliance post-processing happens outside the program: irregularities, drift, stability θ, spectrum-to-ELF scaling, Ax
- **Problem:** after the run, engineers rebuild the same seismic checks in Excel or buy add-ons: torsional/soft-storey/mass irregularities, drift against the allowable with Cd/Ie, the P-Delta stability coefficient θ, spectrum base shear vs ELF (85 %/100 %) with an iterate-and-rerun loop, Ax, modal mass participation and V = Cs·W sanity checks. A cottage industry sells or shares tools for this: Tilman's Seismic Irregularities Tool ("hundreds of hours" of post-processing), an open etabs-mcp server that runs these six checks "in one call", and YouTube spreadsheets. CSI's own KB warns that torsional irregularity under spectrum analysis must be computed from modes, not the spectrum case, which is a pitfall users must know.
- **Evidence:** tilmanllc.com; glama.ai etabs-mcp; buildcoreengineering.com (hand checks recommended outside ETABS: base shear within 5 %, θ by hand, period vs 0.1N, reactions); CSI KB on torsional irregularity for spectrum analysis; Eng-Tips 515952, 154690, 264324 (scale-factor iteration); thestructuralworld.com (base shear scaling).
- **Better elsewhere:** nothing mainstream does this as one printable compliance record. RFEM has parts.
- **Keystone opportunity:** a **seismic and serviceability compliance page** in the model review: every ASCE 7-22 12.3 irregularity (1a/1b, 2–5 types where computable), 12.8.7 θ per storey with the limit, 12.12 drift with Cd/Ie and the allowable, the 12.9.1.4 scaling already applied, Ax, the modal mass target, and V = Cs·W against the run. Each line shows its clause, numbers and pass/fail and goes straight into the report. EN 1998 equivalents (θ ≤ 0.1/0.2, regularity criteria) follow.
- **Status:** W1 model review, W5 indicators (torsion ratio, stiffness ratio), A1/A2 spectrum torsion and scaling, Ax [Has/Partial]. One consolidated, printable compliance chapter [New]. **P1.**

### 4. Design is a black box: unbraced lengths, K factors, Cb and pier geometry are hidden assumptions
- **Problem:** the most frequent design complaints are about *inputs the program assumed*, not formulas. ETABS used a column's full 30 ft height although it was braced at each floor. K factors came out implausibly high; support reportedly said the program "makes mistakes" and to overwrite K. Compression capacity differed from hand checks while flexure matched, probably from an undisclosed buckling-based K. Members are taken unbraced over their full length unless split. A Eurocode 8 critique calls the boundary-element procedure "vague". STRUCTURE magazine: manuals give "little information" on how software treats unbraced length or cracked stiffness, and firms risk handing code interpretation to vendors.
- **Evidence:** Eng-Tips 478915, 210819, 468891 (viewthread), 489393, 517429, 473910; STRUCTURE magazine "The Ins and Outs of the Software Black Box"; struct.digital (requirements: intermediate steps, explicit assumptions, equations, traceability).
- **Better elsewhere:** RFEM 6 "design check details" list every check with intermediate values and the standard's equation reference, ready for the printout. Its design "types" (effective lengths, supports) are assigned visibly in the model.
- **Keystone opportunity:** Keystone already prints full traces (formula, substituted values, clause). Go further: **show the assumptions graphically**. Brace points and Lb/Lcr segments drawn on each member, K/Cb/C1 with their *source* ("table SN003b, ψ = −0.4", "user overwrite", "from buckling mode 3"), pier extents drawn, and every default traceable to a preference with a "why" note. When the buckling analysis lands, show the derived K per member and keep it overridable.
- **Status:** traces and check sheets [Has]. Graphical assumption view [New]. Buckling-derived K [Planned P10]. **P1.**

### 5. Trust: wrong design results, reinterpretations and silent result changes between versions
- **Problem:** CSI's recent release notes contain result-changing fixes engineers could not have spotted themselves.
  - SAP2000 v27.0: Eurocode 2 beam torsion "reinterpreted and re-implemented" (stirrup areas change). The German NA minimum shear reinforcement formula was wrong (√fctm where fctm is meant). Minimum shear reinforcement was not enforced when VEd > VRd,c. The AISC 360-22 auto-combination used roof live ×1.0 instead of 1.6. EN 1993-1-1:2022 classifications were wrong.
  - ETABS v22.7: shear wall pier length and thickness wrong when a pier is made of several areas; composite beam ratios wrong "in all versions" capable of axial force.
  - ETABS v22.4: the multi-threaded solver on AMD CPUs could give incorrect results.
  - Users report v18 models showing columns unsafe in shear when opened in v19, and different results for the same file on different computers.
  - STRUCTURE magazine: one firm found an error or bug in every program it had licensed.
- **Evidence:** SAP2000 v27.0 release notes (tickets 11618, 11668, 11669, 11887, 11843, 11566); ETABS v22.7 notes (pier, composite); ETABS v22.4 notes (AMD solver); Eng-Tips 504575, 495893 (title); STRUCTURE magazine; Eng-Tips 474348 ("prone to them, especially in new versions").
- **Better elsewhere:** none is fully transparent. CSI ships verification PDFs; RFEM ships verification examples.
- **Keystone opportunity:** (a) a **public verification manual generated from the test suite**, linked from each check sheet line ("verified against AISC Design Example H.5A"). (b) A **result-change policy**: every fix that changes numbers is tagged in the changelog, and on opening a model Keystone says "this model uses a check changed in v0.x; re-run to see the difference". (c) A **version diff**: run the same model in two versions and list changed ratios. (d) Determinism as a feature: bit-identical results across machines and thread counts (already true).
- **Status:** verification tests and `verification/` [Has]; manual [Planned P9 draft, P13 published]; result-change flags and version diff [New]; determinism [Has]. **P1** (cheap, high trust).

### 6. Reports and deliverables are weak; engineers rebuild them in Word and Excel
- **Problem:** report tables include every case by default. Ctrl+P prints tiny graphics. People drive the API to print images for a custom Word report and get no answer on how. Decimal places on screen could not be controlled (v26; support promised "a new release"). Pass/fail lists and recommendations are assembled in Excel. Reviewers' most common comment is an outdated code edition (prior research).
- **Evidence:** Eng-Tips 412361, 479404, 464282, 575043; CalcTree blog; SAP2000 v26.2 note 10980 (crash on Report Setup); ETABS v22.1 (report wrongly showed "Section Overstressed" for all members); prior research in `engineer-feedback.md`.
- **Better elsewhere:** RFEM 6 printout report: non-modal, live with the model, design formulas with equation references, filters such as "ratio > 1" (Dlubal KB 001683, steel design manual). SCIA's Engineering Report is a separate, linked application.
- **Keystone opportunity:** a **calculation package, not a printout**. Cover and project block, design basis (codes and editions stamped on every page), load summary, the compliance chapter (item 3), check sheets filtered by ratio, governing-member one-page summaries, revision clouds and a response-letter helper. Word and PDF export, and the report regenerated on re-run.
- **Status:** [Planned P9] (P9-1 running: project block, report crate, editor, PDF; P9-2 Word, check sheets with clauses); W2/W4 [Planned P9]. **P1.**

### 7. Debugging an unstable or ill-conditioned model
- **Problem:** "lost digits" warnings (6–11 digits warn, >11 stops) point at modelling errors such as releases leaving a DOF without stiffness, mixed stiffnesses or rigid diaphragms on flexible members. The default ETABS advanced solver reports *only* that digits were lost; users must switch to the standard solver to learn the joint and DOF. Threads show 13-digit losses at many joints with no resolution, and an ETABS 22.7 model with −10 m displacements at a few joints after supports, loads and mesh were all checked. Odd pier shear along a storey turned out to be a stability problem.
- **Evidence:** CSI KB "Lost accuracy" and "Numerical problems FAQ"; CSI ETABS KB "Lost digit of accuracy and ill-conditions"; Eng-Tips 346662, 87026, 586897, 446537; sheerforceeng.com (standard solver, logs, search by coordinates).
- **Better elsewhere:** RFEM shows the unstable mode graphically (from prior research; not re-verified here).
- **Keystone opportunity:** Keystone already diagnoses a mechanism at its joint with the likely cause, a fix and Select/Open buttons. Add an **animated mechanism shape** (the zero-energy mode) and a list of "orphan DOFs" coloured in the viewport. Never report digits lost without the joints. Make this a headline demo, because it answers the question every new SAP user asks.
- **Status:** U2 [Has] (mechanism diagnosis, linked objects). Mechanism animation [New]. **P2** (polish; already a strength).

### 8. BIM interoperability (Revit, Tekla, IFC, DXF) fails silently or needs heavy clean-up
- **Problem:** CSiXRevit imports brought only columns and grids. Any break in the Revit analytical model becomes a break in ETABS. Each Revit level becomes a storey and distorts unbraced lengths. Round trips are where things go wrong. A DXF route gave "a few columns and a diaphragm".
  - Release notes confirm deep bugs: Revit analytical members imported with axis-3 offsets reversed in all ETABS versions able to import .EXR; Revit sloping members mishandled (SAP2000 v25.3).
  - Tekla → SAP2000 through a connector applied mm factors to imperial models and mapped profiles almost at random. BuildSoft's bridge needs manual name mapping.
  - Earlier research: a Revit → SAP2000 v24 transfer claimed success and created nothing, and IDEA StatiCa links broke after a SAP2000 patch.
- **Evidence:** Eng-Tips 484060, 245497, 243193, 445143; ETABS v22.1 note 10546; SAP2000 v25.3 note 8982 and 10608; Speckle community "Tekla – SAP2000"; BuildSoft KB; Tekla user assistance (both programs on one PC, registry set by a first run).
- **Better elsewhere:** Tekla Structural Designer is praised for Revit interoperability (Eng-Tips 445143) but fails on non-standard geometry.
- **Keystone opportunity:** every import produces an **import report**: transferred, skipped, why, and how to fix. Unit and scale sanity checks (member lengths, storey heights outside plausible ranges). Profile and material **mapping tables saved per firm**. **Stable IDs** so a re-import updates instead of duplicating. A preview diff before applying ("23 members moved, 4 new, 1 deleted").
- **Status:** DXF background [Has]; U8 import report, IFC, `.s2k`, stable IDs [Planned P9 (P9-3)]; mapping tables and update-diff [New]. **P1–P2.**

### 9. Steep learning curve, hard-to-find commands, and a dated interface
- **Problem:** blogs put SAP2000 at 40–80 hours before a user is productive. Commands are hard to find for beginners. The interface "feels outdated" to engineers who grew up with Revit/Tekla. CSI only added *sorting of lists* (load patterns, cases, sections) in v27.0 (Jan 2026) and extended it in v27.1. v27 fixed clipped text under Windows display scaling and very slow deletes in large models with the Model Explorer open. Users on old and new versions ask how to stop the view regenerating the last results after every run. On the RFEM side, one reviewer says "once you get used to" its interface there is "no comparison"; a Quora user calls RFEM steep too.
- **Evidence:** steelcalculator.app; underthehardhat.org; SAP2000 v27.0 notes 9424, 11745, 11730; v27.1 note 11162; Eng-Tips 508598, 123757; Dlubal customer review 000028; Quora snippet on RFEM; Techjockey (prior research).
- **Keystone opportunity:** a command palette with search, sorted and type-ahead lists everywhere, HiDPI correctness, results drawn lazily (never block the UI after a run), a guided first model and per-dialog help explaining *why* each input matters. A "light mode" for small jobs (U10).
- **Status:** type-ahead names, RFEM-style navigator and panels [Has/Partial]; U3 onboarding, U10 light mode [Planned P9]; second UI pass [Planned P9-5]. **P1** (it is the owner's stated goal).

### 10. Licensing: forced cloud sign-in, seat shortages, price
- **Problem:** SAP2000 v27 **removed standalone, network and cloud-key licences**; everything is cloud sign-in. CSI says internet is required unless a licence is checked out. Air-gapped PCs need the Remote License Checkout Utility, which only account administrators can use. A checked-out licence is unavailable to colleagues until returned. Engineers in large Canadian firms say staff "fight over" CSI seats, so firms buy fewer seats and default to cheaper tools. Posters quote about $11k plus $2k per year, or $20k+ plus $5k per year for a couple of cloud licences. US list perpetual prices run $2,977 (Basic) to $17,855 (Ultimate) plus $521–$3,128 per year maintenance. RFEM's own cost complaint is add-on creep. Grey-market "lifetime" listings for SAP2000 show the price pressure in developing markets.
- **Evidence:** SAP2000 v27.0 note 11644; CSI KB "Cloud Sign-in Licensing"; CSI KB "Remote License Checkout Utility"; CSI licensing overview; CSI SAP2000 enhancements page; Eng-Tips 487232, 404942, 316433; aecplustech.com SAP2000 pricing; underthehardhat.org (RFEM add-on cost); licensestore listing (grey market).
- **Keystone opportunity:** works offline by design (a licence file with a long grace period, no sign-in on every launch), floating seats a firm can share, **a free reviewer/viewer licence** (open, inspect, read check sheets, no design edits), a free student tier, one transparent price with core design included, and regional pricing. Never lock results or saved files behind an expired licence: files stay readable.
- **Status:** product direction in roadmap "Product" [Planned P13]. Viewer and offline policy [New]. **P2 now** (decide before the beta, because it shapes the licence code).

### 11. Shell meshing and connectivity pitfalls
- **Problem:** an unmeshed slab carries load only at its four corners. Neighbouring auto-meshes don't share nodes, so an area edge constraint is needed. Frames connect to shells only at nodes. The wall auto-mesher is weaker than the slab one, so walls need manual vertical meshing at steps and openings. Small holes fail to mesh until the merge tolerance changes. The general mesher was quad-only until SAP2000 v27 added a triangle fallback. Null areas with auto-mesh cause numerical problems.
- **Evidence:** Eng-Tips 357196, 395945, 521929, 363808, 420974, 328522, 481760, 421937; SAP2000 v27.0 note 11898.
- **Better elsewhere:** RFEM's lines-then-surfaces topology with automatic intersections and one FE mesh generator.
- **Keystone opportunity:** a **connectivity view**: colour each frame/wall/slab junction by whether it shares mesh nodes or is tied by a constraint, and flag a beam crossing a slab without connecting. Automatic intersections. Local refinement (M5). Keep conforming meshing as the default.
- **Status:** analysis-time conforming meshing, mesh quality, openings [Has]; lines-then-surfaces intersections and local refinement [Planned, open in P8 list]; connectivity view [New] (U2 "analysis model display" is close). **P2.**

### 12. Two (or more) models for strength and serviceability
- **Problem:** concrete buildings need cracked stiffness for strength design and different stiffness for wind drift or service checks. Engineers commonly keep **two models** ("service and strength"). A change in one must be copied to the other. Blanket modifiers are crude when only the lower storeys crack. The NCSEA checklist lists separate "Wind-Drift" and "Seismic-Drift" patterns.
- **Evidence:** Eng-Tips 526240, 338733, 458217, 475338 (viewthread), 377873; NCSEA Summit handout (Stasulis).
- **Better elsewhere:** RFEM 6 "structure modifications" per load case or combination.
- **Keystone opportunity:** **stiffness modifier sets assigned per load case or combination** (strength, service, seismic drift), one model, with the active set printed on every result. Named modifier sets already exist.
- **Status:** named modifier sets [Has]; per-case structure modifications [Planned P10]. **P1: move to Phase 9 or right after.** It is small next to Phase 10 and removes a daily pain.

### 13. Shear wall piers and spandrels are fiddly
- **Problem:** pier forces are reported only at the top and bottom of each storey. Labels act per floor. Duplicate labels on different walls mix them silently. A label on the wrong wall gives "weird" results. Out-of-plane moments need extra subdivisions. Reinforcement is reported as Av/s totals. ETABS v22.7 fixed wrong pier length and thickness when a pier spans several area objects. Shear wall design spreadsheets circulate.
- **Evidence:** Eng-Tips 486153, 412620, 460770, 446537, 248437, 443173, 351749; ETABS v22.7 release notes.
- **Keystone opportunity:** **automatic pier/spandrel detection** from wall geometry and openings (no manual labels, but editable), integrated P, V, M at any height station, pier extents drawn in the viewport, and core grouping (L/C/box). Then shear wall design.
- **Status:** R1 [Planned P9 (P9-4)]; D1 shear wall design [Planned P12]; automatic detection [New]. **P1** for the region (concrete core buildings).

### 14. Concrete deliverables: schedules and rebar drawings are made outside the program
- **Problem:** firms dump ETABS data to Excel and use unique names to pull sizes and loads per element into schedules. Column and wall schedules exported to AutoCAD are a wish. ETABS has no easy path for rebar; SAFE output needs strip post-processing before rebar layouts are usable. RAM Structural System's beam schedules exported to CAD are called "a HUGE timesaver", and RAM Concept exports rebar directly. Add-ons exist just to list maximum column axial forces and push them to Excel/AutoCAD.
- **Evidence:** Eng-Tips 500093, 518189, 504452, 232296, 212653; ExcelCrib ETABS Column Design Companion; Eng-Tips 361222 (viewthread).
- **Keystone opportunity:** **column, beam and wall schedules** grouped by similar reinforcement (engineer sets the grouping tolerance), bar marks, and export to DXF and Excel. Later, bar-bending tables (W8).
- **Status:** W8 [Planned P9–12]; concrete design of beams and columns [Has]. **P2** (high value in Saudi Arabia, Egypt and Iraq, where drawings are expected from the same office).

### 15. Slab design limitations (SAFE)
- **Problem:** SAFE strips run only in X and Y, with no skewed strips for irregular slabs. Some users call SAFE "essentially an analysis tool" with manual rebar post-processing. One user says punching doesn't distinguish corner/edge/interior and takes the worst case, while CSI's FAQ explains that the corner-column formulation differs from the PCA/ACI simplified approach. RAM Concept users like seeing slab design in one combined view.
- **Evidence:** Eng-Tips 470645, 507086, 177947, 413176; CSI SAFE punching-shear FAQ; ztwocents blog on SAFE punching ratio.
- **Keystone opportunity:** strips at any angle, auto-generated from column lines, editable. One combined design view (required vs provided, utilisation). Punching with the control perimeter drawn, openings shown cutting it, and the column position class stated with its clause. Wood–Armer/EC2 shell design as an alternative to strips.
- **Status:** [Planned P12]. **P1 with item 1.**

### 16. Units handling
- **Problem:** CSI unit choices come as sets (kip-in, kip-ft…), awkward for ksi/pcf inputs; RISA's per-quantity unit screen is praised. A 14-year SAP2000 user forgot to switch units and got kHz frequencies: 28 ft members became 28 in ("Units Horror Show"). Exports use database units. Tekla connectors mis-scale imperial models. v26 users could not set display decimals.
- **Evidence:** Eng-Tips 456878, 445143, 183989, 388555, 575043; Speckle Tekla–SAP2000.
- **Keystone opportunity:** units shown in every field and table header. Per-quantity units (mostly done). Unit-safe copy/export. **First-run plausibility checks** (periods, member lengths, self-weight per floor area); W1 already does the self-weight and load-per-area part.
- **Status:** U9 [Partial] (separate stress unit and unit templates open); W1 plausibility ranges [Has]. **P2.**

### 17. Response spectrum results lose their signs
- **Problem:** CQC/SRSS results are all positive, so axial–moment interaction must assume the worst pairing. Envelope max/min don't occur together, and summing them gives "silly big answers". Base reactions need a special table. Foundation design needs signed forces, so engineers apply storey shears statically or assign signs from a dominant mode.
- **Evidence:** Eng-Tips 154690, 369434, 453726, 159415, 208615.
- **Better elsewhere:** RFEM offers signed results by the dominant mode (feature-gap A4).
- **Keystone opportunity:** signed spectrum results (dominant-mode signs), plus **concurrent force sets** (the forces that accompany the governing component) for design and for footings.
- **Status:** A4 [Planned P10]. **P2** (needed by footing design in item 1).

### 18. Diaphragm, chord and collector forces are tedious to extract
- **Problem:** rigid diaphragms hide slab forces. Engineers make dozens of section cuts by hand. Community "diaphragm slicer" scripts (SectionCutter on GitHub) exist to automate it. Modal pier forces get recombined in spreadsheets. Users found that the ETABS 22 API cannot reactivate a section cut for output.
- **Evidence:** Eng-Tips 229535, 439663, 501281, 501799, 526157, 445667, 436092; Tilman "Diaphragm Analysis Tool".
- **Keystone opportunity:** a **diaphragm slicer**: pick a floor and a direction, get shear, moment and axial diagrams along it from automatic cuts on a semi-rigid model, with chord and collector forces at chosen lines and a warning when the diaphragm is rigid.
- **Status:** section cuts and storey results [Has]; slicer [New]. **P2.**

### 19. Modelling real (irregular) buildings in ETABS's storey paradigm
- **Problem:** sloped shells are "ramps" and cannot take diaphragms, and sloped roofs drop out of auto wind. Ramp local axes can't be flipped. Ramps act as unintended braces. Split levels need extra storeys, and one user saw wind fall by almost half after adding storeys. Columns get forced nodes at every storey plane. Sloping or hollow-core one-way slabs need workarounds. ETABS is "hard to manipulate" for non-standard work.
- **Evidence:** Eng-Tips 336418, 301838, 308997, 485913 (viewthread), 336337 (viewthread), 261084; Quora/forum summary (ETABS hard to customise).
- **Keystone opportunity:** storeys as an organising aid, **not a geometric constraint**: sloped slabs can belong to diaphragms (or semi-rigid with a warning), storeys never split members without asking, ramps get load direction and releases explicitly, and wind generators handle sloped roofs (Keystone's roof pressure work already does).
- **Status:** storeys, floors, roof wind and snow [Has]. Explicit "storey never forces geometry" rule [New check]. **P2.**

### 20. Documentation and support
- **Problem:** users "searched high and low" in the CSI docs for how user wind loads spread on semi-rigid diaphragms. Section cuts are "explained atrociously". Stiffness-modifier guidance conflicts between sources. CSI wiki and CSI engineers gave different P-Delta advice. SAFE support is "lacking and very slow". Fixes are promised for "a new release". OAPI help files lag the installed build.
- **Evidence:** Eng-Tips 449130, 342187, 468818, 210819, 123757, 575043, 466159; STRUCTURE magazine ("manual provides little information").
- **Better elsewhere:** Dlubal is often praised for support, and RFEM for many tutorials (Eng-Tips RFEM6 vs ETABS; SoftwareAdvice snippet).
- **Keystone opportunity:** documentation generated from the same source as the code: each check sheet links to the clause note and the verification example. Per-dialog help explains the method. A public issue tracker with response targets. A searchable "how Keystone computes X" reference.
- **Status:** user guide [Planned P13]; traces [Has]. **P2.**

### 21. Different outputs disagree: forms vs tables vs reports
- **Problem:** many CSI fixes are "reporting only" errors where outputs disagreed with each other.
  - Design details and tables omitted beam/column capacity failures that "Verify All Members" did report (SAP2000 v25.3).
  - Shell design contours and envelope table were wrong with several design requests (v27.0).
  - Tabulated joint reactions were always absolute values (v26.3, display).
  - Staged-construction reactions were wrong (ETABS v22.6).
  - The design report said "Section Overstressed" for every member (ETABS v22.1).
  - Rebar areas were missing in tables for variable beams (v27.0).

  Each one makes an engineer distrust whichever view they are looking at.
- **Evidence:** SAP2000 v25.3, v26.2, v27.0 release notes; ETABS v22.1, v22.7 release notes.
- **Keystone opportunity:** one results/design query layer that every view, table, label, report and the CLI read from. Automated cross-view tests (table value = viewport label = report value) on the verification models.
- **Status:** shared session/results architecture [Has/Partial]; explicit cross-view consistency tests [New]. **P2** (engineering hygiene, cheap now, expensive later).

### 22. Editing after analysis, locking, and redraw delays
- **Problem:** after a run the model locks; unlocking deletes results. ETABS reviewers want an easier way to change loads on one object after analysis. Big models with many combinations redraw "forever" because the last result is re-plotted. Older notes record toolbar commands on a locked model triggering an unintended re-run.
- **Evidence:** TrustRadius ETABS cons (snippet); Eng-Tips 508598, 501997, 123757; Eng-Tips 453046 ("DELETING CASE RESULTS" log); `engineer-feedback.md` (locked-model re-run note).
- **Keystone opportunity:** results kept and marked **stale** instead of deleted, while edits continue. Incremental or "Model Alive" re-analysis for linear cases. Results drawn asynchronously. A clear rule for what invalidates what.
- **Status:** Model Alive and lock [Planned P9-5]; U4 results on demand [Partial]; stale-marking [New]. **P2.**

### 23. Steel connections and composite design: missing pieces and add-on fragmentation
- **Problem:** ETABS dropped steel connection design (only limited AISC 341/358 checks remained) and detailing moved to the separately sold CSiDetail (about $3,000 quoted); connection design returned in v21.2. Composite beam design is called buggy ("pages of bugs") with odd defaults, and v22.7 still fixed composite issues affecting all versions. SAP2000's steel design is "not as streamlined as RAM or Tekla". ETABS reviewers rate steel and connection design below STAAD.
- **Evidence:** Eng-Tips 486761, 445143, 489183 (viewthread); ETABS v21.2 notes (via search); ETABS v22.7 notes; steelcalculator.app; TrustRadius ETABS snippet.
- **Keystone opportunity:** composite design (D6) done carefully with traces. Connection forces exported per joint for connection tools (IDEA, hand calcs) in one table. No paid add-ons for core checks.
- **Status:** D6 [Planned P12]; connections [long-term]. **P3** for the first market (concrete-heavy), **P2** for US steel.

### 24. Regional codes and national annexes
- **Problem:** Saudi SBC and Egyptian ECP are not native in CSI products. Engineers set ACI equivalents and patch Saudi/Egyptian specifics by hand or in Excel. ETABS modelling notes for ECP list manual settings such as the maximum rebar yield. Eurocode national annexes get fixed late: the German NA formula for minimum shear reinforcement was wrong until v27. RFEM, in turn, is criticised in North America because US workflows feel "secondary" to Eurocode.
- **Evidence:** El-Kateb structural modelling notes (1civil.com); SAP2000 v27.0 note 11668; underthehardhat.org; prior research (job ads, ECP aliasing); Eng-Tips 473910 (EC8 critique).
- **Keystone opportunity:** native SBC/ECP from official texts (after permission). NA data as versioned files (done). User-coefficient seismic as the bridge (done). Equal treatment of US and EN codes.
- **Status:** E1/E2 [Has]; L4 user coefficients [Has]; R1–R5 [Planned P8–12, release blocker R0]. **P1** (after permission).

### 25. Reliability: crashes, corrupted files, determinism, version and API compatibility
- **Problem:** force-quitting corrupted a model. Users recover through scratch folders, "Recover DBData", or by exporting to .s2k and re-importing. "Abnormal termination" is a standing category in every release note (crashes on Report Setup, AVI creation, layered-shell stress display, DXF import, Excel export in Chinese). Files don't open in older versions. API scripts break across versions: the v17 DLL split, and v26's .NET Standard change ended some late-bound VBA calls. API-assigned sections were overwritten by design sections on re-run (v27). RunAnalysis failed right after start until the licence was acquired.
- **Evidence:** Eng-Tips 332472, 464096, 424733, 523492, 304487, 466159, 561517; SAP2000 v26.2 notes 10938, 10980; v27.0 notes 11567, 11601, 11901, 11904; ETABS v22.1 notes 10650, 10705.
- **Keystone opportunity:** keep and *advertise* autosave and recovery, atomic saves, a documented text format, deterministic parallel results, and a versioned API with a changelog. Add "save as previous format version" where the format allows.
- **Status:** U1 autosave, atomic `.ksm` with migrations, determinism [Has]; U12 stable API [Planned P9]; save-to-older-version [New]. **P2.**

---

## 2. Wish-list features no mainstream program does well

1. **One model from analysis to slab to foundation design**, no exports (items 1, 15). RFEM is closest, but through priced add-ons.
2. **Live dependency tracking:** a check, table or report page is marked stale the moment the model changes, so nothing is designed from old numbers (CalcTree's failure modes).
3. **Model comparison:** two versions side by side, listing changed geometry, loads and sections *and* the resulting change in ratios, drift and reactions (W3). It also answers "what changed after the software upgrade" (item 5).
4. **A seismic compliance record** produced by the program with clauses and numbers, not by add-ons (item 3).
5. **Per-case stiffness** (strength, service, drift) in one model (item 12), RFEM-style but simpler.
6. **Automatic pier and spandrel detection** and a **diaphragm slicer** (items 13, 18), both now done with scripts or add-ons.
7. **Signed spectrum results with concurrent forces** for design and footings (item 17).
8. **"Explain this number":** click any result and see the chain (load → case → combination → force → check → clause), with a hand-check estimate (W6). Today engineers do this from memory and by trial.
9. **Visible design assumptions:** brace points, Lb, K, Cb and their source, drawn on the model (item 4).
10. **Reviewer/checker mode:** a free viewer that opens the model, re-runs nothing, shows check sheets, and records the checker's sign-offs and comments (W7 plus the licence item 10).
11. **Schedules and rebar output** grouped by similar members, sent to DXF and Excel (item 14).
12. **Import that never fails silently**, with saved mapping tables and re-import by stable ID (item 8).
13. **Offline licence that a firm can share**, with a free reviewer tier (item 10).
14. **Version-change impact notice** on opening an old model (item 5).

## 3. "Excel escapes": calculations engineers routinely export, and the feature each implies

| # | Done in Excel or an add-on today | Evidence | Keystone feature | Status |
|---|---|---|---|---|
| E1 | Seismic irregularity checks (torsion 1a/1b, soft storey, mass, weight) | Tilman tool; etabs-mcp; YouTube spreadsheets; CSI KB on spectrum torsion | Compliance page with ASCE 7-22 Table 12.3-1/12.3-2 checks, clause and pass/fail | W5 [Partial] → [New] full |
| E2 | Storey drift vs allowable with Cd/Ie; drift at centre of mass vs edges | etabs-mcp; buildcore | Drift check per storey and limit set, Cd/Ie applied, in the report | drift check [Has]; Cd/Ie path to confirm |
| E3 | P-Delta stability coefficient θ per storey (ASCE 7-22 12.8.7; EN 1998 θ) | buildcore | θ table with limit and the P-Delta decision | Δ2nd/Δ1st and B2 [Has]; θ table [New] |
| E4 | Spectrum-to-ELF base shear scaling, iterated and rerun | Eng-Tips 515952, 154690; thestructuralworld | Automatic scaling (done), shown with both base shears in the report | [Has] (A2) |
| E5 | Hand check V = Cs·W, period vs approximate period | buildcore; NCSEA checklist | Review lines for both | [Has] (W1) |
| E6 | Column load takedown and max axial per column across combinations | ExcelCrib CDC; Eng-Tips 500093 | Column load table by stack (storey by storey, governing combination), export | [New] |
| E7 | Column, beam and wall schedules for drafting | Eng-Tips 500093, 504452, 212653 | Schedules grouped by similar design, DXF/Excel | W8 [Planned] |
| E8 | Member checks to a code the program lacks (ECP, SBC, AS 3600) via VLOOKUP | CalcTree; El-Kateb notes | Native codes; until then, a user-check API (Python) whose results appear in check sheets | R1–R4 [Planned]; user-check API [New, with P9-4] |
| E9 | Pier forces recombined from modal results | Eng-Tips 501281 | Integrated pier forces for every case type | R1 [Planned P9] |
| E10 | Diaphragm chord and collector forces from many section cuts | Eng-Tips 229535, 439663; SectionCutter | Diaphragm slicer | [New] |
| E11 | Footing and pile design from exported reactions | Tilman foundation/pile tools; roadmap note (SAP → Excel → SAFE) | Footings from reactions in the same model, signed and concurrent | [Planned P12] |
| E12 | Shell design moments (M11 ± \|M12\|, Wood–Armer) from contours | Eng-Tips 342029 | Shell reinforcement design and moment averaging over column regions | R2 [Planned P9], slab design [P12] |
| E13 | Shear wall design spreadsheets | Eng-Tips 351749 | Shear wall design | D1 [Planned P12] |
| E14 | Reusing load-combination sets across models through Excel | Eng-Tips 501997 | Combination templates per firm (wizard settings saved and shared) | wizard [Has]; firm templates [New, small] |
| E15 | Wind and seismic code parameters per site before modelling | NCSEA checklist | Generators with traces (done); a site-parameter record in the design basis | [Has] (W2 started) |
| E16 | Pass/fail lists and recommended section changes for the report | CalcTree | Filtered check-sheet chapter, optimiser suggestions listed | [Planned P9] |

## 4. What makes engineers trust a new program and switch to it

**Barriers seen in the evidence:**
- Industry inertia: an RFEM fan on Eng-Tips still suggests using the program "more commonly used in industry", and firms add RFEM *beside* ETABS rather than replacing it.
- Reviewers know CSI output.
- Every program has had bugs, so trust is earned slowly.
- Students learn CSI first.

**Concrete requirements:**
1. **Verification you can read:** a public manual of benchmark problems (textbook, AISC/EC design examples, NAFEMS-style), auto-generated from the test suite with Keystone's numbers and the reference numbers. Each check-sheet line links to the example that covers it. *Status: tests [Has], manual [Planned P9 draft].*
2. **Transparency by default:** formula, substituted values, clause and edition on every check (done). Assumptions drawn on the model (item 4). Every default traceable to a documented preference.
3. **Reproducibility:** bit-identical results across machines and runs (done). Old models give the same results after an upgrade unless the engineer accepts a flagged change (item 5).
4. **Migration:** `.s2k`/`.e2k` text import with a line-by-line import report (U11/U8). After import, an **automatic comparison run**: periods, base reactions per case, storey shears and a sample of member forces against tables the user exports from the old program, with differences highlighted. This is how an engineer convinces themself and their checker. Keep CSI's terminology mode (T-K done) for converts.
5. **Coexistence:** clean table exports and CSI-style tables so Keystone can be added before anything is replaced. Consider exporting a text model for colleagues who stay on CSI products, subject to legal advice.
6. **Deliverables reviewers accept:** a calculation package a plan checker can follow without owning Keystone, with code editions stamped (most common review comment). A free viewer for checkers.
7. **Price and licence:** visibly cheaper than CSI's $3k–18k perpetual plus maintenance or subscription. Offline-capable. Floating seats. Free for students and reviewers. No add-on creep (RFEM's weak point).
8. **Responsive support and an open issue list:** CSI's slowness and "next release" answers are a gap; Dlubal's support is a known strength.
9. **Learning material:** tutorials for typical jobs (RC frame, core building, steel shed, basement with earth pressure), in English and later Arabic (U13).
10. **Safety net:** autosave and recovery, never a corrupt file (done), and import that never silently drops objects.

## 5. The 10 highest-impact changes for Keystone, in order

1. **Finish the calculation package (Phase 9 P9-1/P9-2) with a seismic and serviceability compliance chapter** (items 3, 6; Excel escapes E1–E5, E16). It replaces the most Excel and add-on work, and it is what reviewers see.
2. **Tables that make Excel unnecessary:** named table sets, governing-case queries, unit-safe copy, Excel round-trip on stable IDs, and stale flags (item 2; P9-2 plus T2).
3. **Per-case stiffness modifier sets** (strength/service/drift in one model), pulled from Phase 10 into Phase 9 or right after (item 12).
4. **Visible design assumptions and "explain this number":** graphical Lb/K/Cb with their sources, pier extents, and a provenance view (items 4, 20; W6).
5. **Walls:** automatic pier/spandrel detection with integrated forces (R1, P9-4), then shear wall design (D1) and **concrete schedules to DXF/Excel** (W8) (items 13, 14).
6. **One-model slab and footing design** (strips at any angle, punching with drawn perimeters, footings from signed, concurrent reactions). Pull the Phase 12 core forward to start right after Phase 9; add signed spectrum results (A4) to feed it (items 1, 15, 17).
7. **Migration kit:** `.s2k`/`.e2k` import with an import report and an automatic results comparison against the old program's tables; IFC/Revit with mapping tables and update-by-ID (items 8, section 4; P9-3).
8. **Trust programme:** publish the verification manual draft in Phase 9; tag result-changing fixes and warn on opening affected models; add a version-diff run; add cross-view consistency tests (items 5, 21).
9. **Licence model decided before the beta:** offline-capable, floating seats, free reviewer viewer and student tier, transparent all-inclusive price (item 10).
10. **UI basics that CSI only now fixes:** command palette, sorted and type-ahead lists everywhere, HiDPI, asynchronous result drawing, stale results instead of deleted ones, and the animated mechanism view for unstable models (items 7, 9, 22; P9-5).

---

## Sources

**Eng-Tips threads** (read through search summaries; Eng-Tips blocks direct fetching)
- https://www.eng-tips.com/threads/rfem6-vs-etabs.573175/
- https://www.eng-tips.com/threads/sap2000-modeling-3d-warning-error.346662/
- https://www.eng-tips.com/threads/warning-message.87026/
- https://www.eng-tips.com/threads/extreme-displacement-instability-in-etabs-model-after-analysis.586897/
- https://www.eng-tips.com/threads/sap2000-cables-large-displacement-and-warning-modelling.501053/
- https://www.eng-tips.com/threads/is-it-possible-to-recover-a-crashed-model.332472/
- https://www.eng-tips.com/threads/sap2000-file-open-error-0-and-file-open-error-3.464096/
- https://www.eng-tips.com/threads/abnormal-condition-has-occurred.424733/
- https://www.eng-tips.com/threads/error-9-on-sap2000-quot-subscript-out-of-range-quot-help.523492/
- https://www.eng-tips.com/threads/exporting-slabs-from-etabs-to-safe-transfer-loads-are-not-in-safe.380319/
- https://www.eng-tips.com/threads/transfer-loads-from-etabs-to-safe.373882/
- https://www.eng-tips.com/threads/etabs-vs-safe-area-load-summation-for-overlapping-elements.376223/
- https://www.eng-tips.com/threads/e-tabs-exporting-load-error.450588/
- https://www.eng-tips.com/threads/horizontal-reactions-from-etabs-load-export.385756/
- https://www.eng-tips.com/threads/uplift-transfer-loads-can-anyone-please-help-me-with-this-model-issue.468392/
- https://www.eng-tips.com/threads/exporting-slabs-from-etabs-to-safe-with-column-and-wall-distortions.247761/
- https://www.eng-tips.com/threads/export-fron-etabs-9-6-to-safe-12-1-1.253792/
- https://www.eng-tips.com/threads/i-export-spectral-analysis-results-from-etabs-to-safe-i.159415/
- https://www.eng-tips.com/threads/sap2000-report-output.412361/
- https://www.eng-tips.com/threads/sap-printing.479404/
- https://www.eng-tips.com/threads/print-graphics-via-api-sap2000.464282/
- https://www.eng-tips.com/threads/how-to-reduce-decimals-in-sap-2000-dispaly-results.575043/
- https://www.eng-tips.com/threads/etabs-column-unbraced-length-issue.478915/
- https://www.eng-tips.com/threads/effective-length.210819/
- https://www.eng-tips.com/viewthread.cfm?qid=468891
- https://www.eng-tips.com/threads/lateral-bracing-in-etabs.489393/
- https://www.eng-tips.com/threads/steel-design-effective-length-question.517429/
- https://www.eng-tips.com/threads/shell-element-modeling.357196/
- https://www.eng-tips.com/threads/connection-and-meshing.363808/
- https://www.eng-tips.com/threads/area-edge-constraint.395945/
- https://www.eng-tips.com/threads/sap2000-meshing-small-areas.521929/
- https://www.eng-tips.com/threads/sap2000-area-null.420974/
- https://www.eng-tips.com/threads/how-to-prevent-model-view-from-automatically-displaying-results-after-a-model-run.508598/
- https://www.eng-tips.com/viewthread.cfm?qid=501997
- https://www.eng-tips.com/threads/combinations-in-sap2000.139659/
- https://www.eng-tips.com/threads/unselect-automatic-design-load-combinations.367687/
- https://www.eng-tips.com/threads/structural-software-comparison-spreadsheet-input-welcome.487232/
- https://www.eng-tips.com/threads/software-pricing.316433/
- https://www.eng-tips.com/threads/cloud-internet-based-licensing-of-a-competitor.404942/
- https://www.eng-tips.com/threads/exporting-revit-model-to-etabs.484060/
- https://www.eng-tips.com/threads/revit-to-etabs-link.245497/
- https://www.eng-tips.com/threads/etabs-and-revit-structure.243193/
- https://www.eng-tips.com/threads/units-horror-show.456878/
- https://www.eng-tips.com/threads/export-from-etabs.148279/
- https://www.eng-tips.com/threads/etabs-excel-api.461888/
- https://www.eng-tips.com/threads/etabs-api-using-excel-vba.521067/
- https://www.eng-tips.com/threads/is-there-an-option-to-export-averaged-shell-stress-in-sap2000-v23-to-xls.495485/
- https://www.eng-tips.com/threads/import-export-sap2000-to-excel-or-to-acess-with-the-oapi.388555/
- https://www.eng-tips.com/threads/weird-results-from-etabs.486153/
- https://www.eng-tips.com/threads/pier-labeling-individual-walls-amp-grouped-cores.412620/
- https://www.eng-tips.com/threads/shear-wall-results.248437/
- https://www.eng-tips.com/threads/etabs-2016-problems-in-bending-moment-of-wall-pier.460770/
- https://www.eng-tips.com/threads/etabs-pier-vs-spandrel.443173/
- https://www.eng-tips.com/threads/etabs-pier-wall-forces-why-does-shear-22-vary-over-story-height.446537/
- https://www.eng-tips.com/threads/concrete-shear-wall-design-etabs-spreadsheet.351749/
- https://www.eng-tips.com/threads/version-9-slow-displaying-results.123757/
- https://www.eng-tips.com/threads/etabs-v18-errors-issues.474348/
- https://www.eng-tips.com/threads/etabs-slow-performance.365123/
- https://www.eng-tips.com/threads/structural-steel-design-software-opinions.445143/
- https://www.eng-tips.com/threads/etabs-vs-ram.212653/
- https://www.eng-tips.com/threads/sap-or-etabs.352162/
- https://www.eng-tips.com/threads/sap2000-vs-etabs.183989/
- https://www.eng-tips.com/threads/huge-difference-in-etabs-vs-tekal-structural-designer.470444/
- https://www.eng-tips.com/threads/cracked-section-properties-for-wind-load-analysis.526240/
- https://www.eng-tips.com/threads/shear-wall-cracked-factor-for-wind-drift-check.338733/
- https://www.eng-tips.com/threads/stiffness-modifiers-is-this-the-correct-procedure.458217/
- https://www.eng-tips.com/viewthread.cfm?qid=475338
- https://www.eng-tips.com/threads/property-modifier-in-etabs.377873/
- https://www.eng-tips.com/threads/response-spectrum-scale-factor.515952/
- https://www.eng-tips.com/threads/response-spectrum-analysis-with-etabs.154690/
- https://www.eng-tips.com/threads/modal-response-analysis-shear-scaling.264324/
- https://www.eng-tips.com/threads/etabs-response-spectrum-analysis-walls-attracting-too-much-load.369434/
- https://www.eng-tips.com/threads/modal-response-spectrum-analysis-forces-for-foundation-design.453726/
- https://www.eng-tips.com/threads/base-shear-from-etabs.208615/
- https://www.eng-tips.com/threads/designing-chords-and-collectors-using-etabs.229535/
- https://www.eng-tips.com/threads/etabs-2016-diaphragm-forces.439663/
- https://www.eng-tips.com/threads/simple-way-to-get-total-force-transferred-from-walls-to-diaphragms-rsa.501281/
- https://www.eng-tips.com/threads/analysis-of-irregular-shaped-structures-diaphragms.501799/
- https://www.eng-tips.com/threads/etabs-22-api-section-cut-forces.526157/
- https://www.eng-tips.com/threads/chord-force-transfer.445667/
- https://www.eng-tips.com/threads/diaphragm-chord-design-rigid-diaphragm-analysis.436092/
- https://www.eng-tips.com/threads/concrete-column-design-etabs-or-ram-to-revit-for-scheduling.500093/
- https://www.eng-tips.com/threads/csi-etabs-safe-fem-rebar-contour-export.518189/
- https://www.eng-tips.com/threads/optimizing-workflow.504452/
- https://www.eng-tips.com/threads/etabs-and-autocad.232296/
- https://eng-tips.com/viewthread.cfm?qid=361222
- https://www.eng-tips.com/threads/design-strip-for-irregular-flat-slab.470645/
- https://www.eng-tips.com/threads/ram-concept-bentley-licensing-and-vs-safe.507086/
- https://www.eng-tips.com/threads/best-slab-fe-package.177947/
- https://www.eng-tips.com/threads/post-tension-slab-design-software.413176/
- https://www.eng-tips.com/threads/sloping-hollow-core-or-one-way-slabs-in-etabs.336418/
- https://www.eng-tips.com/threads/modelling-of-ramp-on-etabs.301838/
- https://www.eng-tips.com/threads/how-to-model-the-split-levels.308997/
- https://www.eng-tips.com/viewthread.cfm?qid=485913
- https://www.eng-tips.com/viewthread.cfm?qid=336337
- https://www.eng-tips.com/threads/ramps-on-etabs.261084/
- https://www.eng-tips.com/threads/irregular-shaped-manual-floor-mesh.421937/
- https://www.eng-tips.com/threads/modelling-walls-that-dont-line-up-in-etabs.481760/
- https://www.eng-tips.com/threads/etabs-slab-meshing.328522/
- https://www.eng-tips.com/threads/user-defined-wind-loads-amp-diaphragms.449130/
- https://www.eng-tips.com/threads/comment-on-csi-etabs-other-programs-too-regarding-eurocode-8.473910/
- https://www.eng-tips.com/threads/p-delta-preset-analysis-in-etabs.468818/
- https://www.eng-tips.com/threads/etabs-9-7-4-wall-stiffness-modifiers.342187/
- https://www.eng-tips.com/threads/where-to-find-help-on-sap2000-v21-oapi.466159/
- https://www.eng-tips.com/threads/c-sap2000-api-v26-2-0-load-patterns-not-appearing-in-load-pattern-definitions-table-despite-being-created.561517/
- https://www.eng-tips.com/threads/open-older-version-files-in-a-later-version.304487/
- https://www.eng-tips.com/threads/different-etabs-analysis-results-of-the-exact-same-file-on-different-computer.495893/ (title only)
- https://www.eng-tips.com/threads/etabs-19-vs-etabs-18.504575/
- https://www.eng-tips.com/threads/etabs-removed-connection-design-and-detailing-capabilities.486761/
- https://eng-tips.com/viewthread.cfm?qid=489183
- https://www.eng-tips.com/threads/bending-moments-in-slabs-shells-using-sap2000.342029/
- https://www.eng-tips.com/threads/sap2000-api-external-analysis-results.453046/

**CSI primary sources** (release notes read in full)
- SAP2000 v27.0.0 release notes: https://www.csiamerica.com/software/SAP2000/27/ReleaseNotesSAP2000v2700.pdf
- SAP2000 v27.1.0: https://www.csiamerica.com/software/SAP2000/27/ReleaseNotesSAP2000v2710.pdf
- SAP2000 v26.2.0: https://www.csiamerica.com/software/SAP2000/26/ReleaseNotesSAP2000v2620.pdf
- SAP2000 v25.3.0: https://www.csiamerica.com/software/SAP2000/25/ReleaseNotesSAP2000v2530.pdf
- ETABS v22.7.0 (+22.6.0): https://www.csiamerica.com/software/ETABS/22/ReleaseNotesETABSv2270plus2260.pdf
- ETABS v22.1.0 (+22.0.0): https://www.csiamerica.com/software/ETABS/22/ReleaseNotesETABSv2210plus2200.pdf
- ETABS v22.4.0 (AMD solver incident, via search summary): https://www.csiamerica.com/software/ETABS/22/ReleaseNotesETABSv2240.pdf
- CSI KB, Lost accuracy: https://wiki.csiamerica.com/display/kb/Lost+accuracy
- CSI KB, Numerical problems FAQ: https://web.wiki.csiamerica.com/wiki/spaces/kb/pages/2000125/Numerical+problems+FAQ
- CSI ETABS KB, lost digits / ill-conditioning: https://web.wiki.csiamerica.com/wiki/spaces/etabs/pages/1474683/Lost+digit+of+accuracy+and+Ill-Conditions
- CSI KB, Cloud Sign-in Licensing: https://wiki.csiamerica.com/display/kb/Cloud+Sign-in+Licensing
- CSI KB, Remote License Checkout Utility: https://web.wiki.csiamerica.com/wiki/spaces/kb/pages/306708481
- CSI licensing overview: https://www.csiamerica.com/sales/licensing-overview
- CSI SAP2000 enhancements page: https://www.csiamerica.com/products/sap2000/enhancements
- CSI ETABS KB, torsional irregularity for RSA: https://web.wiki.csiamerica.com/wiki/spaces/etabs/pages/1474589/Torsional+Irregularities+check+for+Response+Spectrum+Analysis+RSA
- CSI SAFE KB, punching-shear FAQ: https://web.wiki.csiamerica.com/wiki/spaces/safe/pages/1802675/Punching-shear+FAQ
- CSI ETABS verification introduction: https://docs.csiamerica.com/manuals/etabs/Verification/Introduction.pdf
- CSI help, program default display units: https://docs.csiamerica.com/help-files/sap/Menus/Options/Set_Program_Default_Display_Units.htm

**Practice articles, add-on vendors and blogs**
- STRUCTURE magazine, "The Ins and Outs of the Software Black Box": https://www.structuremag.org/article/the-ins-and-outs-of-the-software-black-box/
- NCSEA Summit handout (Stasulis), "Black Box Modeling": https://www.structuremag.org/app/uploads/2024/10/2022-NCSEA-Summit-Handouts_Stasulis.pdf
- BuildCore, common ETABS mistakes: https://www.buildcoreengineering.com/blog/common-mistakes-engineers-make-in-etabs
- CalcTree, ETABS results vs Excel calcs: https://www.calctree.com/blog/why-your-etabs-results-and-your-excel-calc-dont-talk-to-each-other
- Tilman Engineering, Seismic Irregularities Tool: https://tilmanllc.com/1_21_seismic-irregularities-tool.html
- etabs-mcp code checks: https://glama.ai/mcp/servers/Moha2005269/etabs-mcp/tools/etabs_code_checks
- ExcelCrib ETABS Column Design Companion: https://www.excelcrib.com/downloads/Plug-ins/ETABS-CDC.html
- struct.digital, software shouldn't be a black box: https://struct.digital/blog/why-structural-engineering-software-shouldnt-be-a-black-box
- Graitec, verifying analysis results: https://graitec.com/uk/blog/verify-structural-analysis-software-results/
- sheerforceeng, unstable/ill-conditioned fix: https://sheerforceeng.com/2021/12/17/structure-is-unstable-or-ill-conditioned-etabs-warning-fix/
- sheerforceeng, ETABS API through Excel: https://sheerforceeng.com/2021/09/17/etabs-oapi-api-how-to-crack-automation-speed-secrets-using-vba-and-excel/
- thestructuralworld, slow ETABS analysis: https://www.thestructuralworld.com/2018/05/18/why-etabs-takes-too-long-to-run-analysis/
- thestructuralworld, base shear scaling: https://www.thestructuralworld.com/2019/05/24/2-methods-on-how-to-scale-base-shear-in-etabs/
- thestructuralworld, torsional irregularity: https://www.thestructuralworld.com/2024/02/25/how-to-perform-torsional-irregularity-check-in-etabs-model/
- Sephora Systems, ETABS hardware needs: https://sephorasystems.com/journal/etabs-hardware-needs-structural-engineer-nigeria
- Medium, Excel-driven ETABS modelling: https://hakan-keskin.medium.com/from-drawings-to-etabs-in-minutes-excel-driven-structural-modeling-with-python-6739715990c8
- El-Kateb, structural modelling notes (ETABS, ECP): https://www.1civil.com/files/Mahmoud%20El-Kateb/STRUCTURAL%20MODELING%20NOTES%20-%20rev.3.5.pdf
- SJSU CE 160 SAP2000 lab notes (sign convention): https://www.sjsu.edu/people/steven.vukazich/docs/160%20SAP%202000%20Lab%206%20notes.pdf
- ztwocents, punching shear ratio in SAFE: https://ztwocents.wordpress.com/2010/05/04/punching-shear-ratio-in-safe/

**Comparison and review sites** (snippets where marked)
- steelcalculator.app comparison: https://steelcalculator.app/reference/steel-design-software-comparison/
- Under the Hard Hat, best structural software: https://underthehardhat.org/infrastructure/design-en/best-structural-engineering-software/
- aec+tech SAP2000 pricing: https://www.aecplustech.com/tools/sap2000
- Sehat Dr SAP2000 review (snippet): https://www.sehatdiri.com/2026/05/csi-sap2000-ultimate-honest-review.html
- Sehat Dr SAP2000 alternatives (snippet): https://www.sehatdiri.com/2026/05/csi-sap2000-ultimate-alternative-software.html
- TrustRadius SAP2000 (snippet): https://www.trustradius.com/products/csi-sap2000/reviews
- TrustRadius ETABS comparisons (snippet): https://www.trustradius.com/compare-products/csi-etabs-vs-revit
- SoftwareAdvice RFEM (snippet): https://www.softwareadvice.com/product/503263-RFEM/
- Quora on RFEM (snippet): https://www.quora.com/Do-you-know-the-Structural-Analysis-Software-RFEM-by-Dlubal
- ResearchGate, ETABS vs SAP2000 vs SAFE: https://www.researchgate.net/post/Which-is-better-in-your-opinion-ETABS-SAP2000-SAFE
- ResearchGate, SAP2000 vs ETABS moment results: https://www.researchgate.net/post/Comparison_of_SAP2000_and_Etabs_moment_results
- SEFI forum, STAAD vs ETABS differences: https://www.sefindia.org/forum/viewtopic.php?p=75064
- Autodesk forum, Robot vs CSI with Revit (snippet): https://forums.autodesk.com/t5/robot-structural-analysis-forum/robot-vs-csi-products-for-use-with-revit/td-p/7707428
- Grey-market listing (price-pressure indicator): https://licensestore.it.com/product/csi-sap2000-ultimate-26/

**Vendor forums and documentation of other programs**
- Dlubal Community, RFEM 6 file size and performance: https://community.dlubal.com/t/rfem-6-file-size-and-performance-vs-rfem-5/2241
- Dlubal customer review 000028: https://www.dlubal.com/en/company/references/customer-reviews/000028
- Dlubal KB, printout report in RFEM 6: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001683
- Dlubal manual, design check details (steel): https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6-steel-design/000286
- Dlubal KB, reducing load combinations: https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001763
- Speckle Community, Tekla – SAP2000: https://speckle.community/t/tekla-sap2000/7139
- BuildSoft, from SAP2000 to Tekla Structures: https://support.buildsoft.eu/knowledge-base/from-sap2000-to-tekla-structures/
- Tekla user assistance, SAP2000 link: https://support.tekla.com/doc/tekla-structures/2026/int_sap2000
- SCIA Engineering Report architecture: https://help.scia.net/24.0/en/output_report/engineeringreport/architecture.htm

**Earlier Keystone research reused:** `docs/research/engineer-feedback.md` (Techjockey reviews, Speckle Revit → SAP2000 v24 transfer, IDEA StatiCa link limits).
