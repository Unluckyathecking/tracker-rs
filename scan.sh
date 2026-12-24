pip install --quiet numpy
sudo apt-get update -qq && sudo apt-get install -y -qq ffmpeg > /dev/null
cargo build -q --release -p tracker-cli 2>&1 | tail -5; ls -la target/release/opt-track
nproc; time python3 note.py
exit 1
