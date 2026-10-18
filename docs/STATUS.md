# Keystone: where we are and how we work

This is the hand-over note for the next working session (human or AI). Read it first, then [`roadmap.md`](roadmap.md) (the full plan with done/open items per phase) and [`architecture.md`](architecture.md) (code structure and decisions). Open questions for the engineer are in [`research/open-questions.md`](research/open-questions.md).

_Last updated: 2026-10-18 (Phase 8 coding finished; final check pending)._

## Where we stopped

- **Branch `phase8`** (pushed to GitHub). Phase 8 work happens here. `main` holds the last approved checkpoint: on 2026-10-17 the owner approved fast-forwarding `main` to `phase8` at `e392b34` (tester readiness T-A…T-K and the breadth batches; code at `90cb725`). Merge `phase8` into `main` again only with the owner's approval.
- **Tester readiness (T-A…T-K): done.** The first tester (a practising structural engineer who prefers RFEM 6) found the floor/grid input and the materials too weak; the whole track that followed is complete:
  - T-A project standards (Eurocode / US / Saudi and Egyptian as framework only) chosen in New model, driving materials, combinations, design codes, seismic mass, spectra and units; readable units everywhere (mm, cm⁴, no e-notation).
  - T-B material library; T-C section tables flow, type-ahead names, section drawing, root-radius fillets; T-D floors and the RFEM-style grid table (labels, spacings, "3*6, 7.5" patterns, rotated and cylindrical grids); T-E combinations; T-F load input windows; T-G support and hinge types, partial fixity, cracked-stiffness presets; T-H dynamics (modes to a mass target, mass presets, EC8 spectra); T-I design inputs (cover, imperfections); T-J results display (labels with units, extremes, Σ loads = Σ reactions, results tree); T-K OK/Cancel/Apply in every editor and EN or SAP terminology per project standard.
- **Phase 8 breadth done since then:** snow loads (EN 1991-1-3, ASCE 7-22, many roof shapes), seismic and wind completion (ASCE 7-22 rules, EN δ, roof pressures, ASCE Ch. 28 envelope), free and partial surface loads, strain and lack-of-fit loads, tapered members (exact element, PCA tables reproduced), Section Designer (polygons, FE torsion/warping), DXF background layers with tracing, dimensions and a measure tool, lasso/polygon selection, find by label, colour by group, similar floors for select/assign, a fix bundle (shell drilling torque leak, review weight modifiers, AISC Pns = Fy·Ae).
- **Batch 8 (Phase 8 rest, part 1) merged:** ASCE Cs Method 1, Type 1 strength criterion, Ev cap, EN T1 = 2√d, Ch. 28 roof zones, EN friction; floor load areas table, linear floor loads, Disconnect for generated loads, storey copy with loads, level insert; joint patterns, shell strain/gradient loads, list member loads, free-load rotation/moments, free loads table; curved frames, rectangular areas, work planes on grids, quick draw on rotated grids; group lock, current group, joints coloured by group, selection shapes, named modifier sets, reactions in joint local axes; AISC H3 torsion, H2 any shape, E6, storey Δ2nd/Δ1st and B2; ACI/EN T and L beams, concrete member sets, ACI sway magnification, EN nominal stiffness.
- **Last full check (at `249fef4`):** 1,494 tests pass; the verification models' analysis and design outputs match the baseline; 378 screenshots recorded as the baseline in `target/baseline` (local only, not in git).
- **Phase 8 coding is finished (2026-10-18).** Batches 9 and 10 (10 agents) are done. 9 of them are merged into `phase8` at `9311027` (pushed), each with a compile check and the tests of the touched crates:
  - constraints/springs (joint loads in joint local axes, rotational line springs, spring forces in results, Auto constraint axes, mesh joints joining constraints);
  - building tools (storey drift at the centre of mass, centres of rigidity of flexible storeys, rigid floors in vertical cuts, result lines along slabs);
  - openings/meshing/tapered (Openings table and groups, copy/mirror with areas, opening loads, curved and circular area edges, tapered sections in tables);
  - seismic (spectrum scaled to the static base shear, accidental torsion in spectrum cases, user coefficient and user storey forces);
  - live loads (live load reduction ASCE 7-22 / EN 1991-1-1, pattern (skip) live loading);
  - slabs/walls (ribbed, waffle and hollow-block slab sections with orthotropic shells; line supports and line hinges on area edges);
  - snow extras (EN overhang and snow guards, ASCE domes, varying snow on load areas);
  - user coordinate systems for loads and inclined grids.
- **Not yet merged:** earth and water pressure generator — local branch `worktree-agent-a657c27024f0e09e3` (last commit `d5dffad`, based on `65e1ce2`), backed up on GitHub as `wip/phase8-earth-pressure`. Its report: Define › Earth and water pressure…, new `AreaLoadKind::ZProfile`, `LoadOwner::Earth`, `Model::earth`; open question 34 must be renumbered on merge (last is 37).
- **What is left to close Phase 8 (do these next, in order):**
  1. Merge the earth pressure branch into an integration worktree (`../Keystone-integrate`, branch `integrate-b9`, or a fresh one from `phase8`), resolve conflicts keeping both sides, `cargo check --workspace --all-targets`, tests of core/solver/loads/session/app.
  2. Run the ONE full check of the phase: `KEYSTONE_BASELINE=<main repo>/target/baseline scripts/check-baseline.sh --ui` (about 45 min; a run was started at `9311027` when the session closed and may not have finished). Fix failures. Review the screenshot differences (most will be new rows/columns/menu items; several agents listed the expected ones in their reports: constraints_02/04, building_04/05, openings_02–09, selection_07, te_11, snow windows, seismic windows, dyn_06, grid windows, Define/Draw/Assign/Design menus). Then record the run's outputs as the new baseline (copy `shots`, `cli`, `now.txt` → `tests.txt`, `ui_now.txt` → `ui_tests.txt`, commit hash into `target/baseline`).
  3. Fast-forward `phase8`, push, update this file and the roadmap; delete the GitHub branch `wip/phase8-earth-pressure` (the owner runs branch deletions himself; the auto-mode classifier blocks them) and remove the old agent worktrees/branches under `.claude/worktrees`.
  4. Ask the owner before merging `phase8` into `main` (he runs `! git -C ~/Developer/Keystone push origin origin/phase8:refs/heads/main` if the classifier blocks it).
  5. **Windows test build for the tester** (the owner wants it right after Phase 8): push `phase8` to `windows-build`, download the `Keystone-windows` artifact (see "Windows test builds" below).
