<!--
@component
Scrubber of a media player: played and buffered ranges, the time under the pointer, and a `role="slider"` thumb that reads "0:12 of 0:42". Arrow keys seek 5 s, Page Up/Down 10 s, Home/End jump to the ends. Holds no time of its own: `onSeek` moves the media element, whose time comes back through `currentTime`.
-->

<script lang="ts">
import { Slider as SliderPrimitive } from "bits-ui";
import { cn } from "@nervekit/ui-kit/utils";
import {
  formatMediaTime,
  mediaPositionText,
  type MediaTimeSpan,
} from "./media-format.js";
import { MEDIA_SEEK_JUMP, MEDIA_SEEK_STEP } from "./media-keys.js";

type Props = {
  /** Seconds played. */
  currentTime: number;
  /** Seconds in total; 0 while unknown (the timeline is disabled). */
  duration: number;
  /** Buffered ranges in seconds. */
  buffered?: readonly MediaTimeSpan[];
  /** Moves playback to a time in seconds. */
  onSeek: (seconds: number) => void;
  /** Accessible name of the thumb. */
  label?: string;
  disabled?: boolean;
  class?: string;
};

let {
  currentTime,
  duration,
  buffered = [],
  onSeek,
  label = "Seek",
  disabled = false,
  class: className,
}: Props = $props();

// bits-ui snaps to an array of every step, so the slider runs on a fixed
// scale whatever the length of the file.
const SCALE = 10_000;

let hoverFraction = $state<number | undefined>(undefined);

const known = $derived(Number.isFinite(duration) && duration > 0);
const value = $derived(
  known ? Math.round((Math.min(currentTime, duration) / duration) * SCALE) : 0,
);
const percent = (seconds: number) => `${(seconds / duration) * 100}%`;

function seekFraction(fraction: number): void {
  if (known) onSeek(Math.max(0, Math.min(1, fraction)) * duration);
}

function hover(event: PointerEvent): void {
  if (!known || event.pointerType === "touch") return;
  const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
  if (bounds.width <= 0) return;
  hoverFraction = Math.max(
    0,
    Math.min(1, (event.clientX - bounds.left) / bounds.width),
  );
}

const KEY_SEEK: Record<string, number> = {
  ArrowLeft: -MEDIA_SEEK_STEP,
  ArrowDown: -MEDIA_SEEK_STEP,
  ArrowRight: MEDIA_SEEK_STEP,
  ArrowUp: MEDIA_SEEK_STEP,
  PageDown: -MEDIA_SEEK_JUMP,
  PageUp: MEDIA_SEEK_JUMP,
};

// Runs before the primitive's handler; handled keys never reach it (it would
// step by one unit of the internal scale).
function keydown(event: KeyboardEvent): void {
  if (!known || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.key === "Home") onSeek(0);
  else if (event.key === "End") onSeek(duration);
  else if (event.key in KEY_SEEK)
    onSeek(Math.max(0, Math.min(duration, currentTime + KEY_SEEK[event.key]!)));
  else return;
  event.preventDefault();
}
</script>

<!-- The hover time sits above the track, at the pointer. -->
<div
  class={cn("group/timeline relative flex min-w-0 items-center", className)}
  role="presentation"
  onpointermove={hover}
  onpointerleave={() => (hoverFraction = undefined)}
>
  <SliderPrimitive.Root
    type="single"
    min={0}
    max={SCALE}
    step={1}
    {value}
    disabled={disabled || !known}
    onValueChange={(next) => seekFraction(next / SCALE)}
    data-slot="media-timeline"
    class="relative flex h-control-sm w-full cursor-pointer touch-none items-center select-none data-[disabled]:cursor-default"
  >
    <span
      class="relative h-1 grow overflow-hidden rounded-full bg-muted transition-[height] group-hover/timeline:h-1.5 motion-reduce:transition-none"
    >
      {#if known}
        {#each buffered as span (span.start)}
          <span
            class="absolute inset-y-0 bg-input"
            style:left={percent(span.start)}
            style:width={percent(span.end - span.start)}
          ></span>
        {/each}
      {/if}
      <SliderPrimitive.Range class="absolute h-full bg-primary" />
    </span>
    <SliderPrimitive.Thumb
      index={0}
      aria-label={label}
      aria-valuetext={mediaPositionText(currentTime, duration)}
      onkeydown={keydown}
      class="block size-3 shrink-0 rounded-full border border-primary bg-background shadow-sm transition-[box-shadow] outline-none focus-visible:ring-3 focus-visible:ring-focus data-[disabled]:hidden"
    />
  </SliderPrimitive.Root>
  {#if hoverFraction !== undefined}
    <span
      class="pointer-events-none absolute bottom-full mb-1 -translate-x-1/2 rounded-md border bg-popover px-1.5 py-0.5 text-caption text-popover-foreground tabular-nums shadow-overlay"
      style:left={`${hoverFraction * 100}%`}
      aria-hidden="true"
    >
      {formatMediaTime(hoverFraction * duration, duration)}
    </span>
  {/if}
</div>
