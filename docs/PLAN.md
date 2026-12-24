# Plan

Open Physics Tracker turns a video of something moving into a correct graph of its motion, with honest error bars, in a handful of actions.

## The user's job

Open a clip, drag along something of known length, click the object, press Track, read the graph, export. Everything else is optional and has a sensible default.

From opening a clip to a correct graph takes at most 6 user actions, and that number must not grow as features arrive. That is for an object the program can follow by itself. Marking by hand takes one click a frame. Extra tools stay out of the way until wanted, and any tool can be found by typing its name.

## Version 1

- Open MP4, MOV, MKV, WebM, AVI, MPEG, WMV, FLV, Ogg and GIF files, by drop or by file dialog. Playlists are refused, because they can point ffmpeg at other files. Real frame timestamps, never `frame / fps`. A "filmed at" setting for slow-motion clips.
- Scale from one drag. Movable, rotatable axes.
- Optional camera correction: a known rectangle for a tilted camera, and points along a straight edge for a bulging lens.
- Play and step through frames. Click to track, with the object size found automatically and adjustable. Follows in-plane turning and gradual change of size.
- Stops and asks when it is unsure. Click to carry on, or place points by hand.
- Two objects in one clip, with their momentum before and after a collision.
- Position, speed and acceleration, each with an uncertainty. One smoothing control. A data table beside the graph.
- Fits to position: line, parabola, sine, damped sine, exponential, with parameter uncertainties. Gradient and area under the line.
- Undo and redo, save and open, autosave, and a sample clip.
- Export by copying for spreadsheets, as CSV or .xlsx, and the graph as PNG or SVG.
- Desktop apps for Windows and macOS, and a browser version. The desktop installers bring a suitable ffmpeg, so nobody has to find one.
- The same work from a command line, and from Rust without a window.

## After version 1

The aim is to do everything Tracker can. [FEATURES.md](FEATURES.md) lists each part and its release.

1. School practicals (1.1): conservation of momentum, then `g` by free fall, pendulum, and mass on a spring.
2. Small, common tools: clip range, tape measure and protractor, energy, calculated columns, your own curves, video export, a packaged Linux app.
3. Motion models, then centre of mass, then vectors and sums.
4. Moving cameras, then many objects at once.
5. Video filters, then image sequences and webcam.
6. Spectrum and line profiles, then spectroscopy.
7. Tracker's own files, then the library, lesson pages and languages.

A feature is done when a test covers it and there is a picture of it in the real window.

Not planned: tracking backwards, audio, 3D, plug-ins, writing `.trk` and `.trz` files, rolling-shutter correction.

## Structure

| Crate | Holds |
| --- | --- |
| `crates/core` | decoding, tracking, calibration, derivatives, fits, project file, CSV, synthetic scenes |
| `crates/cli` | the `opt-track` command |
| `crates/app` | the window (egui) |

Each feature group is its own module behind a small shared interface. Adding one changes shared files by a line at most, so groups can be built side by side and none can break the short path to a graph.

Decoding runs `ffmpeg` as a separate process and reads raw YUV frames from a pipe. Phone clips are often HEVC, which rules out the Rust decoders, and a separate process avoids linking a C library on each platform. Raw frames carry no times, so ffmpeg passes every frame through once (`-fps_mode passthrough`) and reports each one's integer timestamp and time base on its second pipe. The two are paired by frame number, and a mismatch in count is an error.

Coordinates: a pixel covers `[i, i+1)`, so the centre of the first pixel is `(0.5, 0.5)`.

### How it tracks

1. Cut a soft-edged disc around the click. This is the anchor. An object with a pattern of its own is cut off at its outline, because scenery just outside it misleads. A plain one has only its outline to go by, so its disc reaches a little past.
2. Predict the next position from recent motion. Search around it, coarse to fine, by normalised cross-correlation.
3. Refine by least squares over position, rotation, size, brightness and contrast (Lucas and Kanade 1981; Baker and Matthews 2004). A parabola through the correlation peak alone leans towards whole pixels.
   Rotation and size are damped, because a plain ball shows no rotation and a free fit would wander. The last steps give less say to pixels that disagree with the rest (Holland and Welsch 1977), and a sudden change of size is refused.
