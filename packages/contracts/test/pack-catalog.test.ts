import assert from "node:assert/strict";
import { test } from "node:test";
import {
  packCatalog,
  packDefinitionSchema,
} from "../src/domains/packs/index.js";

test("catalog entries are valid and requirements resolve", () => {
  const ids = new Set(packCatalog.map((pack) => pack.id));
  for (const pack of packCatalog) {
    packDefinitionSchema.parse(pack);
    for (const required of pack.requires) assert.ok(ids.has(required));
  }
});

test("kokoro pins one revision and has a default voice among its voices", () => {
  const kokoro = packCatalog.find((pack) => pack.id === "kokoro-v1-en")!;
  const speech = kokoro.speech!;
  assert.equal(speech.voices.length, 29);
  assert.ok(speech.voices.some((voice) => voice.id === speech.defaultVoice));
  const files = kokoro.variants[0]!.files;
  assert.ok(files.some((file) => file.path === speech.model));
  for (const file of files) assert.match(file.url, /\/resolve\/[0-9a-f]{40}\//);
});

test("runtime variants extract to the declared library path", () => {
  const runtime = packCatalog.find((pack) => pack.kind === "runtime")!;
  for (const variant of runtime.variants) {
    assert.ok(variant.library);
    assert.equal(variant.files[0]?.path, variant.library);
    assert.equal(
      variant.files[0]?.extract?.entry,
      `onnxruntime/capi/${variant.library}`,
    );
  }
});