- **Then Phase 9** (reports, file exchange, Python API, wall pier/spandrel forces, …). Suggested order after that: the core of Phase 12 (SBC/ECP once the documents exist, shear walls, slab design, footings), then Phase 13 (installers, selling), Phases 10–11 later.

## What is next (in order)

1. **Optional now:** a Windows test build for the tester (only when the owner asks; see below).
2. **Rest of Phase 8** — the open `[ ]` items in `roadmap.md` Phase 8 (EN multispan wind, floor-load table/disconnect, joint patterns, curved frames/rectangular areas, constraints extras, group lock / current group, floors extras, building tools extras). None blocks Phase 9.
3. **Phase 9:** results extras, live report editor (PDF/Word), tables export, DXF/IFC exchange, SAP2000 `.s2k` import, Python API, workbench extras.
4. Phases 10–13 as in the roadmap. SBC/ECP need the official documents first (see open questions).

## How we work (agreed with the owner)

- **Since 2026-10-18 (owner's choice, for speed):** agents only code and run their targeted tests; the lead merges each agent with a compile check and the tests of the touched crates, and runs the ONE full `check-baseline.sh --ui` at the end of each phase (not per batch). Up to ~6 agents at once; when a usage limit stops them, the owner logs in with another account and the agents are resumed.
- **Agent worktrees may start from `main`, not `phase8`:** every brief must tell the agent to check `git merge-base HEAD phase8` first and `git reset --hard phase8` if its worktree is behind. Keep `main` close to `phase8` (with the owner's OK) to avoid it.
- **Reference material:** the owner keeps API listings of two reference programs outside the repo (`~/Downloads/REA`, `~/Downloads/RFEM`). Use them only as a feature checklist in our own words (see `research/feature-gaps.md`); never copy files, identifiers or internal names into the repo.

- **Owner:** Ali (GitHub `Alifatlawi`, repo `Alifatlawi/keystone`, private). Not a civil engineer; his father, a practising structural engineer who prefers RFEM 6's UI ("SAP is perfect but the UI and the design and the drawing in the Dlubal RFEM 6 much better"), is the first tester.
- **Goal:** SAP2000-class analysis with RFEM-6-style usability, built independently: original code, wording, icons and visuals; no CSI or Dlubal text, icons or branding; never use SAP2000's name in the product.
- **Research first:** every feature starts with research on how RFEM 6 and SAP2000 do it and what engineers expect, and code values come from official sources only (cite clauses; refuse or ask for input rather than guess). Saudi SBC and Egyptian ECP: implement only from official text; permission from the SBC committee and HBRC is a release blocker the owner handles.
- **Parallel agents:** the lead (AI) runs batches of about 4–6 agents (Opus for anything needing depth), each in its own git worktree with a research-first brief, then merges them in an integration worktree.
  - Agents: `source scripts/agent-env.sh <name>` (sccache, own target dir), run **only** clippy and tests of the crates they change plus their new tests — no workspace suite, no GPU screenshot tests.
  - Lead, once per batch after merging: `scripts/check-baseline.sh --ui` (clippy, all workspace tests, CLI outputs of the verification models vs the baseline, all screenshots vs the baseline); `--ui <test files>` checks a subset. Review differences, check agents' hand values, fix integration bugs, then `--record`-equivalent (copy the run's outputs to `target/baseline`), fast-forward `phase8`, push. At the end of a phase, a full check before `main`.
  - The practical limit is the Mac's CPU (M3 Max): about 5–7 compiling agents. The owner has several paid accounts: when agents stop at a usage limit, the owner logs in again and the agents are resumed.
- **Testing:** local checks are the merge gate; GitHub CI is a background second check (don't wait for it). Pushing cancels a running CI run on the same branch.
- **Not without the owner:** contacting authorities or companies, publishing, spending money, legal matters, merging into `main`, changing the CI-minutes setup.
- **Windows test builds:** only when the owner asks. Push `phase8` to the `windows-build` branch (`.github/workflows/windows-build.yml`), cancel the duplicate CI run, download the `Keystone-windows` artifact.
- **Commits** end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Practical notes

- Rust via rustup: `export PATH="$HOME/.cargo/bin:$PATH"`. Dev/test builds use `[profile.dev] opt-level = 1` (tests ~10× faster).
- Screenshot comparison needs Python with PIL: `/Library/Frameworks/Python.framework/Versions/3.12/bin/python3`.
- After a disk clean-up (2026-10-17) all build folders and the sccache cache were deleted; the first build takes a few minutes longer. `target/baseline` was kept — if it is ever lost, record a new one with `scripts/check-baseline.sh --record` on a reviewed commit.
- macOS scans new test binaries (XProtect), which slows test runs; adding Terminal to System Settings › Privacy & Security › Developer Tools avoids it (owner's decision).
