import {
  launchLogEventSchema,
  type LaunchLogEvent,
  type LaunchLogQuery,
} from "@nervekit/contracts/launches";
import { forEachJsonLineReverse } from "../../../infrastructure/storage-bootstrap/index.js";
import {
  parseLineSeq,
  scanLines,
  seekCheckpoint,
  type LogIndexSnapshot,
} from "../persistence/launch-log-index.js";

export type LaunchLogPage = {
  events: LaunchLogEvent[];
  nextCursor: number;
  firstSeq?: number;
  lastSeq?: number;
  hasMoreBefore: boolean;
  hasMoreAfter: boolean;
  olderBeforeSeq?: number;
  futureSinceSeq?: number;
  originalEventCount: number;
  displayedEventCount: number;
  omittedEventCount: number;
  mode: string;
};

type EventFilter = (event: LaunchLogEvent) => boolean;

/**
 * Query one launch's events JSONL (append-only, ordered by seq) through its
 * index snapshot. Unfiltered `recent` pages read backwards from a seeked
 * offset and `since_cursor` pages read forwards from one, so their cost is the
 * page; filtered modes stream the file once without materializing it.
 */
export async function queryLaunchLogEvents(
  path: string,
  snapshot: LogIndexSnapshot,
  query: LaunchLogQuery = {},
): Promise<LaunchLogPage> {
  const mode = query.mode ?? "recent";
  const limit = query.limit ?? 100;
  const filter = textFilter(query);
  const context = { path, snapshot, query, mode, limit };
  if (mode === "recent" && !filter) return queryRecent(context);
  if (mode === "since_cursor" && !filter && query.beforeSeq === undefined)
    return querySince(context);
  if (mode === "first_failure") return queryFirstFailure(context, filter);
  return queryStreaming(context, filter);
}

type QueryContext = {
  path: string;
  snapshot: LogIndexSnapshot;
  query: LaunchLogQuery;
  mode: string;
  limit: number;
};

async function queryRecent(context: QueryContext): Promise<LaunchLogPage> {
  const { path, snapshot, query, limit } = context;
  const end =
    query.beforeSeq === undefined || query.beforeSeq > snapshot.lastSeq
      ? snapshot.bytes
      : await offsetOfFirstSeqAtLeast(path, snapshot, query.beforeSeq);
  const newestFirst: LaunchLogEvent[] = [];
  if (end > 0)
    await forEachJsonLineReverse(
      path,
      launchLogEventSchema,
      (event) => {
        newestFirst.push(event);
        return newestFirst.length <= limit;
      },
      end,
    );
  const events = newestFirst.slice(0, limit).reverse();
  const lastSeq = events.at(-1)?.seq;
  return buildPage(context, {
    events,
    matching: snapshot.count,
    hasMoreBefore: newestFirst.length > limit,
    hasMoreAfter: lastSeq !== undefined && lastSeq < snapshot.lastSeq,
  });
}

async function offsetOfFirstSeqAtLeast(
  path: string,
  snapshot: LogIndexSnapshot,
  seq: number,
): Promise<number> {
  const from = seekCheckpoint(snapshot, seq, false).offset;
  let found = snapshot.bytes;
  await scanLines(path, from, snapshot.bytes, (line, start) => {
    const lineSeq = parseLineSeq(line);
    if (lineSeq === undefined || lineSeq < seq) return;
    found = start;
    return false;
  });
  return found;
}

async function querySince(context: QueryContext): Promise<LaunchLogPage> {
  const { path, snapshot, query, limit } = context;
  const sinceSeq = query.sinceSeq ?? 0;
  const events: LaunchLogEvent[] = [];
  if (sinceSeq < snapshot.lastSeq) {
    const checkpoint = seekCheckpoint(snapshot, sinceSeq, true);
    let ordinal = checkpoint.ordinal;
    let firstOrdinal = ordinal;
    await scanLines(path, checkpoint.offset, snapshot.bytes, (line) => {
      const seq = parseLineSeq(line);
      if (seq === undefined) return;
      ordinal += 1;
      if (seq <= sinceSeq) return;
      const event = parseEvent(line);
      if (!event) return;
      if (events.length === 0) firstOrdinal = ordinal - 1;
      events.push(event);
      return events.length < limit;
    });
    const lastSeq = events.at(-1)?.seq;
    return buildPage(context, {
      events,
      matching: events.length === 0 ? 0 : snapshot.count - firstOrdinal,
      hasMoreBefore: false,
      hasMoreAfter: lastSeq !== undefined && lastSeq < snapshot.lastSeq,
    });
  }
  return buildPage(context, {
    events,
    matching: 0,
    hasMoreBefore: false,
    hasMoreAfter: false,
  });
}

