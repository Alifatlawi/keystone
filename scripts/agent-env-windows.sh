# Build environment for parallel agents (and local work) on the Windows PC,
# in Git Bash. The Mac keeps using scripts/agent-env.sh.
#
#   source scripts/agent-env-windows.sh
#
# - sccache caches compiled crates across all worktrees, so dependencies and
#   unchanged crates compile once instead of once per agent;
# - each agent builds into its own worktree's target folder (cargo's default).
#   CARGO_TARGET_DIR is deliberately not set: sccache puts CARGO_* variables
#   in its cache key, so a different value per agent means no cache sharing;
# - build jobs are capped for two agents side by side on 6 cores / 16 GB.
export PATH="$HOME/.cargo/bin:$PATH"
# The real Python (with PIL, for check-baseline.sh) before the Microsoft Store stubs.
for _d in "$(cygpath -u "$LOCALAPPDATA")"/Programs/Python/Python3*; do
    [ -x "$_d/python.exe" ] && export PATH="$_d:$_d/Scripts:$PATH" && break
done
unset _d
# winget installs sccache in its own package folder; shells opened before the
# install don't have it on PATH yet.
if ! command -v sccache >/dev/null 2>&1; then
    for _d in "$(cygpath -u "$LOCALAPPDATA")"/Microsoft/WinGet/Packages/Mozilla.sccache_*/sccache-*; do
        [ -x "$_d/sccache.exe" ] && export PATH="$_d:$PATH" && break
    done
    unset _d
fi
if command -v sccache >/dev/null 2>&1; then
    export RUSTC_WRAPPER=sccache
    export SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-20G}"
    # sccache cannot cache incremental builds.
    export CARGO_INCREMENTAL=0
fi
unset CARGO_TARGET_DIR
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
