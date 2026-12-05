import assert from "node:assert/strict";
import { test } from "node:test";
import { splitSentenceSpans, splitSentences } from "./sentence-splitter.js";

void test("splits sentences and merges tiny fragments", () => {
  const text =
    "This is the first sentence of the reply. Short. This is another sentence that stands alone! Is it a question?";
  assert.deepEqual(splitSentences(text), [
    "This is the first sentence of the reply.",
    "Short. This is another sentence that stands alone! Is it a question?",
  ]);
});

void test("does not split after abbreviations or initials", () => {
  const out = splitSentences(
    "Ask Dr. Smith about it, as J. Doe said earlier today. Then we are done here.",
    { minChars: 5 },
  );
  assert.deepEqual(out, [
    "Ask Dr. Smith about it, as J. Doe said earlier today.",
    "Then we are done here.",
  ]);
});

void test("newlines always end a chunk; blank input yields nothing", () => {
  assert.deepEqual(
    splitSentences(
      "A heading that is long enough\nAnother line that is long enough",
      {
        minChars: 5,
      },
    ),
    ["A heading that is long enough", "Another line that is long enough"],
  );
  assert.deepEqual(splitSentences("  \n \n"), []);
});

void test("caps long sentences at clause boundaries, then at words", () => {
  const clauses = Array.from(
    { length: 12 },
    (_, i) => `clause number ${i}`,
  ).join(", ");
  const parts = splitSentences(`${clauses}.`, { maxChars: 60 });
  assert.ok(parts.length > 2);
  for (const part of parts) assert.ok(part.length <= 60, part);
  assert.equal(
    parts.join(" ").replace(/,/g, ""),
    `${clauses.replace(/,/g, "")}.`,
  );

  const words = splitSentences("word ".repeat(100).trim(), { maxChars: 50 });
  for (const part of words) assert.ok(part.length <= 50);
  assert.equal(words.join(" "), "word ".repeat(100).trim());
});

void test("keeps a short first sentence on its own so audio starts early", () => {
  assert.deepEqual(
    splitSentences(
      "Read aloud runs locally. The server streams one sentence at a time. Ok.",
    ),
    [
      "Read aloud runs locally.",
      "The server streams one sentence at a time. Ok.",
    ],
  );
  // A line (heading, list item) is never merged with the next one, so each
  // chunk highlights one line.
  assert.deepEqual(
    splitSentences("Summary.\nThe build passed on all platforms."),
    ["Summary.", "The build passed on all platforms."],
  );
});

void test("spans point at each chunk in the original text", () => {
  const text =
    "Heading\n\nThis is the first sentence of the reply.   Short.\nThis is another sentence that stands alone! Is it a question?";
  const spans = splitSentenceSpans(text, { minChars: 5 });
  assert.deepEqual(
    spans.map((span) => span.text),
    splitSentences(text, { minChars: 5 }),
  );
  for (const span of spans) {
    // Whitespace runs collapse in the chunk, so compare without them.
    assert.equal(
      text.slice(span.start, span.end).replace(/\s+/g, " "),
      span.text,
    );
  }
  assert.equal(spans[0].start, 0);
  assert.equal(spans.at(-1)!.end, text.length);
});

void test("an unbreakable run longer than the cap is cut hard without recursing", () => {
  const token = "a".repeat(2000);
  const chunks = splitSentences(`See ${token} now.`, { maxChars: 280 });
  assert.ok(chunks.every((chunk) => chunk.length <= 280));
  assert.equal(chunks.join("").replace(/\s|See|now\./g, ""), token);
  const emoji = "😀".repeat(500);
  const cut = splitSentences(emoji, { maxChars: 281 });
  assert.equal(cut.join(""), emoji);
  assert.ok(cut.every((chunk) => !/^[\udc00-\udfff]/.test(chunk)));
});
