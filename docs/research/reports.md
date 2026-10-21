# Reports: research for Phase 9 (2026-10-21)

What a structural calculation report must contain, how the two reference programs build theirs,
and the technical choices for Keystone's PDF and Word output. Written in our own words from public
manuals and submission checklists (sources at the end); no text, identifiers or layouts copied.

## 1. How RFEM 6 does it (preferred UX)

- **One or more reports per model**, kept in the model file and listed in a navigator. A
  *report manager* window shows the list of reports and, for the selected report, a **tree of
  chapters with check boxes**. The chapters follow the data navigator (base data, materials,
  sections, nodes, members, surfaces, supports, load cases, combinations, results, design
  add-ons). Ticking a chapter adds it; some chapters have sub-items (for example the section
  properties inside the sections chapter) that are ticked one by one. A chapter can be renamed
  (the new title is printed).
- **Per-chapter options:** objects filtered by number or by the current selection, results
  limited to chosen load cases and combinations (moved from an "available" to a "selected" list),
  sorting by object or by loading, which result rows and columns are printed, and conditions on
  values (greater than, equal, …) combined with and/or.
- **Templates:** the chapter selection can be saved as a template, imported into another model,
  and reset to the default contents.
- **Page and sheet numbering** with prefixes per part of the report; a header that carries the
  project and model name from the project's base data, optionally with an info row (project,
  model, date); a title page. Printed graphics are collected in their own folder and placed in
  the report.
- **Live preview** that refreshes when the model changes, print, and **export to PDF** (older
  versions also RTF and HTML). Several reports can be merged into one PDF.

## 2. How SAP2000 does it

- **Project information** (company, client, project, engineer, checker, model name, revision,
  …) is entered once in its own form and used on the report cover; without it the program uses
  the computer's registration details.
- **Report setup:** cover page on/off, portrait or landscape, which load patterns, cases and
  combinations, envelope or step-by-step output, limiting the report to a group, a table format
  file that decides which tables and columns are printed and how numbers are formatted, an
  optional hyperlinked contents list.
- The report is essentially the **database tables** of the model (input and output) with
  section headings, written to Word-compatible RTF, HTML or text. A second, more elaborate
  report writer adds free text between tables, pictures and tables from several models.
- A pitfall noted in its knowledge base: the default table format filtered results to linear
  static and modal cases only, so combination results were missing until the filter was removed.
  Lesson for Keystone: show the case filter in the report window, never hide it in a file.

## 3. What engineers expect in a calculation report for submission

From building-control and agency checklists (US cities, Scottish councils, US state DOTs, a
Saudi calculation cover sheet template) and practitioner guidance:

1. **Cover sheet:** project name and number, client/owner, the design firm, the engineer of
   record and the checker, date, revision designator with its purpose, and room for the seal and
   signature (the calculation cover is signed and stamped by the responsible engineer).
2. **Contents** with page numbers; **every page titled and numbered** (page x of y), with the
   project name in the header so loose sheets can be identified.
3. **Design basis:** the codes and editions used (withdrawn codes are refused), units, materials
   and their strengths, the structural system and how it resists vertical and lateral loads (a
   short methodology narrative), assumptions.
4. **Model data:** geometry (a picture of the model helps the reviewer), supports and releases,
   sections and their properties.
5. **Loads:** load patterns with their values and sources, load cases, and **load combinations
   with their factors**; the load path from origin to foundation.
6. **Results:** not every number, but the governing values: **extremes** of displacements, member
   forces and reactions per case or combination, with the object where they occur; **Σ applied
   loads = Σ reactions** as an equilibrium check; modal periods and mass participation where
   dynamics are used.
7. **Design checks** per member: governing ratio, check and combination, with **clause
   references**; failing members clearly marked.
8. **Computer output is explained:** input summary, units and sign conventions stated; hand
   checks or spreadsheets that support the software results must be reviewable.
9. **Revisions:** revised content identified (clouded or listed), a revision history.

## 4. What Keystone does (Phase 9, batch 1)

- **Project information** in the model (`Model::project`: project name, number, client,
  engineer, checker, date, revision, notes), edited in File › Project information… (OK / Cancel /
  Apply, one undo step, analysis results kept). Written to the file only when set.
- **Report settings in the model** (`Model::report`): page size and orientation, the chapter list
  with a check box per chapter, and per-chapter options: load cases and combinations, a group
  that limits the objects, full tables or extremes only. Default contents when not set; written
  only when set. One report per model for now (RFEM allows several; open item).
- **Chapters:** cover, contents, project information, design basis (codes, units, analysis
  options), model summary with a drawing of the model, materials, sections, supports, load
  patterns, load cases, combinations, analysis summary with extremes per case, reactions with the
  Σ loads = Σ reactions check, displacements, member forces, modal results, steel and concrete
  design summaries when design results exist.
