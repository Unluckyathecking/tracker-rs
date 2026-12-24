// A video file opened in a browser. The file is read where it is and never sent
// anywhere.

import type { Ask, Frame, Info, Picture, Reply, Step, Thing } from "./messages.js";
import { Problem, fault } from "./words.js";

export type { Frame, Picture, Step, Thing } from "./messages.js";
export { Problem } from "./words.js";

/** Asks of one worker, each answered in its own time. */
class Line {
  #worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });
  #waiting = new Map<number, { resolve(value: unknown): void; reject(error: Error): void }>();
  #last = 0;
  /** Why nothing more will be answered. */
  #ended: Error | null = null;

  constructor() {
    this.#worker.onmessage = ({ data }: MessageEvent<Reply>) => {
      const waiting = this.#waiting.get(data.id);
      this.#waiting.delete(data.id);
      if ("problem" in data) waiting?.reject(new Problem(data.problem));
      else waiting?.resolve(data.value);
    };
    this.#worker.onerror = (event) => {
      console.error(event.message || "The worker did not start");
      this.close(fault());
    };
  }

  ask<T>(ask: Ask): Promise<T> {
    if (this.#ended) return Promise.reject(this.#ended);
    const id = ++this.#last;
    return new Promise<unknown>((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      this.#worker.postMessage({ id, ask });
    }) as Promise<T>;
  }

  close(why = new Error("The clip was closed")): void {
    this.#ended ??= why;
    this.#worker.terminate();
    for (const { reject } of this.#waiting.values()) reject(why);
    this.#waiting.clear();
  }
}

export class Clip {
  #line: Line;
  #runs = 0;
  readonly name: string;
  /** Size as shown, upright and with square pixels. */
  readonly width: number;
  readonly height: number;
  /** Seconds from the first frame to each. */
  readonly times: Float64Array;

  private constructor(line: Line, name: string, { width, height, times }: Info) {
    this.#line = line;
    this.name = name;
    this.width = width;
    this.height = height;
    this.times = times;
  }

  /** Throws a `Problem`, worded for the student, if the clip cannot be used. */
  static async open(file: File): Promise<Clip> {
    const line = new Line();
    try {
      return new Clip(line, file.name, await line.ask<Info>({ do: "open", file }));
    } catch (error) {
      line.close();
      throw error;
    }
  }

  /** Pictures in order from a frame to the end of the clip. */
  frames(start: number, picture: Picture): Run<Frame> {
    const run = ++this.#runs;
    const started = this.#line.ask<void>({ do: "start", run, frame: start, picture });
    return new Run(this.#line, run, started);
  }

  /** Where something clicked in a frame is, from that frame on, to the end of the clip or
   * until it has been missing for ten frames. */
  follow(start: number, thing: Thing): Run<Step> {
    const run = ++this.#runs;
    const started = this.#line.ask<void>({ do: "follow", run, frame: start, thing });
    return new Run(this.#line, run, started);
  }

  close(): void {
    this.#line.close();
  }
}

/** One for each frame, in order. Decoding goes only a few ahead of whoever is reading. */
export class Run<T> implements AsyncIterable<T> {
  #line: Line;
  #run: number;
  #started: Promise<void>;

  constructor(line: Line, run: number, started: Promise<void>) {
    this.#line = line;
    this.#run = run;
    this.#started = started;
    started.catch(() => {});
  }

  /** The next frame, or null after the last. */
  async next(): Promise<T | null> {
    await this.#started;
    return this.#line.ask<T | null>({ do: "next", run: this.#run });
  }

  /** Stop decoding. Needed if not read to the end. */
  stop(): void {
    this.#line.ask({ do: "stop", run: this.#run }).catch(() => {});
  }

  async *[Symbol.asyncIterator](): AsyncGenerator<T> {
    try {
      for (let frame = await this.next(); frame; frame = await this.next()) yield frame;
    } finally {
      this.stop();
    }
  }
}
