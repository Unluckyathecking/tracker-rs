# Security

## Reporting a problem

Please do not open a public issue. [Report it privately](https://github.com/Unluckyathecking/tracker-rs/security/advisories/new) instead. The same form is under **Security**, then **Report a vulnerability**. You need a GitHub account.

Say what happens, on which system and with which version of ffmpeg. If a file sets it off, explain how to make one, and do not attach a video that shows people.

This is a small project, so we cannot promise how fast we will answer. Please give us time to fix the problem before you write about it.

## What counts

People open files that they were sent by somebody else, so those files must not be able to do harm. That means videos and saved projects. Tell us privately if such a file can:

- run a command or start another program
- read, change or delete files other than the one opened, or send anything over the network
- crash the program in a way that might let it do either of these
- use up memory or disk space until the computer stops responding

Problems in how we build and check the code count too, such as a way for a pull request to change something it should not.

A fault in ffmpeg itself should go to [its own security team](https://ffmpeg.org/security.html). If the way we run ffmpeg makes it worse, tell us as well.

A wrong measurement, or a file that will not open, is an ordinary bug and belongs in a public [issue](https://github.com/Unluckyathecking/tracker-rs/issues/new/choose).

## Versions

There are no releases yet. Fixes go into the `main` branch.
