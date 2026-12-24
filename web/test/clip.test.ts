// What the page is told when the worker is gone.

import assert from "node:assert/strict";
import { test } from "node:test";
import { Clip } from "../src/clip.js";
import type { Ask } from "../src/messages.js";
import { Problem } from "../src/words.js";

/** Opens any clip, and answers nothing else. */
class FakeWorker {
  static last: FakeWorker;
  onmessage = (_: { data: unknown }) => {};
  onerror = (_: { message: string }) => {};
  constructor() {
    FakeWorker.last = this;
  }
  postMessage({ id, ask }: { id: number; ask: Ask }) {
    const value = { width: 2, height: 2, times: Float64Array.of(0) };
    if (ask.do === "open") queueMicrotask(() => this.onmessage({ data: { id, value } }));
  }
  terminate() {}
}
Object.assign(globalThis, { Worker: FakeWorker });

const soon = <T>(work: Promise<T>) =>
  Promise.race([
    work,
    new Promise<never>((_, reject) => setTimeout(() => reject(new Error("Still waiting")), 100)),
  ]);

test("nothing waits for a clip that was closed", async () => {
  const clip = await Clip.open(new File([], "a.mp4"));
  const frames = clip.frames(0, { kind: "yuv" });
  const asked = frames.next();
  clip.close();
  await assert.rejects(soon(asked), /The clip was closed/);
  await assert.rejects(soon(frames.next()), /The clip was closed/);
  await assert.rejects(soon(clip.frames(0, { kind: "yuv" }).next()), /The clip was closed/);
});

test("the student is told when the worker breaks", async () => {
  const clip = await Clip.open(new File([], "a.mp4"));
  const asked = clip.frames(0, { kind: "yuv" }).next();
  FakeWorker.last.onerror({ message: "out of memory" });
  const worded = (error: unknown) =>
    error instanceof Problem && /Something went wrong in this program/.test(error.message);
  await assert.rejects(soon(asked), worded);
  await assert.rejects(soon(clip.frames(0, { kind: "yuv" }).next()), worded);
});
