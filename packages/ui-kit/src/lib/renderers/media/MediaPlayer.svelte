<!--
@component
Video or audio player with Nerve's own chrome around a native `<video>`/`<audio>` (no `controls`, `preload="metadata"`, no autoplay). `pane` fills a file tab with the canvas layout of the image viewer (readout, actions, transport in the `bottom` anchor, auto-hide while a video plays); `inline` is a compact frame for transcripts. Only one player plays at a time, and a player pauses when it is destroyed or scrolled or switched out of sight.
-->

<script lang="ts">
import type { Snippet } from "svelte";
import Copy from "@lucide/svelte/icons/copy";
import Download from "@lucide/svelte/icons/download";
import FileX from "@lucide/svelte/icons/file-x";
import Maximize2 from "@lucide/svelte/icons/maximize-2";
import Minimize2 from "@lucide/svelte/icons/minimize-2";
import Music from "@lucide/svelte/icons/music";
import PictureInPicture2 from "@lucide/svelte/icons/picture-in-picture-2";
import Play from "@lucide/svelte/icons/play";
import { writeClipboardImage } from "@nervekit/ui-kit/browser/clipboard";
import { downloadUrl } from "@nervekit/ui-kit/browser/download";
import {
  FloatingLayer,
  FloatingToolbar,
  FloatingToolbarButton,
  FloatingToolbarGroup,
  FloatingToolbarText,
} from "@nervekit/ui-kit/components/composites/floating-toolbar";
import { FloatingToolbarMenu } from "@nervekit/ui-kit/components/composites/floating-toolbar-menu";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import * as DropdownMenu from "@nervekit/ui-kit/components/ui/dropdown-menu";
import { cn } from "@nervekit/ui-kit/utils";
import { createIdleTimer } from "./idle-timer.js";
import { formatByteSize, formatMediaTime } from "./media-format.js";
import { mediaKeyAction, type MediaKeyAction } from "./media-keys.js";
import { claimPlayback, registerPlayback } from "./media-playback.js";
import { MediaElementState } from "./media-state.svelte.js";
import MediaTransport from "./MediaTransport.svelte";

type Props = {
  /** Streaming URL of the file (HTTP Range); never a data URL for large media. */
  src: string;
  kind: "video" | "audio";
  /** Name for downloads and the accessible label. */
  fileName: string;
  mimeType?: string;
  /** File size in bytes for the readout. */
  size?: number;
  /** `pane`: a file tab. `inline`: a frame in the transcript. */
  variant?: "pane" | "inline";
  /** Enables Copy frame (video, pane) and reports the clipboard result. */
  onCopy?: (ok: boolean) => void;
  /** `FloatingNotice`s in the bottom-start corner (pane). */
  notices?: Snippet;
  class?: string;
};

let {
  src,
  kind,
  fileName,
  mimeType,
  size,
  variant = "pane",
  onCopy,
  notices,
  class: className,
}: Props = $props();

const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2];
const IDLE_MS = 2500;

const media = new MediaElementState();
let root = $state<HTMLElement | null>(null);
let element = $state<HTMLMediaElement | null>(null);
let fullscreen = $state(false);
let pictureInPicture = $state(false);
let idle = $state(false);
let menuOpen = $state(false);
let pointerOnChrome = $state(false);
let keyboardInChrome = $state(false);
let lastPointerType = "mouse";

const video = $derived(kind === "video");
const pane = $derived(variant === "pane");
const playing = $derived(!media.paused && !media.ended);
const label = $derived(`${video ? "Video" : "Audio"}: ${fileName}`);
const canPictureInPicture =
  typeof document !== "undefined" && document.pictureInPictureEnabled;
const readout = $derived(
  [
    video && media.videoWidth > 0
      ? `${media.videoWidth} × ${media.videoHeight}`
      : undefined,
    media.duration > 0 ? formatMediaTime(media.duration) : undefined,
    size !== undefined ? formatByteSize(size) : undefined,
  ]
    .filter(Boolean)
    .join(" · "),
);
const ratio = $derived(
  media.videoWidth > 0 && media.videoHeight > 0
    ? media.videoWidth / media.videoHeight
    : 16 / 9,
);

// Auto-hide: only a playing video in a pane, while nothing holds the chrome.
const idleTimer = createIdleTimer({
  delayMs: IDLE_MS,
  onChange: (next) => {
    // An inert layer drops focus; keep it in the player for the shortcuts.
    if (
      next &&
      root?.contains(document.activeElement) &&
      document.activeElement !== root
    )
      root.focus({ preventScroll: true });
    idle = next;
  },
});
$effect(() => {
  idleTimer.setEnabled(
    pane &&
      video &&
      playing &&
      !media.failed &&
      !menuOpen &&
      !pointerOnChrome &&
      !keyboardInChrome,
  );
});
$effect(() => () => idleTimer.dispose());

