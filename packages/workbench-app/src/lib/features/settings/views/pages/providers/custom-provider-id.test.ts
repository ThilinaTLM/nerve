import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { takenProviderId } from "./custom-provider-id";

describe("takenProviderId", () => {
  const taken = [{ id: "anthropic", name: "Anthropic" }];

  it("refuses an id another provider uses and names it", () => {
    assert.equal(
      takenProviderId("anthropic", taken),
      "“anthropic” is already used by Anthropic. Choose another id.",
    );
  });

  it("accepts a free id", () => {
    assert.equal(takenProviderId("anthropic-proxy", taken), undefined);
  });
});
