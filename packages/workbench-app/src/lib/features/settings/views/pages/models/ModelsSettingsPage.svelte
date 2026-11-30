<!--
  Scoped models: a hand-picked list of the available models, the only ones the
  composer offers, grouped by provider. Add model (page header) opens the model
  picker; each row removes its model. An empty list offers every authenticated
  model. The default model and its reasoning level are set in Agent → General.
-->
<script lang="ts">
import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
import X from "@lucide/svelte/icons/x";
import {
  PageEmptyState,
  PageItem,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import { GroupLabel } from "@nervekit/ui-kit/components/composites/group-label";
import IconAction from "@nervekit/ui-kit/components/composites/icon-action";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import ListChecks from "@lucide/svelte/icons/list-checks";
import type { AuthProviderMetadata, ModelInfo } from "$lib/api";
import ModelCapabilities from "$lib/presentation/model-picker/ModelCapabilities.svelte";
import ProviderIcon from "$lib/presentation/model-picker/ProviderIcon.svelte";
import { authenticatedRealModelOptions } from "$lib/presentation/utils/model";
import { scopedModelGroups } from "./scoped-models";
import type { ScopedModelsController } from "./scoped-models-state.svelte";

type Props = {
  controller: ScopedModelsController;
  models?: ModelInfo[];
  authProviders?: AuthProviderMetadata[];
};
let { controller, models = [], authProviders = [] }: Props = $props();

$effect(() => {
  void controller.load();
});
$effect(() => controller.observe());

const availableModels = $derived(
  authenticatedRealModelOptions(models, authProviders),
);
const groups = $derived(
  scopedModelGroups(controller.scopedModels, availableModels),
);
</script>

{#if controller.error}
  <Callout layout="block" tone="destructive" text={controller.error} />
{/if}

<div class="grid gap-5" data-tour-id="setup-scoped-models-list">
  {#if availableModels.length === 0}
    <Callout
      layout="block"
      tone="info"
      text="Authenticate a provider before choosing scoped models."
    />
  {:else if !controller.loaded}
    <Skeleton class="h-14 w-full" />
  {:else if groups.length === 0}
    <PageEmptyState
      variant="card"
      icon={ListChecks}
      title="Every model is offered"
      description="Add the models you use and the composer lists only those."
    />
  {:else}
    {#each groups as group (group.id)}
      <section class="grid gap-1.5">
        <GroupLabel
          label={group.label}
          count={group.rows.length}
          icon={group.id === "unavailable" ? TriangleAlert : undefined}
          class="pl-1"
        />
        <PageList ariaLabel={group.label}>
          {#each group.rows as row (`${row.selection.provider}/${row.selection.modelId}`)}
            <PageItem
              title={row.entry?.displayName ?? row.selection.modelId}
              summary={row.entry?.model.modelId}
              problem={row.entry
                ? undefined
                : `${row.selection.provider} no longer offers it; the composer ignores it`}
            >
              {#snippet leading()}
                <ProviderIcon
                  provider={row.selection.provider}
                  class="size-4"
                />
              {/snippet}
              {#snippet meta()}
                {#if row.entry}<ModelCapabilities
                    model={row.entry.model}
                  />{/if}
              {/snippet}
              {#snippet actions()}
                <IconAction
                  icon={X}
                  label="Remove from scoped models"
                  onclick={() => controller.remove(row.selection)}
                />
              {/snippet}
            </PageItem>
          {/each}
        </PageList>
      </section>
    {/each}
  {/if}
</div>
