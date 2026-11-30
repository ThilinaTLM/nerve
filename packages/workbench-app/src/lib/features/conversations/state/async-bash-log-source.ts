import type {
  AsyncBash,
  AsyncBashLogsRequest,
  AsyncBashLogsResponse,
} from "@nervekit/contracts/core";
import type {
  LogLine,
  LogPage,
  LogSource,
} from "@nervekit/ui-kit/components/composites/log-view";

/** Byte budget of one `asyncBash.logs` request (the server's maximum). */
export const PAGE_BYTES = 64 * 1024;

export type AsyncBashLogSourceOptions = {
  request(
    params: Pick<AsyncBashLogsRequest, "offset" | "limit">,
  ): Promise<AsyncBashLogsResponse>;
  initialBash?: AsyncBash;
  /** Every response carries the run's current state. */
  onBash?(bash: AsyncBash): void;
};

type ByteLine = {
  /** Byte offset of the line start in the output file. */
  start: number;
  /** Byte offset after the line and its newline. */
  end: number;
  text: string;
  terminated: boolean;
};

/**
 * A background command's single output file as a `LogSource`. Cursors are byte
 * offsets of line starts, which also key the lines. A page that starts
 * mid-line drops that partial line; an unterminated last line is shown and
 * read again (same key, longer text) until it ends.
 */
export function createAsyncBashLogSource(
  options: AsyncBashLogSourceOptions,
): LogSource {
  let bash = options.initialBash;
  const read = async (offset: number | undefined, limit: number) => {
    const response = await options.request({ offset, limit });
    bash = response.bash;
    options.onBash?.(response.bash);
    return response.page;
  };

  return {
    async tail(limit) {
      const page = await read(undefined, PAGE_BYTES);
      const lines = withoutPartialFirst(
        splitLines(page.text, page.offset),
        page.offset,
      ).slice(-limit);
      return toPage(
        lines,
        page.nextOffset,
        String(afterLines(lines, page.nextOffset)),
      );
    },
    async before(cursor, limit) {
      const end = Number(cursor);
      if (end <= 0) return { lines: [], before: null, after: cursor };
      const start = Math.max(0, end - PAGE_BYTES);
      const page = await read(start, end - start);
      const lines = withoutPartialFirst(
        splitLines(page.text, page.offset).filter((line) => line.end <= end),
        page.offset,
      ).slice(-limit);
      return toPage(lines, end, cursor);
    },
    async after(cursor, limit) {
      const start = Number(cursor);
      const page = await read(start, PAGE_BYTES);
      const all = splitLines(page.text, page.offset);
      const lines = all.slice(0, limit);
      const last = lines.at(-1);
      // A full page without a newline cannot complete its line; move past it.
      const stuck =
        all.length === 1 &&
        last?.terminated === false &&
        page.nextOffset - page.offset >= PAGE_BYTES;
      if (last && stuck) last.terminated = true;
      const after =
        all.length > limit ? last!.end : afterLines(lines, page.nextOffset);
      return {
        ...toPage(lines, start, String(after)),
        // Stop when no progress is possible yet (a character still being written).
        more:
          after > start &&
          (all.length > limit || page.nextOffset < page.totalBytes),
      };
    },
    live: () => bash?.status === "running",
  };
}

/** Next read starts at the unterminated last line, so it is read again until it ends. */
function afterLines(lines: readonly ByteLine[], nextOffset: number): number {
  const last = lines.at(-1);
  return last && !last.terminated ? last.start : nextOffset;
}

function toPage(
  lines: readonly ByteLine[],
  fallbackStart: number,
  after: string,
): LogPage {
  const first = lines[0]?.start ?? fallbackStart;
  return {
    lines: lines.map(
      (line): LogLine => ({
        key: String(line.start),
        text: visibleLine(line.text),
      }),
    ),
    before: first > 0 ? String(first) : null,
    after,
  };
}

/**
 * A page that starts mid-file may start mid-line; that line is complete only
 * from the next page back. A page holding a single line keeps it as a
 * fragment of a very long line, so paging always makes progress.
 */
function withoutPartialFirst(
  lines: readonly ByteLine[],
  offset: number,
): ByteLine[] {
  return offset > 0 && lines.length > 1 ? lines.slice(1) : [...lines];
}

function splitLines(text: string, offset: number): ByteLine[] {
  const encoder = new TextEncoder();
  const parts = text.split("\n");
  const lines: ByteLine[] = [];
  let start = offset;
  parts.forEach((part, index) => {
    const terminated = index < parts.length - 1;
    if (!terminated && part === "") return;
    const end = start + encoder.encode(part).length + (terminated ? 1 : 0);
    lines.push({ start, end, text: part, terminated });
    start = end;
  });
  return lines;
}

/** A terminal shows only what follows the last carriage return of a line. */
function visibleLine(raw: string): string {
  const line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
  const carriage = line.lastIndexOf("\r");
  return carriage === -1 ? line : line.slice(carriage + 1);
}
