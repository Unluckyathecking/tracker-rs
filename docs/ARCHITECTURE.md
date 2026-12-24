# How the code fits together

The measuring is done by a library with no window, `crates/core`. The command line, `crates/cli`, is a thin layer over it. The window, `crates/app`, is another. `crates/web` is the start of a browser version, which comes after the desktop one. [PLAN.md](PLAN.md) explains why things are done this way and how tracking works.

This is the path from a clip to a table:

```mermaid
flowchart TD
    app["crates/app: the window"] --> core
    cli["crates/cli: the command line"] --> core
    web["crates/web: the browser"] --> core
    subgraph core["crates/core"]
        analysis --> project
        analysis --> calibration
        analysis --> fit
        analysis --> kinematics
        analysis --> measure
        analysis --> stats
        analysis --> table
        analysis <--> export
        export --> fit
        export --> project
        export --> table
        fit --> kinematics
        follow --> project
        follow --> track
        follow --> video
        measure --> calibration
        measure --> project
        project --> calibration
        project --> fit
        project --> kinematics
        project --> video
        stats --> expr
        stats --> kinematics
        table --> fit
    end
    video -. "starts, on a computer" .-> ffmpeg(["ffmpeg"])
```

An arrow means "uses". There is one loop: `export` draws graphs of an `analysis`, and `Analysis::csv` writes its table with `export`. Do not add another. If your change needs a new arrow, say why in the pull request. Tests may use any module.

## What each module does

The last column leaves out `geom` and `image`, which many modules use.

| Module | Job | Uses |
| --- | --- | --- |
| `geom` | Points, uncertainties in two directions, and a value with its uncertainty | |
| `image` | One decoded picture | |
| `video` | A clip's size, the exact time of every frame, and its pictures | |
| `track` | Finds the object under a click and looks for it in the next picture, or says why it cannot | |
| `follow` | Follows a clicked object through a whole video | `project`, `track`, `video` |
| `project` | Everything a user has set and measured for one video, and the file it is saved in | `calibration`, `fit`, `kinematics`, `video` |
| `calibration` | Turns pixels into lengths: lens, then tilt and scale, then axes | |
| `kinematics` | Speed and acceleration from positions at uneven times | |
| `fit` | Standard curves, with an uncertainty on each number | `kinematics` |
| `analysis` | Turns a project's marks into motion in real units, with notes on what to be careful about | `calibration`, `export`, `fit`, `kinematics`, `measure`, `project`, `stats`, `table` |
| `measure` | Lengths, angles and circles in the picture, and the scale from known points. The tape measure uses it | `calibration`, `project` |
| `stats` | Adds up uncertainties that results share, and works out means, gradients and areas | `expr`, `kinematics` |
| `expr` | Reads formulas. The window has no place to type one yet | |
| `table` | Columns of results, with units and sensible rounding | `fit` |
| `export` | Turns results into CSV, an Excel workbook, or a graph as SVG or PNG. The programs use only the CSV so far | `analysis`, `fit`, `project`, `table` |
| `synth` | Draws made-up scenes whose true motion is known | |
| `demo` | Makes the sample clip of a thrown ball | `synth`, `video` |

These are written and tested, but neither the command line nor the window uses them yet:

| Module | Job | Uses |
| --- | --- | --- |
| `bodies` | The physics of one or more objects, such as momentum and centre of mass | `kinematics` |
| `clip` | Which frames of a clip are used | |
| `custom` | Fits a curve that the user types | `expr`, `fit` |
| `filters` | Changes pictures before they are shown or tracked | |
| `gaps` | Estimates where an object was in frames where it was not found | `kinematics` |
| `light` | How bright parts of a picture are, and wavelengths in a spectrum | `calibration`, `spectrum` |
| `sequence` | Order and times for numbered pictures, from their names alone | |
| `spectrum` | The frequencies in a motion | `fit` |

The library must also build for a browser, which has no files, threads or separate programs. `demo` and the parts of `video` that need those are left out of that build. There, the browser decodes the video and hands the pictures over through `video::Feed`. `project` can save and open files on a computer. In a browser, use its `to_bytes` and `from_bytes` instead.

## From clip to table

[`track.rs`](../crates/cli/src/track.rs) in the command line goes through all of these steps.

1. `Video::open` reads the size and every frame's own time.
2. `Project::new` starts an empty project. It holds the scale, the axes and the objects.
3. `follow::Run::start` takes the place that was clicked and finds the outline of the object there. Each step after that is one frame. It gives a `Mark`, which is a position with an uncertainty, or a `Miss`, which says why there is none. It is meant to give a `Miss` whenever it is unsure, but in filmed clips it does not always notice that it has lost the object.
4. `Project::record` keeps the mark or the miss.
5. `Project::analyse` turns one object's marks into real units, such as metres, and works out speed and acceleration. The result has a row for each mark.
6. `Analysis::fit` puts a curve through the positions, and `Analysis::table` gives the numbers for reading. `export::csv` turns a table into a file for a spreadsheet.

[`tracking_physics.rs`](../crates/core/tests/tracking_physics.rs) follows a made-up throw from pictures to a value of `g`, and checks it.

## The window

`crates/app/src` has four parts:

- `model/` holds what the window knows and how each action changes it. It does not draw, open files, start threads or decode video, so that a version for the browser can share it. `Desk` is the whole window and `Session` is one open clip.
- `ui/` draws the model, and turns what the user does into calls on it. Nothing here waits for anything.
- `tools/` holds the tools behind the "Tools" button, such as the tape measure, each in a folder of its own.
- `native/` does what only a program on a computer can: it runs ffmpeg, reads and writes files, and uses threads. `Shell` joins it to the window. `crates/quit` is a small part that only macOS needs: it lets the window ask about unsaved work when the user quits.

