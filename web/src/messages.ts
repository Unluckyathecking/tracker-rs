// What the page and the worker say to each other.

/** What to turn each picture into, as in the Rust `Picture`. */
export type Picture =
  /** Full size, planar YUV 4:2:0, for tracking. */
  | { kind: "yuv" }
  /** Red, green, blue and alpha, no wider than this, for showing. */
  | { kind: "rgba"; maxWidth: number };

export interface Info {
  /** Size as shown, upright and with square pixels. */
  width: number;
  height: number;
  /** Seconds from the first frame to each. */
  times: Float64Array;
  /** Why light cannot be measured in this clip, worded for the student. */
  noLight: string | null;
}

export interface Frame {
  index: number;
  /** Seconds since the first frame. */
  time: number;
  width: number;
  height: number;
  data: Uint8Array;
}

export type Ask =
  | { do: "open"; file: File }
  | { do: "start"; run: number; frame: number; picture: Picture }
  | { do: "next"; run: number }
  | { do: "stop"; run: number };

export type Reply = { id: number } & ({ value: unknown } | { problem: string });
