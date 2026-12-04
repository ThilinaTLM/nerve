<!--
@component
Quiet action row under a finished assistant message: Copy, Quote and the
Read aloud speaker, which shows where the reading of this message stands.
-->
<script lang="ts">
import Check from "@lucide/svelte/icons/check";
import Copy from "@lucide/svelte/icons/copy";
import TextQuote from "@lucide/svelte/icons/text-quote";
import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
import Volume2 from "@lucide/svelte/icons/volume-2";
import { IconAction } from "@nervekit/ui-kit/components/composites/icon-action";
import { Spinner } from "@nervekit/ui-kit/components/ui/spinner";
import type { MessageActionsCapability } from "../context.svelte";
import type { TranscriptItem } from "../state/transcript-types";
import ReadingBarsIcon from "./ReadingBarsIcon.svelte";

let {
  item,
  actions,
}: { item: TranscriptItem; actions: MessageActionsCapability } = $props();

const COPIED_MS = 1500;
let copied = $state(false);
let copiedTimer: ReturnType<typeof setTimeout> | undefined;
$effect(() => () => clearTimeout(copiedTimer));

async function copy(): Promise<void> {
  if (!(await actions.copy(item))) return;
  clearTimeout(copiedTimer);
  copied = true;
  copiedTimer = setTimeout(() => (copied = false), COPIED_MS);
}

const speaker = $derived(actions.readAloud(item));
</script>

<!-- The negative margin puts the first glyph on the message text's edge. -->
<div
  role="group"
  aria-label="Message actions"
  class="-ml-1 mt-1 flex items-center gap-0.5"
>
  <IconAction
    icon={copied ? Check : Copy}
    label={copied ? "Copied" : "Copy"}
    class={copied ? "text-success hover:text-success" : undefined}
    onclick={() => void copy()}
  />
  <IconAction
    icon={TextQuote}
    label="Quote"
    onclick={() => actions.quote(item)}
  />
  {#if speaker?.status === "setup"}
    <IconAction
      icon={Volume2}
      label="Set up read aloud"
      onclick={speaker.activate}
    />
  {:else if speaker?.status === "idle"}
    <IconAction
      icon={Volume2}
      label="Read aloud"
      disabled={speaker.disabled}
      onclick={speaker.activate}
    />
  {:else if speaker?.status === "preparing"}
    <!-- Not `busy` (disabled): a slow start can be stopped like a reading. -->
    <IconAction
      icon={Spinner}
      label="Stop reading"
      active
      onclick={speaker.activate}
    />
  {:else if speaker?.status === "reading"}
    <IconAction
      icon={ReadingBarsIcon}
      label="Stop reading"
      active
      onclick={speaker.activate}
    />
  {:else if speaker?.status === "failed"}
    <IconAction
      icon={TriangleAlert}
      label={`Could not read aloud: ${speaker.error ?? "unknown error"}`}
      class="text-warning hover:text-warning"
      onclick={speaker.activate}
    />
  {/if}
</div>
