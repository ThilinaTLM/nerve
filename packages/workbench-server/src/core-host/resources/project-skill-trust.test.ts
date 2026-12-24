import assert from "node:assert/strict";
import { mkdir, mkdtemp, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { removeTree } from "@nervekit/test-kit";
import { digest, files } from "./project-skill-trust.js";

void test(
  "a link to a file is reviewed with its target's content, also outside the folder",
  { skip: process.platform === "win32" },
  async (t) => {
    const root = await mkdtemp(join(tmpdir(), "nerve-skill-trust-"));
    t.after(() => removeTree(root));
    const folder = join(root, "skill");
    const outside = join(root, "outside.md");
    await mkdir(folder);
    await writeFile(join(folder, "SKILL.md"), "skill");
    await writeFile(outside, "first");
    await symlink(outside, join(folder, "linked.md"));
    await symlink(join(root, "missing"), join(folder, "dangling.md"));

    const listed = await files(folder);
    assert.deepEqual(
      listed.map((file) => [file.path, file.bytes]),
      [
        ["SKILL.md", 5],
        ["linked.md", 5],
      ],
    );
    const approved = await digest(folder, listed);
    await writeFile(outside, "other");
    assert.notEqual(await digest(folder, await files(folder)), approved);
  },
);
