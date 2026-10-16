# Future-plan research: code editions, engineer workflow, Middle East (research notes)

> Collected 2026-10-16 by web research (search summaries plus a few full pages). Paraphrased; short quotes only; no personal names. Confidence labels in each section are binding; items marked [K] or UNVERIFIED are background knowledge to be checked. Scribd/mirror copies of codes were deliberately not used.

## Design-code editions and industry trends

KEYSTONE RESEARCH REPORT (date 2026-10-16). No files edited. Confidence tags: [M]=multiple sources, [F]=few, [S]=single, [K]=my background knowledge, not verified this session. Search tools returned summaries, so clause-level details are unverified.

## 1. Design-code editions and timelines

**Second-generation Eurocodes (highest priority)**
- CEN/TC 250 timetable is common to all parts [M: JRC, NSAI, Dlubal, BSI]. Definitive texts go to national standards bodies (DAV) by 30 Mar 2026 at the latest. Date of publication (DoP) is 30 Sep 2027, the deadline for national implementation. Date of withdrawal (DoW) is 30 Mar 2028, when conflicting national standards (the first generation) must be withdrawn.
- The Commission update of Jan 2026 says all formal votes under mandate M/515 finished in Nov 2025 [F: strusoft/JRC search snippet].
- National Annexes will lag. NSAI Ireland expects national annexes from 30 Sep 2027 and all parts available by Mar 2027 [S]. BSI withdraws the first generation on 30 Mar 2028 [F].
- Parts we care about:
  - EN 1993-1-1:2022. CEN lists publication on 15 Dec 2022; the text is dated Nov 2022 [F]. It supersedes the 2005 edition.
  - EN 1992-1-1:2023. BSI listed BS EN 1992-1-1:2023 in Jan 2024 as superseding 2004+A1:2014 [S]. It also absorbs parts of EN 1992-2 and EN 1992-3.
  - EN 1990:2023. Catalogues conflict [F]. One says the base EN 1990:2023 was withdrawn effective 18 Mar 2026. Another says EN 1990-1:2023+A1:2026 was published 16 Apr 2026, and an A2 amendment is in ballot. EN 1990 is now split into Part 1 (new structures) and Part 2 (existing structures).
  - EN 1998-1-1: I could not confirm the final publication date [F]. It is split into EN 1998-1-1 and 1-2. Sources analyse FprEN 1998-1-1:2024, with publication targeted for 2025–26.
  - EN 1995-1-1:2025 (timber). CLT is fully codified for the first time, and connections and fire design (EN 1995-1-2) are revised [S, sponsored webinar].
- Main technical changes affecting member-design software:
  - EN 1993-1-1 [F: Bureau et al. 2022, Imperial/ETH; formal-vote text]:
    - New lateral-torsional buckling reduction-factor formulation.
    - Simplified stability flowchart linking global analysis, imperfections and verification.
    - New buckling methods for mono-symmetric sections in an annex.
    - Scope extended to S700 and elliptical hollow sections.
    - New Class 3 method, revised classification, improved torsion resistance, simplified fatigue.
    - Simple web-bearing check that removes the separate web-buckling check.
    - The 2005-generation Annex A/B interaction (Method 1/2) is likely replaced. This is [K], so verify.
  - EN 1992-1-1 [F: Concrete Centre, Springer 2025, PW]:
    - Punching shear is rebuilt on the Critical Shear Crack Theory. The control perimeter moves to 0.5·dv from the column face. Concrete and shear-reinforcement contributions are treated separately.
    - There is a new mechanical model for shear without shear reinforcement.
    - Updated ductility rules, with the ductility-class/strain-based detail unverified.
  - EN 1998-1-1 [F]:
    - New seismic hazard and spectra definitions.
    - Revised ductility classes.
    - Operational limit state verification.
    - Displacement-based approach and antiseismic devices.
  - EN 1990 [F]: the combination changes were not found in search. Treat the first-gen ψ-factor tables as needing re-verification against the new Part 1.
- Vendor support:
  - SAP2000 v27.0.0 (Jan 2026) added concrete frame design to EN 1992-1-1:2023 and to ACI 318-25 [S: CSI release notes]. That makes CSI the first major vendor visible with EN 1992 second generation.
  - RFEM 6: Dlubal's FAQ (27 Nov 2025) says full second-generation implementation depends on the standards and national annexes being finished [S]. The concrete add-on lists only first-generation NAs.
  - ETABS: no second-generation EN 1992 found.

**ACI 318-25** (print edition 9 Jul 2025) [M: StructurePoint, Informed Infrastructure, STRUCTURE mag, ICC, ENR]
- One-way shear equations refined with a lower bound on Vc. It reverts to 318-14 equations for cantilever retaining walls, basement walls, pile caps on closely spaced piles and rigid shallow foundations.
- Hooked-bar development equation revised.
- New sustainability appendix and performance-based wind design appendix.
- Relief from the severe shear design requirements for special shear walls in 318-19.
- Chapter 17 anchorage: new strength reduction factors and an overturning-moment term in the tension-shear interaction.
- Perimeter-beam transverse reinforcement is stricter (structural integrity).
- Post-installed bar and shear-friction updates.
- Vendor support: SAFE 23 has ACI 318-25 slab design. SAP2000 v27 has ACI 318-25 frame design. ETABS shear-wall design with ACI 318-25 is implied by a v23.1 fix. Adoption through IBC 2027 is [K].

**AISC 360-22, 341-22, 358-22**
- 360-22 is the basis for the 16th Steel Construction Manual. Items relevant to member design [F: AISC comparison page, RISA, Little P.Eng.]:
  - Stability and direct analysis clarifications.
  - Seismic braced-frame alignment with ASCE 7-22.
  - Updated ASTM grades.
  - New section A5 on approvals, and design-document requirements moved from the Code of Standard Practice.
  - New shear-lag factors for slotted HSS, and compression members with bracing offset from the shear center (from a draft, so verify).
  - The official AISC comparison document is the authoritative list, and we should read it.
