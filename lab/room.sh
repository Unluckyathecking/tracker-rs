#!/bin/bash
# Clicks on the sample clip, by the number of cores ffmpeg may use, and the test in question.
ffmpeg -version | head -1
git log -1 --format='RULE %h %s' HEAD^
cargo test -p tracker-app --locked --lib --test flow --no-run || exit 1
bad=0
for cores in $(printf '%s\n' 1 2 3 4 $(nproc) | sort -nu); do
  echo "=== $cores of $(nproc) cores"
  out=$(taskset -c 0-$((cores - 1)) cargo test -q -p tracker-app --locked --lib what_a_click -- --nocapture 2>&1) || bad=1
  grep -E 'ROOM|WHY|MIDDLE|panicked|left|right|test result' <<<"$out"
  for round in 1 2 3; do
    echo "FLOW $(taskset -c 0-$((cores - 1)) cargo test -p tracker-app --locked --test flow points_after_it 2>&1 | grep -E '^test points|left:|right:' | tr '\n' ' ')"
  done
done
echo "=== beside the middle, all cores"
out=$(NEAR=1 cargo test -q -p tracker-app --locked --lib what_a_click -- --nocapture 2>&1) || bad=1
grep -E 'NEAR|MIDDLE|panicked|test result' <<<"$out"
exit $bad
