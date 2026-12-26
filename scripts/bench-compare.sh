#!/usr/bin/env bash
# Compare benchmark instruction counts between a base revision and the working tree.
#
# Usage: scripts/bench-compare.sh [BASE_REF]   (default: origin/master)
#
# Needs valgrind. Installs the gungraun-runner version each tree pins in
# Cargo.lock into target/gungraun-runner, then prints a Markdown report.
set -euo pipefail

base_ref=${1:-origin/master}
root=$(git rev-parse --show-toplevel)
cd "$root"

target_dir=${CARGO_TARGET_DIR:-$root/target}
home="$target_dir/bench-compare"
runner_cache="$target_dir/gungraun-runner"
threshold=${BENCH_THRESHOLD_PCT:-1}

base_sha=$(git rev-parse --verify "$base_ref^{commit}")
head_label=$(git rev-parse --short HEAD)
if [[ -n $(git status --porcelain --untracked-files=no) ]]; then
    head_label="$head_label + local changes"
fi

runner_for() {
    local lock=$1 version
    version=$(awk '/^name = "gungraun-runner"$/ { getline; gsub(/[^0-9.]/, ""); print }' "$lock")
    [[ -n $version ]] || return 1
    local bin="$runner_cache/$version/bin/gungraun-runner"
    if [[ ! -x $bin ]]; then
        echo "Installing gungraun-runner $version" >&2
        cargo install --quiet --locked --root "$runner_cache/$version" \
            gungraun-runner --version "=$version" >&2
    fi
    echo "$bin"
}

# Each tree gets its own target dir: with a shared one, cargo checks freshness
# against the other tree's sources and can reuse a stale binary.
run_benches() {
    local dir=$1 build_dir=$2 runner=$3
    shift 3
    (cd "$dir" && GUNGRAUN_RUNNER=$runner CARGO_TARGET_DIR=$build_dir \
        cargo bench --quiet --workspace --bench '*' -- --home="$home" "$@" >&2)
}

rm -rf "$home"
base_tree=$(mktemp -d)
trap 'git worktree remove --force "$base_tree" >/dev/null 2>&1 || true' EXIT
git worktree add --quiet --detach "$base_tree" "$base_sha"

if base_runner=$(runner_for "$base_tree/Cargo.lock"); then
    echo "Benchmarking base ${base_sha:0:7}" >&2
    run_benches "$base_tree" "$target_dir/bench-base" "$base_runner" --save-baseline=base
else
    echo "Base ${base_sha:0:7} has no gungraun benchmarks; reporting head only." >&2
fi

head_runner=$(runner_for "$root/Cargo.lock")
echo "Benchmarking head $head_label" >&2
run_benches "$root" "$target_dir" "$head_runner" --baseline=base --save-summary=json

python3 "$root/scripts/bench-report.py" "$home" "${base_sha:0:7}" "$head_label" "$threshold"
