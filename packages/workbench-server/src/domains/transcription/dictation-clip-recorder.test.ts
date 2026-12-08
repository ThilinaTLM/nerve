import assert from "node:assert/strict";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { makeTempDir } from "@nervekit/test-kit";
import { DictationClipRecorder } from "./dictation-clip-recorder.js";

const clip = {
  createdAt: new Date("2026-12-08T10:15:23.412Z"),
  audio: new Uint8Array([1, 2, 3]),
  extension: "wav",
  durationMs: 7420,
  provider: "local" as const,
  model: "parakeet-tdt-0.6b-v3",
  packVersion: "1.0",
  rawText: "hello nerve kit",
  text: "hello NerveKit",
  vocabularyTerms: 3,
  languages: ["en"],
  error: null,
};

void test("writes the audio and its metadata as a named pair", async (t) => {
  const folder = join(await makeTempDir(t), "dictate-clips");
  const recorder = new DictationClipRecorder({
    folder,
    nerveVersion: "1.2.3",
    warn: () => assert.fail("no warning expected"),
  });
  await recorder.record(clip);
  const files = (await readdir(folder)).sort();
  assert.equal(files.length, 2);
  assert.match(files[0] ?? "", /^20261208T101523Z-[0-9a-f]{4}\.json$/);
  const id = (files[0] ?? "").replace(/\.json$/, "");
  assert.equal(files[1], `${id}.wav`);
  assert.deepEqual(
    await readFile(join(folder, `${id}.wav`)),
    Buffer.from([1, 2, 3]),
  );
  const meta = JSON.parse(await readFile(join(folder, `${id}.json`), "utf8"));
  assert.equal(meta.id, id);
  assert.equal(meta.createdAt, "2026-12-08T10:15:23.412Z");
  assert.equal(meta.nerveVersion, "1.2.3");
  assert.equal(meta.rawText, "hello nerve kit");
  assert.equal(meta.error, null);
});

void test("reports write errors instead of throwing", async (t) => {
  const dir = await makeTempDir(t);
  const blocked = join(dir, "file");
  await writeFile(blocked, "x");
  const warnings: string[] = [];
  const recorder = new DictationClipRecorder({
    folder: join(blocked, "dictate-clips"),
    nerveVersion: "1.2.3",
    warn: (message) => warnings.push(message),
  });
  await recorder.record(clip);
  assert.deepEqual(warnings, ["Could not save dictation clip"]);
});
