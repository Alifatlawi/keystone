# Data sources

Every table under `data/` is listed here with where it comes from and on what terms it may be
used (see the rules in [`README.md`](README.md)). A table that is not listed here is not used by
the program.

| File | Content | Source (publisher, document) | Edition / date | Licence or permission | Checked by |
|---|---|---|---|---|---|
| [`sections/bars/keystone-bars.csv`](sections/bars/keystone-bars.csv) | 112 solid bars: round (RD 10–100), square (SQ 10–100), flat (FL 20x5–200x25) | Keystone: round-number sizes chosen by Keystone; A, I, S, Z, J from the exact formulas for a rectangle and a circle; mass = A × 7850 kg/m³ | 2026-10 | Keystone's own table, no third-party data | `keystone-library/tests/library.rs` (`built_in_bars_table`: rows by hand, every tabulated value against Keystone's computation) |
| `codes/en1993-1-1/2005/recommended.toml` | EN 1993-1-1 NDPs, recommended values (γM0, γM1, γM2, LTB method, λLT,0, β, f) | CEN, EN 1993-1-1:2005 + AC:2009, NOTEs to 6.1(1), 6.3.2.3(1), (2) | 2005 (data revision 1, 2026-10-16) | parameter values only, entered from the cited clauses; no text reproduced | equal to the former built-in defaults (test `recommended_ndps_equal_the_built_in_defaults`); engineer review pending |
| `codes/en1992-1-1/2004/recommended.toml` | EN 1992-1-1 NDPs, recommended values (γc, γs, αcc, αct, CRd,c, k1, cot θ, ν, ρw,min, As limits, θ0, λlim) and the xu/d limits of 5.6.3(2) | CEN, EN 1992-1-1:2004 + AC:2010, NOTEs to the clauses cited in the file | 2004 (data revision 1, 2026-10-16) | parameter values only, entered from the cited clauses; no text reproduced | equal to the former built-in defaults (same test); engineer review pending |
| `codes/aisc360/2022/listed-materials.toml` | AISC 360-22 Table A3.1 Listed Materials: ASTM designations, permissible grades, other limitations (30 rows) | AISC, ANSI/AISC 360-22 Specification for Structural Steel Buildings, Section A3.1a and Table A3.1, free PDF (Wayback copy of aisc.org `a360-22w.pdf`, snapshot 2025-01-15) | August 1, 2022 (data revision 1, 2026-10-16) | designations and grade names only (facts), entered from the table; no text reproduced | test `table_a3_1_loads_with_every_product_form`; engineer review pending |
| [`materials/concrete.csv`](materials/concrete.csv) | 14 EN 1992-1-1 strength classes (all Table 3.1 values), 21 ACI 318 normal-weight concretes by f'c, 9 SBC 304 (as ACI 318), 9 ECP 203 by fcu (to be confirmed) | CEN, EN 1992-1-1:2004 Table 3.1, 3.1.3 (public copy: Wayback of law.resource.org `en.1992.1.1.2004.pdf`, snapshot 2013-08-13); EN 1991-1-1:2002 Table A.1; ACI 318-19 19.2.2.1, 22.2.2.1 (secondary: CalcTree, StructurePoint, ideCAD summaries); ECP 203: Ec = 4400√fcu from a secondary source only | 2004 / 318-19 (data revision 1, 2026-10-16) | values only (facts, or computed by the code's formula), entered with the clause of each; no text reproduced | `keystone-library/tests/materials.rs` (Table 3.1 against its formulas, C30/37 and ACI Ec by hand); engineer review pending |
| [`materials/reinforcing-steel.csv`](materials/reinforcing-steel.csv) | EN 1992-1-1 B500A/B/C, BS 4449 B500A/B/C, ASTM A615 Gr 40/60/80/100 and A615M, A706 Gr 60/80 and A706M, ECP 203 240/350 … 400/600 and ES 262-2 B500DWR (to be confirmed), TS 708 B420C | EN 1992-1-1:2004 3.2.2, 3.2.7, Annex C Table C.1 (public copy as above); BS 4449:2005+A3:2016 via the Concrete Centre summary; ASTM A615-22 / A706-22a scope pages (store.astm.org) and producer tables; ECP/ES 262 and TS 708 from producer data | as in each row | grade names and minimum values only (facts); no text reproduced | same test file; engineer review pending |
| [`materials/structural-steel.csv`](materials/structural-steel.csv), [`materials/structural-steel-thickness.csv`](materials/structural-steel-thickness.csv) | EN 10025-2/-3/-4, EN 10210-1, EN 10219-1 grades with EN 1993-1-1 Table 3.1 (two thickness ranges); EN 10025-2 ReH/Rm by thickness for S235/S275/S355; ASTM A36, A992, A572 Gr 50, A500 Gr B/C, A53 Gr B, A1085 | EN 1993-1-1:2005 incl. AC:2009, Table 3.1 and 3.2.6 (public copy: Wayback of law.resource.org `en.1993.1.1.2005.pdf`); EN 10025-2 ranges from SCI steelconstruction.info and Roymech summaries; AISC 360-22 (Table A3.1, Commentary Table C-A3.2, E and G) and the AISC Manual Table 2-4 as reproduced in Modern Steel Construction, April 2018 | as in each row | grade names and nominal strengths only (facts); no text reproduced | same test file (thickness lookup, rows by hand), `keystone-design/tests/steel_en1993_thickness.rs`; engineer review pending |
| [`fonts/DejaVuSansCondensed.ttf`](fonts/DejaVuSansCondensed.ttf), [`fonts/DejaVuSansCondensed-Bold.ttf`](fonts/DejaVuSansCondensed-Bold.ttf) | Report font (regular and bold), embedded as subsets in PDF reports; the regular face is also compiled into the desktop app as the last fallback font of the interface (characters the built-in fonts lack: cm⁴, cm⁶, ✕, ≤, ≥) | DejaVu fonts project, release 2.37 (github.com/dejavu-fonts/dejavu-fonts, `dejavu-fonts-ttf-2.37.zip`), files unchanged | 2.37 (2016) | Bitstream Vera Fonts licence with the DejaVu changes in the public domain: use, embedding and redistribution with software allowed (selling the fonts alone is not); full text in [`fonts/LICENSE-DejaVu.txt`](fonts/LICENSE-DejaVu.txt) | `keystone-report` (`fonts::tests`: glyph coverage, subsetting), `keystone-app` (`theme::tests::superscripts_have_glyphs`) |

