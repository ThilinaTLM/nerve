<!--
@component
Expand/collapse indicator worn as a small badge on the bottom-right corner of
a header's leading icon, in place of a chevron at the end of the row. Shows
while open, and while collapsed when the pointer is over the closest
`[data-expand-toggle]` (the header that toggles).
-->
<script lang="ts">
import ChevronRight from "@lucide/svelte/icons/chevron-right";
import type { Snippet } from "svelte";

type Props = {
  open: boolean;
  /** The leading icon the badge sits on. */
  children: Snippet;
  class?: string;
};

let { open, children, class: className }: Props = $props();
</script>

<span class={`expand-icon ${className ?? ""}`}>
  {@render children()}
  <span class="expand-badge" class:open aria-hidden="true">
    <ChevronRight size={10} strokeWidth={3} />
  </span>
</span>

<style>
.expand-icon {
  position: relative;
  display: inline-flex;
  flex-shrink: 0;
}

.expand-badge {
  position: absolute;
  right: -5px;
  bottom: -4px;
  display: grid;
  place-items: center;
  width: 12px;
  height: 12px;
  border-radius: 9999px;
  /* Cut out of the icon like the row's own surface, hovered or not. */
  background: var(--background);
  color: var(--foreground);
  opacity: 0;
  transition: opacity 120ms ease-out;
}

.expand-badge :global(svg) {
  transition: transform 150ms ease-out;
}

.expand-badge.open,
:global([data-expand-toggle]:hover) .expand-badge {
  opacity: 1;
}

:global([data-expand-toggle]:hover) .expand-badge {
  /* The row's hover tint (`--hover`) laid on the surface, opaque. */
  background: color-mix(in oklab, var(--foreground) 4.5%, var(--background));
}

.expand-badge.open :global(svg) {
  transform: rotate(90deg);
}

@media (prefers-reduced-motion: reduce) {
  .expand-badge,
  .expand-badge :global(svg) {
    transition: none;
  }
}
</style>
