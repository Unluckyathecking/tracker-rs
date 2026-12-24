// Following a drawn disc, with the real tracker and pictures made here.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { Decoding } from "../src/decode.js";
import { Following } from "../src/follow.js";
import type { Pixels } from "../src/pixels.js";
import { Problem } from "../src/words.js";
import { Clip, Layout, Shape, Timing, initSync } from "../wasm/tracker_web.js";

initSync({ module: readFileSync("wasm/tracker_web_bg.wasm") });

const [WIDTH, HEIGHT, FRAMES] = [160, 120, 30];
const LUMA = WIDTH * HEIGHT;

/** A bright disc on grey, or only grey. */
function picture(centre: { x: number; y: number } | null): Pixels {
  const data = new Uint8Array(LUMA * 1.5).fill(128);
  for (let i = 0; i < LUMA; i++) {
    // The middle of pixel k is half a pixel in.
    const [x, y] = [(i % WIDTH) + 0.5, Math.floor(i / WIDTH) + 0.5];
    data[i] = centre && Math.hypot(x - centre.x, y - centre.y) <= 10 ? 200 : 60;
  }
  const places = Uint32Array.of(0, WIDTH, LUMA, WIDTH / 2, LUMA * 1.25, WIDTH / 2);
  return { layout: new Layout("I420", "bt709", false, places), data };
}

const place = (index: number) => ({ x: 30 + 3 * index, y: 40 + 2 * index });

/** Follows what is at (30, 40) in the first picture. The disc is there until `gone`. */
function follow(gone: number) {
  let index = 0;
  let stopped = false;
  const decoding = {
    next: async () => {
      if (stopped || index === FRAMES) return null;
      return { index, value: picture(index < gone ? place(index++) : (index++, null)) };
    },
    stop: () => (stopped = true),
  } as unknown as Decoding<Pixels>;
  const ticks = Float64Array.from({ length: FRAMES }, (_, i) => i);
  const clip = new Clip(new Timing(ticks, 30), new Shape(WIDTH, HEIGHT, 1, 1, 0, false));
  return new Following(decoding, clip, clip.times(), place(0));
}

test("each frame gets its own place, even if all are asked for at once", async () => {
  const following = follow(FRAMES);
  const steps = await Promise.all(Array.from({ length: FRAMES + 1 }, () => following.next()));
  assert.equal(steps.pop(), null);
  steps.forEach((step, index) => {
    assert.equal(step?.index, index);
    assert.ok(Math.abs(step.time - index / 30) < 1e-9);
    assert.ok(step.found, `frame ${index}: ${step.why}`);
    const off = Math.hypot(step.found.x - place(index).x, step.found.y - place(index).y);
    assert.ok(off < 0.5, `frame ${index} is off by ${off}`);
  });
});

test("it says why the object is missing, and stops after ten frames", async () => {
  const following = follow(8);
  const steps = await Promise.all(Array.from({ length: FRAMES }, () => following.next()));
  const seen = steps.filter((step) => step !== null);
  assert.equal(seen.length, 18);
  assert.ok(seen.slice(0, 8).every(({ found, why }) => found && why === null));
  assert.ok(seen.slice(8).every(({ found, why }) => !found && why));
});

test("a click on nothing is a problem, and nothing is followed after it", async () => {
  const following = follow(0);
  await assert.rejects(following.next(), (error) => {
    assert.ok(error instanceof Problem);
    assert.match(error.message, /There is nothing to follow there/);
    return true;
  });
  assert.equal(await following.next(), null);
});
