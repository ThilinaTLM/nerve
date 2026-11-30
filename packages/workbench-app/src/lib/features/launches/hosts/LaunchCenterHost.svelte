<script lang="ts">
import { untrack } from "svelte";
import type { LogWindow } from "@nervekit/ui-kit/components/composites/log-view";
import { workbenchStartupState } from "$lib/application/startup/workbench-startup-state.svelte";
import { LaunchOutputPane } from "$lib/features/launches/views";
import { createLaunchLogWindow } from "$lib/features/launches/state/launch-log-window";
import {
  cancelSelectedLaunch,
  cleanupLaunchRuns,
  restartSelectedLaunch,
} from "$lib/features/launches/state/launches.svelte";
import { launchSelectors } from "$lib/features/launches/state/launch-selectors.svelte";
import {
  selectLaunchEntryRun,
  launchEntryKey,
} from "$lib/features/launches/state/launch-tabs.svelte";

const activeCenterLaunch = $derived(launchSelectors.activeCenterLaunch);
const activeLaunchId = $derived(activeCenterLaunch?.id);
const siblingRuns = $derived(launchSelectors.activeCenterLaunchRuns);

// The shown run's output window lives as long as this view shows that run.
let logs = $state.raw<LogWindow>();
$effect(() => {
  const launchId = activeLaunchId;
  if (!launchId) {
    logs = undefined;
    return;
  }
  const next = untrack(() => createLaunchLogWindow(launchId));
  logs = next;
  return () => next.dispose();
});
</script>

<LaunchOutputPane
  launch={activeCenterLaunch}
  {logs}
  active={workbenchStartupState.progressiveActive}
  {siblingRuns}
  onSelectRun={(launchId) =>
    activeCenterLaunch
      ? selectLaunchEntryRun(launchEntryKey(activeCenterLaunch.id), launchId)
      : undefined}
  onRestartRun={(launchId) => restartSelectedLaunch(launchId)}
  onCancelRun={(launchId) => cancelSelectedLaunch(launchId)}
  onForceKillRun={(launchId) =>
    cancelSelectedLaunch(launchId, {
      signal: "SIGKILL",
      reason: "force_kill",
    })}
  onCleanupRuns={(launchIds) => cleanupLaunchRuns(launchIds)}
/>