// Mirror the element, take part in single playback, and never play unseen.
$effect(() => {
  const current = element;
  if (!current) return;
  const detach = media.attach(current);
  const unregister = registerPlayback(current);
  const claim = () => claimPlayback(current);
  const enterPip = () => (pictureInPicture = true);
  const leavePip = () => (pictureInPicture = false);
  current.addEventListener("play", claim);
  current.addEventListener("enterpictureinpicture", enterPip);
  current.addEventListener("leavepictureinpicture", leavePip);
  return () => {
    current.removeEventListener("play", claim);
    current.removeEventListener("enterpictureinpicture", enterPip);
    current.removeEventListener("leavepictureinpicture", leavePip);
    unregister();
    detach();
    current.pause();
  };
});

$effect(() => {
  const target = root;
  const current = element;
  if (!target || !current || typeof IntersectionObserver === "undefined")
    return;
  const observer = new IntersectionObserver(([entry]) => {
    if (
      entry &&
      !entry.isIntersecting &&
      document.pictureInPictureElement !== current
    )
      current.pause();
  });
  observer.observe(target);
  return () => observer.disconnect();
});

$effect(() => {
  const update = () => {
    fullscreen = Boolean(root) && document.fullscreenElement === root;
  };
  document.addEventListener("fullscreenchange", update);
  return () => document.removeEventListener("fullscreenchange", update);
});

async function toggleFullscreen(): Promise<void> {
  if (!root) return;
  if (document.fullscreenElement === root) {
    await document.exitFullscreen().catch(() => {});
    return;
  }
  if (document.fullscreenEnabled && root.requestFullscreen) {
    await root.requestFullscreen().catch(() => {});
    return;
  }
  // iPhone Safari cannot full-screen an element, only the video itself
  // (with the system controls).
  (
    element as
      | (HTMLVideoElement & { webkitEnterFullscreen?: () => void })
      | null
  )?.webkitEnterFullscreen?.();
}

async function togglePictureInPicture(): Promise<void> {
  if (!(element instanceof HTMLVideoElement)) return;
  try {
    if (document.pictureInPictureElement === element)
      await document.exitPictureInPicture();
    else await element.requestPictureInPicture();
  } catch {
    // Not allowed before metadata, or the platform refused.
  }
}

async function copyFrame(): Promise<void> {
  if (!(element instanceof HTMLVideoElement) || !element.videoWidth) return;
  try {
    const canvas = document.createElement("canvas");
    canvas.width = element.videoWidth;
    canvas.height = element.videoHeight;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas is not available.");
    context.drawImage(element, 0, 0);
    const blob = await new Promise<Blob>((resolve, reject) =>
      canvas.toBlob(
        (value) => (value ? resolve(value) : reject(new Error("No frame."))),
        "image/png",
      ),
    );
    await writeClipboardImage(blob);
    onCopy?.(true);
  } catch {
    onCopy?.(false);
  }
}

function download(): void {
  downloadUrl(src, fileName);
}

function run(action: MediaKeyAction): void {
  switch (action.kind) {
    case "toggle-play":
      return media.togglePlay();
    case "seek-by":
      return media.seekBy(action.seconds);
    case "seek-to":
      return media.seek(action.position === "start" ? 0 : media.duration);
    case "step-frame":
      return media.stepFrame(action.direction);
    case "volume-by":
      return media.setVolume((media.muted ? 0 : media.volume) + action.amount);
    case "toggle-mute":
      return media.toggleMute();
    case "toggle-fullscreen":
      return void toggleFullscreen();
  }
}

function keydown(event: KeyboardEvent): void {
  idleTimer.activity();
  if (event.defaultPrevented || media.failed) return;
  const target = event.target as HTMLElement;
  if (target.closest("input, textarea, [contenteditable=true]")) return;
  // A focused button already acts on Space and Enter.
  if (event.key === " " && target !== root && target.closest("button")) return;
  const action = mediaKeyAction(event, { video });
  if (!action) return;
  event.preventDefault();
  run(action);
}

function pointerOver(event: PointerEvent): void {
  pointerOnChrome = Boolean(
    (event.target as Element).closest("[role=toolbar], [data-media-chrome]"),
  );
}

function focusIn(event: FocusEvent): void {
  const target = event.target as HTMLElement;
  keyboardInChrome = target !== root && target.matches(":focus-visible");
}

function focusOut(event: FocusEvent): void {
  if (!root?.contains(event.relatedTarget as Node | null))
    keyboardInChrome = false;
}

