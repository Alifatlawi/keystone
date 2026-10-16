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
