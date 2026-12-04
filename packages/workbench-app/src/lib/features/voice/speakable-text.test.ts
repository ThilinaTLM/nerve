import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { identifierWords, speakableCode } from "./speakable-code";
import {
  speakableReading,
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

  it("reads inline code identifiers as words", () => {
    assert.equal(
      speakableText(
        "Call `transcriptMenuModel` with `snake_case` and `getURL`.",
      ),
      "Call transcript menu model with snake case and get URL.",
    );
    assert.equal(
      speakableText("Use `my-flag` and `--slot`."),
      "Use my flag and slot.",
    );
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
    assert.equal(identifierWords("URLParser"), "URL parser");
    assert.equal(identifierWords("PascalCase"), "pascal case");
    assert.equal(identifierWords("kebab-case-name"), "kebab case name");
    assert.equal(identifierWords("userIDs"), "user I Ds");
    assert.equal(identifierWords("README"), "readme");
  });
});

describe("inline code", () => {
  it("reads identifiers and calls as words, dropping the parentheses", () => {
    assert.equal(speakableCode("track_gauge_mm()"), "track gauge mm");
    assert.equal(
      speakableCode("track_gauge_mm(standard=True)"),
      "track gauge mm",
    );
    assert.equal(speakableCode("settings.speech"), "settings dot speech");
    assert.equal(speakableCode("true"), "true");
    assert.equal(speakableCode("main"), "main");
  });

  it("points at commands instead of reading them", () => {
    assert.equal(speakableText("Run `ls -la`."), "Run the command shown.");
    assert.equal(speakableCode("git status"), "the command shown");
    assert.equal(speakableCode("$ make build"), "the command shown");
    assert.equal(speakableCode("deploy --dry-run"), "the command shown");
  });

  it("says another command for later commands in the same sentence", () => {
    assert.equal(
      speakableText("Run `pnpm install`, then `pnpm dev --slot 2`. Or `ls`"),
      "Run the command shown, then another command shown. Or ls.",
    );
    assert.equal(
      speakableText("Run `git pull`. Then run `git push`."),
      "Run the command shown. Then run the command shown.",
    );
  });

  it("points at other code once per sentence", () => {
    assert.equal(
      speakableText("Set `a = 1` and `b = 2` first."),
      "Set the code shown first.",
    );
    assert.equal(
      speakableText("Compare `x > y` with `{ a: 1 }`."),
      "Compare the code shown with the code shown.",
    );
    assert.equal(
      speakableText(`See \`${"x".repeat(41)}\``),
      "See the code shown.",
    );
  });
});

describe("quoted output and code lists", () => {
  it("reads short messages in code as their words", () => {
    assert.equal(
      speakableText("Scripts print `ok, no output` in a `Failed:` footer."),
      "Scripts print ok, no output in a Failed footer.",
    );
    assert.equal(speakableText("`return …` works."), "return works.");
    assert.equal(speakableCode(`""`), "an empty string");
    assert.equal(speakableCode("git status"), "the command shown");
  });

  it("points at a run of code spans once", () => {
    assert.equal(
      speakableText("Repros: `(4) / 2` · `if (a) {}` · `f(){}`."),
      "Repros: the code shown.",
    );
    assert.equal(
      speakableText("Run `pnpm i`, `pnpm build` and `pnpm test`."),
      "Run the commands shown.",
    );
  });

  it("drops brackets holding only code and articles before a pointer", () => {
    assert.equal(
      speakableText("It shows 100 (`[+100 more]`) and a `x[0]` note."),
      "It shows 100 and the code shown note.",
    );
    assert.equal(
      speakableText("`x > 1` always works."),
      "The code shown always works.",
    );
  });

  it("names directories as folders", () => {
    assert.equal(
      speakableText("Open `/home/me/Projects/quick-script-eval/` now."),
      "Open quick script eval folder now.",
    );
    assert.equal(speakableText("The `src/` folder."), "The src folder.");
  });
});

describe("tags, acronyms and identifiers in prose", () => {
  it("drops short tags except where they are defined", () => {
    assert.deepEqual(
      lines("**[V]** = verified\n\nBUG [V]: it fails. Fine [J]."),
      ["[V] means verified.", "BUG: it fails. Fine."],
    );
  });

  it("says acronyms the pronunciation step would spell as words", () => {
    assert.equal(
      speakableText(
        "Parse JSON and YAML, not NaN; keep SQL. Use `JSON.parse`.",
      ),
      "Parse Jason and yam l, not nan; keep SQL. Use Jason dot parse.",
    );
  });

  it("splits camelCase and snake_case words in prose", () => {
    assert.equal(
      speakableText("Show a diff on dryRun with quick_script, not iPhone."),
      "Show a diff on dry run with quick script, not iPhone.",
    );
  });
});

