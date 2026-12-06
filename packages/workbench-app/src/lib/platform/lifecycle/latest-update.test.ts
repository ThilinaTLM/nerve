import assert from "node:assert/strict";
import { test } from "node:test";
import { LatestUpdate } from "./latest-update";

void test("a response applies when nothing newer happened", () => {
  const latest = new LatestUpdate();
  const current = latest.begin();
  assert.equal(current(), true);
});

void test("an event after the request started makes its response stale", () => {
  const latest = new LatestUpdate();
  const current = latest.begin();
  latest.touch();
  assert.equal(current(), false);
});

void test("of two overlapping requests only the later one applies", () => {
  const latest = new LatestUpdate();
  const first = latest.begin();
  const second = latest.begin();
  assert.equal(first(), false);
  assert.equal(second(), true);
});
