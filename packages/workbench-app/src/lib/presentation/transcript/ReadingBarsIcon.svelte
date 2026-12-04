<!--
@component
Equalizer glyph for a message being read aloud; a stand-in for a Lucide icon
(`icon={ReadingBarsIcon}`). The bars move only when motion is allowed.
-->
<script lang="ts">
import { cn } from "@nervekit/ui-kit/utils";

let {
  class: className,
  "aria-hidden": ariaHidden,
}: { class?: string; "aria-hidden"?: boolean | "true" } = $props();

// The delay is inline: the `animate-[…]` shorthand would reset a delay class.
const bars = [
  { height: "h-1/2", delay: "-0.6s" },
  { height: "h-full", delay: "-0.2s" },
  { height: "h-3/4", delay: "-0.4s" },
];
</script>

<span
  class={cn("inline-flex items-center justify-center gap-0.5", className)}
  aria-hidden={ariaHidden}
>
  {#each bars as bar, index (index)}
    <span
      class={cn(
        "w-0.5 origin-center rounded-full bg-current motion-safe:animate-[reading-bar_0.9s_ease-in-out_infinite]",
        bar.height,
      )}
      style:animation-delay={bar.delay}
    ></span>
  {/each}
</span>
