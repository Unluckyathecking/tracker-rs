// The decoder's rules, against a pretend browser that misbehaves on purpose.

import assert from "node:assert/strict";
import { type TestContext, beforeEach, test } from "node:test";
import { Decoding } from "../src/decode.js";
import type { Packets } from "../src/file.js";
import { Problem } from "../src/words.js";

interface Behaviour {
  /** Places in the order shown that never come out. */
  lost?: number[];
  /** Fail on the packet at this place, unless decoding in software. */
  breaksAt?: number;
  /** Fail on the packet at this place, however it is decoded. */
  ruinedAt?: number;
  /** Give frames in the order stored, as some versions of Safari did. */
  unsorted?: boolean;
  unsupported?: boolean;
  /** What pictures shown before the first one given do. Here they need others from
   * before it, as at the start of a part cut from a longer clip. */
  stranded?: "break" | "are missed";
  /** Never answer when asked this, and never say why. */
  silent?: "supported" | "decode";
}

const never = new Promise<never>(() => {});
let behaviour: Behaviour = {};
let open = 0;
let mostOpen = 0;
let ways: string[] = [];

class FakeFrame {
  constructor(readonly timestamp: number) {
    mostOpen = Math.max(mostOpen, ++open);
  }
  close() {
    open--;
  }
}

class FakeDecoder {
  static isConfigSupported = () =>
    behaviour.silent === "supported" ? never : Promise.resolve({ supported: !behaviour.unsupported });
  state = "configured";
  decodeQueueSize = 0;
  ondequeue = () => {};
  #held: number[] = [];
  #given: number[] = [];
  #software = false;
  #out: { output(frame: unknown): void; error(error: Error): void };

