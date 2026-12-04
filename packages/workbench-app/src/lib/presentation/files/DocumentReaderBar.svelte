<!--
@component
The bottom-end bar of a Markdown preview: Scroll to top and bottom, plus read
aloud (when it is set up) as a speaker that expands into the player while the
document is read, with "Back to reading" above it once the user scrolled away
from the read point.
-->

<script lang="ts">
import ArrowDown from "@lucide/svelte/icons/arrow-down";
import ArrowDownToLine from "@lucide/svelte/icons/arrow-down-to-line";
import ArrowUp from "@lucide/svelte/icons/arrow-up";
import ArrowUpToLine from "@lucide/svelte/icons/arrow-up-to-line";
import Pause from "@lucide/svelte/icons/pause";
import Play from "@lucide/svelte/icons/play";
import SkipBack from "@lucide/svelte/icons/skip-back";
import SkipForward from "@lucide/svelte/icons/skip-forward";
import Square from "@lucide/svelte/icons/square";
import Volume2 from "@lucide/svelte/icons/volume-2";
import {
  FloatingToolbar,
  FloatingToolbarButton,
  FloatingToolbarGroup,
} from "@nervekit/ui-kit/components/composites/floating-toolbar";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import * as DropdownMenu from "@nervekit/ui-kit/components/ui/dropdown-menu";
import type { DocumentReading } from "./document-read-aloud.js";

type Props = {
  /** This document's reading; undefined shows the speaker. */
  reading: DocumentReading | undefined;
  /** Read aloud is set up: the speaker is offered. */
  readable: boolean;
  /** Shows the bar without hovering the pane (phones). */
  alwaysVisible: boolean;
  /** The pane is scrolled to its top or bottom. */
  atTop: boolean;
  atBottom: boolean;
  onScrollTop: () => void;
  onScrollBottom: () => void;
  speed: number;
  speeds: readonly number[];
  /** The pane follows the read point; false shows "Back to reading". */
  following: boolean;
  direction: "up" | "down";
  onRead: () => void;
  onPause: () => void;
  onResume: () => void;
  onSkip: (direction: 1 | -1) => void;
  onStop: () => void;
  onSpeed: (speed: number) => void;
  onBackToReading: () => void;
};

let {
  reading,
  readable,
  alwaysVisible,
  atTop,
  atBottom,
  onScrollTop,
  onScrollBottom,
  speed,
  speeds,
  following,
  direction,
  onRead,
  onPause,
  onResume,
  onSkip,
  onStop,
  onSpeed,
  onBackToReading,
}: Props = $props();

const speedText = (value: number) => `${value}×`;
</script>

<FloatingToolbar
  label={reading ? "Read aloud" : "Preview controls"}
  reveal={reading || alwaysVisible ? "always" : "hover"}
>
  {#if reading}
    <FloatingToolbarGroup>
      <FloatingToolbarButton
        label="Previous paragraph"
        icon={SkipBack}
        disabled={!reading.canSkip}
        onclick={() => onSkip(-1)}
      />
      {#if reading.status === "preparing"}
        <FloatingToolbarButton label="Preparing" busy />
      {:else if reading.paused}
        <FloatingToolbarButton label="Resume" icon={Play} onclick={onResume} />
      {:else}
        <FloatingToolbarButton label="Pause" icon={Pause} onclick={onPause} />
      {/if}
      <FloatingToolbarButton
        label="Next paragraph"
        icon={SkipForward}
        disabled={!reading.canSkip}
        onclick={() => onSkip(1)}
      />
      <DropdownMenu.Root>
        <DropdownMenu.Trigger>
          {#snippet child({ props })}
            <FloatingToolbarButton
              {...props}
              label="Playback speed"
              text={speedText(speed)}
            />
          {/snippet}
        </DropdownMenu.Trigger>
        <DropdownMenu.Content side="top" align="center" class="min-w-20">
          {#each speeds as value (value)}
            <DropdownMenu.CheckboxItem
              checked={speed === value}
              onCheckedChange={() => {
                if (value !== speed) onSpeed(value);
              }}>{speedText(value)}</DropdownMenu.CheckboxItem
            >
          {/each}
        </DropdownMenu.Content>
      </DropdownMenu.Root>
      <FloatingToolbarButton label="Stop" icon={Square} onclick={onStop} />
    </FloatingToolbarGroup>
    {@render scrollButtons()}
  {:else}
    {@render scrollButtons()}
    {#if readable}
      <FloatingToolbarGroup>
        <FloatingToolbarButton
          label="Read aloud"
          icon={Volume2}
          onclick={onRead}
        />
      </FloatingToolbarGroup>
    {/if}
  {/if}
</FloatingToolbar>

{#snippet scrollButtons()}
  <FloatingToolbarGroup>
    <FloatingToolbarButton
      label="Scroll to top"
      icon={ArrowUpToLine}
      disabled={atTop}
      onclick={onScrollTop}
    />
    <FloatingToolbarButton
      label="Scroll to bottom"
      icon={ArrowDownToLine}
      disabled={atBottom}
      onclick={onScrollBottom}
    />
  </FloatingToolbarGroup>
{/snippet}

{#if reading && !following}
  <FloatingToolbar label="Read point">
    <Button variant="ghost" size="sm" onclick={onBackToReading}>
      {#if direction === "up"}<ArrowUp />{:else}<ArrowDown />{/if}
      Back to reading
    </Button>
  </FloatingToolbar>
{/if}
