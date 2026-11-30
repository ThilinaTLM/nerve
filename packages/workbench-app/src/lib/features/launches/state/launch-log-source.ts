import type {
  LaunchLogEvent,
  LaunchLogQuery,
  LaunchLogQueryResponse,
  LaunchStatus,
} from "@nervekit/contracts/launches";
import type {
  LogLine,
  LogPage,
  LogSource,
} from "@nervekit/ui-kit/components/composites/log-view";

export type LaunchLogSourceDependencies = {
  query(
    launchId: string,
    query: LaunchLogQuery,
  ): Promise<LaunchLogQueryResponse>;
  /** Current status of the run; `undefined` once it is gone. */
  status(launchId: string): LaunchStatus | undefined;
  /**
   * Calls `notify` when the run may have new output: an output event or a
   * status change for this run, or a reconnect that may have dropped events.
   */
  watch(launchId: string, notify: () => void): () => void;
};

const LIVE_STATUSES: ReadonlySet<LaunchStatus> = new Set([
  "starting",
  "running",
  "ready",
  "stopping",
]);

/** A launch run's log events as a `LogSource`; cursors are event sequence numbers. */
export function createLaunchLogSource(
  launchId: string,
  dependencies: LaunchLogSourceDependencies,
): LogSource {
  const query = (input: LaunchLogQuery) => dependencies.query(launchId, input);
  return {
    async tail(limit) {
      return launchLogPage(await query({ mode: "recent", limit }));
    },
    async before(cursor, limit) {
      return launchLogPage(
        await query({ mode: "recent", beforeSeq: Number(cursor), limit }),
      );
    },
    async after(cursor, limit) {
      const response = await query({
        mode: "since_cursor",
        sinceSeq: Number(cursor),
        limit,
      });
      return { ...launchLogPage(response), more: response.hasMoreAfter };
    },
    subscribe: (notify) => dependencies.watch(launchId, notify),
    live: () => {
      const status = dependencies.status(launchId);
      return status !== undefined && LIVE_STATUSES.has(status);
    },
  };
}

function launchLogPage(response: LaunchLogQueryResponse): LogPage {
  const first = response.events[0];
  return {
    lines: response.events.map(launchLogLine),
    before:
      response.hasMoreBefore && first !== undefined ? String(first.seq) : null,
    after: String(response.nextCursor),
    ...(response.truncated ? { truncated: true } : {}),
  };
}

function launchLogLine(event: LaunchLogEvent): LogLine {
  return {
    key: String(event.seq),
    text: event.line,
    ts: event.ts,
    stream: event.stream,
    level: event.level,
  };
}
