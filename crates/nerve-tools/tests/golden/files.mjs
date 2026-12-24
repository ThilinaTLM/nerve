// pnpm exec tsx crates/nerve-tools/tests/golden/files.mjs
// What `read`, `write` and `edit` of the TypeScript code answer. `$ROOT` stands for the
// fixture directory.
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(
  here,
  "../../../../packages/tools/src/execution/filesystem",
);
const { executeRead } = await import(join(source, "read.ts"));
const { executeWrite } = await import(join(source, "write.ts"));
const { executeEdit } = await import(join(source, "edit.ts"));
const { executeGrep } = await import(join(source, "search.ts"));
const { executeFind } = await import(join(source, "find.ts"));
const { executeLs } = await import(join(source, "list.ts"));
const executors = {
  read: executeRead,
  write: executeWrite,
  edit: executeEdit,
  grep: executeGrep,
  find: executeFind,
  ls: executeLs,
};

const long = "é".repeat(5000);
const files = {
  "a.txt": "one\ntwo\nthree\n",
  "crlf.txt": "\uFEFFalpha\r\nbeta\r\nalpha\r\n",
  "cr.txt": "a\rb\r\nc",
  "empty.txt": "",
  "blank.txt": "\n",
  "long.txt": `head\n${long}\ntail\n`,
  "many.txt": Array.from({ length: 6000 }, (_, i) => `line ${i + 1}`).join(
    "\n",
  ),
  "wide.txt": Array.from({ length: 100 }, () => "y".repeat(1000)).join("\n"),
  "dup.txt": "if (a) {\n  go();\n}\nif (b) {\n  go();\n}\n  x  =  1\n𝒳 é end\n",
  "src/deep/file.ts": "export const x = 1;\n",
  "Shot 1 PM.txt": "shot\n",
  "it’s.txt": "quote\n",
  "nul.bin": "a\u0000b",
  "img.png": "\x89PNG\r\n\x1a\nxyz",
  "src/Alpha.rs": "fn alpha() {}\n// TODO one\nfn b() {}\n\n\n\n// TODO two\n",
  "src/_under.txt": `${"w".repeat(600)} TODO 𝒳\n`,
  "src/.hidden": "TODO hidden\n",
  "src/ignored.log": "TODO ignored\n",
  "src/.gitignore": "*.log\n",
};
const calls = [
  ["read", { path: "a.txt" }],
  ["read", { path: "a.txt", offset: 2, limit: 1 }],
  ["read", { path: "a.txt", offset: 9 }],
  ["read", { path: "a.txt", offset: 0, limit: 1 }],
  ["read", { path: "a.txt", limit: 9999 }],
  ["read", { path: "crlf.txt" }],
  ["read", { path: "cr.txt" }],
  ["read", { path: "empty.txt" }],
  ["read", { path: "blank.txt" }],
  ["read", { path: "long.txt" }],
  ["read", { path: "long.txt", offset: 2, limit: 1 }],
  ["read", { path: "many.txt" }],
  ["read", { path: "many.txt", limit: 9999 }],
  ["read", { path: "wide.txt" }],
  ["read", { path: "a.txt", byteOffset: 2 }],
  ["read", { path: "a.txt", byteOffset: 2, byteLimit: 3 }],
  ["read", { path: "a.txt", byteOffset: 99 }],
  ["read", { path: "a.txt", byteLimit: 999999 }],
  ["read", { path: "long.txt", byteOffset: 6 }],
  ["read", { path: "many.txt", byteLimit: 999999 }],
  ["read", { path: "a.txt", byteOffset: 0, offset: 1 }],
  ["read", { path: "Shot 1\u202fPM.txt" }],
  ["read", { path: "it's.txt" }],
  ["read", { path: "img.png" }],
  ["read", { path: "src/dep/file.ts" }],
  ["read", { path: "src/deep/none/x" }],
  ["read", { path: "nothing" }],
  ["read", { path: "src" }],
  ["write", { path: "new/dir/n.txt", content: "héllo" }],
  ["write", { path: "a.txt", content: "" }],
  ["edit", { path: "a.txt", edits: [{ oldText: "two", newText: "2\n2" }] }],
  [
    "edit",
    {
      path: "a.txt",
      edits: [
        { oldText: "three\n", newText: "" },
        { oldText: "one", newText: "1" },
      ],
    },
  ],
  [
    "edit",
    { path: "crlf.txt", edits: [{ oldText: "beta\n", newText: "β\n" }] },
  ],
  ["edit", { path: "crlf.txt", edits: [{ oldText: "alpha", newText: "x" }] }],
  [
    "edit",
    { path: "dup.txt", edits: [{ oldText: "go();", newText: "stop();" }] },
  ],
  ["edit", { path: "dup.txt", edits: [{ oldText: "x = 1", newText: "y" }] }],
  ["edit", { path: "dup.txt", edits: [{ oldText: "absent", newText: "y" }] }],
  [
    "edit",
    {
      path: "dup.txt",
      edits: [
        { oldText: "if (a) {\n  go", newText: "y" },
        { oldText: "go();\n}\nif (b)", newText: "z" },
      ],
    },
  ],
  [
    "edit",
    {
      path: "dup.txt",
      edits: [
        { oldText: "𝒳 é", newText: "𝒳 e" },
        { oldText: "same", newText: "same" },
      ],
    },
  ],
  ["edit", { path: "dup.txt", edits: [{ oldText: "𝒳 é end\n", newText: "" }] }],
  ["edit", { path: "nul.bin", edits: [{ oldText: "a", newText: "b" }] }],
  ["edit", { path: "gone.txt", edits: [{ oldText: "a", newText: "b" }] }],
  [
    "edit",
    {
      path: "many.txt",
      edits: [1, 100, 200, 300, 400, 500, 600].map((n) => ({
        oldText: `line ${n}\n`,
        newText: `L${n}\n`,
      })),
    },
  ],
];

