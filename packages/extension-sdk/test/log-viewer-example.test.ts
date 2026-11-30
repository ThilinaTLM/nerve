import assert from "node:assert/strict";
import { cp, mkdtemp, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { removeTree } from "@nervekit/test-kit";
import { buildExtension } from "../src/build.ts";

const example = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "examples",
  "log-viewer",
);

void test("log-viewer example builds with its panel, bundling the viewer", async () => {
  const root = await mkdtemp(join(tmpdir(), "nerve-logs-"));
  try {
    const folder = join(root, "log-viewer");
    await cp(example, folder, { recursive: true });
    const { manifest, distDir } = await buildExtension({ projectDir: folder });
    assert.deepEqual(
      manifest.ui?.panels?.map((panel) => panel.id),
      ["log"],
    );
    const manifestText = await readFile(join(distDir, "manifest.json"), "utf8");
    assert.match(manifestText, /demoLog/);
  } finally {
    await removeTree(root);
  }
});
