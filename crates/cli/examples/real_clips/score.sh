#!/usr/bin/env bash
# Score the tracker at a commit that has been pushed: score.sh <commit> [aside]
# With `aside` it also prints the totals, and only those, of the clips set aside.
# RUNS names the file that lists the runs.
set -euo pipefail
: "${RUNS:?Say which file lists the runs.}"
cd "$(dirname "$0")"
[ "$(git branch --show-current)" = real-score ] || { echo "Run this on the branch real-score."; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "There are changes to commit first."; exit 1; }
commit=$(git rev-parse --verify "$1^{commit}")
case "${2-}" in "" | aside) ;; *) echo "The second word can only be aside."; exit 1 ;; esac
echo "$commit ${2-}" > commit.txt
git add commit.txt
git commit --quiet --allow-empty -m "test: score ${commit:0:7}"
git push --quiet origin real-score
sha=$(git rev-parse HEAD)
# Asking GitHub again and again gets the login refused, so wait on a list that something
# else keeps up to date: run, branch, commit, workflow, status, conclusion, with tabs.
echo "Pushed $sha. A run takes about 7 minutes."
row() { awk -F '\t' -v sha="$sha" '$4 == "Real score" && $5 == "completed" && index(sha, $3) == 1 { print $1, $6; exit }' "$RUNS" 2> /dev/null || true; }
until read -r id conclusion < <(row); do sleep 30; done
gh run view "$id" --log | sed -n 's/^.*Z SCORE //p'
echo "$conclusion"
