# Features compared with Tracker

[Tracker](https://opensourcephysics.github.io/tracker-website/) is a free, long-established video analysis program from Open Source Physics. Open Physics Tracker aims to do everything it can, and this page says when each part is due. Not connected with Open Source Physics or its Tracker program.

**Nothing is released, so there is nothing to install yet.** If you need to analyse a video today, use Tracker. It will do more than ours for a long time.

"Now" says what the code does today:

- **Yes**: a test covers it, and it was seen working in the real window on Linux on 27 December 2026. For the command line, tests are enough. It does not mean that it works on every clip.
- **Partly**: some of it is there. The last column says what is missing.
- **No**: you cannot use it yet.

Following an object is "partly", because filmed falls, throws and sliding objects are often lost part of the way and have to be marked by hand. [The plan](PLAN.md#limits-to-state-in-the-app) has the numbers.

## Releases

The numbers give the order, not dates. "1" means version 1. Some parts of later releases came early and will be in version 1.

| Release | Main contents |
| --- | --- |
| 1 | Clip to graph in a few steps, several objects in one clip, tape measure, table, fits, exports |
| 1.1 | Guided modes for school practicals |
| 1.2 | The rest of the small, common tools. Several are there already |
| 1.3 | Motion models drawn on the video |
| 1.4 | Centre of mass, then vectors and sums |
| 1.5 | Moving cameras and known points |
| 1.6 | Many objects at once |
| 1.7 | Video filters, then image sequences and webcam |
| 1.8 | Spectrum and line profiles, then spectroscopy |
| 1.9 | Tracker's files, library, lesson pages, languages |

"After 1" means after version 1, with no number decided yet.

## Opening and playing a video

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Common video files and animated GIFs | 1 | Yes | Read through ffmpeg, which comes with the installer |
| True frame rate for slow-motion or time-lapse clips | 1 | Yes | A "filmed at" setting, with each frame's own time read from the file |
| Play, pause and step through frames | 1 | Yes | Same idea |
| Start frame and end frame | 1 | Yes | Drag the ends of the timeline. The whole clip is used unless you change it |
| Time zero at a chosen frame | 1 | Yes | Set from the timeline |
| Step size | 1.2 | Yes | In the box that the clock opens. Following still looks at every frame |
| A start time that you type | 1.2 | No | Set from the timeline |
| Play speed, looping, jump to a frame or time, zoom | 1.2 | Yes | In the box that the clock opens, and with the wheel or keys on the picture |
| Several clips open in tabs, with tracks copied between them | 1.9 | No | Same idea |
| Numbered images | 1.7 | Yes | Opened like a clip, once the time between them is typed. One alone opens for measuring |
| Zipped images, pasted pictures, adding or removing frames | 1.7 | No | Opened like a clip |
| Webcam recording (not confirmed on a public page) | 1.7 | No | Record, then carry on as with any clip |
| Opening a clip or project from a web address | 1.9 | No | Part of the library |

## Correcting the picture

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Perspective filter for a tilted camera | 1 | Yes | Mark a rectangle of known size, in the camera correction tool or with `--rectangle` |
| Radial distortion filter for wide-angle lenses | 1 | Partly | Mark points along an edge that should be straight, in the same tool or with `--straight-edge`. Tracker also offers named lens types |
| Brightness, contrast, highlights, shadows, greyscale, negative | 1.7 | Yes | The tool "Change the picture". Only what is shown. Tracking uses the original |
| Rotate, mirror, resize, deinterlace | 1.7 | Partly | Deinterlacing, as "Take away stripes". Only what is shown. Tracking uses the original. The others would move the marks |
| Strobe and ghost trails | 1.7 | Yes | Only what is shown. Tracking uses the original |
| Subtracting a background picture, and sum or average of frames | 1.7 | Yes | Only what is shown. Tracking uses the original |
| Ordering, pausing and copying filters between clips | 1.7 | Partly | One list of filters for each clip. It cannot be copied to another clip yet |

## Setting the scale and axes

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Calibration stick | 1 | Yes | Drag along something of known length |
| Movable, tilting axes | 1 | Yes | Same idea |
| Choice of length unit | 1 | Yes | Typed with the length |
| Mass, time and angle units, number formats, comma or point for decimals | 1.2 | Yes | One place for all of them: "Units and numbers". Units are kept with the project, the rest with the program. The command line has no decimal comma |
| Setting the tilt from a line of known angle, and a grid over the picture | 1.2 | No | Options on the axes |
| Several calibration sticks | 1.5 | No | Same idea |
| Calibration points and offset origin | 1.5 | No | One tool: mark a point and type where it is. Two points can set scale and angle |
| Scale, origin or angle that changes during the clip | 1.5 | Yes | The tool "The camera moved". Takes out the shift, turn and zoom of the camera with fixed points in the background. Not for a camera that is carried along |
| Reference frames that move with an object | 1.5 | Partly | The tool "Relative motion" shows the motion of one object as seen from another. The main graph and the axes do not follow it |
| World view, with the axes held still | 1.5 | No | Same idea |

## Tracking objects

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Autotracker | 1 | Partly | Check the circle that the program shows, then click in it. Its size is found for you and can be changed. Falls, throws, ramps and collisions often have to be marked by hand |
| Pausing when the match is poor | 1 | Partly | The goal is for ours to stop and say so whenever it is unsure. It does not always do that yet |
| Marking points by hand | 1 | Yes | One click for each point, from the start or where automatic tracking stops. You choose how many frames each click moves on |
| Several objects in one clip | 1 | Yes | Followed or marked one after another. They share one length and one table |
| Smoothing the motion | 1 | Yes | One control |
| Choice of smoothing filter, compared with the original | 1.2 | No | Moving average, Butterworth and Savitzky-Golay |
| Choice of how speed is worked out, including one for bounces | 1.2 | Partly | The tool "Bounces". Mark a bounce or accept a proposal, and each side is worked out separately. There is no choice of method |
| Nudging points, typing positions, editing many points together | 1.2 | Yes | Nudge with the arrow keys, or type a position with its ±. Rows chosen in the data table can be moved, left out, taken back or deleted together |
| Finding and filling gaps | 1.2 | Yes | The tool "Gaps between points". Filled points look different, carry a label in exports, and never count as measurements |
| Names, colours, markers and hiding of tracks | 1 | Yes | A menu on each object |
| Notes on tracks, locking and copying them | 1.2 | No | In the same menu |
| Trails, paths and labels on the video | 1.2 | Yes | The tool "Trails and labels". For each object: nothing, the current point, the last points, all up to now or the whole track, joined or not, with names, frame numbers or times. Places to check are always told. Saved videos follow it |
| Match settings: extra key frames, shape, drift control, search area, search along a line | 1.6 | No | Automatic first, with the settings there for hard clips |
| Marking a point beside the object being followed | 1.6 | No | Move the mark away from the match |
| Autotracking axes, calibration points and picture corners | 1.5 | Partly | The length and the axes go along with the fixed points of a camera that moved. Picture corners do not |
| Autotracking measuring tools and colour regions | 1.8 | No | Attach them to a tracked object |
| Copying the match scores | 1.6 | No | Extra columns in the table |
| Many objects | 1.6 | No | Followed together in one pass |

## Measuring in the picture

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Tape measure | 1 | Yes | Fixed in the picture, with readings in the table |
| Protractor, and measuring tools attached to tracked objects | 1.2 | Partly | The protractor is there, with readings in the table. Measuring tools cannot be attached to tracked objects yet |
| Rulers drawn along the measuring tools | 1.2 | No | Same idea |
| Circle fitter | 1.4 | Yes | From marked points or a track. Its centre can set the origin and its radius the scale. It says when the points cover too short an arc or are not on a circle |
| Drawings and labels on the video | 1.4 | Yes | Lines, arrows, ellipses, rectangles and text, for the whole clip or for chosen frames, also in a saved video. No choice of size or thickness yet |

## Reading graphs and tables

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Graphs of position, speed and acceleration | 1 | Yes | With error bars |
| Data table beside the graph | 1 | Yes | A tool that shows the table beside the video. It has the columns of the saved table |
| Momentum | 1 | Yes | For two objects, before and after they collide. ± is given only if all the points were marked by hand. Otherwise it says that ± is not known |
| Kinetic energy, path length and angular motion | 1.2 | Yes | Kinetic and potential energy from a mass that you type, and the kinetic energy of a collision. The distance along the path. The angle, angular velocity and angular acceleration about the origin, a clicked point or another object, with period and frequency. They are not on the main graph |
| Comparing objects | 1 | Yes | All are drawn on the same graph |
| Motion of one object as seen from another | 1.2 | Yes | The tool "Relative motion". Measured from something at rest in the background, it also takes out a camera that shook or shifted, but not one that turned or zoomed |
| Any quantity against any other, with a line of best fit | 1.2 | Yes | The tool "Any graph". The ± along both axes counts |
| Stacked graphs | 1.2 | Yes | One graph until you add more, up to three against the same time. Curves and tools use the chosen one. A small window shows one at a time |
| Zooming, moving and setting the limits of a graph | 1.2 | Yes | With the wheel, a pinch, keys or typed numbers. The graph says how many points are in view |
| Picking points on the graph to find them in the video | 1.2 | Yes | Click a point on the graph or a row of the table |
| Choosing, sorting and formatting columns | 1.2 | Partly | Columns can be chosen and sorted. Their units and decimal sign follow "Units and numbers". They always show the figures that the ± allows |
| Calculated columns, saved for next time | 1.2 | Partly | Type a formula using other columns. It is kept in the project, not yet for the next one |
| Typed notes in the table | 1.2 | Yes | A note at any frame, in the table and in copied and saved ones |

## Analysing data

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Slope and area on a graph | 1 | Yes | Gradient and area under the line |
| Curve fits with uncertainties | 1 | Yes | Line, parabola, sine, damped sine and exponential |
| Fitting only some points | 1 | Yes | Drag the two handles on the graph |
| Setting values in a fit by hand, or holding some fixed | 1.2 | Partly | In "Your own curve": type a number and tick Hold. Not yet for the built-in curves |
| Curves you define, saved for next time | 1.2 | Partly | Type the equation in "Your own curve". It is kept in the project, not yet for the next one |
| Statistics for all or some points | 1.2 | Yes | Smallest, largest, mean, spread, standard error and count |
| Typing or pasting in other data to plot and fit | 1.3 | Yes | The tool "Your own data": paste, type or open a .csv file. Needs a clip open. Its reader, sheet, is for outside models too |
| Fourier spectrum | 1.8 | Yes | The tool "Frequencies", for one object at a time. Fits waves at the real times, so points may be missing. Says when the clip is too short, the pictures too far apart or the points uneven |

## Modelling and combining motion

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Models from position equations or from forces, in x and y or polar form | 1.3 | Partly | Type the equations, or begin with a ready-made model, and see the motion on the video and the graph, with how far it is from the points. In x and y so far, polar form later |
| Adjusting a model by dragging its numbers | 1.3 | Yes | The video and graph follow |
| Models that start from a tracked object, run for part of a clip, or hand over to another | 1.3 | Partly | Starts at the first point or at the point in the current frame. The rest later |
| Two bodies with forces between them | 1.3 | No | After models of one object |
| Models from a spreadsheet or simulation, updating as they change | 1.3 | No | From a file or the clipboard. A direct link to simulations comes last |
| Turning a model into an ordinary track | 1.3 | No | Same idea |
| Centre of mass | 1.4 | Yes | Choose the objects to include and type their masses. ± only if all points are marked by hand |
| Arrows for velocity, acceleration, momentum and net force | 1.4 | Partly | On the video, for the chosen object, with ± and units. No arrow where its direction is not known. They can be stretched, but not moved to the origin |
| Force diagrams: vectors, tip-to-tail and sums | 1.4 | Partly | On a video, with a ± for the sum. Not yet on a picture or a blank page |

## Light and spectra

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Brightness and colour along a line | 1.8 | Yes | Any angle, averaged over a chosen width, with peaks and the distance between fringes |
| Brightness and colour in a region, over time | 1.8 | Partly | Rectangle or ellipse, as a graph and a column of the table. No shape that you draw yet |
| Spectroscopy | 1.8 | Yes | The tool "Spectrum". Set the scale from two or more known lines, then read wavelengths with their ±. A single picture will do |

## Saving, sharing and teaching

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Its own project files | 1 | Yes | A format of our own |
| Copying data or saving it as text | 1 | Yes | Copy for spreadsheets, CSV and .xlsx |
| Copying or saving graphs as pictures | 1 | Yes | Save as PNG or SVG, or copy. The command `opt-track` can save them too. With several graphs, the chosen one or all under one another |
| Choosing what to export: columns, objects, separators, full precision | 1.2 | Partly | You choose the columns that are copied. A saved table always has all of them, at full precision |
| Exporting video with the tracks drawn on it | 1.2 | Partly | An MP4 of the part in use, which most web browsers cannot play. No GIF or pictures yet |
| Printing, and pictures of any view | 1.2 | No | Same idea |
| One file holding the clip, the work and handouts | 1.9 | No | With a title, description and keywords |
| Opening Tracker's files (`.trk`, `.trz`), whole or in part | 1.9 | Partly | Dropped on the window, from the open dialog, or with the command `opt-track import`. As far as the format is publicly documented |
| Library of clips and projects, with search | 1.9 | No | Local folders and shared online collections, which you can also make |
| Notes and pages of instructions | 1.9 | No | Shown beside the video |
| Hiding features for beginners | 1.9 | No | A teacher can save the choice in a project |

## Running the program

| Tracker feature | Release | Now | How ours does it, or will |
| --- | --- | --- | --- |
| Windows and macOS apps | 1 | Partly | Built and started by automatic tests on both. Not signed, not released, and not yet tried by a person |
| Undo and redo | 1 | Yes | Same idea |
| Browser version | After 1 | No | It opens to students once marking by hand works there |
| Marking points on a tablet without a keyboard | After 1 | No | Needs the browser version |
| Linux app | 1.2 | Partly | An archive to unpack is built and started by automatic tests. Nothing is released |
| Running from a USB stick, and notice of new versions | 1.2 | Partly | A portable Windows build is made. No notice of new versions yet |
| Text and icon size, hints, help you can search | 1.2 | Partly | Any tool can be found by name. No choice of text size or searchable help yet |
| About 30 languages | 1.9 | No | English first. Tracker is well ahead here |

Tracker also has settings for its Java version, memory, video engine, stored web files and when to redraw, and can start other programs first. Most of these come from how it is built, so ours has nothing planned to match them.

## Also planned in ours

We did not find these on the public pages we read, but Tracker may still have them.

| Feature | Release | Now | Why |
| --- | --- | --- | --- |
| Error bars on position, speed and acceleration | 1 | Yes | So you can see how far to trust each point |
| Autosave and a sample clip | 1 | Yes | Nothing lost in a crash, and something to try first |
| Command line | 1 | Yes | For repeating the same work on many clips |
| Averages of repeated runs | 1 | Yes | The next clip with the same settings, and the mean of all the runs with its spread |
| Guided modes for school practicals | 1.1 | Partly | Led step by step to g by free fall or from a pendulum, to the constant of a spring, or to the momentum before and after a collision |

## What was checked

Tracker 6.3.5, released on 22 June 2026, was checked on 24 December 2026. We read every page of its [online help](https://opensourcephysics.github.io/tracker-website/help/frameset.html), its [PDF manual](https://opensourcephysics.github.io/tracker-website/download/tracker_help.pdf), the [Data Tool help](http://www.opensourcephysics.org/online_help/tools/data_tool_help.html), and the whole [change log](https://opensourcephysics.github.io/tracker-website/change_log.html), from version 3.00 (December 2009) to 6.3.5. The program itself was not run, so anything missing from those pages is missing here. If you spot something, open an issue.

See [the plan](PLAN.md) for how it will be built.
