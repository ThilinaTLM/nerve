import assert from "node:assert/strict";
import test from "node:test";
import { compactionNoticeHeader } from "./compaction-notice";

void test("a checkpoint stored without its trigger is not labelled manual", () => {
  const completed = { id: "evt_compaction", state: "completed" } as const;
  assert.equal(compactionNoticeHeader(completed).arg, undefined);
  assert.equal(
    compactionNoticeHeader({ ...completed, reason: "manual" }).arg,
    "manual",
  );
  assert.equal(
    compactionNoticeHeader({ ...completed, reason: "threshold" }).arg,
    "auto compact",
  );
});
