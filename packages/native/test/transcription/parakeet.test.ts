// Opt-in end-to-end test: set NERVE_PARAKEET_E2E_DIR (pack folder with
// encoder-model.int8.onnx, decoder_joint-model.int8.onnx, nemo80|nemo128.onnx and
// vocab.txt), NERVE_PARAKEET_E2E_RUNTIME (libonnxruntime) and NERVE_PARAKEET_E2E_WAV
// (16 kHz mono PCM16 WAV); NERVE_PARAKEET_E2E_EXPECT is lowercase text the result must contain.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { transcription } from "../../src/index.js";

const dir = process.env.NERVE_PARAKEET_E2E_DIR;
const runtime = process.env.NERVE_PARAKEET_E2E_RUNTIME;
const wavPath = process.env.NERVE_PARAKEET_E2E_WAV;
const enabled = Boolean(dir && runtime && wavPath && existsSync(dir));

test("transcription reports availability", () => {
  assert.equal(transcription.isAvailable(), true);
});

test("loading missing files rejects without crashing", async () => {
  await assert.rejects(
    transcription.loadParakeetEngine({
      runtimeLibraryPath: "/nonexistent/libonnxruntime.so",
      encoderPath: "/nonexistent/encoder.onnx",
      decoderJointPath: "/nonexistent/decoder.onnx",
      preprocessorPath: "/nonexistent/nemo80.onnx",
      vocabPath: "/nonexistent/vocab.txt",
    }),
    /not found/,
  );
});

function pcm(path: string): Int16Array {
  const bytes = readFileSync(path);
  const data = bytes.indexOf("data") + 8;
  const copy = bytes.subarray(data, data + ((bytes.length - data) & ~1));
  return new Int16Array(
    copy.buffer.slice(copy.byteOffset, copy.byteOffset + copy.length),
  );
}

test(
  "parakeet transcribes a clip, rejects a concurrent call and cancels",
  { skip: !enabled },
  async () => {
    const root = dir as string;
    const preprocessorPath = ["nemo128.onnx", "nemo80.onnx"]
      .map((n) => join(root, n))
      .find((p) => existsSync(p));
    assert.ok(preprocessorPath, "no nemo preprocessor in the pack folder");
    const engine = await transcription.loadParakeetEngine({
      runtimeLibraryPath: runtime as string,
      encoderPath: join(root, "encoder-model.int8.onnx"),
      decoderJointPath: join(root, "decoder_joint-model.int8.onnx"),
      preprocessorPath,
      vocabPath: join(root, "vocab.txt"),
    });
    try {
      const samples = pcm(wavPath as string);
      const results = await Promise.allSettled([
        engine.transcribe({ samples }),
        engine.transcribe({ samples }),
      ]);
      const fulfilled = results.filter((r) => r.status === "fulfilled");
      const rejected = results.filter((r) => r.status === "rejected");
      assert.equal(fulfilled.length, 1);
      assert.equal(rejected.length, 1);
      assert.match(String(rejected[0]?.reason), /busy/);
      const { text } = fulfilled[0]?.value as { text: string };
      assert.ok(text.length > 0);
      const expected = process.env.NERVE_PARAKEET_E2E_EXPECT;
      if (expected) assert.ok(text.toLowerCase().includes(expected), text);
      const controller = new AbortController();
      const cancelled = engine.transcribe({
        samples,
        signal: controller.signal,
      });
      controller.abort();
      await assert.rejects(cancelled);
    } finally {
      await engine.close();
    }
    await assert.rejects(
      engine.transcribe({ samples: new Int16Array(16000) }),
      /closed/,
    );
  },
);
