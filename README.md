# Open Physics Tracker

[![CI](https://github.com/Unluckyathecking/tracker-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Unluckyathecking/tracker-rs/actions/workflows/ci.yml?query=branch%3Amain)

Measure how an object moves in a video: its position, speed and acceleration, with uncertainties.

**It is not ready to use yet.** The part that measures is tested on made-up clips, and so far it can only be used from a command line. The window is still being built. If you need to analyse a video today, use [Tracker](https://opensourcephysics.github.io/tracker-website/).

When it is finished:

- Open your clip, drag along something whose length you know, and click the object.
- Check that the circle sits on your object. The program then looks for it in each frame. You can also mark it by hand, and should expect to for free fall, throws, ramps and collisions.
- You get its position, speed and acceleration, each with an error bar.

Falling and sliding objects often can't be followed automatically yet, and the program does not always notice that it has lost the object. So always play the video afterwards and check that the circle stays on it.

<!-- PICTURE OF THE WINDOW GOES HERE. Use a made-up or sample clip, and describe the graph in the alt text. -->

## Getting it

There is no release, so there is nothing to install. It is planned for Windows and macOS. [PLAN.md](docs/PLAN.md) says what version 1 will do, and [FEATURES.md](docs/FEATURES.md) lists what comes after it.

If you write code, [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build it, test it and try the command line.

## Guides to school practicals

Guides to free fall, collisions, a pendulum, a mass on a spring and a ball falling in a liquid are written, and will be on the project's website when it is up.

## How accurate it is

Tests check these limits on every change to the code. The clips are drawn by the computer, because only then is the true motion known exactly. They show a marked ball 24 to 40 pixels across on a patterned background. They do not show how well a filmed clip will be followed.

In our tests on filmed clips, most pendulums can be followed from one click. Falling objects can't yet, and sliding blocks can't be followed at all. Those will have to be marked by hand once there is a window. Sometimes the program has followed the background instead without noticing.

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

The tests are in [`tracking.rs`](crates/core/tests/tracking.rs) and [`tracking_physics.rs`](crates/core/tests/tracking_physics.rs). An error bar covers the tracking and the error of placing the scale. It does not cover a wrong length typed in for the scale, or axes that were put or turned wrongly. [PLAN.md](docs/PLAN.md#limits-to-state-in-the-app) lists the other limits.

## Helping

Ideas and problem reports are welcome in the [issues](https://github.com/Unluckyathecking/tracker-rs/issues). [ARCHITECTURE.md](docs/ARCHITECTURE.md) shows how the code fits together. Please report security problems [privately](SECURITY.md).

## Licence

[MIT](LICENSE). Video is read by [ffmpeg](https://ffmpeg.org), a separate program under its own licence.

Not connected with Open Source Physics or its Tracker program.
