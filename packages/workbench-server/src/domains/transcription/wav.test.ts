import assert from "node:assert/strict";
import { test } from "node:test";
import { parseWavPcm16Mono16k } from "./wav.js";

function wav(
  samples: number[],
  {
    sampleRate = 16000,
    channels = 1,
    bits = 16,
    declared,
  }: {
    sampleRate?: number;
    channels?: number;
    bits?: number;
    declared?: number;
  } = {},
): Uint8Array {
  const data = samples.length * 2;
  const bytes = new Uint8Array(44 + data);
  const view = new DataView(bytes.buffer);
  const text = (offset: number, value: string) =>
    [...value].forEach((char, i) => (bytes[offset + i] = char.charCodeAt(0)));
  text(0, "RIFF");
  view.setUint32(4, 36 + data, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, channels, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, bits, true);
  text(36, "data");
  view.setUint32(40, declared ?? data, true);
  samples.forEach((sample, i) => view.setInt16(44 + i * 2, sample, true));
  return bytes;
}

void test("reads 16 kHz mono PCM16 samples", () => {
  assert.deepEqual(
    [...parseWavPcm16Mono16k(wav([1, -2, 32767]))],
    [1, -2, 32767],
  );
});

void test("a streamed header that declares no length takes the data present", () => {
  assert.deepEqual(
    [...parseWavPcm16Mono16k(wav([5, 6], { declared: 0xffffffff }))],
    [5, 6],
  );
});

void test("other layouts and non-WAV data are rejected", () => {
  for (const bytes of [
    wav([1], { sampleRate: 44100 }),
    wav([1], { channels: 2 }),
    wav([1], { bits: 8 }),
    new Uint8Array([1, 2, 3]),
  ]) {
    assert.throws(() => parseWavPcm16Mono16k(bytes), {
      code: "UNSUPPORTED_AUDIO_FORMAT",
    });
  }
});

void test("a WAV over 8 minutes is rejected from its own length, whatever the client says", async () => {
  const { validateAudioUpload } = await import("./audio-input.js");
  const data = wav(new Array(16000).fill(0));
  // 1 s of audio: the header, not the claimed duration, decides.
  assert.equal(
    validateAudioUpload({ data, mimeType: "audio/wav", durationMs: 9 * 60_000 })
      .durationMs,
    1000,
  );
  const long = wav(new Array(16000 * 60 * 8 + 16000).fill(0));
  assert.throws(
    () =>
      validateAudioUpload({
        data: long,
        mimeType: "audio/wav",
        durationMs: 1000,
      }),
    { code: "AUDIO_DURATION_TOO_LONG", status: 413 },
  );
});
