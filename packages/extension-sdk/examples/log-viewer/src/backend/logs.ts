import { ExtensionError, method } from "@nervekit/extension-sdk";

/** The synthetic log: line `n` exists once `n` seconds have passed since this moment. */
const START = Date.UTC(2026, 0, 1);
const MAX_LIMIT = 1000;

type Line = { key: string; text: string; ts: string; level?: "warn" | "error" };
type Page = { lines: Line[]; before: string | null; after: string };

/** Cursors are opaque to the viewer; here they are line numbers. */
function line(n: number): Line {
  const ts = new Date(START + n * 1000).toISOString();
  const level = n % 50 === 0 ? "error" : n % 10 === 0 ? "warn" : undefined;
  return {
    key: String(n),
    ts,
    text: `request ${n} took ${(n * 37) % 900} ms`,
    ...(level && { level }),
  };
}

/** Lines `from` up to (not including) `to`, with the cursors around them. */
function page(from: number, to: number): Page {
  const lines: Line[] = [];
  for (let n = from; n < to; n++) lines.push(line(n));
  return { lines, before: from > 0 ? String(from) : null, after: String(to) };
}

/** Pure in `now`, so the log grows without state. */
export const head = (now: number) =>
  Math.max(0, Math.floor((now - START) / 1000));

export const tailPage = (limit: number, now: number) =>
  page(Math.max(0, head(now) - limit), head(now));

export const beforePage = (cursor: number, limit: number) =>
  page(Math.max(0, cursor - limit), cursor);

export const afterPage = (cursor: number, limit: number, now: number) => {
  const to = Math.min(head(now), cursor + limit);
  return { ...page(cursor, to), more: to < head(now) };
};

type Input = { cursor?: number; limit: number };

/** A script passes an options object; the frame's `backend.call` passes the same object. */
function parse(args: readonly unknown[]): Input {
  const options = (args[0] ?? {}) as { cursor?: unknown; limit?: unknown };
  const limit = Number(options.limit ?? 100);
  const cursor =
    options.cursor === undefined ? undefined : Number(options.cursor);
  if (!Number.isInteger(limit) || limit < 1 || limit > MAX_LIMIT)
    throw new ExtensionError(
      "BAD_REQUEST",
      `limit must be an integer from 1 to ${MAX_LIMIT}.`,
    );
  if (cursor !== undefined && !(Number.isInteger(cursor) && cursor >= 0))
    throw new ExtensionError(
      "BAD_REQUEST",
      "cursor must be one returned by tail, before or after.",
    );
  return { limit, ...(cursor !== undefined && { cursor }) };
}

function needCursor({ cursor }: Input): number {
  if (cursor === undefined)
    throw new ExtensionError("BAD_REQUEST", "This method needs a cursor.");
  return cursor;
}

export const tail = method({
  risk: "none",
  signature:
    "/** The newest lines, oldest first: `{ lines: { key, text, ts?, level? }[], before: string | null, after: string }`. */ tail(options: { limit: number }): Promise<unknown>",
  parse,
  run: (_session, { limit }) => tailPage(limit, Date.now()),
});

export const before = method({
  risk: "none",
  signature:
    "/** Up to `limit` lines before `cursor` (a `before` cursor of an earlier page), oldest first. */ before(options: { cursor: string; limit: number }): Promise<unknown>",
  parse,
  run: (_session, input) => beforePage(needCursor(input), input.limit),
});

export const after = method({
  risk: "none",
  signature:
    "/** Up to `limit` lines from `cursor` on (an `after` cursor); `more` says whether newer lines are already waiting. */ after(options: { cursor: string; limit: number }): Promise<unknown>",
  parse,
  run: (_session, input) =>
    afterPage(needCursor(input), input.limit, Date.now()),
});
