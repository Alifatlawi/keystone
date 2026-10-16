# 0003 Local tests are the merge gate; CI is a background check

**Context.** A full GitHub run (Linux, Windows, macOS GPU screenshots) takes about 40 minutes; the development Mac (M3 Max) runs everything in a few minutes.

**Decision.** Before every merge: clippy, all workspace tests and the GPU screenshot tests locally (and `scripts/check-baseline.sh` during refactors). GitHub CI runs on every push as a second check; its failures are fixed when they appear, without blocking work.

**Consequences.** Faster iteration; Windows-specific problems (e.g. line endings) can surface after a merge and are fixed then. Open question: limit macOS/Windows CI jobs to `main` and manual runs to save free CI minutes.

*2026-10-16*
