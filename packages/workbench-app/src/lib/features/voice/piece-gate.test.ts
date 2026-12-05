import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { PieceGate } from "./piece-gate";

describe("PieceGate", () => {
  it("resolves for a piece without audio at once", async () => {
    const gate = new PieceGate(() => 0);
    await gate.untilAudible(0, new AbortController().signal);
  });

  it("waits on audio time alone, and stays put while the clock is frozen", async () => {
    let time = 0;
    const gate = new PieceGate(() => time, 5);
    gate.started(0, 1);
    let done = false;
    void gate.untilAudible(0, new AbortController().signal).then(() => {
      done = true;
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    assert.equal(done, false);
    time = 1.2;
    await new Promise((resolve) => setTimeout(resolve, 30));
    assert.equal(done, true);
  });

  it("rejects when the reading is cut off", async () => {
    const gate = new PieceGate(() => 0, 5);
    gate.started(0, 100);
    const abort = new AbortController();
    const waiting = gate.untilAudible(0, abort.signal);
    abort.abort();
    await assert.rejects(waiting);
  });
});