### Material library: findings and uncertain values (2026-10-16)

- **EN 1993-1-1 Table 3.1, S355 (EN 10025-2), t ≤ 40 mm:** fu = 490 MPa in the text incorporating
  AC:2009; some older worked examples use 510 (the pre-corrigendum value). Keystone uses 490.
- **ASTM A500:** since A500-21 round and shaped HSS have the same strengths (Grade B 46/58 ksi,
  Grade C 50/62 ksi; AISC 360-22 Table C-A3.2). The older round values (42/58, 46/62) are not used.
- **ASTM A615 Grade 75** was withdrawn in A615-20 and is not listed; A706-22a adds Grade 100 (not
  listed yet). The SI maximum yield of A706M (540/675 MPa) was not checked (status `to-confirm`).
- **ACI 318-19** has no free primary copy: Ec = 57 000√f'c psi / 4700√f'c MPa (19.2.2.1) and
  εcu = 0.003 (22.2.2.1) were checked against secondary summaries. ν = 0.2, α and the 150 pcf /
  23.6 kN/m³ weight are conventional values (ACI 318 gives none), stated in each row's notes. Steel
  α = 6.5×10⁻⁶/°F and 490 pcf are AISC Manual values, not checked in a free source.
- **SBC 304-2018:** the code text needs the SBC portal; nothing was verified. Rows are ACI 318
  values with status `as-parent`.
- **ECP 203:** the cube-strength grade list, Ec = 4400√fcu, weight, ν and α are to be confirmed
  from the code; the rebar grades 240/350 … 400/600 are the 2007 designations (ES 262-2 now uses
  B400C-R, B500DWR). All ECP rows have status `to-confirm` and no cylinder strength.
- **EN 10025-2:2019** adds S460 and S500; values seen only in secondary sources, not listed. S420
  and S460 are listed from EN 10025-3/-4 (N and M grades) with EN 1993-1-1 Table 3.1 values.
- **Ecm** of EN 1992-1-1 is for quartzite aggregates (3.1.3(2): −10 % limestone, −30 % sandstone,
  +20 % basalt); the library gives the tabulated value and says so in the notes.

