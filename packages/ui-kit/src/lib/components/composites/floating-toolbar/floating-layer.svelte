<!--
@component
Overlay for the floating chrome of a page, preview or panel. Place it inside a `relative` container that fills the frame (`<div class="relative h-screen">`), next to the content, not around it. One snippet per anchor, each stacking several items: `topStart` (identity, view choice), `topEnd` (actions on the content: find, copy, download, more), `bottomEnd` (spatial navigation: zoom), `bottomStart` (notices), `bottom` (full width below the bottom corners: temporal navigation, the media transport). `idle` fades all anchors together (auto-hide while media plays). `class` adjusts the insets (`pr-5` clears a scrollbar lane). Put the actions of a page in a `FloatingToolbar` here; do not build absolutely positioned bars.
-->

<script lang="ts">
import type { Snippet } from "svelte";
import { cn } from "@nervekit/ui-kit/utils";

type Props = {
  /** Items anchored to the top-left corner: identity and view choice. */
  topStart?: Snippet;
  /** Items anchored to the top-right corner: actions on the content. */
  topEnd?: Snippet;
  /** Items anchored to the bottom-left corner: notices. */
  bottomStart?: Snippet;
  /** Items anchored to the bottom-right corner: spatial navigation (zoom). */
  bottomEnd?: Snippet;
  /** Full-width items below the bottom corners: temporal navigation (media transport). */
  bottom?: Snippet;
  /** Fades every anchor out and makes them inert (auto-hide); move focus out first. */
  idle?: boolean;
  /** Adjusts the insets, e.g. `pr-5` to clear a scrollbar lane. */
  class?: string;
};

let {
  topStart,
  topEnd,
  bottomStart,
  bottomEnd,
  bottom,
  idle = false,
  class: className,
}: Props = $props();
</script>

<!-- Floating chrome of a pane: place it inside the pane's `relative` box. Each
     anchor stacks its items away from the edge. The two anchors of an edge
     share a wrapping row, so in a narrow pane the end anchor drops below the
     start anchor instead of overlapping it. The layer is a size container
     (`collapse` groups hide when it is narrow) and takes no pointer input;
     only the floating items do. `bottom` spans the full width under the
     bottom corners. While `idle`, the whole layer fades and is inert. -->
{#snippet anchor(
  content: Snippet | undefined,
  position: string,
  classes: string,
)}
  {#if content}
    <div
      class={cn("flex max-w-full min-w-0 flex-col gap-2", classes)}
      data-floating-anchor={position}
    >
      {@render content()}
    </div>
  {/if}
{/snippet}

<div
  class={cn(
    "@container pointer-events-none absolute inset-0 z-10 flex flex-col justify-between gap-2 p-3 font-sans transition-opacity motion-reduce:transition-none",
    idle
      ? "opacity-0 duration-(--motion-exit-duration) ease-(--motion-exit-easing)"
      : "opacity-100 duration-(--motion-enter-duration) ease-(--motion-enter-easing)",
    className,
  )}
  data-slot="floating-layer"
  data-idle={idle || undefined}
  inert={idle}
>
  <div class="flex flex-wrap items-start justify-between gap-2">
    {@render anchor(topStart, "top-start", "items-start")}
    {@render anchor(topEnd, "top-end", "ml-auto items-end")}
  </div>
  <div class="flex flex-col gap-2">
    {#if bottomStart || bottomEnd}
      <div class="flex flex-wrap-reverse items-end justify-between gap-2">
        {@render anchor(
          bottomStart,
          "bottom-start",
          "flex-col-reverse items-start",
        )}
        {@render anchor(
          bottomEnd,
          "bottom-end",
          "ml-auto flex-col-reverse items-end",
        )}
      </div>
    {/if}
    {@render anchor(bottom, "bottom", "w-full flex-col-reverse items-stretch")}
  </div>
</div>
