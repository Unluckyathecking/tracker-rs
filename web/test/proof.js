// Opens each clip as a student's browser would, and compares it with what the
// desktop version saw.

import { Clip, Problem } from "./clip.js";

const [ACROSS, DOWN] = [48, 27];

/** Mean value in each block of a plane, as `examples/clips.rs` has it. */
function means(width, height, at) {
  const column = (i) => Math.floor((i * width) / ACROSS);
  const row = (i) => Math.floor((i * height) / DOWN);
  return Array.from({ length: ACROSS * DOWN }, (_, block) => {
    const [i, j] = [block % ACROSS, Math.floor(block / ACROSS)];
    let [sum, count] = [0, 0];
    for (let y = row(j); y < row(j + 1); y++) {
      for (let x = column(i); x < column(i + 1); x++, count++) sum += at(y * width + x);
    }
    return sum / count;
  });
}

/** Brightness and the two colours of a picture for tracking. */
function planes({ width, height, data }) {
  const [w, h] = [Math.ceil(width / 2), Math.ceil(height / 2)];
  const luma = width * height;
  return [
    means(width, height, (i) => data[i]),
    means(w, h, (i) => data[luma + i]),
    means(w, h, (i) => data[luma + w * h + i]),
  ];
}

/** The same from red, green and blue, by the standard for pictures of this size. */
function unmixed({ width, height, data }, large) {
  const [kr, kb] = large ? [0.2126, 0.0722] : [0.299, 0.114];
  const luma = (i) => (kr * data[4 * i] + (1 - kr - kb) * data[4 * i + 1] + kb * data[4 * i + 2]) / 255;
  return [
    means(width, height, (i) => 16 + 219 * luma(i)),
    means(width, height, (i) => 128 + (112 * (data[4 * i + 2] / 255 - luma(i))) / (1 - kb)),
    means(width, height, (i) => 128 + (112 * (data[4 * i] / 255 - luma(i))) / (1 - kr)),
  ];
}

/** The most any block of each plane differs. */
const apart = (a, b) =>
  a.map((plane, p) => plane.reduce((most, v, i) => Math.max(most, Math.abs(v - b[p][i])), 0));

/** How alike two sets of blocks are, from -1 to 1, however bright each is overall. */
function alike(a, b) {
  const [middle, other] = [mean(a), mean(b)];
  const sum = (term) => a.reduce((total, v, i) => total + term(v - middle, b[i] - other), 0);
  return sum((x, y) => x * y) / Math.sqrt(sum((x) => x * x) * sum((_, y) => y * y));
}

/** How far a picture is from the desktop's, and whether it is more like that of the
 * frame before or after. */
function compare(blocks, truth, index) {
  const like = (i) => (truth[i] ? alike(blocks[0], truth[i][0]) : -Infinity);
  const misplaced = Math.max(like(index - 1), like(index + 1)) >= like(index);
  return { off: apart(blocks, truth[index]), misplaced };
}

/** Read `most` frames from `start` and compare each. */
async function check(clip, truth, start, most, picture) {
  const seen = { frames: 0, misplaced: 0, off: [0, 0, 0], wrongTimes: 0 };
  for await (const frame of clip.frames(start, picture)) {
    if (frame.index !== start + seen.frames) throw new Error(`Frame ${frame.index} out of order`);
    const blocks = picture.kind === "yuv" ? planes(frame) : unmixed(frame, clip.height >= 720);
    const { off, misplaced } = compare(blocks, truth.blocks, frame.index);
    seen.frames++;
    seen.off = seen.off.map((most, plane) => Math.max(most, off[plane]));
    seen.misplaced += misplaced;
    seen.wrongTimes += Math.abs(frame.time - truth.times[frame.index]) > 1e-9;
    if (seen.frames === most) break;
  }
  return seen;
}

const mean = (values) => values.reduce((sum, v) => sum + v, 0) / values.length;

/** Typical distance from the truth, leaving out how far off the click was. */
function astray(places, truth) {
  const both = places.map((place, i) => [place, truth[i]]).filter(([a, b]) => a?.length && b);
  const axis = (k) => {
    const errors = both.map(([a, b]) => a[k] - b[k]);
    return mean(errors.map((error) => (error - mean(errors)) ** 2));
  };
  return both.length ? Math.sqrt(axis(0) + axis(1)) : null;
}

/** Follow the ball from the first frame, clicked where the desktop version did. */
async function follow(clip, { places, clicked: [x, y, radius], truth }) {
  const seen = { steps: 0, found: 0, off: 0, disagreed: 0 };
  const here = [];
  const began = performance.now();
  for await (const { index, found } of clip.follow(0, { x, y, radius })) {
    const place = places[index];
    here[index] = found ? [found.x, found.y] : [];
    seen.steps++;
    seen.found += found !== null;
    if ((found !== null) !== place.length > 0) seen.disagreed++;
    else if (found) seen.off = Math.max(seen.off, Math.hypot(found.x - place[0], found.y - place[1]));
  }
  const rate = (seen.steps / (performance.now() - began)) * 1000;
  return { ...seen, rate, astray: [astray(here, truth), astray(places, truth)] };
}

/** Frames a second with nothing else to do. */
async function speed(clip) {
  const began = performance.now();
  for await (const _ of clip.frames(0, { kind: "yuv" }));
  return (clip.times.length / (performance.now() - began)) * 1000;
}

/** The longest the page could do nothing else while decoding, in milliseconds. */
async function heldUp(clip) {
  let [held, last, going] = [0, performance.now(), true];
  // Messages to itself, as timers are slowed down in a window nobody looks at.
  const { port1, port2 } = new MessageChannel();
  port1.onmessage = () => {
    held = Math.max(held, performance.now() - last);
    last = performance.now();
    if (going) port2.postMessage(null);
  };
  port2.postMessage(null);
  for await (const frame of clip.frames(0, { kind: "yuv" })) if (frame.index === 30) break;
  going = false;
  return held;
}

async function prove(name) {
  const blob = await (await fetch(`clips/${name}`)).blob();
  const truth = await (await fetch(`clips/${name}.json`)).json();
  let clip;
  try {
    clip = await Clip.open(new File([blob], name));
  } catch (error) {
    if (error instanceof Problem) return { problem: error.message };
    throw error;
  }
  try {
    const yuv = { kind: "yuv" };
    const count = truth.times.length;
    return {
      size: clip.width === truth.width && clip.height === truth.height,
      count: clip.times.length === count,
      times: Math.max(...truth.times.map((time, i) => Math.abs(time - clip.times[i]))),
      all: await check(clip, truth, 0, Infinity, yuv),
      middle: await check(clip, truth, Math.floor(count / 2) + 3, 5, yuv),
      last: await check(clip, truth, count - 1, 5, yuv),
      shown: await check(clip, truth, 20, 10, { kind: "rgba", maxWidth: 640 }),
      follow: await follow(clip, truth),
      rate: await speed(clip),
      held: await heldUp(clip),
    };
  } finally {
    clip.close();
  }
}

const names = await (await fetch("clips/list.json")).json();
const clips = {};
for (const name of names) {
  clips[name] = await prove(name).catch((error) => ({ fault: `${error} ${error?.stack}` }));
}
window.result = { isolated: window.crossOriginIsolated, clips };
