# How the code fits together

The measuring is done by a library with no window, `crates/core`. The window and the command line will be thin layers over it, and neither is there yet. [PLAN.md](PLAN.md) explains why things are done this way and how tracking works.

```mermaid
flowchart TD
    app["crates/app: the window"] --> core
    cli["crates/cli: the command line"] --> core
    subgraph core["crates/core"]
        video --> image
        track --> image
        track --> geom
        synth --> image
        synth --> geom
        calibration --> geom
        kinematics --> geom
        fit --> geom
        table --> geom
        sequence
    end
    video -. "starts, on a computer" .-> ffmpeg(["ffmpeg"])
```

An arrow means "uses". A module may use only what its arrows point to, and arrows never form a loop. Tests may also use `synth`. If your change needs a new arrow, say why in the pull request.

## What each module does

| Module | Job |
| --- | --- |
| `geom` | Points, uncertainties in two directions, and a value with its uncertainty |
| `image` | One decoded picture |
| `video` | A clip's size, the exact time of every frame, and its pictures |
| `sequence` | Order and times for numbered pictures, from their names alone |
| `track` | Finds the object under a click and follows it, or says why it cannot |
| `calibration` | Turns pixels into lengths: lens, then tilt and scale, then axes |
| `kinematics` | Speed and acceleration from positions at uneven times |
| `fit` | Standard curves, with an uncertainty on each number |
| `table` | Columns of results, with units and sensible rounding |
| `synth` | Draws made-up scenes whose true motion is known, for tests |

The library must also build for a browser, which has no files, threads or separate programs. Only `video` may use those, and it leaves those parts out of the browser build. There, the browser decodes and hands the pictures over through `video::Feed`.

## From clip to graph

1. `Video::open` reads the size and every frame's own time. `frames` then gives the pictures in order.
2. `Object::under` finds the outline of what was clicked.
3. `Tracker::step` takes the next picture and its time. It gives a `Fix`, which is a position with an uncertainty, or a `Miss`, which says why there is none. When unsure, it does not guess.
4. `Calibration::mapping` turns pixels into metres with `to_world`, and their uncertainties with `covariance`.
5. `differentiate` gives speed and acceleration, and `fit` puts a curve through the points.
6. `Table` holds the numbers for reading.

[`tracking_physics.rs`](../crates/core/tests/tracking_physics.rs) follows a made-up throw from pictures to a value of `g`. It is the best place to see the parts working together, though it uses a scale of its own instead of steps 4 and 6.

## The window

Only its outline is given here. It will have three parts:

- `model/` holds what the window knows and how each action changes it. It does not draw, open files, start threads or decode video, so the desktop and browser versions can share it.
- The drawing code shows the model and passes on what the user does. It never waits for anything.
- The rest does the slow work that differs between a computer and a browser, such as decoding, and hands back the results.

### Adding a tool

How a tool plugs into the window is not settled yet, and will be explained here once it is.

## Example: add your own curve

This adds a cubic, for an acceleration that changes steadily. It is about building a curve into the program. Typing your own equation in the window is a separate feature, planned for later.

**1. Write the test.** In [`fit.rs`](../crates/core/src/fit.rs), add a line to `every_model_finds_its_parameters_with_honest_uncertainties`. It makes 400 noisy sets of 30 points from these true values, and fails unless the 95 % intervals hold the truth 90 to 98 % of the time.

```rust
check(Model::Cubic, &[0.2, 4.0, -9.81, 6.0], 30);
```

`cargo test -p tracker-core fit::` now fails, because there is no `Model::Cubic`.

**2. Name it.** In the same file, add `Cubic` to `enum Model`. Add `Self::Cubic` to `Model::ALL` and make its length 6.

**3. Describe it.** Add one line to each of these four functions of `Model`:

```rust
// name
Self::Cubic => "Cubic",
// equation
Self::Cubic => "x0 + v0 t + a0 t^2 / 2 + j t^3 / 6",
// parameters: each name, then the powers of length and time in its unit
Self::Cubic => &[("x0", 1, 0), ("v0", 1, -1), ("a0", 1, -2), ("j", 1, -3)],
// inner: the curve itself
Self::Cubic => p[0] + p[1] * t + p[2] * t * t / 2.0 + p[3] * t.powi(3) / 6.0,
```

**4. Give the solver a start.** In [`fit/guess.rs`](../crates/core/src/fit/guess.rs), add this to `start`. A cubic is a sum of fixed shapes, so the best mix can be found directly. Curves such as `Exponential` have to try many rates first.

```rust
Model::Cubic => {
    let shapes: [&dyn Fn(f64) -> f64; 4] =
        [&|_| 1.0, &|t| t, &|t| t * t / 2.0, &|t| t.powi(3) / 6.0];
    linear(data, &shapes).map(|(c, _)| c)
}
```

**5. Run the test again**, then `cargo build --workspace`. The compiler points to any other place that must know about the new curve. It cannot tell you about a curve missing from `ALL` or one without a test, so check those yourself.
