// Takes the text that must stay byte for byte from the old server: the sandbox prelude,
// the runtime namespaces' declarations and docs, and what discovery and the tool
// description answer for the built-in registry (the Rust tests' expectations).
// Run: `node from-reference.mjs <reference checkout>` (a built `release/0.44`; only read).
import { cpSync, mkdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const reference = resolve(process.argv[2]);
const load = (file) => import(pathToFileURL(`${reference}/packages/${file}`));
const here = fileURLToPath(new URL(".", import.meta.url));
const dist = "tools/dist/quick-script";
const { createQuickScriptRegistry, quickScriptDescription } = await load(
  `${dist}/index.js`,
);
const { findSdkMethod, createSdkEnvironment, renderLimits } = await load(
  `${dist}/testing.js`,
);
const prelude = await load(`${dist}/runtime/runtime-prelude.js`);
const documents = await load(`${dist}/runtime/files/documents.js`);
const { runtimeNamespaces } = await load(
  `${dist}/runtime/runtime-namespaces.js`,
);
const { builtinExtensions } = await load("extensions/dist/index.js");

mkdirSync(`${here}sandbox`, { recursive: true });
mkdirSync(`${here}sdk`, { recursive: true });
const write = (file, text) => writeFileSync(`${here}${file}`, text);
write("sandbox/runtime-head.js", prelude.RUNTIME_HEAD);
// The list of guarded globals is the only part that varies.
const tail = prelude.runtimeTail(["__guarded__"]);
write("sandbox/runtime-tail.js", tail.replace('["__guarded__"]', "__GUARDED__"));
write("sandbox/helper-errors.js", prelude.helperErrorCoding("__PRELUDE__"));
write("sandbox/mammoth-wrapper.js", documents.MAMMOTH_WRAPPER);
write("sandbox/pptx-text.js", documents.PPTX_TEXT);

const assets = (id, file) => `<svg viewBox="0 0 24 24"></svg>`;
const registry = createQuickScriptRegistry(builtinExtensions, {
  readExtensionAsset: assets,
});
const method = (m) => ({
  path: m.path,
  risk: m.risk,
  signature: m.signature,
  ...(m.riskFromArgs ? { riskFromArgs: true } : {}),
  ...(m.scanOptions ? { scanOptions: m.scanOptions } : {}),
  ...(m.directTool ? { directTool: m.directTool } : {}),
});
const namespace = (n) => ({
  id: n.id,
  summary: n.summary,
  ...(n.rules ? { rules: n.rules } : {}),
  ...(n.types ? { types: n.types } : {}),
  ...(n.docs.length ? { docs: n.docs } : {}),
  ...(n.callable ? { callable: n.callable } : {}),
  ...(n.listedWhenConfigured ? { listedWhenConfigured: true } : {}),
  methods: n.methods.map(method),
});
write(
  "sdk/runtime-namespaces.json",
  `${JSON.stringify(runtimeNamespaces.map(namespace), null, 1)}\n`,
);
for (const n of runtimeNamespaces)
  for (const topic of n.docs)
    cpSync(
      `${reference}/packages/tools/src/quick-script/runtime/docs/${topic.file}`,
      `${here}sdk/docs/${topic.file}`,
    );

// Expectations.
const run = async (name, args, availability) => {
  const env = createSdkEnvironment({
    registry,
    cwd: "/work",
    ...(availability ? { namespaces: availability } : {}),
  });
  try {
    const prepared = await findSdkMethod(name, registry).prepare(args, env);
    return { name, args, availability, out: await prepared.run(env) };
  } catch (error) {
    return { name, args, availability, error: error.message };
  }
};
const off = {
  jira: { configured: true, available: false, reason: "R.", fix: "F." },
  web: { configured: false, available: true },
  search: { configured: false, available: true },
};
const calls = [];
calls.push(await run("sdk.list", []));
calls.push(await run("sdk.list", [], off));
for (const n of registry.namespaces) {
  calls.push(await run("sdk.describe", [n.id]));
  for (const group of new Set(
    n.methods.map((m) => m.path.split(".").slice(0, -1).join(".")),
  ))
    if (group) calls.push(await run("sdk.describe", [`${n.id}.${group}`]));
  if (n.methods[0])
    calls.push(await run("sdk.describe", [`${n.id}.${n.methods[0].path}`]));
  calls.push(await run("sdk.docs", [n.id]));
  for (const topic of n.docs) calls.push(await run("sdk.docs", [topic.id]));
}
calls.push(await run("sdk.docs", []));
for (const args of [
  ["jria"],
  ["jira.isues"],
  ["jira.issues.gett"],
])
  calls.push(await run("sdk.describe", args));
calls.push(await run("sdk.describe", ["jira"], off));
calls.push(await run("sdk.docs", ["jira/workflos"]));
calls.push(await run("sdk.docs", ["jira"], off));
for (const args of [
  ["issues"],
  ["create page"],
  ["move issue to another sprint"],
  ["attach a file", { in: "jira" }],
  ["the"],
  ["zzzz"],
  ["get", { offset: 20 }],
  ["get", { offset: 2000 }],
  ["attach", { in: "confluence" }],
  ["listing sprints' boards"],
  ["x", { in: "nope" }],
  ["x", { bad: 1 }],
  ["x", { offset: -1 }],
  [""],
])
  calls.push(await run("sdk.search", args));
calls.push(await run("sdk.search", ["issue"], off));

const descriptions = [];
for (const namespaces of [
  [],
  ["jira", "confluence", "search", "diagram", "image", "mcp", "web"],
])
  descriptions.push({
    namespaces,
    text: quickScriptDescription({ namespaces }, registry),
  });

const registered = registry.namespaces
  .filter((n) => n.source === "extension")
  .map((n) => ({
    ...namespace(n),
    label: n.label,
    extension: n.extension,
    owner: n.owner,
    docTexts: Object.fromEntries(
      n.docs.map((t) => [t.file, n.readDoc(t.file)]),
    ),
  }));
const order = registry.namespaces.map((n) => n.id);
writeFileSync(
  `${here}../src/quick/tests/fixtures/registry.json`,
  `${JSON.stringify({ order, extensions: registered, limits: registry.limits, descriptions, calls })}\n`,
);
console.log(registry.methods.length, "methods", calls.length, "calls");
