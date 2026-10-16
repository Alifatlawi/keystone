# Decision records

Short notes on choices that shape Keystone, so later work knows *why*, not only *what*. One file per decision, numbered, never rewritten: if a decision changes, add a new record that supersedes the old one.

Format: context, decision, consequences, date.

| # | Decision | Date |
|---|---|---|
| 0001 | [One repository for engine, desktop, CLI and iPad](0001-one-repository.md) | 2026-10-16 |
| 0002 | [Rust engine shared with a SwiftUI iPad app through UniFFI](0002-ipad-shared-engine.md) | 2026-10-16 |
| 0003 | [Local tests are the merge gate; CI is a background check](0003-testing-gate.md) | 2026-10-16 |
| 0004 | [Design codes are selectable by edition](0004-code-editions.md) | 2026-10-16 |
| 0005 | [Regional codes only from official documents, after permission](0005-regional-codes.md) | 2026-10-16 |
| 0006 | [Implement SBC/ECP now; permission before publishing](0006-regional-codes-before-permission.md) (supersedes 0005 timing) | 2026-10-16 |
| 0007 | [Sparse direct solver from the faer crate; the skyline stays as the reference](0007-sparse-solver-faer.md) | 2026-10-16 |
