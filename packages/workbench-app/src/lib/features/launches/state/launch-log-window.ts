import {
  createLogWindow,
  type LogWindow,
} from "@nervekit/ui-kit/components/composites/log-view";
import { getLaunchLogs } from "$lib/features/launches/api/launches.api";
import {
  onEvent,
  onWorkbenchReconnect,
  type WorkbenchEvent,
} from "$lib/application/events/workbench-event-bus";
import { createLaunchLogSource } from "./launch-log-source";
import { launchState } from "./launch-state.svelte";
import { launchEntryKey } from "./launch-tabs.svelte";

/** Status changes of a run; the final ones need a last catch-up. */
const RUN_EVENTS = [
  "launch.ready",
  "launch.stop_requested",
  "launch.completed",
  "launch.failed",
  "launch.cancelled",
  "launch.timed_out",
] as const;

const refreshListeners = new Set<(entryId: string) => void>();

/** Asks the shown windows of a launch entry (tab) to catch up now. */
export function requestLaunchLogRefresh(entryId: string): void {
  for (const listener of refreshListeners) listener(entryId);
}

/**
 * A log window over one launch run, owned by the view that shows it (create
 * on mount, dispose on unmount). It catches up on the run's `launch.output`
 * events, its status changes, reconnects and explicit tab refreshes.
 */
export function createLaunchLogWindow(launchId: string): LogWindow {
  return createLogWindow(
    createLaunchLogSource(launchId, {
      query: getLaunchLogs,
      status: (id) =>
        launchState.launches.find((launch) => launch.id === id)?.status,
      watch: (id, notify) => {
        const forRun = (event: WorkbenchEvent) => {
          const data = event.data;
          const launch = data?.launch as { id?: unknown } | undefined;
          if (data?.launchId === id || launch?.id === id) notify();
        };
        const forEntry = (entryId: string) => {
          if (launchEntryKey(id) === entryId) notify();
        };
        refreshListeners.add(forEntry);
        const disposers = [
          onEvent("launch.output", forRun),
          ...RUN_EVENTS.map((type) => onEvent(type, forRun)),
          onWorkbenchReconnect(notify),
          () => refreshListeners.delete(forEntry),
        ];
        return () => {
          for (const dispose of disposers) dispose();
        };
      },
    }),
  );
}
