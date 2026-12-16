import assert from "node:assert/strict";
import { test } from "node:test";
import type {
  ConversationSnapshot,
  TransferredConversationEvent,
} from "@nervekit/contracts/core";

// The adapter only reads the catalog; no reactive runtime is needed here.
Object.defineProperty(globalThis, "$state", {
  configurable: true,
  value: <T>(value: T): T => value,
});
const { conversationTranscript, committedTranscript, liveTranscript } =
  await import("./core-transcript.adapter");
const { visibleHeadEventId } = await import("./cache-warm-events");
Reflect.deleteProperty(globalThis, "$state");

const createdAt = "2026-10-24T10:00:00.000Z";
const snapshot = {
  conversation: {
    id: "conversation",
    projectId: "project",
    status: "idle",
    headEventId: null,
    updatedAt: createdAt,
  },
  config: { workingDirectory: "/project" },
  toolCalls: [],
  queue: [],
  asyncBash: [],
  compaction: null,
} as unknown as ConversationSnapshot;

function notice(
  id: string,
  producer: string,
  subtype: "notification" | "user_intervention" = "notification",
): TransferredConversationEvent {
  return {
    id,
    conversationId: "conversation",
    previousEventId: null,
    turnId: null,
    inputId: null,
    sequence: 1,
    createdAt,
    type: "system_event",
    llmRepresentation: "none",
    payload: { subtype, producer, text: id },
  };
}

function transcript(events: TransferredConversationEvent[]) {
  return conversationTranscript({
    snapshot,
    events,
    liveBlocks: [],
    toolOutput: {},
  });
}

test("historical profile receipts are hidden before transcript row accounting", () => {
  const events = ["accepted", "applied", "rejected"].map((phase) =>
    notice(phase, `agent-profile:${phase}`),
  );
  events.push(notice("ordinary", "background-task:completed"));
  const result = transcript(events);
  assert.deepEqual(
    result.entries.map((entry) => entry.id),
    ["ordinary"],
  );
  assert.equal(result.entries[0].kind, "message");
  assert.equal(events.length, 4, "stored history is not rewritten");
});

test("unrelated notifications and actual command results remain visible", () => {
  const events = [
    notice("notification", "agent-profile"),
    notice("other", "other:agent-profile:applied"),
    notice("command", "agent-profile:command", "user_intervention"),
  ];
  const result = transcript(events);
  assert.deepEqual(
    result.entries.map(({ id, kind, text }) => ({ id, kind, text })),
    events.map(({ id }) => ({ id, kind: "message", text: id })),
  );
});

test("unchanged rows and tool calls keep identity across a delta", () => {
  const user = notice("user", "background-task:completed");
  const response = {
    id: "resp",
    conversationId: "conversation",
    previousEventId: null,
    turnId: "turn",
    inputId: null,
    sequence: 2,
    createdAt,
    type: "tool_call_response",
    llmRepresentation: "none",
    payload: {
      toolCallId: "tool-1",
      toolName: "bash",
      outcome: "completed",
      startedAt: createdAt,
      userProjection: { argsPreview: { command: "ls" }, resultPreview: "ok" },
    },
  } as unknown as TransferredConversationEvent;
  const first = transcript([user, response]);
  const next = transcript([user, response, notice("later", "other:x")]);
  assert.equal(next.entries[0], first.entries[0]);
  assert.equal(next.toolCalls[0], first.toolCalls[0]);
});

test("live blocks never feed the committed projection", () => {
  const user = notice("user", "background-task:completed");
  const committed = committedTranscript({ snapshot, events: [user] });
  const running = {
    ...committed.run,
    running: true,
    status: "running" as const,
  };
  const live = (text: string) =>
    liveTranscript({
      run: running,
      queuedPrompts: committed.queuedPrompts,
      liveBlocks: [{ turnId: "turn", contentIndex: 0, text, thinking: "" }],
      toolOutput: { tool: text },
    });
  assert.equal(live("a")?.turns[0].messages[0].blocks[0].kind, "text");
  assert.equal(live("ab")?.toolOutputsByToolCallId.tool.text, "ab");
  assert.equal(live("a")?.runId, "turn", "live turn supplies the run fallback");
  assert.equal(
    liveTranscript({
      run: { ...running, running: false },
      queuedPrompts: [],
      liveBlocks: [],
      toolOutput: {},
    }),
    undefined,
  );
});

function cacheWarm(
  id: string,
  previousEventId: string | null,
): TransferredConversationEvent {
  const usage = {
    input: 1,
    output: 1,
    cacheRead: 100,
    cacheWrite: 0,
    totalTokens: 102,
    cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0.01 },
  };
  return {
    id,
    conversationId: "conversation",
    previousEventId,
    turnId: null,
    inputId: null,
    sequence: 1,
    createdAt,
    type: "system_event",
    llmRepresentation: "none",
    payload: {
      subtype: "cache_warm",
      usage,
      api: "anthropic-messages",
      provider: "anthropic",
      model: "claude",
    },
  };
}

