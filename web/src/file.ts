// Reading a video file in pieces: its frames' times, its shape, and its packets.

import {
  BlobSource,
  type EncodedPacket,
  EncodedPacketSink,
  Input,
  type InputVideoTrack,
  MATROSKA,
  MP4,
  QTFF,
  WEBM,
} from "mediabunny";
import { Shape, Timing } from "../wasm/tracker_web.js";
import { cannotPlay, damaged, notAVideo, tooLong, worded } from "./words.js";

/** More than the description of any clip a phone can make. */
const MOST_MOOV = 1 << 28;
/** Four and a half hours at 60 a second. A small file can claim billions, which would
 * take all the memory there is. */
const MOST_FRAMES = 1_000_000;

export interface Packets {
  config: VideoDecoderConfig;
  codec: string | null;
  /** For each packet in the order stored, its place in the order shown. */
  rank: Uint32Array;
  /** For each place in the order shown, the number of its frame, or -1. */
  number: Int32Array;
  /** How many frames there are. */
  count: number;
  /** Packets to decode so as to get a frame, from a whole picture on. */
  from(frame: number): AsyncGenerator<{ packet: Pick<EncodedPacket, "data" | "type">; rank: number }>;
}

export interface Opened {
  packets: Packets;
  timing: Timing;
  /** For pictures of the size stored. */
  shape(width: number, height: number): Shape;
  turns: number;
  mirrored: boolean;
  /** Whether the file says it has a high dynamic range. */
  hdr: boolean;
}

export async function openFile(file: File): Promise<Opened> {
  const input = new Input({ formats: [MP4, QTFF, MATROSKA, WEBM], source: new BlobSource(file) });
  if (!(await input.canRead())) throw notAVideo();
  const track = (await input.getVideoTracks())[0];
  if (!track) throw notAVideo();
  const codec = await track.getCodec();
  const config = await track.getDecoderConfig();
  if (!config) throw cannotPlay(codec);

  const resolution = await track.getTimeResolution();
  const listed = await list(track, resolution, codec);
  const sound = codec === "hevc" ? await soundBeforeFirst(track, listed.ticks, config) : new Uint32Array();
  const format = await input.getFormat();
  const moov = format === MP4 || format === QTFF ? await readMoov(file) : undefined;
  const timing = worded(() => new Timing(listed.ticks, resolution, listed.hidden, sound, moov));
  const pixel = await track.getPixelAspectRatio();
  const turns = (await track.getRotation()) / 90;
  const mirrored = await track.getFlip();
  return {
    packets: { config, codec, ...order(track, listed, resolution, timing.numbers()) },
    timing,
    shape: (width, height) =>
      worded(() => new Shape(width, height, pixel.num, pixel.den, turns, mirrored)),
    turns,
    mirrored,
    hdr: await track.hasHighDynamicRange(),
  };
}

interface Listed {
  /** The time of every packet, in the file's own whole units. */
  ticks: Float64Array;
  /** What the library knows each packet by. Two may have the same time. */
  names: Float64Array;
  /** The places of those that are never shown. */
  hidden: Uint32Array;
}

async function list(
  track: InputVideoTrack,
  resolution: number,
  codec: string | null,
): Promise<Listed> {
  const ticks: number[] = [];
  const names: number[] = [];
  const hidden: number[] = [];
  // Only VP8 leaves it to the pictures to say whether they are shown.
  const metadataOnly = codec !== "vp8";
  const all = new EncodedPacketSink(track).packets(undefined, undefined, { metadataOnly });
  for await (const packet of all) {
    if (ticks.length === MOST_FRAMES) throw tooLong();
    if (!metadataOnly && isHidden(packet.data)) hidden.push(ticks.length);
    ticks.push(Math.round(packet.timestamp * resolution));
    names.push(packet.sequenceNumber);
  }
  return {
    ticks: Float64Array.from(ticks),
    names: Float64Array.from(names),
    hidden: Uint32Array.from(hidden),
  };
}

/** The places of HEVC pictures that are shown before the first one stored, yet need nothing
 * from before it. No other format here marks them. */
