import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type {
  LaunchLogEvent,
  LaunchLogQuery,
  LaunchLogQueryResponse,
  LaunchRecord,
  LaunchStatus,
} from "@nervekit/contracts/launches";
import { createLaunchLogSource } from "./launch-log-source";

const launch: LaunchRecord = {
  id: "launch_1",
  cwd: "/workspace",
  command: "pnpm dev",
  status: "running",
  readiness: { outcome: "none" },
  stdoutPath: "/tmp/stdout",
  stderrPath: "/tmp/stderr",
  logsPath: "/tmp/logs",
  startedAt: "2026-01-01T00:00:00.000Z",
  updatedAt: "2026-01-01T00:00:00.000Z",
  visibility: "background",
};

function event(
  seq: number,
  stream: LaunchLogEvent["stream"] = "stdout",
  level: LaunchLogEvent["level"] = "info",
): LaunchLogEvent {
  return {
    seq,
    ts: "2026-01-01T00:00:01.000Z",
    stream,
    level,
    line: `line ${seq}`,
  };
}

function response(
  events: LaunchLogEvent[],
  page: Partial<LaunchLogQueryResponse> = {},
): LaunchLogQueryResponse {
  return {
    launch,
    events,
    nextCursor: events.at(-1)?.seq ?? 0,
    hasMoreBefore: false,
    hasMoreAfter: false,
    mode: "recent",
    ...page,
  };
}

function setup(reply: LaunchLogQueryResponse) {
  const queries: LaunchLogQuery[] = [];
  let status: LaunchStatus | undefined = "running";
  const watchers: Array<() => void> = [];
  const source = createLaunchLogSource("launch_1", {
    query: async (launchId, query) => {
      assert.equal(launchId, "launch_1");
      queries.push(query);
      return reply;
    },
    status: () => status,
    watch: (_, notify) => {
      watchers.push(notify);
      return () => watchers.splice(watchers.indexOf(notify), 1);
    },
  });
  return {
    source,
    queries,
    watchers,
    setStatus: (next: LaunchStatus | undefined) => (status = next),
  };
}

describe("createLaunchLogSource", () => {
  it("maps events to lines keyed by sequence", async () => {
    const { source, queries } = setup(
      response(
        [event(7), event(8, "stderr", "error"), event(9, "stdout", "warn")],
        {
          hasMoreBefore: true,
          nextCursor: 9,
        },
      ),
    );
    const page = await source.tail(500);
    assert.deepEqual(queries, [{ mode: "recent", limit: 500 }]);
    assert.deepEqual(page.lines[1], {
      key: "8",
      text: "line 8",
      ts: "2026-01-01T00:00:01.000Z",
      stream: "stderr",
      level: "error",
    });
    assert.equal(page.before, "7");
    assert.equal(page.after, "9");
  });

  it("pages with sequence cursors and reports more newer events", async () => {
    const { source, queries } = setup(
      response([event(11), event(12)], { hasMoreAfter: true, nextCursor: 12 }),
    );
    const older = await source.before("11", 2);
    assert.equal(older.before, null, "no older events");
    const newer = await source.after("10", 2);
    assert.equal(newer.more, true);
    assert.equal(newer.after, "12");
    assert.deepEqual(queries, [
      { mode: "recent", beforeSeq: 11, limit: 2 },
      { mode: "since_cursor", sinceSeq: 10, limit: 2 },
    ]);
  });

  it("is live until the run reaches a final status", () => {
    const { source, setStatus, watchers } = setup(response([]));
    assert.equal(source.live(), true);
    setStatus("stopping");
    assert.equal(source.live(), true);
    setStatus("completed");
    assert.equal(source.live(), false);
    setStatus(undefined);
    assert.equal(source.live(), false);

    const stop = source.subscribe?.(() => {});
    assert.equal(watchers.length, 1);
    stop?.();
    assert.equal(watchers.length, 0);
  });
});
