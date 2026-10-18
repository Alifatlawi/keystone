# Verified facts behind the plan (research notes)

> Read in primary or official sources on 2026-10-16 (some via Wayback copies of official files). VERIFIED = primary/official source; VERIFIED-D = official distributor or standards-body catalogue; UNVERIFIED = secondary only. This file corrects `future-research.md` where they differ.

## Keystone fact-verification report (16 Oct 2026)

I edited no project files. My working notes and the downloaded primary documents are in `/private/tmp/claude-501/-Users-blg-bc-018-Developer-Keystone/1361b08f-bc57-4abd-8794-3b9d623e347f/scratchpad/verify/`, with the summary in `notes.md`.

Some primary sites block automated fetches: aisc.org, istructe.org pages, mass.gov and the live hbrc.edu.eg. For those I read Wayback Machine copies of the official file, or the official PDF downloaded directly; each case is marked. The Chrome extension was not connected.

**Labels used below**
- **VERIFIED**: read in a primary or official source.
- **VERIFIED-D**: read in an official distributor or standards-body catalogue (BSI/NBS, DIN Media, SIS, Accuris), or a catalogue that mirrors CEN data (genorma).
- **UNVERIFIED**: secondary source or snippet only.

---

### 1. Second-generation Eurocodes: timeline and status

**Timeline (VERIFIED)**
- **Dates are common to all parts.** The JRC FAQ and 2G page say all second-generation parts have DoP 30 Sep 2027 and DoW 30 Mar 2028. The latest DAV is 30 Mar 2026 for all parts under mandate M/515.
  - FAQ wording: "All second generation EN Eurocodes will have a Date of publication (DoP) of 30 September 2027".
  - https://eurocodes.jrc.ec.europa.eu/faq
  - https://eurocodes.jrc.ec.europa.eu/second-generation-eurocodes
- **All formal votes are done.** JRC news of 12 Jan 2026 says all M/515 formal votes were completed in Nov 2025, and that CEN/TC 250 set the common DoW in 2020.
  - https://eurocodes.jrc.ec.europa.eu/news/second-generation-eurocodes-milestones-achieved
- **Status of individual parts.** I read the two October 2026 tracker images on https://eurocodes.jrc.ec.europa.eu/2nd-generation/road-second-generation-eurocodes-where-are-we
  - **Formal-vote closing dates:**
    - EN 1993-1-1: 26 May 2022
    - EN 1990 packages 1 and 2a: 24 Nov 2022
    - EN 1992-1-1 and 1-2: 23 May 2023
    - EN 1993-1-5 and 1-8: 23 Nov 2023
    - EN 1998-1-1 and EN 1998-5: 24 May 2024
    - EN 1990-1, EN 1990-2 and EN 1998-1-2: 27 Nov 2025
  - All of these are shown as "approved after Formal Vote and made available by CEN".
  - The exceptions:
    - EN 1992-4 is approved after enquiry only.
    - EN 1993-1-12 is still before enquiry.
    - EN 1995-1-3 (outside M/515) has its formal vote on 25 Nov 2026.
- **Publication status of the parts we use**
  - EN 1992-1-1:2023. CEN date 22 Nov 2023 (VERIFIED-D). BS EN 1992-1-1:2023 published 30 Nov 2023 (VERIFIED-D, knowledge.bsigroup.com).
  - EN 1993-1-1:2022. BS EN current (NBS). DIN EN 1993-1-1:2025-04 (VERIFIED-D, dinmedia.de/en/standard/din-en-1993-1-1/351345321).
  - EN 1990-1:2023+A1:2026. Stage 60.60 on 18 Mar 2026, publication 16 Apr 2026, with prA2 in development (VERIFIED-D, genorma).
  - EN 1998-1-1:2024. Published Sep/Nov 2024, prA1 at enquiry in 2026 (VERIFIED-D).
  - EN 1998-1-2:2026. SS-EN 1998-1-2:2026 is valid (VERIFIED-D, sis.se). BSI lists BS EN 1998-1-2:2026 (UNVERIFIED snippet).
  - **New finding:** amendments are already in the pipeline for EN 1993-1-1:2022/prA1:2026 (DIN draft, 39 pp) and EN 1992-1-1:2023/prA1:2026 (DIN draft, 87 pp) (VERIFIED-D). Expect text changes before or around DoP.

**National annexes**
- **UK (VERIFIED-D)**
  - The NA to BS EN 1992-1-1:2023 has been current since 31 Mar 2026 (Accuris CIS 355227). It supersedes the NAs to EN 1992-2 and 1992-3, with PD 6687:2026 as background.
  - The NA to BS EN 1993-1-1:2022 was released 21 Jul 2026 (13 pp, reseller listing; BSI shop lists it).
  - BSI's own records say the first generation remains the applicable standard in the UK until it is withdrawn on 30 Mar 2028, "unless the relevant authority or a project specification says otherwise". Mixing generations is allowed only if reliability is not lowered.
  - https://www.thenbs.com/publicationindex/documents/details?Pub=BSI&DocId=340336
- **Ireland (VERIFIED, NSAI leaflet).** NSAI publishes the whole 2G suite together on 30 Mar 2027. Irish NAs follow from 30 Sep 2027, and the first generation is withdrawn 30 Mar 2028. Until adoption, the first generation stays applicable.
  - https://www.nsai.ie/images/uploads/general/2nd_Gen_Eurocodes_leaflet.pdf
- **Germany (VERIFIED-D)**
  - DIN EN 1993-1-1/NA:2026-04 is current. It changes the bending–shear interaction and direct load introduction, and references DIN CEN/TS 1993-1-101.
  - DIN EN 1992-1-1:2025-09 is listed (the German page says current, the English page says pre-order). I found no 2G NA for EC2.
  - Building-authority adoption needs the full Eurocode-plus-NA package and is decided per federal state (eurocode-online.de). The MVV TB/DIBt status is UNVERIFIED.

### 2. Technical changes for member-design software

**EN 1993-1-1:2022 (VERIFIED)**
Sources:
- JRC EN 1993 overview slide deck, 2020: https://eurocodes.jrc.ec.europa.eu/sites/default/files/2022-04/Overview%20of%20the%20evolution%20EN%201993%20and%20parts%20(Issue%201%20dated%2015.10.2020).pdf
- Accepted manuscript of the Steel Construction 15(4) 2022 paper on the formal-vote text: https://spiral.imperial.ac.uk/bitstreams/14b27732-57f0-4df4-9b6f-262ec643f722/download

Changes:
- **Interaction formulas.** Only Method 2 (old Annex B) is in the main text, as Eqs 8.88/8.89 with k_ij in Tables 8.7/8.8 and Cm in Table 8.9. Method 1 (old Annex A) moved to CEN/TS 1993-1-101. JRC: "Reducing number of possible options of verifications from 7 to 3".
- **New normative Annex C.** C.1 covers mono-symmetric I and box sections, with modified k_yy, χ_TF, and Cm without sign change. C.2 covers torsion, with a bimoment term and limits (B_Ed ≤ 30% of resistance; flange inertia ratio 0.2–5).
- **LTB.** New Ayrton-Perry χ_LT with an imperfection η* = α_LT(λ̄z − 0.2)(λ̄LT/λ̄z)². α_LT is calibrated with (Wz/Wy)^0.5, groups split at h/b = 1.2, and an f_M factor covers moment shape. Every section gets its own curve. The UK stable-length annex (BB.3) is removed.
- **Analysis flowchart.** Methods M0–M5 plus an equivalent-member route.
  - α_cr,ns ≥ k0, an NDP with recommended value 25.
  - α_cr,sw ≥ 10.
  - Clause renumbering: analysis moves to section 7, verification to section 8.
- **Classification.**
  - Internal-element limits are slightly stricter.
  - The CHS Class 3 bending limit rises from D/(tε²) = 90 to 140.
  - New effective-property formulas for Class 4 CHS/EHS.
  - Elliptical hollow sections added.
- **Class 3.** New elastic-plastic modulus W_ep (Annex B) interpolates linearly between Mpl and Mel.
- **Buckling curve table** reworked:
  - S700 included.
  - Curves given for t_f > 100 mm.
  - Rolled and welded angles separated.
  - High-strength steel gets lower weak-axis curves.
- **Other changes.**
  - New TF/T buckling formula for members with intermediate restraints.
  - Net-section factor k replaces 0.9.
  - Bimoment added to torsion checks.
  - Recommended γM1 = 1.0.
  - Annex E gives the partial-factor calibration basis.
- **Web bearing.** The paper only says concentrated transverse-force rules were "simplified". That this removes the separate web-buckling check is UNVERIFIED.

**EN 1992-1-1:2023 (VERIFIED)**
Sources:
- JRC June 2025 workshop slides: https://eurocodes.jrc.ec.europa.eu/sites/default/files/2025-08/2025_2G-Eurocodes-Workshop_EN1992_Final_website.pdf
- Concrete Centre: https://www.concretecentre.com/Structural-design/Eurocode-2-concrete/2nd-Generation-Eurocode-2.aspx
- Open-access paper on punching, Archives of Civil Engineering 71(3) 2025: https://ace.il.pw.edu.pl/pdf-207106-128673?filename=EN+1992_1_1_2023+_+a+new.pdf

Changes:
- **Shear without links.** New closed-form model based on the Critical Shear Crack Theory (CSCT). It captures size effect, axial tension and shear slenderness, uses a_cs = 4d as a simplification, and defines control-section locations.
  - Formula 8.27, τ_Rd,c = max(0.66/γV·(100ρl·fck·ddg/d)^1/3, τ_Rdc,min), is taken from an open-source library that implements the FprEN text (blueprints.readthedocs.io). The coefficients are not yet checked against the published text.
- **Punching.**
  - The control perimeter moves from 2d to 0.5dv.
  - Effective depths are split into d, dv and dv,out.
  - ddg = dg + 16 mm.
  - Slabs and footings are unified.
  - τ_Rd,c = (0.6/γv)·kpb·(100ρl·fck·ddg/dv)^1/3 ≤ (0.5/γv)·√fck, with γv = 1.4 and kpb ≤ 2.5.
  - βe = 1 + 1.1·eb/bb ≥ 1.05.
  - τ_Rd,cs = ηc·τ_Rd,c + ηs·ρsw·fywd.
  - Double-headed studs are now covered by the code itself.
  - For square columns, capacity drops 5–30% when dv/c is 0.5–2.
- **Materials.** A brittleness factor enters fcd. εc2 = 0.20% and εcu = 0.35% for all strengths. The reference age for fck can be 28–91 days.
- **Ductility.** The slides confirm only a "new formulation for rotation capacity". Ductility-class and strain detail is UNVERIFIED.
- **Cracking.**
  - New model with a cover term and kfl factor, and a new Ac,eff without the (h−x)/3 limit.
  - Simplified approaches move to an informative annex.
  - New Annex D for restraint cracking.
- **Other changes.**
  - Exposure resistance classes.
  - Slenderness limits account for the live/total load ratio.
  - Simplified linear-elastic deflection.
  - New development-length and headed-bar formulas.
  - Annex A for modifying γM.
  - New annexes for existing structures, CFRP, SFRC, recycled aggregate, stainless steel and FRP.
- **Part 1-2.** The isotherm 500 method is deleted.
- **Copyright.** BSI states its text may not be adapted or commercially exploited without written consent: copyright@bsigroup.com.

### 3. AISC 360-22 vs 360-16, and ACI 318-25 vs 318-19

**AISC 360-22 (VERIFIED: full official 37-page comparison PDF)**
Source: Wayback copy of https://www.aisc.org/globalassets/product-files-not-searched/publications/standards/2022-to-2016-spec-comparison.pdf

