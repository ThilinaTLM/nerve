import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  launchOutputPreview,
  taskResultNoticeModel,
} from "./task-result-notice";

describe("background task exit metadata", () => {
  for (const exitCode of [0, 1, 127]) {
    it(`shows exit ${exitCode} with its status tone`, () => {
      const model = taskResultNoticeModel({
        event: "completed",
        status: "completed",
        exitCode,
      });
      const tone = exitCode === 0 ? "success" : "destructive";
      assert.deepEqual(model.chips, [
        { text: `exit ${exitCode}`, ...(exitCode === 0 ? {} : { tone }) },
      ]);
      assert.equal(model.tone, tone);
      assert.equal(
        model.badge,
        exitCode === 0 ? "task_completed" : "task_exited",
      );
    });
  }

  it("does not invent a successful exit code when unknown", () => {
    const model = taskResultNoticeModel({
      event: "completed",
      status: "completed",
    });
    assert.deepEqual(model.chips, []);
  });

  it("keeps a termination signal when no code is known", () => {
    const model = taskResultNoticeModel({
      event: "cancelled",
      status: "stopped",
      signal: "SIGTERM",
    });
    assert.deepEqual(model.chips, [
      { text: "signal SIGTERM", tone: "warning" },
    ]);
  });
});

describe("launch exit notices", () => {
  const failed = {
    taskKind: "launch" as const,
    event: "failed",
    status: "failed",
    exitCode: 1,
    taskId: "launch_1",
    taskName: "web",
    command: "pnpm dev",
  };

  it("names the launch and shows its exit and command", () => {
    const model = taskResultNoticeModel(failed, { onOpenTask: () => {} });
    assert.equal(model.badge, "launch_failed");
    assert.equal(model.tone, "destructive");
    assert.equal(model.arg, "web");
    assert.deepEqual(model.chips, [
      { text: "exit 1", tone: "destructive" },
      { text: "pnpm dev", mono: true },
    ]);
    assert.equal(model.action?.label, "Open launch");
  });

  it("says when the launch has run again and drops the action once the run is gone", () => {
    const newer = taskResultNoticeModel(failed, {
      onOpenTask: () => {},
      launchRun: { removed: false, newerRunStatus: "running" },
    });
    assert.deepEqual(newer.chips?.at(-1), {
      text: "newer run running",
      tone: "info",
    });
    const removed = taskResultNoticeModel(failed, {
      onOpenTask: () => {},
      launchRun: { removed: true },
    });
    assert.equal(removed.action, undefined);
  });

  it("drops the combined log's stream markers from the preview", () => {
    assert.equal(
      launchOutputPreview("[stdout]\nready\n[stderr]\nboom\nexit 1"),
      "ready\nboom\nexit 1",
    );
  });
});
