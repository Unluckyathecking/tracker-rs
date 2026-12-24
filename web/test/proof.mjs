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
 * Chrome on a Mac is then up to 45 levels off in brightness. So it is printed but not judged,
 * and the clip must say that light cannot be measured in it. */
const levelsVary = (name) => name.includes("hdr");

/** Clips that must end in a warning. Every frame that comes must be right all the same,
 * wherever reading starts. */
const damaged = (name) => name.includes("damaged");

/** Clips that fail at the start in a browser that plays others of their kind. The first
 * is damaged there. The second is sound, but some browsers want what was cut off it. */
const BAD_START = ["vp8-damaged-start.webm", "h264-after-cut.mkv"];

/** What is wrong with the reason given for not playing a clip. */
function misblamed(browser, name, problem) {
  const file = BAD_START.includes(name) && expected(browser, name.split("-")[0]);
  return /damaged/.test(problem) === file ? [] : [`blames the wrong thing: ${problem}`];
}

const levels = (off) => off.map((most) => most.toFixed(2)).join(" ");

/** What is wrong with a clip that opened. */
function faults(browser, name, clip) {
  if (clip.fault) return [clip.fault];
  const found = [];
  const shownNear = NEAR_SHOWN + (TOO_BRIGHT[`${browser} ${name}`] ?? 0);
  const colour = NEAR_COLOUR + (COLOUR_MOVED[`${browser} ${name}`] ?? 0);
  if ((clip.noLight !== null) !== levelsVary(name)) found.push(`light: ${clip.noLight ?? "offered"}`);
  if (!clip.size) found.push("size");
  if (!clip.count) found.push("number of frames");
  if (!(clip.times < 1e-9)) found.push(`times differ by ${clip.times} s`);
  if (damaged(name) && !clip.all.problem) found.push("no warning");
  for (const part of ["all", "middle", "last", "shown"]) {
    const { frames, misplaced, wrongTimes, off, problem } = clip[part];
    if (problem && !damaged(name)) found.push(`${part}: ${problem}`);
    if (frames === 0 && !problem) found.push(`${part}: no frames`);
    if (misplaced > 0) found.push(`${part}: ${misplaced} frames like their neighbours`);
    if (wrongTimes > 0) found.push(`${part}: ${wrongTimes} times`);
    if (levelsVary(name)) continue;
    const near = part === "shown" ? [shownNear, shownNear, shownNear] : [NEAR, colour, colour];
    if (!off.every((most, plane) => most <= near[plane])) found.push(`${part}: off by ${levels(off)}`);
  }
  return found;
}

let bad = 0;
for (const browser of process.argv.slice(2)) {
  const { version, result } = await run(browser, "out", "proof.html", 420);
  console.log(`\n${version} on ${process.platform}, isolated: ${result.isolated}`);
  for (const [name, clip] of Object.entries(result.clips)) {
    // Without its first picture a clip may be refused at once.
    const wanted = expected(browser, name) && name !== "vp8-damaged-start.webm";
    const refused = () => (wanted ? [clip.problem] : misblamed(browser, name, clip.problem));
    const wrong = clip.problem ? refused() : faults(browser, name, clip);
    const right = clip.problem
      ? `not played: ${clip.problem}`
      : clip.fault
        ? ""
        : clip.all.problem
          ? `${clip.all.frames} frames, ${clip.middle.frames} from the middle, ${clip.last.frames} at the end, ` +
            `off by ${levels(clip.all.off)}, then: ${clip.all.problem}`
          : `${clip.all.frames} frames, off by ${levels(clip.all.off)}${levelsVary(name) ? " (not judged)" : ""}, ` +
          `shown ${levels(clip.shown.off)}, ` +
          `${clip.rate.toFixed(0)} frames/s, page held ${clip.held.toFixed(0)} ms${wanted ? "" : " (a surprise)"}`;
    console.log(`${wrong.length ? "WRONG" : "right"} ${name.padEnd(26)} ${right} ${wrong.join("; ")}`);
    bad += wrong.length > 0;
  }
}
if (bad) console.error(`${bad} clips are wrong`);
process.exit(bad ? 1 : 0);
