import assert from "node:assert/strict";
import test from "node:test";
import type { Message } from "@earendil-works/pi-ai";
import { resolveDevBenchTurn } from "../../src/models/dev-bench-provider.js";
import {
  buildDevBenchScript,
  buildDevScript,
  DEV_BENCH_FIRST_TOKEN_MS,
  DEV_BENCH_TOKEN_SIZE,
  DEV_BENCH_TOKENS_PER_SECOND,
} from "../../src/models/dev-bench-script.js";

test("dev bench script is deterministic with ~12 tool calls", () => {
  const dir = "qa-sandbox-bench-123";
  const script = buildDevBenchScript(dir);
  assert.deepEqual(script, buildDevBenchScript(dir));
  const tools = script.flatMap((turn) => turn.tools);
  assert.equal(tools.length, 12);
  assert.deepEqual(script.at(-1)?.tools, []);
  assert.ok(tools.every((tool) => JSON.stringify(tool).includes(dir)));
});

test("dev bench streams for roughly 30-45 seconds", () => {
  const script = buildDevBenchScript("qa-sandbox-bench-1");
  const chars = script.reduce(
    (sum, turn) =>
      sum +
      turn.thinking.length +
      turn.text.length +
      JSON.stringify(turn.tools.map((tool) => tool.args)).length,
    0,
  );
  const streamMs =
    (chars / (DEV_BENCH_TOKEN_SIZE * 4)) *
    ((DEV_BENCH_TOKEN_SIZE / DEV_BENCH_TOKENS_PER_SECOND) * 1000);
  const total = streamMs + script.length * DEV_BENCH_FIRST_TOKEN_MS + 12 * 400;
  assert.ok(total > 28_000 && total < 45_000, `estimated ${total} ms`);
});

test("turn index and folder come from the transcript", () => {
  const assistant = { role: "assistant", content: [] } as unknown as Message;
  const toolResult = { role: "toolResult" } as unknown as Message;
  const messages = [
    { role: "user", content: "old qa-sandbox-bench-1" },
    {
      role: "user",
      content: [{ type: "text", text: "go in qa-sandbox-bench-42 now" }],
    },
    assistant,
    toolResult,
    assistant,
    toolResult,
  ] as unknown as Message[];
  assert.deepEqual(resolveDevBenchTurn(messages), {
    index: 2,
    dir: "qa-sandbox-bench-42",
  });
});

test("a burst folder selects nine parallel calls per burst turn", () => {
  const script = buildDevScript("qa-sandbox-burst-7");
  const bursts = script.filter((turn) => turn.tools.length === 9);
  assert.equal(bursts.length, 2);
  assert.ok(
    bursts.every(
      (turn) => turn.tools.filter((t) => t.name === "read").length === 8,
    ),
  );
  assert.equal(
    resolveDevBenchTurn([
      { role: "user", content: "use qa-sandbox-burst-7" },
    ] as unknown as Message[]).dir,
    "qa-sandbox-burst-7",
  );
});
