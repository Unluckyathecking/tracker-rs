set -x
export CARGO_TERM_COLOR=never
cargo test --release -q -p tracker-core --test ruler_marks -- --ignored --nocapture --test-threads=1 lab_agree 2>&1 | grep -a "AGREE\|ODD\|panick\|error" | head -150
timeout 1200 cargo test --release -q -p tracker-core --test ruler_marks -- --ignored --nocapture --test-threads=1 lab_time 2>&1 | grep -a "TIME\|panick\|error"
exit 1
