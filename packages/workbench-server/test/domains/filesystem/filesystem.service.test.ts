import assert from "node:assert/strict";
import { makeTempDir, removeTree } from "@nervekit/test-kit";
import {
  mkdir,
  mkdtemp,
  readFile,
  stat,
  symlink,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { describe, it } from "node:test";
import { ApplicationError } from "../../../src/core/application-error.js";
import {
  createProjectEntry,
  directoryListing,
  fileContent,
  MAX_EDITABLE_FILE_BYTES,
  normalizeIncomingFilePath,
  projectDirectoryEntries,
  saveFileContent,
  saveAttachment,
} from "../../../src/domains/filesystem/filesystem.service.js";

describe("filesystem application service", () => {
  it("normalizes project-relative and file URL paths", () => {
    assert.equal(
      normalizeIncomingFilePath("/workspace", "src/main.ts", "linux"),
      "/workspace/src/main.ts",
    );
    assert.equal(
      normalizeIncomingFilePath(
        "/workspace",
        "file:///tmp/example.ts",
        "linux",
      ),
      "/tmp/example.ts",
    );
  });

  it("lists directory signals and honors hidden filtering", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-filesystem-service-"));
    await Promise.all([
      mkdir(join(root, "visible")),
      mkdir(join(root, ".hidden")),
      mkdir(join(root, ".git")),
      writeFile(join(root, "package.json"), "{}"),
    ]);
    const visible = await directoryListing(root, false);
    assert.deepEqual(
      visible.entries.map((entry) => entry.name),
      ["visible"],
    );
    assert.deepEqual(visible.signals, ["git", "package"]);
    const all = await directoryListing(root, true);
    assert.deepEqual(
      all.entries.map((entry) => entry.name),
      [".git", ".hidden", "visible"],
    );
  });

  it("creates project files and folders without overwriting or escaping", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-project-create-"));
    const outside = await mkdtemp(join(tmpdir(), "nerve-project-outside-"));
    try {
      await mkdir(join(root, "src"));
      await symlink(
        outside,
        join(root, "linked"),
        process.platform === "win32" ? "junction" : "dir",
      );
      const lookup = () => root;

      const file = await createProjectEntry(
        {
          projectId: "project",
          parentPath: "src",
          name: "index.ts",
          kind: "file",
        },
        lookup,
      );
      assert.deepEqual(file.entry, {
        name: "index.ts",
        path: "src/index.ts",
        kind: "file",
        symlink: false,
      });
      const folder = await createProjectEntry(
        { projectId: "project", name: "docs", kind: "directory" },
        lookup,
      );
      assert.equal(folder.entry.path, "docs");

      await assert.rejects(
        createProjectEntry(
          { projectId: "project", name: "docs", kind: "directory" },
          lookup,
        ),
      );
      for (const name of ["../escape", "nested/name", "nested\\name", "."]) {
        await assert.rejects(
          createProjectEntry(
            { projectId: "project", name, kind: "file" },
            lookup,
          ),
          /single path segment/,
        );
      }
      await assert.rejects(
        createProjectEntry(
          {
            projectId: "project",
            parentPath: "../outside",
            name: "escape.txt",
            kind: "file",
          },
          lookup,
        ),
      );
      await assert.rejects(
        createProjectEntry(
          {
            projectId: "project",
            parentPath: "missing",
            name: "file.txt",
            kind: "file",
          },
          lookup,
        ),
      );
      await assert.rejects(
        createProjectEntry(
          {
            projectId: "project",
            parentPath: "linked",
            name: "escape.txt",
            kind: "file",
          },
          lookup,
        ),
        /symbolic link/,
      );
    } finally {
      await Promise.all([removeTree(root), removeTree(outside)]);
    }
  });

  it("lists all project entries lazily with stable pagination", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-project-entries-"));
    try {
      await Promise.all([
        mkdir(join(root, "node_modules")),
        mkdir(join(root, ".git")),
        mkdir(join(root, "src")),
      ]);
      await Promise.all([
        writeFile(join(root, ".env"), "secret"),
        writeFile(join(root, "file10.ts"), ""),
        writeFile(join(root, "file2.ts"), ""),
        writeFile(join(root, "src", "nested.ts"), ""),
      ]);

      const lookup = () => root;
      const first = await projectDirectoryEntries(
        { projectId: "project", limit: 3 },
        lookup,
      );
      assert.deepEqual(
        first.entries.map((entry) => entry.name),
        [".git", "node_modules", "src"],
      );
      assert.ok(first.nextCursor);
      const second = await projectDirectoryEntries(
        { projectId: "project", limit: 3, cursor: first.nextCursor },
        lookup,
      );
      assert.deepEqual(
        [...first.entries, ...second.entries].map((entry) => entry.name),
        [".git", "node_modules", "src", ".env", "file2.ts", "file10.ts"],
      );
      assert.equal(second.nextCursor, undefined);

      const nested = await projectDirectoryEntries(
        { projectId: "project", path: "src" },
        lookup,
      );
      assert.deepEqual(
        nested.entries.map((entry) => entry.path),
        ["src/nested.ts"],
      );
    } finally {
      await removeTree(root);
    }
  });

  it("rejects unsafe project paths and stale cursors", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-project-paths-"));
    const lookup = () => root;
    try {
      await assert.rejects(
        projectDirectoryEntries(
          { projectId: "project", path: "../other" },
          lookup,
        ),
        /invalid segment|escapes/i,
      );
      await assert.rejects(
        projectDirectoryEntries({ projectId: "project", path: root }, lookup),
        /relative/i,
      );
      await assert.rejects(
        projectDirectoryEntries(
          { projectId: "project", cursor: "not-a-cursor" },
          lookup,
        ),
        /cursor/i,
      );
    } finally {
      await removeTree(root);
    }
  });

  it("shows links but does not classify links that escape the project", async (t) => {
    const root = await mkdtemp(join(tmpdir(), "nerve-project-links-"));
    const outside = await mkdtemp(join(tmpdir(), "nerve-project-outside-"));
    try {
      await Promise.all([
        writeFile(join(root, "target.txt"), "target"),
        writeFile(join(outside, "outside.txt"), "outside"),
      ]);
      try {
        await Promise.all([
          symlink(join(root, "target.txt"), join(root, "inside-link")),
          symlink(join(outside, "outside.txt"), join(root, "outside-link")),
          symlink(join(root, "missing"), join(root, "broken-link")),
        ]);
      } catch (error) {
        if (
          process.platform === "win32" &&
          (error as NodeJS.ErrnoException).code === "EPERM"
        ) {
          t.skip("Windows file symlinks require Developer Mode or elevation.");
          return;
        }
        throw error;
      }
      const result = await projectDirectoryEntries(
        { projectId: "project" },
        () => root,
      );
      const entries = Object.fromEntries(
        result.entries.map((entry) => [entry.name, entry]),
      );
      // `ignored` is only reported by the native listing.
      const insideLink = entries["inside-link"];
      assert.deepEqual(insideLink, {
        name: "inside-link",
        path: "inside-link",
        kind: "file",
        symlink: true,
        ignored: insideLink?.ignored,
      });
      assert.equal(entries["outside-link"]?.kind, "other");
      assert.equal(entries["broken-link"]?.kind, "other");
    } finally {
      await Promise.all([removeTree(root), removeTree(outside)]);
    }
  });

  it("reads project files through an injected project-directory lookup", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-filesystem-read-"));
    await writeFile(join(root, "hello.txt"), "hello\nworld");
    const result = await fileContent(
      { projectId: "proj_test", path: "hello.txt" },
      () => root,
    );
    assert.equal(result.type, "text");
    assert.equal(result.text, "hello\nworld");
    assert.equal(result.relativePath, "hello.txt");
    assert.equal(result.editable, true);
  });

  it("returns metadata only for video and audio files", async (t) => {
    const root = await makeTempDir(t);
    await writeFile(join(root, "clip.MP4"), "not really a video");
    const result = await fileContent(
      { projectId: "proj_test", path: "clip.MP4" },
      () => root,
    );
    assert.equal(result.type, "video");
    assert.equal(result.mimeType, "video/mp4");
    assert.equal(result.size, 18);
    assert.equal(result.binary, false);
    assert.equal(result.editable, false);
    assert.equal("dataBase64" in result, false);
  });

  it("recognizes HTM files as editable text", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-filesystem-html-"));
    try {
      await writeFile(join(root, "demo.HTM"), "<html></html>");
      const result = await fileContent(
        { projectId: "proj_test", path: "demo.HTM" },
        () => root,
      );
      assert.equal(result.type, "text");
      assert.equal(result.editable, true);
    } finally {
      await removeTree(root);
    }
  });

  it("serves SVG as editable text so the client can render and edit it", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-filesystem-svg-"));
    try {
      const markup = '<svg xmlns="http://www.w3.org/2000/svg"/>';
      await writeFile(join(root, "icon.svg"), markup);
      const result = await fileContent(
        { projectId: "proj_test", path: "icon.svg" },
        () => root,
      );
      assert.equal(result.type, "text");
      assert.equal(result.editable, true);
      assert.equal(result.text, markup);
    } finally {
      await removeTree(root);
    }
  });

  it("saves project text files and rejects stale or unsafe writes", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-filesystem-save-"));
    const outside = await mkdtemp(join(tmpdir(), "nerve-filesystem-outside-"));
    const path = join(root, "hello.txt");
    try {
      await writeFile(path, "before", { mode: 0o640 });
      const loaded = await fileContent(
        { projectId: "project", path: "hello.txt" },
        () => root,
      );
      assert.ok(loaded.revision);
      const saved = await saveFileContent(
        {
          projectId: "project",
          path: "hello.txt",
          text: "after\n",
          expectedRevision: loaded.revision,
        },
        () => root,
      );
      assert.equal(await readFile(path, "utf8"), "after\n");
      assert.equal(saved.text, "after\n");
      if (process.platform !== "win32") {
        assert.equal((await stat(path)).mode & 0o777, 0o640);
      }

      await assert.rejects(
        saveFileContent(
          {
            projectId: "project",
            path: "hello.txt",
            text: "stale",
            expectedRevision: loaded.revision,
          },
          () => root,
        ),
        (error) =>
          error instanceof ApplicationError &&
          error.status === 409 &&
          error.code === "FILE_REVISION_CONFLICT",
      );
      const concurrentBase = await fileContent(
        { projectId: "project", path: "hello.txt" },
        () => root,
      );
      assert.ok(concurrentBase.revision);
      const concurrent = await Promise.allSettled([
        saveFileContent(
          {
            projectId: "project",
            path: "hello.txt",
            text: "first",
            expectedRevision: concurrentBase.revision,
          },
          () => root,
        ),
        saveFileContent(
          {
            projectId: "project",
            path: "hello.txt",
            text: "second",
            expectedRevision: concurrentBase.revision,
          },
          () => root,
        ),
      ]);
      assert.deepEqual(concurrent.map((result) => result.status).sort(), [
        "fulfilled",
        "rejected",
      ]);

      await writeFile(join(root, "binary.dat"), Buffer.from([0, 1, 2]));
      const binary = await fileContent(
        { projectId: "project", path: "binary.dat" },
        () => root,
      );
      assert.equal(binary.editable, false);
      await assert.rejects(
        saveFileContent(
          {
            projectId: "project",
            path: "binary.dat",
            text: "text",
            expectedRevision: saved.revision!,
          },
          () => root,
        ),
        /binary|UTF-8/i,
      );
      await assert.rejects(
        saveFileContent(
          {
            projectId: "project",
            path: "hello.txt",
            text: "é".repeat(MAX_EDITABLE_FILE_BYTES),
            expectedRevision: saved.revision!,
          },
          () => root,
        ),
        /edit limit/i,
      );
      await assert.rejects(
        saveFileContent(
          {
            projectId: "project",
            path: join(outside, "escape.txt"),
            text: "escape",
            expectedRevision: "0".repeat(64),
          },
          () => root,
        ),
        /escapes the project/i,
      );
    } finally {
      await Promise.all([removeTree(root), removeTree(outside)]);
    }
  });
});

