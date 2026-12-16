import assert from "node:assert/strict";
import { test } from "node:test";
import type { ToolCallTranscriptRecord } from "../state/tool-types";
import {
  foldToolActivity,
  ABSORB_PACING,
  liveTranscriptStart,
  LiveTranscriptFolder,
  previewToolFold,
  summarizeToolFold,
} from "./tool-fold";
import type {
  ToolFoldNode,
  TranscriptDisplayNode,
} from "./transcript-presentation";

const at = (second: number) =>
  new Date(Date.UTC(2026, 11, 8, 10, 0, second)).toISOString();

function call(
  id: string,
  overrides: Partial<ToolCallTranscriptRecord> = {},
): TranscriptDisplayNode {
  const toolCall = {
    id,
    agentId: "agent",
    conversationId: "conversation",
    projectId: "project",
    cwd: "/project",
    toolName: "read",
    status: "completed",
    revision: 1,
    attempt: 1,
    createdAt: at(0),
    updatedAt: at(1),
    startedAt: at(0),
    settledAt: at(1),
    argsPreview: { path: `src/${id}.ts` },
    ...overrides,
  } as ToolCallTranscriptRecord;
  return { kind: "tool", key: id, toolCall };
}

const user = (key: string): TranscriptDisplayNode => ({
  kind: "message",
  key,
  item: { id: key, role: "user", text: "Go" },
});
const reply = (key: string): TranscriptDisplayNode => ({
  kind: "message",
  key,
  item: { id: key, role: "assistant", text: "Done", done: true },
});
const thought = (key: string, live = false): TranscriptDisplayNode => ({
  kind: "thinking_group",
  key,
  items: [
    {
      kind: "message",
      key,
      item: {
        id: key,
        role: "assistant",
        displayKind: "thinking",
        text: "Checking",
        live,
        done: !live,
      },
    },
  ],
});

const shape = (nodes: TranscriptDisplayNode[]) =>
  nodes.map((node) =>
    node.kind === "tool_fold"
      ? `fold(${node.items.map((item) => item.key).join(",")})`
      : node.key,
  );

test("earlier turns fold the calls and reasoning between messages", () => {
  const nodes = [
    user("u1"),
    thought("t1"),
    call("c1"),
    call("c2"),
    reply("a1"),
    call("ask", { toolName: "ask_user" }),
    call("c3"),
    user("u2"),
  ];
  assert.deepEqual(shape(foldToolActivity(nodes, 0)), [
    "u1",
    "fold(t1,c1,c2)",
    "a1",
    "ask",
    "fold(c3)",
    "u2",
  ]);
});

test("the latest turn keeps its recent calls and folds older ones into a stable group", () => {
  const turn = [user("u1"), call("c1"), call("c2"), call("c3"), thought("t1")];
  assert.deepEqual(shape(foldToolActivity(turn, 3)), [
    "u1",
    "c1",
    "c2",
    "c3",
    "t1",
  ]);

  const grown = [...turn, call("c4"), call("c5")];
  const folded = foldToolActivity(grown, 3);
  assert.deepEqual(shape(folded), [
    "u1",
    "fold(c1,c2)",
    "c3",
    "t1",
    "c4",
    "c5",
  ]);
  // The group keeps its key while calls join it.
  assert.equal(folded[1]!.key, "fold:c1");
});

test("the recent window spans turns: a new prompt folds nothing", () => {
  const nodes = [
    user("u0"),
    call("old"),
    call("c0"),
    reply("r0"),
    user("u1"),
    thought("t1"),
    call("c1"),
  ];
  assert.deepEqual(shape(foldToolActivity(nodes, 3)), [
    "u0",
    "old",
    "c0",
    "r0",
    "u1",
    "t1",
    "c1",
  ]);
  assert.deepEqual(shape(foldToolActivity([...nodes, call("c2")], 3)), [
    "u0",
    "fold(old)",
    "c0",
    "r0",
    "u1",
    "t1",
    "c1",
    "c2",
  ]);
});

