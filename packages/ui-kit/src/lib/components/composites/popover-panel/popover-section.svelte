<script lang="ts">
import type { Component, Snippet } from "svelte";
import { cn } from "@nervekit/ui-kit/utils";

let {
  label,
  icon: Icon,
  action,
  separated = false,
  class: className,
  children,
}: {
  /** Subgroup label. Never the panel's title — that belongs to PopoverHeader. */
  label?: string;
  /** Mark before the label, e.g. where the group's items come from. */
  icon?: Component<{ class?: string; "aria-hidden"?: "true" }>;
  action?: Snippet;
  /** Adds the single hairline rule used between peer sections. */
  separated?: boolean;
  class?: string;
  children?: Snippet;
} = $props();
</script>

<section
  class={cn(
    "grid grid-cols-1 gap-1",
    separated && "border-t border-border-subtle pt-2",
    className,
  )}
>
  {#if label || action}
    <div class="flex items-center justify-between gap-3 px-1.5 py-0.5">
      {#if label}<span
          class="flex min-w-0 items-center gap-1.5 text-ui text-muted-foreground"
          >{#if Icon}<Icon
              class="size-3 shrink-0"
              aria-hidden="true"
            />{/if}{label}</span
        >{/if}
      {#if action}{@render action()}{/if}
    </div>
  {/if}
  {@render children?.()}
</section>
