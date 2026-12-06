import assert from "node:assert/strict";
import { test } from "node:test";
import type { Activity } from "@nervekit/contracts/activity";
import type { PackState } from "@nervekit/contracts/packs";
import { ActivityService } from "../activity/activity.service.js";
import { PackActivityProducer } from "./pack-activity-producer.js";

function pack(patch: Partial<PackState>): PackState {
  return {
    id: "kokoro",
    kind: "speech-model",
    title: "Kokoro",
    description: "d",
    license: "Apache-2.0",
    source: "example.test",
    version: "1.0",
    requires: ["rt"],
    status: "downloading",
    downloadBytes: 100_000_000,
    totalDownloadBytes: 130_000_000,
    ...patch,
  };
}

function setup() {
  const published: Activity[] = [];
  const activities = new ActivityService((activity) =>
    published.push(activity),
  );
  const calls: string[] = [];
  const producer: PackActivityProducer = new PackActivityProducer(activities, {
    install: (id) => {
      calls.push(`install:${id}`);
      producer.report(pack({ receivedBytes: 0 }));
    },
    cancel: (id) => void calls.push(`cancel:${id}`),
  });
  const latest = () => activities.list().at(-1)!;
  return { activities, producer, calls, latest };
}

void test("a model download shows progress, then succeeds", () => {
  const ctx = setup();
  ctx.producer.report(pack({ receivedBytes: 40_000_000 }));
  const running = ctx.latest();
  assert.equal(running.title, "Download Kokoro");
  assert.equal(running.status, "running");
  assert.equal(running.settingsPage, "read-aloud");
  assert.equal(running.message, "40 MB of 130 MB");
  assert.deepEqual(running.progress, {
    completed: 40_000_000,
    total: 130_000_000,
  });
  assert.equal(running.actions.cancel, true);

  ctx.producer.report(pack({ status: "installed" }));
  assert.equal(ctx.latest().status, "succeeded");
});

void test("a transcription model links to the Dictation page", () => {
  const ctx = setup();
  ctx.producer.report(pack({ kind: "transcription-model" }));
  assert.equal(ctx.latest().settingsPage, "dictation");
});

void test("cancel asks the pack service; a cancelled download ends cancelled", async () => {
  const ctx = setup();
  ctx.producer.report(pack({ receivedBytes: 1 }));
  await ctx.activities.cancel(ctx.latest().id);
  assert.deepEqual(ctx.calls, ["cancel:kokoro"]);
  ctx.producer.report(pack({ status: "not_installed" }));
  assert.equal(ctx.latest().status, "cancelled");
});

void test("a failed download can be retried from the inbox", async () => {
  const ctx = setup();
  ctx.producer.report(pack({ receivedBytes: 1 }));
  const failedId = ctx.latest().id;
  ctx.producer.report(pack({ status: "failed", error: "fetch failed" }));
  const failed = ctx.latest();
  assert.equal(failed.status, "failed");
  assert.equal(failed.error?.message, "fetch failed");
  assert.equal(failed.actions.retry, true);

  const result = await ctx.activities.retry(failedId);
  assert.equal(result.accepted, true);
  assert.deepEqual(ctx.calls, ["install:kokoro"]);
  assert.equal(
    ctx.activities.list().filter((a) => a.status === "running").length,
    1,
  );
});

void test("runtime packs stay out of the inbox", () => {
  const ctx = setup();
  ctx.producer.report(pack({ id: "rt", kind: "runtime" }));
  assert.equal(ctx.activities.list().length, 0);
});
