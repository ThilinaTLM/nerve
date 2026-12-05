import assert from "node:assert/strict";
import { test } from "node:test";
import type { DictationNotReadyReason } from "@nervekit/contracts/transcription";
import { dictationSetupTitle } from "./dictation-readiness";

const model = { provider: "local" as const, pack: "parakeet-tdt-0.6b-v3" };

void test("the mic records while dictation is ready or its state is unknown", () => {
  assert.equal(dictationSetupTitle({ ready: true, model }), undefined);
  assert.equal(dictationSetupTitle(undefined), undefined);
});

void test("the mic's title says why it opens the settings", () => {
  const title = (reason: DictationNotReadyReason) =>
    dictationSetupTitle({ ready: false, reason, model });
  assert.equal(title("off"), "Set up dictation");
  assert.equal(title("model_not_installed"), "Set up dictation");
  assert.equal(title("unsupported_platform"), "Set up dictation");
  assert.equal(title("chatgpt_not_connected"), "Connect ChatGPT for dictation");
  assert.equal(title("model_downloading"), "Dictation model is downloading");
});
