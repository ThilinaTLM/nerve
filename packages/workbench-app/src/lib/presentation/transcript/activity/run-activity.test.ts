import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  activityTail,
  deriveRunActivity,
  LONG_WAIT_MS,
  runActivitySignature,
  stabilizeRunActivity,
  type PendingWorkItem,
  type RunActivityInput,
  WAITING_SPINNER_RATE,
} from "./run-activity";

const NOW = Date.parse("2026-01-01T00:10:00.000Z");
const pending: PendingWorkItem[] = [
  { kind: "agent", id: "c1", label: "auth-research" },
  { kind: "command", id: "b1", label: "pnpm test" },
];

function input(overrides: Partial<RunActivityInput> = {}): RunActivityInput {
  return {
    sending: false,
    stopping: false,
    nowMs: NOW,
    runSeenAtMs: NOW,
    lastChangeAtMs: NOW,
    ...overrides,
  };
}

describe("stop while waiting on background work", () => {
  it("shows stopping while the request is in flight, then the stopped cue", () => {
    const stopping = deriveRunActivity(input({ pending, stopping: true }));
    assert.equal(stopping.label, "Stopping…");
    const drained = deriveRunActivity(
      input({ pending: [], stoppedSeenAtMs: NOW }),
    );
    assert.equal(drained.kind, "stopped");
    assert.equal(drained.open, true);
    const exiting = deriveRunActivity(
      input({ pending: [], stoppedSeenAtMs: NOW - 2_300 }),
    );
    assert.equal(exiting.open, false);
    assert.equal(exiting.mounted, true);
    const gone = deriveRunActivity(
      input({ pending: [], stoppedSeenAtMs: NOW - 10_000 }),
    );
    assert.equal(gone.mounted, false);
  });
});

describe("waiting activity", () => {
  it("keeps the row mounted with the slow waiting spinner when work is pending", () => {
    const view = deriveRunActivity(
      input({
        pending,
        waitingSeenAtMs: NOW - 4 * 60_000,
      }),
    );
    assert.equal(view.mounted, true);
    assert.equal(view.open, true);
    assert.equal(view.kind, "waiting");
    assert.equal(view.label, "Waiting for");
    assert.equal(view.spinnerRate, WAITING_SPINNER_RATE);
    assert.deepEqual(view.pending, pending);
    assert.equal(view.elapsedLabel, "4:00");
  });

  it("measures the wait from the end of the last run", () => {
    const view = deriveRunActivity(
      input({
        pending,
        waitingSeenAtMs: NOW,
        lastRunOutcome: {
          runId: "r1",
          outcome: "completed",
          startedAt: "2026-01-01T00:00:00.000Z",
          endedAt: "2026-01-01T00:08:00.000Z",
        } as RunActivityInput["lastRunOutcome"],
      }),
    );
    assert.equal(view.elapsedLabel, "2:00");
  });

  it("returns to the running state when a turn starts", () => {
    const view = deriveRunActivity(input({ pending, sending: true }));
    assert.notEqual(view.kind, "waiting");
    assert.equal(view.pending, undefined);
  });

  it("hides when nothing is pending", () => {
    assert.equal(deriveRunActivity(input({ pending: [] })).mounted, false);
  });
});

