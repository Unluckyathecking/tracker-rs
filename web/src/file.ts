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
  from(frame: number): AsyncGenerator<{ packet: EncodedPacket; rank: number }>;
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
  const ticks = await listTicks(track, resolution);
  const format = await input.getFormat();
  const moov = format === MP4 || format === QTFF ? await readMoov(file) : undefined;
  const timing = worded(() => new Timing(ticks, resolution, moov));
  const pixel = await track.getPixelAspectRatio();
  const turns = (await track.getRotation()) / 90;
  const mirrored = await track.getFlip();
  return {
    packets: { config, codec, ...order(track, ticks, resolution, timing.numbers()) },
    timing,
    shape: (width, height) =>
      worded(() => new Shape(width, height, pixel.num, pixel.den, turns, mirrored)),
    turns,
    mirrored,
    hdr: await track.hasHighDynamicRange(),
  };
}

/** The time of every packet in the file's own whole units, without reading pictures. */
async function listTicks(track: InputVideoTrack, resolution: number): Promise<Float64Array> {
  const ticks: number[] = [];
  const all = new EncodedPacketSink(track).packets(undefined, undefined, { metadataOnly: true });
  for await (const packet of all) {
    if (ticks.length === MOST_FRAMES) throw tooLong();
    ticks.push(Math.round(packet.timestamp * resolution));
  }
  return Float64Array.from(ticks);
}

function order(
  track: InputVideoTrack,
  ticks: Float64Array,
  resolution: number,
  numbers: Int32Array,
): Pick<Packets, "rank" | "number" | "count" | "from"> {
  const shown = Uint32Array.from(ticks.keys());
  shown.sort((a, b) => ticks[a]! - ticks[b]! || a - b);
  const rank = new Uint32Array(ticks.length);
  shown.forEach((packet, place) => (rank[packet] = place));
  const number = Int32Array.from(shown, (packet) => numbers[packet]!);

  async function* from(frame: number) {
    const sink = new EncodedPacketSink(track);
    const wanted = ticks[shown[number.indexOf(frame)]!]!;
    // Some files call a picture whole when it is not, so look inside.
    const whole = await sink.getKeyPacket(wanted / resolution, { verifyKeyPackets: true });
    let packet = whole ?? (await sink.getFirstPacket());
    let at = packet ? ticks.indexOf(Math.round(packet.timestamp * resolution)) : -1;
    if (at < 0) throw damaged();
    for (; packet; packet = await sink.getNextPacket(packet), at++) {
      if (Math.round(packet.timestamp * resolution) !== ticks[at]) throw damaged();
      yield { packet, rank: rank[at]! };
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
