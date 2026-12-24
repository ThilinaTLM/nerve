// Writes scan-corpus.json: what the old server's risk scan and result rewrite answer.
// Run: `node scan-corpus.mjs <reference checkout>` (a built `release/0.44`; only read).
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const reference = resolve(process.argv[2]);
const load = (file) => import(pathToFileURL(`${reference}/packages/${file}`));
const { createQuickScriptRegistry, classifyQuickScriptScript } = await load(
  "tools/dist/quick-script/index.js",
);
const { findSdkMethod, sdkMethodNames } = await load(
  "tools/dist/quick-script/testing.js",
);
const { resultExpressions } = await load(
  "tools/dist/quick-script/runtime/script-result.js",
);
const { builtinExtensions } = await load("extensions/dist/index.js");
const registry = createQuickScriptRegistry(builtinExtensions, {
  readExtensionAsset: () => `<svg viewBox="0 0 24 24"></svg>`,
});

const methods = {};
const checks = {};
for (const name of sdkMethodNames(registry)) {
  const method = findSdkMethod(name, registry);
  methods[name] = {
    product: method.product,
    risk: method.risk,
    direct: method.directTool !== undefined,
    riskFromArgs: method.riskFromArgs === true,
    scanOptions: method.scanOptions ?? null,
  };
  const prepare = method.prepare.bind(method);
  method.prepare = async (values, env) => {
    const key = `${name} ${JSON.stringify(values)}`;
    checks[key] = null;
    const prepared = await prepare(values, env);
    checks[key] = [
      prepared.authorization,
      ...(prepared.additionalAuthorizations ?? []),
    ]
      .filter((check) => check !== undefined && "operation" in check)
      .map((check) => ({
        operation: check.operation,
        risk: check.risk,
        targets: check.targets.map((target) => target.value),
      }));
    return prepared;
  };
}
const globals = [
  "files",
  "image",
  "web",
  ...registry.namespaces
    .filter((namespace) => namespace.methods.length > 0)
    .map((namespace) => namespace.id),
];

// Scripts: every string literal of the old tests that looks like code, plus hard cases.
const scripts = new Set();
const literal = /`(?:\\[\s\S]|[^`\\])*`|'(?:\\.|[^'\\\n])*'|"(?:\\.|[^"\\\n])*"/g;
const sources = [
  "workbench-server/test/extensions/script-risk.test.ts",
  "workbench-server/test/extensions/method-risk.test.ts",
  "workbench-server/test/extensions/script-admission.test.ts",
  "workbench-server/test/extensions/mcp-namespace.test.ts",
  "tools/src/quick-script/runtime/script-result.test.ts",
  "tools/src/quick-script/runtime/files/documents.test.ts",
];
for (const file of sources)
  for (const [text] of readFileSync(
    `${reference}/packages/${file}`,
    "utf8",
  ).matchAll(literal)) {
    let value;
    try {
      // The literal's own value; `${...}` in a test template stays as text.
      value = new Function(`return ${text.replaceAll("${", "\\${")}`)();
    } catch {
      continue;
    }
    if (/[(;=]/.test(value)) scripts.add(value);
  }
for (const value of [
  "",
  "a(",
  ")",
  "(a) / b; jira.issues.delete('A-1') / 2",
  "if (a) /re/.test(b)",
  "x++ /1; files.delete('a') /i",
  "await \\u006aira.issues.get('A-1')",
  "await jir\\u{61}.issues.get('A\\x2d1')",
  "await jira.issues.get('\\ud83d\\ude00 \\u{1F600} \\\nx')",
  "await jira?.issues?.get({ id: 1, key: 'A', space: 2.5 })",
  "const x = `a${await files.write('p', `b${jira}`)}c`",
  "({ files: 1, image: 2 }).files",
  "this.jira.issues.get('A')",
  "a['constructor']('x')",
  "host.call('x')",
  "url.host",
  "await image('a.png').resize({ width: 1 }).save()",
  "await mcp.tools.call({ server: 's', tool: 't', arguments: args })",
  "await mcp.tools.call({ server: s, tool: 't' })",
  "await jira.issues.create({ project: 'P', summary: s })",
  "await jira.issues.delete([1, true, null, 'a'])",
  "jira.issues.get({ __proto__: 'x' })",
  "a\n/b/g.test(c)",
  "const é = 1\né",
  "\uFEFF\u00a0await artifacts.list()\u2028artifacts.list()",
  "label: for (;;) {}\nfoo",
  "a()\n{ b() }",
  "a();\n({ a: 1 })",
  "a()\n@dec class X {}",
  "do x(); while (y)\nz",
  "function* g() {}\n[1]",
  "async function f() {}\nf()",
  "x = y\n`t`",
  "😀 + 1",
])
  scripts.add(value);

const cases = [];
for (const code of scripts) {
  const scan = await classifyQuickScriptScript(code, registry);
  cases.push({ code, scan, rewrites: resultExpressions(code) });
}
writeFileSync(
  new URL("scan-corpus.json", import.meta.url),
  `${JSON.stringify({ globals, methods, checks, cases })}\n`,
);
console.log(cases.length, "scripts", Object.keys(checks).length, "checks");
