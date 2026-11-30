<!--
@component
Terminal-style view of a `LogWindow`: virtualized wrapping lines with ANSI colours, anchored to the end. It follows new output only while scrolled to the end, loads earlier output near the top and offers jump to latest. While mounted, active and the page is visible it keeps the window live (push or polling).
-->

<script lang="ts">
import type { Snippet } from "svelte";
import { tick, untrack } from "svelte";
import ArrowDown from "@lucide/svelte/icons/arrow-down";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import {
  FloatingLayer,
  FloatingNotice,
  FloatingToolbar,
  FloatingToolbarButton,
} from "@nervekit/ui-kit/components/composites/floating-toolbar";
import {
  VirtualScroller,
  type VirtualScrollerController,
} from "@nervekit/ui-kit/components/composites/virtual-list";
import type { LogLine } from "./log-source.js";
import type { LogWindow, LogWindowSnapshot } from "./log-window.js";
import TerminalText from "./terminal-text.svelte";

type Row =
  | { kind: "retention"; key: string }
  | { kind: "command"; key: string; command: string }
  | { kind: "empty"; key: string }
  | { kind: "error"; key: string; message: string }
  | { kind: "line"; key: string; line: LogLine };

type Props = {
  /** The window to show, from `createLogWindow(source)`. The caller disposes it. */
  logs: LogWindow;
  /** Identity of the log; scopes the persisted row-height cache. */
  scopeKey: string;
  /** Accessible name of the log region. */
  ariaLabel: string;
  /** Shown above the first line once the start of the output is loaded. */
  command?: string;
  /** Shown when the log has no lines. Defaults to "No output yet.". */
  emptyLabel?: string;
  /** Keeps the window live; false pauses push and polling (hidden pane). */
  active?: boolean;
  /** Floating controls (a `FloatingToolbar`) in the top-end corner. */
  topEnd?: Snippet;
};

let {
  logs,
  scopeKey,
  ariaLabel,
  command,
  emptyLabel = "No output yet.",
  active = true,
  topEnd,
}: Props = $props();

let snapshot = $state.raw<LogWindowSnapshot>(untrack(() => logs.snapshot));
let controller = $state<VirtualScrollerController>();
/**
 * The reader's intent to follow new output. Only a user scroll away from the
 * end clears it: while rows are appended and measured the viewport is briefly
 * short of the end, which must not stop following.
 */
let pinned = $state(true);
let pageVisible = $state(
  typeof document === "undefined" || document.visibilityState !== "hidden",
);

$effect(() => {
  snapshot = logs.snapshot;
  return logs.subscribe((next) => (snapshot = next));
});

$effect(() => {
  const update = () => (pageVisible = document.visibilityState !== "hidden");
  document.addEventListener("visibilitychange", update);
  return () => document.removeEventListener("visibilitychange", update);
});

$effect(() => {
  const current = logs;
  current.setActive(active && pageVisible);
  return () => current.setActive(false);
});

const rows = $derived.by<Row[]>(() => {
  const result: Row[] = [];
  // Rows above the lines exist only at the true start of the output, so the
  // first loaded line is what the viewport anchors to while paging back.
  if (!snapshot.hasMoreBefore) {
    if (snapshot.truncated)
      result.push({ kind: "retention", key: "retention" });
    if (command) result.push({ kind: "command", key: "command", command });
  }
  if (snapshot.lines.length === 0 && !snapshot.error)
    result.push({ kind: "empty", key: "empty" });
  for (const line of snapshot.lines)
    result.push({ kind: "line", key: `line:${line.key}`, line });
  if (snapshot.error)
    result.push({ kind: "error", key: "error", message: snapshot.error });
  return result;
});

// Long lines always wrap; per-line horizontal scrollbars are never acceptable.
const lineClass = "whitespace-pre-wrap break-words";

function toneClass(line: LogLine): string {
  if (line.stream === "stderr" || line.level === "error")
    return "text-destructive";
  if (line.level === "warn") return "text-warning";
  return "text-foreground";
}

$effect(() => {
  const viewport = controller?.getViewportElement();
  const canLoad = snapshot.hasMoreBefore && !snapshot.earlierError;
  // Re-check after every change: a short window may still not fill the viewport.
  void snapshot.lines;
  if (!viewport || !canLoad) return;

  const handleScroll = () => {
    if (viewport.scrollTop <= 48) void logs.loadEarlier();
  };
  // Without a scroll, load only while the lines do not fill the viewport;
  // fresh lines start at the top until the follow scroll lands at the end.
  const fillViewport = () => {
    if (viewport.scrollHeight - viewport.clientHeight <= 48)
      void logs.loadEarlier();
  };
  viewport.addEventListener("scroll", handleScroll, { passive: true });
  const frame = requestAnimationFrame(fillViewport);
  return () => {
    cancelAnimationFrame(frame);
    viewport.removeEventListener("scroll", handleScroll);
  };
});

// Lines the reader is looking at must not be trimmed by new output.
$effect(() => logs.hold(!pinned));

