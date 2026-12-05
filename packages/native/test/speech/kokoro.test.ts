// Opt-in end-to-end test: set NERVE_SPEECH_E2E_DIR to a folder holding the ONNX
// Runtime shared library, model_quantized.onnx and voices/ (see README).
import assert from "node:assert/strict";
import { existsSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { speech } from "../../src/index.js";

const dir = process.env.NERVE_SPEECH_E2E_DIR;

test("speech reports availability", () => {
  assert.equal(speech.isAvailable(), true);
});

test("loading a missing runtime rejects without crashing", async () => {
  await assert.rejects(
    speech.loadKokoroEngine({
      runtimeLibraryPath: "/nonexistent/libonnxruntime.so",
      modelPath: "/nonexistent/model.onnx",
      voicesDir: "/nonexistent/voices",
    }),
    /not found/,
  );
});

function runtimeLibrary(root: string): string {
  const name = readdirSync(root).find((f) =>
    /^(lib)?onnxruntime\.(so|dylib|dll)(\.[\d.]+)?$|^libonnxruntime\.so\.[\d.]+$/.test(
      f,
    ),
  );
  assert.ok(name, "no onnxruntime library in NERVE_SPEECH_E2E_DIR");
  return join(root, name);
}

function wav(samples: Int16Array, rate: number): Buffer {
  const header = Buffer.alloc(44);
  header.write("RIFF", 0);
  header.writeUInt32LE(36 + samples.byteLength, 4);
  header.write("WAVEfmt ", 8);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(rate, 24);
  header.writeUInt32LE(rate * 2, 28);
  header.writeUInt16LE(2, 32);
  header.writeUInt16LE(16, 34);
  header.write("data", 36);
  header.writeUInt32LE(samples.byteLength, 40);
  return Buffer.concat([
    header,
    Buffer.from(samples.buffer, samples.byteOffset, samples.byteLength),
  ]);
}

test(
  "kokoro synthesizes audible 24 kHz speech",
  { skip: !dir || !existsSync(dir ?? "") },
  async () => {
    const root = dir as string;
    const engine = await speech.loadKokoroEngine({
      runtimeLibraryPath: runtimeLibrary(root),
      modelPath: join(root, "model_quantized.onnx"),
      voicesDir: join(root, "voices"),
    });
    try {
      const audio = await engine.synthesize({
        text: "Hello from Nerve. This is a test of local speech.",
        voice: "af_heart",
        speed: 1,
      });
      assert.equal(audio.sampleRate, 24000);
      assert.ok(audio.samples.length > 24000, "at least one second of audio");
      const peak = audio.samples.reduce((m, s) => Math.max(m, Math.abs(s)), 0);
      assert.ok(peak > 1000, `audible peak, got ${peak}`);
      if (process.env.NERVE_SPEECH_E2E_WAV)
        writeFileSync(
          process.env.NERVE_SPEECH_E2E_WAV,
          wav(audio.samples, audio.sampleRate),
        );

      await assert.rejects(
        engine.synthesize({ text: "Hi.", voice: "zz_nobody", speed: 1 }),
        /Unknown voice/,
      );
      const pending = engine.synthesize({
        text: "One two three. Four five six.",
        voice: "af_heart",
        speed: 1,
      });
      await assert.rejects(
        engine.synthesize({ text: "Hi.", voice: "af_heart", speed: 1 }),
        /busy/,
      );
      await pending;
      const controller = new AbortController();
      controller.abort();
      await assert.rejects(
        engine.synthesize({
          text: "Hi.",
          voice: "af_heart",
          speed: 1,
          signal: controller.signal,
        }),
      );
    } finally {
      await engine.close();
    }
    await assert.rejects(
      engine.synthesize({ text: "Hi.", voice: "af_heart", speed: 1 }),
      /closed/,
    );
  },
);
