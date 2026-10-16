# data/materials/

The material library: concrete strength classes, reinforcing steel grades and structural steel
grades, each row with the standard, edition and table or clause its values come from. Read by
`keystone-library` (`keystone_library::materials`, embedded at build time) and offered in the app
under Define › Materials › Add from library… and as the starting materials of new models.

| File | Holds |
|---|---|
| `concrete.csv` | EN 1992-1-1 C12/15 … C90/105 (Table 3.1); ACI 318 normal-weight concrete by f'c (2500–10000 psi, 17–60 MPa; Ec from 19.2.2.1); SBC 304 (as ACI 318, not yet checked); ECP 203 by cube strength fcu (to be confirmed) |
| `reinforcing-steel.csv` | EN 1992-1-1 B500A/B/C (Annex C), BS 4449 B500A/B/C, ASTM A615 / A615M and A706 / A706M, ECP 203 grades (2007 designations) and ES 262-2 B500DWR (to be confirmed), TS 708 B420C |
| `structural-steel.csv` | EN 10025-2/-3/-4, EN 10210-1 and EN 10219-1 grades with EN 1993-1-1 Table 3.1 values; ASTM A36, A992, A572 Gr 50, A500 Gr B/C, A53 Gr B, A1085 |
| `structural-steel-thickness.csv` | fy and fu by element thickness: EN 1993-1-1 Table 3.1 ranges (`design`, the default) and EN 10025-2 ReH/Rm ranges (`product`, for National Annexes that use the product standard) |

Lightweight concrete, aluminium, timber, prestressing steel and stainless steel are not in the
library yet; users define them as custom materials.

## Format

A `#` header block, then one CSV table:

```
# keystone-material-table: 1
# kind: concrete | rebar | structural-steel | thickness
# title: …
# licence: …            (required)
# units: …  columns: …  status: …   (documentation)
id,region,standard,edition,source,grade,name,units,status,…
```

- **Every row** names its `standard`, `edition` and `source` (table or clause), so a value can be
  traced without the header.
- `units` per row: `MPa` (stresses and E in MPa, unit weight kN/m³, density kg/m³, α in 10⁻⁶/K,
  thickness mm) or `psi` / `ksi` (stresses in that unit, unit weight lbf/ft³, density lb/ft³, α in
  10⁻⁶/°F, thickness in). US grades are kept in the units the standard defines them in, so 50 ksi
  stays exactly 50 ksi.
- Strains (`eps_*`) are in ‰. Weight and density are separate columns (codes round them separately);
  the loader checks that they describe the same material within 5 %.
- `status`: `verified` (read in the cited standard or a public copy of it), `secondary` (checked
  against published summaries: producer data, technical notes), `derived` (the strength is the
  grade's; E and the strain limits come from the code's formulas), `as-parent` (taken to equal the
  parent code, e.g. SBC 304 as ACI 318, differences not checked), `to-confirm` (to be confirmed from
  the standard before it is relied on). The app shows the status beside every grade.
- `fc` is the cylinder strength the ACI and EN checks use (ACI f'c, EN fck); `fc_cube` the cube
  strength (EN fck,cube, ECP fcu). An ECP row has no `fc`: the ACI and EN checks refuse it until
  the user enters a cylinder strength.
- Structural steel rows give fy and fu of the thinnest range; the thickness file adds the other
  ranges. The EN 1993-1-1 check uses the range of the section's thickest element when the
  material still has the library's fy and fu.

Each file has a row in [`../SOURCES.md`](../SOURCES.md); the tests in
`crates/keystone-library/tests/materials.rs` parse every row and check the tabulated values against
the code formulas (EN 1992-1-1 Table 3.1, ACI 318 19.2.2.1) and a few rows by hand.
