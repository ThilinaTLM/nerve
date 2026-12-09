import assert from "node:assert/strict";
import test from "node:test";
import {
  expectedNerveSkillNames,
  loadNerveSkills,
  resolveSkillPlaceholders,
} from "./index.js";

void test("loads the complete validated built-in Nerve skill catalog", async () => {
  const skills = await loadNerveSkills();

  assert.deepEqual(
    skills.map((skill) => skill.name),
    [...expectedNerveSkillNames],
  );
  assert.equal(new Set(skills.map((skill) => skill.name)).size, skills.length);
  for (const skill of skills) assert.match(skill.description, /^Use when /);
  const configure = skills.find((skill) => skill.name === "configure-nerve");
  assert.match(configure?.filePath ?? "", /configure-nerve[/\\]SKILL\.md$/);
  const docs = skills.find((skill) => skill.name === "engineering-docs");
  assert.ok((docs?.description.length ?? Infinity) < 200);
  assert.ok(
    !skills.some((skill) => ["planning", "team-lead"].includes(skill.name)),
  );
  assert.equal(
    resolveSkillPlaceholders("{{skill:configure-nerve}}"),
    configure?.filePath,
  );
  assert.equal(Object.isFrozen(skills), true);
});

void test("reuses the immutable catalog after the first load", async () => {
  assert.equal(await loadNerveSkills(), await loadNerveSkills());
});

void test("configure-nerve extension reference mirrors the limits and runtime API it documents", async () => {
  const { readFile } = await import("node:fs/promises");
  const { dirname, join } = await import("node:path");
  const { agentTextLimits } = await import("@nervekit/contracts/extensions");
  const skill = (await loadNerveSkills()).find(
    (candidate) => candidate.name === "configure-nerve",
  )!;
  const dir = dirname(skill.filePath);
  const manifest = await readFile(
    join(dir, "reference", "extensions", "manifest.md"),
    "utf8",
  );
  for (const limit of Object.values(agentTextLimits))
    assert.ok(
      manifest.includes(limit.toLocaleString("en-US")),
      `reference/extensions/manifest.md must state the limit ${limit}`,
    );
  // The `extensions` namespace the workflow uses.
  const guide = await readFile(
    join(dir, "reference", "extensions", "build.md"),
    "utf8",
  );
  assert.match(guide, /extensions\.reload\(/);
  assert.match(guide, /extensions\.status\(/);
});

// Built-in skills sit in sibling folders, so one may point into another with a path from its own
// directory (`../<skill>/<file>`), whether or not the other skill is enabled.
void test("built-in skills link only to files that exist in other built-in skills", async () => {
  const { readdir, readFile, stat } = await import("node:fs/promises");
  const { dirname, join } = await import("node:path");
  const skills = await loadNerveSkills();
  const names = new Set(skills.map((skill) => skill.name));
  let checked = 0;
  for (const skill of skills) {
    const dir = dirname(skill.filePath);
    const entries = await readdir(dir, {
      withFileTypes: true,
      recursive: true,
    });
    for (const entry of entries) {
      if (!entry.isFile() || !entry.name.endsWith(".md")) continue;
      const file = join(entry.parentPath, entry.name);
      const text = await readFile(file, "utf8");
      for (const [, target, path] of text.matchAll(
        /`\.\.\/([a-z0-9-]+)\/([\w./-]+)`/g,
      )) {
        assert.ok(names.has(target), `${file}: ${target} is not a built-in`);
        assert.notEqual(target, skill.name, `${file}: links to its own skill`);
        await stat(join(dir, "..", target, path)).catch(() =>
          assert.fail(`${file}: ../${target}/${path} does not exist`),
        );
        checked++;
      }
    }
  }
  assert.ok(checked >= 5, `only ${checked} links found`);
});
