<!-- A pack's source as a short name ("Hugging Face") linking to it, with the full URL in a tooltip. -->
<script lang="ts">
import type { PackState } from "@nervekit/contracts/packs";
import * as Tooltip from "@nervekit/ui-kit/components/ui/tooltip";
import { packSource } from "./pack-display";

let { pack }: { pack: PackState } = $props();

const source = $derived(packSource(pack));
</script>

{#if source}
  <Tooltip.Provider delayDuration={300}>
    <Tooltip.Root>
      <Tooltip.Trigger>
        {#snippet child({ props })}
          <a
            {...props}
            href={source.url}
            target="_blank"
            rel="noreferrer"
            class="underline underline-offset-2 hover:text-foreground"
            >{source.label}</a
          >
        {/snippet}
      </Tooltip.Trigger>
      <Tooltip.Content>{source.url}</Tooltip.Content>
    </Tooltip.Root>
  </Tooltip.Provider>
{/if}
