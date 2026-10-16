# 0001 One repository for engine, desktop, CLI and iPad

**Context.** Keystone has a Rust engine, an egui desktop app, a CLI and a SwiftUI iPad app. Separate repositories would need versioned packages and manual updates.

**Decision.** One repository: libraries in `crates/`, front ends in `apps/` and `crates/keystone-app`, one CI.

**Consequences.** A change to the engine and every front end that uses it lands in one commit; CI catches a desktop change that breaks the iPad build. Requires the dependency rules in `docs/architecture.md` §3 to keep the engine free of UI code.

*2026-10-16*
