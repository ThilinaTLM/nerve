<script lang="ts">
import { untrack } from "svelte";
import type { AsyncBash } from "@nervekit/contracts/core";
import {
  createLogWindow,
  type LogWindow,
} from "@nervekit/ui-kit/components/composites/log-view";
import { workbenchStartupState } from "$lib/application/startup/workbench-startup-state.svelte";
import { notify } from "$lib/application/notifications/notify.svelte";
import { asyncBashDuration } from "../views/async-bash-duration";
import { requestConversation } from "$lib/application/startup/conversation-connection";
import { workspaceState } from "$lib/application/workspace/workspace-state.svelte";
import AsyncBashOutputPane from "../views/AsyncBashOutputPane.svelte";
import { createAsyncBashLogSource } from "../state/async-bash-log-source";
import { asyncBashTabs } from "../state/async-bash-tabs.svelte";

const tab = $derived(
  workspaceState.activeCenterTab?.kind === "async-bash"
    ? workspaceState.activeCenterTab
    : undefined,
);
// The window follows the command, not the tab object, which is replaced when
// the command's state changes.
const bashId = $derived(tab?.id);
const conversationId = $derived(tab?.conversationId);
let bash = $state<AsyncBash>();
let logs = $state.raw<LogWindow>();
let stopping = $state(false);
let now = $state(Date.now());
const elapsed = $derived(asyncBashDuration(bash, now));
const running = $derived(bash?.status === "running");
// Each window starts at the tail; consume older refresh signals without an
// extra request when a previously inactive tab is selected.
let handledRefreshVersion = 0;

$effect(() => {
  const id = bashId;
  const owner = conversationId;
  const initialBash = untrack(() =>
    id ? asyncBashTabs.commands[id] : undefined,
  );
  bash = initialBash;
  stopping = false;
  if (!id || !owner) {
    logs = undefined;
    return;
  }
  handledRefreshVersion = untrack(() => asyncBashTabs.refreshVersions[id] ?? 0);
  let current = true;
  const next = createLogWindow(
    createAsyncBashLogSource({
      request: (params) =>
        requestConversation("asyncBash.logs", {
          conversationId: owner,
          bashId: id,
          ...params,
        }),
      initialBash,
      onBash: (state) => {
        if (!current) return;
        bash = state;
        asyncBashTabs.commands[id] = state;
      },
    }),
  );
  logs = next;
  return () => {
    current = false;
    next.dispose();
  };
});

$effect(() => {
  const id = bashId;
  const logWindow = logs;
  if (!id || !logWindow) return;
  // Read only this run's signal; requests for inactive tabs never trigger I/O.
  const version = asyncBashTabs.refreshVersions[id] ?? 0;
  if (version === handledRefreshVersion) return;
  handledRefreshVersion = version;
  untrack(() => void logWindow.reload());
});

// The elapsed readout ticks while the command runs.
$effect(() => {
  if (!running) return;
  now = Date.now();
  const timer = setInterval(() => (now = Date.now()), 1000);
  return () => clearInterval(timer);
});

async function stop() {
  const selected = tab;
  const logWindow = logs;
  if (!selected || !logWindow || stopping) return;
  stopping = true;
  try {
    await requestConversation("asyncBash.cancel", { bashId: selected.id });
    logWindow.refresh();
  } catch (caught) {
    if (logs === logWindow)
      notify.error("Could not stop command", {
        description: caught instanceof Error ? caught.message : String(caught),
      });
  } finally {
    if (logs === logWindow) stopping = false;
  }
}
</script>

{#if tab && logs}
  {#key logs}
    <AsyncBashOutputPane
      bashId={tab.id}
      {bash}
      command={tab.command}
      {logs}
      active={workbenchStartupState.progressiveActive}
      {elapsed}
      {stopping}
      onStop={() => void stop()}
    />
  {/key}
{/if}
