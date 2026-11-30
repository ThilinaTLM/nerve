import assert from "node:assert/strict";
import { it } from "node:test";
import type { AccessAuditEvent } from "@nervekit/contracts/access";
import {
  activityPage,
  activityRequestLimit,
  MAX_ACTIVITY_EVENTS,
} from "./access-activity";

const events = (count: number): AccessAuditEvent[] =>
  Array.from({ length: count }, (_, at) => ({ at, type: "login" }));

it("offers Show more only while the daemon has events past the page", () => {
  assert.equal(activityRequestLimit(10), 11);
  assert.deepEqual(
    [activityPage(events(11), 10), activityPage(events(10), 10)].map((page) => [
      page.events.length,
      page.hasMore,
    ]),
    [
      [10, true],
      [10, false],
    ],
  );
});

it("stops at the daemon's per-request cap", () => {
  assert.equal(activityRequestLimit(MAX_ACTIVITY_EVENTS), MAX_ACTIVITY_EVENTS);
  assert.equal(
    activityPage(events(MAX_ACTIVITY_EVENTS), MAX_ACTIVITY_EVENTS).hasMore,
    false,
  );
});
