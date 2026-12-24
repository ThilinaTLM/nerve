// pnpm exec tsx crates/nerve-tools/tests/golden/policy.mjs
// What the TypeScript policy decides for a corpus of calls. `$ROOT` stands for the
// fixture directory, which the Rust test builds in the same way.
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, "../../../../packages/tools/src/policy");
const policy = await import(join(source, "permission-policy.ts"));
const operations = await import(join(source, "operation-request.ts"));

// `quick_script` is registered by its owner; a stand-in is enough to evaluate.
const { registerToolDefinitions } = await import(
  join(source, "../catalog/manifest.ts")
);
registerToolDefinitions([
  {
    name: "quick_script",
    label: "quick_script",
    description: "",
    group: "quickScript",
    baseRisk: "external_read",
    traits: [],
    executionKind: "host",
    parameters: { type: "object" },
  },
]);

const corpus = JSON.parse(
  readFileSync(join(here, "policy-corpus.json"), "utf8"),
);
const fixture = realpathSync(mkdtempSync(join(tmpdir(), "nerve-policy-")));
for (const dir of corpus.directories)
  mkdirSync(join(fixture, dir), { recursive: true });
for (const file of corpus.files) writeFileSync(join(fixture, file), "x");
for (const [link, target] of corpus.links)
  symlinkSync(join(fixture, target), join(fixture, link));
const roots = Object.fromEntries(
  Object.entries(corpus.roots).map(([name, dir]) => [name, join(fixture, dir)]),
);
const inFixture = (value) =>
  JSON.parse(JSON.stringify(value).replaceAll("$ROOT", fixture));

const requests = corpus.calls.map(([toolName, args]) => {
  try {
    return {
      request: policy.normalizePermissionRequest({
        toolName,
        args: inFixture(args),
        roots,
        conversationId: "c",
        projectId: "p",
      }),
    };
  } catch (error) {
    return { error: error.message };
  }
});

const policies = [];
for (const set of policy.builtInPermissionRuleSets) {
  for (const subagent of [false, true]) {
    for (const overlaid of [false, true]) {
      if (overlaid && subagent && set.id !== "supervised") continue;
      const overlay = (rules) => ({ ruleSetId: set.id, rules });
      const effective = policy.composeEffectivePermissionPolicy({
        selectedRuleSet: set,
        subagent,
        ...(overlaid
          ? {
              userOverlay: overlay(corpus.userRules),
              projectOverlay: overlay(corpus.projectRules),
              conversationOverlay: {
                ruleSetId: "other",
                rules: corpus.userRules,
              },
              ignoredOverlays: corpus.ignored,
            }
          : {}),
      });
      policies.push({
        set: set.id,
        subagent,
        overlaid,
        hash: effective.snapshotHash,
        results: requests.map(({ request }) =>
          request
            ? policy.evaluatePermissionRequest({
                policy: effective,
                request,
              })
            : null,
        ),
      });
    }
  }
}

const scripts = [];
for (const rules of [corpus.userRules, corpus.scriptRules]) {
  for (const set of ["supervised", "read_only", "autonomous"]) {
    const effective = policy.composeEffectivePermissionPolicy({
      selectedRuleSet: policy.builtInPermissionRuleSet(set),
      userOverlay: { ruleSetId: set, rules },
    });
    const script = policy.evaluatePermissionRequest({
      policy: effective,
      request: {
        ...requests.find((r) => r.request?.toolName === "read").request,
        toolName: "quick_script",
        args: { code: "x" },
        primaryArgument: "x",
        targets: [{ kind: "whole_tool" }],
        primaryTarget: { kind: "whole_tool" },
        argumentRisk: "external_write",
      },
    });
    for (const calls of corpus.scripts) {
      scripts.push({
        set,
        rules,
        script,
        calls,
        admission: operations.composeScriptAdmission({
          script,
          calls,
          policy: effective,
          extensionOf: (namespace) =>
            namespace === "jira" ? "atlassian" : undefined,
          conversationId: "c",
        }),
      });
    }
  }
}

writeFileSync(
  join(here, "policy.json"),
  `${JSON.stringify({ errors: requests.map((r) => r.error ?? null), policies, scripts }).replaceAll(fixture, "$ROOT")}\n`,
);
rmSync(fixture, { recursive: true, force: true });
