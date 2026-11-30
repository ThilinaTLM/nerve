import {
  launchLogEventSchema,
  type LaunchLogEvent,
  type LaunchLogQuery,
} from "@nervekit/contracts/launches";
import { makeTempDir } from "@nervekit/test-kit";
import assert from "node:assert/strict";
import { appendFile, mkdir, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { describe, it } from "node:test";
import { queryLaunchLogEvents } from "../../../src/domains/launches/application/launch-log-query.js";
import {
  LOG_INDEX_STRIDE,
  LaunchLogIndexes,
} from "../../../src/domains/launches/persistence/launch-log-index.js";
import { LaunchLogWriter } from "../../../src/domains/launches/persistence/launch-log-writer.js";

/** The whole-file implementation the seekable reads replaced; the semantic reference. */
function referenceQuery(
  source: readonly LaunchLogEvent[],
  query: LaunchLogQuery,
) {
  const mode = query.mode ?? "recent";
  const limit = query.limit ?? 100;
  const ordered = [...source].sort((a, b) => a.seq - b.seq);
  const latestCursor = ordered.at(-1)?.seq ?? 0;
  let matching: LaunchLogEvent[];
  if (mode === "since_cursor")
    matching = ordered.filter((event) => event.seq > (query.sinceSeq ?? 0));
  else if (mode === "errors")
    matching = ordered.filter((event) => event.level === "error");
  else if (mode === "warnings")
    matching = ordered.filter((event) => event.level === "warn");
  else if (mode === "first_failure") {
    const index = ordered.findIndex((event) => event.level === "error");
    const contextLines = query.contextLines ?? 2;
    matching =
      index < 0
        ? []
        : ordered.slice(
            Math.max(0, index - contextLines),
            index + contextLines + 1,
          );
  } else matching = [...ordered];
  if (query.contains) {
    const contains = query.contains.toLowerCase();
    matching = matching.filter((event) =>
      event.line.toLowerCase().includes(contains),
    );
  }
  if (query.regex) {
    const matcher = new RegExp(query.regex, "i");
    matching = matching.filter((event) => matcher.test(event.line));
  }
  const candidates =
    query.beforeSeq === undefined
      ? matching
      : matching.filter((event) => event.seq < query.beforeSeq!);
  const page =
    mode === "since_cursor"
      ? candidates.slice(0, limit)
      : mode === "first_failure"
        ? candidates
        : candidates.slice(-limit);
  const firstSeq = page[0]?.seq;
  const lastSeq = page.at(-1)?.seq;
  const hasMoreBefore =
    firstSeq !== undefined && matching.some((event) => event.seq < firstSeq);
  const hasMoreAfter =
    lastSeq !== undefined && matching.some((event) => event.seq > lastSeq);
  return {
    events: page,
    nextCursor:
      mode === "since_cursor"
        ? (lastSeq ?? query.sinceSeq ?? latestCursor)
        : latestCursor,
    ...(firstSeq !== undefined ? { firstSeq } : {}),
    ...(lastSeq !== undefined ? { lastSeq } : {}),
    hasMoreBefore,
    hasMoreAfter,
    ...(hasMoreBefore && firstSeq !== undefined
      ? { olderBeforeSeq: firstSeq }
      : {}),
    ...(lastSeq !== undefined ? { futureSinceSeq: lastSeq } : {}),
    originalEventCount: matching.length,
    displayedEventCount: page.length,
    omittedEventCount: Math.max(0, matching.length - page.length),
    mode,
  };
}

/** Sparse seqs (gaps) so checkpoints are searched by seq, not ordinal. */
function events(count: number): LaunchLogEvent[] {
  return Array.from({ length: count }, (_, index) => {
    const ordinal = index + 1;
    return {
      seq: ordinal * 2 - 1,
      ts: new Date(index * 1_000).toISOString(),
      stream: "stdout" as const,
      level:
        ordinal % 97 === 0
          ? ("error" as const)
          : ordinal % 31 === 0
            ? ("warn" as const)
            : ("info" as const),
      line: `line ${ordinal}`,
    };
  });
}

const encode = (rows: readonly LaunchLogEvent[]) =>
  rows.map((row) => `${JSON.stringify(row)}\n`).join("");

async function pageOf(
  indexes: LaunchLogIndexes,
  path: string,
  query: LaunchLogQuery,
) {
  return queryLaunchLogEvents(path, await indexes.snapshot(path), query);
}

function queries(count: number): LaunchLogQuery[] {
  const cursors = [
    undefined,
    0,
    1,
    2,
    3,
    511,
    512,
    513,
    1023,
    1024,
    2 * count,
    2 * count + 1,
    9_999,
  ];
  const limits = [1, 7, 100, 500];
  const result: LaunchLogQuery[] = [];
  for (const limit of limits) {
    for (const cursor of cursors) {
      result.push({ mode: "recent", limit, beforeSeq: cursor });
      result.push({ mode: "since_cursor", limit, sinceSeq: cursor });
    }
    result.push(
      { limit },
      { mode: "errors", limit },
      { mode: "warnings", limit, beforeSeq: 1500 },
      { mode: "recent", limit, contains: "LINE 9" },
      { mode: "since_cursor", limit, sinceSeq: 600, regex: "7$" },
      { mode: "errors", limit, contains: "9", beforeSeq: 1200 },
    );
  }
  for (const contextLines of [0, 2, 20])
    result.push(
      { mode: "first_failure", contextLines },
      { mode: "first_failure", contextLines, contains: "9" },
    );
  return result;
}

describe("seekable launch log queries", () => {
  it("matches the whole-file semantics across paging edges", async (t) => {
    const dir = await makeTempDir(t, "nerve-launch-query-");
    const rows = events(LOG_INDEX_STRIDE * 4 + 17);
    const path = join(dir, "events.jsonl");
    await writeFile(path, encode(rows));
    const indexes = new LaunchLogIndexes();
    for (const query of queries(rows.length))
      assert.deepEqual(
        await pageOf(indexes, path, query),
        referenceQuery(rows, query),
        JSON.stringify(query),
      );
  });

  it("serves exact page boundaries at limit and checkpoint edges", async (t) => {
    const dir = await makeTempDir(t, "nerve-launch-query-");
    for (const count of [
      1,
      LOG_INDEX_STRIDE,
      LOG_INDEX_STRIDE + 1,
      2 * LOG_INDEX_STRIDE,
    ]) {
      const rows = events(count);
      const path = join(dir, `events-${count}.jsonl`);
      await writeFile(path, encode(rows));
      const indexes = new LaunchLogIndexes();
      for (const limit of [1, count - 1, count, count + 1].filter(
        (n) => n > 0 && n <= 500,
      ))
        for (const query of [
          { mode: "recent" as const, limit },
          { mode: "since_cursor" as const, limit, sinceSeq: 0 },
        ])
          assert.deepEqual(
            await pageOf(indexes, path, query),
            referenceQuery(rows, query),
            `${count} ${JSON.stringify(query)}`,
          );
    }
  });

  it("returns empty pages for a missing or empty file", async (t) => {
    const dir = await makeTempDir(t, "nerve-launch-query-");
    const indexes = new LaunchLogIndexes();
    const empty = join(dir, "empty.jsonl");
    await writeFile(empty, "");
    for (const path of [empty, join(dir, "missing.jsonl")])
      for (const query of queries(0).slice(0, 12))
        assert.deepEqual(
          await pageOf(indexes, path, query),
          referenceQuery([], query),
        );
  });

  it("ignores a partial trailing line until it completes", async (t) => {
    const dir = await makeTempDir(t, "nerve-launch-query-");
    const rows = events(10);
    const path = join(dir, "events.jsonl");
    const lastLine = JSON.stringify(rows[9]);
    await writeFile(
      path,
      `${encode(rows.slice(0, 9))}${lastLine.slice(0, 20)}`,
    );
    const indexes = new LaunchLogIndexes();
    const partial = await pageOf(indexes, path, { limit: 100 });
    assert.deepEqual(partial, referenceQuery(rows.slice(0, 9), { limit: 100 }));
    assert.equal((await indexes.snapshot(path)).count, 9);

    await appendFile(path, `${lastLine.slice(20)}\n`);
    const complete = await pageOf(indexes, path, { limit: 100 });
    assert.deepEqual(complete, referenceQuery(rows, { limit: 100 }));
    assert.equal(complete.nextCursor, rows[9]!.seq);
  });

  it("maintains the index on append and stays consistent while appending", async (t) => {
    const dir = await makeTempDir(t, "nerve-launch-query-");
    await mkdir(dir, { recursive: true });
    const paths = {
      stdoutPath: join(dir, "stdout.txt"),
      stderrPath: join(dir, "stderr.txt"),
      combinedPath: join(dir, "combined.txt"),
      logsPath: join(dir, "events.jsonl"),
    };
    const indexes = new LaunchLogIndexes();
    const writer = new LaunchLogWriter(paths, indexes);
    const rows = events(LOG_INDEX_STRIDE * 2 + 5);
    for (let start = 0; start < rows.length; start += 100)
      await writer.appendEvents(rows.slice(start, start + 100));

    // Current without any scan: the writer extended the index itself.
    const index = indexes.peek(paths.logsPath);
    assert.equal(index?.count, rows.length);
    assert.equal(index?.lastSeq, rows.at(-1)!.seq);
    assert.equal(index?.bytes, (await stat(paths.logsPath)).size);
    assert.equal(index?.seqs.length, 3);

    for (const query of queries(rows.length))
      assert.deepEqual(
        await pageOf(indexes, paths.logsPath, query),
        referenceQuery(rows, query),
        JSON.stringify(query),
      );

    // Closing syncs and releases handles; appending afterwards reopens them.
    await writer.close();
    const more = events(rows.length + 3).slice(rows.length);
    await writer.appendEvents(more);
    await writer.close();
    const all = [...rows, ...more];
    assert.deepEqual(
      await pageOf(indexes, paths.logsPath, { limit: 500 }),
      referenceQuery(all, { limit: 500 }),
    );
  });

  it("builds an index for a finished log by streaming and returns validated events", async (t) => {
    const dir = await makeTempDir(t, "nerve-launch-query-");
    const rows = events(300);
    const path = join(dir, "events.jsonl");
    await writeFile(path, `not json\n${encode(rows)}`);
    const indexes = new LaunchLogIndexes();
    const page = await pageOf(indexes, path, { limit: 3 });
    assert.deepEqual(
      page.events.map((event) => launchLogEventSchema.parse(event).line),
      ["line 298", "line 299", "line 300"],
    );
    assert.equal((await indexes.snapshot(path)).count, 300);
  });
});
