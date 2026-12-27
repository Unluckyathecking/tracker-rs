# Contributing

Help is welcome: a bug report, a fix, a test clip described in code, or a new tool. For anything large, open an issue first, so that nobody does work that cannot go in. [PLAN.md](docs/PLAN.md) and [FEATURES.md](docs/FEATURES.md) say what is planned, and [ARCHITECTURE.md](docs/ARCHITECTURE.md) shows how the code fits together.

## Build and test

You need [Rust](https://rustup.rs), which fetches the right version by itself, and ffmpeg.

| System | Install first |
| --- | --- |
| Ubuntu, Debian | `sudo apt install build-essential pkg-config ffmpeg libwayland-dev` |
| macOS | `xcode-select --install`, then `brew install ffmpeg` |
| Windows | [Visual Studio build tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with C++, then `choco install ffmpeg` |

The program uses the ffmpeg named by `TRACKER_FFMPEG`, or else the one on your `PATH`.

```
cargo run -p tracker-app                     # the window
cargo run -p tracker-cli -- demo throw.mp4   # the command, making a sample clip
```

Before you open a pull request, run these and the tests of what you changed:

```
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p tracker-core --locked fit      # every test with "fit" in its name
cargo test -p tracker-app --locked --test tape
```

`cargo test --workspace --locked` runs everything, which takes long the first time. CI does that on Linux, Windows and macOS. A change to the core must also build for a browser:

```
rustup target add wasm32-unknown-unknown
cargo clippy -p tracker-core -p tracker-web --target wasm32-unknown-unknown --locked -- -D warnings
```

The website has [its own guide](site/README.md).

## Rules

- **Open pull requests as drafts**, and mark them ready when CI is green.
- **Keep each change small.** One change to a pull request. Moving code and changing what it does go into separate ones.
- **Keep the modules in order.** `crates/core/tests/modules.rs` fails if a module uses one that comes after it in [ARCHITECTURE.md](docs/ARCHITECTURE.md), or if a tool is named outside its folder.
- **Test what you change.** A fix comes with a test that fails without it. The best tests make up a motion whose true values are known and compare.
- **Never weaken a test to make it pass.** Do not widen a tolerance, remove a case or ignore a test. If you think that a test is wrong, say why in the pull request and change it there on its own.
- **No LGPL or GPL code**, neither copied, translated nor linked, as the program is under the MIT licence. That includes the original Tracker program, which is GPL. ffmpeg stays a separate program. CI checks the licences of the packages we use. Ask before adding one.
- **Say how sure a number is**, and what its ± leaves out. If the program is unsure, it says so and does not guess.
- **No clips, names or places of real people.** Everything here is public. Tests draw their own clips with `synth`.
- **Use plain words**, in the program and in the code.

By contributing you agree that your work is under the [MIT licence](LICENSE).

## Where to add things

"New" files are yours alone. The others are shared, so change as little there as you can. The compiler points out most places that you forget. The notes say where it cannot.

### A tool

A tool is something behind the "Tools" button, such as the tape measure. It can draw on the video, add a dashed line to the graph, show a panel and add columns to the table. It can also have the graph while it is in use.

- New: `crates/app/src/tools/<name>/mod.rs` and `model.rs`, and `crates/app/tests/<name>.rs`.
- Change: `crates/app/src/tools/mod.rs`, with one `mod` line and one line in `all`. The top of that file explains each step.

### A practical

A practical leads a student from the clip to one result, such as `g` from a pendulum. "Guided practical" shows every one in the list, so nothing changes in the window.

- New: `crates/core/src/practicals/<name>.rs`, with one `PRACTICAL`. `spring.rs` is the shortest to copy, and `Practical` in `practicals.rs` explains each part.
- Change: `crates/core/src/practicals.rs`, with a `mod` line and a name in `ALL`. The `key` goes into saved projects, so it can never change.

The file holds the words for each step, the curves that fit, the number to read from the curve, one value to type if one is needed, and the formula. The fit and every ± are worked out for you. What the formula leaves out goes into `check`: say how far off the result can be, and "agrees" is not said when that could change the answer. If nobody can tell how far, set `is_unsure`, and nothing is compared. Use your own words, not those of an exam board.

The tests in `crates/core/src/practicals/tests.rs` go through the list. Add a made-up clip with a known answer to `crates/core/tests/practicals.rs`.

### A fitted curve

This is for a curve built into the program.

- New: `crates/core/src/fit/<name>.rs`, with one `SHAPE`. `line.rs` is the shortest to copy, and `Shape` in `shape.rs` explains each part.
- Change: `crates/core/src/fit.rs`, with a `mod` line and a line in `curves!`. The name in that line goes into saved projects, so it can never change.

The command line, the window and the reports take their words from there, and the solver finds the slopes from the values. For where it starts, a sum of fixed shapes needs one call of `linear`. If it works better with another form of a parameter, as with a period, give both ways in `forms`, as `sine.rs` does.

The tests that go through every curve use its `sample`. They check its numbers and their ±, its words, and how it changes if time counts from another moment. A wave may also belong in `crates/core/src/analysis/swing.rs`, which warns when a height gives half of a period. Add it to the curves in `crates/core/tests/project.rs` too once it is released, so that its name in files stays.

### An export format

This is another kind of file for the table.

- New: `crates/core/src/export/<name>.rs`, with a function from a `&Table` and an `&Origin` to the bytes of the file. An `Origin` says how the numbers were made: the video, the scale and so on. If the file can't be made, give a sentence that says why.
- Change: `crates/core/src/export/mod.rs`, with a `mod` line and an entry in `FORMATS`: its name, its file ending and that function.

The window then has it in the menu under "Save table as", with its own save dialog, and `opt-track` takes a file with that ending after `--table`. Leave CSV first in the list, as it is the usual one.

Get the columns from `strips`, as `text.rs` does. It puts uncertainties and marks into columns of their own. Get the warnings and notes from `remarks`. Names and units can come from a project that a stranger made, so write them in a way that no program takes for a formula.

`crates/core/tests/export_formats.rs` checks all of that for every format in the list, with no line to add. It reads text and zip files of XML. For any other kind of file, teach `words` there to read it. Test what is special about your format in `crates/core/tests/export_<name>.rs`.

With several objects, the window's table has all of them side by side, and the command makes a table of the one that is asked for. A format gets the finished table, so it need not choose.

### A picture format

This is another kind of file for the graph.

- New: `crates/core/src/export/graph/<name>.rs`, with a function from a `&Picture` to the bytes of the file, or to a sentence that says why it can't be made.
- Change: `crates/core/src/export/graph/mod.rs`, with a `mod` line and an entry in `PICTURES`: its name, its file ending and that function.

The window then has it under "Save graph as picture" in the menu and beside the graph, and `opt-track` takes a file with that ending after `--picture`. Leave PNG first in the list, as it is the usual one.

`draw.rs` makes the one drawing that all of them show, as SVG. Start from that, as `png.rs` does, so that no format leaves out a warning. It writes names from a project as plain text, whatever is in them.

`crates/core/tests/export_picture.rs` makes a picture in every format in the list, with no line to add.

### A file of another program

- New: `crates/core/src/import/<name>/`, with a reader that implements `Foreign`, and tests that include files made to do harm. Set a limit to everything in a file, and name in `left_out` whatever is not used.
- Change: `crates/core/src/import/mod.rs`, with a `mod` line a choice in `open` by what is in the file and a line in `FORMATS`, which is all that the window needs, and the help in `crates/cli/src/import.rs` and `main.rs`.

Work from public descriptions of the format, never from the code of a GPL program.

### A table column

If it belongs to a tool, give it in the tool's `columns`. No other file changes.

If every table should have it, add it in `Analysis::table` in `crates/core/src/analysis/table.rs`, after the quantities, because `Quantity::column` counts from the start. Put anything that people must know to use it into `with_note`. Then bring the tests in `crates/core/tests/analysis.rs` that list the headings up to date.

### A video filter

- New: `crates/core/src/filters/<name>.rs`, with a struct that implements `Describe` and a `Step`. If each brightness is changed by itself, `Lookup` is the step, as in `negative.rs`. If it combines frames, `fill_gaps` says what it does without one that cannot be read.
- Change: `crates/core/src/filters/mod.rs`, with a `mod` line and a line in `filters!`.

Tests in `crates/core/tests/filters` try every filter with its `example`. Add one there for what yours does. `caution` must be honest about whether the filter can move a tracked place, as the window shows it to whoever marks points by hand. The window needs a name, a beginning and the settings of yours in `crates/app/src/tools/filtering/settings.rs`.

### A graph quantity

Something else to draw against time, such as the direction of the velocity. It becomes a column of the table as well.

| File | What to add |
| --- | --- |
| `crates/core/src/analysis/show.rs` | The name in `Quantity` and in `ALL`, then its symbol, name, unit, power of length and value. Put it last, because its place in `ALL` is its column |
| `crates/app/src/model/graph.rs` | A `Way` for something that belongs to position, velocity or acceleration, or else a new `Kind`. Also its label |
| `crates/app/src/ui/results.rs` | Only for a new `Kind`: what to say about a fitted curve there |

`lengths` in `show.rs` is the power of length that it goes with, such as 0 for an angle. Its ± is wrong if that is, so a test compares two scales. `unit` there can only write the powers 0 and 1 so far.

Tests: `crates/core/tests/analysis.rs` checks the headings and their places, and `crates/app/tests/graph/mod.rs` checks what is drawn.

### An option on the command line

Add a field to `Options` in `crates/cli/src/track.rs` or `export.rs`, and use it there. Its comment is its help. A new way of writing a value needs a function in `crates/cli/src/parse.rs`. Test it as a user would, in `crates/cli/tests/command/main.rs` or a new file beside it.
