// Reading small files made here, some of them with false claims written in.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  BufferTarget,
  EncodedAudioPacketSource,
  EncodedPacket,
  EncodedVideoPacketSource,
  MkvOutputFormat,
  Mp4OutputFormat,
  Output,
  WebMOutputFormat,
} from "mediabunny";
import { openFile } from "../src/file.js";
import { Problem } from "../src/words.js";
import { initSync } from "../wasm/tracker_web.js";

initSync({ module: readFileSync("wasm/tracker_web_bg.wasm") });

const FRAMES = 6;

/** An MP4 of six pictures a tenth of a second apart, then some sound. What is in them
 * is nonsense, as nothing here decodes them. */
async function mp4(colorSpace?: VideoColorSpaceInit): Promise<Uint8Array<ArrayBuffer>> {
  const target = new BufferTarget();
  const output = new Output({ format: new Mp4OutputFormat({ fastStart: "in-memory" }), target });
  const [video, audio] = [new EncodedVideoPacketSource("vp9"), new EncodedAudioPacketSource("mp3")];
  output.addVideoTrack(video);
  output.addAudioTrack(audio);
  await output.start();
  const packet = (i: number) => new EncodedPacket(new Uint8Array(8), i ? "delta" : "key", i / 10, 0.1);
  const picture = { codec: "vp09.00.10.08", codedWidth: 64, codedHeight: 48, colorSpace };
  const sound = { codec: "mp3", numberOfChannels: 1, sampleRate: 48_000 };
  for (let i = 0; i < FRAMES; i++) {
    await video.add(packet(i), { decoderConfig: picture });
    await audio.add(new EncodedPacket(new Uint8Array(8), "key", i / 10, 0.1), { decoderConfig: sound });
  }
  await output.finalize();
  return new Uint8Array(target.buffer!);
}

/** Where the contents of each box of this name start. */
function boxes(file: Uint8Array, name: string): number[] {
  const letters = [...name].map((letter) => letter.charCodeAt(0));
  const starts = [...file.keys()].filter((at) => letters.every((l, i) => file[at + i] === l));
  assert.ok(starts.length > 0, name);
  return starts.map((at) => at + 4);
}

const write = (file: Uint8Array, at: number, value: number) =>
  new DataView(file.buffer).setUint32(at, value);

const open = (file: Uint8Array<ArrayBuffer>) => openFile(new File([file], "clip.mp4"));

test("the video track is found whatever number the file gives it", async () => {
  const file = await mp4();
  assert.equal((await open(file)).packets.count, FRAMES);
  // After version, flags and two dates, which are longer in version 1.
  const heads = boxes(file, "tkhd").map((at) => at + (file[at] === 1 ? 20 : 12));
  assert.equal(heads.length, 2);
  for (const [video, sound] of [[2, 1], [7, 9]] as const) {
    write(file, heads[0]!, video);
    write(file, heads[1]!, sound);
    assert.equal((await open(file)).packets.count, FRAMES);
  }
});

test("a file that claims more frames than anyone could use is refused", async () => {
  const small = await mp4();
  // Frames of one byte each may run to the end of the file, so give it some length.
  const file = new Uint8Array(small.length + 1_600_000);
  file.set(small);
  write(file, small.length, 1_600_000);
  file.set(new TextEncoder().encode("free"), small.length + 4);
  const claim = (frames: number) => {
    const [times] = boxes(file, "stts");
    const [sizes] = boxes(file, "stsz");
    const [pieces] = boxes(file, "stsc");
    write(file, times! + 8, frames);
    write(file, sizes! + 4, 1);
    write(file, sizes! + 8, frames);
    write(file, pieces! + 12, frames);
  };
  claim(20_000);
  const { count } = (await open(file)).packets;
  assert.ok(count >= 20_000, `${count} frames found`);
  claim(1_500_000);
  await assert.rejects(open(file), (error) => {
    assert.ok(error instanceof Problem);
    assert.match(error.message, /too many frames/);
    return true;
  });
});