This is what happens when the user clicks an object:

1. While the pointer rests on the video, `ui/asking.rs` tells the model where, and the model asks for the slow part with a `Job`, here `Job::Look`. If the program is sure what is there, it shows a circle.
2. A click in a circle that has been on show means yes. After any other click the program shows the circles that it may be, and asks. `model/session/asking.rs` keeps the question until it is answered.
3. After a yes, or once the user has drawn a circle, the model asks for `Job::Follow`.
4. `Native` in `native/engine.rs` does each job on another thread.
5. Each result comes back as `News`. `Desk::exchange` hands it to the model just before the window is drawn again, and so the graph grows as the points arrive.

### Adding a tool

A tool that works on the picture goes behind the "Tools" button. The comment at the top of [`tools/mod.rs`](../crates/app/src/tools/mod.rs) gives the steps, with the tape measure as the example to copy.

To change anything else in the window:

1. Write a test in [`crates/app/tests`](../crates/app/tests/flow.rs) that uses it as a person would. `Person` there clicks, drags and types with the same events as a real mouse and keyboard. It finds buttons by their words, as a screen reader does.
2. Add what it does to `model/session/`. Change the project only through `edit`, or through `adjust` while something is being dragged. Then undo works without more code.
3. Add the control to the part of `ui/` where it belongs: `prompt.rs` for the strip that says what to do next, `chart.rs` and `results.rs` for the graph and what is under it, `timeline.rs` for the tape, or `header.rs` for the menu. It has to work from the keyboard too, and in a window of 683 by 384 points.
4. If something takes long, add a `Job` for it, and do it in `native/`.

Any calculation belongs in `crates/core`, where the command line can use it too.

## Example: add your own curve

This shows where a cubic would go, for an acceleration that changes steadily:

x = x0 + v0 t + a0 t² / 2 + j t³ / 6

It is about building a curve into the program. Fitting an equation that the user types is separate, and is done by `custom`.

A cubic is a parabola with one more term, so copy what is done for `Parabola` each time. The code below is taken from the program, and [a test](../crates/core/tests/architecture.rs) checks that it is still there, and that these steps name every source file of the program that lists the curves. No test builds the cubic itself.

**1. Write the test.** In [`fit.rs`](../crates/core/src/fit.rs), find `every_model_finds_its_parameters_with_honest_uncertainties`. It has a line for each curve with the true value of every number in it, and how many points to use. Add one for `Model::Cubic`, with four numbers. The test makes 400 noisy sets of points and fails unless the 95 % intervals hold the truth 90 to 98 % of the time. The tests in [`again.rs`](../crates/core/src/fit/again.rs) have a list of curves too, `CURVES`. Add yours there.

**2. Name it.** In the same file, add `Cubic` to `enum Model` and to `Model::ALL`, which is then one longer.

**3. Describe it.** Four functions of `Model` need a line each. `name` is easy. These are the lines for a parabola in `equation`, `parameters` and `inner`:

```rust
Self::Parabola => "x0 + v0 t + a t^2 / 2",
```

```rust
Self::Parabola => &[("x0", 1, 0), ("v0", 1, -1), ("a", 1, -2)],
```

```rust
Self::Parabola => p[0] + p[1] * t + p[2] * t * t / 2.0,
```

The numbers in the second one are the powers of length and time in the unit, so `j` in m s⁻³ is `("j", 1, -3)`.

**4. Give the solver a start.** In `start` in [`guess.rs`](../crates/core/src/fit/guess.rs), a parabola is a mix of three fixed shapes, and the best mix can be found directly:

```rust
Model::Parabola => linear(data, &[&|_| 1.0, &|t| t, &|t| t * t / 2.0]).map(|(c, _)| c),
```

A cubic has a fourth shape. Curves such as `Exponential` have to try many rates first.

**5. Let time start somewhere else.** In [`origin.rs`](../crates/core/src/fit/origin.rs), `moved` rewrites a curve for a zero of time that is `s` seconds earlier. Put `t - s` in place of `t` in your equation and collect the powers of `t`. For a parabola that gives

```rust
q[0] = p[0] - p[1] * s + p[2] * s * s / 2.0;
q[1] = p[1] - p[2] * s;
```

The lines below those fill in `change`, which holds how much each new number changes with each old one.

The test from step 1 does not reach this code. So add your curve to `time_can_count_from_anywhere` in [`fit_runs.rs`](../crates/core/tests/fit_runs.rs) too.

**6. Give it words.** [`words.rs`](../crates/app/src/model/words.rs) says what the window calls the curve, when to use it, and what each number means. The command line finds a curve by its name, but the names are also written out for the user in [`parse.rs`](../crates/cli/src/parse.rs) and [`track.rs`](../crates/cli/src/track.rs). Two tests, one in `parse.rs` and one in [`main.rs`](../crates/cli/tests/command/main.rs), use `cubic` as a curve that the command line does not know. Put another word there.

**7. Run everything** with `cargo test --workspace --locked`. The compiler points to any other place that must know about the curve, such as `curved` in [`analysis.rs`](../crates/core/tests/analysis.rs) and `motion` in [`units.rs`](../crates/app/src/model/session/tests/units.rs). It cannot tell you about a curve that is missing from `ALL` or from the command line's texts, so check those yourself.

Once there has been a release, a new curve also has to raise `VERSION` in [`file.rs`](../crates/core/src/project/file.rs), because older versions of the program cannot open a project that uses it.