  constructor(out: FakeDecoder["#out"]) {
    this.#out = out;
  }
  configure({ hardwareAcceleration }: VideoDecoderConfig) {
    ways.push(hardwareAcceleration!);
    this.#software = hardwareAcceleration === "prefer-software";
  }
  decode({ timestamp }: { timestamp: number }) {
    this.decodeQueueSize++;
    if (behaviour.silent === "decode") return;
    setTimeout(() => {
      if (this.state === "closed") return;
      this.decodeQueueSize--;
      this.#given.push(timestamp);
      const stranded = timestamp < this.#given[0]!;
      const broken =
        (timestamp / 1000 === behaviour.breaksAt && !this.#software) ||
        timestamp / 1000 === behaviour.ruinedAt ||
        (behaviour.stranded === "break" && stranded) ||
        (behaviour.stranded === "are missed" && this.#given.length === 2 && !stranded);
      if (broken) {
        this.state = "closed";
        return this.#out.error(new Error("broken"));
      }
      this.#held.push(timestamp);
      if (!behaviour.unsorted) this.#held.sort((a, b) => a - b);
      if (this.#held.length > 3) this.#give();
      this.ondequeue();
    });
  }
  async flush() {
    while (this.decodeQueueSize > 0) await new Promise((done) => setTimeout(done));
    while (this.#held.length > 0) this.#give();
  }
  close() {
    this.state = "closed";
  }
  #give() {
    const timestamp = this.#held.shift()!;
    if (!behaviour.lost?.includes(timestamp / 1000)) this.#out.output(new FakeFrame(timestamp));
  }
}

Object.assign(globalThis, {
  VideoDecoder: FakeDecoder,
  EncodedVideoChunk: class {
    constructor(chunk: object) {
      Object.assign(this, chunk);
    }
  },
});

/** Thirty packets in groups of three, each decoded from its first. That is shown first,
 * or last if the group is open. The first three are no frames, so frame 0 is at place 3. */
function clip(open = false): Packets {
  const places = open ? [2, 0, 1] : [0, 2, 1];
  const rank = Uint32Array.from({ length: 30 }, (_, i) => i - (i % 3) + places[i % 3]!);
  return {
    config: { codec: "test" },
    codec: "hevc",
    rank,
    number: Int32Array.from({ length: 30 }, (_, place) => Math.max(place - 3, -1)),
    count: 27,
    async *from(frame) {
      const group = Math.floor((frame + 3 - places[0]!) / 3);
      for (let at = 3 * group; at < 30; at++) {
        yield { packet: { data: new Uint8Array(), type: "key" } as never, rank: rank[at]! };
      }
    },
  };
}

const place = (frame: VideoFrame) => frame.timestamp / 1000;

async function read(decoding: Decoding<number>): Promise<number[]> {
  const seen: number[] = [];
  for (let frame = await decoding.next(); frame; frame = await decoding.next()) {
    assert.equal(frame.value, frame.index + 3, "the picture belongs to its number");
    seen.push(frame.index);
  }
  return seen;
}

/** What comes of something within a minute, which passes at once. */
async function aMinute<T>(t: TestContext, begin: () => Promise<T>): Promise<T> {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const late = (async () => {
    for (let second = 0; second < 60; second++) {
      await new Promise((done) => setImmediate(done));
      t.mock.timers.tick(1000);
    }
    await new Promise((done) => setImmediate(done));
    throw new Error("Still waiting after a minute");
  })();
  return Promise.race([begin(), late]);
}

const count = (from: number, to: number) => Array.from({ length: to - from }, (_, i) => from + i);

beforeEach(() => {
  behaviour = {};
  [open, mostOpen, ways] = [0, 0, []];
});

test("every frame comes once, in order, from any start", async () => {
  for (const start of [0, 1, 2, 13, 26]) {
    assert.deepEqual(await read(new Decoding(clip(), start, place)), count(start, 27));
  }
  assert.equal(open, 0, "every frame is closed");
  assert.deepEqual(new Set(ways), new Set(["no-preference"]));
});

test("frames given in the order stored are put right", async () => {
  behaviour = { unsorted: true };
  assert.deepEqual(await read(new Decoding(clip(), 4, place)), count(4, 27));
});

test("a frame left out is an error, never a shift of those after it", async () => {
  behaviour = { lost: [13] };
  const decoding = new Decoding(clip(), 0, place);
  for (const index of count(0, 10)) assert.equal((await decoding.next())?.index, index);
  await assert.rejects(decoding.next(), (error) => {
    assert.ok(error instanceof Problem);
    assert.match(error.message, /could not decode the video past frame 10\./);
    return true;
  });
  assert.equal(open, 0);
});

test("software takes over where hardware fails, at the same frame", async () => {
  behaviour = { breaksAt: 17 };
  const decoding = new Decoding(clip(), 0, place);
  assert.deepEqual(await read(decoding), count(0, 27));
  assert.deepEqual(ways, ["no-preference", "prefer-software"]);
  assert.equal(decoding.way, 1);
});

test("pictures that need others not read are left out, unless they are missed", async () => {
  for (const stranded of ["break", "are missed"] as const) {
    behaviour = { stranded };
    for (const start of [0, 1, 2, 3, 13, 26]) {
      assert.deepEqual(await read(new Decoding(clip(true), start, place)), count(start, 27));
    }
    const [any, software] = ["no-preference", "prefer-software"];
    const tried = stranded === "break" ? [any] : [any, software, software];
    assert.deepEqual(ways.splice(0).slice(0, tried.length), tried);
  }
  assert.equal(open, 0);
});

test("pictures before the first one stored are decoded if they are frames", async () => {
  const early = clip(true);
  // All but the one shown first.
  const number = Int32Array.from({ length: 30 }, (_, place) => place - 1);
  const decoding = new Decoding({ ...early, number, count: 29, from: () => early.from(0) }, 0, place);
  for (const index of count(0, 29)) assert.deepEqual(await decoding.next(), { index, value: index + 1 });
  assert.deepEqual(ways, ["no-preference"]);
});

test("a kind of video not supported is named", async () => {
  behaviour = { unsupported: true };
  await assert.rejects(new Decoding(clip(), 0, place).next(), /cannot play HEVC video, which many phones record\. Open it in the desktop version/);
});

test("a start that cannot be decoded is not blamed on the kind of video", async () => {
  behaviour = { ruinedAt: 3 };
  await assert.rejects(
    new Decoding(clip(), 0, place).next(),
    /could not decode the start of this video, so the file may be damaged there\. Open it in the desktop version/,
  );
  assert.equal(open, 0);
});

test("a browser that never answers ends in a message, not a wait", async (t) => {
  const silences: [string, Behaviour, () => number | Promise<number>][] = [
    ["when asked what it supports", { silent: "supported" }, () => 0],
    ["when given packets", { silent: "decode" }, () => 0],
    ["when asked for the pixels", {}, () => never],
  ];
  for (const [when, silence, take] of silences) {
    await t.test(when, async (t) => {
      behaviour = silence;
      const next = () => new Decoding(clip(), 0, take).next();
      await assert.rejects(aMinute(t, next), /cannot play HEVC video.*Open it in the desktop version/);
    });
  }
});

test("a problem in taking a picture is passed on as it is", async () => {
  const take = () => {
    throw new Problem("Too odd.");
  };
  await assert.rejects(new Decoding(clip(), 0, take).next(), /^Error: Too odd\.$/);
  assert.equal(open, 0);
});

test("a fault in the program is not blamed on the video", async () => {
  const take = () => {
    throw new WebAssembly.RuntimeError("unreachable");
  };
  await assert.rejects(new Decoding(clip(), 0, take).next(), WebAssembly.RuntimeError);
  assert.deepEqual([open, ways.length], [0, 1]);
});

test("frames asked for all at once each come once, in order", async () => {
  const decoding = new Decoding(clip(), 0, place);
  const frames = await Promise.all(Array.from({ length: 30 }, () => decoding.next()));
  assert.deepEqual(frames.map((frame) => frame?.index), [...count(0, 27), undefined, undefined, undefined]);
  assert.deepEqual(frames.slice(0, 27).map((frame) => frame?.value), count(3, 30));
});

test("little is decoded ahead of a slow reader, and nothing after stopping", async () => {
  let taken = 0;
  const decoding = new Decoding(clip(), 0, () => ++taken);
  await decoding.next();
  await new Promise((done) => setTimeout(done, 50));
  assert.ok(taken <= 16, `${taken} taken`);
  const waiting = decoding.next().then(() => decoding.next());
  decoding.stop();
  assert.equal(await waiting, null);
  await new Promise((done) => setTimeout(done, 50));
  assert.deepEqual([open, ways.length], [0, 1]);
});