/** A VP8 WebM of pictures that begin with these bytes, at these tenths of a second. */
async function vp8(pictures: [first: number, tenths: number][]): Promise<File> {
  const target = new BufferTarget();
  const output = new Output({ format: new WebMOutputFormat(), target });
  const video = new EncodedVideoPacketSource("vp8");
  output.addVideoTrack(video);
  await output.start();
  const decoderConfig = { codec: "vp8", codedWidth: 64, codedHeight: 48 };
  for (const [first, tenths] of pictures) {
    const type = first === 0x10 ? "key" : "delta";
    await video.add(new EncodedPacket(Uint8Array.of(first, 1, 2, 3), type, tenths / 10, 0.1), { decoderConfig });
  }
  await output.finalize();
  return new File([target.buffer!], "clip.webm");
}

test("VP8 pictures that are never shown are not frames, but wiped ones are", async () => {
  // Shown, hidden with the time of the next, shown, hidden with its own, wiped, shown.
  const { packets } = await openFile(await vp8([[0x10, 0], [0x01, 1], [0x11, 1], [0x01, 2], [0, 3], [0x11, 4]]));
  assert.equal(packets.count, 4);
  assert.deepEqual([...packets.number], [0, -1, 1, -1, 2, 3]);
  // Decoders are given the hidden ones as if shown.
  const given: number[] = [];
  for await (const { packet } of packets.from(0)) given.push(packet.data[0]!);
  assert.deepEqual(given, [0x10, 0x11, 0x11, 0x11, 0, 0x11]);
});

test("a jump to a whole picture finds it behind a hidden one with its time", async () => {
  const { packets } = await openFile(await vp8([[0x10, 0], [0x01, 1], [0x10, 1], [0x11, 2]]));
  assert.deepEqual([...packets.number], [0, -1, 1, 2]);
  const given: [first: number, rank: number][] = [];
  for await (const { packet, rank } of packets.from(1)) given.push([packet.data[0]!, rank]);
  assert.deepEqual(given, [[0x10, 2], [0x11, 3]]);
});

test("HEVC pictures shown before the first are frames if marked as needing nothing else", async () => {
  // The least a description can hold: version 1, and lengths of four bytes.
  const description = new Uint8Array(23);
  [description[0], description[21]] = [1, 3];
  const target = new BufferTarget();
  const output = new Output({ format: new MkvOutputFormat(), target });
  const video = new EncodedVideoPacketSource("hevc");
  output.addVideoTrack(video);
  await output.start();
  const decoderConfig = { codec: "hev1.1.6.L93.B0", codedWidth: 64, codedHeight: 48, description };
  // A whole picture, one that needs others, two that do not, and an ordinary one. The
  // third begins with a part that is not a picture.
  const [note, end] = [[0, 0, 0, 2, 39 << 1, 1], [1, 0]];
  const pictures = [[[], 21, 4], [[], 9, 1], [note, 7, 3], [[], 6, 2], [[], 1, 5]] as const;
  for (const [before, kind, tenths] of pictures) {
    const data = Uint8Array.from([...before, 0, 0, 0, 3, kind << 1, ...end]);
    const type = kind === 21 ? "key" : "delta";
    await video.add(new EncodedPacket(data, type, tenths / 10, 0.1), { decoderConfig });
  }
  await output.finalize();
  const { packets } = await openFile(new File([target.buffer!], "clip.mkv"));
  assert.deepEqual([...packets.number], [-1, 0, 1, 2, 3]);
});

test("a clip that says it is HDR is known to be", async () => {
  assert.equal((await open(await mp4())).hdr, false);
  for (const [transfer, hdr] of [["bt709", false], ["pq", true], ["hlg", true]] as const) {
    const colours = { primaries: "bt709", transfer, matrix: "bt709", fullRange: false };
    assert.equal((await open(await mp4(colours as VideoColorSpaceInit))).hdr, hdr, transfer);
  }
});