test("the live part starts at the user message before the recent window", () => {
  const nodes = [
    user("u0"),
    call("a"),
    user("u1"),
    call("b"),
    call("c"),
    user("u2"),
    call("d"),
  ];
  assert.equal(liveTranscriptStart(nodes), 2);
  assert.equal(liveTranscriptStart([user("u0"), reply("r0"), user("u1")]), 2);
});

test("calls already taken in stay folded when the recent window shrinks for a moment", () => {
  // c4's draft is gone and its record has not arrived yet: c1 keeps its fold.
  const nodes = [user("u1"), call("c1"), call("c2"), call("c3")];
  assert.deepEqual(shape(foldToolActivity(nodes, 3, new Set(["c1"]))), [
    "u1",
    "fold(c1)",
    "c2",
    "c3",
  ]);
});

test("calls in flight, drafts and live reasoning never fold", () => {
  const nodes = [
    user("u1"),
    call("c1"),
    call("waiting", { status: "waiting" }),
    call("c2"),
    thought("t1", true),
    reply("a1"),
    user("u2"),
  ];
  assert.deepEqual(shape(foldToolActivity(nodes, 0)), [
    "u1",
    "fold(c1)",
    "waiting",
    "fold(c2)",
    "t1",
    "a1",
    "u2",
  ]);
});

test("a fold summarizes its calls, failures and wall time", () => {
  const [fold] = foldToolActivity(
    [
      call("c1", { startedAt: at(2), settledAt: at(4) }),
      call("c2", {
        toolName: "bash",
        argsPreview: { command: "pnpm test\n--watch" },
        resultPreview: { exitCode: 1, content: "fail" },
        startedAt: at(5),
        settledAt: at(12),
      }),
      call("c3", { toolName: "grep", argsPreview: { pattern: "x" } }),
    ],
    0,
  ) as [ToolFoldNode];
  assert.deepEqual(summarizeToolFold(fold), {
    tools: 3,
    failures: 1,
    durationMs: 12_000,
  });
  const preview = previewToolFold(fold);
  assert.deepEqual(preview.commands, ["pnpm test"]);
  assert.deepEqual(preview.others, ["1 read", "1 search"]);
});

test("the live part takes members in one at a time, oldest first, once admitted", () => {
  const folder = new LiveTranscriptFolder();
  const start = [user("u1"), call("c1")];
  assert.deepEqual(shape(folder.fold(start, "t", true, 0).nodes), ["u1", "c1"]);

  // A watched pane gets new rows a frame at a time.
  const later = [...start, thought("t2"), call("c2"), call("c3"), call("c4")];
  for (let shown = start.length + 1; shown < later.length; shown += 1) {
    folder.fold(later.slice(0, shown), "t", true, 0);
  }
  let turn = folder.fold(later, "t", true, 0);
  assert.equal(turn.next, "c1");
  assert.deepEqual(shape(turn.nodes), ["u1", "c1", "t2", "c2", "c3", "c4"]);

  folder.admit("c1", 0);
  turn = folder.fold(later, "t", true, 0);
  assert.deepEqual(shape(turn.nodes), [
    "u1",
    "fold(c1)",
    "t2",
    "c2",
    "c3",
    "c4",
  ]);
  folder.admit(turn.next!, 0);
  turn = folder.fold(later, "t", true, 0);
  assert.deepEqual(shape(turn.nodes), ["u1", "fold(c1,t2)", "c2", "c3", "c4"]);
  assert.equal(turn.next, undefined);
});

test("a conversation first seen mid-run folds at once", () => {
  const folder = new LiveTranscriptFolder();
  const nodes = [user("u1"), call("c1"), call("c2"), call("c3"), call("c4")];
  const turn = folder.fold(nodes, "t", true, 0);
  assert.deepEqual(shape(turn.nodes), ["u1", "fold(c1)", "c2", "c3", "c4"]);
  assert.equal(turn.next, undefined);
});

