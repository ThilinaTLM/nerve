import assert from "node:assert/strict";
import {
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  realpath,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { removeTree } from "@nervekit/test-kit";
import { trashProjectEntries } from "./project-entry-mutations.js";
import {
  buildTrashCommand,
  buildTrashInfo,
  trashIntoXdgDirectory,
  xdgTrashDirectory,
} from "./os-trash.js";

void test("platform commands carry the paths without shell interpolation", () => {
  const linux = buildTrashCommand("linux", ["/a b/c", "/d"]);
  assert.deepEqual(linux?.args, ["trash", "--", "/a b/c", "/d"]);
  const mac = buildTrashCommand("darwin", ["/a'b"]);
  assert.equal(mac?.command, "osascript");
  assert.equal(mac?.args.at(-1), "/a'b");
  const windows = buildTrashCommand("win32", ["C:\\a b", "C:\\d"]);
  assert.equal(windows?.command, "powershell.exe");
  assert.deepEqual(JSON.parse(windows?.env?.NERVE_TRASH_PATHS ?? ""), [
    "C:\\a b",
    "C:\\d",
  ]);
  assert.ok(windows?.args.join(" ").includes("SendToRecycleBin"));
  assert.equal(buildTrashCommand("freebsd", ["/a"]), undefined);
});

void test("trashinfo encodes the path and uses local time", () => {
  const info = buildTrashInfo("/p/a b/é.txt", new Date(2026, 0, 2, 3, 4, 5));
  assert.equal(
    info,
    "[Trash Info]\nPath=/p/a%20b/%C3%A9.txt\nDeletionDate=2026-01-02T03:04:05\n",
  );
  assert.equal(
    xdgTrashDirectory({ XDG_DATA_HOME: "/x" }, "/home/u"),
    "/x/Trash",
  );
  assert.equal(xdgTrashDirectory({}, "/home/u"), "/home/u/.local/share/Trash");
});

void test("xdg fallback moves entries and avoids name collisions", async () => {
  const root = await mkdtemp(join(tmpdir(), "os-trash-"));
  try {
    const trash = join(root, "Trash");
    await mkdir(join(root, "one"));
    await mkdir(join(root, "two"));
    await writeFile(join(root, "one", "f.txt"), "1");
    await writeFile(join(root, "two", "f.txt"), "2");
    await trashIntoXdgDirectory([join(root, "one", "f.txt")], trash);
    await trashIntoXdgDirectory([join(root, "two", "f.txt")], trash);
    assert.deepEqual((await readdir(join(trash, "files"))).sort(), [
      "f.txt",
      "f.txt.2",
    ]);
    assert.equal(await readFile(join(trash, "files", "f.txt.2"), "utf8"), "2");
    assert.match(
      await readFile(join(trash, "info", "f.txt.2.trashinfo"), "utf8"),
      /^Path=.*\/two\/f\.txt$/m,
    );
    assert.deepEqual(await readdir(join(root, "one")), []);
  } finally {
    await removeTree(root);
  }
});

void test("trashProjectEntries validates paths before trashing anything", async () => {
  const root = await mkdtemp(join(tmpdir(), "os-trash-project-"));
  try {
    await writeFile(join(root, "a.txt"), "a");
    const trashed: string[][] = [];
    const record = (paths: string[]) => {
      trashed.push(paths);
      return Promise.resolve();
    };
    const dir = () => root;
    await assert.rejects(
      trashProjectEntries(
        { projectId: "p", paths: ["a.txt", "../outside"] },
        dir,
        record,
      ),
    );
    await assert.rejects(
      trashProjectEntries({ projectId: "p", paths: [""] }, dir, record),
    );
    assert.deepEqual(trashed, []);
    const result = await trashProjectEntries(
      { projectId: "p", paths: ["a.txt", "a.txt", "missing.txt"] },
      dir,
      record,
    );
    assert.deepEqual(result, { deleted: ["a.txt"] });
    assert.equal(trashed.length, 1);
    assert.equal(trashed[0]?.[0], join(await realpath(root), "a.txt"));
  } finally {
    await removeTree(root);
  }
});
