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
marks tapered flanges (S, C, IPN, UPN; `tf` is then the mean thickness). `r` of an I, C, T, L or
2L shape is its root radius: the fillets become part of the shape and of its computed properties
(with sloped flanges the radius is kept for information only). The tabulated properties
are optional; axis 3 is perpendicular to the depth (major axis of an I section), angles use
geometric axes. (The rows above are invented, to show the layout.)

## Getting section tables

Until a table of the user's is installed, Define > Frame sections > **Add from library…** opens
with a **Get section tables** panel (also reached from the Name field when a producer name such as
"IPE 240" finds nothing): why producer tables are not built in, and three ways to add one:
**Import AISC Shapes Database…**, **Import a table (CSV)…** and **Save a blank template…** (a CSV
with every column explained, `keystone_library::sections::format::TEMPLATE`, with two invented
example rows), with links to the AISC download page and a European producer's catalogue (whose
terms of use apply). The panel shows the library folder; **Change…** picks another one (an office
share, for example), which is remembered in `section-library-folder.txt` next to the default
folder; **Use default** forgets it. `KEYSTONE_SECTION_LIBRARY` still takes precedence.

## Shapes typed by name (no table)

In Define > Frame sections the **Name** field lists, as you type, the sections of the installed
tables whose name matches ("w18x50", "IPE 240", "of-i 300"), the same name first, and chooses one
on a click or Enter. Names that define their whole geometry need no table and are offered as
parametric shapes (`keystone_library::sections::names`): `RHS 200x100x8` (h × b × t), `SHS 100x6`,
`CHS 168.3x8` (D × t), `Rect 300x600` (b × h, width first as for concrete beams), `FL 100x10`
(flat or plate, width along local 2), `SQ 50`, `RD 20` / `Circle 500`, `L 100x10` and
`L 120x80x10` (angles, without the root radius, which the name does not give). Numbers are in mm
in metric models and in inches (fractions allowed) in U.S. ones, unless a unit follows them.
Hollow sections get the EN 10219-2 nominal cold-formed corner radius (2·t for t ≤ 6 mm, 2.5·t up to
10 mm, 3·t above; 2·t in inches, the AISC HSS convention); hot-finished EN 10210 tubes have about
1.5·t, so edit it for those. Nothing is taken from a producer's table. A producer name with no
table installed says so and points to **Get section tables…**.

## Importing a table you are licensed to use

Define > Frame sections > **Add from library…** > **Import table…** accepts:

