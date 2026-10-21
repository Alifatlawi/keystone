# data/

Tables that Keystone reads rather than computes: section dimensions and properties, material
grades, and design- and load-code coefficients (architecture rule 5: code data are data).

| Folder | Holds | Read by |
|---|---|---|
| [`sections/`](sections/README.md) | section tables in the Keystone table format: built in only when the licence allows (today Keystone's own solid bars); producer tables (AISC, European, regional) are imported by users into their own library folder | `keystone-library` |
| [`materials/`](materials/README.md) | material grades: concrete classes, reinforcing steel and structural steel, with the standard, edition and clause of every row | `keystone-library` (`materials`) |
| [`codes/`](codes/README.md) | coefficient tables of design and load codes (seismic zones, wind speeds, factors) and the NDP sets of the Eurocodes per edition and annex | `keystone-loads`, `keystone-design` (`common::ndp`) |
| [`fonts/`](fonts/LICENSE-DejaVu.txt) | the report font (DejaVu Sans Condensed, regular and bold) with its licence; the regular face is also the desktop app's fallback font (superscripts such as cm⁴) | `keystone-report` (`fonts`), `keystone-app` (`theme`) |

`sections/` holds the built-in section tables (see its README for the format, the import of user tables and the accuracy of the computed properties); `codes/` holds the recommended NDP sets of EN 1993-1-1:2005 and EN 1992-1-1:2004; `materials/` holds the material library (EN, ACI/ASTM, SBC, ECP, BS grades; see its README).

## Rules

1. **Every table states its source, edition and licence**, in [`SOURCES.md`](SOURCES.md) and in
   the file's header (CSV: a `#` comment block; JSON: a `source` object). A table without a
   stated source is not merged.
2. **Nothing is copied from copyrighted code texts or commercial databases without written
   permission.** Section dimensions published by producers and standards bodies are generally
   facts that can be tabulated, but check the publisher's terms; values from a standard's tables
   (coefficients, maps) are entered from the code clause they come from, with that clause cited,
   and only where the licence of the standard allows it. When in doubt, ask first and record the
   answer in `SOURCES.md`.
3. **Units are SI** (N, m, Pa, kg) unless the file header says otherwise; derived properties are
   recomputed by the program and checked against the tabulated values in tests, never trusted
   blindly.
4. **Plain text formats** (CSV or JSON; TOML for small keyed parameter sets such as the NDP sets in
   `codes/`, where a comment can cite the clause of each value), one table per file, so changes
   are reviewable in a diff.
5. **Tests pin the data:** each table has a test that loads it, checks a few rows against the
   source by hand and checks derived properties against the tabulated ones.

## Adding a table

1. Put the file in the right folder with a header naming the source, edition, licence and units.
2. Add a row to `SOURCES.md`.
3. Add the loader (in `keystone-library` or the code's module) and the tests of rule 5.
