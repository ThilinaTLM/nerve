import assert from "node:assert/strict";
import { test } from "node:test";
import { waitFor } from "@nervekit/test-kit";
import {
  LocalKokoroEngine,
  type KokoroEngine,
  type NativeSpeech,
} from "./local-kokoro-engine.js";

/** Like the native engine: one synthesis at a time, overlap rejects as busy. */
class FakeNativeEngine implements KokoroEngine {
  running = false;
  release: (() => void) | undefined;
  texts: string[] = [];

  async synthesize(options: { text: string }) {
    if (this.running) throw new Error("The speech engine is busy");
    this.running = true;
    this.texts.push(options.text);
    try {
      await new Promise<void>((resolve) => (this.release = resolve));
      return { sampleRate: 24000, samples: new Int16Array([1]) };
    } finally {
      this.running = false;
    }
  }

  async close(): Promise<void> {}
}

const resolved = {
  packId: "kokoro",
  sampleRate: 24000,
  voices: ["af_heart"],
  defaultVoice: "af_heart",
  runtimeLibraryPath: "/rt/lib.so",
  modelPath: "/kokoro/model.onnx",
  voicesDir: "/kokoro/voices",
};

void test("a new reading waits for the sentence a stopped reading left running", async () => {
  const native = new FakeNativeEngine();
  const speech: NativeSpeech = { loadKokoroEngine: async () => native };
  const engine = new LocalKokoroEngine(resolved, speech);
  const options = { voice: "af_heart", speed: 1 };

  // The first reading's listener leaves while its sentence is synthesizing.
  const firstReading = engine.synthesize("First sentence here.", options);
  const first = firstReading[Symbol.asyncIterator]();
  const abandoned = first.next();
  await waitFor(() => native.running);

  const secondReading = engine.synthesize("Second sentence here.", options);
  const second = secondReading[Symbol.asyncIterator]();
  const next = second.next();
  await Promise.resolve();
  assert.deepEqual(native.texts, ["First sentence here."]);

  native.release?.();
  await abandoned;
  await waitFor(() => native.texts.length === 2);
  native.release?.();
  const chunk = await next;
  assert.equal(chunk.done, false);
  assert.deepEqual(native.texts, [
    "First sentence here.",
    "Second sentence here.",
  ]);
});

void test("chunks carry the range of the text they speak", async () => {
  const native = new FakeNativeEngine();
  const engine = new LocalKokoroEngine(resolved, {
    loadKokoroEngine: async () => native,
  });
  const text = "First sentence here.\nSecond sentence here.";
  const chunks: { start?: number; end?: number }[] = [];
  const reading = (async () => {
    for await (const chunk of engine.synthesize(text, {
      voice: "af_heart",
      speed: 1,
    }))
      chunks.push({ start: chunk.start, end: chunk.end });
  })();
  for (let i = 1; i <= 2; i += 1) {
    await waitFor(() => native.texts.length === i && native.running);
    native.release?.();
  }
  await reading;
  assert.deepEqual(chunks, [
    { start: 0, end: 20 },
    { start: 21, end: 42 },
  ]);
});
