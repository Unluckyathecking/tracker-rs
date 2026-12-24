# Open Physics Tracker

[![CI](https://github.com/Unluckyathecking/tracker-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Unluckyathecking/tracker-rs/actions/workflows/ci.yml?query=branch%3Amain)

Measure how an object moves in a video: its position, speed and acceleration, with uncertainties.

**It is not ready for schoolwork yet.** The window opens and you can try it, but nothing has been released, and much of what is planned is missing. If you need to analyse a video today, use [Tracker](https://opensourcephysics.github.io/tracker-website/).

What you can do in the window so far:

- Open your clip, or try the sample. Drag along something whose length you know, and type how long it is.
- Click the object, and look at the circle that the program shows. If it sits on your object, click in it. If not, drag from the object's middle to its edge. The program then looks for the object in each frame. Or choose "Mark by hand", and click the object in one frame after another.
- See a graph of its position, velocity or acceleration, with uncertainties, and fit a curve to its position.
- Save your work, or save the table as a CSV file for a spreadsheet.

It can measure several objects in one clip, one after another. In filmed clips it can't follow falling or sliding objects by itself, so mark those by hand. It does not always notice that it has lost the object. So always play the video afterwards and check that the circle stays on it. It can also put a small, fast ball in the wrong place with no sign of it. So stop at several frames and compare the point with the picture. If any point is off, mark the ball by hand. If the circle leaves the object, go to the first frame where it is wrong and press "It went wrong here".

![The window with the sample clip, a thrown ball drawn by the computer. On the left is the video, with a dot on each place where the ball was found and a line along a 1 m ruler. On the right is a graph of height against time in seconds: the points rise to 1.2 m and fall again, with a parabola through them. Below it is the acceleration, −9.810 ± 0.084 metres per second squared, with a note on what the uncertainty leaves out.](docs/pictures/graph.png)

The clip in this picture is drawn by the computer, so the value of `g` comes out closer than it usually would from a filmed clip.

## Getting it

There is no release yet. Version 1 is planned for Windows and macOS. [PLAN.md](docs/PLAN.md) says what it will do, and [FEATURES.md](docs/FEATURES.md) lists what comes after it.

Until then you can build it yourself. [CONTRIBUTING.md](CONTRIBUTING.md) explains how, and how to open the window or use the command line.

When we change how the downloads are made, GitHub keeps [trial builds](https://github.com/Unluckyathecking/tracker-rs/actions/workflows/package.yml) with the run, for people who are signed in there. They are for trying out the downloads and are not releases. They are unsigned, so Windows and macOS warn about them. [How they are made](packaging/README.md).

## Guides to school practicals

Guides to free fall, collisions, a pendulum, a mass on a spring and a ball falling in a liquid are written, and will be on the project's website when it is up.

## How accurate it is

Tests check these limits on every change to the code. The clips are drawn by the computer, because only then is the true motion known exactly. They show a marked ball 24 to 40 pixels across on a patterned background. They do not show how well a filmed clip will be followed.

In our tests on filmed clips, most pendulums can be followed automatically. Falling objects and sliding blocks often have to be marked by hand. Sometimes the program has followed the background instead without noticing.

In the tests on made-up clips, except for `g` from the grainy throw, each one starts from the ball's exact centre and size, which a real click will not give.

Errors in position are typical (RMS) errors in each direction, across and up.

| What is measured | The test fails unless |
| --- | --- |
| Position in a clean clip | the error is at most 0.02 pixels |
| Position in a grainy clip (noise of 5 grey levels out of 255) | the error is at most 0.1 pixels |
| Position in a compressed clip (MPEG-4, a little noise) | the error is at most 0.15 pixels |
| `g` from a one-second throw, grainy or compressed | it is within 0.5 % of the true value |
| 95 % intervals for distance moved, speed and acceleration, over 200 grainy throws | they hold the true value 90 to 98 % of the time |
| A ball that passes behind a post, in 50 clips | no position is given that is more than 3 pixels wrong |

The test of 95 % intervals does not cover `g` from a curve fitted to a fall. The ± on that `g` does not hold yet. [PLAN.md](docs/PLAN.md#limits-to-state-in-the-app) has the figures.

The tests are in [`tracking.rs`](crates/core/tests/tracking.rs) and [`tracking_physics.rs`](crates/core/tests/tracking_physics.rs). An error bar covers the tracking and the error of placing the scale. It does not cover a wrong length typed in for the scale, or axes that were put or turned wrongly. [PLAN.md](docs/PLAN.md#limits-to-state-in-the-app) lists the other limits.

## Helping

Ideas and problem reports are welcome in the [issues](https://github.com/Unluckyathecking/tracker-rs/issues). [ARCHITECTURE.md](docs/ARCHITECTURE.md) shows how the code fits together. Please report security problems [privately](SECURITY.md).

## Licence

[MIT](LICENSE). Video is read by [ffmpeg](https://ffmpeg.org), a separate program under its own licence.

Not connected with Open Source Physics or its Tracker program.
