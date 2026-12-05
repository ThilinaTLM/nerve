import assert from "node:assert/strict";
import { test } from "node:test";
import {
  SpeechFrameDecoder,
  encodeSpeechEndFrame,
  encodeSpeechErrorFrame,
  encodeSpeechHeaderFrame,
  encodeSpeechMarkFrame,
  encodeSpeechPcmFrame,
} from "../src/domains/speech/speech-stream.js";

test("decodes frames split across arbitrary chunk boundaries", () => {
  const samples = Int16Array.from([0, 1, -1, 32767, -32768]);
  const body = [
    encodeSpeechHeaderFrame({
      sampleRate: 24000,
      channels: 1,
      format: "s16le",
    }),
    encodeSpeechMarkFrame(0, 4_000_000_000),
    encodeSpeechPcmFrame(samples),
    encodeSpeechErrorFrame({ code: "X", message: "boom" }),
    encodeSpeechEndFrame(),
  ];
  const bytes = new Uint8Array(body.reduce((n, b) => n + b.byteLength, 0));
  let offset = 0;
  for (const part of body) {
    bytes.set(part, offset);
    offset += part.byteLength;
  }

  const decoder = new SpeechFrameDecoder();
  const frames = [];
  for (let i = 0; i < bytes.byteLength; i += 3) {
    frames.push(...decoder.push(bytes.subarray(i, i + 3)));
  }

  assert.equal(decoder.hasPartialFrame, false);
  assert.deepEqual(frames, [
    {
      type: "header",
      header: { sampleRate: 24000, channels: 1, format: "s16le" },
    },
    { type: "mark", start: 0, end: 4_000_000_000 },
    { type: "pcm", samples },
    { type: "error", error: { code: "X", message: "boom" } },
    { type: "end" },
  ]);
});

test("rejects unknown frame types", () => {
  const decoder = new SpeechFrameDecoder();
  assert.throws(() => decoder.push(Uint8Array.from([9, 0, 0, 0, 0])));
});
