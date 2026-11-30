<!--
  A model's capability cells: context size, image input, reasoning. Fixed
  widths, so the cells line up down a list (picker rows, Scoped models).
-->
<script lang="ts">
import Brain from "@lucide/svelte/icons/brain";
import Image from "@lucide/svelte/icons/image";
import type { ModelInfo } from "@nervekit/contracts/models";
import * as Tooltip from "@nervekit/ui-kit/components/ui/tooltip";
import { cn } from "@nervekit/ui-kit/utils";
import {
  formatTokenCapacity,
  supportsImageInput,
} from "$lib/presentation/utils/model";
import { modelSupportsReasoning } from "$lib/presentation/utils/model-catalog";

let { model }: { model: ModelInfo } = $props();

const contextLabel = $derived(
  model.contextWindow > 0
    ? `Context window: ${model.contextWindow.toLocaleString()} tokens${model.maxOutputTokens > 0 ? ` · max output ${model.maxOutputTokens.toLocaleString()}` : ""}`
    : "Context window unknown",
);
const vision = $derived(supportsImageInput(model));
const reasoning = $derived(modelSupportsReasoning(model));
</script>

<Tooltip.Provider delayDuration={300}>
  <span class="flex flex-none items-center gap-2 text-muted-foreground">
    <Tooltip.Root>
      <Tooltip.Trigger>
        {#snippet child({ props })}
          <span
            {...props}
            class="w-12 text-right text-ui tabular-nums"
            aria-label={contextLabel}
            >{formatTokenCapacity(model.contextWindow)}</span
          >
        {/snippet}
      </Tooltip.Trigger>
      <Tooltip.Content side="top">{contextLabel}</Tooltip.Content>
    </Tooltip.Root>
    <span
      class={cn("inline-flex text-info", !vision && "invisible")}
      title="Accepts image input"
      aria-label={vision ? "Accepts image input" : undefined}
    >
      <Image class="size-3.5" aria-hidden="true" />
    </span>
    <span
      class={cn("inline-flex text-primary", !reasoning && "invisible")}
      title={`Reasoning: ${model.supportedThinkingLevels.join(", ")}`}
      aria-label={reasoning ? "Supports reasoning" : undefined}
    >
      <Brain class="size-3.5" aria-hidden="true" />
    </span>
  </span>
</Tooltip.Provider>