- AISC 341-22 added SpeedCore (concrete-filled coupled composite plate shear walls) and an appendix on nonlinear response history verification. AISC 358-22 added DuraFuse and widened RBS limits [M].
- The next 341 edition had a public draft in Mar 2025 and is expected as a 2027 edition [S]. It changes brace and column seismic width-to-thickness limits, special truss moment frames, and composite plate shear wall base connections. No "341-26" exists.
- Vendor support: SAP2000 has had AISC 360-22 since v25.2. ETABS v22.6 added SpeedCore per 360-22 [S].

**ASCE 7-22 vs ASCE 7-28** [F]
- ASCE says the next edition will be published in 2028. The public proposals deadline was 1 Dec 2024.
- A 45-day public comment on a Chapter 11 supplement to 7-22 ran 13 Jul to 30 Aug 2026.
- I found no draft content for 7-28. It is [K] that the 2027 IBC cycle will still reference 7-22.

## 2. Industry trends 2024–2026

- **Embodied carbon / LCA.**
  - SE 2050 has over 150 firms, over 1,000 projects in a public database, and 250 action plans [S, 2025 slides]. Benchmarks are planned.
  - EC3 and EPD-based GWP are computed as quantities × kgCO2e per unit [S].
  - California Buy Clean thresholds reportedly tighten from 1 Jan 2026 [S, secondary; verify].
  - RFEM 6/RSTAB 9 already has a CO2 emission estimation add-on with per-material unit emissions and a minimum-CO2 optimization target (Dlubal docs, 2022 KB, updated Mar 2026) [M]. This is the benchmark feature.
  - ACI 318-25 adds a sustainability appendix [M].
  - EN 15978 is [K], not researched.
- **Performance-based seismic.**
  - ASCE 7-16 Chapter 16 rewrote nonlinear response history. It was seldom used in practice, and PEER tall-building guidance was used instead [F].
  - AISC 341-22 added an NLRHA verification appendix [M].
  - EN 1998 second generation adds displacement-based and operational limit state methods [F].
  - ACI 318-25 adds a performance-based wind appendix [M].
  - ASCE 41-23 and ASCE 7-28 content was not found.
- **Mass timber.**
  - The 2024 IBC added tall mass timber Types IV-A/B/C [M: ICC pages].
  - EN 1995-1-1:2025 codifies CLT [S].
  - NDS 2024 was not verified.
- **AI.**
  - Startups include Stru AI (about $4.7M seed, Jun 2026), Structured AI (YC F25, drawing QA/QC with human final calls), and GenDen-AI (prompt-driven layout generation, promotional) [F, mostly press and profile pages].
  - Real today: drawing and document review, takeoff, layout generation, copilots for scripting and reports.
  - Hype or unproven: autonomous code-checked design.
  - I found no liability sources. [K]: the engineer of record keeps responsibility, so deterministic, auditable calculations with traceable clause references are the differentiator.
- **BIM / openBIM.**
  - IFC 4.3 was approved by ISO and published in Apr 2024 as ISO 16739-1:2024 [F]. The edition naming is inconsistent across sources.
  - Speckle, the IFC structural analysis model entities (IfcStructuralAnalysisModel etc.), and digital twins were not substantiated by this search [K only].
- **Automation APIs.**
  - Dlubal released a Python gRPC API in Jan 2025 for RFEM/RSTAB/RSECTION, aimed at parametric modeling and optimization. It also keeps a SOAP Python client and in-app Python scripting [M].
  - SAP2000 has a COM OAPI with community wrappers such as ak_sap [S].
  - Grasshopper/Karamba3D were not found [K only].

## 3. Ranked implications for Keystone (about 20)

