import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type {
  AsyncBash,
  AsyncBashLogsRequest,
  AsyncBashLogsResponse,
} from "@nervekit/contracts/core";
import { createAsyncBashLogSource, PAGE_BYTES } from "./async-bash-log-source";

const bash: AsyncBash = {
  id: "bash_1",
  conversationId: "conv_1",
  toolCallId: "tool_1",
  command: "make",
  workingDirectory: "/repo",
  status: "running",
  processRef: null,
  exitCode: null,
  startedAt: "2026-01-01T00:00:00.000Z",
  finishedAt: null,
};

/** Serves byte ranges of `file` like `asyncBash.logs` (ASCII content). */
function fileSource(file: { text: string; status?: AsyncBash["status"] }) {
  const requests: Array<Pick<AsyncBashLogsRequest, "offset" | "limit">> = [];
  const source = createAsyncBashLogSource({
    request: async (params) => {
      requests.push(params);
      const total = file.text.length;
      const limit = params.limit ?? PAGE_BYTES;
      const start = Math.min(
        params.offset ?? Math.max(0, total - limit),
        total,
      );
      const end = Math.min(total, start + limit);
      const response: AsyncBashLogsResponse = {
        bash: { ...bash, status: file.status ?? "running" },
        page: {
          text: file.text.slice(start, end),
          offset: start,
          nextOffset: end,
          totalBytes: total,
        },
      };
      return response;
    },
  });
  return { source, requests };
}

const texts = (page: { lines: readonly { text: string }[] }) =>
  page.lines.map((line) => line.text);
const keys = (page: { lines: readonly { key: string }[] }) =>
  page.lines.map((line) => line.key);

describe("createAsyncBashLogSource", () => {
  it("keys lines by byte offset and shows the unterminated last line", async () => {
    const { source } = fileSource({ text: "one\ntwo\nthr" });
    const tail = await source.tail(500);
    assert.deepEqual(texts(tail), ["one", "two", "thr"]);
    assert.deepEqual(keys(tail), ["0", "4", "8"]);
    assert.equal(tail.before, null);
    assert.equal(tail.after, "8", "the partial line is read again");
  });

  it("reads a growing last line again under the same key", async () => {
    const file = { text: "one\ntw" };
    const { source } = fileSource(file);
    const tail = await source.tail(500);
    file.text = "one\ntwo\nthree\n";
    const next = await source.after(tail.after, 500);
    assert.deepEqual(keys(next), ["4", "8"]);
    assert.deepEqual(texts(next), ["two", "three"]);
    assert.equal(next.after, "14");
    assert.equal(next.more, false);
  });

  it("does not ask for more while the last line is unchanged", async () => {
    const { source } = fileSource({ text: "one\npartial" });
    const page = await source.after("4", 500);
    assert.equal(page.after, "4");
    assert.equal(page.more, false);
  });

  it("drops a partial first line and pages back to complete lines", async () => {
    const line = (n: number) => `${String(n).padStart(9, "0")}\n`;
    const count = Math.ceil((PAGE_BYTES * 1.5) / 10);
    const text = Array.from({ length: count }, (_, n) => line(n)).join("");
    const { source, requests } = fileSource({ text: `x${text}` });

    const tail = await source.tail(500);
    assert.equal(tail.lines.length, 500);
    assert.equal(tail.lines.at(-1)?.text, line(count - 1).trim());
    const before = tail.before!;
    const firstKey = tail.lines[0]!.key;
    assert.equal(before, firstKey);

    const older = await source.before(before, 500);
    assert.equal(older.lines.at(-1)?.key, String(Number(before) - 10));
    assert.equal(older.lines.length, 500);
    assert.deepEqual(requests.at(-1), {
      offset: Number(before) - PAGE_BYTES,
      limit: PAGE_BYTES,
    });

    const start = await source.before("11", 500);
    assert.deepEqual(texts(start), [`x${line(0).trim()}`]);
    assert.equal(start.before, null);
  });

  it("splits catch-up reads by the line limit and continues", async () => {
    const { source } = fileSource({ text: "a\nb\nc\nd\n" });
    const first = await source.after("0", 3);
    assert.deepEqual(texts(first), ["a", "b", "c"]);
    assert.equal(first.after, "6");
    assert.equal(first.more, true);
    const second = await source.after(first.after, 3);
    assert.deepEqual(texts(second), ["d"]);
    assert.equal(second.more, false);
  });

  it("moves past a full page without a newline", async () => {
    const { source } = fileSource({ text: "y".repeat(PAGE_BYTES + 10) });
    const page = await source.after("0", 500);
    assert.equal(page.lines.length, 1);
    assert.equal(page.after, String(PAGE_BYTES));
    assert.equal(page.more, true);
  });

  it("shows what follows the last carriage return", async () => {
    const { source } = fileSource({ text: "10%\r50%\r100%\r\ndone\r\n" });
    const tail = await source.tail(500);
    assert.deepEqual(texts(tail), ["100%", "done"]);
  });

  it("is live while the command runs", async () => {
    const file: { text: string; status: AsyncBash["status"] } = {
      text: "",
      status: "running",
    };
    const { source } = fileSource(file);
    assert.equal(source.live(), false, "unknown before the first response");
    await source.tail(500);
    assert.equal(source.live(), true);
    file.status = "completed";
    await source.after("0", 500);
    assert.equal(source.live(), false);
  });
});
