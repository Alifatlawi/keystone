# Keystone: notes for Claude

Read [`docs/STATUS.md`](docs/STATUS.md) first: where we stopped, what is next and how we work. Then [`docs/roadmap.md`](docs/roadmap.md) (the plan per phase) and [`docs/architecture.md`](docs/architecture.md). Open questions for the engineer are in [`docs/research/open-questions.md`](docs/research/open-questions.md).

Work branch: **`phase9`** (the default branch on GitHub is `main`, which may be behind; clone with `git clone -b phase9 ...` or `git checkout phase9`).

## The project and the people

- Keystone is the owner's Rust reimplementation of a SAP2000-class structural analysis program with RFEM-6-style usability. GitHub `Alifatlawi/keystone` (public, licensed AGPL-3.0-only: see `LICENSE`). Everything pushed is public, so never commit secrets, personal data or third-party material.
- Everything is independent: our own code, wording, icons and name. No CSI or Dlubal text, icons or branding; never SAP2000's name in the product. Workflow ideas only.
- The owner (Ali) is **not a civil engineer**. His father, a practising structural engineer, is the first tester and prefers RFEM 6's UI: "SAP is perfect but the UI and the design and the drawing in the Dlubal RFEM 6 much better so can we combine them".

## Rules the owner gave

- **Research first.** Before building any user-facing engineering feature, research how RFEM 6 does it (preferred UX), how SAP2000 does it, and what practising engineers expect (standard grades, defaults, terminology). Every agent brief starts with this research step. Ship the standard libraries and defaults engineers expect. Code values only from official sources (cite clauses; ask rather than guess).
- **Not without the owner:** merging into `main` (OK needed each time), contacting authorities or companies, publishing, spending money, legal matters, changing the CI-minutes setup. Saudi SBC / Egyptian ECP only from official text; publishing them needs permission the owner handles (`docs/decisions/0006`).
- **Reference material:** the owner has API listings of two reference programs outside the repo (on the Mac: `~/Downloads/REA` for SAP2000 v26, `~/Downloads/RFEM` for RFEM 5.36). Use them only as a feature checklist in our own words (`docs/research/feature-gaps.md`). Never copy files, identifiers, internal names or signatures into the repo.
- **Commits** end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Never close the owner's open app windows.
- Keep `docs/STATUS.md`, `docs/roadmap.md` and `docs/architecture.md` current after each batch.

## How we work

- Parallel agents in their own git worktrees, about 3–6 at a time (usage limits: 7 Opus agents used a whole session limit in about an hour; keep lead replies to background notices short).
- Agent worktrees may start from `main`, not the work branch: every brief tells the agent to check `git merge-base HEAD phase9` first and rebase/reset onto `phase9` if behind.
- Agents run only clippy and the tests of the crates they change plus their new tests (`source scripts/agent-env.sh <name>` on the Mac, `source scripts/agent-env-windows.sh` on the Windows PC). The lead merges in a separate integration worktree with a compile check and targeted tests, and runs ONE full `scripts/check-baseline.sh --ui` at the end of each phase. GitHub CI is a background second check; pushing cancels a running CI run on the same branch.

## Machine notes

- The main development machine is a Mac (M3 Max). Mac-only: the screenshot baseline in `target/baseline` (local, not in git; screenshots on another OS will differ, so record a new baseline there with `scripts/check-baseline.sh --record` if needed), the "quiet mode" for night work (`taskpolicy -b`, `CARGO_BUILD_JOBS=2`, `caffeinate`; the owner sleeps near the Mac, so keep agents working quietly at night and leave the full check for when they're awake), and the Python path in `docs/STATUS.md`.
- On the Windows PC (Ryzen 5 5600, 16 GB): at most 2 agents at once, each with `source scripts/agent-env-windows.sh` (sccache, 4 build jobs, the worktree's own `target`). Smart App Control is off (it blocks cargo's build scripts). sccache shares only part of the work between worktrees on Windows (proc-macro DLLs differ per build), so reuse an agent's worktree for the next task rather than making a fresh one.
- On Windows: build the app and the installer with `powershell -ExecutionPolicy Bypass -File packaging\windows\build-installer.ps1` (needs Rust with the MSVC toolchain, Git and Inno Setup 6). The `scripts/*.sh` files need Git Bash.
- Reading GitHub Actions without the `gh` CLI: get the token from the existing git login with `printf "protocol=https\nhost=github.com\n\n" | git credential fill` (the `password=` line) and pass it only in a curl `Authorization` header to `api.github.com/repos/Alifatlawi/keystone/actions/...`. Never print it.