Timing assumes today is Oct 2026.
1. **EN 1992-1-1:2023 member design** (flexure, shear without stirrups, punching via CSCT, ductility). Target a beta by mid-2027 and release before DoP on 30 Sep 2027. Keep the 2004 version selectable until each country's national annex is available. Tie: DoW 30 Mar 2028 [M]; SAP2000 v27 already ships it [S]. Confidence: high on timeline.
2. **EN 1993-1-1:2022 member design** (new LTB, mono-symmetric buckling, Class 3 method, web bearing, S700, elliptical hollow sections). Target H1 2027 and ship alongside item 1. Tie: published Dec 2022 [F]. Because there are no national annexes yet, build the NDP framework as the extension point.
3. **ACI 318-25 alongside 318-19**, as a code-edition switch. Target Q1–Q2 2027, before the IBC 2027 adoption wave [K]. Priority items: one-way shear changes, the hooked-bar development equation, special shear wall relief, anchorage Chapter 17, perimeter beam stirrups. Tie: published Jul 2025 [M]; SAP2000 v27 and SAFE already support it.
4. **AISC 360-22 alongside 360-16.** Do this first among the US items, in H1 2027 at the latest. Start from the official AISC comparison document. Tie: SAP2000 has supported it since v25.2 [S].
5. **EN 1990 combinations and Part 1/Part 2 structure.** Re-verify ψ-factors and combinations against EN 1990-1:2023+A1:2026 before the Eurocode member-design releases. Tie: catalogues conflict, so check the CEN catalogue [F].
6. **EN 1998-1-1/1-2 second generation spectra, ductility classes, displacement-based method.** Target 2027–28 after the member-design items. Tie: the final publication date was not confirmed [F].
7. **National Annex / NDP data pipeline.** Make NDPs versioned data per edition and per country, with the annexes that arrive after DoP loadable as data rather than code. Tie: national annexes lag, from 30 Sep 2027 in Ireland [S].
8. **Edition-aware design and report architecture.** Support multiple code editions side by side with explicit clause tags and edition stamping in calculation reports. This underpins items 1–6.
9. **Embodied-carbon quantity and GWP report from the model.** Cover mass, volume, rebar estimate and unit-GWP tables, with EPD import and EC3 CSV export. Target H1 2027 (quantities report) with LCA integration after. Tie: SE 2050 [S], RFEM CO2 feature [M], ACI 318-25 sustainability appendix [M].
10. **Material-choice optimization against a CO2 objective** (section-size and grade swap suggestions). Target 2028. Tie: RFEM has a minimum-CO2 optimization [M].
11. **Public Python API** (stable, versioned, headless, with scripting inside the app). Target H2 2026 to H1 2027. Tie: Dlubal's gRPC API in Jan 2025 [M]; SAP2000 community wrappers show demand [S].
12. **IFC import/export for structural models**, including the IFC 4.3 structural analysis entities and a geometry-only baseline. Target 2027. Tie: ISO 16739-1:2024 [F]; interoperability claims are [K].
13. **Speckle connector and Grasshopper/Rhino link (Karamba-style parametric loop).** Target 2027–28, after the Python API. [K]; no sources found.
14. **AISC 341-22/358-22 seismic detailing** (SpeedCore, NLRHA appendix, prequalified connections) and a 341 next-edition watch. Plan for the 2027 edition [S]. Phase after AISC 360-22.
15. **Nonlinear response history and performance-based workflows** (ASCE 7 Chapter 16, ASCE 41 style acceptance criteria, fiber or plastic hinge models, PEER-style reporting). Target 2028. Tie: AISC 341-22 appendix and EN 1998 operational limit state [M]; Chapter 16 was little used because of cumbersome requirements [F]. A low-friction workflow is a differentiator.
16. **ASCE 7-28 readiness watch.** Track the public drafts and design the load-combination and spectra modules as edition-versioned data. Expect publication around 2028 [F]. Do not code against drafts. This is a trigger item, not a build item.
17. **Mass timber design** (CLT panels, NDS 2024 and EN 1995-1-1:2025 connections and fire). Target 2028+, as demand justifies. Tie: IBC 2024 Type IV-A/B/C [M]; EN 1995 second generation [S].
18. **AI assistance with guardrails:** natural-language model checks, code-clause explanations, report drafting, model QA. The engine stays deterministic, and every AI suggestion is reviewable. Target pilot 2027. Tie: startups focus on QA and layout [F]; liability stays with the engineer [K].
19. **Cloud collaboration and sync** (versioned models, comments, share links), with iPad as a review/viewer client. Target 2027–28. Tie: general trend [K], not researched this session.
20. **Digital twin and monitoring hooks** (sensor data import and model-updating). Defer beyond 2028 unless a customer asks. Tie: not substantiated by this search [K].

## Known gaps to verify next
- The official CEN catalogue status for each part (EN 1990, 1992-1-1, 1998-1-1).
- The list of EN 1992/1993 changes affecting Keystone's Method 1/2 interaction and the ductility rules, from the published texts.
- ASCE 7-28 draft content and ASCE 41-23.
- EN 15978, digital twins, liability and Speckle details.
- The ETABS support timeline.

