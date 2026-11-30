<!--
  One model option in the ModelPicker listbox (keyboard highlight is driven by
  its search field). Capability cells keep fixed widths so the context size,
  image and reasoning columns align across rows. Rows lead with the provider
  mark, so the row ends at its capabilities.
-->
<script lang="ts">
import type { Snippet } from "svelte";
import type { ModelInfo } from "@nervekit/contracts/models";
import { selectRowVariants } from "@nervekit/ui-kit/components/composites/select-row";
import { cn } from "@nervekit/ui-kit/utils";
import ModelCapabilities from "./ModelCapabilities.svelte";
import ProviderIcon from "./ProviderIcon.svelte";

type Props = {
  label: string;
  detail?: string;
  /** Native tooltip, e.g. the raw provider/model id. */
  title?: string;
  /** Shows capability cells when present. */
  model?: ModelInfo;
  selected?: boolean;
  /** Keyboard highlight in the picker listbox. Distinct from `selected`. */
  active?: boolean;
  disabled?: boolean;
  id?: string;
  class?: string;
  onclick?: () => void;
  leading?: Snippet;
  /** Inline after the label and detail, e.g. a small badge. */
  badge?: Snippet;
  trailing?: Snippet;
};

let {
  label,
  detail,
  title,
  model,
  selected = false,
  active = false,
  disabled = false,
  id,
  class: className,
  onclick,
  leading,
  badge,
  trailing,
}: Props = $props();

/* Shared row states. No icon marker: the provider mark keeps its own colours. */
const rowStyles = $derived(
  selectRowVariants({
    selected,
    highlighted: active,
    disabled,
  }),
);
/* Disabled rows stay hoverable so the native title and the capability
 * tooltips still explain them; the recipe's pointer-events-none is undone. */
const disabledClass = $derived(
  disabled &&
    cn(
      "pointer-events-auto cursor-default",
      !selected && "hover:bg-transparent",
    ),
);
</script>

{#snippet text()}
  <span class="flex min-w-0 flex-1 items-baseline gap-1.5">
    <span
      class={rowStyles.label({
        class: "max-w-full shrink-0 truncate text-ui text-foreground",
      })}>{label}</span
    >
    {#if detail}
      <span class="min-w-0 truncate text-ui text-muted-foreground"
        >{detail}</span
      >
    {/if}
    {#if badge}
      <span class="flex flex-none self-center">{@render badge()}</span>
    {/if}
  </span>
{/snippet}

{#snippet capabilities()}
  {#if model}<ModelCapabilities {model} />{/if}
{/snippet}

<div
  {id}
  {title}
  role="option"
  tabindex="-1"
  aria-selected={selected}
  aria-disabled={disabled || undefined}
  class={rowStyles.base({
    class: cn("cursor-pointer", disabledClass, className),
  })}
  onclick={() => {
    if (!disabled) onclick?.();
  }}
  onkeydown={(event) => {
    if (!disabled && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      onclick?.();
    }
  }}
>
  <div class="flex min-h-7 min-w-0 items-center gap-2 py-1 pr-1.5 pl-1">
    {#if model}
      <ProviderIcon provider={model.provider} />
    {/if}
    {@render leading?.()}
    {@render text()}
    {@render capabilities()}
    {@render trailing?.()}
  </div>
</div>