describe("attachment uploads", () => {
  it("stores arbitrary bytes, images and empty files with short private names", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-attachments-"));
    try {
      const bytes = Buffer.from([0, 255, 1, 2]);
      const request = {
        name: "../../Report.PDF",
        type: "application/pdf",
        dataBase64: bytes.toString("base64"),
      };
      const a = await saveAttachment(request, root);
      assert.match(basename(a.path), /^report-\d{8}T\d{6}Z\.pdf$/);
      assert.ok(a.path.startsWith(root + "/"));
      assert.deepEqual(await readFile(a.path), bytes);
      if (process.platform !== "win32")
        assert.equal((await stat(a.path)).mode & 0o777, 0o600);
      const image = await saveAttachment(
        {
          name: "pasted",
          type: "image/png",
          dataBase64: bytes.toString("base64"),
        },
        root,
      );
      assert.match(basename(image.path), /^pasted-\d{8}T\d{6}Z\.png$/);
      const empty = await saveAttachment(
        { name: "empty.txt", type: "", dataBase64: "" },
        root,
      );
      assert.equal((await stat(empty.path)).size, 0);
    } finally {
      await removeTree(root);
    }
  });

  it("retries same-second name collisions with numeric suffixes without overwriting", async (t) => {
    t.mock.timers.enable({
      apis: ["Date"],
      now: new Date("2026-10-19T13:56:51Z"),
    });
    const root = await mkdtemp(join(tmpdir(), "nerve-attachments-"));
    try {
      const request = {
        name: "image.png",
        type: "image/png",
        dataBase64: Buffer.from("original").toString("base64"),
      };
      const first = await saveAttachment(request, root);
      assert.equal(basename(first.path), "image-20261019T135651Z.png");
      const contents = ["second", "third"];
      const next = await Promise.all(
        contents.map((content) =>
          saveAttachment(
            { ...request, dataBase64: Buffer.from(content).toString("base64") },
            root,
          ),
        ),
      );
      assert.deepEqual(next.map((file) => basename(file.path)).sort(), [
        "image-20261019T135651Z-2.png",
        "image-20261019T135651Z-3.png",
      ]);
      assert.equal(await readFile(first.path, "utf8"), "original");
      for (const [index, file] of next.entries()) {
        assert.equal(await readFile(file.path, "utf8"), contents[index]);
        if (process.platform !== "win32")
          assert.equal((await stat(file.path)).mode & 0o777, 0o600);
      }
    } finally {
      await removeTree(root);
    }
  });

  it("bounds collision retries and reports a clear error without overwriting", async (t) => {
    t.mock.timers.enable({
      apis: ["Date"],
      now: new Date("2026-10-19T13:56:51Z"),
    });
    const root = await mkdtemp(join(tmpdir(), "nerve-attachments-"));
    try {
      const request = {
        name: "file.txt",
        type: "text/plain",
        dataBase64: Buffer.from("original").toString("base64"),
      };
      const first = await saveAttachment(request, root);
      const stem = first.path.slice(0, -4);
      await Promise.all(
        Array.from({ length: 99 }, (_, i) =>
          writeFile(`${stem}-${i + 2}.txt`, "existing", { flag: "wx" }),
        ),
      );
      await assert.rejects(
        saveAttachment(request, root),
        (error: unknown) =>
          error instanceof ApplicationError &&
          error.code === "ATTACHMENT_NAME_COLLISION" &&
          /Try again/.test(error.message),
      );
      assert.equal(await readFile(first.path, "utf8"), "original");
      assert.equal(await readFile(`${stem}-100.txt`, "utf8"), "existing");
    } finally {
      await removeTree(root);
    }
  });

  it("rejects malformed and oversized uploads before writing", async () => {
    const root = await mkdtemp(join(tmpdir(), "nerve-attachments-"));
    try {
      for (const dataBase64 of ["not base64!", "a===", "AAAA\n"]) {
        await assert.rejects(
          saveAttachment({ dataBase64 }, root),
          (error: unknown) =>
            error instanceof ApplicationError &&
            error.code === "INVALID_ATTACHMENT",
        );
      }
      const oversized = Buffer.alloc(20 * 1024 * 1024 + 1).toString("base64");
      await assert.rejects(
        saveAttachment({ dataBase64: oversized }, root),
        (error: unknown) =>
          error instanceof ApplicationError &&
          error.status === 413 &&
          /20 MiB/.test(error.message),
      );
    } finally {
      await removeTree(root);
    }
  });
});