## URLs
- https://eurocodes.jrc.ec.europa.eu/second-generation-eurocodes
- https://eurocodes.jrc.ec.europa.eu/news/second-generation-eurocodes-milestones-achieved
- https://eurocodes.jrc.ec.europa.eu/faq
- https://www.nsai.ie/images/uploads/general/2nd_Gen_Eurocodes_leaflet.pdf
- https://strusoft.com/?p=53361
- https://eurocodes.jrc.ec.europa.eu/publications/structural-magazine-n-258-eurocode-8-second-generation-special-issue
- https://www.eucentre.it/en/?p=36792
- https://ice.org.uk/events/recorded-lectures/the-2nd-generation-of-eurocode-8-key-changes-and-implications-for-the-uk
- https://iteh.es/catalog/standards/cen/4d0f4823-c686-4623-be9a-3516f446c30a/en-1993-1-1-2022
- https://genorma.com/en/standards/en-1993-1-1-2022
- https://newsteelconstruction.com/wp/new-and-revised-codes-and-standards-from-bsi-updates-january-2024
- https://genorma.com/en/standards/en-1990-1-2023-a1-2026
- https://iteh.es/catalog/standards/cen/6aad58da-1470-467f-9f37-4657dcf5d4af/en-1990-2023
- https://spiral.imperial.ac.uk/entities/publication/edf41ee2-eb49-4f5d-bbea-3c6c75bcd38c
- https://artikeldatenbank.ernst-und-sohn.de/artikel/stco-2022-4-revision-of-en-1993-1-1-design-rules-for-structu-43774
- https://bcsa.org.uk/upload/Resources/The Future of Steel/Presentations/Dr David Moore Eurocodes Presentation - EN 1993 Part 1, Part 8 and Part 10.pdf
- https://concretecentre.com/News/2022/Next-Generation-Eurocode-2.aspx
- https://link.springer.com/article/10.1617/s11527-025-02649-2
- https://ace.il.pw.edu.pl/EN-1992-1-1-2023-a-new-look-at-the-issue-of-punching-shear-design,207106,0,2.html
- https://www.structurepoint.org/pdfs/ACI-318-25-Code-Revisions-Impact-on-StructurePoint-Software.pdf
- https://informedinfrastructure.com/post/code-update-aci-code-318-25-updates-you-need-to-know
- https://www.structuremag.org/article/aci-318-25-changes-to-anchorage-and-reinforcing-bar-provisions/
- https://digital.bnpmedia.com/article/CODES+%26+STANDARDS/5013486/849898/article.html
- https://shop.iccsafe.org/part-1-an-overview-of-significant-changes-in-aci-318-25.html
- https://aisc.org/publications/steel-standards/aisc-360/comparison
- https://blog.risa.com/risa-whats-new-in-ansi/aisc-360-22
- https://www.littlepeng.com/single-post/comparison-of-ansi-aisc-360-22-to-ansi-aisc-360-16
- https://www.structuremag.org/news-post/aisc-releases-new-version-of-specification-for-structural-steel-buildings-ansi-aisc-360-22/
- https://www.structuremag.org/news-post/aisc-releases-updated-seismic-standards-ansi-aisc-341-22-and-ansi-aisc-358-22/
- https://support.tekla.com/doc/tekla-structural-designer/2026/ref_changes_aisc_341_22
- https://www.structuremag.org/news-post/draft-aisc-seismic-provisions-available-for-public-comment/
- https://www.asce.org/communities/institutes-and-technical-groups/structural-engineering-institute/committees/sei-board-of-governors/sei-technical-community-executive-committee/asce-7-28-minimum-design-loads-and-associated-criteria-for-b
- https://asce.org/communities/institutes-and-technical-groups/structural-engineering-institute/asce-7-and-sei-standards
- https://www.structuremag.org/news-post/asce-seeks-comments-on-supplement-to-professional-standard/
- https://www.csiamerica.com/software/SAP2000/27/ReleaseNotesSAP2000v2700.pdf
- https://csiamerica.com/products/sap2000/enhancements
- https://www.csiamerica.com/products/safe/enhancements
- https://www.csiamerica.com/software/ETABS/23/ReleaseNotesETABSv2320.pdf
- https://www.csiamerica.com/software/SAP2000/25/ReleaseNotesSAP2000v2520.pdf
- https://dlubal.com/en/support-and-learning/support/product-features/001716
- https://www.dlubal.com/en/support-and-learning/support/faq/005756
- https://dlubal.com/pt/apoio-e-formacao/apoio/base-de-dados-de-conhecimento/001755
- https://www.dlubal.com/en/img/062045
- https://www.dlubal.com/pl/img/055229
- https://github.com/Dlubal-Software
- https://github.com/rpakishore/ak_sap
- https://www.buildingsmart.org/ifc-4-3-approved-as-a-final-standard/
- https://www.buildingsmart.org/?p=29521
- https://infralens.in/code/ISO-16739-1-2024 (secondary, unreliable)
- https://ceae.ku.edu/sites/ceae/files/images/Structures%20Conference/2025/Lombardi-presentation.pdf
- https://www.structuremag.org/news-post/sei-se2050-commitment-program/
- https://sites.google.com/view/seaonc-sdc-resources/home/design-process/pre-design
- https://www.caplight.com/company/stru
- https://www.ycombinator.com/companies/structured-ai/jobs/RlOLgPZ-structural-design-engineer-founding-team-consultant
- https://techbullion.com/with-genden-ai-everyone-is-an-engineer/
- https://www.istructe.org/events/hq/2026/mass-timber-design-to-the-new-eurocode-5/
- https://www.iccsafe.org/products-and-services/mass-timber/
- https://shop.iccsafe.org/mass-timber-and-the-2024-ibc-online-live.html
- https://lsc-pagepro.mydigitalpublication.com/article/Shaking+Up+the+Approach+to+Nonlinear+Analysis/4381219/767927/article.html

## How engineers work beyond the solver

KEYSTONE RESEARCH: ENGINEER WORKFLOW BEYOND THE SOLVER (no files edited)

Method and limits: 8 WebSearches. I did not WebFetch full articles, so many findings come from search summaries. The IStructE 2016 Arup paper is paywalled and I saw only its abstract. I found no large-sample industry survey. Evidence is mostly trade articles, vendor/academic case studies and old Eng-Tips threads. Confidence labels: MANY = 3+ independent sources, FEW = 2, SINGLE = 1. Items marked "(prior knowledge)" were not verified in this session and should be checked before they go into the plan. I did not research small-vs-large firms, foundation hand-off, quantity take-off or cost beyond what the sources below touch, so those are the weakest areas.

1. PROJECT WORKFLOW AND TOOLS
- Tools in use: engineers mix tools. Posters describe RISA plus Mathcad for most routine design, Excel for post-processing and independent checks, and hand calcs scanned and merged into a PDF calc package with a common header and footer. VBA spreadsheets are slowly being replaced by Python. Tedds is suggested as a transparent "hand calc style" alternative. [Eng-Tips threads, FEW, dated 2005-2021]
- Black-box pain: some posters say commercial code checks don't show intermediate steps, so they use them only for order-of-magnitude checks. One argued that reviewers trust a Mathcad-style worksheet more than an equivalent Excel sheet. [FEW, forum opinion]
- Analysis-first vs BIM: many firms still start in RAM/RISA/ETABS from the architect's 2D CAD, then maintain a second, disconnected BIM model. [Autodesk/KONSTRU blog, SINGLE, vendor source]
- Pain points seen in the sources:
  - Re-importing or rebuilding the model on every revision.
  - Loss of boundary conditions in transfer.
  - Unclear ownership of which program controls which element.
- Rebar detailing: the chain runs structural model, then design reinforcement, then detailed rebar model, drawings and schedules (Autodesk University/CADS RebarCAD). Poor host-model quality pushes errors downstream. Rebar errors can surface only at fabrication or construction, causing rework. Bar sizes, spacing, cover, laps and anchorage must come from engineering information. [FEW, vendor/consultancy]
- Hours spent per step were not measured anywhere I found.

