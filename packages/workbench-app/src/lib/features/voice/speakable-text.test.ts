import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  identifierWords,
  speakableCode,
  speakableSelection,
  speakableText,
} from "./speakable-text";

const lines = (markdown: string) => speakableText(markdown).split("\n");

describe("speakableText", () => {
  it("reads paragraphs and emphasis as plain text", () => {
    assert.equal(
      speakableText("This is **bold**, _italic_ and ~~gone~~ text"),
      "This is bold, italic and gone text.",
    );
    assert.equal(speakableText("   "), "");
  });

  it("makes headings sentences of their own", () => {
    assert.deepEqual(lines("## Next steps\nDo it now."), [
      "Next steps.",
      "Do it now.",
    ]);
    assert.deepEqual(lines("# Plan:\n\nWhat?"), ["Plan.", "What?"]);
  });

  it("reads list items one sentence each, with task states", () => {
    assert.deepEqual(lines("- one\n- two!\n  - nested"), [
      "one.",
      "two!",
      "nested.",
    ]);
    assert.deepEqual(lines("1. [x] Write tests\n2. [ ] Ship it"), [
      "Done: Write tests.",
      "To do: Ship it.",
    ]);
  });

  it("announces block quotes", () => {
    assert.deepEqual(lines("> First line\n>\n> Second"), [
      "Quote: First line.",
      "Second.",
    ]);
  });

  it("reads link text, and bare URLs as their host", () => {
    assert.equal(
      speakableText("See [the docs](https://example.com/docs)."),
      "See the docs.",
    );
    assert.equal(
      speakableText("Open https://github.com/nerve/repo now"),
      "Open a link to github.com now.",
    );
    assert.equal(
      speakableText("Or <https://www.npmjs.com/package/x>"),
      "Or a link to npmjs.com.",
    );
    assert.equal(
      speakableText("Try www.example.org."),
      "Try a link to example.org.",
    );
  });

  it("reads image alt text or skips the image", () => {
    assert.equal(
      speakableText("![A red button](a.png) Done"),
      "A red button Done.",
    );
    assert.equal(speakableText("![](a.png)"), "");
  });

  it("announces code blocks instead of reading them", () => {
    const code = Array.from({ length: 12 }, (_, i) => `const a${i} = ${i};`);
    assert.equal(
      speakableText(`\`\`\`ts\n${code.join("\n")}\n\`\`\``),
      "TypeScript code, 12 lines.",
    );
    assert.equal(speakableText("```\nls\n```"), "Code, 1 line.");
    assert.equal(speakableText("```bash\na\nb\n```"), "Shell code, 2 lines.");
    assert.equal(speakableText("```elixir\nx\n```"), "Elixir code, 1 line.");
    assert.equal(speakableText("```ts\n```"), "TypeScript code.");
    assert.equal(
      speakableText("```mermaid\nflowchart LR\n  A --> B\n```"),
      "A diagram.",
    );
  });

  it("reads small tables row by row with the first column as label", () => {
    assert.deepEqual(
      lines(
        [
          "| Model | Size | License |",
          "| --- | --- | --- |",
          "| Kokoro | 103 MB | Apache |",
          "| Piper | | MIT |",
        ].join("\n"),
      ),
      ["Kokoro: size 103 megabytes, license Apache.", "Piper: license MIT."],
    );
  });

  it("describes larger tables", () => {
    const rows = Array.from({ length: 12 }, (_, i) => `| n${i} | ${i} | MIT |`);
    assert.equal(
      speakableText(
        ["| Name | Size | License |", "|---|---|---|", ...rows].join("\n"),
      ),
      "A table with 3 columns, Name, Size and License, and 12 rows.",
    );
    // Too many columns.
    assert.equal(
      speakableText(
        "| a | b | c | d | e |\n|-|-|-|-|-|\n| 1 | 2 | 3 | 4 | 5 |",
      ),
      "A table with 5 columns, a, b, c, d and e, and 1 row.",
    );
    // Long cells.
    const long = "word ".repeat(12).trim();
    assert.equal(
      speakableText(`| a | b |\n|-|-|\n| ${long} | x |`),
      "A table with 2 columns, a and b, and 1 row.",
    );
  });

  it("reads inline code identifiers as words", () => {
    assert.equal(
      speakableText(
        "Call `transcriptMenuModel` with `snake_case` and `getURL`.",
      ),
      "Call transcript menu model with snake case and get U R L.",
    );
    assert.equal(
      speakableText("Use `my-flag` and `--slot`."),
      "Use my flag and slot.",
    );
  });

  it("reads long or symbolic inline code as code", () => {
    assert.equal(speakableText("Run `a && b || c > d` now"), "Run code now.");
    assert.equal(speakableText(`See \`${"x".repeat(41)}\``), "See code.");
    assert.equal(speakableText("Set `{ a: 1 }`."), "Set code.");
  });

  it("reads file paths as the file name", () => {
    assert.equal(
      speakableText("Edit `packages/contracts/src/settings.ts`."),
      "Edit settings dot ts.",
    );
    assert.equal(
      speakableText("Open `./voice-settings.svelte.ts`"),
      "Open voice settings dot svelte dot ts.",
    );
    assert.equal(speakableText("See `README.md`."), "See readme dot md.");
  });

  it("says common symbols in prose as words", () => {
    assert.equal(
      speakableText("A -> B => C, x >= 1, y <= 2, a != b && c"),
      "A to B to C, x at least 1, y at most 2, a not equal to b and c.",
    );
  });

  it("drops emoji, HTML and footnote marks", () => {
    assert.equal(
      speakableText(
        "Shipped 🚀🎉 it<sup>1</sup>[^n] 👍🏽\n\n[^n]: a note\n\n<div>raw</div>",
      ),
      "Shipped it1.",
    );
  });

  it("treats a horizontal rule as a pause", () => {
    assert.deepEqual(lines("One\n\n---\n\nTwo"), ["One.", "Two."]);
  });

  it("ends every sentence with punctuation", () => {
    assert.deepEqual(lines('He said "done."\n\nList:\n\n- a,'), [
      'He said "done."',
      "List.",
      "a.",
    ]);
  });
});

describe("speakableSelection", () => {
  it("prefers the selection's Markdown", () => {
    assert.equal(
      speakableSelection({ text: "x", markdown: "Use `fooBar`" }),
      "Use foo bar.",
    );
  });

  it("cleans plain text when there is no Markdown", () => {
    assert.equal(
      speakableSelection({ text: "a -> b 🎉\n\nsee https://x.dev/a" }),
      "a to b.\nsee a link to x.dev.",
    );
  });
});

describe("identifier helpers", () => {
  it("splits identifiers", () => {
    assert.equal(identifierWords("URLParser"), "U R L parser");
    assert.equal(identifierWords("PascalCase"), "pascal case");
    assert.equal(identifierWords("kebab-case-name"), "kebab case name");
    assert.equal(identifierWords("userIDs"), "user I Ds");
    assert.equal(identifierWords("README"), "readme");
  });

  it("reads dotted members and calls", () => {
    assert.equal(speakableCode("settings.speech"), "settings dot speech");
    assert.equal(speakableCode("loadModel()"), "load model");
    assert.equal(speakableCode("pnpm dev --slot 2"), "pnpm dev slot 2");
  });
});
