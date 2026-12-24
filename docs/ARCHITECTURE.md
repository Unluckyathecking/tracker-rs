# How the code fits together

The measuring is done by a library with no window, `crates/core`. The command line, `crates/cli`, is a thin layer over it. The window, `crates/app`, will be another. So far it has only the part that remembers what the user has done, and nothing is drawn yet. [PLAN.md](PLAN.md) explains why things are done this way and how tracking works.

```mermaid
flowchart TD
    app["crates/app: the window"] --> core
    cli["crates/cli: the command line"] --> core
    subgraph core["crates/core"]
        analysis --> project
        analysis --> calibration
        analysis --> fit
        analysis --> kinematics
        analysis --> table
        follow --> project
        follow --> track
        follow --> video
        project --> calibration
        project --> fit
        project --> kinematics
        project --> video
        bodies --> kinematics
        demo --> synth
        demo --> video
        clip
        sequence
    end
    video -. "starts, on a computer" .-> ffmpeg(["ffmpeg"])
```

An arrow means "uses". Two small modules are left out, to keep the picture clear. `geom` is used by all the others except `image`, `video`, `clip` and `sequence`. `image` is used by `video`, `track`, `follow`, `synth` and `demo`.

Arrows never form a loop. If your change needs a new one, say why in the pull request. Tests may use any module.

## What each module does

| Module | Job |
| --- | --- |
| `geom` | Points, uncertainties in two directions, and a value with its uncertainty |
| `image` | One decoded picture |
| `video` | A clip's size, the exact time of every frame, and its pictures |
| `track` | Finds the object under a click and looks for it in the next picture, or says why it cannot |
| `follow` | Follows a clicked object through a whole video |
| `project` | Everything a user has set and measured for one video, and the file it is saved in |
| `calibration` | Turns pixels into lengths: lens, then tilt and scale, then axes |
| `kinematics` | Speed and acceleration from positions at uneven times |
| `fit` | Standard curves, with an uncertainty on each number |
| `analysis` | Turns a project's marks into motion in real units, with notes on what to be careful about |
| `table` | Columns of results, with units and sensible rounding |
| `bodies` | The physics of one or more objects, such as momentum and centre of mass |
| `clip` | Which frames of a clip are used |
| `sequence` | Order and times for numbered pictures, from their names alone |
| `synth` | Draws made-up scenes whose true motion is known |
| `demo` | Makes the sample clip of a thrown ball |

The command line does not use `bodies`, `clip` or `sequence` yet.

The library must also build for a browser, which has no files, threads or separate programs. `demo` and the parts of `video` that need those are left out of that build. There, the browser decodes the video and hands the pictures over through `video::Feed`. `project` can save and open files on a computer. In a browser, use its `to_bytes` and `from_bytes` instead.

## From clip to table

[`track.rs`](../crates/cli/src/track.rs) in the command line goes through all of these steps.

1. `Video::open` reads the size and every frame's own time.
2. `Project::new` starts an empty project. It holds the scale, the axes and the objects.
3. `follow::Run::start` takes the place that was clicked and finds the outline of the object there. Each step after that is one frame. It gives a `Mark`, which is a position with an uncertainty, or a `Miss`, which says why there is none. It is meant to give a `Miss` whenever it is unsure, but in filmed clips it does not always notice that it has lost the object.
4. `Project::record` keeps the mark or the miss.
5. `Project::analyse` turns one object's marks into real units, such as metres, and works out speed and acceleration. The result has a row for each mark.
6. `Analysis::fit` puts a curve through the positions. `Analysis::table` and `Analysis::csv` give the numbers for reading.

[`tracking_physics.rs`](../crates/core/tests/tracking_physics.rs) follows a made-up throw from pictures to a value of `g`, and checks it.

## The window

`crates/app/src/model/` holds what the window knows and how each action changes it. It does not draw, open files, start threads or decode video, so that a version for the browser can share it. `Desk` is the whole window and `Session` is one open clip. When something slow has to be done, the model asks for it with a `Job`, and the result comes back as `News`.

The code that draws the window and the code that does the jobs are not there yet. How to add a tool will be explained here once they are.

## Example: add your own curve

This shows where a cubic would go, for an acceleration that changes steadily:

x = x0 + v0 t + a0 t² / 2 + j t³ / 6

It is about building a curve into the program. Typing your own equation in the window is a separate feature, planned for later.

A cubic is a parabola with one more term, so copy what is done for `Parabola` each time. The code below is taken from the program, and [a test](../crates/core/tests/architecture.rs) checks that it is still there and that no file is missing from these steps.

**1. Write the test.** In [`fit.rs`](../crates/core/src/fit.rs), find `every_model_finds_its_parameters_with_honest_uncertainties`. It has a line for each curve with the true value of every number in it, and how many points to use. Add one for `Model::Cubic`, with four numbers. The test makes 400 noisy sets of points and fails unless the 95 % intervals hold the truth 90 to 98 % of the time.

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

**6. Give it words.** [`words.rs`](../crates/app/src/model/words.rs) says what the window will call the curve, when to use it, and what each number means. The command line finds a curve by its name, but the names are also written out for the user in [`parse.rs`](../crates/cli/src/parse.rs) and [`track.rs`](../crates/cli/src/track.rs). Two tests, one in `parse.rs` and one in [`main.rs`](../crates/cli/tests/command/main.rs), use `cubic` as a curve that the command line does not know. Put another word there.

**7. Run everything** with `cargo test --workspace --locked`. The compiler points to any other place that must know about the curve, such as `curved` in [`analysis.rs`](../crates/core/tests/analysis.rs). It cannot tell you about a curve that is missing from `ALL` or from the command line's texts, so check those yourself.

Once there has been a release, a new curve also has to raise `VERSION` in [`file.rs`](../crates/core/src/project/file.rs), because older versions of the program cannot open a project that uses it.
