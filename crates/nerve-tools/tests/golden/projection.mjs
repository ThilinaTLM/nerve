// pnpm exec tsx crates/nerve-tools/tests/golden/projection.mjs
// What the TypeScript result projection answers. Inputs may hold `{"$lines": [template, n]}`,
// which both sides expand, and long output texts are stored as a digest.
import { createHash } from "node:crypto";
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, "../../../../packages/tools/src/result-projection");
const { projectAgentResult } = await import(join(source, "projector.ts"));
const { agentResultPolicyForTool, policy, textCandidate } = await import(
  join(source, "policies/index.ts")
);
const { searchResultPolicy } = await import(join(source, "policies/search.ts"));
const { projectProcessOutputResult, projectProcessText } = await import(
  join(source, "process-output.ts")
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

export function digest(text) {
  if (text.length <= 600) return text;
  return {
    bytes: Buffer.byteLength(text),
    sha256: createHash("sha256").update(text).digest("hex"),
    head: text.slice(0, 120),
    tail: text.slice(-240),
  };
}

const lines = (template, n) => ({ $lines: [template, n] });
const list = (template, n) => ({ $list: [template, n] });
const artifact = (id, role, extra = {}) => ({
  version: 1,
  id,
  role,
  access: { kind: "agent_file", path: `/data/files/${id}.txt` },
  availability: "available",
  format: { kind: "text", mediaType: "text/plain", encoding: "utf-8" },
  size: { bytes: 12345, lines: 321 },
  label: id,
  recommendedTools: ["read", "grep"],
  ...extra,
});
const payload = artifact("asset_payload", "overflow_recovery", {
  label: "Complete tool result payload",
});
const image = { type: "image", data: "aGVsbG8=", mimeType: "image/png" };
const textBlock = (text) => ({ type: "text", text });

const cases = [];
const add = (toolName, result, extra = {}) =>
  cases.push({
    toolName,
    args: {},
    result,
    status: "completed",
    validatedArtifacts: [],
    completePayload: payload,
    ...extra,
  });

add("read", { content: "short\nfile" });
add("read", { contentBlocks: [textBlock("see"), image] });
for (const n of [100, 6000]) {
  add("read", {
    content: lines("line {i} of a file that is read in pages é", n),
    details: {
      range: {
        returnedStartLine: 11,
        returnedEndLine: n + 10,
        sourceTotalLines: 9000,
        nextOffset: n + 11,
      },
    },
  });
}
add("read", {
  contentBlocks: [
    textBlock(lines("{i} ".padEnd(40, "x"), 1500)),
    textBlock("tail\n\nLines 1-1500 of 9000. Next: {}\n\nLine 3 cut at 40"),
    image,
  ],
  details: { truncation: { nextOffset: 1501, originalLines: 4000 } },
});
add("read", {
  content: "x".repeat(60000),
  details: { range: { nextByteOffset: 60000, sourceBytes: 90000 } },
});
add("read", { content: "y".repeat(60000) });
add("edit", { contentBlocks: [textBlock("Edited /a/b.ts.")] });
add("write", {
  contentBlocks: [textBlock(lines("wrote {i}", 100))],
  details: {
    mutationSummary: { outcome: "partial", warnings: ["careful", 2] },
  },
});
add("write", {
  path: "/a",
  details: {
    mutationSummary: {
      operation: "create",
      outcome: "dry_run",
      resources: [{ kind: "file", path: "/a" }, { id: "x1" }, {}],
      nextAction: "check",
      warnings: ["w"],
    },
    bytesWritten: 12,
    operationCount: 2,
    firstChangedLine: 3,
    transitions: list({ id: "{i}", name: "step {i}", done: false }, 14),
  },
});
add("edit", { path: "/a", success: true, warnings: ["a", "b"], version: 3 });
add("edit", {});

for (const n of [3, 500]) {
  add("find", {
    path: "src",
    entries: list({ path: "dir{i}/file-{i}.ts", kind: "file" }, n),
    details: { totalEntries: n + 7 },
  });
  add("ls", { entries: list({ path: "file-{i}" }, n) });
  add("grep", {
    path: "src",
    matches: list({ path: "a/{i}.ts", line: 3, text: "const needle = {i}" }, n),
    details: { totalMatches: n * 2 },
  });
}
add(
  "grep",
  {
    matches: [
      { path: "a.ts", line: 2, text: "needle" },
      { path: "b.ts", line: 9, text: "needle two" },
    ],
    content:
      "a.ts-1- before\na.ts:2: needle\na.ts-3- after\n--\nb.ts-8- lead\nb.ts:9: needle two\n--\n\nLine 2 of a.ts cut to 500 chars. Next: read {}",
  },
  { args: { context: 1 } },
);
add("grep", {
  matches: list({ path: "p{i}", line: "{i}", text: "z".repeat(900) }, 40),
});
add("find", { entries: list({ path: "é".repeat(300) + "/{i}" }, 100) });

const processResult = (n, extra = {}) => ({
  stdout: lines("out {i}", n),
  stderr: "warn",
  exitCode: 1,
  details: { durationMs: 12345.6 },
  ...extra,
});
add("bash", processResult(3));
add("bash", processResult(2000));
add("bash", {
  content: lines("row {i} " + "w".repeat(100), 800),
  signal: "SIGKILL",
  details: { timedOut: true, processStatusIncluded: true },
});
add("bash", processResult(2000), {
  validatedArtifacts: [
    artifact("stdout", "primary_result"),
    artifact("stderr", "primary_result", { size: { bytes: 0 } }),
  ],
});
add("bash", { content: "v".repeat(30000), exitCode: 0 });
add("bash", {
  content: `${"a".repeat(3000)}\n${lines("x", 1)}`,
  exitCode: 0,
});
add("bash", { content: "q\r\n".repeat(5000) });
add("bash", { content: "" });
add("python_exec", processResult(4000), {
  validatedArtifacts: [artifact("combined", "overflow_recovery")],
});
add("bash", { unrelated: true });
add("quick_script", { content: lines("value {i}", 900) });
add("async_bash", { content: lines("log {i}", 900) });
add("async_bash", "a plain string result");

add("web_fetch", {
  content: "Hello",
  details: {
    url: "https://user:pw@example.com/a?b=1&api_key=2&x=%20y",
    status: 200,
    contentType: "text/html",
    size: 5,
    converted: true,
  },
});
add("web_fetch", { content: lines("paragraph {i}", 800), details: {} });
add(
  "web_fetch",
  { details: { url: "https://e.com", savedTo: "/x", status: null } },
  {
    validatedArtifacts: [
      artifact("fetched", "primary_result", { label: "Fetched content" }),
    ],
  },
);
add(
  "web_fetch",
  { content: lines("p {i}", 10), details: { savedTo: "/x" } },
  {
    completePayload: undefined,
    validatedArtifacts: [
      artifact("meta", "primary_result", {
        access: { kind: "metadata_only", location: "somewhere" },
      }),
      artifact("big", "supporting_data", {
        access: { kind: "managed_reference", logicalPath: "a/b" },
        label: "L".repeat(9000),
      }),
    ],
  },
);
add(
  "web_fetch",
  { content: lines("p {i}", 500) },
  { completePayload: undefined },
);

add("ask_user", { content: '{"response":"yes please"}' });
add("ask_user", { content: '{"dismissed":true}' });
add("ask_user", { content: "{not json" });
add("plan_present", {
  review: { reviewId: "r1", decision: "approved", other: 1 },
  details: { planPath: "/p.md", feedback: lines("fb {i}", 400) },
});
add("plan_present", { status: "waiting" });

add("subagent_prompt", { content: "started" });
add("subagent_status", { content: lines("report {i}", 8000) });
add("subagent_stop", { a: [1, { b: null }], exitCode: 2 });

const extension = (kind, result, extra = {}) =>
  add(kind, result, { policy: kind, ...extra });
extension("search", {
  details: {
    query: "rust",
    answer: "An answer.",
    results: list(
      { title: "T{i}", url: "https://e/{i}", snippet: "a\nb", extra: 1 },
      15,
    ),
    total: 99,
    nextPageToken: "tok",
    cursor: 4,
    olderBeforeSeq: 2,
    futureSinceSeq: 8,
  },
});
extension("search", {
  results: [1, "two", [3], null, { unknown: true }, { name: "n", done: false }],
});
extension(
  "search",
  {
    details: {
      results: list({ content: "c".repeat(3000), id: "{i}" }, 10),
      nextCursor: "abc",
    },
  },
  { validatedArtifacts: [artifact("data", "supporting_data")] },
);
extension("search", { content: "no list" });
extension("prose", { content: lines("prose {i}", 600) });
extension("prose", { rows: list({ a: "{i}", b: 1.5 }, 3) });
add("unknown_tool", { content: lines("unknown {i}", 600) });
add("unknown_tool", { contentBlocks: [{ type: "video" }], data: 1 });

const failed = (toolName, error, extra = {}) =>
  add(toolName, {}, { status: "failed", error, ...extra });
failed("read", "ENOENT: no such file or directory, open '/x/y'");
failed("read", "read: path not found", { args: { path: "/x" } });
failed("read", "Read path not found", { args: { offset: 1, path: "/x" } });
add("read", { path: "/z" }, { status: "failed", error: "EACCES denied" });
failed("write", "Unknown system error -122, write");
failed("ls", "");
failed("unknown_tool", "boom", { args: { path: "/q" } });
failed("bash", "x".repeat(9000));
add("bash", {}, { status: "denied", error: "no", denialSource: "user" });
add("bash", {}, { status: "denied", error: "rule", denialSource: "policy" });
add("bash", {}, { status: "denied" });
add("bash", {}, { status: "cancelled", error: "stopped" });
add("bash", {}, { phase: "interrupted" });
add(
  "web_fetch",
  { details: { url: "https://a.b/c?token=1" } },
  { status: "failed", errorDetails: { message: "bad" } },
);

const policies = {
  search: searchResultPolicy,
  prose: policy("network_prose", "head", textCandidate),
};
const projections = cases.map((input) => {
  const { policy: kind, ...context } = input;
  const chosen = kind
    ? policies[kind]
    : agentResultPolicyForTool(context.toolName);
  const { blocks, snapshot } = projectAgentResult(expand(context), chosen);
  return {
    input,
    blocks: blocks.map((block) =>
      block.type === "text"
        ? { type: "text", text: digest(block.text) }
        : block,
    ),
    snapshot,
  };
});

const overviews = [
  { stdout: "a\n", stderr: "b" },
  { output: lines("o {i}", 3000), status: "completed", exitCode: 0 },
  { output: "x", status: "killed", exitCode: 137, captureTruncated: true },
  { output: "", status: "lost" },
  { output: lines("o {i}", 500), page: {} },
  { output: lines("o {i}", 500), page: { offset: 10, limit: 20 } },
  { output: lines("o {i}", 500), page: { offset: 10 }, exitCode: 2 },
  { output: lines("o {i} " + "w".repeat(3000), 30), page: { limit: 30 } },
  { output: "", page: {} },
  { output: "a\r\nb\r\n", page: { offset: 9 } },
];
const process = [];
for (const input of overviews) {
  const { text, snapshot } = await projectProcessOutputResult(expand(input));
  process.push({ input, text: digest(text), snapshot });
}
const scripts = [
  { header: "ok", inline: "small", output: "small" },
  {
    header: "",
    inline: lines("s {i}", 4000),
    output: lines("s {i}", 4000),
    combined: "/c",
  },
  {
    header: "head",
    inline: "n".repeat(30000),
    output: "n".repeat(30000),
    stdout: "/o",
  },
].map((input) => {
  const { header, inline, output, combined, stdout } = expand(input);
  const file = (path) => (path ? { path, text: output } : undefined);
  const { text, snapshot } = projectProcessText({
    header,
    inline,
    output,
    files: { combined: file(combined), stdout: file(stdout) },
    profile: "script_output",
  });
  return { input, text: digest(text), snapshot };
});

writeFileSync(
  join(here, "projection.json"),
  `${JSON.stringify({ projections, process, scripts })}\n`,
);
console.log(projections.length, process.length, scripts.length);
