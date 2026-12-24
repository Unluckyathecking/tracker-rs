// Taking the pixels out of a decoded frame.

import { Layout } from "../wasm/tracker_web.js";
import { unfamiliar } from "./words.js";

export interface Pixels {
  layout: Layout;
  data: Uint8Array;
}

/** The bytes of a frame as the browser holds them, and how they are laid out. */
export async function copy(frame: VideoFrame, codec: string | null): Promise<Pixels> {
  // A frame without a format is one the browser will only give out as colours.
  const options: VideoFrameCopyToOptions = frame.format ? {} : { format: "RGBA" };
  const data = new Uint8Array(frame.allocationSize(options));
  const planes = await frame.copyTo(data, options);
  const format = frame.format ?? "RGBA";
  // Safari takes no notice of the format asked for, which more than one plane shows.
  if (!frame.format && planes.length !== 1) throw unfamiliar();
  const places = planes.flatMap((plane) => [plane.offset, plane.stride]);
  const { fullRange } = frame.colorSpace;
  // VP8 has only one way to mix colours. Firefox uses it, but says it used another.
  const matrix = codec === "vp8" ? "smpte170m" : (frame.colorSpace.matrix ?? "");
  const layout = new Layout(format, matrix, fullRange ?? false, Uint32Array.from(places));
  return { layout, data };
}

export interface View {
  /** Size of the picture wanted, after turning. */
  width: number;
  height: number;
  /** Quarter turns clockwise. */
  turns: number;
  /** Left and right swapped, after turning. */
  mirrored: boolean;
}

/** A picture for showing, upright and of the size wanted, as red, green, blue, alpha. */
export function draw(frame: VideoFrame, { width, height, turns, mirrored }: View): Uint8Array {
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext("2d", { willReadFrequently: true, alpha: false });
  if (!context) throw unfamiliar();
  context.translate(width / 2, height / 2);
  if (mirrored) context.scale(-1, 1);
  context.rotate((turns * Math.PI) / 2);
  const [across, down] = turns % 2 ? [height, width] : [width, height];
  context.drawImage(frame, -across / 2, -down / 2, across, down);
  return new Uint8Array(context.getImageData(0, 0, width, height).data.buffer);
}
