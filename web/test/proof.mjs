// Compares browsers with the desktop version: `node test/proof.mjs chrome firefox`.
// Prints a table, and fails if a clip that should work does not, or if any clip
// that opens is not right in every frame.

import { run } from "./browser.mjs";

/** Levels any block of brightness may differ by, from another decoder's rounding. */
const NEAR = 1.5;
/** The same for colour. Some browsers work it out again, to a different rounding. */
const NEAR_COLOUR = 2;
/** Safari moves the colours of most clips half a pixel right and down. Brightness, which
 * is what is tracked unless colour is much clearer, stays. It shows most in the smallest
 * clip, whose blocks are few pixels across. */
const COLOUR_MOVED = { "safari h264-cropped.mp4": 2 };
/** Shown pictures are only for looking at. */
const NEAR_SHOWN = 12;
/** Safari shows VP9 too bright, by up to 13 levels, whether or not the clip says what
 * its colours mean. What is tracked is right. */
const TOO_BRIGHT = { "safari vp9.webm": 1.5, "safari vp9-tagged.webm": 1.5 };

/** Pixels a followed place may differ by. */
const NEAR_PLACE = 0.05;
/** The same for ten-bit HEVC, which each decoder rounds to eight bits in its own way. */
const NEAR_PLACE_DEEP = 0.1;
/** Pixels further from the truth than the desktop version a browser may be. */
const WORSE = 0.01;
/** The same where contrast changes with the range of brightness. */
const WORSE_HDR = 0.05;

/** Whether a browser on a hosted runner is known to play this kind of clip. */
function expected(browser, clip) {
  const [kind] = clip.split(/[-.]/);
  if (kind === "mpeg4") return false;
  if (browser === "safari") return kind !== "av1" && !clip.startsWith("h264-10-bit");
  if (browser === "firefox") {
    if (kind === "h264") return process.platform !== "linux" && !clip.startsWith("h264-10-bit");
    return kind !== "hevc";
  }
  // Their own H.264 decoder wants the pictures that the start of this one needs and lacks.
  if (clip === "h264-after-cut.mkv") return process.platform === "darwin";
  // Chrome and Edge leave HEVC to the graphics hardware, which only the Mac has.
  return kind !== "hevc" || process.platform === "darwin";
}

/** Some browsers bring high dynamic range down to the usual one, and ffmpeg does not.
 * Chrome on a Mac is then 21 levels off in brightness. So it is printed but not judged:
 * following an object works in such a clip, but measuring light would not. */
const levelsVary = (name) => name.includes("hdr");

const levels = (off) => off.map((most) => most.toFixed(2)).join(" ");

/** What is wrong with a clip that opened. */
function faults(browser, name, clip) {
  if (clip.fault) return [clip.fault];
  const found = [];
  const shownNear = NEAR_SHOWN + (TOO_BRIGHT[`${browser} ${name}`] ?? 0);
  const colour = NEAR_COLOUR + (COLOUR_MOVED[`${browser} ${name}`] ?? 0);
  if (!clip.size) found.push("size");
  if (!clip.count) found.push("number of frames");
  if (!(clip.times < 1e-9)) found.push(`times differ by ${clip.times} s`);
  for (const part of ["all", "middle", "last", "shown"]) {
    const { frames, misplaced, wrongTimes, off } = clip[part];
    if (frames === 0) found.push(`${part}: no frames`);
    if (misplaced > 0) found.push(`${part}: ${misplaced} frames like their neighbours`);
    if (wrongTimes > 0) found.push(`${part}: ${wrongTimes} times`);
    if (levelsVary(name)) continue;
    const near = part === "shown" ? [shownNear, shownNear, shownNear] : [NEAR, colour, colour];
    if (!off.every((most, plane) => most <= near[plane])) found.push(`${part}: off by ${levels(off)}`);
  }
  return [...found, ...strays(name, clip.follow)];
}

/** What is wrong with where the ball was followed. */
function strays(name, { steps, disagreed, off, found: seen, astray: [here, desktop] }) {
  const found = [];
  if (disagreed > 0 || seen < steps / 2) {
    found.push(`followed: ${seen} of ${steps} found, ${disagreed} not as on the desktop`);
  }
  const near = name.startsWith("hevc-10-bit") ? NEAR_PLACE_DEEP : NEAR_PLACE;
  if (!levelsVary(name) && !(off <= near)) found.push(`followed: off by ${off} px`);
  if (here !== null && !(here <= desktop + (levelsVary(name) ? WORSE_HDR : WORSE))) {
    found.push(`followed: ${here} px from the truth, not ${desktop}`);
  }
  return found;
}

let bad = 0;
for (const browser of process.argv.slice(2)) {
  const { version, result } = await run(browser, "out", "proof.html", 420);
  console.log(`\n${version} on ${process.platform}, isolated: ${result.isolated}`);
  for (const [name, clip] of Object.entries(result.clips)) {
    const wanted = expected(browser, name);
    const wrong = clip.problem ? (wanted ? [clip.problem] : []) : faults(browser, name, clip);
    const right = clip.problem
      ? `not played: ${clip.problem}`
      : clip.fault
        ? ""
        : `${clip.all.frames} frames, off by ${levels(clip.all.off)}${levelsVary(name) ? " (not judged)" : ""}, ` +
          `shown ${levels(clip.shown.off)}, ` +
          `followed ${clip.follow.found} within ${clip.follow.off.toFixed(4)} px at ${clip.follow.rate.toFixed(0)}/s, ` +
          `from the truth ${clip.follow.astray.map((off) => off?.toFixed(4) ?? "?").join(" and ")} px, ` +
          `${clip.rate.toFixed(0)} frames/s, page held ${clip.held.toFixed(0)} ms${wanted ? "" : " (a surprise)"}`;
    console.log(`${wrong.length ? "WRONG" : "right"} ${name.padEnd(26)} ${right} ${wrong.join("; ")}`);
    bad += wrong.length > 0;
  }
}
if (bad) console.error(`${bad} clips are wrong`);
process.exit(bad ? 1 : 0);