describe("retry response availability", () => {
  const activeRun = {
    runId: "r1",
    status: "running",
    turns: [],
    startedAt: new Date(NOW - 60_000).toISOString(),
  } as unknown as RunActivityInput["activeRun"];

  it("is offered only once the wait softens to Still thinking", () => {
    const long = deriveRunActivity(
      input({ sending: true, activeRun, lastChangeAtMs: NOW - LONG_WAIT_MS }),
    );
    assert.equal(long.label, "Still thinking…");
    assert.equal(long.retryEligible, true);
    const short = deriveRunActivity(
      input({ sending: true, activeRun, lastChangeAtMs: NOW - 5_000 }),
    );
    assert.notEqual(short.retryEligible, true);
  });

  it("is not offered while an earlier parallel call is still open", () => {
    const tool = (key: string, status: string) =>
      ({ kind: "tool", key, toolCall: { status } }) as unknown as NonNullable<
        RunActivityInput["tail"]
      >;
    const at = (...items: ReturnType<typeof tool>[]) =>
      deriveRunActivity(
        input({
          sending: true,
          activeRun,
          lastChangeAtMs: NOW - LONG_WAIT_MS,
          tail: activityTail([], items),
        }),
      );
    const running = at(tool("bash", "running"), tool("read", "completed"));
    assert.equal(running.label, undefined);
    assert.notEqual(running.retryEligible, true);
    const waiting = at(tool("ask", "waiting"), tool("bash", "running"));
    assert.equal(waiting.label, "Waiting for you");
    const settled = at(tool("bash", "completed"), tool("read", "completed"));
    assert.equal(settled.retryEligible, true);
  });

  it("a response revision changes the signature without any output", () => {
    assert.notEqual(
      runActivitySignature(activeRun, undefined, 0),
      runActivitySignature(activeRun, undefined, 1),
    );
  });

  it("resetting the wait clock keeps the elapsed timer", () => {
    const view = deriveRunActivity(
      input({ sending: true, activeRun, lastChangeAtMs: NOW }),
    );
    assert.notEqual(view.retryEligible, true);
    assert.equal(view.elapsedLabel, "1:00");
  });
});

describe("compaction activity", () => {
  it("shows manual compaction without a timer and without a run", () => {
    const view = deriveRunActivity(
      input({ compaction: "running", runSeenAtMs: NOW - 60_000 }),
    );
    assert.equal(view.mounted, true);
    assert.equal(view.label, "Compacting context…");
    assert.equal(view.elapsedLabel, undefined);
  });

  it("keeps the conversation run clock during automatic compaction", () => {
    const view = deriveRunActivity(
      input({
        sending: true,
        compaction: "running",
        activeRun: {
          status: "running",
          startedAt: "2026-01-01T00:07:00.000Z",
          turns: [],
        } as unknown as RunActivityInput["activeRun"],
      }),
    );
    assert.equal(view.label, "Compacting context…");
    assert.equal(view.elapsedLabel, "3:00");
  });

  it("states a pending stop honestly", () => {
    const view = deriveRunActivity(input({ compaction: "stopping" }));
    assert.equal(view.label, "Stopping compaction…");
  });
});

describe("continue after an unfinished run", () => {
  const outcome = (
    kind: NonNullable<RunActivityInput["lastRunOutcome"]>["outcome"],
  ) => ({
    runId: "r1",
    outcome: kind,
    startedAt: "2026-01-01T00:00:00.000Z",
    endedAt: "2026-01-01T00:00:42.000Z",
  });

  it("keeps Continue open however long ago the run stopped, failed or was interrupted", () => {
    const cases = [
      ["stopped", "stopped", "Stopped after 0:42"],
      ["failed", "failed", "Failed after 0:42"],
      ["interrupted", "failed", "Interrupted"],
    ] as const;
    for (const [ended, kind, label] of cases) {
      const view = deriveRunActivity(
        input({ lastRunOutcome: outcome(ended), outcomeSeenAtMs: undefined }),
      );
      assert.deepEqual(
        [view.mounted, view.open, view.kind, view.label, view.continuable],
        [true, true, kind, label, true],
      );
    }
  });

  it("offers nothing after a completed run, and yields to pending work and new runs", () => {
    assert.equal(
      deriveRunActivity(input({ lastRunOutcome: outcome("completed") }))
        .continuable,
      undefined,
    );
    const stopped = { lastRunOutcome: outcome("stopped") };
    assert.equal(
      deriveRunActivity(input({ ...stopped, pending })).kind,
      "waiting",
    );
    assert.equal(
      deriveRunActivity(input({ ...stopped, sending: true })).continuable,
      undefined,
    );
  });

  it("stays open while the continued run is still inside its show delay", () => {
    const ended = deriveRunActivity(
      input({ lastRunOutcome: outcome("stopped") }),
    );
    const started = deriveRunActivity(input({ sending: true }));
    assert.equal(started.open, false);
    const stable = stabilizeRunActivity(
      { view: ended, activeSince: NOW },
      started,
      NOW,
    );
    assert.equal(stable.view.open, true);
  });
});
