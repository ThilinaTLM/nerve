import assert from "node:assert/strict";
import { mkdir, mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { removeTree } from "@nervekit/test-kit";
import { fileSkillRefresh } from "./agent-resource-capture.js";

void test("skill names follow the files, also after a failed discovery", async (t) => {
  const root = await mkdtemp(join(tmpdir(), "nerve-skill-refresh-"));
  t.after(() => removeTree(root));
  const project = join(root, "project");
  const addSkill = async (name: string) => {
    const folder = join(project, ".nerve", "skills", name);
    await mkdir(folder, { recursive: true });
    await writeFile(
      join(folder, "SKILL.md"),
      `---\nname: ${name}\ndescription: ${name}\n---\nbody`,
    );
  };
  let names: string[] = [];
  let fail = true;
  const refresh = fileSkillRefresh(join(root, "home"), (_id, found) => {
    if (fail) throw new Error("discovery failed");
    names = found;
  });
  await addSkill("f5-first");
  await assert.rejects(refresh("p", project), /discovery failed/);
  fail = false;
  await refresh("p", project);
  assert.ok(names.includes("f5-first"));
  await addSkill("f5-second");
  await refresh("p", project);
  assert.ok(names.includes("f5-second"));
});
