import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { describe, it } from "node:test";
import { ToolExecutionError } from "../../src/execution/errors/tool-error.js";
import { executeEdit } from "../../src/execution/filesystem/edit.js";
import { createTempProject } from "../support/project-fixtures.js";

async function rejectsWithCode(
  promise: Promise<unknown>,
  code: string,
): Promise<ToolExecutionError> {
  try {
    await promise;
  } catch (error) {
    assert.ok(error instanceof ToolExecutionError);
    assert.equal(error.code, code);
    return error;
  }
  assert.fail(`Expected ${code}`);
}

describe("edit executor", () => {
  it("refuses a file that is not valid UTF-8 and leaves it untouched", async () => {
    const project = await createTempProject();
    // Latin-1 "é" far from the edited text.
    const bytes = Buffer.concat([
      Buffer.from("alpha\n"),
      Buffer.alloc(10_000, "x"),
      Buffer.from([0x0a, 0x63, 0x61, 0x66, 0xe9, 0x0a]),
    ]);
    const file = join(project.root, "latin1.txt");
    await writeFile(file, bytes);
    const error = await rejectsWithCode(
      executeEdit(
        { path: "latin1.txt", edits: [{ oldText: "alpha", newText: "beta" }] },
        { cwd: project.root },
      ),
      "EDIT_BINARY_FILE",
    );
    assert.equal(
      error.message,
      "latin1.txt is not valid UTF-8; editing it would corrupt it.",
    );
    assert.equal(error.retryable, false);
    assert.deepEqual(error.details.operations, [
      {
        index: 0,
        type: "replace_text",
        source: "edits",
        sourceIndex: 0,
        status: "not_applied",
      },
    ]);
    assert.deepEqual(await readFile(file), bytes);
  });
  it("keeps multi-byte text, the BOM and CRLF, and reports NUL bytes as binary", async () => {
    const project = await createTempProject();
    const file = join(project.root, "utf8.txt");
    await writeFile(file, "\uFEFFcafé 😀\r\nalpha\r\n");
    await executeEdit(
      { path: "utf8.txt", edits: [{ oldText: "alpha", newText: "βήτα" }] },
      { cwd: project.root },
    );
    assert.equal(await readFile(file, "utf8"), "\uFEFFcafé 😀\r\nβήτα\r\n");

    await writeFile(join(project.root, "nul.bin"), Buffer.from([0x00, 0xe9]));
    const error = await rejectsWithCode(
      executeEdit(
        { path: "nul.bin", edits: [{ oldText: "a", newText: "b" }] },
        { cwd: project.root },
      ),
      "EDIT_BINARY_FILE",
    );
    assert.equal(error.message, "nul.bin appears to be a binary file.");
  });
  it("reports atomic failures without claiming earlier edits were applied", async () => {
    const project = await createTempProject();
    await project.write("atomic.txt", "alpha beta");
    const error = await rejectsWithCode(
      executeEdit(
        {
          path: "atomic.txt",
          edits: [
            { oldText: "alpha", newText: "ALPHA" },
            { oldText: "missing", newText: "value" },
          ],
        },
        { cwd: project.root },
      ),
      "EDIT_MATCH_NOT_FOUND",
    );
    assert.equal(error.details.appliedCount, 0);
    const operations = error.details.operations as Array<{
      status: string;
      error?: string;
    }>;
    assert.deepEqual(
      operations.map((op) => op.status),
      ["not_applied", "failed"],
    );
    assert.match(operations[1]!.error!, /not found/);
    assert.equal(
      await readFile(join(project.root, "atomic.txt"), "utf8"),
      "alpha beta",
    );
  });
  it("applies multiple unique exact edits against original content", async () => {
    const project = await createTempProject();
    await project.write("sample.txt", "alpha\nbeta\ngamma\n");

    const result = await executeEdit(
      {
        path: "sample.txt",
        edits: [
          { oldText: "alpha", newText: "ALPHA" },
          { oldText: "gamma", newText: "GAMMA" },
        ],
      },
      { cwd: project.root },
    );

    assert.equal(
      await readFile(join(project.root, "sample.txt"), "utf8"),
      "ALPHA\nbeta\nGAMMA\n",
    );
    assert.equal(result.details?.operationCount, 2);
    assert.equal(result.details?.appliedCount, 2);
    assert.deepEqual(
      (result.details?.operations as Array<{ status: string }>).map(
        (op) => op.status,
      ),
      ["applied", "applied"],
    );
    assert.equal(result.details?.firstChangedLine, 1);
    assert.match(String(result.details?.diff), /-alpha/);
    assert.equal(result.details?.dryRun, undefined);
    assert.deepEqual(
      (result.details?.operations as Array<Record<string, unknown>>).map(
        ({ source, type, matchedBy }) => ({ source, type, matchedBy }),
      ),
      [
        { source: "edits", type: "replace_text", matchedBy: "unique" },
        { source: "edits", type: "replace_text", matchedBy: "unique" },
      ],
    );
  });

  it("supports insertion and deletion through exact replacements", async () => {
    const project = await createTempProject();
    await project.write("sample.txt", "first\nremove\nlast\n");
    await executeEdit(
      {
        path: "sample.txt",
        edits: [
          { oldText: "first\n", newText: "first\ninserted\n" },
          { oldText: "remove\n", newText: "" },
        ],
      },
      { cwd: project.root },
    );
    assert.equal(
      await readFile(join(project.root, "sample.txt"), "utf8"),
      "first\ninserted\nlast\n",
    );
  });

  it("rejects missing and ambiguous exact text with actionable errors", async () => {
    const project = await createTempProject();
    await project.write("sample.txt", "same\nother\nsame\n");
    const missing = await rejectsWithCode(
      executeEdit(
        {
          path: "sample.txt",
          edits: [{ oldText: "missing", newText: "value" }],
        },
        { cwd: project.root },
      ),
      "EDIT_MATCH_NOT_FOUND",
    );
    assert.match(missing.message, /Reread the file/);

    const ambiguous = await rejectsWithCode(
      executeEdit(
        {
          path: "sample.txt",
          edits: [{ oldText: "same", newText: "value" }],
        },
        { cwd: project.root },
      ),
      "EDIT_MATCH_AMBIGUOUS",
    );
    assert.match(ambiguous.message, /matched 2 times/);
    assert.match(
      ambiguous.message,
      /match 1, line 1: same {2}\(before: other\)/,
    );
    assert.match(
      ambiguous.message,
      /match 2, line 3: same {2}\(after: other\)/,
    );
  });

  it("caps ambiguous match listings at five", async () => {
    const project = await createTempProject();
    const text = Array.from({ length: 8 }, (_, i) => `}\nend${i}`).join("\n");
    await project.write("many.txt", text);
    const error = await rejectsWithCode(
      executeEdit(
        { path: "many.txt", edits: [{ oldText: "}", newText: "x" }] },
        { cwd: project.root },
      ),
      "EDIT_MATCH_AMBIGUOUS",
    );
    assert.match(error.message, /matched 8 times/);
    assert.equal(error.message.split("\n").length, 1 + 5 + 1);
    assert.match(error.message, /… and 3 more/);
  });

  it("points at whitespace-only differences", async () => {
    const project = await createTempProject();
    await project.write("ws.txt", "a\n  const x  =  1;\n");
    const error = await rejectsWithCode(
      executeEdit(
        {
          path: "ws.txt",
          edits: [{ oldText: "const x = 1;", newText: "y" }],
        },
        { cwd: project.root },
      ),
      "EDIT_MATCH_NOT_FOUND",
    );
    assert.match(
      error.message,
      /only whitespace differs from line 2: const x {2}= {2}1;/,
    );
  });

  it("reports a missing file and already-present text plainly", async () => {
    const project = await createTempProject();
    const missing = await rejectsWithCode(
      executeEdit(
        { path: "nope.txt", edits: [{ oldText: "a", newText: "b" }] },
        { cwd: project.root },
      ),
      "EDIT_FILE_NOT_FOUND",
    );
    assert.equal(
      missing.message,
      "file not found: nope.txt. Use write to create it.",
    );
    await project.write("same.txt", "a\n");
    const same = await rejectsWithCode(
      executeEdit(
        { path: "same.txt", edits: [{ oldText: "a", newText: "a" }] },
        { cwd: project.root },
      ),
      "EDIT_NO_CHANGE",
    );
    assert.match(same.message, /already contains this text/);
  });

  it("states replacement count and new-file line ranges", async () => {
    const project = await createTempProject();
    await project.write("r.txt", "1\n2\n3\n4\n5\n6\n7\n8\n");
    const result = await executeEdit(
      {
        path: "r.txt",
        edits: [
          { oldText: "2\n", newText: "two\nextra\nmore\n" },
          { oldText: "7", newText: "seven" },
        ],
      },
      { cwd: project.root },
    );
    assert.equal(
      result.content,
      "Edited r.txt: 2 replacements, lines 2-4 and 9.",
    );
    const single = await executeEdit(
      { path: "r.txt", edits: [{ oldText: "1", newText: "one" }] },
      { cwd: project.root },
    );
    assert.equal(single.content, "Edited r.txt: 1 replacement, line 1.");
  });

  it("rejects overlapping edits before writing", async () => {
    const project = await createTempProject();
    const path = await project.write("sample.txt", "abcdef\n");
    await rejectsWithCode(
      executeEdit(
        {
          path: "sample.txt",
          edits: [
            { oldText: "abcd", newText: "one" },
            { oldText: "cdef", newText: "two" },
          ],
        },
        { cwd: project.root },
      ),
      "EDIT_OVERLAP",
    );
    assert.equal(await readFile(path, "utf8"), "abcdef\n");
  });

  it("rejects no-op edits", async () => {
    const project = await createTempProject();
    await project.write("sample.txt", "same\n");
    await rejectsWithCode(
      executeEdit(
        {
          path: "sample.txt",
          edits: [{ oldText: "same", newText: "same" }],
        },
        { cwd: project.root },
      ),
      "EDIT_NO_CHANGE",
    );
  });

  it("rejects empty arrays and legacy fields", async () => {
    const project = await createTempProject();
    await project.write("sample.txt", "value\n");
    await rejectsWithCode(
      executeEdit({ path: "sample.txt", edits: [] }, { cwd: project.root }),
      "EDIT_ARGUMENT_INVALID",
    );
    await rejectsWithCode(
      executeEdit(
        {
          path: "sample.txt",
          replacements: [{ oldText: "value", newText: "VALUE" }],
        },
        { cwd: project.root },
      ),
      "EDIT_ARGUMENT_INVALID",
    );
  });

  it("rejects binary files", async () => {
    const project = await createTempProject();
    await project.write("sample.bin", "abc\0def");
    await rejectsWithCode(
      executeEdit(
        {
          path: "sample.bin",
          edits: [{ oldText: "abc", newText: "ABC" }],
        },
        { cwd: project.root },
      ),
      "EDIT_BINARY_FILE",
    );
  });

  it("preserves UTF-8 BOM and CRLF endings", async () => {
    const project = await createTempProject();
    const path = await project.write("sample.txt", "\uFEFFone\r\ntwo\r\n");
    await executeEdit(
      {
        path: "sample.txt",
        edits: [{ oldText: "one\ntwo", newText: "ONE\nTWO" }],
      },
      { cwd: project.root },
    );
    assert.equal(await readFile(path, "utf8"), "\uFEFFONE\r\nTWO\r\n");
  });
});
