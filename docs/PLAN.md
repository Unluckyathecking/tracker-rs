# Plan

Turn a video of something moving into a correct graph of its motion, with honest error bars, in a handful of actions.

## The user's job

Open a clip, drag along something of known length, click the object, press Track, read the graph, export CSV. Everything else is optional and has a sensible default.

## Version 1

- Open any video ffmpeg can read, by drop or by file dialog. Real frame timestamps, never `frame / fps`. A "filmed at" setting for slow-motion clips.
- Scale from one drag. Movable, rotatable axes.
- Optional camera correction: a known rectangle for a tilted camera, and points along a straight edge for a bulging lens.
- Click to track, with the object size found automatically and adjustable. Follows in-plane turning and gradual change of size.
- Stops and asks when it is unsure. Click to carry on, or place points by hand.
- Position, speed and acceleration, each with an uncertainty. One smoothing control.
- Fits to position: line, parabola, sine, damped sine, exponential, with parameter uncertainties.
- Undo and redo, save and open, CSV export.
- The same work from a command line, and from Rust without a window.

## Left out of version 1

Several objects at once, tracking backwards, dynamic model building, centre of mass and vector-sum tracks, moving-camera correction, video filters, image sequences, audio, webcam capture, spectrum analysis, 3D, plug-ins, translations, reading or writing the old program's `.trk` and `.trz` files, deinterlacing, rolling-shutter correction.

## Structure

| Crate | Holds |
| --- | --- |
| `crates/core` | decoding, tracking, calibration, derivatives, fits, project file, CSV, synthetic scenes |
| `crates/cli` | the `tracker` command |
| `crates/app` | the window (egui) |

Decoding runs `ffmpeg` as a separate process and reads raw YUV frames from a pipe. Phone clips are often HEVC, which rules out the Rust decoders, and a separate process avoids linking a C library on each platform.

Coordinates: a pixel covers `[i, i+1)`, so the centre of the first pixel is `(0.5, 0.5)`.

### How it tracks

1. Cut a soft-edged disc around the click. This is the anchor.
2. Predict the next position from recent motion. Search around it, coarse to fine, by normalised cross-correlation.
3. Refine by least squares over position, rotation, size, brightness and contrast (Lucas and Kanade 1981; Baker and Matthews 2004). A parabola through the correlation peak alone leans towards whole pixels.
4. Measure against the anchor whenever it still matches, so errors do not build up. Fall back to a recent view when it does not, and add the extra uncertainty.
5. The position uncertainty comes from the image residuals and gradients.

### How it differentiates

A weighted least-squares quadratic through the nearest points, using their real times. It gives position, speed, acceleration and their covariance in one step, and does not assume even spacing. Scale uncertainty is reported on its own because it moves every point together.

## Pass marks

Measured on rendered scenes whose true motion is known, drawn by supersampling geometry rather than by the tracker's own interpolation.

| Check | Mark |
| --- | --- |
| Position error, clean scene | RMS at most 0.02 px |
| Position error, noise of 5 grey levels | RMS at most 0.1 px |
| Position error after H.264-style compression | RMS at most 0.15 px |
| `g` from a rendered throw, uneven timing | within 0.5 % |
| Stated 95 % intervals | hold the truth 90 to 98 % of the time |
| Object hidden or leaving the frame | always flagged, never a confident wrong point |
| Whole flow, open to CSV | runs as a scripted UI test, actions counted |
| Tracking cost at 1080p | less than decoding the same frame |

Speed is measured against the current version, stage by stage, on the same clips and machine. Whatever the numbers are is what gets reported.

## Limits to state in the app

- One camera sees one plane. Something nearer the camera than the scale by a fraction `d` of the camera distance reads about `d` too large.
- Rolling shutters time each row differently. Fast vertical motion is slightly stretched or squeezed.
- Error bars cover image noise and tracking, not a wrong scale length.

## Order of work

Plan and checks; rendered scenes with calibration, derivatives and fits; decoding and tracking; command line; app; packages and screenshots; benchmarks and README. Each lands as a pull request on green CI after a separate review.
