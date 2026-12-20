import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { Api, Model } from "@earendil-works/pi-ai";
import { withNerveSimpleStreamDefaults } from "../../src/models/model-streaming.js";

const model = (provider: string) =>
  ({ provider, api: "openai-completions" }) as Model<Api>;

describe("streamSimple defaults", () => {
  it("supplies a routing session for OpenCode endpoints only when absent", () => {
    for (const target of [
      model("opencode-go"),
      model("opencode"),
      {
        ...model("custom"),
        baseUrl: "https://opencode.ai/inference/go/openai/v1",
      } as Model<Api>,
    ]) {
      const fallback = withNerveSimpleStreamDefaults(target, {
        apiKey: "key",
      });
      assert.ok(fallback?.sessionId);
      assert.equal(
        withNerveSimpleStreamDefaults(target, {
          apiKey: "key",
          sessionId: "conv_1",
        })?.sessionId,
        "conv_1",
      );
    }
    assert.equal(
      withNerveSimpleStreamDefaults(model("anthropic"), { apiKey: "key" })
        ?.sessionId,
      undefined,
    );
  });
});
