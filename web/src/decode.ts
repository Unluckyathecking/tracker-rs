// Frames in order from any point of a clip, decoded a few at a time.

import type { Packets } from "./file.js";
import { Problem, badStart, cannotPlay, isFault, stopped } from "./words.js";

/** Pictures kept ready for whoever is reading. */
const AHEAD = 4;
/** Packets the browser may have waiting. */
const QUEUE = 8;
/** Pictures that may come early. No video format allows more. */
const EARLY = 16;
/** A browser that does nothing for this long has given up without saying so. */
const PATIENCE = 20_000;

class Late extends Error {}

/** What the browser is doing, or an error if it takes too long. */
async function patiently<T>(work: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Late("The browser stopped answering")), PATIENCE);
  });
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
  }
}

/** Turns a frame into what is wanted. The frame is closed afterwards. */
export type Take<T> = (frame: VideoFrame) => T | Promise<T>;

/** Ways of decoding, tried in this order. Some decoders in graphics hardware fail on
 * clips that software can read. Pictures just after the first may need others from before
 * it, which were not read. Nobody asked for them, but Chrome's own decoder fails without
 * them, and those of Safari and Firefox fail with them. */
const WAYS = [
  { hardwareAcceleration: "no-preference", stranded: false },
  { hardwareAcceleration: "prefer-software", stranded: false },
  { hardwareAcceleration: "prefer-software", stranded: true },
] as const;
type Way = (typeof WAYS)[number];

export class Decoding<T> {
  #packets: Packets;
  #take: Take<T>;
  #way: number;
  #next: number;
  #run: Run<T>;
  #stopped = false;
  /** Whether a decoder took this kind of video and then gave nothing. */
  #barren = false;
  /** Ends when the call before has its frame. */
  #turn: Promise<unknown> = Promise.resolve();

  constructor(packets: Packets, start: number, take: Take<T>, way = 0) {
    this.#packets = packets;
    this.#take = take;
    this.#way = way;
    this.#next = start;
    this.#run = new Run(packets, start, take, WAYS[way]!);
  }

  /** The way that has worked so far, for the next one to begin with. */
  get way(): number {
    return this.#way;
  }

  /** The next frame, or null after the last or once stopped. Calls made before an
   * earlier one has answered wait for it. */
  next(): Promise<{ index: number; value: T } | null> {
    const frame = this.#turn.then(() => this.#read());
    this.#turn = frame.catch(() => {});
    return frame;
  }

  async #read(): Promise<{ index: number; value: T } | null> {
    for (;;) {
      try {
        const value = await this.#run.next();
        return value === null ? null : { index: this.#next++, value };
      } catch (error) {
        this.#run.stop();
        if (this.#stopped) return null;
        this.#barren ||= this.#run.barren && !(error instanceof Late);
        const way = WAYS[this.#way + 1];
        const useless = !way || (way.stranded && !this.#run.leftOut);
        if (error instanceof Problem || isFault(error) || useless) throw this.#explain(error);
        this.#way++;
        this.#run = new Run(this.#packets, this.#next, this.#take, way);
      }
    }
  }

  stop(): void {
    this.#stopped = true;
    this.#run.stop();
  }

  #explain(error: unknown): unknown {
    if (error instanceof Problem || isFault(error)) return error;
    console.warn(error);
    if (this.#next > 0) return stopped(this.#next);
    return this.#barren ? badStart() : cannotPlay(this.#packets.codec);
  }
}

/** One decoder at work. */
class Run<T> {
  #packets: Packets;
  #feed: ReturnType<Packets["from"]>;
  #decoder: VideoDecoder;
  #take: Take<T>;
  #ready: Promise<void>;
  #next: number;
  #stranded: boolean;
  /** Place of the first picture decoded. */
  #first: number | null = null;
  /** Whether any picture that needs others not read was left out. */
  leftOut = false;
  /** Whether the decoder takes this kind of video but has given no picture of it. */
  barren = false;
  /** Frames taken or being taken, by number. */
  #taken = new Map<number, Promise<T>>();
  #state: "feeding" | "flushing" | "ended" = "feeding";
  #failure: { error: unknown } | null = null;
  #wake = () => {};

  constructor(packets: Packets, start: number, take: Take<T>, way: Way) {
    this.#packets = packets;
    this.#feed = packets.from(start);
    this.#take = take;
    this.#next = start;
    this.#stranded = way.stranded;
    this.#decoder = new VideoDecoder({
      output: (frame) => this.#output(frame),
      error: (error) => this.#fail(error),
    });
    this.#decoder.ondequeue = () => this.#wake();
    this.#ready = this.#configure({ ...packets.config, hardwareAcceleration: way.hardwareAcceleration });
    // Heard by whoever asks for the next frame, if anyone does.
    this.#ready.catch(() => {});
  }

  async next(): Promise<T | null> {
    await this.#ready;
    for (;;) {
      if (this.#failure) throw this.#failure.error;
      const taken = this.#taken.get(this.#next);
      const room = this.#decoder.decodeQueueSize < QUEUE;
      if (this.#state === "feeding" && room && (!taken || this.#taken.size < AHEAD)) {
        await this.#feedOne();
      } else if (taken) {
        const value = await patiently(taken);
        this.#taken.delete(this.#next++);
        return value;
      } else if (this.#next >= this.#packets.count) {
        return null;
      } else if (this.#state === "ended" || this.#taken.size > EARLY) {
        throw new Error(`Frame ${this.#next} never came`);
      } else {
        await this.#change();
      }
    }
  }

  stop(): void {
    void this.#feed.return(undefined);
    if (this.#decoder.state !== "closed") this.#decoder.close();
    this.#fail(new Error("Stopped"));
  }

  async #configure(config: VideoDecoderConfig): Promise<void> {
    const { supported } = await patiently(VideoDecoder.isConfigSupported(config));
    if (!supported) throw new Error(`${config.codec} is not supported`);
    this.#decoder.configure(config);
    this.barren = true;
  }

  async #feedOne(): Promise<void> {
    const { value } = await this.#feed.next();
    if (this.#failure) return;
    if (value) {
      const first = (this.#first ??= value.rank);
      // One with a number that is wanted can be decoded without them.
      const wanted = this.#packets.number[value.rank]! >= this.#next;
      if (value.rank < first && !wanted && !this.#stranded) {
        this.leftOut = true;
        return;
      }
      const { data, type } = value.packet;
      // Its place in line instead of its time, which rounding could make the same as
      // its neighbour's. A thousand apart, as some decoders expect real frame rates.
      this.#decoder.decode(new EncodedVideoChunk({ data, type, timestamp: value.rank * 1000 }));
      return;
    }
    this.#state = "flushing";
    this.#decoder.flush().then(
      () => {
        this.#state = "ended";
        this.#wake();
      },
      (error) => this.#fail(error),
    );
  }

  #output(frame: VideoFrame): void {
    this.barren = false;
    const number = this.#packets.number[Math.round(frame.timestamp / 1000)] ?? -1;
    if (number < this.#next || this.#failure) {
      frame.close();
      return;
    }
    const taken = (async () => this.#take(frame))().finally(() => frame.close());
    taken.catch((error) => this.#fail(error));
    this.#taken.set(number, taken);
    this.#wake();
  }

  #fail(error: unknown): void {
    this.#failure ??= { error };
    this.#wake();
  }

  /** Wait until the decoder does something. */
  #change(): Promise<void> {
    return patiently(new Promise((resolve) => (this.#wake = resolve)));
  }
}
