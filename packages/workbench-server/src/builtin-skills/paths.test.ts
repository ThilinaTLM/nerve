import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { dirname, isAbsolute, join } from "node:path";
import test from "node:test";
import { builtinSkillFilePath, resolveSkillPlaceholders } from "./index.js";

void test("resolves bundled skills but rejects unknown names and traversal", () => {
  for (const name of [
    "engineering-docs",
    "configure-nerve",
    "prompt-engineering",
  ]) {
    const path = builtinSkillFilePath(name);
    assert.ok(path);
    assert.ok(isAbsolute(path));
    assert.ok(existsSync(path));
    assert.ok(path.endsWith(`/${name}/SKILL.md`));
  }
  for (const name of [
    "unknown",
    "planning",
    "team-lead",
    "../configure-nerve",
    "",
    "/tmp/configure-nerve",
    "jira",
    "confluence",
  ]) {
    assert.equal(builtinSkillFilePath(name), undefined);
  }
});

void test("bundles supporting files beside a built-in skill", () => {
  const root = dirname(builtinSkillFilePath("engineering-docs") ?? "");
  for (const file of [
    "reference/agent-files.md",
    "reference/architecture.md",
    "reference/proposals.md",
    "scripts/doccheck.mjs",
  ]) {
    assert.ok(existsSync(join(root, file)), file);
  }
});

void test("replaces every known placeholder without adding quotes and preserves unknown ones", () => {
  assert.equal(
    resolveSkillPlaceholders(
      "Read {{skill:engineering-docs}}, {{skill:configure-nerve}}, {{skill:engineering-docs}}; {{skill:unknown}}.",
    ),
    `Read ${builtinSkillFilePath("engineering-docs")}, ${builtinSkillFilePath("configure-nerve")}, ${builtinSkillFilePath("engineering-docs")}; {{skill:unknown}}.`,
  );
});
