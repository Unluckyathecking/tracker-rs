// What a student is told where the program itself cannot run. The file is not to blame.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Ask, Reply } from "../src/messages.js";

type Worker = {
  onmessage(event: { data: { id: number; ask: Ask } }): Promise<void>;
  postMessage(reply: Reply): void;
};
const replies: Reply[] = [];
const worker = { postMessage: (reply) => replies.push(reply) } as Worker;
Object.assign(globalThis, { self: worker });
await import("../src/worker.js");

async function open(): Promise<Reply | undefined> {
  const ask: Ask = { do: "open", file: new File(["no video"], "a.mp4") };
  await worker.onmessage({ data: { id: 1, ask } });
  return replies.pop();
}

test("a browser that cannot decode is named as the reason", async () => {
  const problem = "This browser is too old to open videos. Update it, try another, or use the desktop version.";
  assert.deepEqual(await open(), { id: 1, problem });
});

test("a part of the program that did not load is not blamed on the video", async () => {
  // The Rust part is not where the worker looks for it here.
  Object.assign(globalThis, { VideoDecoder: class {} });
  const problem = "Something went wrong in this program. Open the video again, or use the desktop version.";
  assert.deepEqual(await open(), { id: 1, problem });
});
