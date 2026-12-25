// Writes title.golden from the TypeScript reference:
// node --experimental-strip-types golden.mjs <reference checkout>
import {
  copyFileSync,
  mkdtempSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const reference = process.argv[2];
const directory = mkdtempSync(join(tmpdir(), "nerve-title-"));
const core = join(reference, "packages/conversation-core/src/conversations");
copyFileSync(
  join(reference, "packages/contracts/src/domains/core/conversation-title.ts"),
  join(directory, "contracts.ts"),
);
for (const name of [
  "conversation-title",
  "conversation-title-images",
  "conversation-title-vocabulary",
  "ai-title",
]) {
  const source = readFileSync(join(core, `${name}.ts`), "utf8")
    .replaceAll("@nervekit/contracts/core", "./contracts.ts")
    .replace(/(from "\.\/[\w-]+)\.js"/g, '$1.ts"');
  writeFileSync(join(directory, `${name}.ts`), source);
}
const { deriveConversationTitle } = await import(
  join(directory, "conversation-title.ts")
);
const ai = await import(join(directory, "ai-title.ts"));

// Every string literal of the reference tests is an input.
const literals = [];
for (const name of ["conversation-title.test.ts", "ai-title.test.ts"]) {
  const source = readFileSync(join(core, name), "utf8");
  for (const [literal] of source.matchAll(/"(?:[^"\\\n]|\\.)*"/g)) {
    literals.push(JSON.parse(literal.replace(/\\(?=['`$])/g, "")));
  }
}
const extra = [
  "Fix the login bug. Then review your own diff and finish with a short summary.",
  "How do I configure the daemon port?",
  "The integration tests are failing",
  "the docs are outdated",
  "Please can you help me to refactor `ConversationService` so it is smaller?",
  "Compare src/a/index.ts, src/b/index.ts and src/c/index.ts with docs/x/y.md:12",
  "Review https://github.com/a/b/pull/1 https://github.com/a/b/pull/2 https://github.com/a/b/pull/3 https://github.com/a/b/pull/4",
  `Implement ${"a very long description of the behaviour 👩‍👩‍👧 ".repeat(6)}`,
  "token=abc123 Bearer xyz.abc sk-abcdefghijklmnop https://u:p@host/x",
  "```js\nconst password = 1\n```\nthanks",
  `-----BEGIN RSA PRIVATE KEY-----\nabc\n${"word ".repeat(700)}`,
  "word ".repeat(700),
  "@skill:review <command>x</command> look at it ![a](b.png) now",
];
const inputs = [...new Set([...literals, ...extra])];
const sources = "Fix PR 12 in acme/api#3 and issue 4";
const answers = [
  "Fix the settings focus",
  '"Fix the settings focus"',
  "NONE",
  "Sure, here it is",
  "Title: Fix",
  "Fix #999",
  "Fix PR 12 and acme/api#3",
  "修复设置",
  "x".repeat(81),
  "two\nlines",
  "",
];
writeFileSync(
  new URL("title.golden", import.meta.url),
  `${JSON.stringify(
    {
      titles: inputs.map((input) => [input, deriveConversationTitle(input)]),
      inputs: inputs.map((input) => {
        const prepared = ai.prepareTitleInput(input);
        return [input, prepared, ai.hasMeaningfulTitleInput(prepared)];
      }),
      answers: answers.map((answer) => [
        answer,
        sources,
        ai.validateGeneratedTitle(answer, sources),
      ]),
    },
    // Rust strings cannot hold the half of a surrogate pair that a cut may leave.
    (_key, value) => (typeof value === "string" ? value.toWellFormed() : value),
    1,
  )}\n`,
);
