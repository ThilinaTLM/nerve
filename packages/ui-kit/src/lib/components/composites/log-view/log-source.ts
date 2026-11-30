/** One output line. `key` is unique and stable while the source exists. */
export type LogLine = {
  key: string;
  text: string;
  ts?: string;
  stream?: "stdout" | "stderr";
  level?: "info" | "warn" | "error";
};

/**
 * A page of consecutive lines, oldest first. Cursors are opaque to the window:
 * sequence numbers, byte offsets or provider tokens all fit.
 */
export type LogPage = {
  lines: readonly LogLine[];
  /** Cursor for the lines before this page's first line; `null`: none. */
  before: string | null;
  /** Cursor for the lines after this page's last line. */
  after: string;
  /** Older output existed but was discarded. */
  truncated?: boolean;
};

/** A page of `after`. */
export type LogAfterPage = LogPage & {
  /** More lines are already available after `after`; fetch them now. */
  more: boolean;
};

/**
 * A line-oriented log the window pages through. Each method returns at most
 * `limit` lines. A source may return a line again with the same key and new
 * text (an unterminated last line that grew); the window replaces it.
 */
export interface LogSource {
  /** The newest lines. */
  tail(limit: number): Promise<LogPage>;
  /** Lines immediately before `cursor`, newest last. */
  before(cursor: string, limit: number): Promise<LogPage>;
  /** Lines from `cursor` on. */
  after(cursor: string, limit: number): Promise<LogAfterPage>;
  /** Push hint that new lines exist. Without it the window polls. */
  subscribe?(notify: () => void): () => void;
  /** Whether the source can still grow (a running process). */
  live(): boolean;
}
