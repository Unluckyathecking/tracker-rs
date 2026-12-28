# Plan

Open Physics Tracker turns a video of something moving into a correct graph of its motion, with an error bar on each value, in a handful of actions.

## The user's job

Open a clip, drag along something of known length, click the object, check the circle and click in it, read the graph, export. Everything else is optional and has a sensible default.

The goal is at most 6 user actions from opening a clip to a correct graph, and that number must not grow as features arrive. Some paths take more today: see the [limits to state in the app](#limits-to-state-in-the-app). The goal is for an object the program can follow by itself. Marking by hand takes one click a frame. Extra tools stay out of the way until wanted, and any tool can be found by typing its name.

## Version 1

- Open MP4, MOV, MKV, WebM, AVI, MPEG, WMV, FLV, Ogg and GIF files, by drop or by file dialog. Playlists are refused, because they can point ffmpeg at other files. Real frame timestamps, never `frame / fps`. A "filmed at" setting for slow-motion clips.
- Scale from one drag. Movable, rotatable axes.
- Optional camera correction: a known rectangle for a tilted camera, and points along a straight edge for a bulging lens.
- Play and step through frames. Play slower or faster and over and over, go to a frame or a time, and step by more than one frame. The picture can be enlarged. Click to track, with the object size found automatically and adjustable. Follows in-plane turning and gradual change of size.
- Stops and asks when it is unsure. Click to carry on, or place points by hand.
- Several objects in one clip, with the momentum of two of them before and after a collision.
- Position, speed and acceleration, each with an uncertainty. One smoothing control. A data table beside the graph.
- Fits to position: line, parabola, sine, damped sine, exponential, with parameter uncertainties. Gradient and area under the line.
- Undo and redo, save and open, autosave, and a sample clip.
- Export by copying for spreadsheets, as CSV or .xlsx, and the graph as PNG or SVG.
- Desktop apps for Windows and macOS. The installers bring a suitable ffmpeg, so nobody has to find one.
- The same work from a command line, and from Rust without a window.

## Where version 1 stands

Checked on 27 and 28 December 2026. "Done" means that a test covers it and it was seen working in the real window, on Linux with a made-up clip. It does not mean that it works on every filmed clip. Windows and macOS were only checked by the automatic tests.

| Part | State | Missing or to know |
| --- | --- | --- |
| Ten kinds of video file, true frame times, slow motion, playlists refused | Done | Dropping a file on the window is covered by tests only |
| Scale from one drag, axes that move and turn | Done | |
| Camera correction: rectangle, straight edge | Done | Under Tools, and as `--rectangle` and `--straight-edge`. Checked on made-up clips only. Averages, gaps and collisions refuse it |
| Play, step, click to track, size found and adjustable | Partly | Works on made-up clips. In filmed clips, dropped balls and sliding objects are often lost part of the way |
| Stops and asks when unsure, points by hand | Partly | By hand is done. It does not always notice that it is wrong |
| Several objects, momentum of two | Done | For followed objects the ± of the momentum is "not known". It needs points marked by hand |
| Position, speed and acceleration with ±, smoothing, data table | Done | |
| Five curves with ±, gradient and area | Done | The ± on `g` was counted on made-up falls only |
| Undo, save, open, autosave, sample clip | Done | |
| Copy, CSV, .xlsx | Done | |
| Graph as PNG or SVG | Done | In a PNG, a character that its font lacks, as in a Chinese name, is a box |
| Apps for Windows and macOS | Partly | Packed and started by automatic tests. Not signed, not tried by a person |
| Command line, and use from Rust | Done | |

Also there already, some of it planned for later releases: the protractor, statistics, energy, bounces, up to three graphs under one another, notes and changes to many points in the data table, calculated columns, gaps, a video with the track, averages of repeated runs, a guide through four school practicals, motion models, a circle through points or a track, the motion of one object as seen from another, your own curves, a graph of any quantity against any other, the frequencies in a motion, brightness along a line and in a region, trails and labels, filters for the picture on show, units and a decimal comma, arrows on the video, drawings and text on the video, a camera that moved, wavelengths in a spectrum, your own data, force diagrams, centre of mass, turning about a point, the distance along the path, and opening Tracker's files, in the window or with `opt-track import`.

### Before a release

| What | Size | Needs a person |
| --- | --- | --- |
| Never follow the background without noticing, on our test clips. This is a condition for the release | Large | To film and check clips |
| Follow filmed falls and sliding objects further, and measure again the 9 films of a sliding block | Large | To check places by eye |
| Count how often the ± on `g` holds on filmed falls | Medium | To film |
| Try the downloads on real Windows and macOS computers, also a school one | Small | Yes |
| Sign the downloads: certificates, accounts and settings. See [packaging](../packaging/README.md) | Medium | Yes, the owner |
| Settle the open questions about video patents and the licence page, and publish ffmpeg's source beside the downloads | Medium | Yes |
| Measure the tracking cost on the computer that the mark names, or name another | Small | Yes |
| Accept the paths that take more than 6 actions, or shorten them | Small | Decision |
| Set the site's address and its download links | Small | Yes |

### Known faults and open work

Work stopped on 28 December 2026. This is what was open then, the worst first.

| What | What is known |
| --- | --- |
| Wrong speeds without a warning | If only a few scattered points of a followed track are put right by hand, speeds are worked out across the long gaps between them. The ± held the true speed in none of 900 tries |
| Filmed objects are lost | The weakest part. Two tries at it are on branches and were not good enough to go in: going on by a recent view (`claude/recent-view`, #273) missed its limits, and `claude/size-steps` finds more places but some of them are wrong. Changes of size by more than 5 % from one picture to the next are not followed |
| Three films of pendulums stop early | Since the ± for brightness became larger and more honest, `pendulum-90-03`, `pendulum-45-01` and `pendulum-45-03` stop as too uncertain. Clicking again brings nearly all places back. The fixed limit on the ± may be too strict now. That was not tested |
| ± too small in some scenes | For balls with spots, for blocks and in front of busy scenery |
| Allowances that may be too careful now | `UNDERSTATED`, `ERRORS` and `FAR` were set before the ± was mended |
| `g` on made-up falls | The counts under the limits below are from before the last changes to tracking. Count them again |
| Zooming a graph | It is a step to undo, and it clears what could be redone. It should be neither |
| Momentum guide and collisions | They do not share the masses that were typed |
| Folders left by a crash | They are not cleared away |
| Moving camera and spectrum | Never tried on a real film or lamp |
| Last count on clips that nobody has looked at | Seeds 1350 to 1499 are kept for it. Run them once, on the version that is to be released |
| `vendor/zbus` | Take it out when `accesskit_unix` allows a newer one |
| The ffmpeg in the installers | Build it again so that it can open BMP, TIFF and JPEG pictures |

## After version 1

The aim is to do everything Tracker can. [FEATURES.md](FEATURES.md) lists each part and its release.

1. School practicals (1.1): the guide through `g` by free fall, a pendulum, a mass on a spring and conservation of momentum is there.
2. The rest of the small, common tools: more choices for exports, a packaged Linux app.
3. The rest of motion models.
4. Many objects at once. Moving cameras are there.
5. Tracking through video filters, then webcam. Numbered pictures can be opened.
6. The library, lesson pages and languages.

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
   A circle that was dragged can be meant for a block. So look for the turned rectangle that it was meant for: four sides that all lie on clear edges, with the circle about its middle. The outline with corners has to fit better than the same one with round ends, or it is a ball. Such a rectangle is cut out instead of the disc, and is drawn on the picture. If there is none, or the circle lies on a round outline, the disc is used. A circle that the program found after a click is always a disc.
   The rectangle can also be a plate behind something that is no block. So the disc is followed beside it at first. If the object leaves and the rectangle stays, the disc takes over, and the places since the two parted are to be checked.
2. Predict the next position from recent motion. Search around it, coarse to fine, by normalised cross-correlation.
3. Refine by least squares over position, rotation, size, brightness and contrast (Lucas and Kanade 1981; Baker and Matthews 2004). A parabola through the correlation peak alone leans towards whole pixels.
   Rotation and size are damped, because a plain ball shows no rotation and a free fit would wander. The last steps give less say to pixels that disagree with the rest (Holland and Welsch 1977), and a sudden change of size is refused. A steady change, as when a ball falls away from the camera, is expected to go on, so it may be faster than a sudden one. Once the size is under half or over twice that at the click, the places from there on are to be checked, because the circle can have settled on a part of the object.
A find is also refused if the inside of the circle or rectangle has another brightness than in the last picture, unless it is where the movement was taking it or has only just come to its place. What is behind the object can still match once the object has gone. A change of light looks the same, so it is read from the scenery beside the object and taken out first. This does not catch every case: scenery about as bright as the object can still hold the outline.
A find away from where the object was expected is refused if a look-alike was already near there in the last good picture. Once the object has been lost it is only accepted back close to where it should be by then; anywhere else could be another object that arrived meanwhile, so the program asks.
4. Measure against the anchor whenever it still matches, so errors do not build up. Fall back to a recent view when it does not, and carry that view's own uncertainty forward. A recent view is only taken from a confident match that still resembles the anchor, so an object passing in front is not learnt.
5. The position uncertainty comes from the image residuals and gradients, allowing for neighbouring residuals being correlated, as they are after compression. It is widened by what trials on made-up clips showed to be missing, by brightness and in a colour plane apart.
   A plain ball shows no turn, but the streak of a moving one seems to turn with its path, and that swung a point clicked off the middle round. In a colour plane the point now stays beside the middle of a round outline, if a clear one is there. By brightness a ball that shows no mark is held upright, and may turn only where it matches badly otherwise.

If the camera moved, two or more things in the background that stand still are followed too. The shift, turn and change of size they show is taken out of every mark, and its error goes into the ±.

### How it differentiates

A weighted least-squares quadratic through the nearest points, using their real times. It gives position, speed, acceleration and their covariance in one step, and does not assume even spacing. The noise level is checked against the scatter about the fits. The error bars of speeds and accelerations allow for smoothing, where the window is too wide for the motion, and for errors that neighbouring frames share. Where a bounce or a knock is marked, each side is fitted separately, and the speeds just before and after are those of the two curves where they meet. The error bars are still too small beside one that is not marked, during other quick changes such as a catch, and where there are few points. Scale uncertainty is reported on its own because it moves every point together.

## Pass marks

Measured on rendered scenes whose true motion is known, drawn by supersampling geometry rather than by the tracker's own interpolation. These marks do not show how well filmed clips are followed.

The test object is a disc of radius 12 to 20 px with a marking, contrast at least 80 grey levels, over a textured background, moving up to 25 px a frame.

| Check | Mark | On 27 December 2026 |
| --- | --- | --- |
| Position error, clean scene | RMS at most 0.02 px | 0.006 to 0.016 px in 9 scenes |
| Position error, noise of 5 grey levels | RMS at most 0.1 px | 0.014 to 0.023 px |
| Position error after lossy compression (MPEG-4, quality 3) | RMS at most 0.15 px | 0.022 px |
| `g` from a rendered 1 s throw, uneven timing, noise of 5 grey levels | within 0.5 % | 0.05 % |
| ± for distance moved, speed and acceleration, tracked throws, at least 200 scenes | holds the truth 90 to 98 % of the time | 95.2 % for distance, 94.0 % for speed, 96.8 % for acceleration, in 200 throws |
| Object hidden beside an identical one, or colliding with it at up to twice its radius a picture | never swapped | never swapped. It gave up in 8 of 216 collisions, and in 132 of 360 clips of small, fast objects |
| Object fully hidden for 5 or more frames, or leaving the frame, 50 random scenes | no confident point more than 3 px wrong | none. The worst was 0.26 px |
| The same scenes with nothing in the way | flagged in at most 2 of 50 | 0 of 50 |
| Opening a clip to a correct graph, as a scripted UI test | at most 6 user actions | **Not on every path.** 5 for a dropped clip and 6 from the file dialog. Slow motion, overlapping circles and pressing Enter take more, up to 11 |
| Tracking cost at 1080p, 20 px object | at most 2 ms a frame on one core of an i7-10700K | **Not measured on that computer.** 1.0 to 1.3 ms on average, and at most 4.4 ms for one frame, on one core of a 2.8 GHz Intel Xeon cloud computer |

The last column was measured on Linux, on version `ebd061d`, with the scenes of the repository's own tests. The program that measured the cost is not in the repository. The mark for ± does not cover `g` from a curve fitted to a fall. The [limits](#limits-to-state-in-the-app) say how often that ± holds.

Speed is measured against the current version, stage by stage, on the same clips and machine. Whatever the numbers are is what gets reported.

## Limits to state in the app

- With ffmpeg 4.4, clips stored as mirrored show the wrong way round. The version the installers bring must not have this fault.
- One camera sees one plane. Something nearer the camera than the scale by a fraction `d` of the camera distance reads about `d` too large.
- Numbered pictures carry no times, so every time and speed is as right as the number that was typed for them. A missing number is taken for a missing picture.
- Rolling shutters time each row of the sensor differently. Fast motion along the readout direction is slightly stretched or squeezed.
- Error bars cover image noise and tracking, not a wrong scale length.
- Several marks along one ruler can correct a bulging lens and allow for a camera tilted along the ruler. They cannot show a camera turned sideways, a ruler that is nearer or further than the motion, a ruler that leaned towards or away from the camera, filmed from far away with 3 times zoom or more, or a first or last mark that is a few pixels out of place. The ± assumes that the camera was square on sideways to within 3 degrees, as one standard error. That is an assumption, not a measurement.
- A rectangle corrects a tilted camera, but only for motion in its own plane. In a made-up clip seen from 30 degrees aside and 20 above, `g` came out 6 % too large without it and right to 0.1 % with it. With the ball 0.3 m in front of the rectangle and the camera 3 m away, it was 14 % too large with it as well, and the ± does not show that. The ± allows for the error of placing the corners, not for wrong sides. Which side is the width is a guess from the picture: right for an upright rectangle and a camera held level, up to 60 degrees aside and above, but not for a rectangle on its tip or a camera on its side. So the window shows it and can turn it, and the command line keeps the order given and says it.
- The distance along a path is least sure where a followed object rests or creeps. Marks that wander there look like slow movement and can add more than the ± says.
- One straight edge corrects a lens that bends the picture evenly all round. It takes at least 4 points, because 3 always fit some bend and hide a bad click. Nothing can tell whether the edge is really straight. Averaging runs, estimates for gaps and collisions do not work with either correction yet, and say so.
- Measuring from something at rest takes out shifts of the camera only. A camera that turned or zoomed, or a thing at rest that is nearer or further than the motion, leaves an error that the ± does not cover. It does not work with a rectangle or marks along a ruler, and says so.
- Fixed points take out a camera that turns or zooms on one spot, not one that is carried along, and not the bending of the picture by a rolling shutter. A frame with fewer than two of them in sight has no result. Checked on made-up clips only.
- Wavelengths are read off a scale that allows for gratings and prisms. With only two known lines nothing checks it, so no ± is given. Checked on drawn spectra only.
- Positions are relative to the place clicked. If that is off the centre of something that spins, the point circles with it. A plain ball is held upright, so that its blur does not make the point circle, but one that is small, fast or in front of busy scenery can still do so a little. So click near the middle. Scenery in the clicked view can also shift the whole track by a few hundredths of a pixel. Speeds, accelerations and distances moved are not affected by a shift.
- A plain, unmarked object can be a few tenths of a pixel out as it crosses a sharp edge in the background. A mark on it helps.
- In filmed clips, most pendulums are followed, but dropped balls are usually lost part of the way, and sliding objects often. A ball that falls away from the camera is followed further than before, but not to the end as a rule: in 5 films set aside for the test, one start each gave 62 of 145 places, up from 21, and one was followed to the end. In 50 other films, nearly all from one laboratory and most of them slow, one start each gave 835 of 2,375 places. All 8 wrong ones were on the list to check. Falling pens were hardly followed: 3 of 83 places. When a script clicked again wherever tracking stopped, 2 places in 1 film were wrong and not on the list: the circle had stayed on something in the background that the ball had just passed. Until that is repaired, free fall, throws, ramps and collisions may have to be marked by hand, one click a frame. The aim is that the program always stops and says so when it is unsure, but it does not yet. When it had to guess the size of an object in a filmed clip, it has followed the background instead without noticing. That is being repaired too, and version 1 will not be released until it never happens on our test clips.
- The ± on `g` has been counted on made-up falls only, not on filmed ones. It should miss the true value about 1 time in 20. Blur can draw the followed circle along the streak, more and more as the object speeds up. A curve takes that for a part of `g` and its scatter does not show it, so the ± adds it from how far the object moves for its size. On 1,360 falls that were not used to work this out, 1,279 of them with a curve, the true `g` lay outside the ± in 50 (3.9 %). Without the addition it was 250 (19.5 %). With larger balls it was 19 of 669 (2.8 %) and with small ones 31 of 610 (5.1 %). The middle one of all the ± went from 0.7 % to 1.5 % of `g`.
- That ± is wider than it has to be when a fast ball was followed well. Small balls that were followed well were never outside it in 176 falls, and less than half of it would have been enough. It hardly changes for objects that move less than twice their radius from picture to picture. It takes the shutter to be open for half the time between pictures. If a camera keeps it open for longer, as in poor light, the ± can be too small, and the program says so where the streaks may be long. Speeds and accelerations in the table do not allow for this yet. No error in the length is included in these counts.
- A small object is often followed to the wrong place. On made-up falls of balls with a radius of 4.5 to 8 pixels, a place was more than half a radius off in 864 of 1,171 clips with a curve. The true `g` lay outside the ± in 83 of them (7.1 %), and each of the 83 had such a place. So below 8 pixels the program says that the object is small and that every place should be checked. In four steps from 8 to 14 pixels it was 2.5 to 4.7 %.
- In made-up falls with larger balls, the typical error of `g` is 0.4 % at 30 pictures a second and under 0.1 % at 60. No error in the length is included.
- Small balls filmed at 30 pictures a second are often not followed all the way. In made-up clips, following often stops after a few pictures, because the ball is smeared into a streak. Then click it again, drag from the object's middle to its edge, or mark it by hand. Filming closer helps.
- Objects that slide, such as a block on a ramp, are usually not found by a click. Drag from the object's middle to its edge, and stop slightly short of the edge rather than past it. The program then looks for the block's own outline. If it shows a rectangle that fits the block, that is what it follows. If it shows a circle, it found no clear rectangle: the circle can drift along the block, and the program does not always say so. In 12 films of a small block and of a book that had been set aside, with two drags each, 952 of 2,036 places were right, up from 440 with circles only. In 178 places the circle was wrong and not on the list to check, and now it is 72, of which 66 are in two drags on the book where no rectangle was found. One drag on the book got worse: it has 4 such places, where the circle had none because it stopped early. These films were scored a second time, after a repair, so they are no longer a fresh test. The true places of the book were measured for this, and can be 10 pixels out. "Right" is within a quarter of the drawn radius, which is only 6 pixels after a short drag. A hand over the block when you drag, strong light on it, or an end in front of something equally dark can hide the rectangle. The list to check holds many right places too, and needs a camera that stands still. Check every place, and that the outline stays on the block. Do not trust an acceleration from a run with places to check.
- Only things with four straight sides get a rectangle. In made-up pictures, 7 of 2,000 balls that were drawn round roughly, many of them badly smeared, were taken for a block. If a ball shows a rectangle, drag again, closer to its middle and edge. If something that is no block lies before a plate or a brick, the rectangle can show the plate until the object has left it.
- An object cut off by the edge of the picture may not be followed. In one film of a slow, heavy ball, tracking stopped after the first place, also after a drag from its middle to its edge. Mark such an object by hand.
- On real films, look at the circle before you say yes. When the program showed a circle at a fall, a quick yes to the first one followed something else in 19 of 165 clicks, about 1 in 9. That was in 12 films from one set-up. Several circles were offered 63 times, all at falls, and the first was wrong in 20 of them.
- If two circles show and the dashed one is right, click it, then click it again to say yes. Where circles overlap, the first click turns to the one whose middle is nearest and asks; click again to say yes. That is one action more. Once a circle has been turned to, any click in it says yes to it, even on a dashed circle inside it. A click just outside a small ball lies only in the disc behind it: it says yes to the disc if that is solid, and otherwise turns to the disc. So check which circle is solid before each click. If it is the wrong one, press "Next circle", or drag from the object's middle to its edge, which is one action and works where they overlap too.
- A drag in the enlarged picture does nothing. Drag on the video itself.
- After typing the first length, click the object straight away: that click sets the length, and the program shows a circle and asks. Then a clip from the file dialog takes 6 actions to the graph, also when nothing is found at the click and you drag instead, and a dropped one 5. Pressing Enter before the click adds one action, unless the program is then sure of the object and does not ask. When the length is changed later, it needs Enter.
- Slow motion adds one action where the speed has a button beside the tape, and two if it is typed there: 7 and 8 from the file dialog to the graph, and one less for a dropped clip. A narrow window has a list instead, which adds two, or four if the speed is typed: 8 and 10 from the file dialog, or 9 and 11 with Enter. Overlapping circles add one more. So 6 is not reached for slow motion from the file dialog, for a typed speed, nor for overlapping circles in a clip from the file dialog.
- In rendered scenes, motion blur that builds up is followed. An object already streaking in the picture after the click may be refused; click where it is just as blurred.

## Order of work

Plan and checks; rendered scenes with calibration, derivatives and fits; decoding and tracking; command line; app; packages and screenshots; benchmarks and README. Each lands as a pull request on green CI after a separate review.
