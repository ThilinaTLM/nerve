// pnpm exec tsx crates/nerve-tools/tests/golden/user-projection.mjs
// What the TypeScript transcript previews answer. Inputs may hold `{"$lines": [template, n]}`
// and `{"$list": [template, n]}`, which both sides expand.
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const { buildUserProjection } = await import(
  join(
    here,
    "../../../../packages/tools/src/result-projection/user-projection/tool-user-projection.ts",
  )
);

/** `{i}` is the line number; the lines are joined with newlines. */
function expand(value) {
  if (Array.isArray(value)) return value.map(expand);
  if (!value || typeof value !== "object") return value;
  if (value.$lines) {
    const [template, n] = value.$lines;
    return Array.from({ length: n }, (_, i) =>
      template.replaceAll("{i}", String(i + 1)),
    ).join("\n");
  }
  if (value.$list) {
    const [template, n] = value.$list;
    return Array.from({ length: n }, (_, i) =>
      JSON.parse(JSON.stringify(template).replaceAll("{i}", String(i + 1))),
    );
  }
  return Object.fromEntries(
    Object.entries(value).map(([key, nested]) => [key, expand(nested)]),
  );
}

const lines = (template, n) => ({ $lines: [template, n] });
const list = (template, n) => ({ $list: [template, n] });
const image = {
  type: "image",
  assetId: "asset_1",
  mimeType: "image/png",
  data: "x",
};
const textBlock = (text) => ({ type: "text", text });

const cases = [];
const add = (tool, args, result) => cases.push({ tool, args, result });

