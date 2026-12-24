#!/usr/bin/env bash
# Test and build this example inside the tracker in the folder given.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$1"
rm -rf crates/cli/examples/real_clips
mkdir -p crates/cli/examples
cp -R "$here" crates/cli/examples/
if grep -q 'pub slid:' crates/core/src/follow.rs; then export RUSTFLAGS='--cfg can_slide'; fi
cargo test --release --locked -p tracker-cli --example real_clips
cargo build --release --locked -p tracker-cli --example real_clips
