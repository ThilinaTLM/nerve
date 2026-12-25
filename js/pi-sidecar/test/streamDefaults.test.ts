import type { Api, Model } from "@earendil-works/pi-ai";
import assert from "node:assert/strict";
import { test } from "node:test";
import { withNerveSimpleStreamDefaults } from "../src/stream.js";

const model = (provider: string, baseUrl = "") =>
  ({ provider, api: "openai-completions", baseUrl }) as Model<Api>;

test("a routing session is supplied for OpenCode endpoints only when absent", () => {
  for (const target of [
    model("opencode-go"),
    model("opencode"),
    model("custom", "https://opencode.ai/inference/go/openai/v1"),
  ]) {
    assert.ok(
      withNerveSimpleStreamDefaults(target, { apiKey: "key" }).sessionId,
    );
    assert.equal(
      withNerveSimpleStreamDefaults(target, {
        apiKey: "key",
        sessionId: "conv_1",
      }).sessionId,
      "conv_1",
    );
  }
  assert.equal(
    withNerveSimpleStreamDefaults(model("anthropic"), { apiKey: "key" })
      .sessionId,
    undefined,
  );
});
