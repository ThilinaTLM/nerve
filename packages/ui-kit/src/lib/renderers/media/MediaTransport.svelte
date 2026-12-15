<!--
@component
Transport controls of a media player: Play/Pause, the timeline, the time, and Mute with a volume slider. `full` sits in the `bottom` anchor of a `FloatingLayer` (inside a `fill` `FloatingToolbar`); `compact` is the bar of an inline player. Holds no player state: it reads the element's mirror and acts on the element.
-->

<script lang="ts">
import type { Snippet } from "svelte";
import Pause from "@lucide/svelte/icons/pause";
import Play from "@lucide/svelte/icons/play";
import Volume1 from "@lucide/svelte/icons/volume-1";
import Volume2 from "@lucide/svelte/icons/volume-2";
import VolumeX from "@lucide/svelte/icons/volume-x";
import {
  FloatingToolbarButton,
  FloatingToolbarText,
} from "@nervekit/ui-kit/components/composites/floating-toolbar";
import { Slider } from "@nervekit/ui-kit/components/ui/slider";
import { cn } from "@nervekit/ui-kit/utils";
import { formatMediaTime } from "./media-format.js";
import type { MediaElementState } from "./media-state.svelte.js";
import MediaTimeline from "./MediaTimeline.svelte";

type Props = {
  /** Mirror of the media element the controls drive. */
  media: MediaElementState;
  size?: "full" | "compact";
  /** Mute button (and, in `full`, the volume slider). */
  volume?: boolean;
  /** Trailing controls, e.g. full screen of an inline video. */
  actions?: Snippet;
  class?: string;
};

let {
  media,
  size = "full",
  volume = true,
  actions,
  class: className,
}: Props = $props();

// Inline bars have no anchor to read the tooltip side from.
const side = $derived(size === "compact" ? "top" : undefined);
const playing = $derived(!media.paused && !media.ended);
const silent = $derived(media.muted || media.volume === 0);
const volumeIcon = $derived(
  silent ? VolumeX : media.volume < 0.5 ? Volume1 : Volume2,
);
const time = $derived(
  size === "compact"
    ? formatMediaTime(
        playing || media.currentTime > 0 ? media.currentTime : media.duration,
        media.duration,
      )
    : `${formatMediaTime(media.currentTime, media.duration)} / ${formatMediaTime(media.duration)}`,
);
</script>

<!-- One row: play, timeline (takes the free width), time, volume, extras. -->
<div
  class={cn("flex w-full min-w-0 items-center gap-0.5", className)}
  data-slot="media-transport"
>
  <FloatingToolbarButton
    label={playing ? "Pause" : "Play"}
    shortcut="Space"
    icon={playing ? Pause : Play}
    {side}
    disabled={media.failed}
    onclick={() => media.togglePlay()}
  />
  <MediaTimeline
    class="flex-1 px-1.5"
    currentTime={media.currentTime}
    duration={media.duration}
    buffered={media.buffered}
    disabled={media.failed}
    onSeek={(seconds) => media.seek(seconds)}
  />
  <FloatingToolbarText>{time}</FloatingToolbarText>
  {#if volume}
    <FloatingToolbarButton
      label={silent ? "Unmute" : "Mute"}
      shortcut="M"
      icon={volumeIcon}
      {side}
      onclick={() => media.toggleMute()}
    />
    {#if size === "full"}
      <!-- Phones set the volume with their buttons. -->
      <div class="w-20 pr-2 pl-1 @max-md:hidden pointer-coarse:hidden">
        <Slider
          type="single"
          min={0}
          max={100}
          step={1}
          value={silent ? 0 : Math.round(media.volume * 100)}
          onValueChange={(next: number) => media.setVolume(next / 100)}
          aria-label="Volume"
        />
      </div>
    {/if}
  {/if}
  {@render actions?.()}
</div>
