#!/usr/bin/env bash
# Score the tracker at a commit that has been pushed: score.sh <commit> [aside]
# With `aside` it also prints the totals, and only those, of the clips set aside.
set -euo pipefail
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
until id=$(gh run list --workflow "Real score" --branch real-score --json databaseId,headSha \
  --jq ".[] | select(.headSha == \"$sha\") | .databaseId" 2> /dev/null) && [ -n "$id" ]; do sleep 5; done
echo "Run $id, about 7 minutes"
gh run watch "$id" --interval 20 > /dev/null
gh run view "$id" --log | sed -n 's/^.*Z SCORE //p'
gh run view "$id" --json conclusion --jq .conclusion