- **a Keystone table** (the format above), copied as it is;
- **an AISC Shapes Database export**: open `aisc-shapes-database-v16.0.xlsx` from aisc.org, save
  the "Database v16.0" sheet as CSV (UTF-8), and import it. Keystone reads the U.S. customary
  columns (the first of each repeated name): W, M, S, HP, C, MC, WT, MT, ST, L, 2L, HSS and PIPE
  (2,299 shapes in v16.0). W, HP and WT shapes get the root radius r = kdes − tf (kdes is the design
  distance from the outer face of the flange to the toe of the fillet; AISC lists k, not r); M, MT,
  the sloped-flange S, ST, C, MC shapes and angles keep plates only (their r from kdes does not
  improve the properties; angles have unmodelled toe radii). HSS and pipes use the design wall thickness `tdes` (0.93 × nominal for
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
properties (`SectionShape::properties`). Root fillets are modelled when the table gives the root
radius (`r`; AISC W, HP and WT: kdes − tf): A, I, S and Z exactly for the filleted outline, J by the
fillet junction formulas (El Darwish and Johnston as in AISC Design Guide 9 for I and tee
junctions, Roark for angle and channel junctions). Toe radii and tapered flanges are not
modelled; the corner radius of a rectangular hollow section is, when the table gives it (`r`) or
the importer knows it (AISC: 2·tdes). Measured on the whole AISC Shapes Database v16.0 (2,299
shapes; `KEYSTONE_AISC_CSV=… cargo test -p keystone-library --test aisc_accuracy -- --ignored
--nocapture`; difference = computed / tabulated − 1):

| Series | A | I33, S33, Z33 | I22, S22, Z22 | J | Use the tabulated value for |
|---|---|---|---|---|---|
| W (289), root radius kdes − tf | +0.0 % mean, 0.7 % worst | ±1.0 % | ±1.4 % | +0.1 % mean, 1.2 % worst (W40X331) | — (plates only, before the radius: A −2.7 %, I33 −4.1 %, J −3 % mean / −19 % worst) |
| WT (289), root radius kdes − tf | ±0.7 % | ±1.3 % | ±1.7 % | +0.1 % mean, 1.2 % worst | — (plates only: J −3 % mean, −18 % worst) |
| HP (22), root radius kdes − tf | +0.4 % mean, 2.3 % worst | ±2.9 % (HP8X36) | ±1.2 % | +3 % mean, +18 % worst (HP8X36; 4 above 5 %) | J of HP8X36 and HP10X42 |
| M (16), MT (14): plates only | −2 %, M3X2.9 −9 % | −2 to −3 %, M3X2.9 −10 % | ±1 % (Z22 −2.7 %) | −14 %, M3X2.9 −49 % | J; all properties of the smallest M shapes |
| S (28), ST (28): sloped flanges | −0.8 % | ±1 % (ST −4 %) | **+20 % mean, +24 % worst** (Z22 +11 %) | −20 %, −27 % worst | minor-axis properties and J |
| C (32), MC (40): sloped flanges | −0.7 % | ±1.8 % | **+12 to +34 %** (Z22 up to +16 %) | −7 to −15 % | minor-axis properties and J |
| L (137): plates only | −0.4 % | ±2.4 % (Z +3.4 %) | ±2.9 % | −4 % mean, −14 % worst (44 beyond 5 %) | J of thin angles |
| 2L (639) | −0.4 % | ±3.6 % | ±3.1 % | not tabulated | — |
| HSS rectangular (525), corner radius 2·tdes | ±0.4 % (mean −0.01 %) | I ±0.9 %, S ±0.7 %, Z ±0.5 % (HSS1-1/2X1-1/2X1/4 worst) | same | ±0.5 % | — (before the corner radius was modelled: A +3 % mean / +14 % worst, I, S, Z +6 % mean / +26 % worst, high, not conservative) |
| HSS round (189), Pipe (51) | ±0.7 %, Pipe ±3.4 % | ±1.9 %, Pipe ±3.4 % | same | ±1.7 %, Pipe ±3.2 % | — |

With r = kdes − t, angles would come out A +0.8 % mean (+3 % worst), I +0.9 %, Z up to +4 % and
J +2.9 % mean (+16 % worst): the root fillet adds about what the unmodelled toe radii take away,
so the AISC import leaves angles as plates; a table that gives an angle's `r` gets its fillet (the
library window then expects up to 4.5 %, J 17 %). Sloped-flange shapes with a fillet were worse
than without (A +3 %), which is why `r` of a sloped row is informative only.

`sections::compare::expected` holds the worst difference per family (the accuracy test fails if a
shape exceeds it; rectangular hollow sections with a corner radius: 1.5 %, `ROUNDED_TUBE`; rolled
shapes with a root radius: `expected_with_fillets`, 3 % and J 20 % for I shapes, 3 % and J 5 % for
tees). A
hollow-section table without the `r` column gives square corners and the high values of the old
row above, so add the radius: EN 10219 cold-formed tubes have ro ≈ 2t (t ≤ 6 mm), 2.5t (6–10 mm)
or 3t (t > 10 mm), EN 10210 hot-finished ones ro ≈ 1.5t (the standards' nominal values). the library window shows computed against tabulated values and marks those
more than 5 % apart. Choosing **Tabulated properties (General section)** when adding a section
uses the table's values (computed values fill what the table does not list); design checks that
need plate dimensions (steel member design) cannot run on a General section, so the default is
the dimensioned shape.
