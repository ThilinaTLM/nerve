import assert from "node:assert/strict";
import test from "node:test";
import {
  dropSettledDraft,
  resetLiveTurnBlocks,
  settleLiveTurnBlocks,
} from "./live-blocks";

test("assistant reset drops drafts of that turn only", () => {
  const blocks = [
    { turnId: "a", contentIndex: 0, text: "hi" },
    { turnId: "a", contentIndex: 1, toolCall: { name: "bash" } },
    { turnId: "b", contentIndex: 0, text: "other" },
  ];
  assert.deepEqual(resetLiveTurnBlocks(blocks, "a"), [blocks[2]]);
  assert.equal(blocks.length, 3);
});

test("a stored message keeps tool drafts until their records arrive", () => {
  const blocks = [
    { turnId: "a", contentIndex: 0, text: "hi" },
    { turnId: "a", contentIndex: 1, toolCall: { name: "bash" } },
    { turnId: "a", contentIndex: 2, toolCall: { name: "read" } },
    { turnId: "b", contentIndex: 0, text: "other" },
  ];
  // The record for slot 2 is already known; slot 1's is still on its way.
  const settled = settleLiveTurnBlocks(
    blocks,
    "a",
    (block) => block.contentIndex === 2,
  );
  assert.deepEqual(settled, [{ ...blocks[1], settled: true }, blocks[3]]);

  assert.equal(dropSettledDraft(settled, "a", 2), settled);
  assert.deepEqual(dropSettledDraft(settled, "a", 1), [blocks[3]]);
});

test("a record never drops a draft whose message is still streaming", () => {
  const blocks = [{ turnId: "a", contentIndex: 0, toolCall: { name: "bash" } }];
  assert.equal(dropSettledDraft(blocks, "a", 0), blocks);
});