// Clicking the picture plays or pauses; a tap on a playing video shows or
// hides the chrome instead.
function pictureClick(): void {
  if (lastPointerType === "touch" && pane && playing) {
    if (idle) idleTimer.activity();
    else idleTimer.hide();
    return;
  }
  media.togglePlay();
}
</script>

{#snippet playOverlay(large: boolean)}
  <div
    class="pointer-events-none absolute inset-0 grid place-items-center"
    data-media-chrome
  >
    <button
      type="button"
      class={cn(
        "group/play floating-surface pointer-events-auto grid cursor-pointer place-items-center rounded-full text-foreground outline-none focus-visible:ring-3 focus-visible:ring-focus",
        large ? "size-14" : "size-10",
      )}
      aria-label="Play"
      onclick={(event) => {
        event.stopPropagation();
        // The button unmounts once playback starts; keep focus in the player
        // so its keyboard shortcuts keep working.
        root?.focus({ preventScroll: true });
        media.play();
      }}
    >
      <!-- The hover tint is translucent: it sits on the opaque surface, as
           toolbar buttons sit on their bar, so the video never shows through. -->
      <span
        class="grid size-full place-items-center rounded-full group-hover/play:bg-hover"
      >
        <Play
          class={cn("fill-current", large ? "size-6" : "size-4")}
          aria-hidden="true"
        />
      </span>
    </button>
  </div>
{/snippet}

{#snippet failure(compact: boolean)}
  <div
    class={cn(
      "grid place-items-center content-center gap-1.5 text-center text-muted-foreground",
      compact ? "p-3" : "absolute inset-0 p-4",
    )}
    role="alert"
  >
    <FileX class={compact ? "size-5" : "size-7"} strokeWidth={1.7} />
    <strong class="font-medium text-foreground"
      >This file can't be played here</strong
    >
    {#if !compact}
      <p class="m-0 max-w-xl text-ui">
        The {mimeType ?? "media"} format or one of its codecs is not supported by
        this browser.
      </p>
    {/if}
    <Button variant="outline" size="sm" class="mt-1" onclick={download}>
      <Download />
      Download
    </Button>
  </div>
{/snippet}

{#snippet mediaElement(classes: string)}
  {#if video}
    <!-- Arbitrary user files carry no caption track. -->
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      bind:this={element}
      class={classes}
      {src}
      preload="metadata"
      playsinline
      onpointerdown={(event) => (lastPointerType = event.pointerType)}
      onclick={pictureClick}
      ondblclick={() => void toggleFullscreen()}
    ></video>
  {:else}
    <audio bind:this={element} class="hidden" {src} preload="metadata"></audio>
  {/if}
{/snippet}

{#if pane}
  <!-- Shortcuts apply while focus is anywhere in the player. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={root}
    class={cn(
      "group/pane relative min-h-0 min-w-0 overflow-hidden bg-background outline-none",
      idle && "cursor-none",
      className,
    )}
    role="region"
    aria-label={label}
    tabindex="-1"
    onkeydown={keydown}
    onpointermove={(event) => {
      lastPointerType = event.pointerType;
      if (event.pointerType !== "touch") idleTimer.activity();
    }}
    onpointerover={pointerOver}
    onpointerleave={() => (pointerOnChrome = false)}
    onfocusin={focusIn}
    onfocusout={focusOut}
  >
    {#if video}
      <!-- The picture lines up with the floating toolbars (FloatingLayer's
           p-3 inset); full screen shows it edge to edge. -->
      <div
        class={cn(
          "absolute inset-0 grid place-items-center",
          !fullscreen && "p-3",
        )}
      >
        {@render mediaElement("block max-h-full max-w-full")}
      </div>
      {#if media.failed}
        {@render failure(false)}
      {:else if media.ready && media.atStart}
        {@render playOverlay(true)}
      {/if}
    {:else}
      {@render mediaElement("hidden")}
      {#if media.failed}
        {@render failure(false)}
      {:else}
        <div
          class="absolute inset-0 grid place-items-center content-center gap-1.5 p-4 text-center text-muted-foreground"
        >
          <Music
            class="size-7 text-primary"
            strokeWidth={1.7}
            aria-hidden="true"
          />
          <strong class="max-w-full truncate font-medium text-foreground"
            >{fileName}</strong
          >
          <p class="m-0 text-ui tabular-nums">
            {media.duration > 0 ? formatMediaTime(media.duration) : "—"}
          </p>
        </div>
      {/if}
    {/if}

    <FloatingLayer
      {idle}
      {topStart}
      {topEnd}
      bottomStart={notices}
      bottom={media.failed ? undefined : bottom}
    />
  </div>
{:else if video}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={root}
    class={cn(
      "group/player relative grid overflow-hidden rounded-sm bg-well outline-none",
      fullscreen ? "size-full" : "w-full max-w-sm",
      className,
    )}
    style:aspect-ratio={fullscreen ? undefined : ratio}
    role="region"
    aria-label={label}
    tabindex="-1"
    onkeydown={keydown}
  >
    {@render mediaElement(
      "col-start-1 row-start-1 block size-full object-contain",
    )}
    {#if media.failed}
      <div class="col-start-1 row-start-1">{@render failure(true)}</div>
    {:else}
      {#if media.paused}
        {@render playOverlay(false)}
      {/if}
      <div
        class={cn(
          "floating-surface absolute inset-x-1 bottom-1 p-0.5 transition-opacity duration-(--motion-enter-duration) ease-(--motion-enter-easing) group-hover/player:opacity-100 group-focus-within/player:opacity-100 motion-reduce:transition-none",
          playing ? "opacity-100" : "opacity-0",
        )}
        data-media-chrome
      >
        <MediaTransport {media} size="compact">
          {#snippet actions()}
            <FloatingToolbarButton
              label={fullscreen ? "Exit full screen" : "Full screen"}
              shortcut="F"
              side="top"
              icon={fullscreen ? Minimize2 : Maximize2}
              onclick={() => void toggleFullscreen()}
            />
          {/snippet}
        </MediaTransport>
      </div>
    {/if}
  </div>
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={root}
    class={cn(
      "w-full max-w-sm rounded-sm bg-well p-0.5 outline-none",
      className,
    )}
    role="region"
    aria-label={label}
    tabindex="-1"
    onkeydown={keydown}
  >
    {@render mediaElement("hidden")}
    {#if media.failed}
      {@render failure(true)}
    {:else}
      <MediaTransport {media} size="compact" volume={false} />
    {/if}
  </div>
{/if}

<!-- Canvas layout of the pane: what it is (top start), what you can do with it
     (top end), where you are in time (bottom), notices (bottom start). -->
{#snippet topStart()}
  {#if readout}
    <FloatingToolbar label={`${label} details`}>
      <FloatingToolbarGroup collapse>
        <FloatingToolbarText>{readout}</FloatingToolbarText>
      </FloatingToolbarGroup>
    </FloatingToolbar>
  {/if}
{/snippet}

{#snippet topEnd()}
  <FloatingToolbar label={`${label} actions`}>
    <FloatingToolbarGroup>
      {#if video && onCopy && media.ready && !media.failed}
        <FloatingToolbarButton
          label="Copy frame"
          icon={Copy}
          onclick={() => void copyFrame()}
        />
      {/if}
      <FloatingToolbarButton
        label="Download"
        icon={Download}
        onclick={download}
      />
      {#if video && canPictureInPicture && media.ready && !media.failed}
        <FloatingToolbarButton
          label={pictureInPicture
            ? "Exit picture-in-picture"
            : "Picture-in-picture"}
          icon={PictureInPicture2}
          pressed={pictureInPicture}
          onclick={() => void togglePictureInPicture()}
        />
      {/if}
      {#if video}
        <FloatingToolbarButton
          label={fullscreen ? "Exit full screen" : "Full screen"}
          shortcut="F"
          icon={fullscreen ? Minimize2 : Maximize2}
          onclick={() => void toggleFullscreen()}
        />
      {/if}
      {#if !media.failed}
        <FloatingToolbarMenu label="Playback options" bind:open={menuOpen}>
          <DropdownMenu.RadioGroup
            value={String(media.playbackRate)}
            onValueChange={(value: string) =>
              media.setPlaybackRate(Number(value))}
          >
            <DropdownMenu.GroupHeading>Playback speed</DropdownMenu.GroupHeading
            >
            {#each SPEEDS as speed (speed)}
              <DropdownMenu.RadioItem
                value={String(speed)}
                closeOnSelect={false}
              >
                {speed === 1 ? "Normal" : `${speed}×`}
              </DropdownMenu.RadioItem>
            {/each}
          </DropdownMenu.RadioGroup>
          <DropdownMenu.Separator />
          <DropdownMenu.CheckboxItem
            checked={media.loop}
            onCheckedChange={(checked: boolean) => media.setLoop(checked)}
            closeOnSelect={false}
          >
            Loop
          </DropdownMenu.CheckboxItem>
        </FloatingToolbarMenu>
      {/if}
    </FloatingToolbarGroup>
  </FloatingToolbar>
{/snippet}

{#snippet bottom()}
  <FloatingToolbar label={`${label} playback`} fill>
    <MediaTransport {media} />
  </FloatingToolbar>
{/snippet}
