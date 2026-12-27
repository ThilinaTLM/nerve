// Fails when the public surface an extension is built against changes, so a change is a decision:
// the emitted declarations of the extension API and SDK entries and the
// installed-manifest JSON Schema are compared with `public-surface.snapshot.txt`.
//
// Update the snapshot with:  UPDATE_SNAPSHOT=1 pnpm exec tsx --test test/public-surface.test.ts
// (in packages/extension-sdk). Only after deciding which of the two it is, below.
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { z } from "zod";
import { installedExtensionManifestSchema } from "../src/schema/index.ts";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../../..");
const apiSrc = join(root, "packages", "extension-api", "src");
const sdkSrc = join(here, "..", "src");
const snapshotFile = join(here, "public-surface.snapshot.txt");

/** The entries an extension author imports (`@nervekit/extension-api[/testing]`, `@nervekit/extension-sdk[/testing]`). */
const entries = [
  join(apiSrc, "index.ts"),
  join(apiSrc, "testing.ts"),
  join(sdkSrc, "index.ts"),
  join(sdkSrc, "testing.ts"),
];

/** Declarations of the public entries, without comments (wording is not surface). */
function declarations(): Map<string, string> {
  const outDir = join(root, "declarations-snapshot");
  const program = ts.createProgram(entries, {
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.NodeNext,
    moduleResolution: ts.ModuleResolutionKind.NodeNext,
    strict: true,
    skipLibCheck: true,
    declaration: true,
    emitDeclarationOnly: true,
    removeComments: true,
    noEmitOnError: false,
    rootDir: root,
    outDir,
    baseUrl: join(here, ".."),
    // Read the API's sources, not a possibly stale dist.
    paths: {
      "@nervekit/extension-api": [join(apiSrc, "index.ts")],
      "@nervekit/extension-api/testing": [join(apiSrc, "testing.ts")],
    },
  });
  const files = new Map<string, string>();
  program.emit(undefined, (fileName, text) => {
    files.set(relative(outDir, fileName).split("\\").join("/"), text);
  });
  // The API's own declaration files are surface as they are.
  for (const source of program.getSourceFiles()) {
    const path = relative(root, source.fileName).split("\\").join("/");
    if (
      source.isDeclarationFile &&
      path.startsWith("packages/extension-api/src/")
    )
      files.set(path, source.text.replace(/\/\*\*[\s\S]*?\*\//g, ""));
  }
  return files;
}

const json = (value: unknown) => `${JSON.stringify(value, null, 2)}\n`;
const schemaOf = (schema: z.ZodType) =>
  z.toJSONSchema(schema, { io: "input", unrepresentable: "any" });

function snapshot(): string {
  const sections: [string, string][] = [
    ...[...declarations()]
      .sort(([a], [b]) => (a < b ? -1 : 1))
      .map(([file, text]): [string, string] => [`declarations ${file}`, text]),
    [
      "installed manifest schema",
      json(schemaOf(installedExtensionManifestSchema)),
    ],
  ];
  return sections
    .map(([name, text]) => `===== ${name} =====\n${text.trimEnd()}\n`)
    .join("\n");
}

function firstDifference(expected: string, actual: string): string {
  const a = expected.split("\n");
  const b = actual.split("\n");
  let section = "";
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if (a[i]?.startsWith("===== ")) section = a[i]!;
    if (a[i] !== b[i])
      return `${section}\n  line ${i + 1}\n  snapshot: ${a[i] ?? "(end)"}\n  current:  ${b[i] ?? "(end)"}`;
  }
  return "";
}

void test("the public extension surface matches the committed snapshot", () => {
  const current = snapshot();
  if (process.env.UPDATE_SNAPSHOT) {
    writeFileSync(snapshotFile, current);
    return;
  }
  const committed = readFileSync(snapshotFile, "utf8");
  assert.ok(
    committed === current,
    [
      "The public surface of extensions changed (first difference below).",
      "Decide which it is:",
      "  - Additive (a new optional field, a new export): update the snapshot.",
      `  - Breaking (a removed or changed name, type, field or method): raise oldestCompatibleSdkVersion (crates/nerve-extensions/src/catalog), add a section to packages/extension-sdk/UPGRADING.md, then update the snapshot.`,
      "Update the snapshot: cd packages/extension-sdk && UPDATE_SNAPSHOT=1 pnpm exec tsx --test test/public-surface.test.ts",
      "",
      firstDifference(committed, current),
    ].join("\n"),
  );
});
