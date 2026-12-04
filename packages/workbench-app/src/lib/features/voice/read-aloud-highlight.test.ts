import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { locateText } from "./read-aloud-highlight";

describe("locateText", () => {
  it("finds a sentence across text nodes, ignoring whitespace differences", () => {
    const texts = ["Run ", "ls -la", " to list\n files. It is ", "quick", "."];
    const at = locateText(texts, "Run ls -la to list files.");
    assert.deepEqual(at, {
      startIndex: 0,
      startOffset: 0,
      endIndex: 2,
      endOffset: 16,
    });
    assert.deepEqual(locateText(texts, "It is quick."), {
      startIndex: 2,
      startOffset: 17,
      endIndex: 4,
      endOffset: 1,
    });
  });

  it("returns nothing when the sentence is not there", () => {
    assert.equal(locateText(["Hello world."], "Goodbye."), undefined);
    assert.equal(locateText(["Hello"], "  "), undefined);
  });
});
