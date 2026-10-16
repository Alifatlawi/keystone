# Data sources

Every table under `data/` is listed here with where it comes from and on what terms it may be
used (see the rules in [`README.md`](README.md)). A table that is not listed here is not used by
the program.

| File | Content | Source (publisher, document) | Edition / date | Licence or permission | Checked by |
|---|---|---|---|---|---|
| *(none yet)* | | | | | |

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
