// Reading small files made here, some of them with false claims written in.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  BufferTarget,
  EncodedAudioPacketSource,
  EncodedPacket,
  EncodedVideoPacketSource,
  Mp4OutputFormat,
  Output,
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

test("a clip that says it is HDR is known to be", async () => {
  assert.equal((await open(await mp4())).hdr, false);
  for (const [transfer, hdr] of [["bt709", false], ["pq", true], ["hlg", true]] as const) {
    const colours = { primaries: "bt709", transfer, matrix: "bt709", fullRange: false };
    assert.equal((await open(await mp4(colours as VideoColorSpaceInit))).hdr, hdr, transfer);
  }
});
