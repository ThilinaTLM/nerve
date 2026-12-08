<!--
@component
Expand/collapse indicator worn as a small badge on the bottom-right corner of
a header's leading icon, in place of a chevron at the end of the row. Shows
while open, and while collapsed when the pointer is over the header that
toggles, which carries the `group/expand` class.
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

<span class={`relative inline-flex shrink-0 ${className ?? ""}`}>
  {@render children()}
  <span
    class={`absolute -right-[5px] -bottom-1 grid size-3 place-items-center rounded-full bg-background text-foreground transition-opacity duration-150 group-hover/expand:bg-hover-solid motion-reduce:transition-none ${open ? "opacity-100" : "opacity-0 group-hover/expand:opacity-100"}`}
    aria-hidden="true"
  >
    <ChevronRight
      size={10}
      strokeWidth={3}
      class={`transition-transform duration-150 motion-reduce:transition-none ${open ? "rotate-90" : ""}`}
    />
  </span>
</span>
