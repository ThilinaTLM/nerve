<!--
@component
Slider on the bits-ui primitive: `type` `single` (one thumb) or `multiple`, `bind:value`, `min`/`max`/`step`. Give each thumb a name with `aria-label`.
-->

<script lang="ts">
import { Slider as SliderPrimitive } from "bits-ui";
import { cn, type WithoutChildrenOrChild } from "@nervekit/ui-kit/utils";

let {
  ref = $bindable(null),
  value = $bindable(),
  orientation = "horizontal",
  class: className,
  "aria-label": ariaLabel,
  ...restProps
}: WithoutChildrenOrChild<SliderPrimitive.RootProps> & {
  /** Accessible name of the thumb(s). */
  "aria-label"?: string;
} = $props();
</script>

<!-- Discriminated unions and destructuring (required for bindable) do not get
     along, so `value` is cast to `never`. -->
<SliderPrimitive.Root
  bind:ref
  bind:value={value as never}
  data-slot="slider"
  {orientation}
  class={cn(
    "relative flex w-full touch-none items-center select-none data-[disabled]:opacity-50 data-[orientation=vertical]:h-full data-[orientation=vertical]:min-h-40 data-[orientation=vertical]:w-auto data-[orientation=vertical]:flex-col",
    className,
  )}
  {...restProps}
>
  {#snippet children({ thumbItems })}
    <span
      data-orientation={orientation}
      data-slot="slider-track"
      class="relative grow overflow-hidden rounded-full bg-muted data-[orientation=horizontal]:h-1 data-[orientation=horizontal]:w-full data-[orientation=vertical]:h-full data-[orientation=vertical]:w-1"
    >
      <SliderPrimitive.Range
        data-slot="slider-range"
        class="absolute bg-primary data-[orientation=horizontal]:h-full data-[orientation=vertical]:w-full"
      />
    </span>
    {#each thumbItems as thumb (thumb.index)}
      <SliderPrimitive.Thumb
        data-slot="slider-thumb"
        index={thumb.index}
        aria-label={ariaLabel}
        class="block size-3 shrink-0 rounded-full border border-primary bg-background shadow-sm transition-[box-shadow] outline-none hover:ring-3 hover:ring-focus focus-visible:ring-3 focus-visible:ring-focus data-[disabled]:pointer-events-none"
      />
    {/each}
  {/snippet}
</SliderPrimitive.Root>
