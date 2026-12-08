import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { isRetryableProviderError } from "../../src/models/provider-errors.js";

describe("provider error classification", () => {
  it("retries OpenAI's generic server-side processing failure", () => {
    assert.equal(
      isRetryableProviderError(
        "Codex error: An error occurred while processing your request. You can retry your request, or contact us through our help center if the error persists.",
      ),
      true,
    );
  });

  it("retries known transient provider failures", () => {
    const messages = [
      "provider returned error 500",
      "too many requests (429)",
      "service unavailable 503",
      "network error: fetch failed",
      "connection lost while reading response",
      "websocket closed unexpectedly",
      "stream ended before message_stop",
      "request timed out",
      "provider overloaded",
      "Claude Code's stream from Anthropic was cut short after the reply had begun",
      "Throttling error: Too many tokens, please wait before trying again.",
      "upstream_error: upstream SSE stream failed",
      "Provider stopped with: MALFORMED_RESPONSE",
    ];

    for (const message of messages) {
      assert.equal(isRetryableProviderError(message), true, message);
    }
  });

  it("does not retry permanent failures even with transient wording", () => {
    const messages = [
      "500 insufficient_quota for org",
      "service unavailable because billing must be updated",
      "rate limit: Monthly usage limit reached",
      "internal error: maximum context length exceeded",
      "network error: too many tokens",
      '429 {"error":{"code":"1308","message":"Usage cap reached"}}',
    ];

    for (const message of messages) {
      assert.equal(isRetryableProviderError(message), false, message);
    }
  });

  it("does not retry absent or unknown failures", () => {
    assert.equal(isRetryableProviderError(undefined), false);
    assert.equal(isRetryableProviderError("x"), false);
  });
});
