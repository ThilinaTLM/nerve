// Compares the reference's lists (inventory.ts) with the new code and reports
// what has no counterpart.
//
//   node js/tools/reference-texts/compare.ts [--lists DIR] [--report FILE]
//
// The corpus is the string literals of the backend crates, the sources of js/
// and the files the crates and `assets/` ship. Client crates, xtask and tests
// are left out, so that a test that quotes the reference hides nothing.
// `crates/xtask/inventory/dropped-texts.json5` lists what is missing on purpose.
import { createHash } from "node:crypto";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join, relative, resolve } from "node:path";
import { parseArgs } from "node:util";
import { formatPieces, rustLiterals } from "./rust-literals.ts";

const root = resolve(import.meta.dirname, "../../..");
const { values } = parseArgs({
  options: { lists: { type: "string" }, report: { type: "string" } },
});
const lists = resolve(values.lists ?? join(root, "target/inventory/reference"));
const report = resolve(
  values.report ?? join(root, "target/inventory/missing.json"),
);

const CLIENTS =
  /^crates\/(nerve-(app|ui|desktop|web|web-serve|lab|client)|xtask)\//;
const SKIPPED = new Set(["node_modules", "target", "tests", "test"]);
const TEXT = /\.(rs|md|txt|json|js|mjs|cjs|ts|sql|sh|py|toml|yaml|html|ps1)$/;

async function walk(directory: string): Promise<string[]> {
  const entries = await readdir(directory, { withFileTypes: true });
  const found = await Promise.all(
    entries
      .filter((entry) => !SKIPPED.has(entry.name))
      .map((entry) => {
        const path = join(directory, entry.name);
        return entry.isDirectory() ? walk(path) : Promise.resolve([path]);
      }),
  );
  return found.flat();
}

function jsonStrings(text: string): string[] {
  const found: string[] = [];
  try {
    JSON.parse(text, (_, value) => {
      if (typeof value === "string") found.push(value);
      return value;
    });
  } catch {
    // JSON with comments is matched as written.
  }
  return found;
}

const pieces: string[] = [];
const hashes = new Set<string>();
const clientPieces: string[] = [];
for (const top of ["crates", "js", "assets"]) {
  for (const path of await walk(join(root, top))) {
    const name = relative(root, path);
    const bytes = await readFile(path);
    hashes.add(createHash("sha256").update(bytes).digest("hex"));
    if (!TEXT.test(name) || name.startsWith("js/tools/")) continue;
    const text = bytes.toString("utf8");
    const into = CLIENTS.test(name) ? clientPieces : pieces;
    if (name.endsWith(".rs")) {
      for (const literal of rustLiterals(text)) {
        into.push(literal);
        if (literal.includes("{")) into.push(...formatPieces(literal));
      }
    } else {
      into.push(text);
      // Data files hold the text escaped.
      if (name.endsWith(".json")) into.push(...jsonStrings(text));
      // Bundled and hand-written JavaScript escape what the reference wrote.
      if (/\.(js|mjs|cjs|ts)$/.test(name))
        into.push(text.replaceAll("\\n", "\n").replace(/\\(["'`])/g, "$1"));
    }
  }
}
const corpus = pieces.join("\0");
const clients = clientPieces.join("\0");
// Names (variables, flags, files) may live in a client; model texts may not.
const everywhere = `${corpus}\0${clients}`;
const exact = new Set([...pieces, ...clientPieces]);

interface Dropped {
  text: string;
  source: string;
  reason: string;
  area: string;
}

/** JSON with comments on their own lines and trailing commas. */
async function droppedTexts(): Promise<Dropped[]> {
  const path = join(root, "crates/xtask/inventory/dropped-texts.json5");
  const source = await readFile(path, "utf8").catch(() => "[]");
  return JSON.parse(
    source.replace(/^\s*\/\/.*$/gm, "").replace(/,(\s*[\]}])/g, "$1"),
  );
}

async function items<T>(name: string): Promise<T[]> {
  return JSON.parse(await readFile(join(lists, `${name}.json`), "utf8")).items;
}

const missing: Record<string, { value: string; at?: string[] | string }[]> = {};
const miss = (list: string, value: string, at?: string[] | string) =>
  (missing[list] ??= []).push({ value, at });

const dropped = await droppedTexts();
const used = new Set<Dropped>();
const isDropped = (value: string, at: string[]) => {
  const entry = dropped.find(
    (d) =>
      (d.text === value || d.text === "*") &&
      at.some((line) => line.startsWith(d.source)),
  );
  if (entry) used.add(entry);
  return entry !== undefined;
};

for (const { value, at } of await items<{ value: string; at: string[] }>(
  "model-texts",
)) {
  if (corpus.includes(value) || isDropped(value, at)) continue;
  miss(
    clients.includes(value) ? "model-texts-only-in-clients" : "model-texts",
    value,
    at,
  );
}

const literal = async (
  list: string,
  value: (item: Record<string, string>) => string,
  whole = true,
) => {
  type Item = Record<string, string> & { at?: string };
  for (const item of await items<Item>(list)) {
    const wanted = value(item);
    const found = whole
      ? exact.has(wanted) || everywhere.includes(`"${wanted}"`)
      : everywhere.includes(wanted);
    if (!found && !isDropped(wanted, [list])) miss(list, wanted, item.at);
  }
};
await literal("operations", (item) => item.name);
await literal("events", (item) => item.name);
await literal("message-types", (item) => item.value);
await literal("stream-types", (item) => item.name.replace(/<.*/, ""), false);
await literal("settings-keys", (item) => item.key.split(".").pop(), false);
await literal("environment-variables", (item) => item.value, false);
await literal("command-line-flags", (item) => item.value, false);
await literal("stored-files", (item) => item.value, false);
await literal("database-objects", (item) => item.name, false);
await literal("quick-script-methods", (item) => item.signature, false);
await literal("profiles", (item) => item.name);
await literal("prompt-suggestions", (item) => item.name, false);
await literal("tools", (item) => item.name);
await literal(
  "http-routes",
  (item) => item.path.replace(/\/[:*].*$/, ""),
  false,
);
for (const { path, sha256 } of await items<{ path: string; sha256: string }>(
  "shipped-assets",
))
  if (!hashes.has(sha256) && !isDropped(path, ["shipped-assets"]))
    miss("shipped-assets", path);

const unused = dropped.filter((entry) => !used.has(entry));
await writeFile(report, `${JSON.stringify({ missing, unused }, null, 1)}\n`);
for (const [list, entries] of Object.entries(missing))
  console.log(`${list}: ${entries.length} missing`);
if (unused.length > 0)
  console.log(`dropped-texts entries that match nothing: ${unused.length}`);
console.log(`report: ${relative(root, report)}`);
process.exitCode = Object.keys(missing).length > 0 || unused.length > 0 ? 1 : 0;
