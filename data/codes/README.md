# data/codes/

Coefficient tables of design and load codes that are data rather than formulas: seismic zone
and site factors, wind speeds and exposure coefficients, snow loads, national parameters.
One subfolder per code (for example `asce7/`, `en1998/`, `sbc301/`), matching the module that
reads it in `keystone-loads` or `keystone-design`.

Nothing is copied from a code's text: each value cites its clause or table, is used only where
the code's licence allows it, and the file has a row in [`../SOURCES.md`](../SOURCES.md); see the
rules in [`../README.md`](../README.md).

## Nationally determined parameters

Nationally determined parameters (NDPs) of the Eurocodes, stored as versioned data and embedded into `keystone-design` at build time (`crates/keystone-design/src/common/ndp.rs`).

```
data/codes/<family>/<edition>/<annex>.toml
```

| Part | Meaning | Examples |
|---|---|---|
| `<family>` | the code without edition (`CodeFamily::data_folder`) | `en1993-1-1`, `en1992-1-1` |
| `<edition>` | year of the edition | `2005`, `2004`, later `2022`, `2023` |
| `<annex>` | the NDP set: `recommended` (the values recommended in the Eurocode's NOTEs) or a National Annex, by lower-case country code | `recommended`, later `gb`, `de` |

Present sets:

| File | Values |
|---|---|
| `en1993-1-1/2005/recommended.toml` | EN 1993-1-1:2005 recommended values (γM0, γM1, γM2, LTB method, λLT,0, β, f) |
| `en1992-1-1/2004/recommended.toml` | EN 1992-1-1:2004 recommended values (γc, γs, αcc, αct, CRd,c, k1, cot θ, ν, ρw,min, As,min/As,max, θ0, λlim, and the xu/d limits) |

The recommended sets equal the built-in defaults of `Ec3Params` and `Ec2Ndp` bit for bit; the test `recommended_ndps_equal_the_built_in_defaults` checks it.

### File layout

```toml
[ndp_set]
edition = "EN 1993-1-1:2005"     # must match the folder
annex = "recommended"            # must match the file name
name = "Recommended values (no National Annex)"   # shown in the preferences
short = "recommended"            # used in "EN 1993-1-1:2005 + NDPs: recommended"
country = ""                     # ISO 3166-1 alpha-2 code of a National Annex
source = "..."                   # document, date, amendments and corrigenda the values come from
licence = "..."                  # copyright / licence of the values
revision = 1                     # raise whenever a value changes
date = "2026-10-16"              # date of this revision
notes = "..."                    # optional

[values]
# one key per field of the code's NDP type, with the clause in a comment
gamma_m0 = 1.0
```

`[values]` must contain every field of the code's NDP type and nothing else: `Ec3Ndp` (`crates/keystone-design/src/steel/en1993/params.rs`) for EN 1993-1-1, `Ec2Ndp` (`crates/keystone-design/src/concrete/en1992/params.rs`) for EN 1992-1-1. A missing or unknown key is an error, so a set never falls back silently to a built-in value. Enumerations use their Rust names (`ltb_method = "General"` or `"RolledSections"`).

### Adding a National Annex

1. **Values only from the official document.** Take every value from the published National Annex itself (for example the BSI NA to BS EN 1993-1-1, DIN EN 1993-1-1/NA), never from memory, textbooks or another program. If a value cannot be read in the document, do not add the annex: leave it out and record the open question. Regional codes follow decision 0006 (`docs/decisions/`).
2. Copy the `recommended.toml` of the same edition to `<country>.toml` (lower-case ISO code, e.g. `gb.toml`) and fill in `[ndp_set]`: `annex` equal to the file name, `name` ("UK National Annex"), `short` ("UK NA"), `country` ("GB"), `source` with the exact designation, date and amendments of the annex, and `licence`. Record only numbers and choices: do not copy text of the standard (BSI, DIN and CEN text is copyright).
3. Change each value the annex sets and cite the NA clause in the comment above it. Where the annex keeps the recommended value, keep it and say so in the comment. Where the annex sets something the Keystone NDP type cannot express (a different formula, an extra condition), stop: the code module needs the parameter first.
4. Add the file to `FILES` in `crates/keystone-design/src/common/ndp.rs` and a row to [`../SOURCES.md`](../SOURCES.md).
5. Add a test that loads the annex (`ndp::load`) and checks the values that differ from the recommended set against the document, with the clause in a comment.
6. Have a practising engineer of that country review the values before the annex is released, as for every code (roadmap, verification track).

Users choose the set in the design preferences (NDP set); its values are copied into the project's settings, where individual values can still be changed. The preferences then list the values that differ from the set, and the check sheets show the standard as "EN 1993-1-1:2005 + NDPs: recommended (modified)".

## Other code data

| File | Values | Read by |
|---|---|---|
| `aisc360/2022/listed-materials.toml` | AISC 360-22 Table A3.1: ASTM designations, permissible grades and limitations of the listed structural steels (A3.1a), per product form | `crates/keystone-design/src/steel/aisc360_22/materials.rs` (note on the 360-22 check sheets whether the material name gives a listed designation) |

The file has a `[table]` header (edition, name, source, licence, revision, date, notes) and one `[[material]]` per table row (`product`, `standard`, `grades`, `limitations`; unknown keys are refused). The test `table_a3_1_loads_with_every_product_form` checks the row count and a sample of rows against the Specification.

### Adding an edition

A new edition of a code (EN 1993-1-1:2022, ACI 318-25, …) gets its own code module and registers it in `crates/keystone-design/src/common/registry.rs`; its NDP sets go into a new `<edition>` folder here. Old editions stay (decision 0004).