describe("symbols in context", () => {
  it("reads = as equals for values and means for definitions", () => {
    assert.equal(
      speakableText("x = 5 and a == b; [V] = verified; n=3"),
      "x equals 5 and a equals b; [V] means verified; n equals 3.",
    );
  });

  it("reads a colon as a pause, a port or a ratio", () => {
    assert.equal(
      speakableText("Note: open localhost:4317 at 10:30 in 16:9"),
      "Note: open localhost port 4317 at 10:30 in 16 to 9.",
    );
  });

  it("says approximations, sums, sections, numbers and dates in words", () => {
    assert.equal(
      speakableText("About ~10 K, ±10%, 39 + 159, §7, PR #664, 2026-11-28"),
      "About about 10 thousand, plus or minus 10 percent, 39 plus 159, section 7, PR number 664, November 28, 2026.",
    );
    assert.equal(
      speakableText("It is 15.9 K chars vs 4K video, e.g. 256 KiB."),
      "It is 15.9 thousand characters versus 4K video, for example 256 kibibytes.",
    );
  });
});

describe("code blocks", () => {
  const fence = (lang: string, lines: number) =>
    speakableText(
      `\`\`\`${lang}\n${Array.from({ length: lines }, (_, i) => `x${i}`).join("\n")}\n\`\`\``,
    );

  it("announces shell blocks as commands to run", () => {
    assert.equal(fence("bash", 1), "There's a command to run on screen.");
    assert.equal(fence("console", 3), "There are commands to run on screen.");
    assert.equal(
      fence("powershell", 2),
      "There are commands to run on screen.",
    );
  });

  it("announces diffs, data snippets and diagrams", () => {
    assert.equal(fence("diff", 4), "There's a code change on screen.");
    assert.equal(fence("json", 4), "There's a Jason snippet on screen.");
    assert.equal(fence("yml", 2), "There's a yam l snippet on screen.");
    assert.equal(fence("ini", 2), "There's an INI snippet on screen.");
    assert.equal(fence("env", 2), "There's an env snippet on screen.");
    assert.equal(fence("mermaid", 2), "There's a diagram on screen.");
    assert.equal(fence("d2", 2), "There's a diagram on screen.");
  });

  it("announces program code by language and length", () => {
    assert.equal(
      fence("ts", 10),
      "There's a short TypeScript example on screen.",
    );
    assert.equal(fence("ts", 11), "There's a TypeScript example on screen.");
    assert.equal(fence("elixir", 2), "There's a code example on screen.");
    assert.equal(fence("", 2), "There's a code example on screen.");
  });
});

describe("tables", () => {
  const table = (rows: string[][]) =>
    speakableText(
      [rows[0]!, rows[0]!.map(() => "---"), ...rows.slice(1)]
        .map((row) => `| ${row.join(" | ")} |`)
        .join("\n"),
    );

  it("explains a two-column table, then walks its rows", () => {
    assert.equal(
      table([
        ["Type", "Power"],
        ["Steam", "Coal"],
        ["Electric", "Overhead wire"],
      ]),
      "The table lists power for each type. Steam: coal. Electric: overhead wire.",
    );
  });

  it("names each value in wider tables and keeps proper case", () => {
    assert.equal(
      table([
        ["Model", "Size", "License", "URL"],
        ["Kokoro", "103 MB", "Apache 2.0", ""],
        ["Piper", "", "MIT", "GitHub"],
      ]),
      "The table lists size, license and URL for each model. Kokoro: size 103 megabytes, license Apache 2.0. Piper: license MIT, URL GitHub.",
    );
  });

  it("labels rows by number when the first column only counts", () => {
    assert.equal(
      table([
        ["#", "Step", "Owner"],
        ["1", "Build", "CI"],
        ["2", "Ship", "New York team"],
      ]),
      "The table lists step and owner for each row. Row 1: step build, owner CI. Row 2: step ship, owner New York team.",
    );
  });

  it("names empty headers by column number", () => {
    assert.equal(
      table([
        ["Name", ""],
        ["a", "b"],
      ]),
      "The table lists column 2 for each name. a: b.",
    );
  });

  it("reads headers as plain names", () => {
    assert.equal(
      table([
        ["#", "Task", "Script (first attempt)", "Result [V]", "Worked?"],
        ...Array.from({ length: 7 }, () => ["1", "a", "b", "c", "d"]),
      ]),
      "There's a table on screen with 7 rows, comparing task, script, result and worked.",
    );
  });

  it("describes tables too large or rich to walk through", () => {
    const rows = Array.from({ length: 7 }, (_, i) => [`n${i}`, `${i}`, "MIT"]);
    assert.equal(
      table([["Name", "Size", "License"], ...rows]),
      "There's a table on screen with 7 rows, comparing name, size and license.",
    );
    assert.equal(
      table([
        ["a", "b", "c", "d", "e"],
        ["1", "2", "3", "4", "5"],
      ]),
      "There's a table on screen with 1 row, comparing a, b, c, d and more.",
    );
    assert.equal(
      table([["Only"], ["one"]]),
      "There's a table on screen with 1 row, comparing only.",
    );
    assert.equal(
      table([
        ["", ""],
        ["x", "y"],
      ]),
      "There's a table on screen with 1 row.",
    );
    const long = "word ".repeat(12).trim();
    assert.equal(
      table([
        ["a", "b"],
        [long, "x"],
      ]),
      "There's a table on screen with 1 row, comparing a and b.",
    );
  });
});

