# Data sources

Every table under `data/` is listed here with where it comes from and on what terms it may be
used (see the rules in [`README.md`](README.md)). A table that is not listed here is not used by
the program.

| File | Content | Source (publisher, document) | Edition / date | Licence or permission | Checked by |
|---|---|---|---|---|---|
| `codes/en1993-1-1/2005/recommended.toml` | EN 1993-1-1 NDPs, recommended values (γM0, γM1, γM2, LTB method, λLT,0, β, f) | CEN, EN 1993-1-1:2005 + AC:2009, NOTEs to 6.1(1), 6.3.2.3(1), (2) | 2005 (data revision 1, 2026-10-16) | parameter values only, entered from the cited clauses; no text reproduced | equal to the former built-in defaults (test `recommended_ndps_equal_the_built_in_defaults`); engineer review pending |
| `codes/en1992-1-1/2004/recommended.toml` | EN 1992-1-1 NDPs, recommended values (γc, γs, αcc, αct, CRd,c, k1, cot θ, ν, ρw,min, As limits, θ0, λlim) and the xu/d limits of 5.6.3(2) | CEN, EN 1992-1-1:2004 + AC:2010, NOTEs to the clauses cited in the file | 2004 (data revision 1, 2026-10-16) | parameter values only, entered from the cited clauses; no text reproduced | equal to the former built-in defaults (same test); engineer review pending |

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