async function soundBeforeFirst(
  track: InputVideoTrack,
  ticks: Float64Array,
  { description }: VideoDecoderConfig,
): Promise<Uint32Array> {
  const sound: number[] = [];
  if (!description) return Uint32Array.from(sound);
  const bytes = ArrayBuffer.isView(description)
    ? new Uint8Array(description.buffer, description.byteOffset, description.byteLength)
    : new Uint8Array(description);
  const lengthSize = (bytes[21]! & 3) + 1;
  const sink = new EncodedPacketSink(track);
  let packet = await sink.getFirstPacket();
  // All those shown before it are stored right after it.
  for (let at = 1; packet && ticks[at]! < ticks[0]!; at++) {
    packet = await sink.getNextPacket(packet);
    if (packet && isSound(packet.data, lengthSize)) sound.push(at);
  }
  return Uint32Array.from(sound);
}

/** Whether an HEVC packet holds a picture marked as decodable though shown early, which
 * the standard calls RADL. Each part of it has its length, then its kind. */
function isSound(data: Uint8Array, lengthSize: number): boolean {
  for (let at = 0; at + lengthSize < data.length; ) {
    const length = data.subarray(at, at + lengthSize).reduce((sum, byte) => sum * 256 + byte, 0);
    const kind = (data[at + lengthSize]! >> 1) & 0x3f;
    if (kind < 32) return kind === 6 || kind === 7;
    at += lengthSize + length;
  }
  return false;
}

/** Whether a VP8 picture only helps to decode others. In its first byte, one bit says
 * that it needs others itself, and one that it is shown. Whole pictures always are, so
 * a picture wiped to zeros is not taken for a hidden one. */
const isHidden = ([first = 0]: Uint8Array): boolean => (first & 0x11) === 0x01;

/** The same, but shown. Safari fails on a picture that is not. Those after it decode the
 * same either way, and as it has no number, it is dropped once decoded. */
function asShown({ data, type }: EncodedPacket): Pick<EncodedPacket, "data" | "type"> {
  const copy = data.slice();
  copy[0]! |= 0x10;
  return { data: copy, type };
}

function order(
  track: InputVideoTrack,
  { ticks, names, hidden }: Listed,
  resolution: number,
  numbers: Int32Array,
): Pick<Packets, "rank" | "number" | "count" | "from"> {
  const shown = Uint32Array.from(ticks.keys());
  shown.sort((a, b) => ticks[a]! - ticks[b]! || a - b);
  const rank = new Uint32Array(ticks.length);
  shown.forEach((packet, place) => (rank[packet] = place));
  const number = Int32Array.from(shown, (packet) => numbers[packet]!);
  const unseen = new Set(hidden);

  async function* from(frame: number) {
    const sink = new EncodedPacketSink(track);
    const wanted = ticks[shown[number.indexOf(frame)]!]!;
    // Some files call a picture whole when it is not, so look inside.
    const whole = await sink.getKeyPacket(wanted / resolution, { verifyKeyPackets: true });
    let packet = whole ?? (await sink.getFirstPacket());
    let at = packet ? names.indexOf(packet.sequenceNumber) : -1;
    if (at < 0) throw damaged();
    for (; packet; packet = await sink.getNextPacket(packet), at++) {
      if (packet.sequenceNumber !== names[at]) throw damaged();
      yield { packet: unseen.has(at) ? asShown(packet) : packet, rank: rank[at]! };
    }
  }
  return { rank, number, count: number.reduce((most, n) => Math.max(most, n + 1), 0), from };
}

/** The contents of the box that describes an MP4 or MOV file. */
async function readMoov(file: File): Promise<Uint8Array> {
  for (let at = 0; at + 8 <= file.size; ) {
    const head = new DataView(await file.slice(at, at + 16).arrayBuffer());
    let start = 8;
    let size = head.getUint32(0);
    if (size === 0) size = file.size - at;
    if (size === 1 && head.byteLength === 16) {
      start = 16;
      size = Number(head.getBigUint64(8));
    }
    if (size < start) break;
    if (head.getUint32(4) === 0x6d6f6f76) {
      if (size > MOST_MOOV) break;
      return new Uint8Array(await file.slice(at + start, at + size).arrayBuffer());
    }
    at += size;
  }
  throw damaged();
}
