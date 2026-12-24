// Following an object: decoding, and looking for it in each picture.

import { type Clip, Follow } from "../wasm/tracker_web.js";
import type { Decoding } from "./decode.js";
import type { Step, Thing } from "./messages.js";
import type { Pixels } from "./pixels.js";
import { worded } from "./words.js";

export class Following {
  #decoding: Decoding<Pixels>;
  #clip: Clip;
  #times: Float64Array;
  #thing: Thing;
  #follow: Follow | null = null;

  constructor(decoding: Decoding<Pixels>, clip: Clip, times: Float64Array, thing: Thing) {
    this.#decoding = decoding;
    this.#clip = clip;
    this.#times = times;
    this.#thing = thing;
  }

  /** The first is where it was clicked. Null after the last frame, or once the object
   * has been missing for many. */
  async next(): Promise<Step | null> {
    const frame = await this.#decoding.next();
    if (!frame) return null;
    const { index, value } = frame;
    const time = this.#times[index]!;
    try {
      if (this.#follow?.gave_up) return null;
      const follow = worded(() => this.#look(value, time));
      const [x, y, xx, xy, yy, radius] = follow.place;
      const found =
        radius === undefined
          ? null
          : { x: x!, y: y!, covariance: { xx: xx!, xy: xy!, yy: yy! }, radius };
      return { index, time, found, why: follow.why ?? null };
    } catch (error) {
      // Or the next call would look for it as if the next picture had been clicked.
      this.stop();
      throw error;
    } finally {
      value.layout.free();
    }
  }

  stop(): void {
    this.#decoding.stop();
    this.#follow?.free();
    this.#follow = null;
  }

  #look({ layout, data }: Pixels, time: number): Follow {
    if (this.#follow) {
      this.#follow.step(this.#clip, layout, data, time);
    } else {
      const { x, y, radius } = this.#thing;
      this.#follow = new Follow(this.#clip, layout, data, time, x, y, radius);
    }
    return this.#follow;
  }
}
