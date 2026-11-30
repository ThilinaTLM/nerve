import type { LaunchLogEvent } from "@nervekit/contracts/launches";
import { SerialQueue } from "@nervekit/primitives";
import { mkdir, open, type FileHandle } from "node:fs/promises";
import { dirname } from "node:path";
import type { LogIndexEntry, LaunchLogIndexes } from "./launch-log-index.js";

type OpenFile = { handle: FileHandle; size: number };

export type LaunchLogFiles = {
  stdoutPath: string;
  stderrPath: string;
  combinedPath?: string;
  logsPath: string;
};

/**
 * Appends one running launch's output through long-lived handles, without a
 * sync per chunk: raw stream bytes, then the combined file, then the JSONL
 * rows, so an index row never points at bytes that were not written yet.
 * `close()` syncs and releases the handles; a later append reopens them.
 */
export class LaunchLogWriter {
  private readonly files = new Map<string, OpenFile>();
  private readonly queue = new SerialQueue();

  constructor(
    private readonly paths: LaunchLogFiles,
    private readonly indexes: LaunchLogIndexes,
  ) {}

  appendOutput(stream: "stdout" | "stderr", bytes: Buffer): Promise<void> {
    return this.queue.run(async () => {
      await this.write(
        stream === "stdout" ? this.paths.stdoutPath : this.paths.stderrPath,
        bytes,
      );
      if (this.paths.combinedPath)
        await this.write(
          this.paths.combinedPath,
          Buffer.concat([
            Buffer.from(`[${stream}]\n`, "utf8"),
            bytes,
            bytes.at(-1) === 0x0a ? Buffer.alloc(0) : Buffer.from("\n"),
          ]),
        );
    });
  }

  appendEvents(events: readonly LaunchLogEvent[]): Promise<void> {
    if (events.length === 0) return Promise.resolve();
    return this.queue.run(async () => {
      const lines = events.map((event) =>
        Buffer.from(`${JSON.stringify(event)}\n`, "utf8"),
      );
      const start = await this.write(this.paths.logsPath, Buffer.concat(lines));
      let position = start;
      const entries: LogIndexEntry[] = events.map((event, index) => {
        const entry = {
          seq: event.seq,
          start: position,
          end: position + lines[index].byteLength,
        };
        position = entry.end;
        return entry;
      });
      // Keeps the index current; if it is behind (not yet built for this
      // file) the next query catches it up by scanning.
      this.indexes.ensure(this.paths.logsPath).append(start, entries, position);
    });
  }

  /** Sync every open file and release the handles. */
  close(): Promise<void> {
    return this.queue.run(async () => {
      const opened = [...this.files.values()];
      this.files.clear();
      await Promise.allSettled(
        opened.map(async ({ handle }) => {
          try {
            await handle.sync();
          } finally {
            await handle.close();
          }
        }),
      );
    });
  }

  /** Appends and returns the offset the bytes start at. */
  private async write(path: string, bytes: Buffer): Promise<number> {
    const file = await this.file(path);
    const start = file.size;
    try {
      const { bytesWritten } = await file.handle.write(bytes);
      file.size += bytesWritten;
      if (bytesWritten !== bytes.byteLength)
        throw new Error(`Short write to ${path}`);
    } catch (error) {
      // Offsets are unknown after a failed write; reopen on the next append.
      this.files.delete(path);
      await file.handle.close().catch(() => undefined);
      throw error;
    }
    return start;
  }

  private async file(path: string): Promise<OpenFile> {
    const existing = this.files.get(path);
    if (existing) return existing;
    await mkdir(dirname(path), { recursive: true, mode: 0o700 });
    const handle = await open(path, "a", 0o600);
    const file = { handle, size: (await handle.stat()).size };
    this.files.set(path, file);
    return file;
  }
}