No producer or standards-body section table is built in. Users import tables they are licensed
to use into their own section library folder (see [`sections/README.md`](sections/README.md)).

## Section tables: licence findings (2026-10-16)

Rule for the built-in library: **ship only data whose licence clearly permits redistribution in
commercial software.** What was checked, and the outcome:

### AISC Shapes Database v16.0 (aisc.org): not shipped

- Download page: https://www.aisc.org/publications/steel-construction-manual-resources/16th-ed-steel-construction-manual/aisc-shapes-database-v16.0/
  (aisc.org refuses automated fetches; read through the Wayback Machine copy of 2025-05-21,
  https://web.archive.org/web/20250521085250/https://www.aisc.org/publications/steel-construction-manual-resources/16th-ed-steel-construction-manual/aisc-shapes-database-v16.0/ ,
  and the spreadsheet `aisc-shapes-database-v16.0.xlsx` from the same snapshot). The page calls it a
  free download and states no licence. The 2023 press release calls it one of several "free
  resources" (https://aisc.org/pressreleases/press-releases/aisc-releases-complementary-materials-for-the-16th-edition-steel-construction-manual).
- The spreadsheet's Readme (August 2023) has only a disclaimer (no warranty; "Anyone making use of
  the information … assumes all liability"); no permission to redistribute. It notes that the EDI
  shape names are "intended solely for the use of software developers to facilitate the
  electronic labeling of shape-specific data", which covers the naming convention, not the data.
- The site's Terms & Conditions (https://www.aisc.org/about-us/terms--conditions/, Wayback copy
  2025) grant a licence to use the site, including content downloaded from it, for "personal,
  internal and noncommercial purposes only" and say "You shall not copy, reproduce, distribute,
  display, perform, sell, lease, transmit or create derivative works from this Site (in whole or
  in part)".
- **Outcome:** redistribution in a commercial program is not clearly permitted. Keystone ships a
  converter (`keystone_library::sections::aisc`) so a user can import their own copy; the
  accuracy check against it (`keystone-library/tests/aisc_accuracy.rs`) runs only on a copy the
  user supplies (`KEYSTONE_AISC_CSV`). Other programs that ship AISC shapes are assumed to do so
  under their own arrangements with AISC; we have none.

### European profiles (IPE, HEA, HEB, HEM, UPN, UPE, angles, CHS/RHS/SHS): not shipped

