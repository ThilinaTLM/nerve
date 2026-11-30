import type {
  LaunchLogEvent,
  LaunchLogQuery,
  LaunchLogQueryResponse,
  LaunchRecord,
} from "@nervekit/contracts/launches";
import { queryLaunchLogEvents } from "./launch-log-query.js";
import type { WorkbenchNoticePublisher } from "../../../infrastructure/events/index.js";
import type { PerformanceDiagnosticsPort } from "../../../core/ports/diagnostics.js";
import { LaunchLogIndexes } from "../persistence/launch-log-index.js";
import { LaunchLogWriter } from "../persistence/launch-log-writer.js";

export type LaunchLogStream = "stdout" | "stderr";

export const MAX_BUFFERED_LOG_LINE_CHARS = 256 * 1024;

export interface LaunchLogCursor {
  logSeq: number;
  lineBuffers: Record<LaunchLogStream, string>;
  rawBuffers: Record<LaunchLogStream, Buffer>;
  streamBytes: Record<LaunchLogStream, number>;
  logQueue: Promise<void>;
}

export function createLaunchLogCursor(logSeq = 0): LaunchLogCursor {
  return {
    logSeq,
    lineBuffers: { stdout: "", stderr: "" },
    rawBuffers: { stdout: Buffer.alloc(0), stderr: Buffer.alloc(0) },
    streamBytes: { stdout: 0, stderr: 0 },
    logQueue: Promise.resolve(),
  };
}

export class LaunchLogService {
  private readonly indexes = new LaunchLogIndexes();
  private readonly writers = new Map<string, LaunchLogWriter>();

  constructor(
    private readonly events: WorkbenchNoticePublisher,
    private readonly options: {
      publishOutputEvents?: boolean;
      diagnostics?: PerformanceDiagnosticsPort;
    } = {},
  ) {}

  async queryLogs(
    launch: LaunchRecord,
    query: LaunchLogQuery = {},
  ): Promise<LaunchLogQueryResponse> {
    const snapshot = await this.indexes.snapshot(launch.logsPath);
    return {
      launch,
      ...(await queryLaunchLogEvents(launch.logsPath, snapshot, query)),
      streamArtifacts: {
        stdoutPath: launch.stdoutPath,
        stderrPath: launch.stderrPath,
        eventsPath: launch.logsPath,
        ...(launch.combinedPath ? { combinedPath: launch.combinedPath } : {}),
        fidelity: snapshot.reconstructed ? "reconstructed" : "captured",
      },
    };
  }

  async captureOutput(
    record: LaunchRecord,
    cursor: LaunchLogCursor,
    stream: LaunchLogStream,
    chunk: Buffer | string,
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    const bytes = Buffer.isBuffer(chunk)
      ? Buffer.from(chunk)
      : Buffer.from(chunk, "utf8");
    const text = bytes.toString("utf8");
    const diagnostics = this.options.diagnostics;
    const startedAt = diagnostics?.enabled ? performance.now() : undefined;
    if (diagnostics?.enabled) {
      diagnostics.count("launch.outputChunk");
      diagnostics.count("launch.outputBytes", Buffer.byteLength(text));
    }
    return this.enqueue(cursor, () =>
      this.captureBoundedOutputNow(record, cursor, stream, bytes, onLog),
    ).finally(() => {
      if (startedAt !== undefined)
        diagnostics?.duration(
          "launch.outputCapture",
          performance.now() - startedAt,
        );
    });
  }

  async flushOutput(
    record: LaunchRecord,
    cursor: LaunchLogCursor,
    stream: LaunchLogStream,
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    return this.enqueue(cursor, () =>
      this.flushOutputNow(record, cursor, stream, onLog),
    );
  }

  /** Flush partial lines at the end of a run, then sync and close its files. */
  async flushOutputBuffers(
    record: LaunchRecord,
    cursor: LaunchLogCursor,
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    await this.enqueue(cursor, async () => {
      await this.flushOutputNow(record, cursor, "stdout", onLog);
      await this.flushOutputNow(record, cursor, "stderr", onLog);
    });
    await this.release(record);
  }

  async latestLogSeq(logsPath: string): Promise<number> {
    return (await this.indexes.snapshot(logsPath)).lastSeq;
  }

  /** Sync and close a launch's files and drop its index (exit, delete). */
  async release(record: LaunchRecord): Promise<void> {
    const writer = this.writers.get(record.id);
    this.writers.delete(record.id);
    await writer?.close();
    this.indexes.forget(record.logsPath);
  }

  /** Sync and close every open launch file (daemon shutdown). */
  async closeAll(): Promise<void> {
    const writers = [...this.writers.values()];
    this.writers.clear();
    await Promise.allSettled(writers.map((writer) => writer.close()));
  }

  private enqueue(
    cursor: LaunchLogCursor,
    launch: () => Promise<void>,
  ): Promise<void> {
    ensureLogCursorState(cursor);
    const queued = cursor.logQueue.catch(() => undefined).then(launch);
    cursor.logQueue = queued.catch(() => undefined);
    return queued;
  }

  private writer(record: LaunchRecord): LaunchLogWriter {
    let writer = this.writers.get(record.id);
    if (!writer) {
      writer = new LaunchLogWriter(record, this.indexes);
      this.writers.set(record.id, writer);
    }
    return writer;
  }

  private async captureBoundedOutputNow(
    record: LaunchRecord,
    cursor: LaunchLogCursor,
    stream: LaunchLogStream,
    bytes: Buffer,
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    ensureLogCursorState(cursor);
    await this.writer(record).appendOutput(stream, bytes);
    await this.captureOutputNow(record, cursor, stream, bytes, onLog);
  }

