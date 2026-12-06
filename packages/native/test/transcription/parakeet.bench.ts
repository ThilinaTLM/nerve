// Opt-in benchmark (not part of CI). Usage:
//   pnpm exec tsx test/transcription/parakeet.bench.ts <packDir> <runtimeLib> <wav>[,<wav>…] [kokoroPackDir]
// Prints load time, RTF per clip and peak RSS (VmHWM). With a Kokoro folder
// (holding model_quantized.onnx and voices/) Kokoro is loaded and used first.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { speech, transcription } from "../../src/index.js";

const [dir, runtime, wavs, kokoro] = process.argv.slice(2);
if (!dir || !runtime || !wavs)
  throw new Error(
    "usage: parakeet.bench.ts <packDir> <runtime> <wav,…> [kokoroDir]",
  );

const rss = () => {
  const status = readFileSync("/proc/self/status", "utf8");
  const mb = (key: string) =>
    Math.round(
      Number(new RegExp(`${key}:\\s+(\\d+)`).exec(status)?.[1] ?? 0) / 1024,
    );
  return `rss ${mb("VmRSS")} MB, peak ${mb("VmHWM")} MB`;
};
const pcm = (path: string) => {
  const bytes = readFileSync(path);
  const start = bytes.indexOf("data") + 8;
  const body = bytes.subarray(start, start + ((bytes.length - start) & ~1));
  return new Int16Array(
    body.buffer.slice(body.byteOffset, body.byteOffset + body.length),
  );
};

if (kokoro) {
  const k = await speech.loadKokoroEngine({
    runtimeLibraryPath: runtime,
    modelPath: join(kokoro, "model_quantized.onnx"),
    voicesDir: join(kokoro, "voices"),
  });
  await k.synthesize({
    text: "Kokoro is loaded next to the dictation model.",
    voice: "af_heart",
    speed: 1,
  });
  console.log(`kokoro loaded: ${rss()}`);
}
const preprocessorPath = ["nemo128.onnx", "nemo80.onnx"]
  .map((n) => join(dir, n))
  .find((p) => existsSync(p));
if (!preprocessorPath) throw new Error("no nemo preprocessor");
let started = performance.now();
const engine = await transcription.loadParakeetEngine({
  runtimeLibraryPath: runtime,
  encoderPath: join(dir, "encoder-model.int8.onnx"),
  decoderJointPath: join(dir, "decoder_joint-model.int8.onnx"),
  preprocessorPath,
  vocabPath: join(dir, "vocab.txt"),
});
console.log(
  `load ${((performance.now() - started) / 1000).toFixed(2)} s, ${rss()}`,
);
for (const wav of wavs.split(",")) {
  const samples = pcm(wav);
  started = performance.now();
  const { text } = await engine.transcribe({ samples });
  const took = (performance.now() - started) / 1000;
  const seconds = samples.length / 16000;
  console.log(
    `${wav}: ${seconds.toFixed(1)} s audio, ${took.toFixed(2)} s, RTF ${(took / seconds).toFixed(3)}, ${rss()}`,
  );
  console.log(`TEXT ${text}`);
}
await engine.close();
