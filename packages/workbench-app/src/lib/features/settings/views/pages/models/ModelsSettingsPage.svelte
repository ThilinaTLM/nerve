<!--
  Scoped models: a hand-picked list of the available models, the only ones the
  composer offers. Models are added with the model picker and removed per row;
  an empty list offers every authenticated model. The default model and its
  reasoning level are set in Agent → General.
-->
<script lang="ts">
import Plus from "@lucide/svelte/icons/plus";
import X from "@lucide/svelte/icons/x";
import {
  PageEmptyState,
  PageItem,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import IconAction from "@nervekit/ui-kit/components/composites/icon-action";
import PopoverPanel, {
  PopoverHeader,
} from "@nervekit/ui-kit/components/composites/popover-panel";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import type { AuthProviderMetadata, ModelInfo, ModelSelection } from "$lib/api";
import ModelPickerPanel from "$lib/presentation/model-picker/ModelPickerPanel.svelte";
import ProviderIcon from "$lib/presentation/model-picker/ProviderIcon.svelte";
import { SettingsSection } from "$lib/presentation/settings";
import {
  authenticatedRealModelOptions,
  formatTokenCapacity,
  modelKey,
} from "$lib/presentation/utils/model";
import { buildModelCatalog } from "$lib/presentation/utils/model-catalog";
import { CreationPreferencesState } from "../../../state/creation-preferences.svelte";

type Props = {
  models?: ModelInfo[];
  authProviders?: AuthProviderMetadata[];
};
let { models = [], authProviders = [] }: Props = $props();

const preferences = new CreationPreferencesState();
$effect(() => {
  void preferences.load({ scope: "user" });
});
$effect(() => preferences.observe());
const available = $derived(
  preferences.result?.status === "available" ? preferences.result : undefined,
);
const savedScope = $derived(available?.effective.scopedModels ?? []);
/** Changes made while a save is in flight; shown immediately and saved in
 * order, so several models can be added or removed in quick succession. */
let pending = $state<ModelSelection[]>();
let flushing = false;
const scopedModels = $derived(pending ?? savedScope);
const availableModels = $derived(
  authenticatedRealModelOptions(models, authProviders),
);
const catalog = $derived(
  new Map(
    buildModelCatalog(availableModels).map((entry) => [entry.key, entry]),
  ),
);
const scopedKeys = $derived(new Set(scopedModels.map(modelKey)));
/** The picker offers only models not in the list yet. */
const addableModels = $derived(
  availableModels.filter((model) => !scopedKeys.has(modelKey(model))),
);

let pickerOpen = $state(false);

async function commitScopedModels(next: ModelSelection[]): Promise<void> {
  pending = next;
  if (flushing) return;
  flushing = true;
  try {
    while (pending) {
      const target: ModelSelection[] = pending;
      await preferences.save({ scopedModels: target });
      if (preferences.error || pending === target) {
        pending = undefined;
        break;
      }
    }
  } finally {
    flushing = false;
  }
}

function add(model: ModelSelection): void {
  pickerOpen = false;
  if (scopedKeys.has(modelKey(model))) return;
  void commitScopedModels([
    ...scopedModels,
    { provider: model.provider, modelId: model.modelId },
  ]);
}

function remove(model: ModelSelection): void {
  const key = modelKey(model);
  void commitScopedModels(
    scopedModels.filter((selection) => modelKey(selection) !== key),
  );
}
</script>

<SettingsSection
  id="models"
  title="Scoped models"
  description="The composer offers only these. With none, it offers every authenticated model."
  surface={false}
>
  {#snippet actions()}
    {#if available && availableModels.length > 0}
      <PopoverPanel
        bind:open={pickerOpen}
        variant="field"
        size="lg"
        align="end"
        ariaLabel="Add model"
      >
        {#snippet triggerChild({ props })}
          <Button
            {...props}
            size="sm"
            variant="outline"
            disabled={addableModels.length === 0}
          >
            <Plus /> Add model
          </Button>
        {/snippet}
        {#if pickerOpen}
          <PopoverHeader title="Add model" />
          <ModelPickerPanel
            label="Add model"
            models={addableModels}
            value={undefined}
            thinkingLevel={undefined}
            showReasoning={false}
            onChange={(next) => next.model && add(next.model)}
            onChoose={() => (pickerOpen = false)}
          />
        {/if}
      </PopoverPanel>
    {/if}
  {/snippet}

  {#if availableModels.length === 0}
    <Callout
      layout="block"
      tone="info"
      text="Authenticate a provider before choosing scoped models."
    />
  {:else if available && scopedModels.length === 0}
    <PageEmptyState
      variant="card"
      title="No scoped models"
      description="Add the models you use so the composer lists only those."
    />
  {:else if available}
    <PageList ariaLabel="Scoped models">
      {#each scopedModels as selection (modelKey(selection))}
        {@const entry = catalog.get(modelKey(selection))}
        <PageItem
          title={entry?.contextualLabel ?? selection.modelId}
          summary={entry && entry.model.contextWindow > 0
            ? `${entry.providerLabel} · ${formatTokenCapacity(entry.model.contextWindow)} context`
            : entry?.providerLabel}
          problem={entry
            ? undefined
            : `${selection.provider} · No longer available; pickers ignore it`}
        >
          {#snippet leading()}
            <ProviderIcon provider={selection.provider} class="size-4" />
          {/snippet}
          {#snippet actions()}
            <IconAction
              icon={X}
              label="Remove from scoped models"
              onclick={() => remove(selection)}
            />
          {/snippet}
        </PageItem>
      {/each}
    </PageList>
  {/if}
</SettingsSection>

{#if preferences.error}<Callout
    layout="block"
    tone="destructive"
    text={preferences.error}
  />{/if}
