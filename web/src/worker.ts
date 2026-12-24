// The work, kept away from the page so that the page never freezes.

import init, { Clip, type Layout } from "../wasm/tracker_web.js";
import { Decoding, type Take } from "./decode.js";
import { openFile, type Opened } from "./file.js";
import { Following } from "./follow.js";
import type { Ask, Frame, Info, Picture, Reply, Step, Thing } from "./messages.js";
import { copy, draw } from "./pixels.js";
import { Problem, damaged, fault, isFault, resized, tooOld, worded } from "./words.js";

interface Open {
  file: Opened;
  clip: Clip;
  times: Float64Array;
  /** Size of the pictures stored. */
  stored: { width: number; height: number };
  /** Which way of decoding works. */
  way: number;
}

/** Whether the Rust part has loaded. */
const ready = init().then(
  () => true,
  (error) => {
    console.error(error);
    return false;
  },
);
const runs = new Map<number, { next(): Promise<Frame | Step | null>; stop(): void }>();
let current: Open | null = null;

async function open(name: File): Promise<Info> {
  if (!("VideoDecoder" in globalThis)) throw tooOld();
  if (!(await ready)) throw fault();
  const file = await openFile(name);
  // Being told a kind of video is supported is not enough. Some browsers then fail.
  const first = new Decoding(file.packets, 0, (frame) => sizeOf(frame));
  const stored = (await first.next())?.value;
  first.stop();
  if (!stored) throw damaged();
  const clip = new Clip(file.timing, file.shape(stored.width, stored.height));
  const times = clip.times();
  current = { file, clip, times, stored, way: first.way };
  return { width: clip.width, height: clip.height, times };
}

function sizeOf(frame: VideoFrame): { width: number; height: number } {
  const { visibleRect } = frame;
  if (!visibleRect) throw new Error("The frame is closed");
  return { width: visibleRect.width, height: visibleRect.height };
}

function start(run: number, frame: number, picture: Picture): void {
  const { file, times, ...clip } = opened();
  const take = picture.kind === "yuv" ? forTracking(clip, file) : forShowing(clip, file, picture.maxWidth);
  const decoding = decode(frame, take);
  const next = async () => {
    const taken = await decoding.next();
    return taken && { index: taken.index, time: times[taken.index]!, ...taken.value };
  };
  runs.set(run, { next, stop: () => decoding.stop() });
}

function follow(run: number, frame: number, thing: Thing): void {
  const { file, clip, times } = opened();
  const decoding = decode(frame, (frame) => copy(frame, file.packets.codec));
  runs.set(run, new Following(decoding, clip, times, thing));
}

/** Frames of the open clip, all of one size. */
function decode<T>(start: number, take: Take<T>): Decoding<T> {
  const { file, times, stored, way } = opened();
  const from = Math.min(Math.max(Math.trunc(start), 0), times.length - 1);
  const checked: Take<T> = (frame) => {
    const { width, height } = sizeOf(frame);
    if (width !== stored.width || height !== stored.height) throw resized();
    return take(frame);
  };
  return new Decoding(file.packets, from, checked, way);
}

type Taker = Take<Omit<Frame, "index" | "time">>;

function forTracking({ clip }: Pick<Open, "clip">, file: Opened): Taker {
  const { width, height } = clip;
  return async (frame) => {
    const { layout, data } = await copy(frame, file.packets.codec);
    return { width, height, data: converted(clip, layout, data) };
  };
}

function converted(clip: Clip, layout: Layout, data: Uint8Array): Uint8Array {
  try {
    return worded(() => clip.picture(layout, data));
  } finally {
    layout.free();
  }
}

function forShowing({ clip }: Pick<Open, "clip">, file: Opened, maxWidth: number): Taker {
  const width = Math.max(1, Math.min(clip.width, Math.trunc(maxWidth)));
  const height = Math.max(1, Math.floor((clip.height * width) / clip.width));
  const { turns, mirrored } = file;
  return (frame) => ({ width, height, data: draw(frame, { width, height, turns, mirrored }) });
}

function opened(): Open {
  if (!current) throw new Error("No clip is open");
  return current;
}

async function answer(ask: Ask): Promise<unknown> {
  switch (ask.do) {
    case "open":
      return open(ask.file);
    case "start":
      return start(ask.run, ask.frame, ask.picture);
    case "follow":
      return follow(ask.run, ask.frame, ask.thing);
    case "next":
      return (await runs.get(ask.run)?.next()) ?? null;
    case "stop":
      runs.get(ask.run)?.stop();
      runs.delete(ask.run);
  }
}

self.onmessage = async ({ data }: MessageEvent<{ id: number; ask: Ask }>) => {
  const { id, ask } = data;
  try {
    const value = await answer(ask);
    const picture = (value as Partial<Frame> | null | undefined)?.data;
    reply({ id, value }, picture ? [picture.buffer] : []);
  } catch (error) {
    if (!(error instanceof Problem)) console.error(error);
    reply({ id, problem: explain(ask, error).message });
  }
};

function explain(ask: Ask, error: unknown): Problem {
  if (error instanceof Problem) return error;
  // What goes wrong while opening is nearly always the file.
  return ask.do === "open" && !isFault(error) ? damaged() : fault();
}

function reply(message: Reply, moved: ArrayBufferLike[] = []): void {
  self.postMessage(message, { transfer: moved as ArrayBuffer[] });
}
