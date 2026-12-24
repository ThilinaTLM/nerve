// pnpm exec tsx crates/nerve-tools/compat/export-catalog.mjs
// Writes the built-in tool definitions of `@nervekit/tools` to `assets/catalog.json`,
// and what the TypeScript code answers about them for the Rust tests.
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, "../../../packages/tools/src");
const load = (path) => import(join(source, path));
const { toolManifest, coreToolDefinitions } = await load("catalog/manifest.ts");
const { permissionMetadataForTool } = await load(
  "catalog/permission-metadata.ts",
);
const { allToolDescriptorsFromDefinitions } = await load(
  "catalog/descriptors.ts",
);
const { describeToolArgumentErrors } = await load(
  "catalog/argument-validation.ts",
);
const { normalizeToolArguments } = await load(
  "catalog/argument-normalization.ts",
);
const { buildBashToolDefinition } = await load(
  "catalog/definitions/core/shell.tools.ts",
);

const write = (path, value) =>
  writeFileSync(join(here, "..", path), `${JSON.stringify(value)}\n`);

write(
  "assets/catalog.json",
  toolManifest.map((definition) => ({
    name: definition.name,
    core: coreToolDefinitions.includes(definition),
    label: definition.label,
    description: definition.description,
    group: definition.group,
    baseRisk: definition.baseRisk,
    traits: definition.traits,
    executionKind: definition.executionKind,
    executionMode: definition.executionMode,
    permission: definition.permission,
    permissionMetadata: permissionMetadataForTool(definition.name),
    parameters: definition.parameters,
    agentResult: definition.agentResult,
  })),
);

const many = (count, value) => Array.from({ length: count }, () => value);
const corpus = [
  {},
  [],
  null,
  "x",
  { path: 1, extra: true },
  { path: "a", edits: [] },
  { path: "a", edits: [{}, { oldText: 1 }, {}, {}] },
  { command: "" },
  { command: "ls", timeout: "1" },
  { action: "nope" },
  { question: "Which?" },
  { question: "Which?", options: [{ label: "" }] },
  { questions: [] },
  { questions: many(11, { question: "q" }) },
  { questions: [{ question: "q", options: many(11, { label: "a" }) }] },
  { url: 5, paths: "a", limit: -1 },
  { pattern: "x", paths: [] },
  { assignments: [{}] },
  { names: [""] },
  { file_path: "" },
];
const errors = [];
for (const definition of toolManifest) {
  for (const raw of corpus) {
    const args = normalizeToolArguments(definition, raw);
    let text;
    try {
      text = describeToolArgumentErrors(definition, args) ?? null;
    } catch {
      continue;
    }
    errors.push([definition.name, raw, args, text]);
  }
}
const bash = [
  [true, 120_000, 600_000],
  [false, 1_500, 600_500],
  [true, 1_500, 90_000],
].map(([enabled, afterMs, maxTimeoutMs]) => {
  const built = buildBashToolDefinition({
    autoPromotion: { enabled, afterMs },
    maxTimeoutMs,
  });
  return {
    enabled,
    afterMs,
    maxTimeoutMs,
    description: built.description,
    parameters: JSON.stringify(built.parameters),
  };
});
write("tests/golden/catalog.json", {
  descriptors: allToolDescriptorsFromDefinitions(),
  errors,
  bash,
});
