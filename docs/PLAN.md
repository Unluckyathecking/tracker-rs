# Plan

Open Physics Tracker turns a video of something moving into a correct graph of its motion, with an error bar on each value, in a handful of actions.

## The user's job

Open a clip, drag along something of known length, click the object, check the circle, read the graph, export. Everything else is optional and has a sensible default.

The goal is at most 6 user actions from opening a clip to a correct graph, and that number must not grow as features arrive. Some paths take more today: see the [limits to state in the app](#limits-to-state-in-the-app). The goal for the release is still 6 on every path. The goal is for an object the program can follow by itself. Marking by hand takes one click for each point. Extra tools stay out of the way until wanted, and any tool can be found by typing its name.

## Version 1

- Open MP4, MOV, MKV, WebM, AVI, MPEG, WMV, FLV, Ogg and GIF files, by drop or by file dialog. Playlists are refused, because they can point ffmpeg at other files. Real frame timestamps, never `frame / fps`. A "filmed at" setting for slow-motion clips.
- Scale from one drag. Movable, rotatable axes.
- Optional camera correction: a known rectangle for a tilted camera, and points along a straight edge for a bulging lens.
- Play and step through frames. Click to track, with the object size found automatically and adjustable. The user checks the circle before tracking starts. Follows in-plane turning and gradual change of size.
- Stops and asks when it is unsure. Click to carry on, or place points by hand.
- Several objects in one clip, each with its own name, all on one graph and measured from one zero. For two of them, the momentum before and after a collision.
- Position, speed and acceleration, each with an uncertainty. One smoothing control. A data table beside the graph.
- Fits to position: line, parabola, sine, damped sine, exponential, with parameter uncertainties. Gradient and area under the line.
- A tape measure for the picture.
- Undo and redo, save and open, autosave, and a sample clip.
- Export by copying for spreadsheets, as CSV or .xlsx, and the graph as PNG or SVG.
- Desktop apps for Windows and macOS. The installers bring a suitable ffmpeg, so nobody has to find one.
- The same work from a command line, and from Rust without a window.

## After version 1

The aim is to do everything Tracker can. [FEATURES.md](FEATURES.md) lists each part and its release.

1. School practicals (1.1): conservation of momentum, then `g` by free fall, pendulum, and mass on a spring.
2. Small, common tools: clip range, protractor, energy, calculated columns, your own curves, video export, a packaged Linux app.
3. Motion models, then centre of mass, then vectors and sums.
4. Moving cameras, then many objects at once.
5. Video filters, then image sequences and webcam.
6. Spectrum and line profiles, then spectroscopy.
7. Tracker's own files, then the library, lesson pages and languages.

A browser version is planned too. It comes after the desktop release, and has no number yet. It will not open to students until marking by hand works there.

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

A weighted least-squares quadratic through the nearest points, using their real times. It gives position, speed, acceleration and their covariance in one step, and does not assume even spacing. The noise level is checked against the scatter about the fits. The error bars of speeds and accelerations allow for smoothing, where the window is too wide for the motion, and for errors that neighbouring frames share. They are still too small beside a bounce or a knock, during other quick changes such as a catch, and where there are few points. Scale uncertainty is reported on its own because it moves every point together.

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

These are marks to reach, not results. The mark for 95 % intervals does not cover `g` from a curve fitted to a fall. The ± on that `g` does not hold yet, and the [limits](#limits-to-state-in-the-app) say by how much.

There is one more condition, and it covers all our test clips, both made-up and filmed. Version 1 is not released while following an object can settle on the wrong thing in any of them without saying so.

Speed is measured against the current version, stage by stage, on the same clips and machine. Whatever the numbers are is what gets reported.

## Limits to state in the app

- With ffmpeg 4.4, clips stored as mirrored show the wrong way round. The version the installers bring must not have this fault.
- One camera sees one plane. Something nearer the camera than the scale by a fraction `d` of the camera distance reads about `d` too large.
- Rolling shutters time each row of the sensor differently. Fast motion along the readout direction is slightly stretched or squeezed.
- Error bars cover image noise and tracking, not a wrong scale length.
- Several marks along one ruler can correct a bulging lens and allow for a camera tilted along the ruler. They cannot show a camera turned sideways, a ruler that is nearer or further than the motion, a ruler that leaned towards or away from the camera, filmed from far away with 3 times zoom or more, or a first or last mark that is a few pixels out of place. The ± assumes that the camera was square on sideways to within 3 degrees, as one standard error. That is an assumption, not a measurement.
- Positions are relative to the place clicked. If that is off the centre of something that spins, the point circles with it. Scenery in the clicked view can also shift the whole track by a few hundredths of a pixel. Speeds, accelerations and distances moved are not affected by a shift.
- Every object in a clip is measured from one zero: the first point of the first object that has one. So the others do not start from zero, and one that was seen earlier has times below zero.
- A plain, unmarked object can be a few tenths of a pixel out as it crosses a sharp edge in the background. A mark on it helps.
- The program asks you to check the circle on nearly every object, even a clear one. This is on purpose: it is safer than following the wrong thing without telling you.
- In filmed clips, most pendulums are followed automatically, but dropped balls and sliding objects often are not. Clips of free fall, throws, ramps and collisions often have to be marked by hand, with one click for each point. The program is meant to stop and say so when it is unsure, but it does not always notice. It can also put a small, fast ball in the wrong place with no sign of it. When it had to guess the size of an object in a filmed clip, it has followed the background instead.
- The ± on `g` does not hold yet. It should miss the true value about 1 time in 20. On made-up falls that were followed well, the true `g` lay outside the stated ± in 127 of 1,568 (8.1 %), about 1 in 12. Over all made-up clips with a curve it was about 1 in 5, and for small balls nearly 1 in 3. No error in the length is included in these.
- In made-up falls with larger balls, the typical error of `g` is 0.4 % at 30 pictures a second and under 0.1 % at 60. No error in the length is included.
- Small balls filmed at 30 pictures a second are often not followed all the way. In made-up clips, following often stops after a few pictures, because the ball is smeared into a streak. Then click it again, drag from the object's middle to its edge, or mark it by hand. Filming closer helps.
- A small ball (less than about 16 pixels across) can also be followed to the wrong place. Film closer, so that the ball is larger in the picture, and check every point.
- Objects that slide, such as a block on a ramp, are usually not found by a click. Drag from the object's middle to its edge, and stop slightly short of the edge rather than past it. If tracking stops, check the last places and drag again. In 9 films of one block in one set-up, a script drew each circle at the block's true middle and size. With one to three circles a film, drawn again where tracking stopped, it gave places in 318 of 416 frames, 317 of them on the block. A place on the block is not always the right place: the circle can drift along the block, and the program does not always say so. With only the first circle, 34 of 194 followed places, in 6 films, were more than 29 pixels from the block's middle, about half the circle's radius, and 12 of those were not on the list to check. Check every place, and that the circle stays on the same part of the block. Do not trust an acceleration from such a run.
- An object cut off by the edge of the picture may not be followed. In one film of a slow, heavy ball, tracking stopped after the first place, also after a drag from its middle to its edge. Mark such an object by hand.
- On real films, look at the circle before you say yes. When the program showed a circle at a fall, a quick yes to the first one followed something else in 19 of 165 clicks, about 1 in 9. That was in 12 films from one set-up. Several circles were offered 63 times, all at falls, and the first was wrong in 20 of them.
- If two circles show and the dashed one is right, click it, then click it again to say yes. Where circles overlap, the first click turns to the one whose middle is nearest and asks; click again to say yes. That is one action more: 7 with a dropped clip, and 8 through the file dialog. A second click within 0.4 seconds is ignored, so that a double click cannot say yes to a circle that nobody has looked at. Once a circle has been turned to, any click in it says yes to it, even on a dashed circle inside it. A click just outside a small ball lies only in the disc behind it: it says yes to the disc if that is solid, and otherwise turns to the disc. So check which circle is solid before each click. If it is the wrong one, press "Next circle", or drag from the object's middle to its edge, which is one action and works where they overlap too.
- A drag in the enlarged picture does nothing. Drag on the video itself.
- A clip chosen through the file dialog can take 7 actions to the graph, one more than the goal. That happens when the program asks which object is meant, and when it finds nothing at the click and you drag instead. Every case that takes 7 or more has to come down to 6 before the release.
- Slow motion adds actions: up to 9 from the file dialog to the graph, and 11 if the speed is typed. Overlapping circles can add one more. These are counted by hand.
- In rendered scenes, motion blur that builds up is followed. An object already streaking in the picture after the click may be refused; click where it is just as blurred.

## Order of work

Plan and checks; rendered scenes with calibration, derivatives and fits; decoding and tracking; command line; app; packages and screenshots; benchmarks and README. Each lands as a pull request on green CI after a separate review.