*Used for E3 (2026-10-16):* every member clause Keystone implements was read in the 360-22 Specification itself (Wayback copy of https://www.aisc.org/globalassets/product-files-not-searched/publications/standards/a360-22w.pdf, snapshot 2025-01-15) and compared with ANSI/AISC 360-16 (Wayback copy of https://www.aisc.org/globalassets/aisc/publications/standards/a360-16-spec-and-commentary.pdf). Details the comparison does not state: F7-2 and F7-6 change form (λp/λr interpolation instead of 3.57/4.0 and 0.305/0.738), F7.4 is renumbered F7-8 to F7-11 and F11.2 F11-3 to F11-5, F11-1 caps rectangular bars at 1.5FySx (Z = 1.5S, no change in value), and Table B4.1 limits are unchanged. The AISC Design Examples v16.0 (Wayback copy of https://www.aisc.org/globalassets/product-files-not-searched/manuals/v16.0_vol-1_design-examples.pdf) follow 360-22 but still cite the 360-16 numbers F7-10, F7-12 and F7-13 in Example F.7B.

Member-check changes:
- **B4.1.** Flanges must be continuously connected for Table B4.1b; new round-HSS width/thickness item. **A3.1a:** new Table A3.1 of permitted material grades.
- **C2.3.** P_ns uses A_e from E7 with Fn = Fy.
- **D3.** HSS shear-lag cases 5 and 6 are revised. **D5.1:** new factor Cr for pins.
- **Chapter E.** Fcr is renamed Fn throughout. **New E4(d) and (e)** cover doubly symmetric I-members whose lateral bracing is offset from the shear centre.
- **Chapter F**
  - F6.2: the coefficient in Eq. F6-4 changes from 0.69 to 0.70.
  - F7.2 and F7.3: HSS/box flange and web local buckling equations are reformatted, and F7.3(c) drops the compression-flange local-buckling limit state.
  - F11: new equation for rounds.
  - F13.2: web-area ratio limit updated.
  - F13.5 and B3.3 moment redistribution move to Appendix 8.2.
- **Chapter G.** New G2.3 covers tension field action in end panels; G2.4 revises the h/tw limit.
- **Chapter H.** H1.1 changes definitions only, so the interaction equations are unchanged. H3.2 Eq. H3-6 now covers both axes.
- **Chapter J**
  - J2.4: new fillet-weld Eq. J2-4 with factor k_ds.
  - J3: bolt groups A/B/C are renamed 120/150/200, and Group 144 is added.
  - J10: changes to l_b, Q_f and C_r.
- **Appendices.** App. 6.3.2a torsional bracing equations are revised. App. 7.3.1(b) adds a new limit. App. 8 is renamed "Approximate Analysis".
- **New sections.** Composite plate shear walls (I1.6, I2.3, I3.5, I4.4), A4/A5 on design documents and approvals, and B8 on tolerances.

**ACI 318-25**
- **Release (VERIFIED).** ACI press release of 22 Jan 2025: https://www.concrete.org/newsandevents/news/newsdetail.aspx?f=51745596. The 9 Jul 2025 print date is UNVERIFIED.
- **Member-check changes (VERIFIED, full StructurePoint PDF dated 24 Feb 2026):** https://www.structurepoint.org/pdfs/ACI-318-25-Code-Revisions-Impact-on-StructurePoint-Software.pdf
  - **21.2.2.3:** φ is capped between 0.1f′cAg and Pn,bal by linear interpolation from 0.90 down to φcc. This can lower P–M strength, so it affects column interaction diagrams.
  - **22.5.5.1:** new lower bound on Vc (√f′c·bw·d type; the exact symbol was garbled in extraction), except under net tension. The commentary's "two-thirds depth" shortcut for ρw is gone.
  - **9.7.7.1(c):** tighter stirrup spacing for perimeter-beam integrity reinforcement over 2h from each support.
  - **Slabs:** reduced fr for fy > 80 ksi is removed (8.3.3.1); Table 8.3.1.1 cannot be extrapolated beyond 80 ksi; bslab becomes c + 1.5h each side.
  - **Foundations:** closely spaced piles get a ×2 one-way shear factor and λs = 1 for punching. Plain-concrete deep foundations are permitted. lc = 0 when the soil braces the member, except in SDC D–F.
- **Development and anchorage (VERIFIED, STRUCTURE magazine, 31 Mar 2025):** https://www.structuremag.org/article/aci-318-25-changes-to-anchorage-and-reinforcing-bar-provisions/
  - Hooked-bar ld returns to the 318-14 form with a new bar-size factor.
  - Headed-bar ld is about 17% shorter.
  - Chapter 17: anchor φ moves to Chapter 21, a new ψa factor, ψcm,N for overturning, three separate interaction equations, and new 25.4.11 bar-group breakout.
- **Other changes (Informed Infrastructure, ACI staff co-author, May 2026):**
  - The one-way shear equations revert to 318-14 for cantilever retaining walls, basement walls, pile caps on closely spaced piles and rigid shallow footings.
  - Effective depth for non-square columns is simplified.
  - Headed deformed stirrups are added.
  - Post-installed bars must be qualified to ACI CODE-355.5-24.
- **Code adoption.**
  - 2024 IBC references AISC 360-22 and ASCE 7-22: UNVERIFIED (search snippet only; ICC page was 403).
  - ACI 318-25 in the 2027 IBC: proposal-stage only, UNVERIFIED.
- **Vendor (VERIFIED).** SAP2000 v27.0.0 release notes (30 Jan 2026) add EN 1992-1-1:2023 and ACI 318-25 concrete frame design.

### 4. Calculation-review expectations (VERIFIED)

**Massachusetts guide, ninth edition**
Source: 2-page PDF, Wayback copy of https://www.mass.gov/doc/ninth-edition-independent-structural-engineering-review-guide/download

- The review is required under 780 CMR 105.9 and covers the primary structure: frame, floors, roofs, load-bearing walls and foundations.
- The reviewer has five tasks:
  1. Check design loads against the code.
  2. Check design criteria and assumptions.
  3. Confirm geotechnical recommendations are incorporated.
  4. Check the structure is "conceptually correct".
  5. Make independent calculations for a representative fraction of systems, members and details.
- The SER's calculations are provided "for reference only", and the reviewer is not obligated to check them.
- The SER must supply a statement of design criteria and assumptions.
- The reviewer reports deficiencies to the building official; disputes go to the BBRS.
- Revisions need a supplementary report. Foundation permits can be reviewed conditionally.

**IStructE checking regime, Part 1 and Part 2**
Sources (PDFs downloaded directly): https://www.istructe.org/sitefiles/handlers/downloadfile.ashx?productid=10876 and productid=10877

- **Checking categories 1–3**, mapped to BS EN 1990 design supervision levels:
  - Category 1: self-check.
  - Category 2: independent check from drawings and specifications, not the original calculations, by someone not involved in the design.
  - Category 3: third-party check by another organisation.
- **Detailed-design checks on models:**
  - Independently verify analysis models: inputs (geometry, loads, boundary conditions, combinations) and outputs against simplified models.
  - Confirm stability under all combinations, including accidental cases and robustness.
  - Confirm member sizes allow practicable connections.
  - Check interdisciplinary assumptions, such as soil–structure interaction.
  - Validate all spreadsheets and calculation tools.
  - Confirm materials are consistent across calculations, drawings and specifications.
  - Keep check records.

**IStructE Calculation Model Design & Check Certificate, v1.0**
Source: https://www.istructe.org/IStructE/media/Public/Resources/Calculation_model_design_and_check_certificate.pdf

- **Design organisation confirms:**
  - The model was run per IStructE's calculation-models guidance.
  - The design brief, model document and calculation package meet the acceptance criteria.
  - The designer self-checked.
  - The technical manager reviewed.
- **Checker confirms:**
  - Data is accurate, complete and appropriate.
  - Methods are suitable and correctly applied.
  - Results are consistent with inputs and expectations.
  - Outputs are clear and aligned.
- **Tick boxes:**
  - Category 0–3.
  - Independence: same person, same team, same organisation, external.
  - Information given to the checker at the start or after the check, for: brief, drawings, model document, analysis and design (each split into inputs, assumptions, outputs), and details.
  - Depth: process, spot checks, basic-level, or full detailed checks, per item.
- The underlying guide ("Calculation models", about 37 pp, May 2026) is UNVERIFIED because the page was blocked.

### 5. Saudi Building Code (VERIFIED from sbc.gov.sa HTML and FAQ)

Sources: https://sbc.gov.sa/En/BC/Pages/BuildingCode/BC.aspx?year=2024 and https://sbc.gov.sa/En/ContactUS/Pages/Faq.aspx

- **Body.** The footer reads "© Saudi Building Code Center 2025".
- **2024 structural codes:** 201, 301–309, 310 (repair of existing concrete), 311 (GFRP), 312 (precast) and 313-TG.
- **Mandatory date.** 2024 applies to projects whose permits are issued from Monday 30 Jun 2025.
- **Editions offered**
  - Arabic provisions (AR) are free, but the FAQ calls them a partial translation "not as a reference for design".
  - English Code Requirements (CR) are the binding basis and are paid; English Commentary (CC) is also paid. Prices in SAR:

    | Code | CR (requirements) | CC (commentary) |
    |---|---|---|
    | SBC 301 | 450 | 550 |
    | SBC 304 | 450 | 600 |
    | SBC 306 | 400 | 500 |
    | SBC 307 | 400 | 450 |

  - Codes are delivered only through a DRM viewer (view.protectedpdf.com). There are no hard copies.
  - Payment is by SADAD; buyers outside the Kingdom use payment@sbc.gov.sa.
  - The English seismic maps govern design (SBC 301).
- **Software.** The FAQ says the code allows FE analysis and design programs, and there is no list of certified programs. Engineers need a practice licence.
- **Licensing for vendors.** I found no published policy (the terms-of-use link was a placeholder). Contacts: info@sbc.gov.sa, support@sbc.gov.sa, feedback@sbc.gov.sa, +966 11 2529900.
- **Vendors**
  - SCADA Pro's Saudi manual (VERIFIED, PDF dated May 2025) implements SBC 301 seismic (index force, simplified, ELF, modal) and wind. The edition is not stated.
  - An Autodesk support article is titled as saying SBC 301 is not supported in Robot (content was 403).
  - CSI, Prota and others: UNVERIFIED; I found no official claims.

### 6. Egyptian codes

The live hbrc.edu.eg site was unreachable, so I used Wayback copies.
- **IP and access (VERIFIED, Wayback 15 Mar 2026).** HBRC says intellectual-property rights are reserved to it, and full copies are requested from hbrc@hbrc.edu.eg.
  - https://hbrc.edu.eg/ar/egyptian-code-2
- **Sales (VERIFIED).** Online sales at https://hbrc.edu.eg/ar/services/code-egypt, with Fawry payment and Egypt Post delivery. The store lists 147 items priced in EGP.
- **ECP 203 (VERIFIED).** HBRC news of 31 Mar 2026: a 7th update of ECP 203 is in preparation, and the 6th update was issued the previous year (2025).
  - Archived item: /ar/2022-08-28-09-46-59/blog-ar/907-31-3
  - "Decision 550/2024 English ECP 203-2020" is UNVERIFIED.
- **Steel code (VERIFIED secondary press, 14 Sep 2026).** A final draft of the updated Egyptian steel code for buildings was discussed. It merges analysis methods and adds seismic provisions.
  - https://www.banker.news/152386
- **ECP 201.** The current edition is UNVERIFIED; secondary sources conflict between 2012 and 2018.
- **Vendors.** CYPE implements ECS-ASD:2001 in CYPE Connect and StruBIM Steel (VERIFIED: info.cype.com/en/codes/ecs-asd2001). ECP 203 in CSI is UNVERIFIED (third-party claims only).

---

### Corrections to future-research.md

1. **UK national annexes are already out.** UK NAs are not "lagging". The NA to BS EN 1992-1-1:2023 has been effective since 31 Mar 2026, and the NA to BS EN 1993-1-1:2022 since July 2026. Germany has DIN EN 1993-1-1/NA:2026-04. Only Ireland ties NAs to 30 Sep 2027.
2. **UK applicability.** First-generation codes remain BSI's "applicable standard" until 30 Mar 2028, unless a client or authority says otherwise. Germany needs per-state building-authority adoption.
3. **Method 1 is not gone.** The old "Annex A/B likely replaced" note was half right: Method 2 is in the main text, and Method 1 survives as CEN/TS 1993-1-101, which the German NA references.
4. **New amendments.** EN 1992-1-1:2023 and EN 1993-1-1:2022 both have prA1:2026 amendments in progress, which the earlier research did not mention.
5. **EN 1990 catalogue conflict resolved.** EN 1990-1:2023+A1:2026 is the current text and EN 1990:2023 is superseded. EN 1998-1-1:2024 and EN 1998-1-2:2026 are published.
6. **AISC E4 item confirmed.** The "compression members with bracing offset from the shear centre" item is real (new E4(d) and (e)). Chapter H interaction equations did not change.
7. **ACI 318-25 date.** It was released 22 Jan 2025, not first in July. The φ cap in the transition region and the Vc lower bound are the column- and beam-critical changes.
8. **Massachusetts guide.** The review does not require checking the SER's calculations, which are for reference only. The reviewer makes independent representative calculations.
9. **IStructE categories.** They are numbered 1–3 (the certificate adds Category 0), not "Category III". Category 2 is an independent check without seeing the calculations.
10. **SBC Arabic editions.** Free Arabic editions are not usable for design. Keystone must work from the paid English Code Requirements, delivered by DRM viewer only, which complicates in-house encoding. The issuing body is now the Saudi Building Code Center.
11. **ECP 203 edition.** ECP 203 is past the 2020 base edition: the 6th update came out in 2025 and a 7th is in preparation.

### Recommended roadmap changes

**Code-edition priorities**
1. **EN 1993-1-1:2022.** Implement Method 2 plus Annex C first. Add CEN/TS 1993-1-101 (Method 1) as an option, mainly for the German market.
2. **EN 1992-1-1:2023.** Do flexure with ηcc, one-way shear (CSCT) and punching at 0.5dv.
3. **Timing.** Target a beta in Q1–Q2 2027 and GA before 30 Sep 2027.
4. **NDP data.** Ship the UK NA data first, since it is available now, then Germany (EC3). Plan Ireland for 30 Sep 2027.
5. **Amendments.** Treat prA1:2026 for both codes as a tracked change and keep clause numbers data-driven.
6. **First generation stays.** Keep first-generation editions as the default applicable edition for UK and Irish projects until 30 Mar 2028, controlled by a project-level edition switch.
7. **US codes.**
   - AISC 360-22: implement E4(d)/(e), F6/F7/G2.3, and App. 6/7/8.
   - ACI 318-25: implement the 21.2.2.3 φ cap, the 22.5.5.1 Vc floor, 9.7.7.1(c), and the hooked/headed ld equations.
   - Run both alongside the 2016/2019 editions.
8. **EN 1990-1:2023+A1:2026** is the combinations source; build it before the Eurocode member-design releases.

**W1/W2 feature spec (from the IStructE certificate and Massachusetts tasks)**
- A model document recording brief, basis of design, codes and editions, and acceptance criteria.
- An exportable record of inputs, assumptions and outputs for both analysis and design.
- Automated input checks: geometry, loads, boundary conditions, combinations.
- Equilibrium and reaction sums.
- A simplified-model comparison (hand-estimate base shear and reactions).
- A stability check across all combinations, including accidental and robustness cases.
- A material-consistency report.
- A checker workspace with:
  - Category 0–3 selector.
  - Independence level.
  - Record of what the checker received and when.
  - Depth per item (process, spot, basic, full).
  - Designer, technical-manager and checker sign-offs.
- A "representative independent calculation" pack for reviewers: selected members and details re-computed transparently.
- A design-criteria statement generator.
- Revision and supplementary-report tracking.

**Regional permission steps**
- **Saudi Arabia.** Email info@sbc.gov.sa (copy feedback@) for written terms on encoding SBC 301/304/306 CR content in commercial software. Buy the English CR documents legitimately first. Do not use Scribd copies.
- **Egypt.** Email hbrc@hbrc.edu.eg for IP permission for ECP 203/201/205. Wait for the ECP 203 7th update and the new steel code before building, since both are imminent.
- **UK.** BSI requires written consent to adapt or commercially exploit its text: copyright@bsigroup.com. Implementing equations in our own code is common practice, but reproducing tables and clause text in reports needs a licence.

**Still unverified**
- 2024 and 2027 IBC referenced editions (ICC page blocked).
- The exact EN 1992 Formula 8.27 coefficients.
- EC2 ductility-class details.
- German MVV TB adoption.
- Current ECP 201 edition.
- Any CSI support for SBC or ECP.

## Concrete T-beams, sway magnification, nominal stiffness, column torsion (read 2026-10-17 for `keystone_design::concrete`)

Code clauses implemented (texts read from the standards' structure as cited; values below checked against the published examples named):

- **ACI 318-19 T-beams.** Table 6.3.2.1: overhang each side ≤ 8h, sw/2, ℓn/8 (flange on both sides); one side ≤ 6h, sw/2, ℓn/12 (h = slab thickness, sw = clear distance to the adjacent web, ℓn = clear span). 6.3.2.2 isolated T: hf ≥ bw/2, bf ≤ 4bw (not applied automatically). 9.6.1.2: As,min with bw; for a statically determinate beam with a flange in tension bw = min(bf, 2bw). 24.3.4: part of the tension steel of a flange in tension distributed over min(be, ℓn/10), more steel in the outer flange beyond. Shear (22.5) on bw·d. Torsion (9.2.4.4, 22.7) with flanges neglected (permitted when that gives the smaller Acp²/pcp; conservative for the threshold).
- **Published checks (ACI):** StructurePoint "Flexural Strength of Flanged Reinforced Concrete Beam (T-Beam Section) – ACI 318-14" (2021, after Wang, Salmon, Pincheira, Parra-Montesinos, *Reinforced Concrete Design* 8th ed., Ex. 4.4.1): bw = 13 in, hf = 4.5 in, ℓn = 260 in, webs 13 ft apart → be = 78 in; 8 #8, d = 25 in, f'c = 4.5 ksi: a = 1.27 in, φMn = 693.00 (reference) / 692.93 (spBeam) kip-ft. "Moment Strength of Flanged Reinforced Concrete Beam (ACI 318-14)" (2021, Ex. 4.4.5): bf = 30, bw = 14, hf = 5, d = 34.89 in, 9 #11 + 5 #8 compression: a = 7.27 in, Mn = 2240.1, φMn = 2016.1 kip-ft. StructurePoint "One-Way Wide Module (Skip Joist) … (ACI 318-14), spBeam v10.00": Mu = 98.07 ft-kip, be = 72 in, d = 18.69 in, f'c = 5 ksi → As = 1.173 in², a = 0.230 in; be = min(88.67, 72.00, 99.17) in; distribution width ℓn/10.
- **ACI 318-19 sway frames.** 6.6.4.3 sway if Q > 0.05; Q = ΣPu·Δo/(Vus·lc) (6.6.4.4.1); M1 = M1ns + δs·M1s, M2 = M2ns + δs·M2s (6.6.4.6.1); δs by (a) 1/(1 − Q) ≥ 1, (b) 1/(1 − ΣPu/(0.75·ΣPc)) ≥ 1, (c) second-order elastic analysis, with (b) or (c) only when δs > 1.5 (6.6.4.6.2); Pc with k for sway members (k ≥ 1, 6.6.4.4.3) and βds; 6.6.4.6.4 second-order effects along the length by 6.6.4.5 with Cm from M1, M2 and k for non-sway members (k = 1.0 permitted); 6.2.5.1 (a) slenderness of sway columns may be neglected for kℓu/r ≤ 22; total moment with second-order effects ≤ 1.4 × first-order (6.2.5.3). Published check: PCA *Notes on ACI 318-11* Ex. 11-2 as worked for 318-19 by StructurePoint (2022): ΣPu = 21 906 kip, ΣPc = 106 474.52 kip, δs = 1.378; combination 4 M2 = 21.1 + 1.378·110.4 = 173.23, M1 = 60.68 ft-kip, Cm = 0.460, Mc = 173.23 ft-kip; Q = 0.12; kℓu/r = 42.65.
- **EN 1992-1-1 flanged beams.** 5.3.2.1: beff = Σbeff,i + bw ≤ b, beff,i = 0.2·bi + 0.1·l0 ≤ 0.2·l0 (5.7a) and ≤ bi (5.7b); l0 the distance between points of zero moment (Figure 5.2 for similar spans: 0.85·l1 end span, 0.7·l2 interior, 0.15·(l1 + l2) over supports). 9.2.1.1(1): bt the mean width of the tension zone, for a T-beam with the flange in compression only the web width. 9.2.1.2(2): the tension steel of a flanged section over intermediate supports may be spread over beff. Published check: JRC, *Eurocode 2: Background & Applications, Design of Concrete Buildings, Worked Examples*, EUR 26566 (2014), 3.2.1.1: b1 = 2875 mm, l0 = 0.85·7125 → beff = 2611 mm; 3.2.3.1: MEd = 177.2 kN·m, beff = 2695 mm, d = 375 mm, C25/30 → As = 1108 mm² (z = 0.98·d from a chart; exact rectangular block 1102.5 mm²). Two values of that report omit the 0.2·l0 cap of (5.7a) (support of axis 2: 1828 mm instead of 1105 mm; axis B mid-span 2695 mm instead of 2290 mm).
- **EN 1992-1-1 nominal stiffness.** 5.8.6(3): Ecd = Ecm/γcE (5.20), γcE = 1.2 recommended (NDP). 5.8.7.2: EI = Kc·Ecd·Ic + Ks·Es·Is (5.21); for ρ ≥ 0.002: Ks = 1, Kc = k1·k2/(1 + φef) (5.22), k1 = √(fck/20) (5.23), k2 = n·λ/170 ≤ 0.20 (5.24) (k2 = 0.3·n ≤ 0.20 if λ is not defined); alternatively for ρ ≥ 0.01: Ks = 0, Kc = 0.3/(1 + 0.5·φef) (not implemented). 5.8.7.3: MEd = M0Ed·[1 + β/((NB/NEd) − 1)] (5.28), β = π²/c0 (5.29), c0 = 8 for a constant first-order moment (also the equivalent M0e of 5.8.8.2(2)), 9.6 parabolic, 12 symmetric triangular; where (5.29) does not apply β = 1 (5.30: MEd = M0Ed/(1 − NEd/NB)). No accessible published worked example of 5.8.7 was found (TCC *Worked Examples to Eurocode 2* and Mosley use nominal curvature; the JRC report uses nominal curvature for its column); verification is by hand calculation (test `concrete_en1992_columns.rs`): 400 × 400, 8 Ø20, l0 = 6 m, NEd = 1500 kN → EI = 1.0821e13 N·mm², NB = 2966.5 kN, MEd = 150.14 kN·m.
- **EN 1992-1-1 torsion of columns (6.3.2).** Same thin-walled model as beams: tef = A/u ≥ 2·(axis distance), Ak, uk; 6.31 threshold TEd/TRd,c + VEd/VRd,c ≤ 1; TRd,max (6.30) and TEd/TRd,max + VEd/VRd,max ≤ 1 (6.29); links Ast/s = TEd/(2·Ak·fywd·cot θ), ΣAsl·fyd/uk = TEd·cot θ/(2·Ak) (6.28); 6.3.2(3): longitudinal torsion steel may be reduced in compressive chords in proportion to the available compressive force and is added in tensile chords (Keystone takes ΣAsl from all bars, no reduction).
- **How the reference programs do it (workflow only):** SAP2000's concrete frame design treats Tee sections as T-beams with the drawn flange and assumes δs = 1 when the analysis includes P-Delta (overwrites for δns, δs); RFEM 6 uses rib members with effective widths from the integrated surfaces (5.3.2.1 with a reference length) and designs member sets as one member in its concrete add-on.

## Snow loads (read 2026-10-16 for `keystone_loads::snow`)

**EN 1991-1-3:2003 + AC:2009 + A1:2015 (VERIFIED: the official EN text, the SIS preview of the English A1 text, the German A1 text in Nds. MBl. 23a/2021).**
- s = μi·Ce·Ct·sk (5.2(3)a, Eq. 5.1), per horizontal projection (5.2(4)). Table 5.1 Ce: windswept 0.8, normal 1.0, sheltered 1.2 (recommended). Ct = 1.0 except roofs with high thermal transmittance (5.2(8)).
- A1:2015 renames the shape coefficients in Table 5.2 (moved to 5.3.1(3)): μ1(α) for monopitch roofs with μ1(0°) an NDP (recommended 0.8, ≥ 0.8), μ2(α) = 0.8 / 0.8(60 − α)/30 / 0 for pitched roofs, μ3 for valleys, μ4 for cylindrical roofs; figures renumbered (monopitch 5.1, pitched 5.2, abutting 5.6). With recommended values the numbers are unchanged. A1 also makes Annex B informative.
- Snow fences, obstructions or a parapet at the lower edge: the coefficient is not reduced below 0.8 (5.3.2(2), 5.3.3(2)). Monopitch: one arrangement for undrifted and drifted (5.3.2(3)). Pitched: cases (i) μ2(α1), μ2(α2); (ii) 0.5μ2(α1), μ2(α2); (iii) μ2(α1), 0.5μ2(α2).
- 5.3.6 abutting roofs: μ1 = 0.8, μ2 = μs + μw, μs = 0 for α ≤ 15° else from 50 % of the upper slope's total load; μw = (b1 + b2)/2h ≤ γh/sk, γ = 2 kN/m³, recommended 0.8 ≤ μw ≤ 4; ls = 2h, recommended 5 ≤ ls ≤ 15 m; b2 < ls: interpolated and truncated (NOTE 3). How μs is spread is not stated in the text (Dlubal KB 001611 spreads it as a triangle over ls: UNVERIFIED as an EN reading).
- ψ (Table 4.1 = EN 1990 Table A1.1): Nordic or H > 1000 m 0.70/0.50/0.20, otherwise 0.50/0.20/0.
- Worked example: JRC workshop slides (Formichi 2008), Sweden zone 2, A = 300 m: sk = 2.85 kN/m², μ(40°) = 0.53 → 1.51 kN/m², μ(30°) = 0.80 → 2.28 kN/m².

**ASCE 7-22 Chapter 7 (VERIFIED: ASCE AMPLIFY version-history pages, the ASCE 7-22 errata, O'Rourke STRUCTURE Jan 2022, ICC "Demystifying Loads" 2024).** Changes from 7-16:
- pg is reliability-targeted (strength level) per risk category from the ASCE Hazard Tool; Is removed everywhere: pf = 0.7·Ce·Ct·pg (Eq. 7.3-1); LRFD uses 1.0S (was 1.6S), ASD 0.7S; seismic weight includes 15 % of snow above 45 psf (was 20 % above 30 psf).
- Ce (Table 7.3-1) unchanged. Ct: cold ventilated roofs 1.2 (was 1.1), freezer 1.3, greenhouse 0.85 (value from the ICC slide; the AMPLIFY cell is blank), new Table 7.3-3 for heated unventilated roofs by R and pg (interpolation permitted, 1.2 above R = 50).
- pm (now 7.3.3) = pg ≤ pm,max of Table 7.3-4 (25/30/35/40 psf for risk categories I–IV), on monoslope, hip and gable roofs below 15°, a separate uniform case.
- Cs (Figure 7.4-1): curve (a) for Ct ≤ 1.1 (1 to 30°, 0 at 70°, no slippery line), (b) for 1.1 < Ct < 1.2 (slippery 10°, other 37.5°), (c) for Ct ≥ 1.2 (slippery 15°, other 45°); the 7-16 warm-roof slippery line is gone.
- hd = 1.5·√(pg^0.74·lu^0.70·W2^1.7/γ) (Eq. 7.6-1, ft/psf/pcf) with the winter wind parameter W2; γ = 0.13pg + 14 ≤ 30 pcf. Unbalanced gable loads (7.6.1): not for slopes > 7 on 12 or < 1/2 on 12; W ≤ 20 ft with simple prismatic rafters: pg leeward, nothing windward; otherwise 0.3ps windward, ps + hd·γ/√S over 8hd√S/3 leeward with lu = W (the 20 ft minimum fetch removed).
- Drifts (7.7.1): windward drift width 8·(0.75hd) = 6hd (new), windward and leeward checked independently; whether hc caps the windward drift is not stated (open question on ASCE Standards Exchange).
- Rain-on-snow (7.10): 8 psf (was 5) where 0 < pg ≤ pm,max and the slope in degrees < W/50.
- Worked example: ICC slides quoting Fanella, *Structural Load Determination: 2024 IBC & ASCE/SEI 7-22*, Ex. 4.7 (pg = 39 psf, Ce = 1.2, Ct = 1.19, W2 = 0.45): pf = ps = 39.0 psf, pm = 30 psf, unbalanced 11.7 / 58.5 psf over 20.5 ft (hd rounded to 2.8 ft), leeward step drift 107.8 psf over 14.4 ft.

**RFEM 6 snow wizard (Dlubal manual):** flat/monopitch or duopitch rectangular roofs by corner nodes, parameters (zone/altitude or user sk, Ce, Ct, overhang and snow guards for EN), load cases per arrangement, a results table of μ and s per case and side, generated loads linked to the wizard (edited through it, "Disconnect Loads" to make them ordinary).

## Non-prismatic (tapered) members (read 2026-10-16 for `properties/taper.rs` and the tapered element)

**SAP2000** (CSI help, Define › Section Properties › Frame Sections › Nonprismatic; the same text in ETABS): any number of segments, each with a start and an end section (any frame sections, normally the same material), a length and a length type, Variable (relative) or Absolute. Lengths are measured over the clear length Lc = L − (ioff + joff); absolute segments are placed first and scaled down proportionately when their sum exceeds Lc; the rest is shared by the variable segments in proportion to their values. Inside the i-end offset the start section of the first segment applies, inside the j-end offset the end section of the last. EI33 and EI22 variation per segment: Linear (EI linear), Parabolic (√EI linear), Cubic (∛EI linear); guidance: a varying width gives linear, a varying rectangle depth cubic, a varying I-shape depth parabolic (major) and linear (minor). Axial, shear, torsional, mass and weight properties vary linearly. Assign › Frame › Nonprismatic Property Parameters lets one definition span several objects. Not found in the help: how SAP integrates the stiffness, cardinal points of non-prismatic sections, and how its steel design treats them. *Keystone:* the same segments, lengths and EI rules, plus the RFEM-style exact properties of interpolated dimensions (the default; SAP's parabolic rule is 6 % stiff at mid-length of an I-beam whose depth triples); one material per section; a taper per object (no spanning).

**RFEM 6** (Dlubal Python client enums, manual, FAQs 001074, 003485, 005805, KB 002076): member section distributions uniform, linear, tapered at start / end / both sides, saddle, offset at start / end / both sides, with sections at i, j and an internal point k at a relative or absolute distance, and an alignment (top, centric, bottom) of the varying edge. Start and end sections must be compatible (same type, same stress points; RSECTION ends copies of each other); one material. RFEM interpolates the stiffnesses by higher-order polynomials (linear or quadratic taper shape in RFEM 5) and divides tapered members internally into a number of FE divisions (mesh settings). Steel design of tapered members: the EN 1993-1-1 6.3.4 general method (αcr,op from an eigenvalue analysis with warping, 7 DOF) or the equivalent imperfection method with second-order analysis; not the equivalent member method. *Keystone:* presets for the distributions, the alignment by the insertion point (top centre = RFEM "top"), an exact flexibility element instead of divisions.

**Design.** AISC Design Guide 25 (Kaehler, White and Kim 2011; 2nd ed. 2021): strengths from Fy/Fe = λ² with the elastic buckling load ratio γe = Pe/Pr from an eigenvalue analysis of the unbraced length (one γe per length), stress and strength checks at many sections; in-plane stability by the direct analysis method. EN 1993-1-1 6.3.4: λ̄op = √(αult,k/αcr,op), χop from the buckling curves, χop·αult,k/γM1 ≥ 1. A program needs 7-DOF thin-walled beam elements with warping and tapered geometry, an eigenvalue buckling solver and cross-section checks along the member. *Keystone:* not yet; the checks refuse tapered members with this reason.

**Formulation.** Exact flexibility (integrating 1/EA, 1/EI, 1/GAs, 1/GJ along the member and inverting the cantilever flexibility) is exact for any variation and needs no subdivision; sub-element models with constant properties converge at second order (measured on a haunched beam: 25 / 50 / 100 midpoint pieces 5e-3 / 2e-4 / 5e-5). The P-Delta geometric stiffness of one element uses the exact bending slopes (one tapered column element 0.13 % off a 100-piece model at P ≈ 0.4 Pcr).

**Published check values.** PCA, *Handbook of Frame Constants* (1958), reproduced in Hibbeler, *Structural Analysis*, Table 13-1 (straight haunches, rectangular section of constant width, I ∝ h³; r = (h_end − h_C)/h_C, haunch length a·L, K = k·E·I_C/L, FEM = m·w·L²): aA = aB = 0.3, r = 1.0: C = 0.705, k = 10.85, m = 0.1034; aA = aB = 0.2, r = 1.5: C = 0.691, k = 9.08, m = 0.1021; aA = 0.3, aB = 0.2, r = 1.0: C_AB = 0.622, k_AB = 10.06, m_AB = 0.1089, m_BA = 0.0942 (read from lecture slides reproducing the table; Hibbeler credits PCA). Hibbeler's slope-deflection example (two 20 ft spans, haunches 6 ft at A and C and 4 ft each side of B, depth 4 ft → 2 ft, w = 8 k/ft, A and C fixed): M_AB = 348.48, M_BA = 301.44 k·ft. Closed forms (virtual work, derived for the tests): cantilever with I = I0(1 − αx/L) and a tip load, δ = PL³/(EI0)·[1.5α² − α − (1−α)² ln(1−α)]/α³ (0.38629 at α = 0.5), θ = PL²/(EI0)·[α + (1−α) ln(1−α)]/α²; with I = I0(1 − αx/L)³ (a rectangle of linearly varying depth), δ = PL³/(EI0)·[−ln(1−α) − α − α²/2]/α³.

## Seismic options and wind roof pressures (read 2026-10-16 for `keystone_loads::seismic` and `wind`)

**ASCE 7-22 Chapter 12 (VERIFIED: the standard's text on ASCE Amplify, version-history and errata pages; FEMA P-2192-V1 and FEMA P-2082-1 2020 NEHRP for context).**
- Equation numbers in 12.8 moved up by one from 7-16: 12.8.1.1 adds Cs Method 1, Cs = Sa/(R/Ie) as Eq. 12.8-2, so SDS/(R/Ie) is 12.8-3, the long-period caps 12.8-4/12.8-5, the 0.044·SDS·Ie floor 12.8-6, 0.5·S1/(R/Ie) 12.8-7, Ta = Ct·hn^x 12.8-8, Ta = 0.1N 12.8-9, Ta = Cq·hn/√Cw 12.8-10, Cw 12.8-11, Ax 12.8-15 (Cvx 12.8-12/13 by the same shift). FEMA P-2192 often quotes the 7-16 numbers.
- 12.8.1.3: Cs and Ev may use SDS = 1.0 but not less than 70 % of SDS (11.4.4) where all hold: no irregularity (12.3.2); ≤ 5 storeys above the lower of base or grade plane (mezzanines count); T ≤ 0.5 s (12.8.2); ρ may be 1.0 by 12.3.4.2; site class not E or F; risk category I or II; **R ≥ 3 (new in 7-22)**. (The Ss = 1.5 form was 7-10.) With Method 1: see the second pass below (the cap is on SDS; Eq. 12.8-2 has none).
- 12.8.2.1: Ta = 0.1N for ≤ 12 storeys, SFRS entirely concrete or steel moment frames, mean storey height ≥ 10 ft (3 m). Masonry or concrete shear-wall structures ≤ 120 ft (36.6 m): Ta = Cq·hn/√Cw, Cq = 0.0019 (ft) / 0.00058 (m); **Cw = (100/AB)·Σ Ai/[1 + 0.83·(hn/Di)²]** (7-22; 7-16 had (hn/hi)²·Ai/[1 + 0.83(hi/Di)²]). No published worked example of Cw or 0.1N was found.
- 12.5 (restructured): 12.5.1.1 independent directions; 12.5.1.2 orthogonal combination, (a) ELF/MRSA: 100 % of one direction + 30 % of the other, each axis with the 100 % factor in both signs. SDC B any; SDC C independent not permitted with a Type 5 irregularity; SDC D–F not permitted with Type 1 or Type 5, columns in intersecting systems with seismic axial load > 20 % of the axial design strength, intersecting concrete/masonry/light-frame walls likewise, cantilever column systems. 12.8.4.2.2(3): the 5 % displacement is applied in one direction at a time (the one with the greater effect).
- 12.8.4.2.1: accidental torsion is always applied to determine irregularity, and included in design only for SDC B with Type 1 and TIR > 1.4, and SDC C–F with Type 1. 12.8.4.3: SDC C–F with Type 1: Mta × Ax, Ax = (δmax/(1.2·δavg))² (12.8-15), displacements at level x with Ax = 1, rigid diaphragm permitted, 1 ≤ Ax ≤ 3.
- Table 12.3-1: types 1a/1b replaced by **Type 1**: more than 75 % of a storey's lateral strength on one side of the centre of mass, or TIR = Δmax/Δavg (Eq. 12.3-2, storey drifts, with accidental torsion, Ax = 1) > 1.2. Requirements graded at TIR > 1.2, > 1.4 (SDC B accidental torsion, ρ, height limits), > 1.6 (12.9.1.5 mass offset). FEMA P-2192-V1 p. 147's "1.6 threshold for extreme torsional irregularity" contradicts the final text (no extreme type).
- Worked Ax values (SECONDARY, pre-7-22 with the same formula): FEMA 451 (2006) Ch. 5 Table 5.2-6: δmax/δavg 1.62 → Ax 1.82, 1.28 → 1.13; hand estimate p. 5-35: (0.454/(1.2·0.250))² = 2.29.

**EN 1998-1:2004 + AC:2009 (VERIFIED: BS EN 1998-1:2004 incorporating AC:2009 and the 2004 print; A1:2013 does not touch these clauses).**
- 4.3.3.2.4(1): symmetric stiffness and mass in plan: effects in each element × δ = 1 + 0.6·x/Le (4.12), x from the centre of mass perpendicular to the action, Le between the two outermost lateral load resisting elements. (2): two planar models: eai doubled and 0.6 → 1.2. No "1.2/δ" rule exists. 4.3.3.1(7)–(9): planar models need regularity in plan or the special conditions of (8) (with (9): effects × 1.25).
- 4.3.2: eai = ±0.05·Li (4.3), same direction at all floors; 4.3.3.3.3: Mai = eai·Fi (4.17), both signs, same for all storeys.
- 4.3.3.5.1: (2) SRSS, (3) EEdx "+" 0.30EEdy (4.18) and 0.30EEdx "+" EEdy (4.19), signs most unfavourable (5)P; (8) walls/bracing only and regular in plan: directions separately. Accidental torsion within the combinations is not specified (JRC EUR 25204 ch. 2 says so).
- 4.3.3.2.2(4): Ct = 0.075/√Ac (4.7), **Ac = Σ Ai·(0.2 + (lwi/H)²) (4.8 as corrected by AC:2009**; the 2004 print squared the whole bracket), lwi/H ≤ 0.9; (5) T1 = 2√d (4.9).
- Worked example (SECONDARY): JRC EUR 25204 ch. 5 (Plumier): Ct = 0.085, H = 17.4 m → T = 0.72 s, Sd = 1.04 m/s², Fb = 2705 kN, 451 kN per frame, δ = 1 + 0.6·15/30 = 1.3 → 586 kN.

**EN 1991-1-4:2005 + A1:2010 roofs (VERIFIED: BS EN 1991-1-4:2005+A1:2010 incorporating AC:2010, tables read from the page images; recommended values, NDPs since A1).**
- Flat roofs (−5° < α < 5°, 7.2.3): e = min(b, 2h); F e/4 × e/10 at the upwind corners, G between (e/10 deep), H e/10…e/2, I beyond. ze = h, with parapets ze = h + hp (7.2.3(3)). Table 7.2 cpe,10: sharp eaves F −1.8, G −1.2, H −0.7, I ±0.2; hp/h = 0.025: −1.6, −1.1, −0.7; 0.05: −1.4, −0.9, −0.7; 0.10: −1.2, −0.8, −0.7 (NOTE 1 interpolation; no rule below 0.025 or above 0.10; NOTE 3 both I values). Whether e and hp/h use h with or without the parapet is not stated (SCI/SBE MSB03 uses h to the roof level).
- Monopitch (7.2.4, Figure 7.7, ze = h at the high eave): θ = 0° (wind on the low eave) and 180° F, G (e/10), H rest; θ = 90° Fup, Flow, G, H, I. Table 7.3a/7.3b values as in `wind/en1991_1_4/roof.rs`; NOTE 1: at θ = 0°, 5°–45°, all positive and all negative cases, no mixing on a face.
- Duopitch (7.2.5, Figure 7.8, ze = h at the ridge): θ = 0° F, G, H upwind, J (e/10 behind the ridge) and I downwind; θ = 90° F, G, H, I. Tables 7.4a/7.4b as in the code; NOTE 1 four combinations (largest/smallest of F, G, H with largest/smallest of I, J); NOTE 2 interpolation between values of the same sign, not between +5° and −5° (use flat roofs).
- 5.2/5.3: we = qp(ze)·cpe, wi = qp(zi)·cpi; Fw,e = cs·cd·Σ we·Aref (5.5), Fw,i = Σ wi·Aref (5.6, no cs·cd). 7.2.9: no dominant face and μ unknown: cpi the more onerous of +0.2 and −0.3 (NOTE 2); zi = ze of the faces with the openings.
- Friction (7.5, Table 7.10): cfr 0.01 / 0.02 / 0.04; Afr beyond min(2b, 4h) from the upwind edge (Figure 7.22); may be disregarded when the parallel surfaces are ≤ 4 × the perpendicular ones (5.3(4)). Generated on roofs (areas; since the second pass also load areas and rafters/purlins).
- Worked examples (SECONDARY): SBE MSB03 Appendix A (terrain III, vb = 26 m/s, h = 35 m: qp = 1.09 kN/m²; hp/h = 0.045 → −1.4, −0.9, −0.7 rounded (exact −1.44, −0.94); cs·cd = 0.773 on the external term; nets −1.40/−0.85, −0.98/−0.43, −0.81/−0.26 kN/m²). SBE SSB03 Appendix B (duopitch 14°, θ = 90°: −1.3, −1.3, −0.6, −0.5 = Table 7.4b interpolated).

**ASCE 7-22 wind roof pressures (Figure 27.3-1: VERIFIED in ASCE 7-02 Fig. 6-6 (law.resource.org) with the same values in the 7-10/7-16 reproductions; no 7-22 change found in the ICC 2024 and SEAMW summaries — SECONDARY for 7-22; Eq. 27.3-1 and 27.3-3 with Kd VERIFIED from the ICC 2024 reproduction).**
- Normal to ridge, θ ≥ 10°, windward (first/second value) for h/L ≤ 0.25, 0.5, ≥ 1.0 and θ = 10…45°, 0.01θ for θ ≥ 60° (0.8 above 80°); leeward −0.3/−0.5/−0.6, −0.5/−0.5/−0.6, −0.7/−0.6/−0.6 for θ = 10, 15, ≥ 20° (values as in `wind/asce7/roof.rs`). θ < 10° and parallel to the ridge: 0–h/2, h/2–h, h–2h, > 2h: −0.9, −0.9, −0.5, −0.3 (h/L ≤ 0.5), −1.3, −0.7 (h/L ≥ 1.0), second value −0.18 throughout. Interpolation only between values of the same sign (0.0 assumed otherwise); two values: design for both; monoslope roofs entirely windward or leeward; h = eave height for θ ≤ 10° (the figure says "shall", 26.2 "permitted"); the −1.3 may be reduced with area (1.0 ≤ 100 ft², 0.9 at 250 ft², 0.8 ≥ 1000 ft²).
- p = q·Kd·G·Cp − qi·Kd·(GCpi) (27.3-1), q = qh on roofs; GCpi ±0.18 enclosed and partially open, ±0.55 partially enclosed. Parapets: pp = qp·Kd·(GCpn) (27.3-3), +1.5 windward, −1.0 leeward, qp at the top of the parapet.
- Chapter 28 envelope procedure: p = qh·Kd·[(GCpf) − (GCpi)] (28.3-1); 7-22 renamed load cases A/B to 1/2 and the torsional ones 3/4 "with no changes to coefficients" (ICC); GCpf rows as in ASCE 7-02 Fig. 6-10 (30–45° and 90° rows SECONDARY for 7-22); implemented later (Chapter 28 section below).
- Worked examples (SECONDARY): StructSuite ASCE 7-22 gable (V = 100 mph, C, h = 22 ft, 6:12, h/L = 0.6875: Cp −0.33/+0.15, leeward −0.6; nets −9.21/−2.03, −1.07/+6.10, −13.75/−6.58 psf; along the ridge −18.84/−11.66, −12.06/−4.88, −8.67/−1.49, −0.18 → −6.64/+0.54 psf; Kh 0.916 by table interpolation vs 0.920 by the Table 26.10-1 expression); ASCE Wind Guide (7-10) Ch. 5 via Struware (4:12, h/L = 0.18: −0.36/+0.14, leeward −0.57); Fanella Ex. 5.12 (ICC 2024): flat roof h/L = 2.34, roof Cp −1.04 = −1.3 × 0.8 back-calculated.

## Roof shapes, obstructions and the ASCE envelope procedure (read 2026-10-17 for `keystone_loads::snow` and `wind`)

**EN 1991-1-3 (VERIFIED: the official 2003 text; A1:2015 from the SIS English preview and the German text DIN EN 1991-1-3/A1:2015-12 in Nds. MBl. 23a/2021).**
- A1 Table 5.2: μ1(α) monopitch (NDP μ1(0°)), μ2(α) pitched and the slopes of multi-span roofs, **μ3(ᾱ) = 0.8 + 0.8ᾱ/30 (0–30°), 1.6 (30–60°), not given ≥ 60°** at valleys; cylindrical μ3 of 2003 renamed **μ4 = 0.2 + 10h/b (β ≤ 60°), 0 (β > 60°), upper value NDP, recommended 2.0**. A1 Figure 5.3 (multi-span): case (i) μ2(α1), μ2(α2); case (ii) the outer slopes μ2, the drift rising from the outer slope's value at the ridge to μ3(ᾱ) at the valley, ᾱ = (α1 + α2)/2. 5.3.4(4): a valley side over 60° needs special consideration (NA). A1 Figure 5.5 (cylindrical): case (i) 0.8 over ls (the width where β ≤ 60°); case (ii) triangles 0.5μ4 and μ4 over the two halves of ls peaking at ls/4 and 3ls/4. 5.3.5 NOTE 2: snow fences by the NA.
- 6.2: quasi-horizontal roofs, μ1 = 0.8, μ2 = γh/sk with 0.8 ≤ μ2 ≤ 2.0, γ = 2 kN/m³, ls = 2h with 5 ≤ ls ≤ 15 m; Figure 6.1 draws drifts on both sides of an obstruction. 6.3: se = k·s²/γ, γ = 3 kN/m³, k = 3/d ≤ d·γ (recommended; NA; above 800 m). 6.4: Fs = s·b·sin α. 5.3.6(1): μs from 50 % of the upper slope's load (its spreading is not stated).
- No drifted arrangement for hipped roofs is given (5.3.3 covers duopitch roofs).
- Worked examples (SECONDARY): JRC Formichi 2008 slide 52 (multi-span 40°/30°, sk 2.85: 1.51 / 2.28, valley 4.56 kN/m²); SCIA EN 1991 training 2011 (multi-span 45°/23.2°, sk 0.45: 0.18 / 0.36 / 0.72 kN/m²); SBE SS3 Appendix A 3.4 (parapet 1.25 m, sk 0.65: μ2 3.8 → 2.0, 1.30 kN/m², ls 2.5 → 5 m); Politechnika Wrocław examples 6/7 (overhang se 0.956 and 0.101 kN/m); no cylindrical-roof example found.

**EN 1991-1-4 (VERIFIED: BS EN 1991-1-4:2005+A1:2010, page images of Figure 7.9, Table 7.5, Figure 7.10, Tables 7.4a, 7.9, Figure 7.19).**
- Table 7.5 (cpe,10, recommended): 5°: F −1.7/+0.0, G −1.2/+0.0, H −0.6/+0.0, I −0.3, J −0.6, K −0.6, L −1.2, M −0.6, N −0.4; 15°: −0.9/+0.2, −0.8/+0.2, −0.3/+0.2, −0.5, −1.0, −1.2, −1.4, −0.6, −0.3; 30°: −0.5/+0.5, −0.5/+0.7, −0.2/+0.4, −0.4, −0.7, −0.5, −1.4, −0.8, −0.2; 45°: −0.0/+0.7, −0.0/+0.7, −0.0/+0.6, −0.3, −0.6, −0.3, −1.3, −0.8, −0.2; 60°: +0.7, +0.7, +0.7, −0.3, −0.6, −0.3, −1.2, −0.4, −0.2; 75°: +0.8, +0.8, +0.8, −0.3, −0.6, −0.3, −1.2, −0.4, −0.2. NOTE 3: the windward face's pitch governs. Figure 7.9 dimensions F (e/4 × e/10), G, L (from e/10 on the end eave), J (e/10 on the leeward eave), M/N (e/2 for θ = 90°); **K is drawn but not dimensioned** — the Tedds calculation (Sachpazis 2014, 32 × 10 m at 20°: F 43.59, G 54.49, H 45.59, I 80.32, J 23.16, K 40.18, L 28.61, M 24.60, N 259.66 m² true area) matches K = e/20 (SECONDARY).
- Table 7.4a negative pitches (troughed duopitch, for 7.2.7): −45° F −0.6, G −0.6, H −0.8, I −0.7, J −1.0; −30° −1.1, −0.8, −0.8, −0.6, −0.8; −15° −2.5, −1.3, −0.9, −0.5, −0.7; −5° −2.3, −1.2, −0.8, I and J +0.2/−0.6. 7.2.7: Figure 7.10 factors (cpe, 0.8cpe, 0.6cpe; −0.4 after a positive first cpe in b), F/G/J only on the upwind face, H and I each span, ze = h; A1 minimum horizontal force 0.05·qp·Ashed. The span units in c/d and the θ = 90° rule are not stated; SBE SS3 Appendix B does not apply the factors (UNVERIFIED reading — not implemented).
- Table 7.9 (φ = 1): without return corners l/h ≤ 3: A 2.3, B 1.4, C 1.2, D 1.2; l/h = 5: 2.9, 1.8, 1.4, 1.2; l/h ≥ 10: 3.4, 2.1, 1.7, 1.2; with return corners ≥ h: 2.1, 1.8, 1.4, 1.2; φ = 0.8: 1.2 everywhere; zones A 0–0.3h, B –2h, C –4h, D beyond; ze = h + hp for parapets. SBE MS3 A.3.4 (cs·cd 0.773, qp 1.09): 1.77/1.52/1.18/1.01 kN/m². Table 7.10 cfr 0.01/0.02/0.04; friction beyond min(2b, 4h); 5.3(4).

**ASCE 7-22 Chapter 7 (VERIFIED: AMPLIFY section text for 7.5, 7.6.2–7.6.4, 7.8, 7.9, 7.1.2 and the 7.7.1 version history; the 7-16 text diffed: editorial changes only).**
- 7.5 cases 1–3 (n − 1), cantilever = span, exception for members perpendicular to the ridgeline of gable roofs between 1/2 on 12 and 7 on 12; 7.3.3 and 7.10: pm and rain-on-snow not combined with partial loads.
- 7.4.2 / Figure 7.4-2 curved roofs (Cases 1–3 by the eave slope; Cs* at the eaves, Cs** at 30°; zero beyond 70°); 7.6.2 unbalanced: windward free of snow, 0.5pf at the crown to 2pf·Cs/Ce; none when the eave/70°-point–crown line is under 10° or over 60°; abutting roofs within 3 ft keep the 30° value. 7.6.4 domes: the curved-roof loads on the downwind 90° sector, tapering over 22.5° each side.
- 7.4.3: Cs = 1 for folded plate, sawtooth and barrel vault roofs; 7.6.3: over 3/8 in. on 12, 0.5pf at the ridge to 2pf/Ce at the valley, the snow above the valley not higher than the snow above the ridge (still cites 7.4.4 for Cs = 1 — stale in 7-22).
- 7.7.1 (7-22): windward drift width 8 × its height; a drift wider than the lower roof tapers linearly to zero at its far end; hc caps leeward drifts (the text is ambiguous for windward ones; the ASCE 7-22 snow guide, Example G8-2, caps at hc with w = 8hc). 7.8: windward method, 0.75hd, lu = upwind roof length (parapets) or the greater of up/downwind (projections); no drift for sides under 15 ft or a 2 ft clear gap. 7.9: 0.4pfW over 15 ft (slippery > 1/4 on 12, other > 2 on 12), reduced proportionally under 15 ft, on top of the balanced load, not with drift, unbalanced, partial or rain-on-snow loads; separated structures (h/s > 1, s < 15 ft).
- C7.6.1: no hip-specific unbalanced geometry.
- Worked examples (SECONDARY, O'Rourke, Snow Loads guide for ASCE 7-22): G5-2, G6-4 (its Cs* = 0.73 uses curve (a) although it names curve (b)), G6-5, G8-1, G8-2, G9-1 (values in the tests).

**ASCE 7-22 Chapter 28 (VERIFIED: AMPLIFY version-history text of 28.1–28.3 and the Figure 28.3-1/28.3-2 images; ASCE 7-16 pages for the drawings).**
- p = qh·Kd·[(GCpf) − (GCpi)] (28.3-1, Kd moved out of qz in 7-22); low-rise: h ≤ 60 ft and h ≤ least horizontal dimension; 28.1.2 regular shape and no unusual response (not checkable from the model).
- Figure 28.3-1: Load Case 1 rows 0–5°, 20°, 30–45°, 90° (1, 2, 3, 4, 1E, 2E, 3E, 4E): 0.40, −0.69, −0.37, −0.29, 0.61, −1.07, −0.53, −0.43 / 0.53, −0.69, −0.48, −0.43, 0.80, −1.07, −0.69, −0.64 / 0.56, 0.21, −0.43, −0.37, 0.69, 0.27, −0.53, −0.48 / 0.56, 0.56, −0.37, −0.37, 0.69, 0.69, −0.48, −0.48; Load Case 2 (1, 2, 3, 4, 5, 6, 1E…6E): −0.45, −0.69, −0.37, −0.45, 0.40, −0.29, −0.48, −1.07, −0.53, −0.48, 0.61, −0.43. a = min(10 % least dimension, 0.4h) ≥ max(4 %, 3 ft), ≤ 0.8h for θ ≤ 7° and least dimension > 300 ft. E zones 2a (5E, 6E: a, from the 7-16 drawings). Figure 28.3-2: 1T–4T 0.10/−0.17/−0.09/−0.07, 0.13/−0.17/−0.12/−0.11, 0.14/0.05/−0.11/−0.09, 0.14/0.14/−0.09/−0.09; 5T 0.10, 6T −0.07 (≈ 25 % of the basic values; in 7-16 25 % of p incl. GCpi). Torsion exceptions (28.3.2), all corners, zone 2/3 split min(0.5·L, 2.5·he) when zone 2 is negative, 28.3.3 walls-only floor, 28.3.4 parapets +1.5/−1.0, 28.3.6 minimum 16/8 psf.
- Worked example (SECONDARY): CED S02-048 example 2 (Tekla Tedds, ASCE 7-22): every zone pressure ± GCpi reproduced to 0.1 psf.

## AISC 360 torsion, H2, E6 and the storey drift ratio (read 2026-10-17 for `keystone_design::steel::aisc360`)

Sources (aisc.org blocks automated fetches; Wayback copies of the official files): ANSI/AISC 360-16 with Commentary (https://www.aisc.org/globalassets/aisc/publications/standards/a360-16-spec-and-commentary.pdf), ANSI/AISC 360-22 (…/product-files-not-searched/publications/standards/a360-22w.pdf), AISC Design Examples v16.0 (…/manuals/v16.0_vol-1_design-examples.pdf), AISC Shapes Database v15.0 (…/manual/v15.0-shapes-database/aisc-shapes-database-v15.0.xlsx, snapshot 2022-01-31). AISC Design Guide 9 (Seaburg and Carter, 1997/2003): a copy hosted at user.eng.umd.edu (not AISC's distribution; read for verification only). Its text pages could be read, but its equations and Appendix B charts are images (JBIG2) that could not be decoded here. So the DG9 equations used are the ones the 360 Commentary and Design Example H.6 quote: 4.1 τt = G·t·θ′, 4.2a τw = E·Sw1·θ‴/tf, 4.3a σw = E·Wno·θ″, 3.6 a = √(ECw/GJ). The channel and I-shape warping properties are derived from thin-walled theory and checked against the Shapes Database (below). **VERIFIED.**

- **H3.1 (360-16 = 360-22).** Tn = Fcr·C (H3-1), φT = 0.90, ΩT = 1.67. Round HSS: Fcr = max(1.23E/(√(L/D)·(D/t)^(5/4)) (H3-2a), 0.60E/(D/t)^(3/2) (H3-2b)) ≤ 0.6Fy. Rectangular HSS: h/t ≤ 2.45√(E/Fy): 0.6Fy (H3-3); ≤ 3.07√(E/Fy): 0.6Fy·2.45√(E/Fy)/(h/t) (H3-4); ≤ 260: 0.458π²E/(h/t)² (H3-5); h = flat width of the longer side (B4.1b(d)). User note: C = π(D − t)²t/2 (round, conservative), C = 2(B − t)(H − t)t − 4.5(4 − π)t³ (rectangular). Commentary C-H3-1: exact round C = π(D⁴ − Di⁴)/(16D), the value the Manual tabulates (HSS5.000×0.250: 7.95 in.³).
- **H3.2.** Tr ≤ 0.2Tc: torsion neglected, H1. Otherwise H3-6, (Pr/Pc + Mr/Mc) + (Vr/Vc + Tr/Tc)² ≤ 1.0. 360-22 writes Mrx/Mcx + Mry/Mcy and adds "Vr/Vc shall be taken as the larger value for the x- or y-axis" (all terms positive); 360-16 writes one Mr/Mc and one Vr/Vc.
- **H3.3.** Non-HSS members: the lowest of yielding under normal stress Fn = Fy (H3-7), shear yielding Fn = 0.6Fy (H3-8) and buckling Fn = Fcr "determined by analysis" (H3-9); φT = 0.90, ΩT = 1.67; constrained local yielding permitted. The Commentary: elastic stresses by established theory; normal and shear stresses may in most cases be considered separately; refers to DG9.
- **Design Example H.6 (W10×49, 15 ft, 15 kips at midspan with 6 in. eccentricity, LRFD):** DG9 Appendix B Case 3, α = 0.5, a = 62.1 in., l/a = 2.90; chart values θ′·GJ/T = 0.28 (support), θ″·GJa/T = −0.44, θ‴·GJa²/T = −0.50 (midspan), −0.22 (support). Stresses: σw = 28.0, σb = 12.4, total 40.4 ksi; τt = 10.2 (flange) / 6.16 (web), τw = 0.563 (support) / 1.28 (midspan), τb = 0.630 (flange) / 2.42 (web), total 11.4 ksi. Buckling Fn = Fcr = φMn·Cb/(φSx) = 65.8 ksi > Fy, so yielding controls: 0.9·50 = 45.0 ≥ 40.4, 0.9·30 = 27.0 ≥ 11.4. Keystone's exact Case 3 functions: 0.2775, 0.4478, 0.5000, 0.2225 (the charts are read to two digits).
- **DG9 (text):** 3.2: for single angles and tees warping stresses are usually neglected (pure torsion dominates); 4.2, 4.3 same; 4.6.1: for I-shapes σw and σb peak at the flange tips and at two tips they add whatever the directions, and τt, τw, τb add in the flange (4.8b, 4.9b); for channels and Z-shapes no general rule, several points must be checked; 4.7.1: second-order effects are presumed in the stresses.
- **Shapes Database v15.0 torsion columns:** W10×49: Wno = 23.6 in.², Sw1 = 33.0 in.⁴, Qf = 12.8 in.³, Qw = 29.8 in.³ (Qf = (bf − tw)/2·tf·(d − tf)/2, Qw = bf·tf·(d − tf)/2 + tw(d/2 − tf)²/2). C12×20.7: Wno = 10.3 in.², Sw1 = 4.60, Sw2 = 3.13, Sw3 = 1.58 in.⁴, Cw = 112 in.⁶, eo = 0.870 in.; thin-walled values with b′ = bf − tw/2, h = d − tf, e (from the web centreline) = 3b′²tf/(6b′tf + h·tw): Wno = (b′ − e)h/2 = 10.29, Sw1 = tf(b′ − e)²h/4 = 4.61, Sw2 = tf·h·b′/2·(b′/2 − e) = 3.14, Sw3 = |Sw2 − tw·e·h²/8| = 1.57.
- **Design Examples H.5A–C:** HSS6×4×¼ (t = 0.233 in.): C = 10.1 in.³, h/t = 22.8, Fcr = 30 ksi, Tn = 303 kip-in., φTn = 273, Tn/Ω = 181. HSS5.000×0.250, 14 ft: H3-2a 133 ksi, H3-2b 175 ksi, Fcr = 30 ksi, C = 7.95, Tn = 239, φTn = 215, Tn/Ω = 143. H.5C (8 ft beam, 6 in. eccentric load): support 0.166 (LRFD) / 0.168 (ASD); at Tr = 0.2Tc (x = 0.700 ft) 84.6/384 + (9.07/66.7 + 0.20)² = 0.333.
- **H2 (both editions).** H2-1 |fra/Fca + frbw/Fcbw + frbz/Fcbz| ≤ 1.0 at the critical points with the sense of the stresses; permitted for any shape in lieu of H1; Fcb from Chapter F with S of the point. Design Example H.2 (W14×99): 12.4/38.8 + 19.1/49.1 + 17.4/67.6 = 0.966 (LRFD), 0.970 (ASD).
- **E6.1 (360-16 = 360-22).** Snug-tight connectors: (Lc/r)m = √((Lc/r)o² + (a/ri)²) (E6-1). Welded or pretensioned: a/ri ≤ 40: (Lc/r)o (E6-2a); > 40: √((Lc/r)o² + (Ki·a/ri)²) (E6-2b), Ki = 0.50 angles back to back, 0.75 channels back to back, 0.86 otherwise; ri the minimum radius of one component. E6.2(a): a/ri ≤ ¾ of the governing slenderness of the built-up member. Design Example E.5 (2L4×3½×⅜ LLBB, ¾ in., 8 ft): a = 32 in., rz = 0.719 in., a/ri = 44.5, (Lc/r)m = √(56.8² + (0.5·44.5)²) = 61.0, Fey = 76.9 ksi; amax = ¾·76.8·0.719 = 41.4 in.
- **Storey drift ratio.** C2.2b(d) (360-16 and 360-22; Keystone's earlier comments called it C2.2b(4)): with ratio ≤ 1.7 in all storeys (LRFD or 1.6 × ASD, stiffness of C2.3) the notional loads may be applied in gravity-only combinations only; the same 1.7 in C2.1(b) and C2.2a. Appendix 7.2.1(b): effective length method only with ratio ≤ 1.5 (nominal stiffness); user note: the ratio may be taken as B2 of Appendix 8; 7.2.3(b) exception: K = 1 for all columns when ≤ 1.1. Commentary C2.2b: "Δ2nd/Δ1st or B2 ≤ 1.7 using the reduced elastic stiffness (or 1.5 using the unreduced elastic stiffness)". A-8-6 B2 = 1/(1 − αPstory/Pe,story) ≥ 1; A-8-7 Pe,story = RM·H·L/ΔH; A-8-8 RM = 1 − 0.15Pmf/Pstory; ΔH the load-weighted average drift "or, alternatively, the maximum drift"; user note: RM = 0.85 lower bound with moment frames, 1 without; H and ΔH from "any lateral loading that provides a representative value of story lateral stiffness". Design Example C.1B: Δ1st = 0.145 in., Δ2nd = 0.204 in., ratio 1.41 ≤ 1.5 (LRFD); RM = 0.925 (Pmf = 144 of 288 kips); the frame is W12×65 columns (20 ft) and a W18×40 beam (30 ft, from C.1C). Keystone: Δ1st 0.1485 in., Δ2nd/Δ1st 1.442 (one element per column), B2 1.487 with RM = 0.925.
- **Not confirmed (refused or stated):** DG9 eqs 4.16a/b (interaction of yielding and buckling normal stresses) and its Appendix B formulas could not be read (images); Keystone uses the H.6 approach (Fcr = Mn/S) and its own exact solution of the warping equation, which matches the H.6 chart values. Torsion of asymmetric I-shapes and double channels is not designed (their other checks are refused too). A sidesway buckling analysis for Pe,story is not available.

## EN 1993-1-1 angles, tees and double angles (read 2026-10-17 for `steel/en1993/angles.rs`)

Sources: EN 1993-1-1:2005 incl. AC:2006/AC:2009 (public.resource.org copy of BS EN 1993-1-1:2005, VERIFIED text); SCI P363 "Blue Book" interactive edition, UK NA (steelforlifebluebook.co.uk: explanatory notes 3, 4, 6 and the equal-angle property, effective-area and compression tables, VERIFIED); Steel Buildings in Europe, Single-storey steel buildings Part 5 "Detailed design of trusses" (steelconstruction.info SBE_SS5.pdf, VERIFIED); NSC July/Aug 2022 "Design of angles" (SCI advisory note, VERIFIED); AISC 360-16 Commentary Table C-F10.1 (βw of unequal angles).

- **Classification.** Table 5.2 sheet 3 (angles): class 3 when h/t ≤ 15ε and (b + h)/2t ≤ 11.5ε, "refer also to outstand flanges (sheet 2)", and "does not apply to angles in continuous contact with other components". Sheet 3 gives no class 1/2 limits. SBE SS5 App. B classifies an angle under N + M by sheet 3 (class 4) and by sheet 2 for the legs with c = h − t − r (c/t = 7.93 for L150×150×15: class 2) and takes the worse; NSC 2022 also uses c = h − t − r for an angle leg in bending (150 × 10 leg: c ≈ 128 mm). EN has no row for tee stems: Keystone classifies them as outstands (sheet 2), c = h − tf − r.
- **Class 4 in compression.** P363 note 4.2: Aeff from EN 1993-1-5 4.4; equal angles Aeff = A − 2t(1 − ρ)h, unequal A − t(1 − ρ)(h + b). Back-calculation from the S355 tables shows ρ from b̄ = the full longer leg, kσ = 0.43 (200×200×16: ρ = 0.936; 150×150×10: Aeff/A = 0.814; 200×150×15: ρ = 0.893 for both legs). Many sections "Class 4" have Aeff = A (λ̄p ≤ 0.748). 6.2.2.5(4), 6.2.4(4) and 6.3.1.1(2): the shift eN of an unsymmetric class 4 section gives ΔM = NEd·eN.
- **Shear areas** 6.2.6(3)(c) (AC:2009): rolled T-section, load parallel to the web, Av = A − b·tf + (tw + 2r)·tf/2; welded T Av = tw(h − tf/2). No angle row (Keystone takes the leg parallel to the force).
- **Table 6.2:** U-, T- and solid sections curve c, L-sections curve b, any axis, all grades (S460 too). 6.3.1.4(3): torsional and torsional-flexural buckling use the z-axis curve. Table 6.4: LTB curve d for "other cross-sections".
- **Annex BB.1.2 (informative):** angle web members with chords giving end restraint and ≥ 2 bolts (or welded): eccentricities neglected, λ̄eff,v = 0.35 + 0.7λ̄v, λ̄eff,y = 0.50 + 0.7λ̄y, λ̄eff,z = 0.50 + 0.7λ̄z; one bolt: 6.2.9 with Lcr = L. P363 applies it with the system lengths Ly = Lz = Lv = L, Aeff in λ̄ for class 4, and gives the torsional buckling resistance separately with Ncr,T = A·G·IT/I0, I0 = Iu + Iv + A(u0² + v0²) (no warping; independent of length). Reproduced by hand: L100×100×10 S275, 2 m: λ̄v = 1.182 → λ̄eff,v = 1.177, χ = 0.491, 259 kN (published 259); T: IT = 6.97 cm⁴ → 461 kN (461). L150×150×10 S355 (class 4): 555 kN at 2 m (556), T 608 kN (608).
- **6.4.4 / Table 6.9:** members in contact or with packing plates connected at ≤ 15·imin (one angle) are checked as one integral member (shear stiffness ignored); 70·imin for star-battened angles. SBE SS5 4.1: for battens further apart, the conservative product χ = min(χy, χz)·χv of the angle between battens (their example: χv = 0.915 with 0.7·1366 = 956 mm, χ = 0.346, 1056 kN).
- **SBE SS5 4.1 diagonal 2L150×150×15 S355, gap 10 mm, L = 5.464 m:** class 4 with Aeff = A = 86 cm², Nc,Rd = 3053 kN; in plane (Iz = 1796 cm⁴, 0.9L) Ncr = 1539 kN, λ̄ = 1.408, χ = 0.378, Nb,Rd = 1154 kN; out of plane (Iy = 3737 cm⁴, L) Ncr = 2594 kN, λ̄ = 1.085, χ = 0.544, 1661 kN. Torsional-flexural buckling not checked there; its interaction check uses the Annex A (Method 1) factors.
- **LTB of angles and tees.** NSC 2022: EN gives no design advice for angles in bending; SCI advises another profile for unrestrained bending; the IStructE Grey Book resolves moments onto u-u and v-v and uses λ̄LT from the BS 5950 B.2.9 form with curve d. P363 note 3.2.7: "BS EN 1993-1-1, 6.3.2 enables the buckling resistance moment for angles to be determined. The procedure is quite involved." NCCI SN003b covers only doubly symmetric sections (it points to an LTB analysis otherwise); the mono-symmetric NCCI (SN030) and its C3 tables could not be obtained (UNVERIFIED), so Keystone uses the uniform-moment case (C1 = C3 = 1, zg = 0), the classical elastic result Mcr = π²EIz/L²[√(Iw/Iz + L²GIt/(π²EIz) + zj²) + zj]. Check: for single angles 2·zj equals βw of AISC 360-16 Commentary Table C-F10.1 within 1 % (L9x4 6.54 … L4x3 1.65 in.), i.e. this Mcr is the elastic moment of AISC Eq. F10-4.
- **Interaction.** 6.3.3 and Annex A/B are stated for doubly symmetric members; SBE SS5 applies 6.3.3 to a double angle anyway. 6.2.1(7) allows the linear summation N/NRd + My/My,Rd + Mz/Mz,Rd for all classes (conservative); (6.44) adds eN for class 4.
- **Tension of angles connected by one leg:** 6.2.3(5) refers to EN 1993-1-8 3.10.3 (β2, β3 by pitch; SBE SS5 4.2.2 uses β3 = 0.5 for p1 = 2.5d0 and notes it is conservative for a double angle); Keystone leaves it to the net area ratio.

## Seismic and wind, second pass (read 2026-10-17 for `keystone_loads::seismic` and `wind`)

**ASCE 7-22 Chapter 12 and 11 (VERIFIED: ASCE AMPLIFY version-history text of 12.8.1.1, 12.8.1.3, 11.4.5, 11.4.5.1, 12.3.2.1).**
- 12.8.1.1: "Where the design spectral acceleration parameter Sa determined in accordance with either Section 11.4.5.1 or Chapter 21 is available, either Method 1 or Method 2 is permitted … Where Exception 2 of Section 11.4.5 applies, Method 1 shall not be used. The lower bound … provided in Eqs. 12.8-6 and 12.8-7 shall be applicable for both Method 1 and Method 2." Method 1: Cs = Sa/(R/Ie) (12.8-2), Sa at the period T of 12.8.2; "Where Equation (12.8-2) is used and the period T is less than the period at which Sa is maximum, the maximum value of Sa shall be used." Method 2: Cs = SDS/(R/Ie) (12.8-3), "need not exceed" 12.8-4 (T ≤ TL) / 12.8-5 — so Method 1 has no upper limit. (The AMPLIFY version history shows an earlier text with SDS in 12.8-2, corrected to Sa.)
- 11.4.5 Exception 2: where the multi-period MCER values are not available from the USGS Seismic Design Geodatabase, the two-period spectrum of 11.4.5.2 is permitted. 11.4.5.1: Sa = 2/3 of the multi-period MCER spectrum at T = 0, 0.01, 0.02, 0.03, 0.05, 0.075, 0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.75, 1, 1.5, 2, 3, 4, 5, 7.5, 10 s; linear interpolation between; beyond 10 s Sa(10)·10/T for T ≤ TL and Sa(10)·10·TL/T² for T > TL.
- 12.8.1.3 title "Maximum SDS Value in Determination of Cs and Ev": "The values of Cs and Ev are permitted to be calculated using a value of SDS equal to 1.0, but not less than 70 % of the value of SDS … provided that all of the following criteria are met" (seven, as listed above; criterion 1: no irregularities of 12.3.2). The 7-10 Ss = 1.5 form is gone; with Method 1 only 12.8-6 contains SDS.
- Table 12.3-1 Type 1 (7-22): "Torsional irregularity, defined to exist where either: • More than 75 % of any story's lateral strength below the diaphragm is provided at or on one side of the center of mass, or • The Torsional Irregularity Ratio (TIR) exceeds 1.2. The story lateral strength is the total strength of all seismic-resisting elements sharing the story shear for the direction under consideration." (7-16 had 1a/1b by drift ratios 1.2/1.4 with Ax = 1 and the rigid/semirigid restriction.) Table 12.3-1a grades the requirements by TIR.
- SECONDARY: Rudra & Ghosh, "Evaluation of ASCE 7-22 ELF procedures: Method 2 versus Method 1" (ICC Building Safety Journal, April 2026): SDS of 7-22 = 90 % of the largest Sa over 0.2–5 s, so at 0.2 s Method 2 = 0.9 × Method 1 when the spectrum peaks at or before 0.2 s; Method 2 often larger at 0.25–1.5 s; Utah HB 65 amendment requires Method 1; proposed 2027 IBC S101-25 caps Sa at SDS for short periods (not ASCE 7-22). No published numerical Method 1 example found.
- 12.4.2.2 (Ev = 0.2·SDS·D) has no 7-22 version-history page (unchanged from 7-16); its exceptions were not re-read.

**EN 1998-1 4.3.3.2.2(5)** (VERIFIED earlier): T1 = 2·√d (4.9), d the lateral elastic displacement of the top of the building (m) due to the gravity loads applied in the horizontal direction. It is the one-degree-of-freedom 2π·√(d/g) with 2π/√9.81 = 2.006 rounded to 2.

**ASCE 7-22 Chapter 28 roof zones (VERIFIED: AMPLIFY 28.3.2.1, 28.3.2.2 text and the Figure 28.3-1 / 28.3-2 images).**
- 28.3.2.1: every corner windward in turn, all zones loaded together; "Zones 2E and 3E shall be located along the roof edge perpendicular to the ridge that is nearest the corner being evaluated"; flat roofs θ = 0 "with the Zone 2/3 and Zone 2E/3E boundary located at the mid-width of the building"; "The roof pressure coefficient (GCpf), when negative in Zones 2 and 2E, shall be applied in Zone 2/2E for a distance from the edge of roof equal to 0.5 times the horizontal dimension of the building parallel to the direction of the MWFRS being designed or 2.5 times the eave height at the windward wall, whichever is less; the remainder of Zone 2/2E extending to the ridge line shall use … Zone 3/3E." 28.3.2.2: Load Case 3 uses Case 1 coefficients, Load Case 4 Case 2 coefficients, T zones from Figure 28.3-2; the same paragraphs repeated.
- Figure 28.3-1 drawings: Case 1 (wind across the ridge) zone 2 windward slope, 3 leeward, 1E–4E strip 2a; Case 2 (wind along the ridge) zone 1 side wall and zone 2 slope on the reference corner's side, 3/4 the other side, 2E/3E and 1E strip 2a at the windward gable end, 5E width a. Figure 28.3-2: the across-ridge drawing (captioned Load Case 4 in the image, Load Case 3 by the tables and text) puts 2T/3T on the half beyond 0.5L from the corner end; the along-ridge drawing has no roof T zones (only 5T, 6T on the end walls).

## Building tools: drift at the centre of mass, centres of rigidity, diaphragm forces in cuts, result lines (read 2026-10-18 for `keystone_solver::post` and the result lines)

**Storey drift at the centre of mass (SECONDARY: CSI wiki and Dlubal knowledge base; ASCE 7 wording from the STRUCTURE magazine summary, not the code text).**
- The CSI programs list the centre-of-mass displacements of each diaphragm (UX, UY, RZ) as their own table ("diaphragm centre of mass displacements"), separate from the storey drift and max/average drift tables (CSI wiki "Mode shapes in ETABS", https://web.wiki.csiamerica.com/wiki/spaces/etabs/pages/1474693). Drift = difference of displacements over the storey height.
- ASCE 7-16/7-22 12.8.6 (as summarised in STRUCTURE magazine, "ASCE 7-16 provisions for lateral drift determination", https://www.structuremag.org/article/asce-7-16-provisions-for-lateral-drift-determination/): where the centres of mass align, the storey drift is the difference of the centre-of-mass displacements of the floors bounding the storey; where they do not, the upper centre of mass may be projected vertically onto the lower floor and the relative displacement of the projected point used; torsionally irregular buildings in SDC C–F use the largest difference of aligned points at the edges (our "max drift on column lines").
- RFEM 6 Building Model add-on: the "Interstory drifts" table lists each storey's displacement and the difference between storeys; the values are "the average value of the floor displacements", not a centre-of-mass point; for ASCE 7 drift Dlubal adds a node at each centre of mass and a copy of it on the floor below (the projection), and for a response spectrum takes the difference per mode and combines afterwards, because envelope displacements cannot be subtracted (Dlubal online manual RFEM 6 Building Model 003132 and 005767; knowledge base 001885, https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001885).
- Keystone's choice: displacement at the storey's centre of mass from the rigid-body motion of its rigid diaphragm (exact for a rigid floor), or for a storey without a diaphragm the mass-weighted mean of the displacements of the joints at its level (RFEM's "average of the floor displacements", weighted by mass); drift at the centre of mass = top − bottom with the bottom read at the vertical projection of the upper centre of mass (ASCE's permitted projection; exact with a rigid lower diaphragm, the weighted mean otherwise). Response spectrum cases: per mode, then the case's modal and directional rules (as Dlubal recommends); combinations apply their rules to the drift itself.

**Centres of rigidity without a rigid diaphragm (SECONDARY: CSI wiki and Dlubal knowledge base).**
- CSI wiki "Center of rigidity" (https://web.wiki.csiamerica.com/wiki/x/H4AW): three unit cases at an arbitrary point (e.g. the centre of mass): Fx → diaphragm rotation Rzx, Fy → Rzy, Mz → Rzz; X = −Rzy/Rzz, Y = Rzx/Rzz (relative to the load point) — the definition Keystone already uses for rigid diaphragms.
- CSI wiki "Center of rigidity for semi-rigid diaphragm" (https://web.wiki.csiamerica.com/wiki/spaces/etabs/pages/1474781): only applicable to rigid diaphragms; with in-plane deformation there is "no unique solution"; recommended workaround: analyse with rigid diaphragms to obtain the centres, then switch to semi-rigid for the final analysis.
- Dlubal knowledge base 001779 (https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001779): "the center of rigidity is only calculated in case of a rigid diaphragm" (table "Centers of Mass and Rigidity" per storey).
- Hand definition of a single storey with independent lateral elements of stiffness ki at xi (rigid floor): xCR = Σki·xi / Σki (textbook; with a rigid floor, a force at xCR translates the floor without turning it — follows from the 2 × 2 stiffness of translation and rotation, independent of the torsional stiffness of the elements).
- Keystone's choice: the CSI workaround made automatic — for a storey without a rigid diaphragm, its floor (every joint at its level, mesh joints of areas whose corners are all on it) is made rigid for this calculation only, the other floors stay as modelled, and the three unit loads are applied at its centre of mass. Reported with the basis "floor made rigid" so it is not mistaken for a property of the flexible floor. EN 1998-1 4.2.3.2(8) allows approximate definitions of the centre of stiffness for multi-storey buildings (clause number from memory: NOT VERIFIED here).

**Diaphragm forces in vertical section cuts (VERIFIED in CSI's help for the section cut form; SECONDARY for the rest).**
- SAP2000's "Section Cut Stresses and Forces" form reports integrated forces on the left and right side of a drawn cut with check boxes for the object types included (frames, shells, solids, links) — no diaphragm term (https://docs.csiamerica.com/help-files/sap/Menus/Draw/Draw_Section_Cuts.htm). A rigid diaphragm passes in-plane forces between its joints through the constraint, not through the slab's membrane (with every slab joint constrained, the membrane strains and forces are zero), so a vertical cut through a rigid floor that sums element forces only misses the force the floor transfers.
- Keystone's choice: like the joint constraints already, a floor diaphragm with joints on both sides of a plane cut adds minus the sum of its constraint forces (UX, UY, RZ) on the summed side's joints, mesh joints included. Equilibrium check: the cut force equals the loads plus the reactions on the summed side.

**Result lines along areas (SECONDARY: Dlubal online manual and wiki; CSI help).**
- RFEM 6 "Result sections" (online manual RFEM 6 000084, https://www.dlubal.com/en-US/downloads-and-information/documents/online-manuals/rfem-6/000084): result objects defined by "2 points and vector" (a plane through two points along a projection direction) or along existing lines; "Assigned to" limits the surfaces; where the plane meets a surface the result diagram is drawn along the intersection, by default perpendicular to the surface (local +z); shown or hidden in the results navigator; results also in a separate result-diagram window (Dlubal structural analysis wiki 000039). Dlubal knowledge base 001275: mean and sum (integral) values along a line or section in the result diagrams.
- SAP2000's drawn section cut on shells gives only the integrated resultant, no diagram along the line (CSI help above; users mesh finer to read values at points).
- Keystone's choice: a "result line" saved with the model (two end points, a projection direction X, Y or Z, optional areas), drawn as a diagram of the chosen shell result (m11, m22, m12, v13, v23, f11, f22, f12, the moment and shear on the cut, or a displacement) along the intersection with every area, with the line integral (and the mean) shown; listed in the navigator and in a table.
- Hand values for the checks: simply supported square plate under uniform load, Navier series (Timoshenko & Woinowsky-Krieger, Theory of Plates and Shells, Table 8: ν = 0.3, centre mx = my = 0.0479·q·a², w = 0.00406·q·a⁴/D); one-way slab of span L under q: the line integral of m across the width b at midspan = q·b·L²/8.

**Developed elevations** (ETABS: an elevation drawn along a polyline of grid lines, unfolded): not researched further in this batch; left open.

## Constraints and springs extras (read 2026-10-17 for joint constraints, line and area springs)

**SAP2000 (VERIFIED: CSI Analysis Reference Manual, Chapter V "Constraints and Welds", 2011 edition, docs.csiamerica.com/manuals/misc/CSI%20Analysis%20Reference%20Manual%202011-12.pdf; SAP2000 online help forms).**
- Automatic constraint axes, "Plane Definition" (p. 52) for Diaphragm and Plate: centroid of the constrained joints, second moments of their positions about it, principal values and directions; the direction of the **smallest** principal second moment is the normal (zero when the joints are coplanar). "If no unique direction can be found, a horizontal (X-Y) plane is assumed" (coincident or collinear joints, or a distribution more nearly three-dimensional than planar). "Axis Definition" (p. 56) for Rod and Beam: the direction of the **largest** principal second moment; no unique direction → vertical (Z). The user may instead give a coordinate system and its X, Y or Z axis ("to specify a horizontal plane for a floor with a small step in it"). The automatic direction is not limited to the coordinate axes.
- Diaphragm Constraints form (help, Define › Joint Constraints): Auto is the default; "if the joints lie in a unique plane, it is usually best to choose the Auto option"; with Auto the coordinate system has no effect; the per-Z-level option needs the Z axis.
- Body and Equal use a chosen fixed coordinate system; the Local constraint has none (joint local axes). **Symmetry** (pp. 61–64): SAP2000 has no separate symmetry constraint; axisymmetry, cyclic symmetry and symmetry about a point are modelled with **Local constraints** between joints whose local axes follow a cylindrical or spherical system, plus restraints on the symmetry line or point. Keystone already has Local constraints and joint local axes, so no new kind is added (a generator that sets up such joints is a possible convenience later).
- Joint Forces form (help, Assign › Joint Loads › Forces): values "in a fixed coordinate system (global or user-defined system) or the joint local coordinate system"; add / replace / delete. API PointObj.SetLoadForce (ETABS 2016 API page; SAP2000 has the same argument): CSys "Local" or a defined system, default Global; values F1, F2, F3, M1, M2, M3.
- Assign Springs Along Frame Object (help): a simple spring per unit length (tension and compression, or one of them) or a link property; direction parallel to a frame local axis, at an angle in the 2-3 plane, or a user vector; add / replace / delete. The form lists no rotational line spring (CSI wiki "Line and area springs": the spring is distributed to the nodes of the internal mesh by tributary length).
- Assign Automatic Area Mesh (help): "Add on Edge when restraints/constraints exist at adjacent corner points" and "Add on Faces when restraints/constraints exist at all corner points" (only when the local axes match).

**RFEM 6 (VERIFIED: online manual, Member Supports, dlubal.com/en-US/downloads-and-information/documents/online-manuals/rfem-6/000053; SECONDARY: search excerpts of the nodal loads page rfem-6/000267, the RFEM 5 manual 004291 and the FAQ 000727).**
- Member supports (beam, rigid and rib members): translational springs (Cu,z from the subgrade modulus times the width, N/m²), shear springs and a **rotational spring about the member's longitudinal axis** (torsional restraint); nonlinear failure under positive or negative contact stress; spring values are design values.
- Nodal loads: components in the global or a user-defined coordinate system, or a specific direction (rotated, towards nodes, along a member or line).
- Results: members on an elastic foundation show **contact forces per unit length in the member axes x, y, z** (RFEM 5 table; divided by the width they give the soil pressure); surfaces show contact stresses σz (and τ) with totals per surface.

**Closed forms used in the tests.**
- Bar on a torsional (Winkler-type) foundation, fixed at x = 0, torque T at x = L: GJ·θ″ = kt·θ, λ = √(kt/GJ), θ(x) = T·sinh(λx)/(GJ·λ·cosh λL), tip twist T·tanh(λL)/(GJ·λ), torque T·cosh(λx)/cosh(λL) (the support takes T/cosh λL); the same equation as the bar on an axial elastic foundation (Hetényi 1946).
- A rotational foundation kr about the bending axis has the energy ½∫kr·v′², that of a tension N = kr: EI·v⁗ − kr·v″ = 0; cantilever with tip load P: tip deflection (P/kr)·(L − tanh(αL)/α), root moment P·tanh(αL)/α, α = √(kr/EI) (Timoshenko & Gere, beam-column in tension; derived again in the test).

**Decisions.** Keystone's constraints act about global axes (the DOF maps hold at most three terms), so an automatic axis takes the global axis nearest to the principal direction, with a message when the plane or line is turned out of the global axes (sloping roofs: the horizontal diaphragm, as building programs use). Constraints in arbitrary directions stay open with "constraint axes in a user coordinate system". Generated mesh joints join a constraint when all corners of their area are in it (the "faces" rule; the "edges" rule, both adjacent corners, is not applied by default because a constraint at two corners would then stiffen the whole edge).

## Openings in tables and groups, opening loads, curved area edges, tapered tables, mass matrices (read 2026-10-18 for batch 9: `model/openings.rs`, `loads/opening.rs`, `Area::curves`)

**Openings as objects (RFEM 6).** An opening is a hole in a surface: no finite elements inside, surface loads not applied there; defined by closed boundary lines (it may lie on a surface edge) or drawn from a shape list; its area and centre are reported (RFEM 6 manual, Openings: dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000041). The API object has number, boundary lines, surfaces, area, centre X/Y/Z, position and comment (apidocs.dlubal.com, structure_core/opening), which is what its Openings table lists; RFEM 5's Openings table had boundary lines, "in surface" and area (RFEM 5 manual 004206). Whether RFEM copies an opening with a copied surface: not found (a Dlubal FAQ, 004628, advises selecting dependent objects with the structure when copying). *Keystone:* an Openings table (name, corner joints editable, shape "Rectangle a × b" or "Polygon (n corners)", area, areas cut); openings in groups (their own group column), selected, coloured, locked and brushed like other objects, a navigator class under Structure; replicate and mirror copy the openings of the selected areas (the copy keeps its holes, the mesh setting is copied), a lone opening is copied into whatever areas it then overlaps (copies that would cut nothing, repeat or overlap an opening are not made and counted in the status line); moving areas moves the openings that cut only selected areas.

**SAP2000 / ETABS.** SAP2000 has no opening object: CSI's circular-opening example replicates joints radially, draws "None" frames, divides the area and deletes the inner areas (CSI knowledge base, content 2165396). ETABS assigns Shell › Openings, "assumed to carry no load" (docs.csiamerica.com/help-files/etabs/Menus/Assign/Shell/Opening.htm); SAFE has an "unloaded opening" option. SAP2000 Edit › Replicate copies the selected objects with chosen assignments; openings are not mentioned (help Menus/Edit/Replicate).

**Opening loads (RFEM 6, manual 000271 "Opening Loads"; API opening_load).** A load on an opening (e.g. wind on a hatch) distributed onto the opening's boundary lines. Force loads only, two distributions: "uniform/trapezoidal" (constant over the opening, applied to the boundary lines as trapezoidal line loads, shown for a rectangular opening) and "linear/trapezoidal" (three reference nodes with values). Directions local z, global X/Y/Z or user U/V/W, per true or projected area; a "smooth concentrated load" option and "show loads on boundary lines" in the display. The split rule is not stated; trapezoids on a rectangle's sides imply 45° (angle-bisector) tributary areas. RFEM 5's tool "Convert area loads on openings to line loads" offered "axes of angles" (bisectors) or "constant", with a check of the sums of loads and moments (KB 000484, FAQ 003197). No SAP2000 equivalent found (the nearest is "uniform to frame" area loads, which go to frames around a null area). *Keystone:* `OpeningLoad` (pattern, opening, gravity / global / local 3 direction, pressure, per true or projected area, distribution): **tributary** (default) — every point goes to the nearest edge; on a convex opening the depth of edge k's region at a point of the edge is min over j ≠ k of dⱼ/(1 − nⱼ·nₖ), which gives the bisector split exactly (trapezoids q·b/2 high on the long sides of an a × b rectangle, triangles on the short ones; a triangle's sides take q·r·side/2 with r the inradius); concave openings fall back to **constant** q·A/P on every edge (with a note). The analysis applies the line loads to the mesh nodes on the opening's edges (consistent nodal forces, exact for the piecewise linear loads); Σ edge loads = q·A. Linear (three-point) opening loads: not yet.

**Curved surface edges.** RFEM 6 lines may be arcs (start, end, control point) or circles (centre, radius, normal) (manual 000038); FE elements have straight edges, so a curved boundary is approximated by element edges and refined by the target FE length or line refinements (Dlubal FAQ 003528; RFEM 6 mesh settings 000242); a separate arc division setting: not found. SAP2000/ETABS area edges are straight (meshing by edge points applies to triangles and quadrilaterals: SAP2000 help Area_Object_Dividing_or_Meshing); curved slabs are polygons. *Keystone:* `Area::curves` (an arc per edge, stored like a curved frame's: rise and segments); the analysis mesh divides an arc into chords with ends on the arc, as many as the arc's segments (5° by default) or the element size asks, the same for every area sharing the edge; areas with curved edges must be meshed.

**Circular plates (VERIFIED: Timoshenko, *Theory of Plates and Shells*, 1st ed. 1940, Ch. III §16 "Uniformly loaded circular plates", p. 58 ff.; full text archive.org in.ernet.dli.2015.124270).** Clamped edge: w_max = q·a⁴/(64·D) (from Eq. 62); simply supported: w_max = (5 + ν)·q·a⁴/(64·(1 + ν)·D) (Eq. 68), about 4.08 times the clamped value for ν = 0.3; D = E·t³/(12·(1 − ν²)). The same values are the targets of ANSYS VM15 (0.08736 in clamped, 0.08904 in simply supported; ansyshelp VM15) and a LIRA test (2.211 mm clamped). Keystone (a = 2.5 m, t = 0.05 m, E = 30 GPa, ν = 0.3, q = 10 kPa: 17.773 mm clamped, 72.461 mm simply supported): element size a/5, a/10, a/20 give −3.6 %, −0.27 %, +0.08 % clamped and −12.1 %, −5.5 %, −1.1 % simply supported (the simply supported plate converges more slowly on the polygon of chords).

**Tapered sections in tables.** SAP2000's non-prismatic definition grid lists start section, end section, length, length type (variable/absolute) and the EI33/EI22 variation per segment (help Define/Section_Properties/Frame_Sections/Nonprismatic); the database table name was not found. One taper over several frame objects is documented for ETABS (Assign › Frame › Nonprismatic Property Parameters: "Default" = the object's clear length, or "Advanced User Specified": the total clear length of the taper and where this object starts along it; ETABS help) and not confirmed for SAP2000. RFEM 6 tapers are per member (section at i, j and an internal point; distributions uniform, linear, tapered at start/end/both, offsets, saddle) and member sets carry no taper (apidocs member, member_set; KB 002076 puts a tapered and a uniform member in one set for design). *Keystone:* the sections table gives area, I33 and I22 "at joint i … at joint j" and an "Along the member" column ("Uniform" or "Tapered: d × b to d × b mm (n segments)"); section lists name the tapered depths. A taper over several objects: not yet.

**Mass matrices.** SAP2000 always uses lumped masses: a frame's mass goes to its two joints like the reactions of a simply supported beam, translational only, releases ignored (SAP2000 v11 Basic Analysis Reference, pp. 35 and 66; CSI KB "Joint"). RFEM 6 modal analysis offers a diagonal (lumped, translational or with rotations), a consistent and a unit mass matrix (RFEM 6 / RSTAB 9 Dynamic Analysis manual 000359; default not stated). *Keystone:* lumped (as SAP2000); a consistent option: not yet.

## Response spectrum scaling, accidental torsion and user seismic loads (read 2026-10-18 for `keystone_solver::analysis::spectrum` and `keystone_loads::seismic::user`)

The verbatim ASCE 7-22 text is paywalled; the 7-16 wording below is quoted by secondary sources, and the 7-22 numbering is confirmed from secondary sources only (marked).

**ASCE 7 12.9.1 (modal response spectrum analysis).**
- 12.9.1.2 (7-16 wording, quoted by CSI and ideCAD): force quantities from the spectrum "divided by the quantity R/I"; "the value for displacement and drift quantities shall be multiplied by the quantity Cd/I" (Cd/Ie, not Cd/R). Sources: CSI knowledge base "Response-spectrum scale factor" (web.wiki.csiamerica.com/wiki/spaces/kb/pages/1476962), help.idecad.com 12.9.1.4.
- 12.9.1.4.1 forces (7-16 and 7-22): where the calculated period exceeds CuTa, CuTa is used for V; "where the combined response for the modal base shear (Vt) is less than 100 % of the calculated base shear (V) using the equivalent lateral force procedure, the forces shall be multiplied by V/Vt". Scaling up only; no reduction is required. 85 % became 100 % in ASCE 7-16 (ATC-63/76/84 studies: designs with the 15 % reduction missed the collapse target; STRUCTURE magazine 2021-03, "Just the FAQs", Guglielmo).
- 12.9.1.4.2 drifts (7-16 wording): "where the combined response for the modal base shear (Vt) is less than CsW, and where Cs is determined in accordance with Eq. 12.8-6, drifts shall be multiplied by CsW/Vt". 7-16 Eq. 12.8-6 is the near-fault bound 0.5·S1/(R/Ie); in ASCE 7-22 it is Eq. 12.8-7 (SECONDARY: ASCE Standards Exchange question "Scaling of MRSA drifts", accepted answer by R. Hamburger: "on these sites, and on these sites only [S1 ≥ 0.6 g], it is necessary to scale the drift … using the base shear computed from Eq. 12.8-7"; Rudra & Ghosh, ICC 2026, give 12.8-2 Method 1, 12.8-3 Method 2, the 0.044·SDS·Ie ≥ 0.01 bound as 12.8-6 and the S1 bound as 12.8-7; Autodesk's 7-22 help gives Ta as 12.8-8, consistent with the +1 shift).
- 12.9.1.5 (7-10 12.9.5 wording via S.K. Ghosh Associates): horizontal shear distribution per 12.8.4 "except that amplification of torsion in accordance with Section 12.8.4.3 is not required where accidental torsion effects are included in the dynamic analysis model". SKGA: the exception applies only to displaced masses in the model; with static 5 % torsion added to the spectrum results, Ax still applies (SDC C and above with Type 1 irregularity). The exact 7-22 wording and any statement on scaling the torsion by V/Vt: NOT CONFIRMED.
- 12.8.6: δx = Cd·δxe/Ie.
- California HCAI (2025 intervening cycle) notes confusion over the ELF V used to scale MRSA with the 7-22 multi-period spectrum (amendment lets SDS be an upper bound) — not applied; Keystone uses the V the seismic definition generated.

**EN 1998-1:2004 (VERIFIED text).**
- 4.3.3.3 contains no rule to scale the modal response spectrum results to the lateral force method base shear. JRC EUR 25204 (2012) §5.10 designs the steel frame with the dynamic base shear (396.2 kN against 586.0 kN of the lateral force method), "due to the use of correct values of periods". So scaling is off by default for Eurocode projects (offered for National Annexes or other codes that ask for it).
- 4.3.2(1)P: eai = ±0.05·Li (4.3), "applied in the same direction at all floors"; Li the floor dimension perpendicular to the seismic action.
- 4.3.3.3.3(1): accidental torsional effects "may be determined as the envelope of the effects resulting from the application of static loadings, consisting of sets of torsional moments Mai about the vertical axis of each storey i" (4.17, Mai = eai·Fi), Fi "the horizontal force acting on storey i, as derived in 4.3.3.2.3 for all relevant directions" (the lateral force method distribution); (2) "with positive and negative signs (the same sign for all storeys)".
- JRC EUR 25204 §2.5.3 (Fajfar, Kreslin): the combination of these moments with the response spectrum results "is not clearly defined in EN 1998"; option 1 (adopted there, more conservative in X): the envelope of the four torsion sets added to the SRSS-combined results; option 2: torsion added per direction, then SRSS. For single-direction cases both are the same.
- 4.3.4: ds = qd·de (4.23), qd = q unless specified.

**Reference programs (workflow only).**
- CSI (SAP2000/ETABS) knowledge base "Accidental eccentricity for response spectrum analysis": the static procedure computes a storey moment Mz from the storey force of the spectrum analysis (ETABS 2015+: the storey shear difference) × the diaphragm eccentricity and adds the static response to the spectrum output ("only one positive value is required, since results will include envelopes"); alternatively displaced mass sources (then Ax not required). Scaling to the ELF base shear is manual (rerun with scale × V/Vt). ETABS "User coefficient" seismic: V = C·W, Fstory = V·w·h^k/Σw·h^k, apportioned by mass, eccentricity ratio 0.05 × diaphragm width × storey force about the centre of mass; "User loads": Fx, Fy, Mz per diaphragm at given ordinates or at the centre of mass with an additional eccentricity ratio (Lateral Loads Manual 2.2.2, 2.25; help pages).
- Dlubal RFEM 6 / RSTAB 9 dynamic analysis manual: "consider accidental torsion" with eccentricities defaulting to 5 % of the model dimensions (EN 1998-1 4.3.2, 4.3.3.3); the older RF-DYNAM Pro article: M = |Fx·ey| + |Fy·ex| with storey forces from the spectrum results, superimposed as alternatives. No base-shear scaling option found. RFEM 6's source of Fi: NOT CONFIRMED.

**Decisions in Keystone.**
- Scaling per horizontal direction of a case, factor max(1, share·V/Vt) with share 100 % (ASCE 7-22), V of the seismic definition as last generated (its period already bounded by CuTa) or given; Vt the modal combination of the modes' base reactions under that direction's excitation. Displacements: × Cs·W/Vt only where Cs is set by Eq. 12.8-7 (12.9.1.4.2), else unscaled (or "as the forces" on request). Cd/Ie is not put into the case results: the storey drift check applies it (12.8.6), as for static cases.
- Accidental torsion: static storey moments Mt = e·Fi with Fi of the static (ELF / lateral force method / user) distribution — what EN 1998-1 4.3.3.3.3 states and what ASCE 12.8.4.2 refers to — from the definition's torsion patterns (with Ax where the definition amplifies), solved statically and added with either sign to each direction's (scaled) result before the directional combination (JRC option 2); not scaled by V/Vt (the ELF forces already sum to V). The reference programs take Fi from the spectrum storey forces instead; the open question asks the engineer.
- User coefficient and user storey forces follow the ETABS-style inputs (V = C·W, exponent k, mass-proportional distribution, centre of mass or given point, same ±e·L eccentricity). SBC 301-2018 and ECP 201 contents: NOT CONFIRMED (one paper: ECP 201 follows EC8 with the period capped at 1.2 × the empirical period and Sd ≥ 0.2·ag·γ) — the user forms carry no code values.

## Live load reduction and pattern (skip) live loading (read 2026-10-18 for `keystone_loads::live_reduction` and `keystone_loads::pattern_live`)

**ASCE 7 Chapter 4 (VERIFIED: ASCE 7-10 text (public exhibit PDF, waterboards.ca.gov DDJ-148); ASCE 7-22 wording through CBC 2025 §1607.13/1607.14, which copies it, and the 7-22 §4.7.3 text quoted on collaborate.asce.org; SECONDARY: Tekla Structural Designer ASCE 7-16/22 page).**
- 4.7.2: members with KLL·AT ≥ 400 ft² (37.16 m²) may use L = L0(0.25 + 15/√(KLL·AT)) (Eq. 4.7-1), SI L = L0(0.25 + 4.57/√(KLL·AT)); L ≥ 0.50 L0 for members supporting one floor, ≥ 0.40 L0 for two or more. 7-22 keeps equation and limits. AT of a member supporting several floors is the sum of the floors' tributary areas (each column storey segment is its own member: R. Hamburger on the ASCE exchange).
- Table 4.7-1 (7-10 Table 4-2, same rows): interior columns 4; exterior columns without cantilever slabs 4; edge columns with cantilever slabs 3; corner columns with cantilever slabs 2; edge beams without cantilever slabs 2; interior beams 2; all other members (edge beams with cantilever slabs, cantilever beams, one-way and two-way slabs, members without continuous shear transfer normal to their span) 1. Footnote: KLL may be calculated instead.
- 4.7.3 (7-22): live loads above 100 psf (4.79 kN/m²) are not reduced, except members supporting two or more floors "by a maximum of 20 %, but the reduced live load shall not be less than L as calculated in Section 4.7.2" (7-10 said only "by 20 percent"): factor max(0.80, Eq. 4.7-1 with limits). 4.7.4 passenger vehicle garages: the same. 4.7.5: assembly uses not reduced. 4.7.6: AT of one-way slabs ≤ span × 1.5·span.
- 4.8.2 ordinary flat, pitched and curved roofs: Lr = L0·R1·R2, 12 ≤ Lr ≤ 20 psf (0.58–0.96 kN/m²); R1 = 1 (At ≤ 200 ft² / 18.58 m²), 1.2 − 0.001At (− 0.011At in m²), 0.6 (At ≥ 600 ft² / 55.74 m²); R2 = 1 (F ≤ 4), 1.2 − 0.05F, 0.6 (F ≥ 12), F = rise in inches per foot. 4.8.3: occupiable roofs may use 4.7.
- Worked examples (ENERCALC "Live Load Reduction Verification Example", ASCE 7-22, 2026): interior column, one floor, KLL = 4, AT = 570 ft², L0 = 80 psf → 45.131 psf; roof beam AT = 570 ft², 5:12, L0 = 20 psf → R1 = 0.63, R2 = 0.95, 11.97 → 12 psf. LibreTexts Ex. 2.7 (ASCE 7-16): 30 × 30 ft bay, KLL·AT = 3600 → 0.50.

**EN 1991-1-1:2002 + AC:2009 (VERIFIED: BS EN text, phd.eng.br copy; NSC May 2013 "Part One" for the UK NA, SECONDARY).**
- 6.2.1(4): imposed loads of a single category may be reduced by αA according to the area supported. 6.3.1.2(10): αA for floors and accessible roofs (category I), NOTE 1 recommended for categories A–D: αA = 5/7·ψ0 + A0/A ≤ 1.0 (Eq. 6.1), A0 = 10.0 m², αA ≥ 0.6 for C and D; NOTE 2: the National Annex may give another method. (The pre-AC Eq. 6.1 was wrong: use the AC:2009 text.)
- 6.2.2(2) and 6.3.1.2(11): for columns and walls the imposed loads of several storeys (categories A–D) may be multiplied by αn = [2 + (n − 2)ψ0]/n (Eq. 6.2), n > 2 the number of storeys above the loaded element from the same category. 3.3.2(2)P: with the imposed load as an accompanying action, only one of ψ (EN 1990 Table A1.1) and αn is applied. EN itself does not forbid αA and αn together; the UK NA allows either (also αA for columns: αA = 1 − A/1000 ≥ 0.75; αn steps to 0.6 for 5–10 storeys, 0.5 above) "but not both" (NSC; NA text not read).
- ψ0 (EN 1990 Table A1.1 recommended): A–D, F, G 0.7; E 1.0; H 0. Categories E and H are not reduced by αA/αn. With ψ0 = 0.7: αA = 0.5 + 10/A, αn = 0.7 + 0.6/n; n = 5 → 0.82.

**ETABS / SAP2000 (workflow only; CSI help "Live Load Reduction Factors" form, ETABS concrete frame design manual, CSI knowledge base).** ETABS reduces load patterns of type "Reducible Live" only, per member in design (frames, links, wall shells), never in the analysis output; tributary area from the floor shells loading the element; methods: code tributary area (ASCE influence area 4·AT for columns, 2·AT for beams), user curves, by stories supported; minimum factors single/multiple storey (0.5/0.4 influence area); columns: axial load only (default) or all forces; per-member overwrite "Live Load Reduction Factor" (0 = program calculated); reduced forces show in the design forces and design details. SAP2000: the same "Reducible Live" pattern type and the per-member design overwrite, without an automatic tributary form (CSI KB).
**RFEM 6 (Dlubal FAQ 005592, 005318):** no automatic ASCE/IBC/EN live load reduction ("the program sees generic plates, not floors"); the engineer reduces the load magnitude by hand.

**Pattern loading — EN 1992-1-1:2004 5.1.3 (VERIFIED, BS EN text).** (1)P the relevant cases must give the critical design conditions at all sections; NOTE (NDP): recommended simplified arrangements for buildings: (a) alternate spans carrying γQQk + γGGk + Pm, other spans γGGk + Pm; (b) any two adjacent spans carrying γQQk + γGGk + Pm, all other spans γGGk + Pm. The same γG on loaded and unloaded spans (EN 1990 Table A1.2(B) NOTE 3: permanent actions from one source take one factor). UK NA (Concrete Centre "How to design … Getting started", SECONDARY): load set 1 = alternate or adjacent spans; load set 2 = all spans or alternate spans (usual in the UK); slabs may use all spans loaded only (bays > 30 m², Qk/Gk ≤ 1.25, Qk ≤ 5 kN/m²) with support moments reduced by 20 %.
**ACI 318-19 (text from an unofficial copy of the PDF, numbering checked):** 6.4.1 live load may be applied only to the level considered; 6.3.1.2 far ends of columns built integrally may be assumed fixed; 6.4.2 one-way slabs and beams: (a) maximum positive Mu near midspan with factored L on the span and alternate spans, (b) maximum negative Mu at a support with factored L on adjacent spans only; 6.4.3 two-way slabs: moments at least those of factored L on all panels; 6.4.3.2 L ≤ 0.75D or all panels loaded together: full L on all panels; 6.4.3.3 otherwise (a)/(b) with 75 % of factored L on the panel and alternate panels / adjacent panels.
**Three equal spans, uniform w (StructuralBasics table, re-derived by three-moment equation):** all spans: MB = −0.100wL², span 1 +0.080, span 2 +0.025, reactions 0.40/1.10; spans 1+3: MB = −0.050, span 1 +0.1013 at 0.45L, span 2 −0.050; span 2 only: MB = −0.050, span 2 +0.075; spans 1+2: MB = −0.1167 (7/60), MC = −0.0333, span 1 +0.0735, span 2 +0.0534.
**How the programs do it (workflow only).** ETABS/SAP2000 concrete frame design "pattern live load factor" (default 0.75): an approximate positive span moment from the simply supported live moment, not a load arrangement; pattern loads otherwise by one case per span and a range-add combination (CSI KB). SAFE "auto pattern live": one generated pattern per slab panel, one at a time in a combination. RFEM 6: no pattern generator; Dlubal recommends one load case per span combined by the combination wizard (action type "simultaneously" = any subset, "alternatively" = one at a time).

## Snow extras: overhang, snow guards, domes, hip roofs (read 2026-10-18 for `keystone_loads::snow::edges` and dome roofs)

**EN 1991-1-3:2003 6.3 and 6.4 (VERIFIED: the official EN text, pp. 29–30).**
- 6.3(1): snow overhanging the edge of a roof should be considered; NOTE: the National Annex may specify the conditions of use, recommended for sites above 800 m. 6.3(2): parts of a roof cantilevered beyond the walls take the overhang in addition to the load on that part; it may act at the edge: se = k·s²/γ (Eq. 6.4) per metre, s the most onerous undrifted load case for the roof (5.2), γ = 3 kN/m³ for this calculation, k for the irregular shape of the snow; NOTE: k by the National Annex, recommended k = 3/d but k ≤ d·γ, d the depth of the snow layer in m. With d = s/γ the cap d·γ equals s (in kN/m²), so where it governs se = s³/γ.
- 6.4: snow may slide down a pitched or curved roof; friction taken as zero; Fs = s·b·sin α (Eq. 6.5) per unit length in the direction of the slide, s from the most onerous undrifted load case of the roof area from which snow could slide, b the plan width from the guard to the next guard or the ridge, α the pitch. 5.3.2(2)/5.3.3(2): with snow fences or other obstructions μ is not reduced below 0.8. No NA notes on 6.4 found.
- National Annexes on 6.3: Denmark "not applied, k = 0" (VERIFIED, DK NA 2015); Poland: above 300 m and in zone 4, k and γ unchanged (VERIFIED via the SPECBUD document quoting the NA); Germany: a 2020 MVV TB draft sets k = 0.4 (UNVERIFIED whether in force); Czech (zones V–VIII, γ = 2), Slovenia (> 400 m), Greece (> 800 m): UNVERIFIED vendor summaries; UK, Austria: not found. Hence k is an input (recommended formula by default) and the 800 m NOTE is a trace note, not a refusal.
- Worked examples (SECONDARY, reproduced in `snow_extras.rs`): Politechnika Wrocław "Obciążenie śniegiem – przykłady" Ex. 6 (sk 3.552, 45°, μ 0.4: s 1.421, k 1.421, se 0.956 kN/m) and Ex. 7 (sk 0.7, 30°, Ce 1.2: s 0.672, se 0.101 kN/m); SPECBUD PN-EN 1991-1-3 examples (sk 1.2, 5.7°: s 0.96, se 0.29 kN/m). A snow-guard example (Friedrich Datentechnik, Fs = 2.04 kN/m) takes b along the rafter instead of on plan: not used.

**ASCE 7 domes (VERIFIED: ASCE 7-05 and 7-10 text of 7.6.4, identical; 7-22 keeps "7.6.4 Unbalanced Snow Loads for Dome Roofs" (AMPLIFY contents), body text paywalled).** Unbalanced loads apply to domes and similar rounded structures: the curved-roof loads of 7.6.2 on the downwind 90° sector in plan, decreasing linearly to zero over 22.5° sectors at both edges, none on the remaining 225° upwind. 7.6.2: no unbalanced load when the line from the eaves (or the 70° point) to the crown is under 10° or over 60°; windward side free of snow. Balanced: no separate code rule; O'Rourke's ASCE snow guide (7-05, §6.9): "balanced loads for domes are the same as the corresponding balanced loads for curved roofs" (VERIFIED). No numbered dome example was found (the app's dome tests are hand calculations). The ASCE 7-10 minimum-load clause names "curved roofs where the vertical angle from the eaves to the crown is less than 10°"; whether 7-22 7.3.3 keeps that phrase is UNVERIFIED (the app applies no minimum load to curved or dome roofs, as before).

**EN 1991-1-3 and domes (VERIFIED: full-text search of the EN).** Section 5 covers monopitch, pitched, multi-span, cylindrical (5.3.5) roofs and roofs abutting taller works; Annex B only exceptional drifts; "dome" does not occur. 5.3.1(2) asks for special consideration of other shapes. ISO 4355 not checked. Domes are refused for EN.

**ASCE 7 hip roofs.** 7.6.1 names hip roofs in its title only ("winds from all directions shall be accounted for"); the only worked method found is O'Rourke's ASCE 7-05 snow guide, Design Example 2 (pp. 105–111): the gable unbalanced load across the ridge, and over the hip ends an averaged fetch (W 50–100 ft → 75 ft; wind onto the hip ends W = 155 ft) — an engineering average for the 7-05 drift equation, not a code rule; how the surcharge is laid over the hip-end regions in plan is not specified in what was read, and the 7-22 drift equation differs. Not implemented (left open).

**Software workflow.** RFEM 6 snow load wizard (Dlubal online manual, 2026): rectangular flat, monopitch or duopitch roofs only; check boxes for snow overhang at the eaves and snow guards (Eurocode only); trapezoidal member loads only. No dome support (Dlubal handles ASCE curved roofs by knowledge-base hand workflows). SAP2000/ETABS: automatic load patterns only for quake, wave and wind; snow is a manual area load (VERIFIED, CSI help). Keystone follows RFEM's idea (eave check boxes, guards) and goes further with domes and varying loads on load areas.

## Ribbed, waffle and hollow-block slabs; line supports and line hinges (read 2026-10-18 for `properties/ribbed.rs`, `model/area_edges.rs` and `solver::analysis::area_edges`)

**How the reference programs do it (workflow only; no text, names or icons taken).**
- RFEM 6 (Dlubal online manual, "Surfaces › Thickness › Shape orthotropy", https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000087, VERIFIED): orthotropy types "unidirectional ribbed plate" ("based on the principle of a uniaxially stressed T-beam slab"; inputs slab thickness, rib height, rib spacing, rib width; "RFEM determines the stiffnesses for each direction"; "cracking (state II) is not taken into account"), "bidirectional ribbed plate" (webs crossing orthogonally on a uniform grid, coffers), coupling, trapezoidal sheet, hollow core slab, grillage. Self-weight "determined from parameters" (a notional thickness from both directions), or a fictitious thickness / weight per area given. The orthotropy is defined in the surface's local x/y axes and can be turned by an angle β about +z (the transformed matrix is shown). The formulas are not published on the page.
- RFEM 5 manual 4.13 (orthotropic surfaces, https://www.dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-5/004212): the general 8×8 surface stiffness (bending D11–D33, shear D44–D55, membrane D66–D88, eccentricity coupling terms); generated coefficients (e.g. a ribbed floor) can be edited as a matrix.
- CSI slab sections (ETABS help "Slab Property Data Form", https://docs.csiamerica.com/help-files/etabs/Menus/Define/Section_Properties/Slab_Section/Slab_Property_Data_Form.htm, and API pages cPropAreaSetSlabRibbed / SetSlabWaffle, VERIFIED): ribbed = overall depth, slab thickness, stem width at top and bottom, rib spacing perpendicular to the ribs, ribs parallel to a chosen local axis; waffle = the same with rib spacings along local 1 and 2. SAFE's waffle template builds "a slab property with equivalent stiffness". SECONDARY (eng-tips thread quoting the help): the elements get "an orthotropic stiffness corresponding to the geometric data", and weight and mass exclude lost formwork (blocks must be added by the user). Exact formulas not published.
- RFEM 6 line supports (manual "Line supports", https://dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000047, VERIFIED summary): boundary conditions "of all FE nodes" along a line; per DOF fixed (tick) or a spring constant; axes global X/Y/Z or the line's local x/y/z, turnable by β; predefined "hinged" and "fixed"; nonlinearities per component (not in Keystone: Phase 10).
- RFEM 6 line hinges (Knowledge base 001766, https://www.dlubal.com/en/support-and-learning/support/knowledge-base/001766, and manual 003589, VERIFIED summary): assigned to a line **and** a surface; three translations and the rotation φx about the line, in the hinge's axes (x along the line, y tangent to the surface, z normal); ticked = released, a spring constant makes it elastic; "φx corresponds to a hinge joint"; uses: decoupled or elastically coupled surfaces, slab–wall joints.
- CSI area springs on faces (SAP2000 help "Assign Springs to Area Object Face", https://docs.csiamerica.com/help-files/sap/Menus/Assign/Area/Area_Springs.htm, VERIFIED): springs are distributed "to all of the nodes" of the meshed area by tributary area; CSI has no line-hinge object (edges are released by disconnecting joints and constraints).

**Equivalent plate stiffness (VERIFIED, published formulas).** Ugural, *Stresses in Plates and Shells* (1981), Table 6.1, "plate reinforced by equidistant ribs", after Timoshenko & Woinowsky-Krieger, *Theory of Plates and Shells* (1959) § 86, as reproduced in the Itasca FLAC3D verification "Elastic plate (orthotropic) with uniform lateral load" (https://docs.itascacg.com/itasca910/common/sel/test3d/Shell/Orthotropic/Orthotropic.html): with sheet thickness t, rib depth h below it, rib width w, spacing s:
D_across = E·s·t³ / (12·[s − w + w·(t/(h + t))³]); D_along = E·I/s, I of the T-section of one module about its neutral axis; D_xy (Poisson coupling) = 0; H = 2G′_xy + C/s with G′_xy = G·t³/12 and C = torsional rigidity of one rib (G·J). In Keystone's κ12 = 2∂²w/∂x∂y convention the twisting term is D33 = G·t³/12 + C/(2s). Waffle: one T-section per direction and C/(2s) per rib family (superposition; stated). Rectangle torsion constant J = a·b³·[1/3 − 0.21·(b/a)·(1 − b⁴/12a⁴)] (Roark, Table 10.1; c = 0.241 at a/b = 2.34 as quoted by the Itasca page from Crandall).
Not published by the reference programs, chosen and stated in `properties/ribbed.rs`: membrane E·A/s along the ribs and topping-and-rib in series across, in-plane shear G·hf, no rib eccentricity coupling (reference surface = centroid); transverse shear G·b·h/s along the ribs (the web), 5/6·G·t_series across.

**Code conditions (SECONDARY summaries, to verify against the official texts).**
- EN 1992-1-1 5.3.1(6): ribbed or waffle slabs need not be treated as discrete elements if the flange and transverse ribs have sufficient torsional stiffness: rib spacing ≤ 1500 mm; rib depth below the flange ≤ 4 × its width; flange ≥ max(1/10 of the clear distance between ribs, 50 mm), 40 mm with permanent blocks between the ribs; transverse ribs at clear spacing ≤ 10 × the overall slab depth (dnaop.com mirror of the clause; Scribd course notes and a worked example). (The brief cited 5.3.2.1; the clause is 5.3.1(6).)
- ACI 318-19 joist construction (ideCAD help, structurepoint "Two-Way Joist (Waffle) Slab Design" PDF): ribs ≥ 4 in. (100 mm) wide, overall rib depth ≤ 3.5 × the minimum width, clear spacing ≤ 30 in. (750 mm) (one-way 9.8.1.1–9.8.1.3, two-way 8.8.1); slab over structural fillers ≥ max(clear distance/12, 1.5 in.), otherwise ≥ max(clear/12, 2 in.) (9.8.2.1, 9.8.3.1; 8.8.2.1). Keystone shows these as notes in the section window; it does not refuse sections outside them.

**Hand values used in the tests.** T-section 500 × 70 flange, 120 × 250 web: A = 0.065 m², ȳ = 108.85 mm, I = 5.84081e-4 m⁴. Navier: square plate simply supported, ν = 0.3, w_max = 0.00406·q·a⁴/D (Timoshenko & Woinowsky-Krieger, Table 8). Two-span beam: middle reaction 10qL/8; with a hinge qL; with a rotational spring k per length at the joint, M = (k·qL³/12D)/(1 + 2kL/3D) (slope-deflection, derived), so k = 1.5D/L gives M = qL²/16 and the middle reaction 9qL/8. Simply supported plate strip ω₁ = (π/L)²·√(D/ρt).

## User coordinate systems for loads, inclined and spherical grids (read 2026-10-18 for batch 9: `model/coord_system.rs`, loads in a user system, grid orientation)

**RFEM 6 coordinate systems (VERIFIED: online manual "Coordinate Systems", dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000124; API reference of the coordinate system object, apidocs.dlubal.com/source/rst_objects/rfem/guide_objects/coordinate_system.html).**
- A user-defined coordinate system is its own object (number, name, comment), independent of the axis systems of lines, members and surfaces; the default is "Global XYZ". Its axes are called U, V, W.
- Types: offset XYZ (origin moved, no rotation); 3 points (origin, a point on +U, a point in the +UW plane; not in a line); 2 points and an angle (origin, point on +U, rotation α of the UW plane); point and 3 angles (origin and three rotations about the global axes, α1, α2, α3, applied in one of six sequences XYZ, XZY, YXZ, YZX, ZXY, ZYX). The manual does not state whether the rotations are about fixed or turned axes.
- The active system is chosen from a list in the CAD toolbar; its UV, VW and UW planes become work planes.
- Member loads (manual 000269): the "Coordinate system" list offers the member's local axes, the principal axes, the global axes or a user-defined system (or a new one); the load directions offered follow the chosen system (U, V, W for a user system), on the true or the projected length.
- Nodal loads (search excerpt of manual 000267, already in the constraints section above): components in the global or a user-defined system, or a specific direction.
- Free loads (manuals 000277–000281, search excerpts): a free load that does not refer to global XYZ can use a user-defined coordinate system; the load is projected from its plane (XY, YZ or XZ of the system) along the plane's normal; the directions offered depend on the system (local x, y, z of the surface, global X, Y, Z or user U, V, W). The rectangle turns about the axis normal to the plane.

**RFEM grids (VERIFIED: RFEM 6 manual "Building Grids", dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000221; RFEM 5 manual "Line Grids" 004398).**
- A building grid refers to a user-defined coordinate system (U and V give its base plane, W is normal to it); its origin is a node or a point.
- "Specific grid" types: Cartesian; **inclined** — the orthogonal grid turned by angles about the X, Y and Z axes (RFEM 6: "Rotated via 3 angles" αX', αY', αZ'; other orientation options: directed to a node, parallel to two nodes, parallel to a line's or member's axes; RFEM 5: a "sequence" of the turned axes X', Y', Z' and the angles "rotated about" X, Y, Z); **cylindrical** — points turned about the Z axis; **spherical** — points turned about two axes (rotation angles and distances; the manual gives no further detail, and no page describing the spherical inputs exactly was found).
- Grid line coordinates "4*5,000"; labels at the start and end; line extensions per axis; lock against moving; show points, lines, labels, dimensions; snapping to grid points ("Building Grid" snap).

**SAP2000 (VERIFIED: CSI help "Coord System Location and Orientation Form", docs.csiamerica.com/help-files/sap/Menus/Define/Coordinate_Grid_System/Coord_System_Location_and_Orientation_Form.htm; "Frame Distributed Loads" form, …/sap/Menus/Assign/Fame_Loads/Frame_Loads_Distributed.htm; ETABS 2016 API cFrameObj.SetLoadDistributed, …/etabs-api-2016/html/9a3832e7-d1eb-a2b6-5f28-679cd0f1cfc2.htm).**
- Coordinate systems and grids are one object (Define › Coordinate Systems/Grids). Location: origin X, Y, Z in global coordinates. Orientation 2-D: one rotation about Z (counter-clockwise from global X). Orientation 3-D: three rotations applied in order — about the new system's Z (initially global Z), then about the resulting Y (parallel to the global XY plane), then about the resulting X. "Any orientation can be described by these three angles in this order." The sign of the 3-D rotations is not stated on the page.
- Loads: frame (and area) loads take a coordinate system, "Local" or the name of a defined system; directions X, Y, Z and projected X, Y, Z refer to that system; local 1, 2, 3 only with Local; Gravity and projected Gravity only with Global, and gravity is always −Z global ("The positive gravity direction is in the negative Global Z direction"). Joint forces (help Assign › Joint Loads › Forces; PointObj.SetLoadForce): values in the global system, a user-defined system or the joint local system.

**Decisions for Keystone.**
- Named coordinate systems are their own objects (RFEM), kept with the grid systems (`GridSystem::coordinate_systems`): name, origin, three angles applied as in SAP2000's 3-D orientation (about Z, then the turned Y′, then the turned X″), each positive by the right-hand rule about its axis (stated here because neither source fixes the sign). Every grid system is also a load coordinate system (SAP2000), with its own origin and orientation.
- A load stores the system by name (`system`, not written when global); renaming a system renames it in the loads, and a system that loads use cannot be deleted (the window says how many loads use it). Directions X, Y, Z (and projected X, Y, Z) are the system's axes; gravity stays global −Z (SAP2000) and the local directions stay the object's; joint load values are components along the system's axes. Free loads lie in the system's XY, YZ or XZ plane, are projected along its third axis and act along its axes (RFEM).
- Points and levels of linear and hydrostatic area loads stay global (a fluid level is a global elevation); only directions follow the system.

## Earth and water pressure on walls (read 2026-10-18 for `keystone_loads::earth`)

**EN 1997-1:2004 (Eurocode 7), Section 9 Retaining structures.** The section headings 9.5 "Determination of earth pressures", 9.5.3 "Limiting values of earth pressure" and 9.6 "Water pressures" are VERIFIED (JRC workshop slides, Simpson, "EN 1997 — retaining structures", eurocodes.jrc.ec.europa.eu, 2008, slides 26–41). The formulas below are from the EN 1997-1:2004 text as commonly quoted; no free official copy was readable online this session, so they are marked TO RECHECK against the purchased standard:
- 9.5.2(3) Eq. (9.1): for horizontal ground K0 = (1 − sin φ′)·√OCR; the formula should not be used for very high OCR. With OCR = 1 it is Jaky's K0 = 1 − sin φ′ (φ′ = 30° → 0.5).
- 9.5.2(4) Eq. (9.2): ground sloping upwards from the wall at β ≤ φ′: the horizontal component K0;β = K0·(1 + sin β).
- 9.5.3 and Annex C give charts (C.1, with δ/φ′ = 0, 2/3, 1) and a numerical procedure (C.2) for the active and passive limit values. VERIFIED from the JRC slides: Annex C is based on Caquot and Kérisel; C.2 "also provides Ka", is programmable and gives the same values as Lancellotta (2002), "Analytical solution of passive earth pressure", Géotechnique 52(8) 617–619; it covers adverse wall friction; it is slightly more conservative than Caquot–Kérisel when φ and δ/φ are large. Not implemented (Coulomb is close for the active case; passive pressure is a user coefficient).
- In the JRC worked examples (slides 81–82, embedded wall with 10 kPa surcharge; cantilever wall with 15 kPa) the surcharge is stated to be a **variable** action and is assumed to reach the wall; groundwater levels are part of the design situation.

**Rankine and Coulomb (textbook, VERIFIED by hand and against a published table).**
- Rankine, smooth vertical wall, level ground: Ka = (1 − sin φ′)/(1 + sin φ′) = tan²(45° − φ′/2); φ′ = 30° → 1/3 (Wikipedia "Lateral earth pressure"; any soil mechanics text).
- Coulomb, vertical wall back, wall friction δ, ground rising at β: Ka = cos²φ′ / (cos δ·[1 + √(sin(φ′ + δ)·sin(φ′ − β)/(cos δ·cos β))]²); the thrust acts at δ to the normal, so the pressure normal to the wall is Ka·cos δ. With δ = β = 0 it equals Rankine. φ′ = 30°, δ = 20° (2φ′/3), β = 0: cos²30° = 0.75, sin 50°·sin 30°/cos 20° = 0.4076, √ = 0.6384, Ka = 0.75/(0.9397 × 1.6384²) = 0.2973. Published table (VERIFIED): PDHonline course C155 "Earth Pressure and Retaining Wall", Table 2 "Coulomb Active Pressure Coefficient" (vertical wall, horizontal backfill), φ = 30°: 0.3333, 0.3189, 0.3085, 0.3014, 0.2973 for δ = 0, 5, 10, 15, 20°; the same course gives δ = φ/2 … 2φ/3, 2φ/3 commonly used. Ka·cos δ = 0.2794.

**ASCE 7-22 and ACI 350 (NOT READ: paywalled).**
- ASCE 7-22 3.2 (lateral soil loads, Table 3.2-1 design lateral soil loads by soil type): values NOT CONFIRMED and not built in. The IBC carries the same kind of table (Table 1610.1, as adopted in 780 CMR, Massachusetts): e.g. well-graded clean gravels GW 30 psf/ft active, 60 psf/ft at rest — users can enter such values as K·γ (a given K with the soil's γ).
- ASCE 7-22 Chapter 2: the definition of H was widened to "lateral earth pressure (including lateral earth pressure from fixed or moving surcharge loads), ground water pressure, or pressure of bulk materials" (quoted in an Eng-Tips thread); water in soil is H (ASCE Standards Exchange answer by R. Hamburger). The H and F load factors of 7-22 2.3/2.4 are NOT CONFIRMED here, so the generator does not apply them: the patterns get a user-chosen action category and the window warns US projects to check the H factors of their combinations.
- ACI 350 (environmental concrete structures, tanks): its load factors and environmental durability factor are NOT READ and not applied.

**How the reference programs apply soil and water pressure (workflow only).**
- SAP2000: joint patterns with values A·x + B·y + C·z + D per joint, then Assign › Area Loads › Surface Pressure "By Joint Pattern" with a multiplier; the pressure acts normal to the face, positive towards the inside of the object, interpolated from the joint values (CSI help: "Form: Pattern Data", "Area Surface Pressure Load"; verification Problem F: joint pattern HYDRO with C = −1, D = 15 on a 15 ft wall, multiplier 0.0624 kip/ft³). Soil pressure with a water table or a surcharge needs several patterns by hand. ETABS: the same joint-pattern mechanism for shell loads — NOT CONFIRMED separately.
- RFEM 6: no dedicated earth-pressure wizard found. Free rectangular loads have a "varying in Z" distribution with a table of values over Z (and "varying in Z and along the perimeter"), assigned to the surfaces they hit, in local, global or user axes (online manual 000279); Dlubal FAQ 004973 asks how to apply a load varying linearly in Z (earth pressure) on a rotated surface. RFEM 5 had free variable loads over depth and perimeter.

**Decisions in Keystone.**
- A wall-set generator (Define › Earth and water pressure…) instead of joint patterns: soil, surcharge and water per set of walls; the user picks the side the soil or fluid is on (outside / inside the set's walls, or the +3 / −3 side).
- Soil and surcharge pressures are written as a new area load kind, a profile in Z (piecewise linear, steps allowed), one load per wall, along local 3 with the sign that points away from the soil; water reuses the hydrostatic area load. The analysis takes the profile at the mesh nodes (one-sided at a step, so a step on a mesh line is exact); kinks and steps inside an element are interpolated.
- One pattern per kind with its own action category (defaults: soil and groundwater permanent G, surcharge live/variable as in the JRC examples, tank fluid permanent — the user can change each).
- Not applied: the tangential (wall friction) part of the Coulomb thrust, cohesion, compaction pressures, seismic earth pressure (Mononobe–Okabe / EN 1998-5 Annex E), passive pressure by a formula, layered soils.
