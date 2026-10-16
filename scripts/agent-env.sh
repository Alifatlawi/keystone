# Build environment for parallel agents (and local work) on the development Mac.
#
#   source scripts/agent-env.sh <short-agent-name>
#
# - sccache caches compiled crates across all worktrees, so dependencies and
#   unchanged crates compile once instead of once per agent;
# - each agent keeps its own target directory (a shared one mixes worktrees);
# - build jobs are capped so several agents can run side by side.
export PATH="$HOME/.cargo/bin:$PATH"
if command -v sccache >/dev/null 2>&1; then
    export RUSTC_WRAPPER=sccache
    export SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-40G}"
    # sccache cannot cache incremental builds.
    export CARGO_INCREMENTAL=0
fi
export CARGO_TARGET_DIR="${KEYSTONE_ROOT:-/Users/blg-bc-018/Developer/Keystone}/target/agent-${1:-local}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
