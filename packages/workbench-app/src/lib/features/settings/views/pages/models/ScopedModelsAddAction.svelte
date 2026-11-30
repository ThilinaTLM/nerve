<!-- Page header action of Scoped models: the model picker, offering only models not in the list yet. -->
<script lang="ts">
import Plus from "@lucide/svelte/icons/plus";
import PopoverPanel, {
  PopoverHeader,
} from "@nervekit/ui-kit/components/composites/popover-panel";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import type { AuthProviderMetadata, ModelInfo } from "$lib/api";
import ModelPickerPanel from "$lib/presentation/model-picker/ModelPickerPanel.svelte";
import { authenticatedRealModelOptions } from "$lib/presentation/utils/model";
import type { ScopedModelsController } from "./scoped-models-state.svelte";

let {
  controller,
  models = [],
  authProviders = [],
}: {
  controller: ScopedModelsController;
  models?: ModelInfo[];
  authProviders?: AuthProviderMetadata[];
} = $props();

let open = $state(false);
const addable = $derived(
  authenticatedRealModelOptions(models, authProviders).filter(
    (model) => !controller.has(model),
  ),
);
</script>

<PopoverPanel
  bind:open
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
      data-tour-id="setup-scoped-models-add"
      disabled={!controller.loaded || addable.length === 0}
    >
      <Plus class="size-3.5" />Add model
    </Button>
  {/snippet}
  {#if open}
    <PopoverHeader title="Add model" />
    <ModelPickerPanel
      label="Add model"
      models={addable}
      value={undefined}
      thinkingLevel={undefined}
      showReasoning={false}
      onChange={(next) => {
        if (next.model) controller.add(next.model);
        open = false;
      }}
      onChoose={() => (open = false)}
    />
  {/if}
</PopoverPanel>
