// Extracts the lists of docs/proposals/rust-migration/verification.md
// ("Inventory") from the TypeScript reference into JSON.
//
//   node js/tools/reference-texts/inventory.ts [--reference DIR] [--out DIR]
//
// Plain Node 24. TypeScript and tsx come from the reference's node_modules, so
// nothing is installed or built here, and the reference is only read.
import { execFileSync } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { runtimeLists } from "./runtime-lists.ts";
import { sourceLists } from "./source-lists.ts";

const { values } = parseArgs({
  options: { reference: { type: "string" }, out: { type: "string" } },
});

function mainCheckout() {
  const common = execFileSync(
    "git",
    ["rev-parse", "--path-format=absolute", "--git-common-dir"],
    { cwd: import.meta.dirname, encoding: "utf8" },
  ).trim();
  return resolve(common, "..");
}

const reference = resolve(
  values.reference ?? join(mainCheckout(), ".nerve/worktrees/reference"),
);
const out = resolve(values.out ?? "target/inventory/reference");

const lists: Record<string, unknown[]> = {
  ...(await runtimeLists(reference)),
  ...(await sourceLists(reference)),
};
const empty = Object.keys(lists).filter((name) => lists[name]!.length === 0);
if (empty.length > 0) {
  // An empty list means the reference moved and an extractor went blind.
  throw new Error(`Nothing found for: ${empty.join(", ")}`);
}
const commit = execFileSync("git", ["rev-parse", "HEAD"], {
  cwd: reference,
  encoding: "utf8",
}).trim();

await mkdir(out, { recursive: true });
for (const [name, items] of Object.entries(lists)) {
  await writeFile(
    join(out, `${name}.json`),
    `${JSON.stringify({ commit, items }, null, 1)}\n`,
  );
  console.log(`${name}: ${items.length}`);
}
