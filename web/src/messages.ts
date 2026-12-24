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
}

export interface Frame {
  index: number;
  /** Seconds since the first frame. */
  time: number;
  width: number;
  height: number;
  data: Uint8Array;
}

/** What was clicked. Without a radius its size is judged from the picture. */
export interface Thing {
  x: number;
  y: number;
  radius?: number;
}

/** Where an object is in one frame, in pixels of the picture shown. */
export interface Step {
  index: number;
  /** Seconds since the first frame. */
  time: number;
  found: {
    x: number;
    y: number;
    covariance: { xx: number; xy: number; yy: number };
    radius: number;
  } | null;
  /** Why it was not found, in words for the student. */
  why: string | null;
}

export type Ask =
  | { do: "open"; file: File }
  | { do: "start"; run: number; frame: number; picture: Picture }
  | { do: "follow"; run: number; frame: number; thing: Thing }
  | { do: "next"; run: number }
  | { do: "stop"; run: number };

export type Reply = { id: number } & ({ value: unknown } | { problem: string });