// A reloaded tail replaces the lines rather than appending, which the
// scroller does not follow by itself.
let wasLoading = false;
$effect(() => {
  const loading = snapshot.loading;
  if (wasLoading && !loading && untrack(() => pinned))
    void tick().then(() => controller?.scrollToEnd());
  wasLoading = loading;
});

const END_THRESHOLD = 24;
const USER_SCROLL_INTENT_MS = 600;

$effect(() => {
  const viewport = controller?.getViewportElement();
  if (!viewport) return;
  let intentUntil = 0;
  const intent = () =>
    (intentUntil = performance.now() + USER_SCROLL_INTENT_MS);
  const distanceFromEnd = () =>
    viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop;
  const onWheel = (event: WheelEvent) => {
    intent();
    // Unpin before the delta applies, so a pending follow cannot pull back.
    if (event.deltaY < 0) pinned = false;
  };
  const onKey = (event: KeyboardEvent) => {
    if (["ArrowUp", "PageUp", "Home"].includes(event.key)) pinned = false;
    intent();
  };
  const onScroll = () => {
    if (distanceFromEnd() <= END_THRESHOLD) pinned = true;
    else if (performance.now() < intentUntil) pinned = false;
  };
  viewport.addEventListener("wheel", onWheel, { passive: true });
  viewport.addEventListener("keydown", onKey);
  viewport.addEventListener("pointerdown", intent);
  viewport.addEventListener("touchmove", intent, { passive: true });
  viewport.addEventListener("scroll", onScroll, { passive: true });
  return () => {
    viewport.removeEventListener("wheel", onWheel);
    viewport.removeEventListener("keydown", onKey);
    viewport.removeEventListener("pointerdown", intent);
    viewport.removeEventListener("touchmove", intent);
    viewport.removeEventListener("scroll", onScroll);
  };
});

async function jumpToLatest(): Promise<void> {
  pinned = true;
  await logs.jumpToLatest();
  await tick();
  controller?.jumpToEnd();
}
</script>

<div
  class="relative h-full min-h-0 bg-well font-mono text-ui"
  role="log"
  aria-label={ariaLabel}
>
  <VirtualScroller
    bind:controller
    items={rows}
    getKey={(row) => row.key}
    getMeasurementVersion={(row) =>
      row.kind === "line" ? row.line.text : row.kind}
    heightCacheKey={`log-view:${scopeKey}`}
    estimateSize={() => 20}
    overscan={16}
    anchor="end"
    followOutput={pinned && snapshot.following}
    scrollEndThreshold={END_THRESHOLD}
    paddingStart={12}
    paddingEnd={12}
    viewportTabIndex={0}
    viewportAriaLabel={`Scrollable ${ariaLabel.toLowerCase()}`}
    viewportClass="h-full px-3"
  >
    {#snippet row({ item })}
      {#if item.kind === "retention"}
        <div class="pb-2 text-center font-sans text-muted-foreground">
          Earlier output is no longer retained.
        </div>
      {:else if item.kind === "command"}
        <pre class={`pb-2 text-foreground ${lineClass}`}>$ {item.command}</pre>
      {:else if item.kind === "empty"}
        <pre class={`text-muted-foreground ${lineClass}`}>{snapshot.loaded
            ? emptyLabel
            : "Loading output…"}</pre>
      {:else if item.kind === "error"}
        <div class="pt-2 font-sans text-destructive" title={item.message}>
          Could not load output.
          <button
            type="button"
            class="rounded-sm hover:text-foreground focus-visible:outline-none focus-visible:ring-3 focus-visible:ring-focus"
            onclick={() => void logs.jumpToLatest()}
          >
            Retry
          </button>
        </div>
      {:else}
        <pre class={`${lineClass} ${toneClass(item.line)}`}><TerminalText
            text={item.line.text}
          /></pre>
      {/if}
    {/snippet}
  </VirtualScroller>

  <!-- `pr-5.5` keeps the controls clear of the viewport's scrollbar lane. -->
  <FloatingLayer class="pr-5.5" {topEnd}>
    {#snippet bottomStart()}
      {#if snapshot.loadingEarlier}
        <FloatingNotice>Loading earlier output…</FloatingNotice>
      {:else if snapshot.earlierError}
        <FloatingNotice tone="warning">
          <span title={snapshot.earlierError}>
            Could not load earlier output.
          </span>
          {#snippet action()}
            <Button
              variant="ghost"
              size="sm"
              onclick={() => void logs.loadEarlier()}
            >
              Retry
            </Button>
          {/snippet}
        </FloatingNotice>
      {/if}
    {/snippet}
    {#snippet bottomEnd()}
      {#if !pinned || !snapshot.following}
        <FloatingToolbar label="Output navigation" orientation="vertical">
          <FloatingToolbarButton
            label="Jump to latest output"
            icon={ArrowDown}
            onclick={() => void jumpToLatest()}
          />
        </FloatingToolbar>
      {/if}
    {/snippet}
  </FloatingLayer>
</div>
