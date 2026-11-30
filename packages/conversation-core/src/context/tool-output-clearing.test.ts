import assert from "node:assert/strict";
import test from "node:test";
import type { ConversationEvent } from "@nervekit/contracts/core";
import type { AgentResultProfileId } from "@nervekit/contracts/tools";
import { buildModelMessages, type Message } from "./context-projection.js";
import { toolOutputClearingPolicy } from "./tool-output-clearing.js";

const toolOutputClearing = toolOutputClearingPolicy("balanced");

const createdAt = "2026-11-30T00:00:00.000Z";
const usage = {
  input: 0,
  output: 0,
  cacheRead: 0,
  cacheWrite: 0,
  totalTokens: 0,
  cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 },
};

/** A user prompt followed by `turns` tool calls, each returning `bytes` of output. */
function history(
  turns: number,
  bytes: number,
  profile: AgentResultProfileId = "process_output",
): ConversationEvent[] {
  const events: ConversationEvent[] = [
    {
      id: "user",
      conversationId: "conv",
      sequence: 1,
      previousEventId: null,
      turnId: null,
      inputId: null,
      createdAt,
      type: "user_message",
      llmRepresentation: "user",
      payload: { text: "Investigate" },
    } as ConversationEvent,
  ];
  for (let turn = 0; turn < turns; turn++) {
    const assistantId = `assistant_${turn}`;
    events.push({
      ...events[0],
      id: assistantId,
      type: "assistant_message",
      llmRepresentation: "assistant",
      payload: {
        content: [
          {
            type: "toolCall",
            id: `call_${turn}`,
            name: "bash",
            arguments: { command: `step ${turn}` },
          },
        ],
        usage,
        stopReason: "toolUse",
        api: "test",
        provider: "test",
        model: "test",
      },
    } as ConversationEvent);
    const output = `${String(turn).padEnd(bytes - 7, "x")}\nexit 0`;
    events.push({
      ...events[0],
      id: `response_${turn}`,
      type: "tool_call_response",
      llmRepresentation: "tool_result",
      payload: {
        toolCallId: `tool_${turn}`,
        providerCallId: `call_${turn}`,
        toolName: "bash",
        arguments: { command: `step ${turn}` },
        origin: "model",
        assistantEventId: assistantId,
        contentIndex: 0,
        outcome: "completed",
        agentProjection: [{ type: "text", text: output }],
        agentProjectionSnapshot: {
          version: 1,
          profile,
          strategy: "unchanged",
          terminalOutcomePrecedence: false,
          fastPath: true,
          recovery: "none",
          artifactRoles: [],
          counts: [],
          originalTextBytes: bytes,
          originalTextLines: 2,
          displayedTextBytes: bytes,
          displayedTextLines: 2,
        },
        userProjection: { argsPreview: {}, resultPreview: "" },
        supervision: null,
        interactionResolution: null,
        resolutionRequestId: null,
        assetIds: [],
      },
    } as unknown as ConversationEvent);
  }
  return events;
}

const resultText = (message: Message) =>
  message.role === "toolResult" && message.content[0]?.type === "text"
    ? message.content[0].text
    : undefined;
const isStub = (message: Message) =>
  resultText(message)?.startsWith("[Older tool output cleared") ?? false;

void test("old large tool output is replaced by a stub; newest output, short histories and the off setting keep results intact", () => {
  const short = buildModelMessages(history(8, 12_000), { toolOutputClearing });
  assert.equal(short.filter(isStub).length, 0);

  const path = history(60, 12_000);
  const messages = buildModelMessages(path, {
    toolOutputClearing,
    resolveToolOutputPath: (event) => `/data/${event.payload.toolCallId}.txt`,
  });
  const results = messages.filter((message) => message.role === "toolResult");
  const stubs = results.filter(isStub);
  assert.ok(stubs.length > 0);
  // Cleared results are the oldest, and at least the protected size stays intact.
  assert.deepEqual(results.slice(0, stubs.length), stubs);
  assert.ok((results.length - stubs.length) * 3_000 >= 10_000);
  assert.equal(
    resultText(stubs[0]),
    "[Older tool output cleared from context: 11.7 KB, 2 lines. Full output: /data/tool_0.txt]\nexit 0",
  );
  assert.equal(buildModelMessages(path).filter(isStub).length, 0);
});

void test("clearing is stable across requests and rewrites earlier history only in rare batches", () => {
  const path = history(120, 12_000);
  let previous: Message[] = [];
  let rewrites = 0;
  for (let length = 1; length <= path.length; length++) {
    if (path[length - 1].type !== "tool_call_response") continue;
    const messages = buildModelMessages(path.slice(0, length), {
      toolOutputClearing,
    });
    const prefixKept = previous.every(
      (message, index) =>
        JSON.stringify(message) === JSON.stringify(messages[index]),
    );
    if (!prefixKept) {
      rewrites++;
      // A batch only turns intact results into stubs; it never restores one.
      previous.forEach((message, index) => {
        if (isStub(message)) assert.ok(isStub(messages[index]));
      });
    }
    previous = messages;
  }
  assert.ok(rewrites >= 2, `expected repeated batches, got ${rewrites}`);
  // Each batch frees at least 20k tokens: 120 results of ~3k tokens allow at most 18.
  assert.ok(rewrites <= 18, `expected rare batches, got ${rewrites}`);
});

void test("answers and sub-agent reports are never cleared", () => {
  const messages = buildModelMessages(history(60, 12_000, "human_response"), {
    toolOutputClearing,
  });
  assert.equal(messages.filter(isStub).length, 0);
});
