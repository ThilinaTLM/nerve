import { open, stat } from "node:fs/promises";

/** One checkpoint every this many events keeps a seek at most this many lines. */
export const LOG_INDEX_STRIDE = 256;
const READ_CHUNK_BYTES = 64 * 1024;
const MAX_CACHED_INDEXES = 64;

/** One event line: its seq and the byte range of the line including its newline. */
export type LogIndexEntry = { seq: number; start: number; end: number };

/** Immutable view of an index at one instant: a consistent prefix of the file. */
export type LogIndexSnapshot = {
  /** Bytes of the file covered by complete lines. */
  bytes: number;
  count: number;
  lastSeq: number;
  reconstructed: boolean;
  /** Offset of the checkpoint for event ordinal `i * LOG_INDEX_STRIDE`. */
  offsets: readonly number[];
  seqs: readonly number[];
  checkpointCount: number;
};

/**
 * Sparse seq → byte offset index over one append-only events JSONL. It covers a
 * prefix of the file (`bytes`), is extended by the writer on append and caught
 * up lazily by streaming scans for anything it has not seen.
 */
export class LaunchLogIndex {
  bytes = 0;
  count = 0;
  lastSeq = 0;
  reconstructed = false;
  readonly seqs: number[] = [];
  readonly offsets: number[] = [];
  catchUpPromise: Promise<void> | undefined;

  /**
   * Extend an index that currently covers exactly `from` bytes with `entries`
   * and the extent `to` they (and any unparsable lines) reach. False when the
   * index is not at `from`, e.g. because a scan advanced it first.
   */
  append(
    from: number,
    entries: readonly LogIndexEntry[],
    to: number,
    reconstructed = false,
  ): boolean {
    if (from !== this.bytes) return false;
    for (const entry of entries) {
      if (this.count % LOG_INDEX_STRIDE === 0) {
        this.seqs.push(entry.seq);
        this.offsets.push(entry.start);
      }
      this.count += 1;
      this.lastSeq = entry.seq;
    }
    this.bytes = to;
    this.reconstructed ||= reconstructed;
    return true;
  }

  snapshot(): LogIndexSnapshot {
    return {
      bytes: this.bytes,
      count: this.count,
      lastSeq: this.lastSeq,
      reconstructed: this.reconstructed,
      offsets: this.offsets,
      seqs: this.seqs,
      checkpointCount: this.seqs.length,
    };
  }
}

/** Checkpoint to start a forward scan for events after (`seq`, exclusive) or from (`seq`, inclusive) a seq. */
export function seekCheckpoint(
  snapshot: LogIndexSnapshot,
  seq: number,
  inclusive: boolean,
): { offset: number; ordinal: number } {
  let low = 0;
  let high = snapshot.checkpointCount - 1;
  let found = -1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const value = snapshot.seqs[middle];
    if (inclusive ? value <= seq : value < seq) {
      found = middle;
      low = middle + 1;
    } else high = middle - 1;
  }
  return found < 0
    ? { offset: 0, ordinal: 0 }
    : { offset: snapshot.offsets[found], ordinal: found * LOG_INDEX_STRIDE };
}

export function parseLineSeq(line: Buffer): number | undefined {
  if (line.length === 0) return undefined;
  try {
    const value = JSON.parse(line.toString("utf8")) as unknown;
    if (typeof value !== "object" || value === null) return undefined;
    const { seq } = value as { seq?: unknown };
    return typeof seq === "number" && Number.isInteger(seq) ? seq : undefined;
  } catch {
    return undefined;
  }
}

/**
 * Stream complete lines in `[from, to)` forwards. The visitor gets each line
 * (without its newline) with its start offset and the offset after it; return
 * false to stop. A trailing line without a newline is not visited.
 */
export async function scanLines(
  path: string,
  from: number,
  to: number,
  visit: (line: Buffer, start: number, end: number) => boolean | void,
): Promise<void> {
  if (from >= to) return;
  const handle = await open(path, "r").catch((error: NodeJS.ErrnoException) => {
    if (error.code === "ENOENT") return undefined;
    throw error;
  });
  if (!handle) return;
  try {
    const chunk = Buffer.allocUnsafe(READ_CHUNK_BYTES);
    let position = from;
    let lineStart = from;
    let carry: Buffer = Buffer.alloc(0);
    while (position < to) {
      const length = Math.min(READ_CHUNK_BYTES, to - position);
      const { bytesRead } = await handle.read(chunk, 0, length, position);
      if (bytesRead === 0) return;
      const data =
        carry.length > 0
          ? Buffer.concat([carry, chunk.subarray(0, bytesRead)])
          : chunk.subarray(0, bytesRead);
      const dataStart = position - carry.length;
      let start = 0;
      for (;;) {
        const newline = data.indexOf(0x0a, start);
        if (newline < 0) break;
        const end = dataStart + newline + 1;
        if (visit(data.subarray(start, newline), lineStart, end) === false)
          return;
        lineStart = end;
        start = newline + 1;
      }
      // Copy: `chunk` is reused by the next read.
      carry = Buffer.from(data.subarray(start));
      position += bytesRead;
    }
  } finally {
    await handle.close();
  }
}

/** Per-launch indexes of events files, least recently used evicted. */
export class LaunchLogIndexes {
  private readonly indexes = new Map<string, LaunchLogIndex>();

  constructor(private readonly maxEntries = MAX_CACHED_INDEXES) {}

  /** Index kept current by the writer; created empty for a new file. */
  ensure(path: string): LaunchLogIndex {
    let index = this.indexes.get(path);
    if (index) this.indexes.delete(path);
    else index = new LaunchLogIndex();
    this.indexes.set(path, index);
    for (const key of this.indexes.keys()) {
      if (this.indexes.size <= this.maxEntries) break;
      if (key !== path) this.indexes.delete(key);
    }
    return index;
  }

  peek(path: string): LaunchLogIndex | undefined {
    return this.indexes.get(path);
  }

  forget(path: string): void {
    this.indexes.delete(path);
  }

  clear(): void {
    this.indexes.clear();
  }

  /** Snapshot after scanning whatever the file gained since the index last saw it. */
  async snapshot(path: string): Promise<LogIndexSnapshot> {
    const index = this.ensure(path);
    for (;;) {
      const size = await stat(path)
        .then((value) => value.size)
        .catch((error: NodeJS.ErrnoException) => {
          if (error.code === "ENOENT") return 0;
          throw error;
        });
      if (index.bytes >= size) return index.snapshot();
      const before = index.bytes;
      index.catchUpPromise ??= this.catchUp(path, index, size).finally(() => {
        index.catchUpPromise = undefined;
      });
      await index.catchUpPromise;
      // Only a partial trailing line is left: it is not visible yet.
      if (index.bytes === before) return index.snapshot();
    }
  }

  private async catchUp(
    path: string,
    index: LaunchLogIndex,
    size: number,
  ): Promise<void> {
    const from = index.bytes;
    const entries: LogIndexEntry[] = [];
    let end = from;
    let reconstructed = false;
    await scanLines(path, from, size, (line, start, lineEnd) => {
      end = lineEnd;
      const seq = parseLineSeq(line);
      if (seq === undefined) return;
      entries.push({ seq, start, end: lineEnd });
      if (line.includes('"reconstructed"')) reconstructed = true;
    });
    // The writer may have advanced the index meanwhile; the caller rescans.
    index.append(from, entries, end, reconstructed);
  }
}