add("read", { path: "/a" }, { content: "one\ntwo\n" });
add("read", { path: "/a" }, { content: lines("l{i}", 20), stdout: "s" });
add("read", {}, { content: `x\n${"é".repeat(9000)}` });
add(
  "read",
  {},
  {
    contentBlocks: [textBlock(lines("{i}", 9)), image, { type: "other", a: 1 }],
    details: { a: [1, 2, 3, 4, 5, 6, 7, 8] },
  },
);
add("read", {}, { content: "text", contentBlocks: [image, textBlock("t")] });
add("read", {}, "just a string");
add("read", {}, null);
add(
  "find",
  { pattern: "*" },
  {
    path: "src",
    entries: list({ path: "f{i}", kind: "file" }, 10),
    details: { totalEntries: 10 },
  },
);
add("find", {}, { error: "no" });
add(
  "grep",
  {},
  { matches: list({ path: "p{i}", line: 1, text: "t" }, 30), path: "." },
);
add(
  "ls",
  {},
  {
    entries: [
      { path: "b", kind: "file" },
      { path: "a", kind: "directory" },
      { path: "c", kind: "other" },
      { path: "B", kind: "file" },
      { path: "A", kind: "directory" },
      { path: "a", kind: "file" },
    ],
  },
);
add("ls", {}, { entries: list({ path: "f{i}", kind: "file" }, 20) });
for (const [command, output] of [
  [1, 3],
  [10, 3],
  [1, 30],
  [10, 30],
]) {
  add(
    "bash",
    { command: lines("echo {i}", command), timeout: 3 },
    { stdout: `o\no\no\no\no\no\no\n`, stderr: "err", exitCode: 0 },
  );
  add(
    "bash",
    { command: lines("echo {i}", command) },
    { content: lines("o{i}", output) },
  );
}
add("bash", { command: 5 }, { content: "v".repeat(20000) });
add("bash", {}, { stdout: "a\n", stderr: "b" });
add("bash", {}, { stderr: "b", stdout: "" });
add("bash", {}, { content: "\n\n\n\n\n\n\n\n\n" });
add(
  "python_exec",
  { code: lines("print({i})", 9) },
  { content: lines("{i}", 9), details: { exitCode: 0 } },
);
add("python_exec", {}, { exitCode: 1 });
add(
  "quick_script",
  { code: "1" },
  {
    content: lines("{i}", 9),
    details: {
      extra: 1,
      status: "completed",
      hostCalls: list({ name: "h{i}", ms: 1 }, 8),
      artifacts: [{ kind: "file" }],
      durationMs: 3,
      outputTruncated: false,
    },
  },
);
add("write", { path: "/a", content: lines("w{i}", 20) }, { content: "Wrote." });
add("write", { path: "/a" }, { content: "Wrote." });
add(
  "edit",
  { path: "/a", edits: list({ oldText: "a{i}", newText: "b" }, 9) },
  {
    contentBlocks: [textBlock("Edited.")],
    details: {
      diff: lines("+{i}", 20),
      appliedCount: 2,
      operationCount: 2.5,
      dryRun: false,
      operations: list({ n: "{i}" }, 9),
      other: 1,
    },
  },
);
add("edit", {}, { content: "no" });
add(
  "web_fetch",
  { url: "https://u:p@e.com" },
  {
    content: lines("p{i}", 30),
    details: { url: "https://e.com", status: 200, outputLimits: { a: 1 } },
  },
);
add("web_fetch", {}, { details: {} });
add(
  "web_fetch",
  {},
  {
    contentBlocks: [textBlock("w".repeat(9000))],
    details: {
      url: "u",
      status: 1,
      contentType: "c",
      size: 2,
      savedTo: "/s",
      converted: true,
      outputLimits: {
        artifacts: [{ kind: "x" }, { role: "primary_result" }],
      },
    },
  },
);
add(
  "async_bash",
  { action: "logs" },
  { content: JSON.stringify({ content: "a\nb", status: "running" }) },
);
add("async_bash", {}, { content: "plain\nfailure" });
add("async_bash", {}, { content: "[1,2]" });
add(
  "ask_user",
  {
    questions: list(
      {
        question: "Q{i}?",
        options: list({ label: "o{i}", description: "d".repeat(100) }, 8),
      },
      12,
    ),
  },
  {
    content: JSON.stringify({
      response: Array.from({ length: 40 }, (_, i) => `answer ${i}`).join("\n"),
      answers: Array.from({ length: 30 }, (_, i) => `a${i}`),
    }),
  },
);
add(
  "subagent_prompt",
  {
    context: lines("ctx {i}", 10),
    assignments: [
      ...Array.from({ length: 10 }, (_, i) => ({
        prompt: "p".repeat(3000),
        profile: "explore",
        name: `agent ${i}`,
        extra: 1,
      })),
      { prompt: "no name" },
    ],
    wait: true,
  },
  { content: lines("r{i}", 9), details: { runs: list({ id: "{i}" }, 10) } },
);
add("subagent_prompt", {}, { content: "ok" });
add("subagent_status", { name: "x" }, { content: lines("s{i}", 9) });
add("subagent_stop", {}, { content: "stopped", details: { a: 1 } });
add(
  "plan_present",
  { path: "/p.md" },
  {
    content: "waiting",
    details: { review: { id: "r", content: lines("# {i}", 12) }, x: 1 },
  },
);
add("plan_present", {}, { review: { status: "approved" } });
add("plan_present", {}, {});
const extensionResult = (sections, content) => ({
  content,
  details: {
    extension: "websearch",
    tool: "web_search",
    sections,
    artifacts: [{ kind: "file", id: "a" }],
    more: true,
  },
});
add(
  "web_search",
  { query: "rust" },
  extensionResult(
    [
      {
        value: list(
          { title: "T{i}", url: "https://e/{i}", s: "s".repeat(400) },
          25,
        ),
        label: "Results",
        type: "links",
        id: "results",
      },
    ],
    lines("c{i}", 9),
  ),
);
add(
  "tickets",
  {},
  extensionResult([{ id: "t", type: "text", value: lines("{i}", 9) }]),
);
add(
  "tickets",
  {},
  extensionResult([{ id: "Bad", type: "text", value: "" }], "not a preview"),
);
add(
  "unknown",
  {
    a: lines("{i}", 9),
    token: "t",
    b: { c: { d: { e: { f: { g: 1 } } } } },
    d: list(1, 9),
    e: 1,
    f: null,
    g: true,
  },
  {
    api_key: "k",
    "x-authorization": "k",
    url: "https://user:pw@host/x",
    keyboard: "kept",
    nested: list({ password: "p", v: list("{i}", 9) }, 3),
  },
);
add("unknown", { 2: "b", z: 1, 1: "a", "01": 2 }, [image, "x".repeat(9000)]);
add(
  "unknown",
  { l: list("é😀".repeat(2000), 3) },
  {
    contentBlocks: [image],
    a: "é😀".repeat(2000),
    b: "é😀".repeat(2000),
  },
);
add("unknown", {}, lines("{i}", 9));

const projections = cases.map((input) => {
  const expanded = expand(input);
  const projection = buildUserProjection(
    expanded.tool,
    expanded.args,
    expanded.result,
  );
  return { input, projection };
});
writeFileSync(
  join(here, "user-projection.json"),
  `${JSON.stringify(projections)}\n`,
);
console.log(projections.length);
