# Features compared with Tracker

[Tracker](https://opensourcephysics.github.io/tracker-website/) is a free, long-established video analysis program from Open Source Physics. Open Physics Tracker aims to do everything it can, and this page says when each part is due. Not connected with Open Source Physics or its Tracker program.

**There is no release yet.** The window can measure several objects in one clip, but parts of version 1 are still missing, such as momentum and saving a graph as a picture. If you need to analyse a video today, use Tracker. It will do more than ours for a long time.

A feature counts as done only when a test covers it and there is a picture of it working in the real window. The word "done" links to that picture. The clip in the pictures is the sample, which is drawn by the computer. Other parts may already be in the window, but they have not reached that point.

## Releases

The numbers give the order, not dates. "1" means version 1.

| Release | Main contents |
| --- | --- |
| 1 | Clip to graph in a few steps, several objects in one clip, tape measure, table, fits, exports |
| 1.1 | Guided modes for school practicals |
| 1.2 | Small, common tools: clip range, protractor, energy, calculated columns, your own curves, video export |
| 1.3 | Motion models drawn on the video |
| 1.4 | Centre of mass, then vectors and sums |
| 1.5 | Moving cameras and known points |
| 1.6 | Many objects at once |
| 1.7 | Video filters, then image sequences and webcam |
| 1.8 | Spectrum and line profiles, then spectroscopy |
| 1.9 | Tracker's files, library, lesson pages, languages |

"After 1" means after version 1, with no number decided yet.

## Opening and playing a video

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Common video files and animated GIFs | 1 | Read through ffmpeg, which comes with the installer |
| True frame rate for slow-motion or time-lapse clips | 1 | A "filmed at" setting, with each frame's own time read from the file |
| Play, pause and step through frames | 1 | Same idea |
| Start frame, end frame and step size | 1.2 | Drag the ends of the timeline. The whole clip is used unless you change it |
| Start time, or time zero at a chosen frame | 1.2 | Set from the timeline |
| Play speed, looping, jump to a frame or time, zoom | 1.2 | On the timeline and the picture |
| Several clips open in tabs, with tracks copied between them | 1.9 | Same idea |
| Numbered images, zipped images, pasted pictures, adding or removing frames | 1.7 | Opened like a clip |
| Webcam recording (not confirmed on a public page) | 1.7 | Record, then carry on as with any clip |
| Opening a clip or project from a web address | 1.9 | Part of the library |

## Correcting the picture

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Perspective filter for a tilted camera | 1 | Mark a rectangle of known size |
| Radial distortion filter for wide-angle lenses | 1 | Mark points along an edge that should be straight. Tracker offers named lens types |
| Brightness, contrast, highlights, shadows, greyscale, negative | 1.7 | Changes what you see, with the original kept |
| Rotate, mirror, resize, deinterlace | 1.7 | Same idea |
| Strobe and ghost trails | 1.7 | Shows earlier positions in one picture |
| Subtracting a background picture, and sum or average of frames | 1.7 | Mainly for spectra and dim clips |
| Ordering, pausing and copying filters between clips | 1.7 | One list of filters for each clip |

## Setting the scale and axes

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Calibration stick | 1, [done](pictures/graph.png) | Drag along something of known length, or click its two ends |
| Movable, tilting axes | 1 | Same idea |
| Choice of length unit | 1 | Chosen beside the length |
| Mass, time and angle units, number formats, comma or point for decimals | 1.2 | One place for all of them |
| Setting the tilt from a line of known angle, and a grid over the picture | 1.2 | Options on the axes |
| Several calibration sticks | 1.5 | Same idea |
| Calibration points and offset origin | 1.5 | One tool: mark a point and type where it is. Two points can set scale and angle |
| Scale, origin or angle that changes during the clip | 1.5 | Follows fixed points in the background |
| Reference frames that move with an object | 1.5 | Pick the object to measure from |
| World view, with the axes held still | 1.5 | Same idea |

## Tracking objects

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Autotracker | 1 | Click the object, then check the circle that the program shows. Its size is found for you and can be changed. Falls, throws, ramps and collisions often have to be marked by hand |
| Pausing when the match is poor | 1 | The goal is for ours to stop and say so whenever it is unsure. It does not always do that yet |
| Marking points by hand | 1, [done](pictures/by-hand.png) | One click for each point, from the start or where automatic tracking stops. You choose how many frames each click moves on |
| Several objects in one clip | 1 | Followed or marked one after another. They share one length, one zero and one table |
| Smoothing the motion | 1 | One control |
| Choice of smoothing filter, compared with the original | 1.2 | Moving average, Butterworth and Savitzky-Golay |
| Choice of how speed is worked out, including one for bounces | 1.2 | Mark a bounce, and each side is worked out separately |
| Nudging points, typing positions, editing many points together | 1.2 | From the picture, table or graph |
| Finding and filling gaps | 1.2 | Filled points look different, carry a label in exports, and never count as measurements |
| Names, colours, markers and hiding of tracks | 1 | A menu beside each object's name |
| Notes on tracks, locking and copying them | 1.2 | In the same menu |
| Trails, paths and labels on the video | 1.2 | Off until you ask |
| Match settings: extra key frames, shape, drift control, search area, search along a line | 1.6 | Automatic first, with the settings there for hard clips |
| Marking a point beside the object being followed | 1.6 | Move the mark away from the match |
| Autotracking axes, calibration points and picture corners | 1.5 | Needed for moving cameras |
| Autotracking measuring tools and colour regions | 1.8 | Attach them to a tracked object |
| Copying the match scores | 1.6 | Extra columns in the table |
| Many objects | 1.6 | Followed together in one pass |

## Measuring in the picture

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Tape measure | 1, [done](pictures/tape.png) | Fixed in the picture, with readings in the table |
| Protractor, and measuring tools attached to tracked objects | 1.2 | With readings in the table |
| Rulers drawn along the measuring tools | 1.2 | Same idea |
| Circle fitter | 1.4 | From marked points or a track. Its centre can set the origin and its radius the scale |
| Drawings and labels on the video | 1.4 | Lines, arrows, ellipses and text, for chosen frames |

## Reading graphs and tables

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Graphs of position and speed | 1, [done](pictures/velocity.png) | Across or up. Velocity can also be shown without a direction |
| Graphs of acceleration | 1, [done](pictures/acceleration.png) | Across or up, or without a direction |
| Data table beside the graph | 1 | Same idea |
| Momentum | 1 | For two objects, before and after they collide |
| Kinetic energy, path length and angular motion | 1.2 | More choices on the graph and table |
| Comparing objects | 1 | All are drawn on the same graph |
| Any quantity against any other, stacked graphs | 1.2 | One graph until you add more |
| Zooming, moving and setting the limits of a graph | 1.2 | Same idea |
| Picking points on the graph to find them in the video | 1.2 | Works from the table too |
| Choosing, sorting and formatting columns | 1.2 | Same idea |
| Calculated columns, saved for next time | 1.2 | Type a formula using other columns |
| Typed notes in the table | 1.2 | A notes column |

## Analysing data

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Slope and area on a graph | 1 | Gradient and area under the line |
| Curve fits with uncertainties | 1, [done](pictures/graph.png) | Fitted to the positions: line, parabola, sine, damped sine and exponential |
| Fitting only some points | 1 | Drag the two handles at the top of the graph |
| Setting values in a fit by hand, or holding some fixed | 1.2 | Beside each value |
| Curves you define, saved for next time | 1.2 | Type the equation |
| Statistics for all or some points | 1.2 | Smallest, largest, mean, spread, standard error and count |
| Typing or pasting in other data to plot and fit | 1.3 | Shares the reader used for outside models |
| Fourier spectrum | 1.8 | Will say when uneven times make it unreliable |

## Modelling and combining motion

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Models from position equations or from forces, in x and y or polar form | 1.3 | Type the equations and see the motion on the video |
| Adjusting a model by dragging its numbers | 1.3 | The video and graph follow |
| Models that start from a tracked object, run for part of a clip, or hand over to another | 1.3 | Same idea |
| Two bodies with forces between them | 1.3 | After models of one object |
| Models from a spreadsheet or simulation, updating as they change | 1.3 | From a file or the clipboard. A direct link to simulations comes last |
| Turning a model into an ordinary track | 1.3 | Same idea |
| Centre of mass | 1.4 | Choose the objects to include |
| Arrows for velocity, acceleration, momentum and net force | 1.4 | Can be stretched and moved to the origin |
| Force diagrams: vectors, tip-to-tail and sums | 1.4 | On a video, a picture or a blank page |

## Light and spectra

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Brightness and colour along a line | 1.8 | Any angle, averaged over a chosen width |
| Brightness and colour in a region, over time | 1.8 | Ellipse, rectangle or a shape you draw |
| Spectroscopy | 1.8 | Set the scale from known lines, then read wavelengths |

## Saving, sharing and teaching

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Its own project files | 1 | A format of our own |
| Copying data or saving it as text | 1 | Copy for spreadsheets, CSV and .xlsx |
| Copying or saving graphs as pictures | 1 | PNG or SVG |
| Choosing what to export: columns, objects, separators, full precision | 1.2 | Good defaults, with choices behind them |
| Exporting video with the tracks drawn on it | 1.2 | Video, GIF or pictures, for all or part of a clip |
| Printing, and pictures of any view | 1.2 | Same idea |
| One file holding the clip, the work and handouts | 1.9 | With a title, description and keywords |
| Opening Tracker's files (`.trk`, `.trz`), whole or in part | 1.9 | As far as the format is publicly documented |
| Library of clips and projects, with search | 1.9 | Local folders and shared online collections, which you can also make |
| Notes and pages of instructions | 1.9 | Shown beside the video |
| Hiding features for beginners | 1.9 | A teacher can save the choice in a project |

## Running the program

| Tracker feature | Release | How ours will do it |
| --- | --- | --- |
| Windows and macOS apps | 1 | Same idea |
| Undo and redo | 1 | Same idea |
| Browser version | After 1 | It opens to students once marking by hand works there |
| Marking points on a tablet without a keyboard | After 1 | Needs the browser version |
| Linux app | 1.2 | The code is already tested on Linux |
| Running from a USB stick, and notice of new versions | 1.2 | Same idea |
| Text and icon size, hints, help you can search | 1.2 | Any tool can also be found by name |
| About 30 languages | 1.9 | English first. Tracker is well ahead here |

Tracker also has settings for its Java version, memory, video engine, stored web files and when to redraw, and can start other programs first. Most of these come from how it is built, so ours has nothing planned to match them.

## Also planned in ours

We did not find these on the public pages we read, but Tracker may still have them.

| Feature | Release | Why |
| --- | --- | --- |
| Uncertainty of each position, speed and acceleration | 1 | So you can see how far to trust each point. A band on the graph shows it where it is wide enough to see, and the chosen point has its ± |
| Autosave | 1, [done](pictures/recover.png) | After a crash, the program offers the work that was not saved |
| A sample clip | 1 | Something to try first |
| Command line | 1 | For repeating the same work on many clips |
| Guided modes for school practicals | 1.1 | Conservation of momentum first, then g by free fall, pendulum, and mass on a spring |

## What was checked

Tracker 6.3.5, released on 22 June 2026, was checked on 24 December 2026. We read every page of its [online help](https://opensourcephysics.github.io/tracker-website/help/frameset.html), its [PDF manual](https://opensourcephysics.github.io/tracker-website/download/tracker_help.pdf), the [Data Tool help](http://www.opensourcephysics.org/online_help/tools/data_tool_help.html), and the whole [change log](https://opensourcephysics.github.io/tracker-website/change_log.html), from version 3.00 (December 2009) to 6.3.5. The program itself was not run, so anything missing from those pages is missing here. If you spot something, open an issue.

See [the plan](PLAN.md) for how it will be built.