A find away from where the object was expected is refused if a look-alike was already near there in the last good picture. Once the object has been lost it is only accepted back close to where it should be by then; anywhere else could be another object that arrived meanwhile, so the program asks.
4. Measure against the anchor whenever it still matches, so errors do not build up. Fall back to a recent view when it does not, and carry that view's own uncertainty forward. A recent view is only taken from a confident match that still resembles the anchor, so an object passing in front is not learnt.
5. The position uncertainty comes from the image residuals and gradients, allowing for neighbouring residuals being correlated, as they are after compression.

### How it differentiates

A weighted least-squares quadratic through the nearest points, using their real times. It gives position, speed, acceleration and their covariance in one step, and does not assume even spacing. The noise level is checked against the scatter about the fits. The error bars do not cover smoothing bias, where the window is too wide for the motion; the app says so beside the control. Scale uncertainty is reported on its own because it moves every point together.

## Pass marks

Measured on rendered scenes whose true motion is known, drawn by supersampling geometry rather than by the tracker's own interpolation. These marks do not show how well filmed clips are followed.

The test object is a disc of radius 12 to 20 px with a marking, contrast at least 80 grey levels, over a textured background, moving up to 25 px a frame.

| Check | Mark |
| --- | --- |
| Position error, clean scene | RMS at most 0.02 px |
| Position error, noise of 5 grey levels | RMS at most 0.1 px |
| Position error after lossy compression (MPEG-4, quality 3) | RMS at most 0.15 px |
| `g` from a rendered 1 s throw, uneven timing, noise of 5 grey levels | within 0.5 % |
| Stated 95 % intervals for distance moved, speed and acceleration, tracked throws, at least 200 scenes | hold the truth 90 to 98 % of the time |
| Object hidden beside an identical one, or colliding with it at up to twice its radius a picture | never swapped |
| Object fully hidden for 5 or more frames, or leaving the frame, 50 random scenes | no confident point more than 3 px wrong |
| The same scenes with nothing in the way | flagged in at most 2 of 50 |
| Opening a clip to a correct graph, as a scripted UI test | at most 6 user actions |
| Tracking cost at 1080p, 20 px object | at most 2 ms a frame on one core of an i7-10700K |

Speed is measured against the current version, stage by stage, on the same clips and machine. Whatever the numbers are is what gets reported.

## Limits to state in the app

- With ffmpeg 4.4, clips stored as mirrored show the wrong way round. The version the installers bring must not have this fault.
- One camera sees one plane. Something nearer the camera than the scale by a fraction `d` of the camera distance reads about `d` too large.
- Rolling shutters time each row of the sensor differently. Fast motion along the readout direction is slightly stretched or squeezed.
- Error bars cover image noise and tracking, not a wrong scale length.
- Positions are relative to the place clicked. If that is off the centre of something that spins, the point circles with it. Scenery in the clicked view can also shift the whole track by a few hundredths of a pixel. Speeds, accelerations and distances moved are not affected by a shift.
- A plain, unmarked object can be a few tenths of a pixel out as it crosses a sharp edge in the background. A mark on it helps.
- In filmed clips, most pendulums are followed, but dropped balls and sliding objects are usually lost part of the way. Until that is repaired, free fall, throws, ramps and collisions may have to be marked by hand, one click a frame. The aim is that the program always stops and says so when it is unsure, but it does not yet. When it had to guess the size of an object in a filmed clip, it has followed the background instead without noticing. That is being repaired too, and version 1 will not be released until it never happens on our test clips.
- The browser version reads a clip with the browser's own decoders. On our test machines HEVC, which many iPhones film in, did not open in Firefox, or in Chrome and Edge on Windows and Linux. Firefox on Linux did not open H.264 either, and Chrome and Edge on Windows and Linux refused one H.264 clip whose start had been cut off. Phone clips may need the desktop program, or an iPhone set to "Most Compatible" before filming. The message says what to do.
- In Chrome on a Mac, brightness in our one computer-made HDR clip was up to 45 levels of 255 from the desktop version's, in the worst 40 px block. An earlier, grey version of the clip gave 21, so this is not a limit for filmed clips. That is why the browser version does not offer light readings from HDR clips.
- The browser version has only been tried on short clips made by a computer. Real phone clips, Android, Chromebooks, iPads and school laptops have not been tested.
- In rendered scenes, motion blur that builds up is followed. An object already streaking in the picture after the click may be refused; click where it is just as blurred.

## Order of work

Plan and checks; rendered scenes with calibration, derivatives and fits; decoding and tracking; command line; app; packages and screenshots; benchmarks and README. Each lands as a pull request on green CI after a separate review.