calls.push(
  ["grep", { pattern: "TODO" }],
  ["grep", { pattern: "todo", ignoreCase: true, path: "src", context: 1 }],
  ["grep", { pattern: "TODO", limit: 1 }],
  ["grep", { pattern: "TODO", paths: ["src/Alpha.rs", "src/_under.txt"] }],
  ["grep", { pattern: "TODO", glob: "*.rs" }],
  ["grep", { pattern: "(", path: "src" }],
  ["grep", { pattern: "(", literal: true }],
  ["grep", { pattern: "nothing-here" }],
  ["grep", { pattern: "x", path: "src", paths: ["src"] }],
  ["grep", { pattern: "x", paths: [] }],
  ["grep", { pattern: "x", path: "nope" }],
  ["find", { pattern: "*.txt" }],
  ["find", { pattern: "src/**/*.ts" }],
  ["find", { pattern: "*", limit: 2 }],
  ["find", { pattern: "none*" }],
  ["find", { pattern: "*", path: "a.txt" }],
  ["find", { pattern: "[" }],
  ["ls", {}],
  ["ls", { path: "src" }],
  ["ls", { path: " ", limit: 3 }],
  ["ls", { path: "a.txt" }],
  ["ls", { path: "srx" }],
);

const root = realpathSync(mkdtempSync(join(tmpdir(), "nerve-files-")));
const cases = [];
for (const [tool, args] of calls) {
  // Every call starts from the same files.
  rmSync(root, { recursive: true, force: true });
  for (const [name, content] of Object.entries(files)) {
    mkdirSync(dirname(join(root, name)), { recursive: true });
    writeFileSync(
      join(root, name),
      content,
      name === "img.png" ? "latin1" : "utf8",
    );
  }
  let outcome;
  try {
    outcome = { result: await executors[tool](args, { cwd: root }) };
  } catch (error) {
    outcome = {
      error: {
        code: error.code && error.isToolExecutionError ? error.code : null,
        message: error.message,
        details: error.details ?? null,
        retryable: error.retryable ?? false,
      },
    };
  }
  const changed =
    (tool === "write" || tool === "edit") && args.path !== "gone.txt"
      ? readFileSync(join(root, args.path), "utf8")
      : null;
  cases.push({ tool, args, ...outcome, changed });
}
rmSync(root, { recursive: true, force: true });
writeFileSync(
  join(here, "files.json"),
  `${JSON.stringify({ files, cases }).replaceAll(root, "$ROOT")}\n`,
);
