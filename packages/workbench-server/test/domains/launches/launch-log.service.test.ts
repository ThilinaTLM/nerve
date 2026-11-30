import { createId } from "@nervekit/contracts";
import { removeTree } from "@nervekit/test-kit";
import type { NotifyEvent } from "@nervekit/contracts/events";
import {
  type LaunchLogEvent,
  type LaunchRecord,
} from "@nervekit/contracts/launches";
import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, describe, it } from "node:test";
import {
  createLaunchLogCursor,
  MAX_BUFFERED_LOG_LINE_CHARS,
  LaunchLogService,
} from "../../../src/domains/launches/application/launch-log.service.js";
import { WorkbenchNoticePublisher } from "../../../src/infrastructure/events/index.js";
import { PerformanceMetricsCollector } from "../../../src/infrastructure/diagnostics/performance-metrics.js";

const roots: string[] = [];

after(async () => {
  await Promise.all(roots.map((root) => removeTree(root)));
});

describe("launch log service line buffering", () => {
  it("keeps stdout and stderr buffers separate", async () => {
    const { record, service, cursor, onLog, emitted, metrics, notices } =
      await createFixture();

    await service.captureOutput(record, cursor, "stdout", "out-", onLog);
    await service.captureOutput(record, cursor, "stderr", "err-", onLog);
    await service.captureOutput(record, cursor, "stdout", "line\n", onLog);
    await service.captureOutput(record, cursor, "stderr", "line\n", onLog);

    assert.deepEqual(
      emitted.map((event) => [event.stream, event.line]),
      [
        ["stdout", "out-line"],
        ["stderr", "err-line"],
      ],
    );
    assert.ok(notices.length > 0);
    assert.ok(notices.every((notice) => notice.type === "launch.output"));
    const snapshot = metrics.snapshotAndReset();
    assert.equal(snapshot.metrics["launch.outputChunk"]?.count, 4);
    assert.equal(snapshot.metrics["launch.outputBytes"]?.count, 18);
    assert.equal(snapshot.metrics["launch.outputLine"]?.count, 2);
    assert.equal(snapshot.metrics["launch.outputCapture"]?.count, 4);
  });

  it("flush emits final non-newline fragment once", async () => {
    const { record, service, cursor, onLog } = await createFixture();

    await service.captureOutput(
      record,
      cursor,
      "stdout",
      "last line without newline",
      onLog,
    );
    assert.deepEqual(await readEvents(record.logsPath), []);

    await service.flushOutputBuffers(record, cursor, onLog);
    await service.flushOutputBuffers(record, cursor, onLog);

    const events = await readEvents(record.logsPath);
    assert.deepEqual(
      events.map((event) => event.line),
      ["last line without newline"],
    );
  });

  it("classifies log severity conservatively", async () => {
    const { record, service, cursor, onLog } = await createFixture();

    await service.captureOutput(
      record,
      cursor,
      "stdout",
      `${[
        "qa-fail:before-error",
        "client-serialized error details",
        "ERROR: synthetic failure",
        "fatal failure",
        "warning: heads up",
      ].join("\n")}\n`,
      onLog,
    );
    await service.captureOutput(
      record,
      cursor,
      "stderr",
      "warning: stderr warning\nplain stderr\n",
      onLog,
    );

    const events = await readEvents(record.logsPath);
    assert.deepEqual(
      events.map((event) => [event.stream, event.level, event.line]),
      [
        ["stdout", "info", "qa-fail:before-error"],
        ["stdout", "info", "client-serialized error details"],
        ["stdout", "error", "ERROR: synthetic failure"],
        ["stdout", "error", "fatal failure"],
        ["stdout", "warn", "warning: heads up"],
        ["stderr", "warn", "warning: stderr warning"],
        ["stderr", "error", "plain stderr"],
      ],
    );

    const errors = await service.queryLogs(record, { mode: "errors" });
    assert.deepEqual(
      errors.events.map((event) => event.line),
      ["ERROR: synthetic failure", "fatal failure", "plain stderr"],
    );
  });

  it("pages recent history backward without overlaps", async () => {
    const { record, service, cursor, onLog } = await createFixture();
    await service.captureOutput(
      record,
      cursor,
      "stdout",
      "one\ntwo\nthree\nfour\nfive\nsix\n",
      onLog,
    );

    const recent = await service.queryLogs(record, {
      mode: "recent",
      limit: 2,
    });
    assert.deepEqual(
      recent.events.map((event) => event.seq),
      [5, 6],
    );
    assert.equal(recent.hasMoreBefore, true);
    assert.equal(recent.hasMoreAfter, false);

    const older = await service.queryLogs(record, {
      mode: "recent",
      beforeSeq: recent.events[0]?.seq,
      limit: 2,
    });
    assert.deepEqual(
      older.events.map((event) => event.seq),
      [3, 4],
    );
    assert.equal(older.hasMoreBefore, true);
  });

  it("persists a Cargo-sized output burst in order", async () => {
    const { record, service, cursor, onLog, emitted } = await createFixture({
      publishOutputEvents: false,
    });
    const lines = Array.from(
      { length: 750 },
      (_, index) => `      Adding crate-${index} v1.0.0`,
    );
    const raw = Buffer.from(`${lines.join("\n")}\n`, "utf8");

    await service.captureOutput(record, cursor, "stderr", raw, onLog);

    const events = await readEvents(record.logsPath);
    assert.equal(events.length, lines.length);
    assert.deepEqual(
      events.map((event) => event.seq),
      lines.map((_, index) => index + 1),
    );
    assert.deepEqual(
      events.map((event) => event.line),
      lines,
    );
    assert.deepEqual(emitted, events);
    assert.deepEqual(events[0]?.raw, {
      start: 0,
      end: Buffer.byteLength(`${lines[0]}\n`),
      terminatorBytes: 1,
      fidelity: "captured",
    });
    assert.equal(events.at(-1)?.raw?.end, raw.byteLength);
    assert.deepEqual(await readFile(record.stderrPath), raw);
  });

  it("completes buffered lines across chunks without reordering", async () => {
    const { record, service, cursor, onLog, emitted } = await createFixture();

    await service.captureOutput(
      record,
      cursor,
      "stdout",
      "one\ntwo-par",
      onLog,
    );
    await service.captureOutput(
      record,
      cursor,
      "stdout",
      "tial\nthree\n",
      onLog,
    );

    assert.deepEqual(
      emitted.map((event) => [event.seq, event.line]),
      [
        [1, "one"],
        [2, "two-partial"],
        [3, "three"],
      ],
    );
    assert.equal(
      await readFile(record.stdoutPath, "utf8"),
      "one\ntwo-partial\nthree\n",
    );
  });

  it("indexes exact raw UTF-8 byte ranges after durable stream capture", async () => {
    const { record, service, cursor, onLog } = await createFixture();
    const raw = Buffer.from("α\r\nβ🙂\n", "utf8");

    await service.captureOutput(
      record,
      cursor,
      "stdout",
      raw.subarray(0, 7),
      onLog,
    );
    await service.captureOutput(
      record,
      cursor,
      "stdout",
      raw.subarray(7),
      onLog,
    );

    const events = await readEvents(record.logsPath);
    assert.deepEqual(
      events.map((event) => event.raw),
      [
        { start: 0, end: 4, terminatorBytes: 2, fidelity: "captured" },
        { start: 4, end: 11, terminatorBytes: 1, fidelity: "captured" },
      ],
    );
    assert.deepEqual(await readFile(record.stdoutPath), raw);
  });

  it("reopens its files after the end-of-run sync and serves queries", async () => {
    const { record, service, cursor, onLog } = await createFixture();

    await service.captureOutput(record, cursor, "stdout", "one\ntwo\n", onLog);
    await service.flushOutputBuffers(record, cursor, onLog);
    await service.captureOutput(record, cursor, "stdout", "three\n", onLog);
    await service.closeAll();

    const page = await service.queryLogs(record, { limit: 2 });
    assert.deepEqual(
      page.events.map((event) => event.line),
      ["two", "three"],
    );
    assert.equal(page.hasMoreBefore, true);
    assert.equal(page.streamArtifacts?.fidelity, "captured");
    assert.equal(await service.latestLogSeq(record.logsPath), 3);
    assert.equal(
      await readFile(record.stdoutPath, "utf8"),
      "one\ntwo\nthree\n",
    );
  });

  it("caps large newline-less buffers", async () => {
    const { record, service, cursor, onLog } = await createFixture();
    const text = "x".repeat(MAX_BUFFERED_LOG_LINE_CHARS + 1);

    await service.captureOutput(record, cursor, "stdout", text, onLog);

    const events = await readEvents(record.logsPath);
    assert.equal(events.length, 1);
    assert.equal(events[0]?.line.length, text.length);
    assert.equal(cursor.lineBuffers.stdout, "");
  });
});

