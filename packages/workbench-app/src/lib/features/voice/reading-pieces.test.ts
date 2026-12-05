import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { skipTarget, splitReading, spokenBlocks } from "./reading-pieces";
import { SPEECH_TEXT_MAX_CHARS as MAX } from "@nervekit/contracts/speech";
import { speakableReading } from "./speakable-text";

const para = (n: number, chars: number) =>
  `P${n} ${"word ".repeat(Math.ceil(chars / 5))}`.trim() + ".";

describe("speakableReading documents", () => {
  const doc =
    "---\nname: x\n---\n\n# Title\n\nHello there.\n\n## Part\n\nMore.";

  it("skips frontmatter but counts its rendered element", () => {
    const r = speakableReading(doc, { frontmatter: true });
    assert.equal(r.text, "Title.\nHello there.\nPart.\nMore.");
    assert.deepEqual(
      r.segments.map((s) => s.block),
      [1, 2, 3, 4],
    );
    assert.deepEqual(r.headings, [
      { block: 1, text: "Title" },
      { block: 3, text: "Part" },
    ]);
  });

  it("does not count empty frontmatter, which renders nothing", () => {
    const r = speakableReading("---\n---\n# T\n\nBody.", { frontmatter: true });
    assert.deepEqual(
      r.segments.map((s) => s.block),
      [0, 1],
    );
  });

  it("leaves frontmatter alone when the preview does not render it", () => {
    const r = speakableReading(doc);
    assert.equal(r.segments[0]!.block, 1);
  });
});

describe("splitReading", () => {
  const markdown = Array.from({ length: 12 }, (_, i) => para(i, 600)).join(
    "\n\n",
  );
  const reading = speakableReading(markdown);

  it("makes a small first piece, then block-aligned pieces with rebased offsets", () => {
    const pieces = splitReading(reading);
    assert.ok(pieces.length > 2);
    assert.ok(pieces[0]!.text.length <= 700);
    for (const piece of pieces.slice(1)) assert.ok(piece.text.length <= 2200);
    const blocks = pieces.map((p) => p.segments.map((s) => s.block));
    assert.deepEqual(
      blocks.flat(),
      reading.segments.map((s) => s.block),
    );
    // Pieces hold whole blocks.
    const seen = new Set<number>();
    for (const list of blocks) {
      for (const b of new Set(list)) {
        assert.ok(!seen.has(b));
        seen.add(b);
      }
    }
    for (const piece of pieces) {
      for (const s of piece.segments) {
        assert.ok(s.start >= 0 && s.end <= piece.text.length);
        assert.ok(piece.text.slice(s.start, s.end).length > 0);
      }
      assert.equal(piece.segments[0]!.start, 0);
    }
  });

  it("starts at a block", () => {
    const pieces = splitReading(reading, { startBlock: 5 });
    assert.equal(pieces[0]!.segments[0]!.block, 5);
    assert.ok(pieces[0]!.text.startsWith("P5 "));
    assert.equal(pieces.flatMap((p) => p.segments).length, 7);
    assert.deepEqual(splitReading(reading, { startBlock: 99 }), []);
  });

  it("cuts a huge block between sentences", () => {
    const big = Array.from({ length: 300 }, (_, i) => `Sentence ${i} here.`);
    const pieces = splitReading(speakableReading(big.join(" ")), {
      limits: { firstChars: 100, maxChars: 500 },
    });
    assert.ok(pieces.length > 3);
    for (const piece of pieces) {
      assert.ok(piece.text.length <= 520);
      assert.ok(piece.text.endsWith("."));
    }
  });

  it("splits plain text by lines", () => {
    const text = Array.from({ length: 10 }, (_, i) => `Line ${i}.`).join("\n");
    const pieces = splitReading(
      { text, segments: [], headings: [] },
      { limits: { firstChars: 20, maxChars: 30 } },
    );
    assert.equal(pieces.map((p) => p.text).join("\n"), text);
    assert.ok(pieces.length > 2);
  });
});

describe("skipping", () => {
  it("lists spoken blocks once each", () => {
    const r = speakableReading("A.\n\n---\n\nB. C.\n\nD.");
    assert.deepEqual(spokenBlocks(r.segments), [0, 2, 3]);
  });

  it("skips between paragraphs, starting at their heading", () => {
    // 0 intro, 1 heading A, 2 para, 3 para, 4 heading B, 5 para
    const blocks = [0, 1, 2, 3, 4, 5];
    const h = [{ block: 1 }, { block: 4 }];
    assert.equal(skipTarget(blocks, h, 0, 1, 0), 1);
    assert.equal(skipTarget(blocks, h, 1, 1, 0), 3);
    assert.equal(skipTarget(blocks, h, 2, 1, 0), 3);
    assert.equal(skipTarget(blocks, h, 3, 1, 0), 4);
    assert.equal(skipTarget(blocks, h, 5, 1, 0), undefined);
    // Previous at the start of the first paragraph under a heading leaves the unit.
    assert.equal(skipTarget(blocks, h, 2, -1, 1), 0);
    assert.equal(skipTarget(blocks, h, 5, -1, 1), 3);
    assert.equal(skipTarget(blocks, h, 4, -1, 0.5), 3);
    assert.equal(skipTarget(blocks, h, 3, -1, 1), 1);
    // Past 2s it restarts the current block.
    assert.equal(skipTarget(blocks, h, 5, -1, 5), 5);
    assert.equal(skipTarget(blocks, h, 0, -1, 0), 0);
  });

  it("skips unspoken blocks and handles trailing headings", () => {
    assert.equal(skipTarget([0, 2, 3], [], 0, 1, 0), 2);
    assert.equal(skipTarget([0, 2, 5], [{ block: 5 }], 2, 1, 0), undefined);
    assert.equal(skipTarget([0, 2, 5], [{ block: 5 }], 5, -1, 0), 2);
    assert.equal(skipTarget([], [], 0, 1, 0), undefined);
  });
});

describe("splitReading oversized blocks", () => {
  it("cuts a block over the request limit without losing text or splitting a surrogate pair", () => {
    const text = `${"😀".repeat(MAX + 10)}`;
    const pieces = splitReading({
      text,
      segments: [
        { kind: "prose", block: 0, start: 0, end: text.length, sentence: "" },
      ],
      headings: [],
    });
    assert.ok(pieces.length > 1);
    assert.equal(pieces.map((p) => p.text).join(""), text);
    for (const piece of pieces) {
      assert.ok(piece.text.length <= MAX);
      assert.doesNotMatch(piece.text, /[\ud800-\udbff]$/);
      assert.equal(piece.segments[0]!.end, piece.text.length);
    }
  });

  it("prefers a sentence boundary", () => {
    const sentence = `${"a".repeat(MAX / 2 - 10)}. `;
    const text = sentence.repeat(3);
    const pieces = splitReading({ text, segments: [], headings: [] });
    assert.equal(pieces.map((p) => p.text).join(""), text);
    for (const piece of pieces) assert.match(piece.text, /\. $/);
  });
});