describe("units", () => {
  it("says units in full after a number", () => {
    assert.equal(
      speakableText(
        "300 km/h, 60 mph, 5ms, 2 GB, 50%, 20°C and 70 °F. Some ms and %.",
      ),
      "300 kilometres per hour, 60 miles per hour, 5 milliseconds, 2 gigabytes, 50 percent, 20 degrees Celsius and 70 degrees Fahrenheit. Some ms and %.",
    );
  });
});

describe("end to end", () => {
  it("speaks a mixed reply the way a person would explain it", () => {
    const markdown = [
      "## Trains",
      "",
      "- Steam locomotives burned coal or wood to boil water.",
      "- Electric trains draw power from overhead wires or third rails.",
      "- High-speed trains can exceed 300 km/h on dedicated tracks.",
      "",
      "To list a directory's contents with details, run `ls -la`.",
      "",
      "```python",
      "def track_gauge_mm(standard=True):",
      "    return 1435 if standard else 1000",
      "",
      "print(track_gauge_mm())",
      "```",
      "",
      "| Type | Power |",
      "|---|---|",
      "| Steam | Coal |",
      "| Electric | Overhead wire |",
    ].join("\n");
    assert.equal(
      speakableText(markdown),
      [
        "Trains.",
        "Steam locomotives burned coal or wood to boil water.",
        "Electric trains draw power from overhead wires or third rails.",
        "High-speed trains can exceed 300 kilometres per hour on dedicated tracks.",
        "To list a directory's contents with details, run the command shown.",
        "There's a short Python example on screen.",
        "The table lists power for each type. Steam: coal. Electric: overhead wire.",
      ].join("\n"),
    );
  });
});

describe("speakableReading", () => {
  it("maps each spoken sentence back to its rendered block and source sentence", () => {
    const markdown = [
      "## Trains",
      "",
      "- Steam locomotives burned coal or wood to boil water.",
      "- High-speed trains can exceed 300 km/h on dedicated tracks.",
      "",
      "Run `ls -la` to list files. It is **quick**. Then stop.",
      "",
      "<!-- hidden -->",
      "",
      "```python",
      "print(1)",
      "```",
      "",
      "| Type | Power |",
      "|---|---|",
      "| Steam | Coal |",
    ].join("\n");
    const { text, segments } = speakableReading(markdown);
    assert.equal(text, speakableText(markdown));
    const view = segments.map((segment) => ({
      spoken: text.slice(segment.start, segment.end),
      block: segment.block,
      kind: segment.kind,
      sentence: segment.sentence,
    }));
    assert.deepEqual(view, [
      { spoken: "Trains.", block: 0, kind: "prose", sentence: "Trains" },
      {
        spoken: "Steam locomotives burned coal or wood to boil water.",
        block: 1,
        kind: "prose",
        sentence: "Steam locomotives burned coal or wood to boil water.",
      },
      {
        spoken:
          "High-speed trains can exceed 300 kilometres per hour on dedicated tracks.",
        block: 1,
        kind: "prose",
        sentence: "High-speed trains can exceed 300 km/h on dedicated tracks.",
      },
      {
        spoken: "Run the command shown to list files.",
        block: 2,
        kind: "prose",
        sentence: "Run ls -la to list files.",
      },
      {
        spoken: "It is quick.",
        block: 2,
        kind: "prose",
        sentence: "It is quick.",
      },
      { spoken: "Then stop.", block: 2, kind: "prose", sentence: "Then stop." },
      {
        spoken: "There's a short Python example on screen.",
        block: 3,
        kind: "code",
        sentence: undefined,
      },
      {
        spoken: "The table lists power for each type. Steam: coal.",
        block: 4,
        kind: "table",
        sentence: undefined,
      },
    ]);
  });

  it("falls back to position when speech has a different sentence count", () => {
    const { text, segments } = speakableReading(
      "Visit https://example.com/a.b now. Then relax.",
    );
    assert.equal(segments.length, 2);
    assert.deepEqual(
      segments.map((segment) => segment.sentence),
      ["Visit https://example.com/a.b now.", "Then relax."],
    );
    assert.equal(
      text.slice(segments[1]!.start, segments[1]!.end),
      "Then relax.",
    );
  });
});
