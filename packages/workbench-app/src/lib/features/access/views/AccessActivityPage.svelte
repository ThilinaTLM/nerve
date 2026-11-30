<!--
  Settings › Remote access › Recent activity: the newest access events first,
  more on request, and Clear (which leaves one entry naming who cleared).
-->
<script lang="ts">
import {
  PageHeader,
  PageItem,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import Trash2 from "@lucide/svelte/icons/trash-2";
import { Badge } from "@nervekit/ui-kit/components/ui/badge";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import { onMount } from "svelte";
import { AccessActivityController } from "../state/access-activity.svelte";
import { auditEventLabel, auditEventTone } from "../state/device-format";

let {
  title,
  description,
  parent,
}: {
  title: string;
  description?: string;
  /** The page this sub-page belongs to; its label returns there. */
  parent: { label: string; onBack: () => void };
} = $props();

const controller = new AccessActivityController();
let clearOpen = $state(false);

onMount(() => {
  controller.start();
  return () => controller.dispose();
});
</script>

<PageHeader {title} {description} {parent}>
  {#snippet actions()}
    <Button
      variant="outline"
      size="sm"
      disabled={controller.busy || controller.events.length === 0}
      onclick={() => (clearOpen = true)}
    >
      <Trash2 /> Clear
    </Button>
  {/snippet}
</PageHeader>

{#if controller.errorMessage}
  <Callout layout="block" tone="destructive" text={controller.errorMessage} />
{/if}

{#if controller.loading}
  <Skeleton class="h-9 w-full" />
{:else if controller.events.length === 0}
  <p class="text-ui text-muted-foreground">Nothing recorded yet.</p>
{:else}
  <PageList ariaLabel="Recent access activity">
    {#each controller.events as event (`${event.at}-${event.type}-${event.deviceId ?? ""}`)}
      <PageItem
        title={auditEventLabel(event)}
        summary={[new Date(event.at).toLocaleString(), event.ip, event.detail]
          .filter(Boolean)
          .join(" · ")}
      >
        {#snippet badges()}
          {#if auditEventTone(event) === "warning"}
            <Badge variant="warning">Attention</Badge>
          {/if}
        {/snippet}
      </PageItem>
    {/each}
  </PageList>
  {#if controller.hasMore}
    <div class="flex justify-center">
      <Button
        variant="outline"
        size="sm"
        disabled={controller.busy}
        onclick={() => void controller.showMore()}
      >
        Show more
      </Button>
    </div>
  {/if}
{/if}

<ConfirmDialog
  bind:open={clearOpen}
  destructive
  title="Clear recent activity?"
  description="Every recorded event is deleted. One entry stays, saying who cleared the activity."
  confirmLabel="Clear"
  onConfirm={() => void controller.clear()}
/>
