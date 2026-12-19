import assert from "node:assert/strict";
import test from "node:test";
import { createManualTimerCore } from "@nervekit/test-kit";
import {
  ASK_USER_CONFIRM_TIMEOUT_MS,
  AskUserSendGate,
} from "./ask-user-send-gate";

function setup() {
  const clock = createManualTimerCore();
  const changes: boolean[] = [];
  const gate = new AskUserSendGate((value) => changes.push(value), clock);
  return { clock, changes, gate };
}

test("all answered sends at once, without a confirm state", () => {
  const { gate, changes } = setup();
  assert.equal(gate.press(3, 3), "send");
  assert.equal(gate.confirming, false);
  assert.deepEqual(changes, []);
});

test("single question with its option answered sends at once (fast path)", () => {
  assert.equal(setup().gate.press(1, 1), "send");
});

test("none answered never sends or arms", () => {
  const { gate, changes } = setup();
  assert.equal(gate.press(0, 3), "none");
  assert.equal(gate.confirming, false);
  assert.deepEqual(changes, []);
});

test("with unanswered questions the first press arms and the second sends", () => {
  const { gate, changes } = setup();
  assert.equal(gate.press(2, 5), "confirm");
  assert.equal(gate.confirming, true);
  assert.equal(gate.press(2, 5), "send");
  assert.equal(gate.confirming, false);
  assert.deepEqual(changes, [true, false]);
});

test("the confirm state resets on answer change or blur (reset)", () => {
  const { gate } = setup();
  gate.press(1, 2);
  gate.reset();
  assert.equal(gate.confirming, false);
  assert.equal(gate.press(1, 2), "confirm");
});

test("the confirm state resets after the timeout", async () => {
  const { gate, clock } = setup();
  gate.press(1, 2);
  await clock.advance(ASK_USER_CONFIRM_TIMEOUT_MS - 1);
  assert.equal(gate.confirming, true);
  await clock.advance(1);
  assert.equal(gate.confirming, false);
  assert.equal(gate.press(1, 2), "confirm");
  assert.equal(clock.pending(), 1);
});
