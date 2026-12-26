// Random permission files and calls, decided by the reference's scoped permission source. The
// ignored test `random_policy.rs` decides the same with the Rust source over the same files.
//   cd <reference> && pnpm exec tsx <this file> <out dir> [scenarios] [calls] [seed]
import { mkdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const [out, scenarios = "1200", perScenario = "50", seed = "1"] =
  process.argv.slice(2);
const reference = `${process.cwd()}/packages/workbench-server/src`;
const load = (path) => import(`${reference}/${path}`);
const { createScopedPermissionSource } = await load(
  "core-host/permissions/scoped-permission-source.ts",
);
const { createExecutionAdmission } = await load(
  "core-host/permissions/execution-admission/admission.ts",
);
const { overlayDigest } = await load(
  "core-host/permissions/permission-overlays.ts",
);
const { ProjectMigrationService } = await load(
  "infrastructure/configuration/project-migration/project-migration.ts",
);
const { registerHostTools } = await load("core-host/host-tools.ts");
const { TrustedResourceService } = await import(
  `${process.cwd()}/packages/conversation-core/dist/index.js`
);
registerHostTools?.();

let state = Number(seed) >>> 0;
const random = () => {
  state = (state + 0x6d2b79f5) >>> 0;
  let t = state;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const int = (n) => Math.floor(random() * n);
const pick = (list) => list[int(list.length)];
const chance = (p) => random() < p;
const some = (list, max) => [
  ...new Set(Array.from({ length: 1 + int(max) }, () => pick(list))),
];

const TOOLS = [
  "read",
  "write",
  "edit",
  "grep",
  "find",
  "bash",
  "python_exec",
  "web_fetch",
  "async_bash",
  "ask_user",
  "subagent_prompt",
  "subagent_stop",
  "quick_script",
];
const KINDS = [
  "filesystem",
  "command",
  "code",
  "external_read",
  "interaction",
  "orchestration",
  "integration",
  "other",
];
const GROUPS = [
  "filesystem",
  "web",
  "jira",
  "atlassian",
  "diagram",
  "files",
  "command",
  "quickScript",
];
const RISKS = [
  "read",
  "write",
  "external_read",
  "external_write",
  "destructive",
  "agent_spawn",
  "interaction",
  "unknown",
];
const PATHS = [
  "README.md",
  "src/a.ts",
  "src",
  ".hidden/x",
  "link/secret.txt",
  "inner/a.ts",
  "../outside/secret.txt",
  "$ROOT/outside/secret.txt",
  "$ROOT/home/data/plans/p.md",
  "$ROOT/home/data/x.db",
  "$ROOT/home/config/permissions.json",
  ".nerve/config/permissions.json",
  "new/dir/file.txt",
  "",
  "  ",
  ".",
  "~/x",
];
const COMMANDS = [
  "ls -la",
  "cat README.md",
  "git status",
  "git push origin main",
  "rm -rf /",
  "echo a && rm b",
  "ls\nrm x",
  "ls # a; rm x",
  "cat 'a\nrm x'",
  "ls > out",
  "ls &>/dev/null",
  "find . -delete",
  "xargs rm",
  "env A=1 ls",
  "sudo ls",
  "git -C x log",
  "ls $(rm x)",
  "",
  "touch a",
];
const URLS = [
  "https://example.com",
  "https://docs.example.com/a b",
  "https://example.com/?token=1",
  "https://u:p@example.com/",
  "http://127.0.0.1/",
  "nope",
  "https://EXAMPLE.com/x/y",
];
const PATTERNS = [
  "**",
  "*",
  "src/**",
  "*.md",
  "**/*.ts",
  "{src,inner}/*",
  ".hidden/*",
  "plans/*",
  "https://example.com/**",
  "https://*.example.com/**",
  "jira:issue/*",
  "jira:project/APP",
  "git *",
  "ls*",
  "rm **",
  "jira.*",
  "jira.issues.{get,create}",
  "a?c",
  "[",
  "!x",
];
const VALUES = [
  "README.md",
  "git status",
  "ls -la",
  "stop",
  "list",
  "x",
  1,
  true,
  "jira.issues.get",
];
const OPERATIONS = [
  ["jira.issues.get", "external_read"],
  ["jira.issues.create", "external_write"],
  ["jira.comments.delete", "destructive"],
  ["confluence.pages.update", "external_write"],
  ["diagram.render", "none"],
  ["jira.request", "destructive"],
];
const OPERATORS = ["equals", "not_equals", "in", "glob", "exists"];

const valueFor = (operator) =>
  operator === "exists"
    ? chance(0.5)
    : operator === "in"
      ? some(VALUES, 3)
      : operator === "glob"
        ? pick(PATTERNS)
        : pick(VALUES);
const valueMatcher = () => {
  const operator = pick(OPERATORS);
  return { operator, value: valueFor(operator) };
};
const targetMatcher = () => {
  const matcher = {};
  const kind = pick([
    "path",
    "path",
    "url",
    "agent",
    "resource",
    "whole_tool",
    undefined,
  ]);
  if (kind) matcher.kind = kind;
  if ((!kind || kind === "path") && chance(0.6))
    matcher.root = pick(["project", "nerve_home", "nerve_data", "plans"]);
  if ((!kind || kind === "path") && chance(0.2))
    matcher.scope = pick(["exact", "tree"]);
  if (chance(0.6)) matcher.pattern = pick(PATTERNS);
  if (Object.keys(matcher).length === 0) matcher.kind = "path";
  return matcher;
};
const filter = () => {
  const when = {};
  const fields = int(10) === 0 ? 0 : 1 + int(2);
  for (let i = 0; i < fields; i++) {
    const field = int(8);
    if (field === 0) when.toolNames = some(TOOLS, 3);
    else if (field === 1) when.toolKinds = some(KINDS, 3);
    else if (field === 2) when.toolGroups = some(GROUPS, 3);
    else if (field === 3) when.baseRisks = some(RISKS, 4);
    else if (field === 4) when.primaryArgument = valueMatcher();
    else if (field === 5) when.primaryTarget = targetMatcher();
    else if (field === 6)
      when.targets = {
        quantifier: pick(["any", "all"]),
        matcher: targetMatcher(),
      };
    else
      when.arguments = Array.from({ length: 1 + int(2) }, () => ({
        path: pick([
          "args.path",
          "args.command",
          "args.action",
          "args.url",
          "args.operation",
          "args.a.b",
        ]),
        ...valueMatcher(),
      }));
  }
  return when;
};
const rules = (guardrails, max) =>
  Array.from({ length: int(max) }, (_, i) => {
    const guardrail = guardrails && chance(0.2);
    return {
      id: `r${i}`,
      enabled: !chance(0.1),
      priority: i * 7 - 20 + int(3),
      enforcement: guardrail ? "guardrail" : "overridable",
      when: filter(),
      decision: pick(
        guardrail ? ["prompt", "deny"] : ["allow", "prompt", "deny"],
      ),
      ...(chance(0.2) ? { description: `Rule ${i} says so.` } : {}),
    };
  });
const overlays = (selected, guardrails) =>
  JSON.stringify({
    schemaVersion: 2,
    overlays: [
      { ruleSetId: selected, rules: rules(guardrails && chance(1), 6) },
      { ruleSetId: "other", rules: rules(false, 3) },
    ],
  });

const call = () => {
  const roll = int(20);
  if (roll === 0) {
    const [operation, risk] = pick(OPERATIONS);
    const targets = chance(0.5)
      ? []
      : [pick(["jira:issue/APP-1", "jira:project/APP", "x"])];
    return {
      toolName: "quick_script",
      nested: true,
      args: { operation, targets, risk },
    };
  }
  const toolName = pick(TOOLS);
  const path = () => pick(PATHS);
  const args = {
    read: () => ({ path: path() }),
    write: () => ({ path: path(), content: "x" }),
    edit: () => ({ path: path(), edits: [{ oldText: "a", newText: "b" }] }),
    grep: () =>
      chance(0.5)
        ? { pattern: "x", path: path() }
        : { pattern: "x", paths: [path(), path()] },
    find: () => ({ pattern: pick(["*.ts", "x"]), path: path() }),
    bash: () => ({ command: pick(COMMANDS) }),
    python_exec: () => ({ code: "print(1)" }),
    web_fetch: () => ({ url: pick(URLS) }),
    async_bash: () =>
      chance(0.5) ? { action: "list" } : { action: "stop", id: "x" },
    ask_user: () => ({ question: "q?" }),
    subagent_prompt: () => ({
      assignments: [{ name: pick(["a", "b"]), prompt: "p" }],
    }),
    subagent_stop: () => ({ names: ["a"] }),
    quick_script: () => ({
      code: pick([
        'await jira.issues.get("APP-1")',
        'await jira.issues.create({ project: "APP", summary: "s", type: "Task" })',
        'await jira.comments.delete("APP-1", "2")',
        'const k = "APP-1"; await jira.issues.get(k)',
        'await files.read("README.md")',
        'await files.write("a.txt", "x")',
        'await web.fetch("https://example.com")',
        "console.log(1)",
        "eval('1')",
      ]),
    }),
  }[toolName]();
  return { toolName, args };
};

const trustRows = [];
const results = [];
rmSync(out, { recursive: true, force: true });
for (let n = 0; n < Number(scenarios); n++) {
  const root = join(out, `s${n}`);
  const home = join(root, "home");
  const project = join(root, "project");
  for (const dir of [
    "project/src",
    "project/.hidden",
    "outside",
    "home/data/plans",
    "home/config/rule-sets",
    "project/.nerve/config",
    "home/data/conversations/c/config",
  ])
    mkdirSync(join(root, dir), { recursive: true });
  for (const file of [
    "project/src/a.ts",
    "project/README.md",
    "outside/secret.txt",
    "home/data/plans/p.md",
    "home/data/x.db",
  ])
    writeFileSync(join(root, file), "x");
  symlinkSync(join(root, "outside"), join(project, "link"));
  symlinkSync(join(project, "src"), join(project, "inner"));
  const inRoot = (value) =>
    JSON.parse(JSON.stringify(value).replaceAll("$ROOT", root));

  const selected = pick([
    "supervised",
    "supervised",
    "autonomous",
    "read_only",
    "planning",
    "custom",
  ]);
  const child = chance(0.2);
  const rows = [];
  const storage = {
    conversations: {
      get: (id) => ({
        id,
        projectId: "p",
        parentConversationId: child ? "parent" : null,
      }),
    },
    projects: { get: () => ({ id: "p", directory: project }) },
    trustedResources: {
      find: (kind, projectId, key) =>
        rows.find(
          (r) =>
            r.kind === kind &&
            r.projectId === projectId &&
            r.resourceKey === key,
        ) ?? null,
      insert: (row) => rows.push(row) && row,
      update: (id, patch) =>
        Object.assign(
          rows.find((r) => r.id === id),
          patch,
        ),
    },
  };
  const trust = new TrustedResourceService(
    storage,
    () => "2026-11-26T00:00:00.000Z",
  );
  const files = [];
  const file = (path, text, kind, projectId, trusted) => {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
    if (!trusted) return;
    const decision = {
      kind,
      projectId,
      resourceKey: path,
      name: null,
      contentDigest: overlayDigest(text),
      status: "trusted",
    };
    trust.decide(decision);
    files.push(decision);
  };
  if (selected === "custom" || chance(0.1)) {
    const set = {
      schemaVersion: 1,
      id: "custom",
      name: "Custom",
      source: "user",
      enabled: !chance(0.03),
      rules: [
        ...rules(false, 5),
        {
          id: "rest",
          enabled: true,
          priority: -1000,
          enforcement: "overridable",
          when: {},
          decision: pick(["allow", "prompt", "deny"]),
        },
      ],
    };
    file(
      join(home, "config/rule-sets/custom.json"),
      JSON.stringify(set),
      "permission_rule_set",
      null,
      !chance(0.03),
    );
  }
  if (chance(0.8))
    file(
      join(home, "config/permissions.json"),
      overlays(selected, true),
      "permissions",
      null,
      !chance(0.03),
    );
  if (chance(0.7))
    file(
      join(project, ".nerve/config/permissions.json"),
      overlays(selected, chance(0.03)),
      "permissions",
      "p",
      !chance(0.15),
    );
  if (chance(0.6))
    file(
      join(home, "data/conversations/c/config/permissions.json"),
      overlays(selected, chance(0.02)),
      "conversations",
      null,
      false,
    );

  const source = createScopedPermissionSource({
    projectMigration: new ProjectMigrationService({ home }),
    home,
    storage,
    trust,
    agents: {
      async captureEffective() {
        return {
          view: {
            status: "available",
            resolution: { settings: { permissionRuleSetId: selected } },
            sources: [],
          },
          isCurrent: () => true,
        };
      },
    },
    trustGeneration: () => trust.generation,
    requestGenerations: () => undefined,
  });
  const admit = createExecutionAdmission(source);
  const calls = [];
  for (let i = 0; i < Number(perScenario); i++) {
    const one = inRoot(call());
    let expected;
    try {
      const check = (
        await admit({
          toolCallId: "call",
          conversationId: "c",
          projectDir: project,
          origin: "model",
          toolName: one.toolName,
          args: structuredClone(one.args),
          cwd: project,
          target: one.nested ? { kind: "quick_script_nested" } : {},
        })
      ).check();
      expected =
        check.kind === "policy"
          ? { kind: "policy", supervision: check.supervision }
          : check.kind === "blocked"
            ? {
                kind: "blocked",
                diagnostics: check.request.diagnostics.map((d) => [
                  d.code,
                  d.path,
                ]),
              }
            : { kind: check.kind };
    } catch (error) {
      expected = { kind: "error", message: error.message };
    }
    calls.push({ ...one, expected });
  }
  results.push({ root, selected, child, trust: files, calls });
}
writeFileSync(join(out, "cases.json"), JSON.stringify(results));
const kinds = {};
for (const s of results)
  for (const c of s.calls) {
    const key =
      c.expected.kind === "policy"
        ? c.expected.supervision.decision
        : c.expected.kind;
    kinds[key] = (kinds[key] ?? 0) + 1;
  }
console.log(results.length, "scenarios", kinds);
