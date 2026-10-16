# 0002 Rust engine shared with a SwiftUI iPad app through UniFFI

**Context.** An iPad app could be written entirely in Swift, or reuse the Rust engine.

**Decision.** Reuse the engine (analysis, design, file format, later the session and renderer) through `crates/keystone-ffi` (UniFFI bindings); write only the iPad interface in SwiftUI.

**Consequences.** The iPad test (2026-10-16) gave results identical to the Mac on all verification models with no engine changes, and every engine feature and verification test serves both platforms. The iPad build needs Xcode and a packaging step (`apps/ipad/build-engine.sh`); developers touch two languages.

*2026-10-16*