- **Standards.** The dimensions are standardised in EN 10365 (I, H, U sections), EN 10056-1
  (angles), EN 10210-2 and EN 10219-2 (hollow sections). CEN/CENELEC standards are copyrighted;
  CEN-CENELEC Guide 10 sets the policy for copyright, dissemination and sale "in all formats"
  (https://boss.cen.eu/media/Guides/CEN-CLC/cenclcguide10.pdf). Reproducing their tables needs a
  licence from CEN or a national body.
- **Producer catalogues.** ArcelorMittal publishes the "Sections and Merchant Bars" sales programme
  (PDF and Excel, V2026-1) at https://sections.arcelormittal.com/products_and_solutions/Product_catalogues/EN .
  Its terms of use (https://sections.arcelormittal.com/Terms_of_use_and_credits/EN) say the
  content "may not be sold, distributed, transmitted, copied, modified or decompiled, in any way,
  without the prior written consent of ArcelorMittal", and downloads are allowed "for private and
  personal purpose only". Not shipped; the catalogue was not downloaded.
- **Dimensions as facts.** Individual dimensions of a standard profile (h, b, tw, tf, r of an
  IPE 300) are facts, and in the U.S. facts are not protected by copyright (Feist v. Rural,
  499 U.S. 340 (1991), https://supreme.justia.com/cases/federal/us/499/340/). In the EU, however,
  a database whose making needed substantial investment is protected against extraction of a
  substantial part by the sui generis right (Directive 96/9/EC, art. 7,
  https://eur-lex.europa.eu/eli/dir/1996/9/oj), whether or not single values are copyrightable,
  and website terms can bind by contract. Re-keying complete series from a producer catalogue or a
  standard is therefore not "clearly permitted". Open question for the owner (below).

### Open-source section libraries checked

| Project | Licence | Tables | Provenance of the numbers | Usable? |
|---|---|---|---|---|
| FreeCAD BIM `profiles.csv` (https://github.com/FreeCAD/FreeCAD/blob/main/src/Mod/BIM/Presets/profiles.csv) | LGPL-2.1+ (FreeCAD) | CHS, RHS, HEA/HEB/IPE, W, … | not stated in the file | No: copyleft terms on the data and unknown origin |
| sectionproperties (https://github.com/robbievanleeuwen/section-properties) | MIT | none: parametric generators (`i_section`, `channel_section`, …) with user-supplied dimensions | n/a | Nothing to ship (Keystone already has parametric shapes) |
| steelpy, evanfaler (https://github.com/evanfaler/steelpy) | Apache-2.0 | AISC shapes | the AISC Shapes Database | No: the project's licence cannot grant rights AISC has not given |
| aisc-csv, ambaker1 (https://github.com/ambaker1/aisc-csv) | MIT | AISC v15/v16 as CSV | "copied from the AISC Shapes Database" (its README) | No, same reason |
| Other small repositories found by search (`Steel_Section_Database`, `sectional`, …) | MIT or none | AISC or European tables | not stated, or AISC | No |

None offers section dimensions with clear provenance under a permissive licence.

### Gulf and Saudi sections: no public licensed source

Gulf mills roll European and British profiles (IPE, HEA/HEB, UB/UC) to EN/BS dimensions and
publish copyrighted catalogues; SABIC Hadeed's product catalogue
(https://sabic.com/ar/Images/Hadeed-Brochure-EN_tcm12-37701.pdf) covers rebar, wire rod, light
sections and flat products. No public table with a licence allowing redistribution was found.
Regional sections (roadmap R6) therefore come through the same user import, or later through a
permission from a producer.

### Parametric "standard families"

The standard series are lists of chosen sizes, not formulas: no licence-free formula reproduces
IPE, HE, W or hollow-section series, so none is generated. Users can still enter any dimensions
(Define > Frame sections) or import a table.

Names that state the whole geometry (`RHS 200x100x8`, `SHS 100x6`, `CHS 168.3x8`, `Rect 300x600`,
`FL 100x10`, `RD 20`, `L 100x10`) are turned into shapes by the Frame sections Name field
(`keystone_library::sections::names`) for whatever size is typed: no list of sizes is shipped. The
only values added are the nominal corner radius rules of hollow sections (EN 10219-2 cold-formed
2t / 2.5t / 3t by thickness, AISC 2t), stated as rules, not tables; angles get no root radius. A
producer name ("IPE 240") with no table installed is not guessed: the window says a table is needed
and opens the "Get section tables" panel (links to the AISC download page and a producer catalogue,
the importers and a blank template with Keystone's columns, `format::TEMPLATE`, whose two example
rows are invented).

## Open questions for the owner

1. **AISC:** ask AISC (publications / permissions) for written permission to embed the Shapes Database v16.0 in Keystone, with
   attribution. Software vendors are the intended audience of the EDI naming; permission may be
   routine but must be in writing.
2. **ArcelorMittal (or another European producer):** ask for written consent to embed the
   dimensions of their standard sections (IPE, HE, UPN, UPE, angles, hollow sections).
3. **Facts vs database right:** decide, with legal advice, whether Keystone may compile the
   nominal dimensions (h, b, tw, tf, r) of standard EN profiles from several public sources
   without copying any one database substantially. Until then nothing is compiled.
4. **CEN / national bodies:** whether a licence for EN 10365 / EN 10210-2 / EN 10219-2 tables in
   software is available and at what cost (the same question as the code licences, roadmap R0).
5. **Gulf producers** (Emirates Steel, SABIC Hadeed, Qatar Steel): whether any would provide its
   section table for embedding, for the regional library (R6).

## Notes on sources

- **Producer and standards-body section tables** (for example AISC's shapes database, European
  producers' catalogues): record the exact document and version, and the terms under which the
  dimensions are published.
- **Design and load codes** (ACI, AISC, ASCE, Eurocodes, SBC, ECP, …): Keystone implements the
  clauses; it does not reproduce the text. Coefficients and maps taken from a code are entered
  with the clause or table number, and only where the code's licence allows it. Record any
  permission received (who, when, scope) in this file.
- **Values derived by Keystone** (for example properties computed from dimensions) are not
  sources: they are computed by the program and tested against the source values.
- **Tables imported by a user** stay in that user's section library folder and are never
  committed here; their header records the source and licence the user entered.