  private async captureOutputNow(
    record: LaunchRecord,
    cursor: LaunchLogCursor,
    stream: LaunchLogStream,
    chunk: Buffer,
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    const previous = cursor.rawBuffers[stream];
    const combined = Buffer.concat([previous, chunk]);
    const combinedStart = cursor.streamBytes[stream] - previous.byteLength;
    cursor.streamBytes[stream] += chunk.byteLength;
    const events: LaunchLogEvent[] = [];
    let position = 0;
    for (;;) {
      const newline = combined.indexOf(0x0a, position);
      if (newline < 0) break;
      const hasCr = newline > position && combined[newline - 1] === 0x0d;
      const contentEnd = hasCr ? newline - 1 : newline;
      const end = newline + 1;
      const event = this.createLogLine(
        cursor,
        stream,
        combined.subarray(position, contentEnd).toString("utf8"),
        {
          start: combinedStart + position,
          end: combinedStart + end,
          terminatorBytes: hasCr ? 2 : 1,
          fidelity: "captured",
        },
      );
      if (event) events.push(event);
      position = end;
    }
    cursor.rawBuffers[stream] = Buffer.from(combined.subarray(position));
    cursor.lineBuffers[stream] = cursor.rawBuffers[stream].toString("utf8");
    if (cursor.lineBuffers[stream].length > MAX_BUFFERED_LOG_LINE_CHARS) {
      const raw = cursor.rawBuffers[stream];
      const start = cursor.streamBytes[stream] - raw.byteLength;
      cursor.rawBuffers[stream] = Buffer.alloc(0);
      cursor.lineBuffers[stream] = "";
      const event = this.createLogLine(cursor, stream, raw.toString("utf8"), {
        start,
        end: cursor.streamBytes[stream],
        terminatorBytes: 0,
        fidelity: "captured",
      });
      if (event) events.push(event);
    }
    await this.persistLogLines(record, events, onLog);
  }

  private async flushOutputNow(
    record: LaunchRecord,
    cursor: LaunchLogCursor,
    stream: LaunchLogStream,
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    const raw = cursor.rawBuffers[stream];
    cursor.rawBuffers[stream] = Buffer.alloc(0);
    cursor.lineBuffers[stream] = "";
    if (raw.byteLength === 0) return;
    const event = this.createLogLine(cursor, stream, raw.toString("utf8"), {
      start: cursor.streamBytes[stream] - raw.byteLength,
      end: cursor.streamBytes[stream],
      terminatorBytes: 0,
      fidelity: "captured",
    });
    await this.persistLogLines(record, event ? [event] : [], onLog);
  }

  private createLogLine(
    cursor: LaunchLogCursor,
    stream: LaunchLogStream,
    line: string,
    raw: NonNullable<LaunchLogEvent["raw"]>,
  ): LaunchLogEvent | undefined {
    const cleaned = line.trimEnd();
    if (cleaned.length === 0) return undefined;

    cursor.logSeq += 1;
    return {
      seq: cursor.logSeq,
      ts: new Date().toISOString(),
      stream,
      level: classifyLogLevel(stream, cleaned),
      line: cleaned,
      raw,
    };
  }

  private async persistLogLines(
    record: LaunchRecord,
    events: readonly LaunchLogEvent[],
    onLog: (event: LaunchLogEvent) => Promise<void>,
  ): Promise<void> {
    if (events.length === 0) return;
    await this.writer(record).appendEvents(events);
    for (const event of events) {
      this.options.diagnostics?.count("launch.outputLine");
      if (this.options.publishOutputEvents !== false) {
        await this.events.publish("launch.output", {
          launchId: record.id,
          stream: event.stream,
          text: event.line.slice(-16_384),
        });
        this.options.diagnostics?.count("launch.outputPublication");
      }
      await onLog(event);
    }
  }
}

function ensureLogCursorState(cursor: LaunchLogCursor): void {
  cursor.lineBuffers ??= { stdout: "", stderr: "" };
  cursor.lineBuffers.stdout ??= "";
  cursor.lineBuffers.stderr ??= "";
  cursor.rawBuffers ??= { stdout: Buffer.alloc(0), stderr: Buffer.alloc(0) };
  cursor.rawBuffers.stdout ??= Buffer.alloc(0);
  cursor.rawBuffers.stderr ??= Buffer.alloc(0);
  cursor.streamBytes ??= { stdout: 0, stderr: 0 };
  cursor.streamBytes.stdout ??= 0;
  cursor.streamBytes.stderr ??= 0;
  cursor.logQueue ??= Promise.resolve();
}

const WORD_LEFT_BOUNDARY = "(?:^|[^A-Za-z0-9_-])";
const WORD_RIGHT_BOUNDARY = "(?=$|[^A-Za-z0-9_-])";
const warningPattern = new RegExp(
  `${WORD_LEFT_BOUNDARY}(warn|warning)${WORD_RIGHT_BOUNDARY}`,
  "i",
);
const stdoutErrorPattern = new RegExp(
  [
    `${WORD_LEFT_BOUNDARY}(failed|failure|exception|fatal)${WORD_RIGHT_BOUNDARY}`,
    "^\\s*(error|failed|failure|fatal)(:|\\b)",
    "^\\s*(fatal\\s+error|uncaught\\s+exception|traceback)(:|\\b)",
  ].join("|"),
  "i",
);

function classifyLogLevel(
  stream: LaunchLogStream,
  line: string,
): LaunchLogEvent["level"] {
  if (warningPattern.test(line)) return "warn";
  if (stream === "stderr") return "error";
  if (stdoutErrorPattern.test(line)) return "error";
  return "info";
}