async function readEvents(path: string): Promise<LaunchLogEvent[]> {
  const raw = await readFile(path, "utf8").catch(() => "");
  return raw
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line) as LaunchLogEvent);
}

async function createFixture(
  options: { publishOutputEvents?: boolean } = {},
): Promise<{
  record: LaunchRecord;
  service: LaunchLogService;
  cursor: ReturnType<typeof createLaunchLogCursor>;
  emitted: LaunchLogEvent[];
  onLog: (event: LaunchLogEvent) => Promise<void>;
  metrics: PerformanceMetricsCollector;
  notices: NotifyEvent[];
}> {
  const root = await mkdtemp(join(tmpdir(), "nerve-launch-log-"));
  roots.push(root);
  const id = createId("launch");
  const dir = join(root, "launch", id);
  await mkdir(dir, { recursive: true });
  const now = new Date().toISOString();
  const record: LaunchRecord = {
    id,
    cwd: root,
    command: "fake command",
    status: "running",
    readiness: { outcome: "none" },
    stdoutPath: join(dir, "stdout.log"),
    stderrPath: join(dir, "stderr.log"),
    logsPath: join(dir, "logs.jsonl"),
    startedAt: now,
    updatedAt: now,
  };
  const emitted: LaunchLogEvent[] = [];
  const metrics = new PerformanceMetricsCollector();
  const notices: NotifyEvent[] = [];
  const publisher = new WorkbenchNoticePublisher();
  publisher.subscribeNotify((event) => notices.push(event));
  const service = new LaunchLogService(publisher, {
    diagnostics: metrics,
    ...options,
  });
  return {
    record,
    service,
    cursor: createLaunchLogCursor(),
    emitted,
    metrics,
    notices,
    onLog: async (event) => {
      emitted.push(event);
    },
  };
}