- **Output:** PDF (A4 or Letter, portrait or landscape) with a cover page, contents with page
  numbers, a header with the project and a footer with "Page x of y", tables split across pages
  with the header row repeated, units in the column headers, numbers formatted as in the app
  (the model's display units and decimals, never exponent notation). Word `.docx` from the same
  report model.
- **Report window** (File › Report…): chapter tree with check boxes, options of the selected
  chapter, page settings, a page outline and a rendered page preview, Export PDF… and Export
  Word…. Command line: `keystone report <model> -o out.pdf` (`.docx` by extension).

## 5. Technical choices

### PDF library

| Option | Licence | Maintained | Fonts | Layout | Verdict |
|---|---|---|---|---|---|
| printpdf | MIT | yes | TrueType embedding | low/mid level, no tables | large dependency tree for what we use |
| genpdf | Apache-2.0 / MIT | no release since 2021 | via rusttype (old) | paragraphs, simple tables | unmaintained |
| krilla (typst project) | MIT / Apache-2.0 | yes | subsetting of TrueType/CFF, very complete | none (no text layout, tables or page breaks) | good, but brings a whole font stack |
| pdf-writer (typst project) | MIT / Apache-2.0 | yes | none (bring your own) | none | small, but fonts and layout are still ours |
| own writer | ours | ours | own TrueType embedding with ttf-parser | own | **chosen** |

Every option leaves the table layout, page breaking, repeated headers and the contents page to
us, and the PDF object syntax we need (catalog, pages, a Type0/CIDFontType2 font with Identity-H
encoding and a ToUnicode map, content streams, images, outlines) is a few hundred lines. So
Keystone writes PDF itself with two crates already in the dependency tree: **ttf-parser** (MIT /
Apache-2.0; glyph ids and advance widths) and **miniz_oxide** (MIT / Zlib / Apache-2.0; Flate
compression). Fonts are subset by keeping every glyph id and emptying the outlines of the glyphs
a document does not use (no renumbering, so composite glyphs and the CID = GID mapping stay
valid). The same page layout feeds the app's page preview. Tests parse the files back with
**lopdf** (MIT, dev-dependency only).

### Font

**DejaVu Sans Condensed** (regular and bold), version 2.37. Its licence (the Bitstream Vera
licence, with the DejaVu changes in the public domain) allows embedding in documents and
redistribution with software. It covers Latin, Greek (σ, φ, γ, Σ), superscripts (m², cm⁴),
≤ ≥ · × − and the other symbols the app's labels use; the condensed width fits more table
columns on a page. Files and licence in `data/fonts/`.

### Word

No small, maintained, permissive crate writes `.docx` without a large dependency tree, and a
`.docx` is a zip of a few XML parts. Keystone writes it itself: headings with Word's built-in
heading styles (so Word can build a table of contents), tables with a repeated header row, page
size and margins, header and footer with page fields, the model drawing as a PNG. The zip is
written with miniz_oxide (deflate) and crc32fast (both already in the tree).

## 6. Open after this batch

- Several reports per model, templates (save and import chapter selections), renamed chapters.
- Conditional value filters and per-column selection in result tables.
- Pictures of the 3D view and of result diagrams from the app (the report has a vector model
  drawing; the image block is ready for screenshots).
- Check sheets (the full calculation record per member with clause references) as a chapter.
- A company logo on the cover and in the header; seal and signature box options; revision
  history table.
- Reports of several models merged; HTML output.

## Sources

- Dlubal, RFEM 6 online manual, "Printout Report Manager" (dlubal.com, online-manuals/rfem-6/002454); RFEM 5 manual, chapter 11 "Program Functions" (printout report, header settings).
- Dlubal knowledge base pictures and FAQ on printout report headers, templates and PDF export (dlubal.com/en/img/034549, /063359).
- Computers and Structures, SAP2000 help: "Report Setup Data" form, "Create Custom Report" (Advanced Report Writer), "Database Documentation to Word" (docs.csiamerica.com/help-files/sap/Menus/File/…).
- CSI knowledge base, "Reporting in SAP2000" (wikicsiamerica.atlassian.net, kb/pages/2003293).
- Shetland Islands Council and Aberdeenshire Council, structural checklists for building warrant applications (contents page, numbered and titled pages, methodology narrative).
- City of Los Angeles LADBS, plan check correction list PC.STR.Corr.Lst.104 (signed and stamped calculation cover sheet).
- Louisiana DOTD BDTM 114 and Colorado DOT structure selection report QA checklist (cover sheet contents, design criteria section).
- Expro (Saudi Arabia), calculation coversheet template (revision designator and purpose).
- City of Scottsdale INT 21-2 (load path, narrative with computer input and output); California HCAI CAN 2-1603.3 (software output supported by reviewable hand calculations).
- docs.rs pages of printpdf, genpdf, krilla and pdf-writer; DejaVu fonts licence (LICENSE in the 2.37 release on GitHub, dejavu-fonts/dejavu-fonts).
