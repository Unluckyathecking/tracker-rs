# Contributing

Help is welcome, and it need not be code. A clear report of a clip that does not track is worth a lot.

For anything bigger than a small fix, open an idea first. Someone may already be working on it.

## Building and testing

You need [Rust](https://rustup.rs) and ffmpeg 4.4 or later. The tests use ffmpeg to make and read clips, and some of them need an ffmpeg that can write HEVC, VP8 and VP9. The packages below can.

| System | Install first |
| --- | --- |
| Windows | `choco install ffmpeg` with [Chocolatey](https://chocolatey.org/install), and the C++ build tools that the Rust installer offers |
| macOS | `xcode-select --install`, then `brew install ffmpeg` |
| Ubuntu | `sudo apt-get install build-essential pkg-config ffmpeg libwayland-dev` |

If ffmpeg is somewhere unusual, set `TRACKER_FFMPEG` to its full path. Then:

```
git clone https://github.com/Unluckyathecking/tracker-rs.git
cd tracker-rs
rustup toolchain install
cargo test --workspace --locked
```

The third line fetches the version of Rust in `rust-toolchain.toml`. Building and testing take several minutes. Before you send a change, also run what our checks run:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

The library must build for browsers too. If you changed `crates/core` or `crates/web`:

```
rustup target add wasm32-unknown-unknown
cargo clippy -p tracker-core -p tracker-web --target wasm32-unknown-unknown --locked -- -D warnings
cargo build -p tracker-core -p tracker-web --target wasm32-unknown-unknown --locked
```

To open the window:

```
cargo run --release -p tracker-app
```

On Linux the window does not open yet on desktops that use Wayland, which Ubuntu does by default.

To try the command line, make a sample clip. It shows a thrown ball drawn by the computer, which is much easier to follow than a filmed one:

```
cargo run --release -p tracker-cli -- demo throw.mp4
```

It then suggests a command that follows the ball. Type `cargo run --release -p tracker-cli --` in place of `opt-track`.

The website has [its own instructions](site/README.md). [ARCHITECTURE.md](docs/ARCHITECTURE.md) shows where things go, with a worked example.

## A good pull request

- **One idea.** Two fixes are two pull requests.
- **Small.** Under about 600 changed lines, tests included.
- **A test that failed first.** Write it, see it fail, then make it pass. Check against something known independently, such as a formula or a made-up scene, and not against what the program printed.
- **Honest numbers.** If a result is doubtful, return an error or a note that a student would understand. Never loosen a check to make it pass.
- **Plain words** in anything a user might read.

A new dependency needs a reason and one of the licences allowed in `deny.toml`.

## Test clips

Make clips up instead of filming them. Then the true motion is known, the repository stays small, and nobody's face or home ends up in public. `synth::Scene` draws a marked ball wherever you put it, and `video::encode` turns the pictures into a file. [`tracking_physics.rs`](crates/core/tests/tracking_physics.rs) does both. Do not commit video files.

## Whose code it is

By sending a change you agree that it is yours to give, and that it is shared under the same [MIT licence](LICENSE) as the rest.

**Never copy from the source code of Tracker by Open Source Physics**, and do not translate it into Rust. It is under the GPL, which does not allow its code to be passed on under the MIT licence. Its public help pages are fine to read. For methods, use textbooks and papers, and name them in a comment.

## Being decent

Be kind, be patient with beginners, and argue about the work and not the person. Many people here may be at school. Comments that insult or harass anyone will be removed. You can also [report them to GitHub](https://docs.github.com/en/communities/maintaining-your-safety-on-github/reporting-abuse-or-spam).
