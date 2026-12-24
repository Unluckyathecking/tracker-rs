#!/bin/bash
# After a push to main, say whether a run started by hand has already passed on
# exactly these files: passed.sh WORKFLOW JOBS_THAT_MUST_HAVE_PASSED CACHES
# The last two are lists, with one entry on each line.
#
# A pull request's run does not count. It tests a merge that GitHub makes, which need
# not be the files that its record names. Any doubt means no, and then all is run.
set -uo pipefail

workflow=$1 jobs=$2 caches=$3
api=repos/$GITHUB_REPOSITORY/actions

# Only main saves caches for others, so it has to run when it needs new ones. Runs may
# have been cancelled since the last one that ended well, so compare with that one.
caches_are_kept() {
  local before
  before=$(gh api "$api/workflows/$workflow/runs?branch=main&event=push&status=success&per_page=1" \
    --jq '.workflow_runs[0].head_sha // empty') || return 1
  [ -n "$before" ] || return 1
  # In a full copy this fetch would cut the history short.
  if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
    git fetch --quiet --depth=1 origin "$before" || return 1
  fi
  git diff --quiet "$before" HEAD -- Cargo.lock '*Cargo.toml' rust-toolchain.toml \
    packaging/ffmpeg/build.sh .github || return 1
  local start count
  while read -r start; do
    count=$(gh api "$api/caches?ref=refs/heads/main&key=$start" --jq .total_count) || return 1
    [ "$count" -gt 0 ] || return 1
  done <<<"$caches"
}

all_passed_in() {
  local passed job
  passed=$(gh api "$api/runs/$1/jobs?per_page=100" \
    --jq '.jobs[] | select(.conclusion == "success") | .name') || return 1
  while read -r job; do
    grep -qxF -- "$job" <<<"$passed" || return 1
  done <<<"$jobs"
}

tree=$(git rev-parse 'HEAD^{tree}') || exit 1
runs=$(gh api "$api/workflows/$workflow/runs?event=workflow_dispatch&status=success&per_page=100" \
  --jq ".workflow_runs[] | select(.head_commit.tree_id == \"$tree\") | .id") || runs=
for run in $runs; do
  if all_passed_in "$run" && caches_are_kept; then
    echo "Run $run passed on the same files, $tree"
    echo "passed=true" >>"$GITHUB_OUTPUT"
    exit
  fi
done
echo "Nothing to rely on for $tree, so everything runs"
