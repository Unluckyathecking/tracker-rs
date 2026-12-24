#!/bin/bash
# What a click on the sample clip means, with a varying number of cores, and how often
# the test in question fails.
set -o pipefail
ffmpeg -version | head -1
echo "cores $(nproc)"
cargo test -p tracker-app --locked --lib --test flow --no-run || exit 1
for cores in 1 2 4 $(nproc); do
  for round in 1 2; do
    echo "=== $cores cores, round $round"
    taskset -c 0-$((cores - 1)) cargo test -q -p tracker-app --locked --lib what_a_click -- --nocapture |
      grep -E 'SUM|WHY|NEAR|UNCLEAR|FAR|NOTHING|FRAME 20|test result'
  done
done
for cores in 1 2 4 $(nproc); do
  for round in 1 2 3 4 5; do
    echo "FLOW $cores cores: $(taskset -c 0-$((cores - 1)) cargo test -p tracker-app --locked --test flow points_after_it 2>&1 | grep -E '^test points|left:' | tr '\n' ' ')"
  done
done
