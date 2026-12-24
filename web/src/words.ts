// What a student is told when something cannot be done.

const INSTEAD = "Open it in the desktop version, or save it again as an H.264 MP4 and open that.";

/** A problem worded for the student. Any other error is a fault in the program. */
export class Problem extends Error {}

/** Whether Rust stopped short, after which nothing it holds can be trusted. */
export const isFault = (error: unknown): boolean => error instanceof WebAssembly.RuntimeError;

/** Do something in Rust, whose errors are worded for the student already. */
export function worded<T>(work: () => T): T {
  try {
    return work();
  } catch (error) {
    // Rust stopping short is a fault in the program, not something worded.
    if (!(error instanceof Error) || isFault(error)) throw error;
    throw new Problem(error.message);
  }
}

const NAMES: Record<string, string> = {
  hevc: "HEVC video, which many phones record",
  av1: "AV1 video",
  vp8: "VP8 video",
  vp9: "VP9 video",
  prores: "ProRes video",
};

export function cannotPlay(codec: string | null): Problem {
  // Some browsers lack it, and there are kinds of H.264 that few play.
  if (codec === "avc") {
    return new Problem(
      "This browser cannot play this H.264 video. Open it in the desktop version or in another browser.",
    );
  }
  const kind = NAMES[codec ?? ""] ?? "this kind of video";
  return new Problem(`This browser cannot play ${kind}. ${INSTEAD}`);
}

/** The desktop version says the same. Browsers also bring these videos down to the usual
 * range, each in its own way. */
export const HDR_LIGHT =
  "Light cannot be measured in this video. It is an HDR video, which stores brightness in a different way. " +
  "Turn off HDR in the camera's settings and film it again. Following an object usually still works.";

export const tooOld = () =>
  new Problem("This browser is too old to open videos. Update it, try another, or use the desktop version.");

export const notAVideo = () =>
  new Problem(`This file is not an MP4, MOV, WebM or MKV video that can be read. ${INSTEAD}`);

export const tooLong = () =>
  new Problem("This video has too many frames for this program. Cut out the part you need and open that.");

export const damaged = () =>
  new Problem("This video file is damaged or not complete. Copy it from the phone or camera again.");

export const fault = () =>
  new Problem("Something went wrong in this program. Open the video again, or use the desktop version.");

/** For a browser that plays this kind of video but not this one. The file may be sound:
 * some browsers claim more than they can do. */
export const badStart = () =>
  new Problem(`This browser could not decode the start of this video, so the file may be damaged there. ${INSTEAD}`);

export const stopped = (frame: number) =>
  new Problem(`This browser could not decode the video past frame ${frame}. ${INSTEAD}`);

export const unfamiliar = () =>
  new Problem(`This browser gives pictures in a form not known here. ${INSTEAD}`);

export const resized = () =>
  new Problem(`The pictures in this video change size part way through. ${INSTEAD}`);