test("cache refreshes never reach the transcript or the history tree", () => {
  const reply = { ...notice("reply", "x"), previousEventId: null };
  const warm1 = cacheWarm("warm-1", "reply");
  const warm2 = cacheWarm("warm-2", "warm-1");
  const next = { ...notice("next", "x"), previousEventId: "warm-2" };
  const branch = { ...notice("branch", "x"), previousEventId: "warm-1" };
  const events = [reply, warm1, warm2, next, branch];
  const result = committedTranscript({ snapshot, events });
  assert.deepEqual(
    result.entries.map((entry) => entry.id),
    ["reply", "next", "branch"],
  );
  assert.deepEqual(
    result.treeNodes.map((node) => [
      node.entry.id,
      node.entry.parentEntryId,
      node.childEntryIds,
    ]),
    [
      ["reply", undefined, ["next", "branch"]],
      ["next", "reply", []],
      ["branch", "reply", []],
    ],
  );
  assert.equal(visibleHeadEventId([reply, warm1, warm2]), "reply");
});

test("a launch exit is a task result with its run, name and output", () => {
  const event: TransferredConversationEvent = {
    id: "launch",
    conversationId: "conversation",
    previousEventId: null,
    turnId: null,
    inputId: null,
    sequence: 1,
    createdAt,
    type: "system_event",
    llmRepresentation: "user",
    payload: {
      subtype: "task_result",
      producer: "launch_1",
      task: {
        kind: "launch",
        id: "launch_1",
        name: "web",
        command: "pnpm dev",
        exitCode: 1,
      },
      outcome: "failed",
      text: 'Launch "web" (run launch_1, command "pnpm dev") exited: failed\n[stderr]\nboom\nexit 1',
      assetIds: [],
    },
  };
  const [entry] = committedTranscript({ snapshot, events: [event] }).entries;
  assert.equal(entry.kind, "task_result");
  assert.deepEqual(entry.details, {
    type: "task_result",
    taskKind: "launch",
    taskId: "launch_1",
    taskName: "web",
    command: "pnpm dev",
    event: "failed",
    status: "failed",
    exitCode: 1,
    output: "[stderr]\nboom\nexit 1",
  });
});

test("a tool call keeps one timeline row from draft to stored record", async () => {
  const { buildConversationTimeline } =
    await import("$lib/presentation/state/timeline");
  const running = {
    ...snapshot,
    conversation: { ...snapshot.conversation, status: "running" },
  } as ConversationSnapshot;
  const draft = {
    turnId: "turn_1",
    contentIndex: 0,
    text: "",
    thinking: "",
    toolCall: { providerCallId: "toolu_1", name: "bash", partialArgsText: "" },
  };
  const message = {
    id: "evt_message",
    conversationId: "conversation",
    previousEventId: null,
    turnId: "turn_1",
    inputId: null,
    sequence: 1,
    createdAt,
    type: "assistant_message",
    llmRepresentation: "assistant",
    payload: {
      content: [
        { type: "toolCall", id: "toolu_1", name: "bash", arguments: {} },
      ],
      usage: { cost: { total: 0 } },
      stopReason: "toolUse",
    },
  } as unknown as TransferredConversationEvent;
  const record = {
    id: "tool_1",
    conversationId: "conversation",
    turnId: "turn_1",
    providerCallId: "toolu_1",
    assistantEventId: "evt_message",
    contentIndex: 0,
    origin: "model",
    toolName: "bash",
    arguments: { command: "ls" },
    state: "running",
    supervision: null,
    interaction: null,
    executionClaim: null,
    updatedAt: createdAt,
  } as unknown as ConversationSnapshot["toolCalls"][number];
  const toolKeys = (
    events: TransferredConversationEvent[],
    toolCalls: ConversationSnapshot["toolCalls"],
    liveBlocks: (typeof draft & { settled?: true })[],
  ) => {
    const view = conversationTranscript({
      snapshot: { ...running, toolCalls },
      events,
      liveBlocks,
      toolOutput: {},
    });
    return buildConversationTimeline(
      view.entries,
      view.toolCalls,
      view.activeRun,
    )
      .filter((item) => item.kind === "tool")
      .map((item) => item.key);
  };

  const streaming = toolKeys([], [], [draft]);
  assert.equal(streaming.length, 1);
  // The message is stored before its record arrives: the settled draft
  // bridges the gap under the same key.
  assert.deepEqual(
    toolKeys([message], [], [{ ...draft, settled: true }]),
    streaming,
  );
  assert.deepEqual(toolKeys([message], [record], []), streaming);
});
