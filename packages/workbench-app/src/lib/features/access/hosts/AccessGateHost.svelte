<script lang="ts">
import { onMount, type Snippet } from "svelte";
import {
  accessGate,
  clearPendingPairCode,
  refreshAccessSession,
  startAccessGate,
} from "../state/access-gate.svelte";
import { pairThisDevice } from "../state/access-actions";
import {
  currentUserAgent,
  defaultDeviceName,
  deviceKindFor,
} from "../state/device-identity";
import AccessBlockedView from "../views/AccessBlockedView.svelte";
import PairingView from "../views/PairingView.svelte";

let {
  children,
  onGateVisibleChange,
}: {
  children: Snippet;
  /** True while a pairing screen replaces the app. */
  onGateVisibleChange?: (visible: boolean) => void;
} = $props();

const userAgent = currentUserAgent();
const kind = deviceKindFor(userAgent);
const suggestedName = defaultDeviceName(userAgent);

onMount(startAccessGate);

const session = $derived(accessGate.session);

$effect(() => {
  if (accessGate.phase === "settled") {
    onGateVisibleChange?.(accessGate.screen !== "app");
  }
});
async function pair(input: { code: string; deviceName: string }) {
  await pairThisDevice({ ...input, kind });
  clearPendingPairCode();
  await refreshAccessSession();
}
</script>

{#if accessGate.phase === "settled" && session}
  {#if accessGate.screen === "app"}
    {@render children()}
  {:else}
    <div class="h-dvh overflow-auto bg-background">
      {#if accessGate.screen === "pair"}
        <PairingView
          initialCode={accessGate.pendingPairCode}
          initialDeviceName={suggestedName}
          onPair={pair}
        />
      {:else}
        <AccessBlockedView
          {session}
          onRetry={() => void refreshAccessSession()}
        />
      {/if}
    </div>
  {/if}
{/if}
