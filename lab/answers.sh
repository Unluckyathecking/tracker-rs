#!/bin/bash
# What a click on the sample clip means, by the number of cores ffmpeg may use, and how
# often the test in question fails.
ffmpeg -version | head -1
cargo test -p tracker-app --locked --lib --test flow --no-run || exit 1
show() { grep -E 'SUM|WHY|FOUND|NEAR|UNCLEAR|FAR|NOTHING|FRAME 20|test result'; }
for cores in $(printf '%s\n' 1 2 3 4 $(nproc) | sort -nu); do
  echo "=== $cores of $(nproc) cores"
  taskset -c 0-$((cores - 1)) cargo test -q -p tracker-app --locked --lib what_a_click -- --nocapture | show
  for round in 1 2 3; do
    echo "FLOW $(taskset -c 0-$((cores - 1)) cargo test -p tracker-app --locked --test flow points_after_it 2>&1 | grep -E '^test points|left:|right:' | tr '\n' ' ')"
  done
done
echo "=== beside the middle, all cores"
NEAR=1 cargo test -q -p tracker-app --locked --lib what_a_click -- --nocapture | grep -E 'SUM|NEAR'
