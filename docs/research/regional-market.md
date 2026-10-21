# How structural engineers work in the Middle East, and what Keystone must do to win there

_Research date: 2026-10-21. Scope: Saudi Arabia, Egypt, Iraq (incl. Kurdistan), UAE (Dubai, Abu Dhabi), Jordan, Kuwait, Qatar and the wider Gulf. Written for the Keystone owner and lead. Read-only research; nothing in the repo was changed._

## 0. How to read this report

- **No market survey exists.** I found no published survey of structural software use in any of these countries (none by the Saudi Council of Engineers, the Egyptian Engineers Syndicate, Gulf municipalities or vendors). Every statement about "which program dominates" comes from indirect signals: job ads, freelancer profiles, university course pages, consultant manuals, training offers, regulator documents and research papers. That is honest evidence, but it is not market share.
- **Evidence labels** used below:
  - **[PRIMARY]**: an official or regulator document I read (or the vendor's own page).
  - **[SECONDARY]**: a law firm, news outlet, academic paper or reputable summary.
  - **[ANECDOTAL]**: freelancer profiles, LinkedIn posts, course listings, user uploads (Scribd).
  - **[INFERENCE]**: my reasoning from the above; treat as a hypothesis to test with the tester.
- **Limits of this pass.** The web search tool handled Arabic poorly (Arabic queries mostly returned freelancer marketplaces such as Mostaql and Khamsat). Facebook groups, YouTube channel pages, Telegram channels and Udemy course pages were blocked (403) or not indexed. The repo's own research (`engineer-feedback.md`, `future-research.md`, `verified-facts.md`) already covers SBC/ECP access and editions; I build on it and do not repeat the SBC price table.
- **Code text.** No clause text is reproduced. Where a numeric value from a code appears, it comes from a secondary source and is marked so; per decision 0006 any value must be re-taken from the official document before it enters Keystone.

---

## 1. Which programs dominate, for what, and why

### 1.1 The CSI chain is the default everywhere

Every indirect signal points the same way: **ETABS for buildings, SAFE for slabs and foundations, SAP2000 for "anything else" and teaching**, with a column tool (CSI Col or spColumn) and Excel around them.

- Freelance marketplaces in Arabic (Mostaql, Khamsat) list ETABS, SAFE and SAP2000 together in almost every structural profile, usually with AutoCAD, Revit, CSI Col, Prokon and Excel. Engineers there are mostly Egyptian, Saudi-based, Sudanese and Syrian [ANECDOTAL; mostaql.com ETABS skill page, Khamsat listings].
- Saudi project portfolios describe "ETABS for the superstructure, SAFE for slabs and raft", checked to SBC 301/303/304-2024 [ANECDOTAL; LinkedIn portfolio of a Khobar villa designer].
- An Egyptian engineer's 2025-2026 post describes New Suez City commercial buildings designed with ETABS and SAFE to "ECP 2025" [ANECDOTAL].
- Job ads in Egypt for Saudi work list SBC 304 with ETABS, SAFE, SAP2000 and STAAD [ANECDOTAL; founditgulf job ad, already in repo research].
- A structural engineer in Qatar says his office mainly uses SAP2000 and SAFE, with some ETABS [ANECDOTAL; Eng-Tips 2023].
- In Dubai, CSI held tall-building seminars together with Dubai Municipality (2006), and its then exclusive regional distributor was Compusoft International; a large UK consultant's Dubai office kept ETABS templates built around local authority requirements [SECONDARY/ANECDOTAL; Albawaba 2006; Atkins Dubai ETABS manual on Scribd]. An Iraqi university lecture points out that Dubai supertalls (Princess Tower, Elite Residence) were designed in ETABS [ANECDOTAL].
- **Why CSI wins:** it is what universities teach (see 1.3), what Arabic tutorials cover, what reviewers and inspection firms expect to see printed in a calculation note, and what employers ask for in job ads. That is network effect plus training cost, not technical superiority. [INFERENCE]

### 1.2 The other tools and their niches

| Tool | Where it shows up | Niche |
|---|---|---|
| **SAFE** | Saudi, Egypt, Gulf, Iraq | Slabs (solid, flat, ribbed/hollow-block), rafts, footings, punching; usually fed by an ETABS floor export |
| **SAP2000** | Egypt (teaching, research), Iraq (research), Qatar | Frames, special structures, tanks, domes; the "first program" students learn |
| **CSI Col / spColumn** | Egypt, Saudi freelancers | Column interaction diagrams. CSI Col's listed codes are ACI, BS 8110, CSA, EC2 and IS 456; **no ECP** [ANECDOTAL; product listings]. Egyptian engineers use Excel or the ESEC web app for ECP columns |
| **Excel sheets** | Everywhere, strongest in Egypt | ECP 203 and ECP 201 checks, footings, slab tables, seismic base shear. A thesis built and applied a full set of ECP sheets to a real mid-rise building [SECONDARY] |
| **Prokon** | Gulf (BS heritage), Jordan, freelancers | Element design (beams, columns, retaining walls, connections). Training centres in Dubai still sell Prokon courses [ANECDOTAL; Edoxi]. Users call its UI dated [ANECDOTAL; G2] |
| **STAAD.Pro** | Gulf consultancies with Indian staff, industrial/steel, Jordan list | Steel and industrial structures; starts at about US$3,995 [PRIMARY; Bentley page] |
| **Robot (Autodesk)** | Jordan list, some freelancers | Comes bundled with Autodesk collections; an Autodesk support article says SBC 301 is not supported [already in repo: verified-facts.md] |
| **Tekla + MBS** | PEB / steel warehouse manufacturers | Metal Building Software designs pre-engineered frames; Trimble linked it to Tekla in 2020 for detailing [PRIMARY; Tekla]. Zamil Steel built its own in-house PEB design software [SECONDARY] |
| **RAM Concept / ADAPT / SAFE PT** | Dubai and Doha towers | Post-tensioned flat plates; Bentley case studies in Doha [SECONDARY/vendor] |
| **Revit + AutoCAD** | Everywhere | Drawings. Structural drawings are still mostly drafted by hand in AutoCAD from the analysis output [ANECDOTAL; course syllabi, freelance offers delivering PDF and DWG] |
| **ProtaStructure** | Pushing into the Gulf (Bahrain business forum 2019) | Integrated RC design and drawings; no evidence of SBC or ECP support found [SECONDARY] |
| **SCADA Pro (Greece)** | Saudi manual (May 2025) implements SBC 301 seismic and wind [already in repo: verified-facts.md] | The only general program I have seen claim SBC 301 loads |
| **CYPE** | Egypt steel | Implements the Egyptian steel ASD code (ECS-ASD 2001) in its steel tools [PRIMARY; CYPE codes page] |
| **ESEC (Egyptian web app)** | Egypt | Imports ETABS models and checks beams, columns, footings to ECP 203 (plus ACI and BS 8110), with several ways to compute column demand/capacity [ANECDOTAL; findglocal listing]. Proof that Egyptian engineers build tools to plug CSI's ECP gap |
| **CBAEL (Algeria)** | Maghreb | Algerian/French codes; says Saudi and US codes are being added [ANECDOTAL] |

**Key verified gap:** CSI's own design-code page lists Chinese, Hong Kong, Italian, Mexican, Russian, Singapore, Turkish (TS 500), Eurocode, BS, AS, CSA and US codes, and **no Saudi, Egyptian, Iraqi or Gulf code** [PRIMARY; csiamerica.com/products/design-codes, fetched 2026-10-21]. Dlubal also showed no SBC or ECP support [SECONDARY]. So no major program offers native SBC 304 or ECP 203 design today.

### 1.3 What universities teach

- Najah National University (Palestine) has a compulsory course on SAP2000, ETABS and SAFE [PRIMARY; course page].
- An Egyptian private university's "Computer Applications in Civil Engineering" course uses SAP2000 and Plaxis [PRIMARY; nu.edu.eg].
- Erbil Polytechnic University (Kurdistan, Iraq) teaches an ETABS course on RC design and seismic analysis [PRIMARY; course book].
- Al-Mustansiriyah University (Baghdad) has ETABS lecture notes [PRIMARY; lecture PDF].
- Al Ain University (UAE) runs SAP2000 workshops for students [PRIMARY].
- Iraqi research papers use SAP2000 for seismic and pushover studies of Baghdad and Basra buildings [SECONDARY].
- Saudi SBC training is run by the code body with ACI and the Saudi Council of Engineers (a 2024 SBC 304 course) [SECONDARY; amlak.net.sa].

**Pattern:** students learn SAP2000 first, ETABS and SAFE in final-year projects or private courses, and arrive at offices already fluent in CSI. [INFERENCE from the above]

---

## 2. Typical structures and structural systems

| System | Where | Evidence and notes |
|---|---|---|
| **RC frame, solid slabs on beams** | Egypt (the classic 5–12 storey residential block), Iraq, Jordan | Teaching examples and calc notes; Jordan's calc-note form lists solid one-way and two-way slabs first [PRIMARY; JEA 2021] |
| **Flat slabs / flat plates** | Across the region; Riyadh residential; Egypt mid-rise | A Cairo University study notes flat slabs are in wide use across the Middle East and that they need walls or deep beams to control drift [SECONDARY; 14WCEE paper]. A Riyadh housing project uses flat slabs on rafts [SECONDARY] |
| **Hollow-block ribbed slabs ("hordi", hourdi)** | Saudi villas, Jordan, Egypt, Sudan, Gulf | A Khobar villa used hollow-block, solid and flat slabs, checked in SAFE to SBC 2024 [ANECDOTAL]. An Egypt-based job ad for Saudi work names "Hordy" ribbed slabs [ANECDOTAL]. A Sudanese thesis found hollow-block slabs cheaper and suited to hot climates [SECONDARY]. A 1998 thesis studied how Eastern Province firms design ribbed slabs [SECONDARY]. Jordan's form has one-way and two-way ribbed slabs and rib width as fields [PRIMARY] |
| **Shear walls and cores** | Mid- and high-rise everywhere | Jordan's form has a full shear wall section (in-plane and out-of-plane moments, boundary reinforcement) [PRIMARY]. Iraqi Kurdistan towers (E1 Tower, 48 storeys) use bearing-wall systems [SECONDARY] |
| **Post-tensioned flat plates with cores and outriggers** | Dubai, Doha towers | BG&E's Dubai residential tower uses PT flat plates with core walls and outriggers [PRIMARY; BG&E case study] |
| **Raft foundations and piled rafts** | Saudi Eastern Province (sabkha), Gulf coast, towers | Sabkha is very loose with severe collapse potential; piles or piled rafts are the logical answer in Al-Hasa [SECONDARY; KFUPM, Portsmouth thesis, CSCE paper] |
| **Isolated and combined footings with tie beams** | Villas and low-rise everywhere | Jordan's form has dedicated footing and tie-beam ("zanaanir") tables, including allowable bearing pressure and subgrade modulus [PRIMARY] |
| **Steel warehouses / PEB** | Saudi (Zamil Steel, 75,000+ buildings), Gulf, Egypt industrial zones | Mostly designed by the PEB manufacturer's own software, not by consultants [SECONDARY] |
| **Villas, water tanks, swimming pools** | Saudi and Gulf freelance market | Freelancers sell villa, tank and pool design packages [ANECDOTAL] |
| **Mosques with domes and minarets** | Everywhere | An Arabic ETABS/SAFE course includes a mosque with a dome and minaret as a worked project [ANECDOTAL; Udemy listing] |

---

## 3. Codes in use, seismic and wind, and what authorities require

### 3.1 Country by country

**Saudi Arabia**
- **SBC 2024 is mandatory for permits since 30 June 2025**, after a 180-day transition; 2018 still applies to projects past key approvals [SECONDARY; Arab Steel, SIMA, Chambers 2026]. The 2024 set added a steel seismic code, a repair/rehabilitation code and a GFRP-bar concrete code [SECONDARY].
- The code body became the **Saudi Building Code Center** (Council of Ministers decision 656, March 2025), under the Ministry of Municipalities and Housing [SECONDARY; Chambers].
- SBC 301 seismic provisions date from 2007 and follow IBC/ASCE 7; the 2018 set was reported as based on ASCE 7-10 [SECONDARY; OpenQuake summary, RWDI]. SBC 304 is ACI 318 with Saudi changes for hot climate, sulfates, chlorides and sabkha [SECONDARY; repo research].
- Seismic hazard is concentrated along the Red Sea and Gulf of Aqaba: Haql (1995 M7.3 event), Tabuk, Jazan; studies of Haql buildings found existing designs inadequate [SECONDARY; KAU paper]. Most of the interior is low hazard.
- Wind: SBC 301-2007 gave 3-second gust speeds per city (about 152–190 km/h, highest in the north), adopted from Saudi Aramco data [SECONDARY; Scribd copy of the map, values not verified].
- Engineers currently write their own ETABS add-ons to fill in SBC city parameters [already in repo research].

**Egypt**
- Law 119 of 2008 (amended 2015, 2021, 2024) and Ministerial Decree 144 of 2009 govern permits; only Syndicate-registered engineers stamp plans; a soil report is needed for larger buildings [SECONDARY; government real-estate blog, Andersen translation].
- **ECP 203** (concrete): 6th update 2025, 7th in preparation [already in repo: verified-facts.md]. Engineers cite 2018, 2020 and "2025" editions interchangeably [ANECDOTAL].
- **ECP 201** (loads, seismic): the 2011/2012 edition divides Egypt into zones 1–5 (5 split into 5a and 5b) with design PGA from about 0.10 g to 0.30 g, Eurocode-8-style spectra; the highest hazard is the Gulf of Aqaba [SECONDARY; Sawires et al.]. A design report following ECP 2012 used a 33 m/s 3-second gust wind speed [ANECDOTAL]. Factored gravity combination 1.4D + 1.6L is taught from ECP 201 [ANECDOTAL; lecture slides].
- **ECP 205** (steel): ASD 2001 and LRFD 2007 confirmed; a final draft of a new steel code merging methods and adding seismic provisions was discussed in September 2026 [repo verified-facts.md].
- **ECP is not ACI or BS.** A practitioner warns that picking BS 8110 in ETABS does not give ECP-compliant results (different ultimate concrete strain, 0.0030 vs 0.0035, and different steel partial factor) [ANECDOTAL; Scribd; values to be verified from HBRC text]. Egyptian research shows ECP's two biaxial-column approaches have drawbacks for general sections [SECONDARY; Ain Shams], and that ECP's simplified punching rule is unconservative for edge columns with large eccentricity [SECONDARY; Alexandria].

**UAE**
- **Dubai, Administrative Resolution 37 of 2021** [PRIMARY; Dubai Legislation Portal, fetched]:
  - Art. 53: only a licensed, Dubai-accredited structural engineer may design; contractors and engineers **must use approved, licensed software**.
  - Art. 54: wind to ASCE 7-05, 7-10, 7-16, the Eurocode or another approved code, with Dubai's own speed tables and edition-dependent load factors; minimum wind load 1 kN/m²; **wind tunnel tests for regular buildings above 120 m and for any irregular building**; seismic to ASCE 7 with Dubai ground parameters (760 m/s reference shear wave velocity); concrete to the latest American, European or British standards; masonry to BS 5628.
  - Art. 55: crack widths to ACI 224R or EC2; modulus of elasticity values shown on drawings; drawings must show all loads; tendon elongations on a separate sheet; structural maintenance reports every five years.
  - Art. 57: geotechnical software must be licensed too, and liquefaction analysis needs proof of a valid licence.
- Dubai Building Code (2021) is prescriptive for common building types and optimised wind and seismic loads with Dubai data [SECONDARY; Arup].
- Both BS 8110 and ACI 318 have been used by UAE municipalities since the 1980s–90s; a BUiD thesis comparing them on a G+40 ETABS model favoured BS 8110 for UAE practice [SECONDARY].
- Abu Dhabi uses ADIBC (IBC family); a project report lists ADIBC 2013 with IBC 2009, ACI 318M-08, ASCE 7-05 and AISC 360-05 [ANECDOTAL; Scribd].

**Iraq (federal and Kurdistan)**
- Seismic: **Iraqi Seismic Code 2014 (Iraqi Building Code 303)** replaced the 1997 code; under ISC 2014 all of Kurdistan falls in seismic risk class D [SECONDARY; Tishk University journal]. (The brief's "ISC 2017" label is not confirmed.)
- Concrete: Iraqi Code 1/1987 (cube strength, limit state, close to BS) exists, but a 2014 paper says engineers mostly rely on ACI and British codes; a beam comparison found the Iraqi code needs about 30% more tension steel than ACI [SECONDARY; SCIRP].
- Kurdistan: a 2023 review says many international firms designed with many different codes over 20 years and the government has little control [SECONDARY; Koya University].
- Iraqi universities lecture in kg/m² units [ANECDOTAL; Diyala lecture with 300 kg/m² live load].

**Jordan** (the best documented submission format found)
- Seismic code in force since 1993, updated 2009, close to UBC 97; a newer map with 35 zones was approved [SECONDARY; Jordan News, IISEE].
- **The Jordan Engineers Association's Technical Instructions 2021** [PRIMARY; read in Arabic]:
  - Seismic design checking became mandatory from March 1997.
  - Minimum structural drawing requirements since 1995; a **calculation note (fixed form) is required for projects over 1,000 m²** since 2000, except PT slabs.
  - The form asks for: concrete grades and Ec per element type; rebar grades; dead loads per m²; live loads per floor; wind (yes/no, speed); seismic inputs (zone, factors from the soil report); snow; temperature; earth and liquid pressure; slab type (one-way/two-way solid, one-way/two-way ribbed, flat, steel deck) and analysis method (tables, computer, hand); beam table (drop or hidden beams, top/bottom/compression/side bars, stirrups, torsion, deflection); column table (biaxial or uniaxial, short or slender, braced or unbraced, added moment for slender columns); shear wall table; footing table (allowable bearing, subgrade modulus, depth, type: isolated, strip, wall, raft, piles; punching and one-way shear); tie beam table.
  - **Seismic note**: for buildings under 7 storeys, equivalent static method inputs, moment/shear/axial diagrams, design of all elements including footings, and a drift check; **above 7 storeys a model in an accepted international program is required, naming SAP, ETABS, STAAD, PROKON, ROBOT and STA4CAD as examples**.
  - Drawings: slab plans at 1:100 minimum (rib directions, solid zones, levels), beam longitudinal sections and 1:20 cross sections with bar curtailment and stirrup layout, beam schedules, column and footing details, stair details, and a dedicated **seismic detailing sheet** for beams, columns, joints and walls.

**Kuwait**: no national seismic code as of 2023; designers use foreign codes by judgement; the Kuwait Society of Engineers asked the ASCE Kuwait chapter to start seismic guidelines [SECONDARY; ASCE Collaborate post by a Kuwait University professor]. Practice examples use UBC 97, ACI 318 and ASCE 7 with ETABS and SAFE [ANECDOTAL; Balamand thesis].

**Qatar**: QCS 2014 introduced seismic loads for the first time (reported as ASCE 7-05 based); a Qatar University study found seismic often governs over wind for existing low/mid-rise RC buildings [SECONDARY].

**GCC-wide**: a Gulf Building Code based mainly on the SBC was approved in September 2022 as a guideline for three years [SECONDARY; Al Riyadh, SASO]. In 2017 the GCC Standardization Organization licensed ACI 318/301/530 content for it [SECONDARY; Agg-Net]. So SBC work also serves the wider Gulf over time. [INFERENCE]

### 3.2 What authorities and reviewers check

- **Saudi Arabia (Balady):** the licensed design office submits on Balady; the file goes to an insurance company, which assigns a **technical inspection company**; the inspector checks SBC compliance and returns comments to the design office; then the municipality approves [SECONDARY; Balady service page snippet, consultancy blog]. **Inherent Defects Insurance (IDI) is mandatory for qualifying non-government projects since May 2020** and is a permit prerequisite; it covers design defects [PRIMARY/SECONDARY; Insurance Authority, HFW]. Inspection firms (Bureau Veritas, SGS since June 2026, Apave) employ **structural design reviewers** who write design review reports [PRIMARY; job ads, SGS news]. This means a third-party engineer reads every Saudi calculation package. [INFERENCE: reports that are easy to review, with clause references and clear inputs, have real value in Saudi Arabia.]
- **Typical review checks** seen in calc notes and review decks: modal mass participation above 90% in both directions, storey drift vs limits, torsional irregularity, number of modes, periods, deflection [ANECDOTAL; Dammam 50-storey tower project, sample calc notes].
- **Dubai:** licensed software (Art. 53), loads on drawings, wind tunnel for tall or irregular buildings (Art. 54–55) [PRIMARY].
- **Jordan:** the fixed calc-note form and seismic note described above [PRIMARY].
- **Egypt:** Syndicate stamp; structural calc requirements were not found in public sources [SECONDARY gap].

---

## 4. The workflow chain and where time is lost

### 4.1 The typical chain [INFERENCE assembled from ANECDOTAL and SECONDARY sources]

1. Architect's DWG → engineer sets grids and column positions (often re-traced by hand).
2. **ETABS** model: floors, walls, slabs as membranes or shells, loads.
3. Loads and combinations **entered by hand for SBC or ECP** (ETABS has no SBC/ECP generator); seismic either as user coefficients or a user spectrum typed from the code; SBC city parameters via self-written add-ons.
4. Analysis and design, with **ACI 318 as a stand-in** for SBC 304, or ACI/BS as a stand-in for ECP 203 (the BS 8110 trap above).
5. **Export each floor and the foundation to SAFE** for slab, punching and raft design.
6. Columns re-checked in **CSI Col / spColumn / Excel** (ECP biaxial, slenderness).
7. Footings, tie beams, stairs, tanks in **Excel** or Prokon.
8. **AutoCAD** drawings by a draughtsman from printouts; schedules typed by hand; BBS in Excel or Revit.
9. **Calculation note** assembled in Word with ETABS/SAFE screenshots and tables.
10. Submission (Balady / municipality / Syndicate); **review comments → back to step 2**.

### 4.2 Pain points

| Pain | Evidence |
|---|---|
| ETABS→SAFE export loses or doubles things: transfer loads from upper floors missing, property modifiers not carried over, restraints at floors blocking export, drop-panel loads added twice; walls become deep beams above the slab | [PRIMARY; CSI's own "Import ETABS into SAFE" FAQ] and [ANECDOTAL; several Eng-Tips threads] |
| No native SBC/ECP: combinations, spectra and design rules entered or checked by hand; risk of BS/ACI being used as a silent substitute | [PRIMARY; CSI code list] [ANECDOTAL; BS 8110 warning, ESEC, Excel sheets] |
| Three to five models/tools per building (ETABS, SAFE, CSI Col, Excel, AutoCAD) kept in sync by hand after every review comment | [INFERENCE from 4.1] |
| Drawings and schedules are manual and slow; CSI sells CSiXCAD (a separate licence) and CSI Detailing to bridge this | [PRIMARY; CSiXCAD page] [ANECDOTAL; courses on "reinforcement detailing from ETABS output"] |
| Ribbed/hollow-block slabs in SAFE need equivalent modelling (ribs as beams or equivalent thickness), then rib design by hand | [ANECDOTAL; SAFE tutorials, MSA paper modelling ribs as equivalent solid] |
| Calc notes assembled by hand, re-done after every comment cycle | [INFERENCE; Saudi inspection loop] |
| Licence cost vs local income (section 6) | [SECONDARY] |

---

## 5. Language and units

### 5.1 Arabic

- **Software and calc notes are in English** in practice: all observed calc notes, ETABS manuals and job ads are English; Saudi SBC's free Arabic edition is a partial translation, and the binding Code Requirements for design are English [repo verified-facts.md].
- **Teaching, marketing and community are in Arabic**: Arabic Udemy courses (one Arabic ETABS+SAFE 15-storey course has about 8,000 students), Arabic YouTube channels (e.g. "Fantastic Engineers" with Arabic SAFE and ETABS series), Telegram channels (an "Iraqi Engineering Encyclopedia" channel selling courses), Mostaql/Khamsat services written in Arabic [ANECDOTAL].
- **Regulator documents are often Arabic**: Jordan's JEA calc-note form is in Arabic [PRIMARY]; Balady is Arabic-first.
- **Saudi policy is tightening**: foreign companies must use Arabic with government bodies (Council of Ministers Resolution 266); government contracts must be in or translated into Arabic and the Arabic text prevails; a **National Arabic Language Policy was published in March 2026** encouraging Arabic in business documents and digital platforms [SECONDARY; CMS, Mondaq].
- No structural program I found offers an Arabic UI (CYPE added Japanese and Romanian, not Arabic) [SECONDARY].
- **Conclusion [INFERENCE]:** an Arabic UI is a nice-to-have that few competitors offer, but engineers are trained on English UIs and code terms are English. **Bilingual (Arabic/English) report output, starting with cover page, project data, load summary and conclusions, is the more valuable first step**, especially for Saudi government work and Jordan-style forms. Right-to-left must work in the report engine (mixed Arabic text with left-to-right numbers, units and clause numbers). Keep the decision to validate with the tester (roadmap U13).

### 5.2 Units

- **Egypt:** older practice and teaching use kgf/cm² for stresses (fcu 250 kg/cm² ≈ 25 N/mm²) and t/m² for loads; ETABS tutorials in Egyptian style select "Ton-m" units; newer ECP editions use N/mm² [ANECDOTAL/SECONDARY].
- **Iraq:** kg/m² loads in university lectures [ANECDOTAL].
- **Saudi, Gulf, Jordan:** SI (kN, kN/m², N/mm²); Jordan's form is in N/mm² and kN/m² [PRIMARY].
- **Conclusion:** offer tonne-force and kgf unit systems (t, t·m, t/m², kgf/cm²) alongside kN/MPa, and allow mixed sets (loads in t/m², stresses in kgf/cm² or MPa). This is cheap and visible. [INFERENCE]

---

## 6. Pricing, piracy, licensing and training

### 6.1 Income and price sensitivity

- Egyptian structural engineers earn roughly EGP 9,500–46,000 per month gross (80% band, all levels) [SECONDARY; Paylab]; Payscale gives an annual median around EGP 118,000 [SECONDARY]. At roughly 48–50 EGP per US$ (approximate 2025-26 rate, my assumption) that is about US$200–950 per month.
- The Egyptian pound lost about half its value in 2016 and was devalued repeatedly from March 2022; importers report dollar-priced goods suddenly unaffordable [SECONDARY; Wamda, Fast Company ME].
- Freelance structural design on Khamsat is priced from **US$5 base, US$40 for a project up to 250 m²**, with US$15 extra for the ETABS/SAFE file [ANECDOTAL]. Design fees at that level cannot carry a US$3,000–18,000 licence.
- SAP2000 is about US$3,000–17,900 perpetual or about US$760/month leased; RFEM about US$4,800+; STAAD from US$3,995 [repo pricing research; Bentley page]. **A one-month CSI lease is more than a typical Egyptian engineer's monthly salary.** [INFERENCE from the figures]

### 6.2 Piracy

- Last published BSA figures: UAE 37%, Saudi Arabia 51% (2011), Egypt 59% (2008); Middle East and Africa about 57% of organisations using unlicensed software (2017 survey) [SECONDARY; Tamimi, Arab News, Dark Reading, ITWeb]. Engineering software is probably at or above these averages. [INFERENCE]
- A thesis compared a pirated SAP2000 with a licensed one and described pirated engineering software as widespread in practice (Ethiopia, comparable market) [SECONDARY].
- **Enforcement is uneven:** Dubai legally requires licensed software for structural and geotechnical design (Art. 53, 57) [PRIMARY]; I found no such rule for Saudi Balady, the Egyptian Syndicate or Iraq. Saudi raids on pirates happened in the 2000s; recent enforcement evidence was not found [SECONDARY].
- **Conclusion [INFERENCE]:** Keystone competes with "free" (cracked) CSI in Egypt and Iraq. It wins there only with a low price, a frictionless legal path, and features cracked CSI cannot give (native ECP/SBC, one-model workflow, reports, drawings, updates). In Dubai and with larger Gulf firms, licence compliance itself is a selling point.

### 6.3 How offices buy

- CSI sold through an exclusive Middle East distributor (Compusoft, 2006); current reseller status not found [SECONDARY].
- Local payment rails matter: Egyptian code sales use Fawry; Saudi SBC sales use SADAD [repo verified-facts.md]. [INFERENCE: Keystone should accept local cards and these rails, priced in local currency.]
- Small offices (villas, low-rise) are price-driven; Gulf consultancies buy a few CSI seats and share them; engineers fight over scarce seats (repo engineer-feedback). [ANECDOTAL/INFERENCE]

### 6.4 Training culture

- Learning happens on **Arabic YouTube, Udemy (Arabic), Telegram, Facebook groups and private training centres**, with project-based courses ("design a 15-storey building in ETABS and SAFE", "villa from A to Z", "mosque with dome") [ANECDOTAL].
- The Saudi Council of Engineers and the SBC Center run code courses with ACI [SECONDARY].
- Jordan's JEA trains and qualifies chief structural engineers of consulting offices on the seismic code [SECONDARY].
- **Conclusion [INFERENCE]:** a program is adopted in this region when Arabic instructors teach it with full local projects. Keystone needs Arabic example projects and partnerships with a few well-known instructors and training centres, plus a free student tier for universities.

---

## 7. Summary table: country × tools × codes × typical structures

| Country | Dominant tools (evidence level) | Codes in use | Typical structures | Submission / review |
|---|---|---|---|---|
| **Saudi Arabia** | ETABS + SAFE; SAP2000; CSI Col; Excel; AutoCAD/Revit; STAAD for industrial; PEB makers' own software (ANECDOTAL) | SBC 2024 (301 loads, 304 concrete, 306 steel, new steel-seismic and GFRP codes), 2018 for older projects; ACI/ASCE as background | Villas with hollow-block slabs, flat slabs on rafts, mid/high-rise RC, sabkha rafts and piled rafts (Eastern Province), PEB warehouses, mosques | Balady → IDI insurer → technical inspection firm design review → municipality |
| **Egypt** | ETABS + SAFE; SAP2000 (teaching); Excel ECP sheets; ESEC web app; spColumn/CSI Col; AutoCAD (ANECDOTAL) | ECP 201-2012 (loads, seismic zones 1–5b), ECP 203 (6th update 2025, 7th coming), ECP 205 (ASD 2001/LRFD 2007, new draft 2026) | 5–12 storey RC residential (solid slabs on beams, flat slabs), hollow-block slabs, isolated footings and rafts | Law 119/2008, Syndicate-stamped drawings, soil report for larger buildings |
| **Iraq / Kurdistan** | ETABS (taught at Erbil), SAP2000 (research), SAFE, STAAD (ANECDOTAL) | ISC 2014 (Code 303) seismic; ACI 318 in practice; Iraqi Code 1/1987 concrete; mixed foreign codes in Kurdistan | RC frames and walls, residential towers in Erbil (44–48 storeys), villas | Weak central control in Kurdistan (SECONDARY) |
| **UAE** | ETABS, SAFE, SAP2000; RAM Concept/ADAPT for PT; Prokon; STAAD (SECONDARY/ANECDOTAL) | Dubai AR 37/2021 (ASCE 7-05/10/16 or EN wind, ASCE 7 seismic, ACI/BS/EN concrete), Dubai Building Code 2021; Abu Dhabi ADIBC | High-rise towers with PT flat plates, cores, outriggers; podiums; villas | Licensed software mandatory; wind tunnel >120 m or irregular |
| **Jordan** | Accepted list names SAP, ETABS, STAAD, Prokon, Robot, STA4CAD (PRIMARY) | Jordanian national codes; seismic code ~UBC 97 (1993/2009), new 35-zone map; ACI 318 for design | RC frames, ribbed slabs, shear walls, footings with tie beams | JEA fixed calc-note form for >1,000 m²; seismic note; 3D model for >7 storeys |
| **Kuwait** | ETABS + SAFE (ANECDOTAL) | No national seismic code (2023); UBC 97, ACI 318, ASCE 7 | RC towers, villas | Municipality (details not found) |
| **Qatar** | SAP2000, SAFE, ETABS; RAM Concept (ANECDOTAL/vendor) | QCS 2014 (seismic introduced, reported ASCE 7-05 based) | Towers with PT slabs, low/mid-rise RC | Not found |
| **GCC-wide** | as above | Gulf Building Code (SBC-based) approved 2022 as a 3-year guideline | | |

---

## 8. Ranked list of 15 concrete Keystone opportunities

Priority: **P1** = decisive for winning the region; **P2** = strong advantage; **P3** = nice to have. Phase = Keystone roadmap phase (9 reports/exchange, 10 nonlinear, 12 regional codes and design, 13 production and selling).

| # | What | Why it wins | Evidence | Priority | Phase |
|---|---|---|---|---|---|
| 1 | **Native SBC 301 loads + SBC 304 concrete design, edition-selectable (2018/2024)**: city lookup of seismic and wind parameters, SBC combinations, durability/exposure checks (sulfate, chloride, sabkha), the edition stamped on every page | No major program has it; engineers write their own ETABS add-ons; every Saudi permit since June 2025 is checked against SBC 2024 by an inspection firm | CSI code list [PRIMARY]; repo research on add-ons; Balady/IDI process [PRIMARY/SECONDARY] | P1 | 12 (R1–R3), after the English CR documents are bought and R0 permission |
| 2 | **Native ECP 201 + ECP 203 (and later the new ECP steel code)**: own strain limits and factors (never aliased to BS/ACI), ECP combinations, zone-based spectra, ECP biaxial column methods, ECP punching | Egyptians currently pick BS 8110 or ACI in ETABS (wrong) or re-check in Excel/ESEC; a correct native module removes a whole tool from the chain | BS 8110 warning, ESEC, ECP Excel thesis [ANECDOTAL/SECONDARY]; CSI list [PRIMARY] | P1 | 12 (R4), from HBRC documents; consider waiting for the ECP 203 7th update |
| 3 | **One model from roof to raft**: slab, punching, raft and footing design in the same model as the frame, with no floor export; transfer loads, modifiers and walls handled correctly | The ETABS→SAFE export is the most documented pain (missing transfer loads, lost modifiers, doubled drop-panel loads); every review comment means re-exporting | CSI's own SAFE FAQ [PRIMARY]; Eng-Tips threads [ANECDOTAL]; roadmap Phase 12 note on chained tools | P1 | 12 (slab/footing design), 10 (compression-only soil springs) |
| 4 | **Hollow-block (hordi) and ribbed slab design**: one-way and two-way ribs as T-sections, solid strips around columns and beams, block layout, rib and solid-zone schedules | The standard villa and low-rise slab in Saudi Arabia, Jordan and Egypt; SAFE needs equivalent modelling and hand rib design; Keystone already models ribbed/hollow-block slabs (Phase 8 batch 9/10) | Khobar villa, Fateen job ad, Sudan thesis, Jordan form [ANECDOTAL/SECONDARY/PRIMARY] | P1 | 12 (design on top of the Phase 8 model) |
| 5 | **Submission-ready calculation package with authority templates**: Jordan JEA form layout, a Saudi inspection-friendly layout (inputs, combinations, modal mass, drift, torsion, element tables with clause numbers), Dubai items (loads on drawings, Ec on drawings) | A third-party reviewer reads every Saudi package; Jordan prescribes the form; engineers assemble Word reports by hand today and redo them after comments | JEA 2021 [PRIMARY]; IDI/inspection [PRIMARY/SECONDARY]; Dubai AR 37 [PRIMARY]; review checks [ANECDOTAL] | P1 | 9 (report engine, W4 revisions, W5 flags), 12 (templates per authority) |
| 6 | **Reinforcement drawings and schedules to DXF**: slab plans with bars (1:100), beam elevations and 1:20 sections, column and footing schedules, tie beams, a seismic detailing sheet, bar bending schedules | Drafting is the slowest manual step; CSI sells it as extra products (CSiXCAD, Detailing); Jordan lists exactly these sheets | JEA drawing list [PRIMARY]; CSiXCAD [PRIMARY]; detailing courses [ANECDOTAL] | P1 | 9 (DXF export) → 12 (W8 rebar output) |
| 7 | **Regional pricing and licensing**: an Egypt/Iraq tier priced against local salaries (about US$10–25/month or a low annual fee), Gulf tier at the planned US$49–99, floating seats per office, offline activation, local currency and rails (Fawry, SADAD/mada), free students; pitch licence compliance to Dubai firms | Licences cost more than a month's salary in Egypt; piracy around 50–60%; Dubai legally requires licensed software | Paylab/Payscale, Khamsat fees, BSA figures, Dubai Art. 53 [SECONDARY/PRIMARY] | P1 | 13 (selling), decided before the regional beta |
| 8 | **Localisation: bilingual Arabic/English reports, then optional Arabic UI; tonne-force and kgf units** | Arabic is the language of learning and of Saudi government dealings (Arabic policy 2026); no structural program offers it; t/m² and kg/cm² are still in Egyptian and Iraqi use | CMS/Mondaq [SECONDARY]; Egyptian tutorials, Iraqi lectures [ANECDOTAL] | P2 (reports, units) / P3 (full UI) | 9 (U14 text system, U9 units), U13 after tester validation |
| 9 | **Import ETABS .e2k / SAP2000 .s2k and architectural DXF (grids, columns, walls)** with an import report | Lets offices try Keystone on a live project without remodelling; CSI fluency is the main switching cost | Network-effect evidence in 1.1 [INFERENCE]; roadmap U8/U11 | P1 | 9 (P9-3 exchange) |
| 10 | **Column design and grouping**: interaction surfaces (ACI/SBC, ECP methods), slenderness and braced/unbraced classification, automatic column grouping into schedule types (C1, C2...) | Replaces CSI Col/spColumn/Excel; the Jordan form asks exactly for short/slender and braced/unbraced per column | JEA form [PRIMARY]; CSI Col code list without ECP [ANECDOTAL] | P2 | 12 |
| 11 | **Raft and piled-raft design on weak soils**: compression-only springs, pile springs, settlement output, punching around columns and piles, sabkha durability defaults | Eastern Province sabkha and coastal Gulf soils drive foundation design; Jordan's form asks for subgrade modulus | KFUPM, Portsmouth, CSCE [SECONDARY]; JEA [PRIMARY] | P2 | 10 (nonlinear springs), 12 (R5) |
| 12 | **Gulf and Iraq code bundle**: ASCE 7-05/10/16 wind with Dubai factors and the 1 kN/m² minimum, UBC 97 seismic (Jordan, Kuwait legacy), Iraqi ISC 2014, QCS 2014, BS 8110 concrete (UAE practice) | Covers markets without native codes or with legacy codes; cheap once the code-table skeleton exists | Dubai AR 37 [PRIMARY]; Kuwait, Jordan, Iraq, UAE sources [SECONDARY] | P2 | 12 (L10, R7) |
| 13 | **Trust and acceptance**: a verification manual with SBC/ECP worked examples, reviewer-friendly outputs, and getting named on lists such as the JEA "accepted programs" and known to inspection firms (BV, SGS, Apave) | Jordan names accepted programs; Saudi reviewers must accept the output; liability-conscious offices follow reviewers | JEA [PRIMARY]; inspection job ads [PRIMARY] | P2 (owner-led contacts) | 13 + R0 |
| 14 | **Arabic learning ecosystem**: Arabic example projects (Saudi villa with hordi slabs on footings, Egyptian 10-storey on a raft, Gulf PT tower, PEB warehouse, mosque with dome and minaret, water tank), short Arabic videos, instructor and training-centre partnerships, university licences | Adoption follows Arabic instructors and project-based courses; universities feed CSI fluency into offices | Udemy, YouTube, Telegram, university course pages [ANECDOTAL/PRIMARY] | P2 | 13 (product), example models can start in 9 (U3 onboarding) |
| 15 | **Steel warehouse / PEB frames**: tapered portal frames (Keystone already has tapered members), purlins/girts, SBC 306/AISC and ECP 205 checks, wind for low-rise industrial buildings | Large market (Zamil alone 75,000+ buildings) mostly served by manufacturers' tools; consultants checking or designing PEBs lack a light tool | Zamil, Tekla/MBS [SECONDARY/PRIMARY] | P3 | 12 |

---

## 9. Risks and open questions

- **Entrenchment:** CSI is taught, demanded in job ads and expected by reviewers. Switching cost is training and reviewer familiarity, not features. Import (#9), Arabic teaching (#14) and acceptance (#13) address it.
- **Permission and liability:** SBC and ECP modules stay behind R0 (decision 0006). Liability wording matters more where IDI insurers are involved.
- **Edition churn:** SBC 2018/2024 both live; ECP 203 7th update and a new Egyptian steel code are imminent. Edition selection and an edition stamp are required from day one.
- **Evidence gaps to close with the tester and his network (questions to ask):**
  1. Which country and which permit route does he work in? Who reviews his calculations?
  2. Which slab system does he use most for villas and for 5–10 storey buildings? How does he design hollow-block slabs today?
  3. How many tools touch one building, and how long does a review-comment cycle take?
  4. Does he or his clients ever need Arabic in reports? Which units does he think in (kN or t)?
  5. What would his office pay per seat per month, and is licensing ever checked?
  6. Which Arabic YouTube channels, Facebook groups or instructors do engineers around him follow?
- **Not found in this pass:** current CSI resellers in the region; Egyptian Syndicate or Saudi Balady structural calc templates; recent anti-piracy enforcement against engineering offices; a current Iraqi concrete code edition; Kuwait municipality structural rules.

---

## Sources

Regulators, laws and official documents
1. Dubai Administrative Resolution 37 of 2021 (Arts. 53–57): https://dlp.dubai.gov.ae/Legislation%20Reference/2021/Administrative%20Resolution%20No.%20(37)%20of%202021%20Amending%20the%20Bylaw%20Concerning.html
2. Dubai Municipality wind code document: https://www.dm.gov.ae/wp-content/uploads/2020/11/DubaiWindCode6-2.pdf
3. Jordan Engineers Association, Technical Instructions 2021 (Arabic PDF, read in full for the structural chapter): https://www.jea.org.jo/ebv4.0/root_storage/ar/eb_list_page/التعليمات-الفنية-٢٠٢١.pdf
4. Balady, issuing building permit: https://www.balady.gov.sa/en/services/issuing-building-permit
5. Balady FAQ (engineering-office regulator): https://balady.gov.sa/ar/help-and-support/faq-list?page=21
6. Saudi Insurance Authority, IDI: https://www.ia.gov.sa/en/media-center/communication/6
7. SAMA rulebook, IDI: https://rulebook.sama.gov.sa/en/entiresection/9270
8. SASO news on unified GCC code: https://saso.gov.sa/en/mediacenter/news/Pages/saso_news_5184.aspx
9. Al Riyadh, Gulf Building Code launched as guideline: https://alriyadh.gov.sa/en/news/launching-unified-gulf-building-code-guide
10. IISEE World List, Egypt: https://iisee.kenken.go.jp/worldlist/Web/16_Egypt.htm
11. IISEE World List, Jordan: https://iisee.kenken.go.jp/worldlist/Web/63_Jordan.htm
12. Egypt Law 119/2008 translation (Andersen): https://eg.andersen.com/translation-of-law-no-119-of-2008/
13. Egyptian government real-estate blog on permits: https://blogs.realestate.gov.eg/?p=85847

Vendors and products
14. CSI design codes list (no SBC/ECP): https://www.csiamerica.com/products/design-codes
15. CSI "Import ETABS into SAFE" FAQ: https://wikicsiamerica.atlassian.net/wiki/spaces/safe/pages/1802798
16. CSI ETABS load combinations help: https://docs.csiamerica.com/help-files/etabs/Menus/Define/Load_Combinations/Load_Combinations.htm
17. CSiXCAD: https://www.csiamerica.com/products/csixcad
18. Bentley STAAD.Pro (price): https://www.bentley.com/software/staad-pro/
19. Prokon concrete codes: https://prokon.com/concrete/
20. CYPE, Egyptian steel ASD code: https://info.cype.com/en/codes/ecs-asd2001/
21. CYPE new languages: https://info.cype.com/en/news_category/new-features/
22. Tekla and MBS partnership: https://www.tekla.com/in/about/news/tekla-and-mbs-come-together-superior-pre-engineered-metal-buildings
23. Prota at Bahraini–Turkish forum: https://protasoftware.com/?p=13331
24. Dlubal update page (no regional codes): https://www.dlubal.com/en/support-and-learning/support/program-updates/032869
25. ESEC (ECP checker for ETABS models): https://www.findglocal.com/EG/Giza/111470394695311/ESEC---ETABS-and-SpColumn-Applications-using-ECP-Code
26. Zamil Steel (Wikipedia): https://en.wikipedia.org/wiki/Zamil_Steel
27. Zamil Steel PEB project, Al-Ahsa: https://www.zamilsteel.com/peb/en/2020-06-03-zamil-steel-supplies-peb-for-pepsi-abc-distribution-center-in-al-ahsa
28. Compusoft/CSI seminar in Dubai (2006): https://www.albawaba.com/business/compusoft-international-organizes-seminar-tall-rise-building-design-high-rises-burgeon-uae
29. Edoxi Prokon course Dubai: https://www.edoxi.com/dubai/prokon-course

Saudi Arabia
30. SBC 2024 mandatory date (Arab Steel): https://aisusteel.org/en/archives/31402
31. SIMA, SBC 2024 update: https://sima-ksa.com/market-insight/update-of-the-saudi-building-code-system-2024
32. Chambers Construction Law 2026, Saudi Arabia: https://practiceguides.chambers.com/practice-guides/construction-law-2026/saudi-arabia/trends-and-developments
33. SBC 304 training with ACI (Amlak): https://amlak.net.sa/en/69035/
34. Three new codes in SBC 2024 (Amlak): https://amlak.net.sa/en/73090/
35. HFW on mandatory IDI: https://www.hfw.com/insights/ksa-mandates-inherent-defects-insurance-policy-for-projects-oct-2021
36. SGS joins Tawuniya IDI programme (2026): https://www.sgs.com/en-sa/news/2026/06/sgs-joins-tawuniyas-idi-program-with-independent-technical-inspection-services-in-saudi-arabia
37. Apave IDI programme: https://middle-east.apave.com/en/Your-Needs/Check-your-compliance/Building-and-renovating-in-complete-safety/Technical-Building-Control/Inherent-Defects-Insurance-Program
38. Bureau Veritas Saudi technical control job (structural design reviewer): https://careers.bureauveritas.com/SaudiArabia/job/Riyadh-Project-Engineer-IDI-Technical-Control-Ar-R/1110227701
39. Saudi building permit guide (Noblecore): https://noblecoreksa.com/building-permit-saudi-arabia/
40. CMS, Saudi National Arabic Language Policy: https://cms.law/en/int/legal-updates/saudi-arabia-s-national-arabic-language-policy-what-businesses-need-to-know
41. Mondaq, government contracting in Saudi Arabia (Arabic contracts): https://admin.mondaq.com/saudiarabia/government-contracts-procurement-ppp/188398/opportunity-knocks-government-contracting-in-saudi-arabia
42. Haql seismic study (KAU): https://library-g.kau.edu.sa/Files/306/Researches/65971_37394.pdf
43. Earthquake loads on Saudi school buildings: https://civilejournal.org/index.php/cej/article/view/1181
44. SBC 301-2007 wind map copy (secondary): https://www.scribd.com/document/370855064/Wind-Load-Ksa
45. Sabkha soil–foundation interaction (KFUPM): https://eprints.kfupm.edu.sa/id/eprint/9689
46. Pile foundations in Al-Hasa (Portsmouth thesis): https://researchportal.port.ac.uk/en/studentTheses/investigation-of-pile-foundations-in-the-al-hasa-area-saudi-arabi/
47. Shallow foundations on Eastern Province sabkha (CSCE 2013): https://legacy.csce.ca/elf/apps/CONFERENCEVIEWER/conferences/2013/pdfs/mechanics/29.pdf
48. Ribbed slab design practice, Eastern Province (thesis): https://drepo.sdl.edu.sa/items/8f00e865-08c5-471c-9ba7-ac76df172e50/full
49. Dammam 50-storey tower design (PMU student project): https://pmu.edu.sa/attachments/academics/ppt/udp/coe/ce/Structural_Geotechnical_Design_50Storey_Tower_Dammam_City.pdf
50. Sample Saudi calculation note (Scribd): https://www.scribd.com/document/814421094/Calculation-Note
51. Khobar villa portfolio (ETABS/SAFE, hollow-block slabs, SBC 2024): https://ye.linkedin.com/in/mohammed-shayif

Egypt
52. ECP 201 seismic zones (Sawires et al.): https://aun.academia.edu/RSawires
53. Lateral loads under recent Egyptian codes: https://journals.ekb.eg/article_70079.html
54. ECP 201 load combinations lecture: https://www.slideshare.net/slideshow/ecp201-ch2-load-combinations-asd-lrfd-lecture-2pdf/251565667
55. RC design guide with BS 8110 vs ECP warning: https://www.scribd.com/document/893023821/RC-Structural-Design
56. ECP biaxial column methods (Ain Shams): https://research.asu.edu.eg/handle/12345678/39558
57. Punching tests vs ECP/ACI/EC2 (Cairo): https://civilejournal.org/index.php/cej/article/view/5040
58. Edge-column punching and ECP (Alexandria): https://icasge23.conferences.ekb.eg/article_1853.html
59. Flat slabs in the Middle East, drift (14WCEE): https://www.iitk.ac.in/nicee/wcee/article/14_08-01-0008.PDF
60. Two-way foam-block ribbed flat slabs (MSA): https://repository.msa.edu.eg/bitstreams/3b7445cb-de06-483d-af90-3edc8f636eab/download
61. ECP Excel design sheets thesis: https://repository.sustech.edu/jspui/bitstream/123456789/10173/1/Developing%20Excel%20spread%20...%20.pdf
62. Egyptian engineer, ECP 2025 with ETABS/SAFE: https://eg.linkedin.com/in/youssefmatta1
63. Egyptian ETABS tutorial with Ton-m units: https://eng-issam-mohammed.odoo.com/blog/engineering-vanguard-4/etabs-13
64. Saudi-code job ad with "Hordy" slabs: https://www.founditgulf.com/job/senior-structural-design-engineer-fateen-egypt-68489925
65. Egyptian computer applications course (SAP2000): https://eas.nu.edu.eg/program/civil-and-construction-engineering/courses/computer-applications-civil-engineering
66. Paylab Egypt salaries: https://www.paylab.com/eg/salaryinfo/construction-real-estate/structural-engineer
67. Payscale Egypt structural engineer: https://www.payscale.com/research/EG/Job=Structural_Engineer/Salary
68. Wamda, Egyptian devaluation: https://www.wamda.com/en/2018/09/currency-devaluation-slows-egyptian-startups
69. Fast Company ME, devaluations since 2022: https://fastcompanyme.com/?p=27347

UAE, Qatar, Kuwait, Jordan, GCC
70. Arup, Dubai Building Code: https://www.arup.com/projects/dubai-building-code/
71. Atkins Dubai ETABS design manual (Scribd): https://www.scribd.com/document/406444703/Manual-for-design-using-etabs-pdf
72. BUiD thesis, ACI vs BS 8110 in UAE: https://bspace.buid.ac.ae/handle/1234/1320
73. ADIBC/IBC project report (Scribd): https://www.scribd.com/document/749050736/Structural-Design-Report
74. BG&E Dubai residential tower (PT flat plates): https://bgeeng.com/wp-content/uploads/2025/12/Residential_Case-Study_HQ_BGE.pdf
75. Rosewood Doha PT slabs (Bentley): https://blog.virtuosity.com/success-story-rosewood-doha
76. QCS 2014 issued (Peninsula): https://thepeninsulaqatar.com/article/04/02/2015/minister-issues-construction-specifications-2014
77. Qatar University seismic vs wind study: https://qspace.qu.edu.qa/handle/10576/12023
78. Qatar engineer on SAP2000/SAFE (Eng-Tips): https://eng-tips.com/viewthread.cfm?qid=514873
79. Kuwait seismic code discussion (ASCE Collaborate): https://collaborate.asce.org/horizontalinfrastructure/discussion/seismic-design-code
80. Kuwait-style design with UBC 97/ACI/ETABS/SAFE (Balamand): https://scholarhub.balamand.edu.lb/handle/uob/2964
81. GSO–ACI agreement for Gulf code: https://www.aggbusiness.com/daily-news/gulf-cooperation-council-standardization-organization-agreement-american-concrete
82. Jordan seismic code since 1993: https://www.jordannews.jo/Section-109/News/Earthquake-building-code-in-force-since-1993-official-27198
83. Jordan 35 earthquake zones: https://www.jordannews.jo/Section-109/News/Jordan-approves-climate-codes-maps-35-earthquake-zones-30914
84. Hebron municipality design with UBC 97/ACI/ETABS: https://scholar.ppu.edu/items/4c990663-c4fe-4666-9b6e-b74402854e80
85. Najah University course on SAP2000/ETABS/SAFE: https://staff.najah.edu/en/courses/1261/
86. Al Ain University SAP2000 workshop: https://aau.ac.ae/en/news/2024/a-workshop-on-special-design-applications-using-sap2000

Iraq
87. Iraqi seismic codes 2014 vs 1997, Kurdistan: https://eajse.tiu.edu.iq/index.php/eajse/article/view/318
88. Review of design codes in Kurdistan (Koya): https://aro.koyauniversity.org/index.php/aro/article/view/983
89. Iraqi Code 1/1987 vs ACI vs BS (beams): https://file.scirp.org/Html/3-8102244_49672.htm
90. Baghdad buildings in SAP2000: https://jaeds.uitm.edu.my/index.php/jaeds/article/view/69
91. Basra and Baghdad pushover study: https://jsci.utq.edu.iq/index.php/main/article/view/1300
92. Erbil Polytechnic ETABS course: https://academicstaff.epu.edu.iq/directory/bahman.taha/teaching/2178_teaching_1_2024053109324147497.pdf
93. Al-Mustansiriyah ETABS lecture: https://uomustansiriyah.edu.iq/media/lectures/5/5_2021_05_02!11_55_31_AM.pdf
94. E1 Tower, Erbil: https://en.wikipedia.org/wiki/E1_Tower
95. Diyala lecture (kg/m² loads): https://uodiyala.edu.iq/uploads/PDF%20ELIBRARY%20UODIYALA/EL4/%d8%aa%d8%b5%d8%a7%d9%85%d9%8a%d9%85%20%d9%85%d8%ad%d8%a7%d8%b6%d8%b1%d8%a7%d8%aa.pdf
96. Iraqi Engineering Encyclopedia Telegram channel: https://tlmtr.io/en/channels/1959034332-iraqi_engineering_encyclopedia/posts

Community, training, freelance market, piracy
97. Mostaql ETABS freelancers: https://mostaql.com/freelancers/skill/etabs
98. Khamsat structural design service with prices: https://khamsat.com/engineering/structural-design/4318928-%D8%AA%D8%B5%D9%85%D9%8A%D9%85-%D9%88%D9%86%D9%85%D8%B0%D8%AC%D8%A9-%D8%B9%D9%86%D8%A7%D8%B5%D8%B1-%D8%A7%D9%86%D8%B4%D8%A7%D8%A6%D9%8A%D8%A9-%D8%B9%D9%84%D9%89-%D8%A8%D8%B1%D8%A7%D9%85%D8%AC-etabssap2000safe
99. Khamsat columns/beams/walls design to Egyptian or Saudi code: https://khamsat.com/engineering/structural-design/4139968-%D8%AA%D8%B5%D9%85%D9%8A%D9%85-%D8%A7%D9%84%D8%A7%D8%B9%D9%85%D8%AF%D8%A9-%D9%88%D8%A7%D9%84%D9%83%D9%85%D8%B1%D8%A7%D8%AA-%D9%88%D8%A7%D9%84%D8%AD%D9%88%D8%A7%D8%A6%D8%B7-%D8%A7%D9%84%D8%AE%D8%B1%D8%B3%D8%A7%D9%86%D9%8A%D8%A9-%D9%85%D8%B9-%D8%B1%D8%B3%D9%88%D9%85%D8%A7%D8%AA-%D8%AA%D9%86%D9%81%D9%8A%D8%B0%D9%8A%D8%A9
100. Arabic ETABS + SAFE 15-storey course (Udemy): https://www.udemy.com/course/arabic-ver-learn-etabs-safe-in-the-design-of-15-stories-rc/
101. Shbabbek article on Arabic engineering YouTube channels: https://shbabbek.com/show/123503
102. m3aarf Arabic lessons (column design sheets): https://www.m3aarf.com/lesson/470340-video
103. Tamimi, BSA piracy UAE 2011: https://www.tamimi.com/law-update/july-august-1/articles/software-piracy-in-the-uae-2011-bsa-global-software-piracy-study/
104. Arab News, Saudi piracy 51% (2011): https://www.arabnews.com/saudiarabia/software-theft-hits-sr-17-bn
105. Dark Reading, Egypt piracy 59% (2008): https://www.darkreading.com/risk/egypt-continues-to-chip-away-at-global-piracy-challenge
106. ITWeb, BSA 2018 (MEA 57%): https://www.itweb.co.za/article/sas-software-licence-compliance-improves-bsa/LPp6V7r4AmoqDKQz
107. Licensed vs pirated SAP2000 thesis (AAU): https://etd.aau.edu.et/items/d67b3bf1-e7c1-4e1f-a4cc-66bbbbfc4e95

Keystone repo (read-only context)
108. `docs/STATUS.md`, `docs/roadmap.md` (Phase 12, Regional R0–R8, U9/U11/U13/U14, W4/W5/W8, pricing direction), `docs/research/open-questions.md`, `docs/research/verified-facts.md`, `docs/research/engineer-feedback.md`, `docs/research/future-research.md`, `docs/decisions/0006-regional-codes-before-permission.md`.