2. CALC PACKAGES AND CHECKING
- Plan-checker expectations (Structure magazine, building officials):
  - Calcs must cite the currently adopted code and standards. The most common comment is that calculations are outdated.
  - Calcs must cover all major elements.
  - Engineering judgment must be explained briefly.
  - Irregularities and redundancy must be flagged, for example how a re-entrant-corner increase was applied.
  - The special-inspection statement must be project-specific, with extent and frequency.
  - Resubmittals need cloud marks, revised sheet and calc page references, and a response letter.
  - Local checklists vary. Examples: Visalia and Fresno require full vertical and lateral calcs, truss calcs and a wet signature. [MANY: Structure magazine plus several city checklists]
- Checking regimes (IStructE):
  - Graded checks run from spot checks to a full review, scaled by risk and aligned to the Plan of Work.
  - Their calc-model certificate expects the checker to confirm that data is accurate, complete and appropriate, and that results match inputs and expectations.
  - Category III means a different firm re-derives the design independently, often without seeing the calcs. This is usual on bridges and nuclear/offshore work. [FEW]
- Software output verification: Arup (IStructE 2016) says FEA is inherently approximate and that larger and automatically generated models hide user errors. It proposes numerical "debugging" techniques. [SINGLE, abstract only]
- Common model errors (low quality, generic tutorials and a consultant post): wrong geometry, loads (wrong pattern, missed areas, wrong direction), and material properties. [FEW, weak]
- Authority review guides, for example the Massachusetts independent structural engineering review guide, exist but I did not read them (URL below).
- Prior knowledge, unverified: typical reviewer-caught issues include unconnected nodes and mechanisms, a missing diaphragm or rigid-floor assumption, wrong load combinations, a modal mass participation below 90%, base shear vs hand estimate, drift and P-delta settings, and unit errors.

3. ITERATION AND CHANGE MANAGEMENT
- BIM tools have model comparison. Archicad Model Compare labels elements new, modified or deleted. It can compare two timestamps, a model before and after a hotlink update, and a structural analytical model against the SAF file returned by the engineer. Autodesk offers version compare in overlay or side by side. [FEW, vendor docs]
- I found no comparable feature in ETABS/SAP2000-class tools. The search was thin, so treat this as a likely market gap with low confidence. SINGLE-ish.
- Revision pain from the BIM-transfer sources: re-doing import/export each time, shifted or missing elements, and validation and manual correction still needed after every transfer. [MANY]

4. HAND-OFFS
- Revit to ETABS/SAFE: fixed, roller and pinned supports were all treated as pinned in one case study, so support types needed manual correction. [FEW]
- ETABS to Revit: one case study found a 10% reduction in a column dimension (500x500 became 500x450 mm) and inaccurate reinforcement placement. [SINGLE]
- SCIA/CADS write-ups and the Salce Structure article cover interoperability but were only skimmed.
- Foundation hand-off and quantity take-off/cost: no source found. Prior knowledge, unverified: engineers re-key column reactions into separate foundation software or Excel.

