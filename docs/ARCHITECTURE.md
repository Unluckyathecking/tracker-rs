# How the code fits together

A library with no window, `crates/core`, does the measuring. The window and the command line are layers over it. [PLAN.md](PLAN.md) says why things are done this way and how tracking works. [CONTRIBUTING.md](../CONTRIBUTING.md) says which files to change for a new tool, curve or anything else.

## Crates

| Crate | Holds | Of our crates, uses |
| --- | --- | --- |
| `crates/core` | Everything that reads, tracks, measures, saves and exports | none |
| `crates/app` | The window | `core`, and `quit` on macOS |
| `crates/cli` | The `opt-track` command | `core` |
| `crates/web` | The start of a browser version | `core` |
| `crates/quit` | Asks about unsaved work when macOS ends the program. The only crate that may use `unsafe` | none |

`packaging/` makes the downloads and `site/` is the website. Neither is part of the program.

## The core

Each module may use those above it in this table, and none below it.

| Module | Job |
| --- | --- |
| `geom` | Points, uncertainties in two directions, and a value with its uncertainty |
| `notation` | How numbers and units are written and read: the one place for all of it |
| `image` | One decoded picture |
| `clip` | Which frames of a video are used |
| `sequence` | Order and times of numbered pictures, from their names |
| `expr` | Formulas that a person types |
| `video` | A video's size, the exact time of each frame, and its pictures |
| `synth` | Draws scenes whose true motion is known, for tests |
| `demo` | The sample clip |
| `filters` | Changes pictures before they are shown or tracked |
| `track` | Finds the object under a click and follows it, or says why it cannot |
| `calibration` | Turns pixels into lengths: lens, then tilt and scale, then axes |
| `kinematics` | Speed and acceleration from positions at uneven times |
| `steady` | How the camera moved, from things that stand still |
| `gaps` | Estimates of where an object was while it was not found |
| `bodies` | Centre of mass, collisions, turning, the length of a path and vectors |
| `stats` | Statistics, averages of runs, gradients, areas and calculated columns |
| `fit` | The standard curves, with an uncertainty on each number, and the straight line for one quantity against another, where both are uncertain |
| `custom` | Fits a curve that a person types, also to pairs with a ± along both axes |
| `predict` | The motion that a person's own formulas give, and how far it is from the points |
| `spectrum` | The frequencies in a quantity |
| `light` | How bright parts of a picture are, and spectra |
| `project` | Everything set and measured for one video, and its file |
| `import` | Project files of other programs. `import::open` is the only way in, for the command line and the window |
| `trail` | Which points of a track to draw, where its line breaks, and room for labels |
| `drawing` | What a person draws on a clip to explain it: places, colours and frames, for the window and for `film` |
| `film` | A clip as a video with the track drawn on it. Not for a browser |
| `measure` | Lengths, angles and circles on a calibrated picture |
| `follow` | Follows an object through a video and records it in the project |
| `table` | Columns of results, with units and rounding |
| `sheet` | Reads a table that was typed, pasted or exported by another program |
| `analysis` | The motion of one object of a project: its rows, notes, doubts, fits and table |
| `practicals` | School practicals: what to do at each step, and the result with its uncertainty. `momentum` has two objects and no curve, and uses `bodies` |
| `export` | A table or graph as text, a workbook or a picture |

[`modules.rs`](../crates/core/tests/modules.rs) checks this order, that of the window's modules, and which crate uses which. It allows no exceptions.

Not all of this can be reached yet. Only the window uses `custom`, `filters`, `light` and `spectrum`, and nothing tracks through `filters`. Of `bodies`, vectors are not used: the arrows tool takes its numbers from `analysis`, so that their ± is that of the graph, and its tests hold them against `bodies::vectors`. A project can hold marks along a ruler, but nothing in the window or the command sets them. The exports they offer are those in two lists: `export::FORMATS` for the table (CSV and .xlsx) and `export::PICTURES` for the graph (PNG and SVG). The workbook has no graph yet.

The core must also build for a browser, which has no threads, files or other programs. `video` leaves out the parts that need them there, and takes pictures through `video::Feed` instead.

## The window

| Module | Job | May use |
| --- | --- | --- |
| `model` | What the window knows, and how each action changes it. It does not draw, read files, start threads or decode | the core |
| `ui` | Draws the model and passes on what the user does. It never waits | `model` |
| `tools` | The tools behind the "Tools" button, each in a folder of its own | `model`, and what `ui/mod.rs` hands out for tools: `Plugin`, `CallBack` and `Touch`, `Canvas`, `Grip`, `GraphCanvas` and `GraphLine`, `theme`, `limits`, `main_button`, `main_button_if` and `unit_menu`, and `Headline`, `say`, `unbroken` and `fits` for text, `dashed` for lines, and `Along` (the axis of a graph in the chosen unit), `points`, `object_colour`, `steps`, `number_on_axis` and `is_clear_of_ends` for graphs |
| `native` | Files, threads and ffmpeg | all of them |

- `Desk` holds what is open and what is being saved. `Session` is the open clip and its project.
- The model asks for slow work with a `Job`. `native` does it through the `Engine` trait and sends back `News`.
- A tool implements `Plugin` in `ui/plugin.rs`. `ui` knows tools only through that trait. `native` gives the list `tools::all` to `Window::with_tools`. Nothing outside `tools/` may name a tool, and `tools/mod.rs` may not hand out a part of one.
- A tool can say with `Plugin::trails` how tracks are drawn. The window and the saved video follow it.
- `ui/zoom.rs` decides which part of the picture is seen. Everything drawn on the video goes through `View`, so a click means the pixel under it at any size. A change of size takes effect after the frame is drawn, never between drawing and a click.
- A tool that changes how the video looks gives an `Effect` with `Plugin::effect`. `native/painter.rs` makes the pictures, the `Session` holds them apart from the originals, and `ui/edition.rs` says which is on show. Tracking, saved videos and tools that measure the picture never see them.
- A tool that sends the user elsewhere, as the guide does, can ask with `Plugin::calls_back` for a button in the strip above the video that leads back.

## From clip to graph

1. `Video::open` reads the size and every frame's own time. `Video::frames` gives the pictures in order. `Video::open_pictures` does the same for numbered pictures, in the order of `sequence`. Their times only count them, and `Project::has_times` says no until the user has typed one.
2. `Object::guess` in `track` finds what a click could mean.
3. `follow::Run` takes the pictures one by one. `Tracker::step` finds the object in each and gives a `Fix`, which is a place with an uncertainty, or a `Miss`, which says why there is none.
4. Each place becomes a `Mark` in the project, in pixels of the video. So does a place marked by hand. Only marks and settings are saved, so all that follows is worked out afresh.
5. `Project::analyse` turns the marks into an `Analysis`. If the camera moved, `analysis/camera.rs` first takes every mark back to one frame. `Project::mapping` turns pixels into lengths, and `kinematics` gives speeds and accelerations. Marked bounces divide the points of an object into parts, and `kinematics` never uses points of two parts together.
6. `Analysis::fit` puts a curve through the points.
7. `Analysis::table` gives the `Table` that `export` writes. `Project::with_notes` adds what the student wrote. In the window, `model/graph.rs` makes the dots and the line that `ui/chart.rs` draws. `session/stack.rs` keeps which graphs there are and which is chosen, and `ui/stack.rs` says where they go.

[`tracking_physics.rs`](../crates/core/tests/tracking_physics.rs) follows a made-up throw from pictures to a value of `g`, with a scale of its own in place of steps 4 and 5.
