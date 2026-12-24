import assert from "node:assert/strict";
import { test } from "node:test";
import { resolveDevBenchTurn } from "../src/providers/devBenchTurn.js";
import {
  buildDevBenchScript,
  buildDevScript,
} from "../src/providers/dev-bench-script.js";
import { startSidecar } from "./support/sidecar.js";

const RETRYABLE = [
  "Codex error: An error occurred while processing your request. You can retry your request, or contact us through our help center if the error persists.",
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
const PERMANENT = [
  "500 insufficient_quota for org",
  "service unavailable because billing must be updated",
  "rate limit: Monthly usage limit reached",
  "internal error: maximum context length exceeded",
  "network error: too many tokens",
  '429 {"error":{"code":"1308","message":"Usage cap reached"}}',
  "x",
  "",
];

test("provider errors are classified as in the reference", async () => {
  const sidecar = await startSidecar();
  for (const [messages, retryable] of [
    [RETRYABLE, true],
    [PERMANENT, false],
  ] as const)
    for (const message of messages)
      assert.deepEqual(
        await sidecar.call("errors.classify", { message }),
        { retryable },
        message,
      );
});

test("the dev bench turn comes from the transcript", () => {
  const assistant = { role: "assistant", content: [] };
  const toolResult = { role: "toolResult" };
  assert.deepEqual(
    resolveDevBenchTurn([
      { role: "user", content: "old qa-sandbox-bench-1" },
      {
        role: "user",
        content: [{ type: "text", text: "go in qa-sandbox-bench-42 now" }],
      },
      assistant,
      toolResult,
      assistant,
      toolResult,
    ] as never),
    { index: 2, dir: "qa-sandbox-bench-42" },
  );
  const script = buildDevBenchScript("qa-sandbox-bench-123");
  assert.equal(script.flatMap((turn) => turn.tools).length, 12);
  assert.equal(
    buildDevScript("qa-sandbox-burst-7").filter((t) => t.tools.length === 9)
      .length,
    2,
  );
});
