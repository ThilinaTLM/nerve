<script lang="ts">
import Terminal from "@lucide/svelte/icons/terminal";
import type { LaunchRecord } from "@nervekit/contracts/launches";
import {
  LogView,
  type LogWindow,
} from "@nervekit/ui-kit/components/composites/log-view";
import LaunchRunDock from "./LaunchRunDock.svelte";

type Props = {
  launch?: Pick<LaunchRecord, "id" | "command" | "status" | "startedAt">;
  /** Output window of `launch`, owned by the host. */
  logs?: LogWindow;
  /** Keeps the output live; false pauses it (startup, hidden pane). */
  active?: boolean;
  siblingRuns?: readonly LaunchRecord[];
  canRestart?: boolean;
  canCancel?: boolean;
  onSelectRun?: (launchId: string) => void | Promise<void>;
  onRestartRun?: (launchId: string) => void | Promise<void>;
  onCancelRun?: (launchId: string) => void | Promise<void>;
  onForceKillRun?: (launchId: string) => void | Promise<void>;
  onCleanupRuns?: (launchIds: readonly string[]) => void | Promise<void>;
};

let {
  launch,
  logs,
  active = true,
  siblingRuns = [],
  canRestart = true,
  canCancel = true,
  onSelectRun,
  onRestartRun,
  onCancelRun,
  onForceKillRun,
  onCleanupRuns,
}: Props = $props();
</script>

<section class="flex h-full min-h-0 flex-col bg-background">
  {#if launch}
    <div class="relative min-h-0 flex-1">
      {#if logs}
        {#key logs}
          <LogView
            {logs}
            {active}
            scopeKey={`launch:${launch.id}`}
            ariaLabel="Launch output"
            emptyLabel="No logs captured."
            command={launch.command}
          >
            {#snippet topEnd()}
              <LaunchRunDock
                {launch}
                runs={siblingRuns}
                {canRestart}
                {canCancel}
                {onSelectRun}
                {onRestartRun}
                {onCancelRun}
                {onForceKillRun}
                {onCleanupRuns}
              />
            {/snippet}
          </LogView>
        {/key}
      {/if}
    </div>
  {:else}
    <div
      class="grid min-h-full place-content-center gap-1 text-center text-muted-foreground"
    >
      <Terminal class="mx-auto size-7 text-primary" strokeWidth={1.7} />
      <p class="mt-1 text-foreground">Launch not found.</p>
      <span class="text-ui">
        The launch may have been removed or is no longer available.
      </span>
    </div>
  {/if}
</section>
