<script lang="ts">
import Square from "@lucide/svelte/icons/square";
import type { AsyncBash } from "@nervekit/contracts/core";
import {
  FloatingToolbar,
  FloatingToolbarButton,
  FloatingToolbarGroup,
  FloatingToolbarText,
} from "@nervekit/ui-kit/components/composites/floating-toolbar";
import {
  LogView,
  type LogWindow,
} from "@nervekit/ui-kit/components/composites/log-view";
import AsyncBashStatusIcon from "./AsyncBashStatusIcon.svelte";

let {
  bashId,
  bash,
  command,
  logs,
  active = true,
  elapsed,
  stopping = false,
  onStop,
}: {
  bashId: string;
  bash?: AsyncBash;
  command?: string;
  /** Output window of the command, owned by the host. */
  logs: LogWindow;
  /** Keeps the output live; false pauses polling (startup). */
  active?: boolean;
  elapsed?: string;
  stopping?: boolean;
  onStop: () => void;
} = $props();
</script>

<section
  class="relative h-full min-h-0 bg-background"
  aria-label="Background command output"
>
  <LogView
    {logs}
    {active}
    scopeKey={`async-bash:${bashId}`}
    ariaLabel="Command output"
    command={bash?.command ?? command}
  >
    {#snippet topEnd()}
      <FloatingToolbar label="Command controls">
        <FloatingToolbarGroup>
          <FloatingToolbarText title={bash?.workingDirectory}>
            {#if bash}<AsyncBashStatusIcon status={bash.status} />{/if}
            {#if elapsed}<span>{elapsed}</span>{/if}
            {#if bash?.exitCode != null}<span>exit {bash.exitCode}</span>{/if}
          </FloatingToolbarText>
        </FloatingToolbarGroup>
        {#if bash?.status === "running"}
          <FloatingToolbarGroup>
            <FloatingToolbarButton
              label="Stop command"
              icon={Square}
              tone="destructive"
              disabled={stopping}
              onclick={onStop}
            />
          </FloatingToolbarGroup>
        {/if}
      </FloatingToolbar>
    {/snippet}
  </LogView>
</section>