/** Shows `count` calls one at a time, `gapMs` apart; returns the folder. */
function arrive(count: number, gapMs: number) {
  const folder = new LiveTranscriptFolder();
  const nodes: TranscriptDisplayNode[] = [user("u1")];
  folder.fold(nodes, "t", true, 0);
  for (let index = 1; index <= count; index += 1) {
    nodes.push(call(`c${index}`));
    folder.fold(nodes, "t", true, index * gapMs);
  }
  return { folder, nodes, now: count * gapMs };
}

test("a card stays readable before it folds, and slow calls fold at their own pace", () => {
  const { minDwellMs, maxGapMs } = ABSORB_PACING;
  // Calls 0.3s apart: c1 is due at once but showed only 1.2s ago.
  const fast = arrive(4, 300);
  const fastTurn = fast.folder.fold(fast.nodes, "t", true, fast.now);
  assert.equal(fastTurn.next, "c1");
  assert.equal(fastTurn.nextAt, 300 + minDwellMs);

  // Calls 5s apart: each card has long been readable, folds right away,
  // and the next one waits the (capped) arrival gap.
  const slow = arrive(5, 5000);
  const slowTurn = slow.folder.fold(slow.nodes, "t", true, slow.now);
  assert.equal(slowTurn.next, "c1");
  assert.ok(slowTurn.nextAt <= slow.now);
  slow.folder.admit("c1", slow.now);
  const after = slow.folder.fold(slow.nodes, "t", true, slow.now);
  assert.equal(after.nextAt, slow.now + maxGapMs);
});

test("a burst bigger than the window drains quickly while the run goes on", () => {
  const { burstGapMs } = ABSORB_PACING;
  const burst = arrive(8, 100);
  burst.folder.admit("c1", burst.now);
  const turn = burst.folder.fold(burst.nodes, "t", true, burst.now);
  assert.equal(turn.next, "c2");
  assert.equal(turn.nextAt, burst.now + burstGapMs);
});

test("a finished run drains its recent calls steadily after a moment", () => {
  const { endLingerMs, minGapMs } = ABSORB_PACING;
  const folder = new LiveTranscriptFolder();
  const nodes = [user("u1"), call("c1"), call("c2"), reply("r1")];
  folder.fold([user("u1")], "t", true, 0);
  assert.equal(folder.fold(nodes, "t", true, 0).next, undefined);
  const idle = folder.fold(nodes, "t", false, 10_000);
  assert.equal(idle.next, "c1");
  assert.equal(idle.nextAt, 10_000 + endLingerMs);
  folder.admit("c1", 11_500);
  assert.equal(
    folder.fold(nodes, "t", false, 11_500).nextAt,
    11_500 + minGapMs,
  );
  folder.admit("c2", 12_200);
  assert.deepEqual(shape(folder.fold(nodes, "t", false, 20_000).nodes), [
    "u1",
    "fold(c1,c2)",
    "r1",
  ]);
});

test("an update that catches up folds what the reader never saw at once", () => {
  // The pane showed c1 and c2, then was hidden while c3..c8 arrived and the
  // run ended; it gets all of it in one update when shown again.
  const folder = new LiveTranscriptFolder();
  const shown = [user("u1"), call("c1"), call("c2")];
  folder.fold([user("u1")], "t", true, 0);
  folder.fold(shown, "t", true, 1000);
  const missed = [
    ...shown,
    ...[3, 4, 5, 6, 7, 8].map((index) => call(`c${index}`)),
    reply("r1"),
  ];
  const back = folder.fold(missed, "t", false, 60_000);
  assert.deepEqual(shape(back.nodes), [
    "u1",
    "fold(c1,c2,c3,c4,c5,c6,c7,c8)",
    "r1",
  ]);
  assert.equal(back.next, undefined);
});

test("a finished run drains a backlog bigger than the window quickly", () => {
  const { burstGapMs } = ABSORB_PACING;
  const backlog = arrive(8, 100);
  backlog.folder.admit("c1", backlog.now);
  const turn = backlog.folder.fold(backlog.nodes, "t", false, backlog.now);
  assert.equal(turn.next, "c2");
  assert.equal(turn.nextAt, backlog.now + burstGapMs);
});
