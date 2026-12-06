import assert from "node:assert/strict";
import { test } from "node:test";
import { mergePreservingUnknown } from "./merge.js";

void test("keeps unknown fields of the same variant", () => {
  assert.deepEqual(
    mergePreservingUnknown(
      { model: { provider: "local", pack: "a", future: 1 } },
      { model: { provider: "local", pack: "b" } },
    ),
    { model: { provider: "local", pack: "b", future: 1 } },
  );
});

void test("replaces a value that switches union variant", () => {
  assert.deepEqual(
    mergePreservingUnknown(
      { model: { provider: "chatgpt", id: "gpt-4o-transcribe" } },
      { model: { provider: "local", pack: "parakeet-tdt-110m-en" } },
    ),
    { model: { provider: "local", pack: "parakeet-tdt-110m-en" } },
  );
});
