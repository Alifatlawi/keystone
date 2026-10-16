# data/sections/

Section tables read by `keystone-library` (`keystone_library::sections`). Each file states its
source, edition, licence and units in its header and has a row in [`../SOURCES.md`](../SOURCES.md);
see the rules in [`../README.md`](../README.md).

| Folder | Table | Entries |
|---|---|---|
| [`bars/`](bars/keystone-bars.csv) | Solid bars (Keystone's own sizes and formulas) | 112: RD 10–100, SQ 10–100, FL 20x5–200x25 |

**No producer or standards table is built in** (AISC, EN 10365 / EN 10210 / EN 10219 profiles,
regional tables): their terms do not clearly allow redistribution in a commercial program. The
findings and the open questions are in [`../SOURCES.md`](../SOURCES.md). Users import the tables
they are licensed to use (below).

## The table format

CSV with a `#` header block; the full description is in
`crates/keystone-library/src/sections/format.rs`.

```text
# keystone-section-table: 1
# title: My office sections
# source: <publisher, document>
# edition: <version or date>
# licence: <terms under which you use it>
# url: <where it comes from>
# length_unit: mm            (mm, cm, m, in, ft; areas, moduli and inertias use its powers)
# mass_unit: kg/m            (kg/m or lb/ft)
series,name,shape,d,bf,tf,tw,t,od,s,r,sloped,mass,A,I33,I22,J,S33,S22,Z33,Z22
MY-I,MY-I 300,I,300,150,10.7,7.1,,,,15,,,5381,,,,,,,
MY-L,MY-L 100x75x8,L,100,75,,,8,,,,,,,,,,,,,
```

`shape` codes: `I` (I/H), `C` (channel), `T` (tee), `L` (angle: `d` vertical leg, `bf`
horizontal leg, `t`), `2L` (double angle: `d` back-to-back leg, `bf` outstanding leg, `t`, `s`
gap), `RHS` (`d`, `bf`, `t`, and `r` the outside corner radius: blank = square corners), `CHS` (`od`, `t`), `RECT` (`d`, `bf`), `ROUND` (`od`). `sloped` = 1
marks tapered flanges (S, C, IPN, UPN; `tf` is then the mean thickness). The tabulated properties
are optional; axis 3 is perpendicular to the depth (major axis of an I section), angles use
geometric axes. (The rows above are invented, to show the layout.)

## Importing a table you are licensed to use

Define > Frame sections > **Add from library…** > **Import table…** accepts:

- **a Keystone table** (the format above), copied as it is;
- **an AISC Shapes Database export**: open `aisc-shapes-database-v16.0.xlsx` from aisc.org, save
  the "Database v16.0" sheet as CSV (UTF-8), and import it. Keystone reads the U.S. customary
  columns (the first of each repeated name): W, M, S, HP, C, MC, WT, MT, ST, L, 2L, HSS and PIPE
  (2,299 shapes in v16.0). HSS and pipes use the design wall thickness `tdes` (0.93 × nominal for
  ASTM A500 ERW tubes, as AISC 360-16 B4.2 prescribes; the database tabulates it), and rectangular
  HSS get an outside corner radius of 2·tdes, the radius AISC computes its tabulated properties with
  (Steel Tube Institute, "Hollow structural sections" FAQ; the database does not list the radius);
- **a plain CSV** with the columns above and no header block: the import window asks for the
  title, source, edition, licence and units.

The converted table is saved in your section library folder, where you can also put Keystone
tables by hand: `~/Library/Application Support/Keystone/Sections` on macOS, `%APPDATA%\Keystone\Sections`
on Windows, `$XDG_DATA_HOME/keystone/sections` elsewhere, or the folder named by
`KEYSTONE_SECTION_LIBRARY`. Every `*.csv` table there appears in the library window.

## Accuracy of the computed properties

A section added from the library uses its nominal plate dimensions, and Keystone computes its
properties (`SectionShape::properties`). Root fillets, toe radii and tapered flanges are not
modelled; the corner radius of a rectangular hollow section is, when the table gives it (`r`) or
the importer knows it (AISC: 2·tdes). Measured on the whole AISC Shapes Database v16.0 (2,299
shapes; `KEYSTONE_AISC_CSV=… cargo test -p keystone-library --test aisc_accuracy -- --ignored
--nocapture`; difference = computed / tabulated − 1):

| Series | A | I33, S33, Z33 | I22, S22, Z22 | J | Use the tabulated value for |
|---|---|---|---|---|---|
| W (289) | −0.9 % mean, −2.7 % worst | −1.1 % mean, −4.1 % worst | ±1.4 % | −3 % mean, −19 % worst (120 shapes beyond 5 %) | J when torsion or lateral-torsional buckling governs |
| HP (22), M (16) | −2 %, M3X2.9 −9 % | −2 to −3 %, M3X2.9 −10 % | ±1 % (Z22 −2.7 %) | −14 %, M3X2.9 −49 % | J; all properties of the smallest M shapes |
| S (28), ST (28): sloped flanges | −0.8 % | ±1 % (ST −4 %) | **+20 % mean, +24 % worst** (Z22 +11 %) | −20 %, −27 % worst | minor-axis properties and J |
| C (32), MC (40): sloped flanges | −0.7 % | ±1.8 % | **+12 to +34 %** (Z22 up to +16 %) | −7 to −15 % | minor-axis properties and J |
| WT (289), MT (14) | −0.9 %, MT −4.7 % worst | ±1.7 % (Z33 MT −2.1 %) | ±1.6 % | −3 % mean, −29 % worst | J |
| L (137) | −0.4 % | ±2.4 % (Z +3.4 %) | ±2.9 % | −4 % mean, −14 % worst (44 beyond 5 %) | J of thin angles |
| 2L (639) | −0.4 % | ±3.6 % | ±3.1 % | not tabulated | — |
| HSS rectangular (525), corner radius 2·tdes | ±0.4 % (mean −0.01 %) | I ±0.9 %, S ±0.7 %, Z ±0.5 % (HSS1-1/2X1-1/2X1/4 worst) | same | ±0.5 % | — (before the corner radius was modelled: A +3 % mean / +14 % worst, I, S, Z +6 % mean / +26 % worst, high, not conservative) |
| HSS round (189), Pipe (51) | ±0.7 %, Pipe ±3.4 % | ±1.9 %, Pipe ±3.4 % | same | ±1.7 %, Pipe ±3.2 % | — |

`sections::compare::expected` holds the worst difference per family (the accuracy test fails if a
shape exceeds it; rectangular hollow sections with a corner radius: 1.5 %, `ROUNDED_TUBE`). A
hollow-section table without the `r` column gives square corners and the high values of the old
row above, so add the radius: EN 10219 cold-formed tubes have ro ≈ 2t (t ≤ 6 mm), 2.5t (6–10 mm)
or 3t (t > 10 mm), EN 10210 hot-finished ones ro ≈ 1.5t (the standards' nominal values). the library window shows computed against tabulated values and marks those
more than 5 % apart. Choosing **Tabulated properties (General section)** when adding a section
uses the table's values (computed values fill what the table does not list); design checks that
need plate dimensions (steel member design) cannot run on a General section, so the default is
the dimensioned shape.