5. SMALL FIRMS, JUNIOR ENGINEERS, STUDENTS
- Small firms: reasoning from the Eng-Tips posts only, they favour Excel/Mathcad or a single affordable package, scanned hand calcs, and one engineer doing both design and checking. No direct sourcing for firm size.
- Black-box worry and fundamentals (CASE editorial in Structure 2014, an ASCE Collaborate mentoring thread, Structure's "software black box" article, the PCA novice series):
  - Firms worry that young engineers lack chances to build expectation of results.
  - Mentors report a belief that the software must be right.
  - A GIGO warning is commonly attached to software-only training.
  - The sources agree that engineers need enough theory to sanity-check results. [MANY]

6. IMPLICATIONS FOR KEYSTONE (ranked, about 20)
Phase labels: Near = next 1-2 phases, Mid = after core design checks stable, Later = after BIM/exchange work.

1. Reviewer-style model QA checklist and automatic checks. Items: free nodes, mechanisms, unrestrained diaphragms, missing loads, load-sum vs applied total, mass participation, units, support sanity, member orientation. Findings: Arup, IStructE certificate, load-error posts. Confidence: FEW. Near.
2. Calc package export with cover, index, assumptions, code edition/version stamp, element coverage list, and revision page. Findings: Structure officials, city checklists. Confidence: MANY. Near.
3. Show full intermediate steps and clause references in every check. Already exists, so keep it a differentiator and make it exportable. Findings: black-box complaints, Mathcad-trust remark. Confidence: FEW-MANY. Near.
4. Reaction and equilibrium summary: applied vs reaction totals per load case, with a hand-check estimate. Findings: IStructE "results consistent with expectations", Arup. Confidence: FEW. Near.
5. Compare two model versions and show changed geometry, loads, sections and results (deltas in reactions, utilisation, drift). Findings: Archicad/Autodesk compare features, with no structural-analysis equivalent found. Confidence: FEW. Near-Mid. High differentiator.
6. Revision log and snapshots with named versions and a change reason, linked to calc-package revision pages. Findings: resubmittal etiquette, version-control pain. Confidence: FEW. Mid.
7. Irregularity and code-trigger flags: re-entrant corner, torsion, soft storey, redundancy. These feed the calc package. Findings: Structure officials. Confidence: SINGLE. Mid.
8. Code edition and jurisdiction profile that stamps the current adopted code and warns when out of date. Finding: outdated-calc comments are the top plan-review comment. Confidence: SINGLE-FEW. Near.
9. "Explain this result" mode for students: what produced the number, with hand-check formula, expected range, and linked theory. Findings: CASE editorial, ASCE mentoring thread, PCA series. Confidence: MANY. Near-Mid.
10. Expectation-first training mode: the student estimates the answer (for example a beam deflection) before the app reveals the result. Findings: CASE editorial "knew what results to expect". Confidence: SINGLE. Mid.
11. Independent-check mode: generates a checker's view with a spot-check list, hand-check templates and sign-off fields that mirror the IStructE certificate. Findings: IStructE checking regime. Confidence: FEW. Mid.
12. Rebar design output: reinforcement per member or zone, schedule and bar-bending-style table export, with cover, laps and anchorage as explicit inputs. Findings: RebarCAD/Autodesk University, consultancy. Confidence: FEW. Mid.
13. Open exchange formats: SAF, IFC structural analytical, DXF, CSV, and round-trip mapping reports showing what was lost (supports, section sizes). Findings: Revit-ETABS case studies, Archicad SAF flow. Confidence: FEW-MANY. Mid-Later.
14. Import validation report after every transfer: counts of nodes/members, support-type changes, section dimension mismatches. Findings: the 10% column-size error and support conversion cases. Confidence: FEW. Mid-Later.
15. Excel/CSV and Python hooks: tabular export of results, scriptable API, parameter sweeps. Findings: Eng-Tips spreadsheet and Python use. Confidence: FEW. Mid.
16. Foundation hand-off: column reactions to pad/strip footing design with load-case selection and a traceable link back to the model. Findings: none directly sourced. Confidence: low, prior knowledge. Mid.
17. Quantity take-off: steel tonnage, concrete volume and rebar kg per member, with cost-ready export. Findings: not sourced. Confidence: low. Later.
18. Design-intent notes on elements (judgment justification) printed in the calc package. Findings: Structure officials (justify judgment). Confidence: SINGLE. Near.
19. Special-inspection / design-basis sheet template (loads, materials, criteria) auto-filled from the model. Findings: Structure officials. Confidence: SINGLE. Later.
20. Response-letter helper: after a re-run, list affected calc pages, with changed items highlighted for resubmittal. Findings: Structure officials. Confidence: SINGLE. Later.
21. iPad-specific: review and markup of a calc package or model on site, and field-observation notes linked to elements (construction support). Findings: none sourced. Confidence: low. Later.

Suggested next research: read the Massachusetts independent review guide, the IStructE "Calculation models" guidance and the Structure "software black box" article in full. Then run targeted searches on foundation and QTO hand-off and on small-firm software costs.

URLs
- https://www.structuremag.org/article/building-officials-expectations/
- https://www.fresno.gov/wp-content/uploads/2023/07/New-Residential-Plan-Check-Submittal.pdf
- https://www.visalia.gov/229/Plan-Review-Services
- https://www.aberdeenshire.gov.uk/media/gbfor3bz/structural-checklist-for-building-warrant-applications.pdf
- https://www.istructe.org/journal/volumes/volume-94-(2016)/issue-3/what-is-your-structural-model-not-telling-you/
- https://www.istructe.org/IStructE/media/Public/Resources/Calculation_model_design_and_check_certificate.pdf
- https://www.istructe.org/resources/guidance/checking-regime-permanent-works-what-when/
- https://www.mass.gov/doc/ninth-edition-independent-structural-engineering-review-guide/download
- https://openresearch.surrey.ac.uk/esploro/outputs/doctoral/Verifying-the-Correctness-of-Structural-Engineering/99514352802346
- https://coleman-group.co.uk/?p=5702
- https://www.autodesk.com/blogs/aec/2023/08/15/evolving-bim-enabled-structural-design-workflows-with-konstru
- https://itcon.org/papers/2021_53-ITcon-Habte.pdf
- https://journal.unj.ac.id/unj/index.php/jpensil/article/view/56385
- https://cads.co.uk/support-and-learning/technical-papers/attachment/scia-engineer-interoperability-bim/
- https://www.structuremag.org/wp-content/uploads/C-Technology-Salce-Apr121.pdf
- https://help.graphisoft.com/AC/28/INT/_AC28_Help/081_ModelCompare/081_ModelCompare-6.htm
- https://www.autodesk.com/blogs/aec/2018/01/03/compare-changes-between-revit-design-versions/
- https://www.autodesk.com/autodesk-university/class/RebarCAD-3D-BIM-Tool-3D-Rebar-Detailing-and-Revision-Management-Revit-2020
- https://strand-co.com/?p=21647
- https://www.eng-tips.com/threads/minor-calculations-as-a-structural-engineer.521248/post-9008370
- https://www.eng-tips.com/viewthread.cfm?qid=441888
- https://eng-tips.com/threads/hand-calculations.126479
- https://eng-tips.com/threads/design-software.188458
- https://www.structuremag.org/article/the-ins-and-outs-of-the-software-black-box/
- https://www.structuremag.org/wp-content/uploads/2014/08/C-Editorial-Rauch-Jan14.pdf
- https://collaborate.asce.org/integrated-buildings/discussion/vision-for-the-future-of-structural-engineering-mentoring
- https://www.cement.org/designaids/novice-engineering-series

## Middle East practice

KEYSTONE REGIONAL MARKET RESEARCH (read-only; no files edited)

Method note: only WebSearch (summarised results) and one WebFetch were available; most search snippets were secondary. The sbc.gov.sa, HBRC, Dubai Municipality and syndicate pages were NOT retrieved directly. Evidence is thin in areas 2-4. I mark confidence as MANY / FEW / SINGLE source, or UNVERIFIED (from my background knowledge, not confirmed here). I found no personal names worth citing. Several results were Scribd or aggregator PDFs; I treated them as unreliable and do not recommend using them (copyright).

## 1. Codes and editions

**Saudi (SBC)**
- SBC 2018 was the first mandatory system. The 2024 system replaces it and became mandatory on 30 June 2025. A 180-day transition began in early Jan 2025, during which 2018 still applied. Projects already past key approval milestones under 2018 may continue under it. [FEW: amlak.net.sa, sima-ksa.com, Chambers guide. Consistent across them.]
- 2024 added three new codes: Seismic Design of Steel, Repair/Rehabilitation of Existing Concrete Structures, and Reinforced Concrete with GFRP Bars. The update is based on updated international references and user feedback, and follows the 5-year review cycle in Article 5 of the SBC Law. [FEW]
- I could NOT find a clause-level 2018-vs-2024 diff for SBC 301, 303, 304 or 306. Generic PDFs claiming "stronger seismic requirements" are unsourced; ignore them. Gap: a comparison must come from the official documents.
- SBC 304 is described as based on ACI 318, modified for Saudi conditions, with extra durability provisions for hot/dry climate, sulfate and chloride exposure and sabkha. [SINGLE secondary summary.]
- Licensing: a 2018 committee notice (hosted by the Saudi Council of Engineers) says Arabic versions are free, while English Code Requirements (CR) and Commentary (CC) versions are sold. The 2018 promotional prices have expired and I found no current price. The copyright page forbids reproduction, distribution or leasing without written permission. Official portal: sbc.gov.sa. [FEW]
- Keystone implication: encoding code tables and equations in a commercial product needs written permission or licence terms from the National Committee. That should be asked early. This is a legal inference, not something the sources state.

**Egypt (ECP)**
- ECP 203: Housing Ministry Decision 550 of 2024 approved the English edition of ECP 203-2020, and the HBRC publishes it and trains on it. Many university and practice sources still cite ECP 203-2018. Projects must state which edition applies. [SINGLE official-looking page + several teaching docs]
- ECP 201 (loads, including seismic): the seismic part is stated in one paper to be ECP-201 (2011/2012) with an Eurocode 8-like framework, based on a 2000 hazard study. Paper copies are obtained via the Housing Ministry, HBRC or universities (forum source). I could not retrieve the zone table. [FEW]
- ECP 205 steel: ASD 2001 (Ministerial Decree 279-2001) and LRFD 2007 are confirmed. I found no confirmation of newer editions. [FEW]

**Iraq**
- Only the seismic code is evidenced: ISC 1997 and ISC 2014. ISC 2014 raised base shear markedly for Kurdistan (Halabja, Sulaymaniyah, Erbil) and puts all of the region in risk class D. I found no evidence on an Iraqi concrete code and could not confirm one is ACI-based. [FEW, academic]

**UAE**
- Dubai: practice is ACI 318 for concrete and ASCE 7 for wind. Administrative Resolution 37 of 2021 sets wind load factors that differ between ASCE 7-05 and 7-10/16 (1.6 vs 1.0). Older practice used BS 8110, UBC 97 seismic and ASCE 7-05. [FEW]
- Abu Dhabi: an example calc uses IBC 2009, ADIBC 2013, ACI 318M-08, ASCE 7-05, AISC 360-05. [SINGLE, Scribd]
- I did not find the current mandated edition list for either emirate.

**Qatar / Kuwait**
- Qatar: QCS 2014 (ministerial decision; 311 articles in 29 chapters) added seismic design. A study found the 2014 seismic loads usually governed over wind for low- and mid-rise RC. Designs follow ACI and ASCE. [SINGLE/FEW]
- Kuwait: nothing found. UNVERIFIED.

## 2. Structural systems and tools
- Typical Saudi work: cast-in-place RC with flat slabs, hollow-block/solid slabs, and raft foundations for residential compounds. Piled-raft is used on weak soils. [FEW; mostly engineer self-descriptions, not authoritative]
- Problem soils are a major design driver. Sabkha is abundant along the coast. Dammam residential failures were linked to it. Al-Hasa has weak soil over deep clays, where piles are favoured. [FEW, academic]
- Seismicity: the Gulf of Aqaba is the highest-hazard area. PGA is about 0.29-0.33 g at 475 years near Aqaba and Nuweiba, and about 0.075 g in the eastern region (older studies, not SBC values). Egypt is similar, with highest hazard at Aqaba. SBC 301 and ECP 201 zone values were not retrieved. [FEW]
- Tools: job postings and profiles consistently list ETABS and SAFE, plus SAP2000, STAAD, Prokon, IDEA StatiCa and Revit. Engineers cite SBC 301/303/304-2024 with ETABS and SAFE. [FEW, anecdotal] I found no survey and no evidence on Prota, Robot or CSI Col in the region.
- ECP 203 is not in CSI's documented ETABS code list that I could see (ACI 318, Chinese, Eurocode 2 only). Egyptian engineers reportedly work around it, and one post warns that selecting BS 8110 does not give ECP-compliant results (strain limit 0.0030 vs 0.0035). A third-party tool (ESEC) advertises ECP 203 support. [FEW, informal] This is a likely market gap, but I did not confirm it against current ETABS.
- SBC 304 durability clauses (exposure classes, cover, w/cm, sabkha): not retrieved. It is likely ACI-style exposure classes, but this is UNVERIFIED for the SBC.

## 3. Submission and approval
- Saudi (Balady): the licensed design engineering office submits through the Balady Business platform, then the technical inspection company checks against SBC. Comments are returned to the design office. The municipality then approves. Required documents include a soil study report. [FEW, official portal pages]
- Official stamp and signature by a licensed engineer are required on drawings and reports (SCE practice standards, via search snippet).
- Not found: report format templates, whether licensed software is required, Arabic vs English rules, Dubai Municipality or Egyptian syndicate calc submission requirements. All UNVERIFIED. I would expect English calc reports to be commonly accepted in the Gulf, with Arabic needed more in Egypt and Iraq, but this is an assumption.

## 4. Local ecosystem
- Evidence found: individual engineers build C# add-ons for ETABS (SBC seismic parameters by city, load combo renaming) and custom HTML/Python calc tools [SINGLE each]. A Giza training centre advertises ETABS/SpColumn with ECP (ESEC) [SINGLE].
- Facebook, Telegram and YouTube communities and their complaints: the search returned nothing. Honest gap. This needs direct platform research.

## 5. Implications for Keystone (ranked)
| # | Item | Timing | Confidence |
|---|---|---|---|
| 1 | Obtain written permission or licence from the SBC National Committee and HBRC for encoding code tables; start with Arabic free editions if licence allows | Now | FEW (legal inference) |
| 2 | Edition-selectable code engine (SBC 2018/2024, ECP 203-2018/2020, ACI 318 edition) with the edition stamped on every report | Phase with first code module | FEW |
| 3 | SBC 301 load generator (city-based seismic and wind parameters, load combinations) with ETABS-style automation and import | Early | FEW |
| 4 | SBC 304 RC beam, column, slab design (ACI-derived with SBC modifications) | Early to mid | FEW |
| 5 | Durability and exposure checks (cover, w/cm, sulfate and chloride, sabkha) | Mid, once the SBC 304 text is in hand | SINGLE, text unverified |
| 6 | Flat-slab punching and slab design (SBC 304 and ECP 203) | Mid | FEW |
| 7 | Raft and mat foundation with soil-spring/subgrade modelling, piled-raft | Mid | FEW |
| 8 | ECP 203 concrete module (separate strain limits and factors; do not alias to BS or ACI) | Mid | FEW |
| 9 | ECP 201 seismic and loads module (Egypt zones, Eurocode 8-style spectra) | Mid | FEW |
| 10 | Bilingual (Arabic RTL and English) calc reports with traceable clause references | Early (report engine design) | UNVERIFIED demand |
| 11 | Regional section and rebar libraries (local steel sections, metric rebar sizes and grades) | Early to mid | UNVERIFIED |
| 12 | Shear walls and core/high-rise design with SBC/ACI detailing | Mid to late | FEW |
| 13 | ECP 205 ASD and LRFD steel checks; SBC 306 steel | Late | FEW |
| 14 | Gulf codes: ACI 318 / ASCE 7 / IBC (UAE), QCS seismic, ISC 2014 (Iraq) | Late | FEW |
| 15 | Seismic design of steel (new SBC code) and GFRP-rebar concrete (new SBC code) | Late | FEW |
| 16 | Import and export bridges to ETABS/SAFE/SAP2000 models, DXF and Revit, to ease migration | Ongoing | FEW |
| 17 | Primary research on communities (Arabic YouTube, Facebook, Telegram), submission formats, and pricing before committing | Now | gap |

## URLs
- https://amlak.net.sa/en/73090/
- https://sima-ksa.com/market-insight/update-of-the-saudi-building-code-system-2024
- https://internationalfireandsafetyjournal.com/sbc-2024-compliance-aesg/
- https://practiceguides.chambers.com/practice-guides/construction-law-2026/saudi-arabia/trends-and-developments
- https://new.aisusteel.org/archives/348
- https://www.saudieng.sa/Arabic/Documents/222.pdf
- https://www.saso.gov.sa/en/sectors/product-safety/Documents/SBC-INSP-EN.pdf
- https://www.balady.gov.sa/en/services/issuing-building-permit
- https://momah.gov.sa/en/e-services/issuance-building-license
- https://portal.saudieng.sa/Admin/DepartmentsDocuments/معايير_مزاولة_المهن_الهندسية.pdf
- https://alberonsy.com/?p=4909 (Egypt Decision 550/2024)
- https://www.eng-tips.com/viewthread.cfm?qid=405210
- https://nriag.journals.ekb.eg/article_452947_acf14bac4ed0454a33ea36f874cee1b5.pdf
- https://www.aun.edu.eg/science/updated-probabilistic-seismic-hazard-values-egypt
- https://jksus.org/seismicity-characteristics-of-the-gulf-of-aqaba-seismogenic-zone-and-their-hazard-implications-in-northwestern-saudi-arabia
- https://newstaff.bu.edu.eg/publication/areflashine7/abstract/26172
- https://info.cype.com/en/codes/ecs-asd2001/
- https://research.asu.edu.eg/handle/12345678/32207
- https://dlp.dubai.gov.ae/Legislation%20Reference/2021/Administrative%20Resolution%20No.%20%2837%29%20of%202021%20Amending%20the%20Bylaw%20Concerning.html
- https://bspace.buid.ac.ae/handle/1234/1320
- https://nahje.com/index.php/main/article/view/125
- https://eajse.tiu.edu.iq/index.php/eajse/article/view/318
- https://gulfconstructiononline.com/Article/160816/Qatar_issues_new_construction_specs
- https://docs.openquake.org/global_risk_model/middle_east/exposure/design_regulations.html
- https://www.findglocal.com/EG/Giza/111470394695311/ESEC---ETABS-and-SpColumn-Applications-using-ECP-Code
- https://docs.csiamerica.com/help-files/etabs-api-2015/html/c728c999-445c-e796-5a55-d5612a7649ee.htm
- https://iece.saudieng.sa/admin/Documents/ScientificPapers2023/Sabkha%20Soil%20Improvement%20Utilizing%20Stone%20Columns-A%20Case%20Study.pdf
- https://sa.linkedin.com/in/aalnuaim and other LinkedIn profiles (anecdotal workflow and add-on evidence)
- Unreliable (do not use): Scribd uploads of SBC/ECP texts and generic "Saudi Building Code 2024" PDF mirrors.