async function queryStreaming(
  context: QueryContext,
  filter: EventFilter | undefined,
): Promise<LaunchLogPage> {
  const { path, snapshot, query, mode, limit } = context;
  const include = modeFilter(mode);
  const forward = mode === "since_cursor";
  const sinceSeq = query.sinceSeq ?? 0;
  const from = forward ? seekCheckpoint(snapshot, sinceSeq, true).offset : 0;
  const page: LaunchLogEvent[] = [];
  let matching = 0;
  let candidates = 0;
  await scanLines(path, from, snapshot.bytes, (line) => {
    const event = parseEvent(line);
    if (!event) return;
    if (forward && event.seq <= sinceSeq) return;
    if (!include(event) || (filter && !filter(event))) return;
    matching += 1;
    if (query.beforeSeq !== undefined && event.seq >= query.beforeSeq) return;
    candidates += 1;
    if (forward) {
      if (page.length < limit) page.push(event);
      return;
    }
    page.push(event);
    // Amortized trim keeps the newest `limit` without shifting per event.
    if (page.length >= limit * 2) page.splice(0, page.length - limit);
  });
  const events = forward ? page : page.slice(-limit);
  return buildPage(context, {
    events,
    matching,
    hasMoreBefore: !forward && candidates > events.length,
    hasMoreAfter: forward ? matching > events.length : matching > candidates,
  });
}

async function queryFirstFailure(
  context: QueryContext,
  filter: EventFilter | undefined,
): Promise<LaunchLogPage> {
  const { path, snapshot, query } = context;
  const contextLines = query.contextLines ?? 2;
  const before: LaunchLogEvent[] = [];
  const window: LaunchLogEvent[] = [];
  let remaining = -1;
  await scanLines(path, 0, snapshot.bytes, (line) => {
    const event = parseEvent(line);
    if (!event) return;
    if (remaining < 0) {
      if (event.level !== "error") {
        before.push(event);
        if (before.length > contextLines) before.shift();
        return;
      }
      window.push(...before, event);
      remaining = contextLines;
    } else {
      window.push(event);
      remaining -= 1;
    }
    return remaining > 0;
  });
  const matching = filter ? window.filter(filter) : window;
  const candidates =
    query.beforeSeq === undefined
      ? matching
      : matching.filter((event) => event.seq < query.beforeSeq!);
  const first = candidates[0]?.seq;
  const last = candidates.at(-1)?.seq;
  return buildPage(context, {
    events: candidates,
    matching: matching.length,
    hasMoreBefore:
      first !== undefined && matching.some((event) => event.seq < first),
    hasMoreAfter:
      last !== undefined && matching.some((event) => event.seq > last),
  });
}

function buildPage(
  context: QueryContext,
  page: {
    events: LaunchLogEvent[];
    matching: number;
    hasMoreBefore: boolean;
    hasMoreAfter: boolean;
  },
): LaunchLogPage {
  const { snapshot, query, mode } = context;
  const { events, matching, hasMoreBefore, hasMoreAfter } = page;
  const firstSeq = events[0]?.seq;
  const lastSeq = events.at(-1)?.seq;
  const nextCursor =
    mode === "since_cursor"
      ? (lastSeq ?? query.sinceSeq ?? snapshot.lastSeq)
      : snapshot.lastSeq;
  return {
    events,
    nextCursor,
    ...(firstSeq !== undefined ? { firstSeq } : {}),
    ...(lastSeq !== undefined ? { lastSeq } : {}),
    hasMoreBefore,
    hasMoreAfter,
    ...(hasMoreBefore && firstSeq !== undefined
      ? { olderBeforeSeq: firstSeq }
      : {}),
    ...(lastSeq !== undefined ? { futureSinceSeq: lastSeq } : {}),
    originalEventCount: matching,
    displayedEventCount: events.length,
    omittedEventCount: Math.max(0, matching - events.length),
    mode,
  };
}

function modeFilter(mode: string): EventFilter {
  if (mode === "errors") return (event) => event.level === "error";
  if (mode === "warnings") return (event) => event.level === "warn";
  return () => true;
}

function textFilter(query: LaunchLogQuery): EventFilter | undefined {
  const contains = query.contains?.toLowerCase();
  const matcher = query.regex ? new RegExp(query.regex, "i") : undefined;
  if (!contains && !matcher) return undefined;
  return (event) =>
    (!contains || event.line.toLowerCase().includes(contains)) &&
    (!matcher || matcher.test(event.line));
}

function parseEvent(line: Buffer): LaunchLogEvent | undefined {
  if (line.length === 0) return undefined;
  try {
    const parsed = launchLogEventSchema.safeParse(
      JSON.parse(line.toString("utf8")),
    );
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
}
