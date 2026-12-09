<!--
@component
Virtualized list for thousands of rows: only the visible rows render. Give it a bounded height. Trees use `PanelTree virtualized`.
-->

<script lang="ts" generics="T">
import {
  createVirtualizer,
  elementScroll,
  observeElementOffset,
} from "@tanstack/svelte-virtual";
import { tick } from "svelte";
import { get } from "svelte/store";
import { cn } from "@nervekit/ui-kit/utils";
import { getRowHeightCache } from "./row-height-cache";
import {
  captureItemKeySnapshot,
  createItemKeyAccessor,
  deriveVirtualDomIdentities,
  resolveVirtualRowItem,
  itemKeySnapshotsEqual,
  measurementTargetIsCurrent,
  type VirtualScrollerItemKey,
} from "./virtual-scroller-identity";
import type {
  VirtualScrollBehavior,
  VirtualScrollerController,
  VirtualScrollerProps,
} from "./virtual-scroller-types";
import { shouldCommitVirtualMeasurement } from "./virtual-measurement";
import { planJumpToEnd } from "./virtual-scroll-jump";
import { createScrollMetrics, distanceFromEnd } from "./scroll-metrics";

/* eslint-disable no-useless-assignment -- $bindable defaults declare parent bindings before later reactive updates. */
let {
  items,
  getKey,
  structureVersion,
  estimateSize,
  heightCacheKey,
  getMeasurementVersion,
  contentVisibility = false,
  overscan = 8,
  anchor = "start",
  followOutput = false,
  scrollEndThreshold,
  paddingStart = 0,
  paddingEnd = 0,
  gap,
  controller = $bindable(),
  atEnd = $bindable(true),
  viewportTabIndex,
  viewportAriaLabel,
  viewportClass,
  horizontalScroll = false,
  rowClass,
  class: className,
  row,
}: VirtualScrollerProps<T> = $props();
/* eslint-enable no-useless-assignment */

let viewportEl = $state<HTMLDivElement | null>(null);

const DEFAULT_ESTIMATE = 64;

// virtual-core reads `scrollHeight - clientHeight` on every `isAtEnd`, which
// forces layout after DOM writes. Our own at-end checks share one read per
// frame (invalidated when row sizes or the spacer height change).
const scrollMetrics = createScrollMetrics(() => {
  const element = viewportEl;
  return element ? element.scrollHeight - element.clientHeight : 0;
});

function isAtEndShared(threshold = scrollEndThreshold): boolean {
  const element = viewportEl;
  if (!element) return true;
  return (
    distanceFromEnd(scrollMetrics.maxScrollOffset(), element.scrollTop) <=
    (threshold ?? instance.options.scrollEndThreshold)
  );
}

// Set while a non-smooth follow scroll runs: it lands on the end by
// construction, so `atEnd` is known without measuring.
let followScrolling = false;

function followScrollToEnd(behavior: VirtualScrollBehavior) {
  followScrolling = behavior !== "smooth";
  try {
    instance.scrollToEnd({ behavior });
  } finally {
    followScrolling = false;
  }
}

// Persisted per-scope height cache (seeded into `estimateSize` so remounts
// paint at real height without a synchronous reflow). Resolved reactively in
// case the scope key changes for a live instance.
const heightCache = $derived(
  heightCacheKey ? getRowHeightCache(heightCacheKey) : undefined,
);
// Measurement bookkeeping below is read only by measurement code, never by
// the template or derived state. Reactive collections would open a Svelte
// batch (and a flush) for every observed resize, so they stay plain.
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- non-reactive by design
const committedMeasurementHeights = new Map<VirtualScrollerItemKey, number>();
let committedMeasurementScope: string | undefined;
$effect(() => {
  const scope = heightCacheKey;
  if (scope === committedMeasurementScope) return;
  committedMeasurementScope = scope;
  committedMeasurementHeights.clear();
});

let itemKeySnapshot: readonly VirtualScrollerItemKey[] = Object.freeze([]);
let keySnapshotInitialized = false;
let reconciledStructureVersion: unknown;

function resolveEstimate(index: number): number {
  const key = itemKeySnapshot[index];
  const cached = key === undefined ? undefined : heightCache?.get(key);
  if (cached !== undefined) return cached;
  return estimateSize?.(index) ?? DEFAULT_ESTIMATE;
}

// TanStack learns the scroll offset only from the async `scroll` event, so
// after a programmatic jump it computes the rendered range from the old offset
// for one painted frame (blank viewport, stale `atEnd`). Report the landed
// offset synchronously after every non-smooth programmatic scroll instead.
let reportScrollOffset:
  | ((offset: number, isScrolling: boolean) => void)
  | null = null;

// Created once per component instance. Structural reconciliation replaces the
// immutable key accessor whenever any key in the sequence changes.
const virtualizer = createVirtualizer<HTMLDivElement, HTMLElement>({
  count: 0,
  getScrollElement: () => viewportEl,
  estimateSize: (index) => resolveEstimate(index),
  getItemKey: createItemKeyAccessor(itemKeySnapshot),
  observeElementOffset: (instance, callback) => {
    reportScrollOffset = callback;
    const unobserve = observeElementOffset(instance, callback);
    return () => {
      if (reportScrollOffset === callback) reportScrollOffset = null;
      unobserve?.();
    };
  },
  scrollToFn: (offset, options, instance) => {
    elementScroll(offset, options, instance);
    const element = instance.scrollElement;
    if (options.behavior !== "smooth" && element) {
      reportScrollOffset?.(element.scrollTop, false);
      // The range may be unchanged (no notify), but the end state is not.
      atEnd = followScrolling ? true : isAtEndShared();
    }
  },
});

// Stable instance reference (also ensures the adapter has attached its wrapped
// `setOptions`). The adapter mutates and re-emits this SAME object on every
// change, so Svelte's store->rune bridge can't detect updates by identity.
// We therefore mirror the bits the template needs into plain `$state`, written
// from the subscription callback below.
const instance = get(virtualizer);

let virtualItems = $state(instance.getVirtualItems());
let totalSize = $state(instance.getTotalSize());
// Rows inside the viewport proper (overscan excluded), for consumers that
// should only animate what the reader can see. Compared through a plain copy:
// syncFromVirtualizer runs inside the subscription effect, so reading the
// rune there would make that effect depend on it and resubscribe forever.
let visibleRange = $state(instance.range);
let lastVisibleRange = instance.range;
const renderedVirtualRows = $derived.by(() => {
  // Rows resolve by key (below), so a stale index is harmless. Filtering by
  // `items.length` dropped the last rows for one render whenever the list
  // shrank before the virtualizer caught up, remounting them.
  const inRange = virtualItems.filter((virtualRow) => virtualRow.index >= 0);
  const identities = deriveVirtualDomIdentities(
    inRange.map((virtualRow) => virtualRow.key as VirtualScrollerItemKey),
  );
  return inRange.map((virtualRow, index) => ({
    virtualRow,
    ...identities[index],
  }));
});

const FOLLOW_SETTLE_FRAMES = 8;
let followFrame: number | undefined;
let followSettleFrames = 0;
let postMeasurementFollowPending = false;
// True once this follow run issued its first `scrollToEnd`.
let followScrollPending = false;

function shouldFollowEnd(): boolean {
  return anchor === "end" && Boolean(followOutput);
}

function followBehavior(): VirtualScrollBehavior {
  return followOutput === "smooth" ? "smooth" : "auto";
}

function cancelFollowFrame() {
  if (followFrame === undefined) return;
  cancelAnimationFrame(followFrame);
  followFrame = undefined;
}

function schedulePostMeasurementFollow() {
  if (!shouldFollowEnd() || postMeasurementFollowPending) return;
  postMeasurementFollowPending = true;
  cancelFollowFrame();
  followSettleFrames = 0;

  // `resizeItem` updates the virtual total synchronously, while Svelte applies
  // the spacer's new DOM height at the end of the current microtask. Waiting
  // for that commit lets the browser accept the new maximum scrollTop before
  // paint instead of exposing one frame at the previous estimated bottom.
  void tick().then(() => {
    postMeasurementFollowPending = false;
    if (!viewportEl?.isConnected || !shouldFollowEnd()) return;

    followScrollToEnd("auto");
    syncFromVirtualizer();
    // virtual-core's own reconcile frame converges the target; only fall back
    // to the settle loop (which checks at-end before scrolling) if needed.
    if (!atEnd) scheduleFollowToEnd(3);
  });
}

function scheduleFollowToEnd(settleFrames = FOLLOW_SETTLE_FRAMES) {
  if (!shouldFollowEnd()) return;
  if (followSettleFrames === 0) followScrollPending = false;
  followSettleFrames = Math.max(followSettleFrames, settleFrames);
  if (followFrame !== undefined) return;

  followFrame = requestAnimationFrame(() => {
    followFrame = undefined;
    if (!shouldFollowEnd()) {
      followSettleFrames = 0;
      return;
    }

    // `scrollToEnd` schedules virtual-core's reconcile for the next frame, so
    // later settle frames re-issue it only while still short of the end. That
    // check runs after the reconcile frame, never alongside it.
    if (followScrollPending && isAtEndShared()) {
      atEnd = true;
    } else {
      followScrollPending = true;
      followScrollToEnd(followBehavior());
      syncFromVirtualizer();
    }
    followSettleFrames -= 1;
    if (followSettleFrames > 0 && !atEnd) {
      scheduleFollowToEnd(followSettleFrames);
    } else {
      followSettleFrames = 0;
    }
  });
}

// Plain mirror of `totalSize`: this runs inside effects, and reading the
// `$state` there would make those effects depend on what they write.
let syncedTotalSize = -1;

function syncFromVirtualizer() {
  virtualItems = instance.getVirtualItems();
  const nextTotalSize = instance.getTotalSize();
  if (nextTotalSize !== syncedTotalSize) {
    syncedTotalSize = nextTotalSize;
    // The spacer height (and so the scroll extent) changes now and again once
    // Svelte commits it; drop any max-offset read taken before either.
    scrollMetrics.invalidate();
    void tick().then(() => scrollMetrics.invalidate());
  }
  totalSize = nextTotalSize;
  const range = instance.range;
  if (
    range?.startIndex !== lastVisibleRange?.startIndex ||
    range?.endIndex !== lastVisibleRange?.endIndex
  ) {
    lastVisibleRange = range ? { ...range } : null;
    visibleRange = lastVisibleRange;
  }
  atEnd = isAtEndShared();
}

// Mount the virtualizer and mirror every internal notification into reactive
// state. This is the single long-lived subscription for the component's life.
$effect(() => {
  const unsubscribe = virtualizer.subscribe(syncFromVirtualizer);
  return unsubscribe;
});

// Reconcile dynamic options without recreating the virtualizer (preserves
// scroll/measurement state). Touching `viewportEl` re-runs this once the
// scroll element binds so `_willUpdate` can attach scroll listeners.
$effect(() => {
  void viewportEl;
  const shouldCaptureKeys =
    !keySnapshotInitialized ||
    structureVersion === undefined ||
    !Object.is(structureVersion, reconciledStructureVersion);
  const nextKeySnapshot = shouldCaptureKeys
    ? captureItemKeySnapshot(items, getKey)
    : itemKeySnapshot;
  const structuralKeysChanged =
    shouldCaptureKeys &&
    !itemKeySnapshotsEqual(itemKeySnapshot, nextKeySnapshot);
  // End-follow is deliberately independent of full structural detection: an
  // interior draft-to-tool replacement must refresh identity without pulling
  // a manually scrolled viewport back to the tail.
  const endChanged =
    nextKeySnapshot.length !== itemKeySnapshot.length ||
    !Object.is(nextKeySnapshot.at(-1), itemKeySnapshot.at(-1));
  itemKeySnapshot = nextKeySnapshot;
  keySnapshotInitialized = true;
  reconciledStructureVersion = structureVersion;

  instance.setOptions({
    count: items.length,
    overscan,
    anchorTo: anchor,
    followOnAppend: followOutput,
    paddingStart,
    // Rows revealed by index keep the same inset as the first row, so they
    // never land under an overlay or edge fade at the top.
    scrollPaddingStart: paddingStart,
    paddingEnd,
    ...(structuralKeysChanged
      ? { getItemKey: createItemKeyAccessor(nextKeySnapshot) }
      : {}),
    ...(scrollEndThreshold !== undefined ? { scrollEndThreshold } : {}),
    ...(gap !== undefined ? { gap } : {}),
  });
  syncFromVirtualizer();
  if (!shouldFollowEnd()) {
    cancelFollowFrame();
    followSettleFrames = 0;
  } else if (endChanged) {
    scheduleFollowToEnd();
  }
});

// Raw scroll events update `atEnd` with sub-range precision (the virtualizer
// only notifies on range changes, not every scrolled pixel).
function handleScroll() {
  atEnd = isAtEndShared();
}

let jumpFrame: number | undefined;

function cancelJumpFrame() {
  if (jumpFrame === undefined) return;
  cancelAnimationFrame(jumpFrame);
  jumpFrame = undefined;
}

function jumpToEnd() {
  const viewport = viewportEl;
  if (!viewport) return;
  cancelJumpFrame();
  const reducedMotion =
    typeof matchMedia === "function" &&
    matchMedia("(prefers-reduced-motion: reduce)").matches;
  const plan = planJumpToEnd(
    instance.getDistanceFromEnd(),
    viewport.clientHeight,
    reducedMotion,
  );
  if (plan.preJumpDistance === undefined) {
    instance.scrollToEnd({ behavior: plan.behavior });
    return;
  }
  const maxOffset = viewport.scrollHeight - viewport.clientHeight;
  instance.scrollToOffset(Math.max(0, maxOffset - plan.preJumpDistance), {
    behavior: "auto",
  });
  // Let the rows around the landing point render and measure first, so the
  // animated remainder targets a settled end instead of an estimated one.
  jumpFrame = requestAnimationFrame(() => {
    jumpFrame = undefined;
    instance.scrollToEnd({ behavior: plan.behavior });
  });
}

$effect(() => {
  void viewportEl;
  controller = {
    scrollToEnd: (opts) => instance.scrollToEnd(opts),
    jumpToEnd,
    scrollToIndex: (index, opts) => instance.scrollToIndex(index, opts),
    isAtEnd: (threshold) => instance.isAtEnd(threshold ?? scrollEndThreshold),
    getDistanceFromEnd: () => instance.getDistanceFromEnd(),
    getViewportElement: () => viewportEl,
    measureAll: enqueueAllMeasurements,
  } satisfies VirtualScrollerController;
});

// Every mount, ResizeObserver notification, explicit revision, and imperative
// measure request enters this one node-keyed batch. Numeric indexes are read
// only at flush time and validated against the current immutable key snapshot.
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- non-reactive by design
const registeredMeasureNodes = new Set<HTMLElement>();
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- non-reactive by design
const pendingMeasureNodes = new Set<HTMLElement>();
let measureFrame: number | undefined;
let resizeObserver: ResizeObserver | undefined;

function sharedResizeObserver(): ResizeObserver | undefined {
  if (resizeObserver || typeof ResizeObserver === "undefined")
    return resizeObserver;
  // ResizeObserver delivers after layout and before paint (including the
  // initial observation of a freshly mounted row). Commit right here so rows
  // never paint a frame at their estimated size/position; the resulting
  // spacer/transform updates land in the same frame via the microtask flush.
  resizeObserver = new ResizeObserver((entries) => {
    for (const entry of entries) {
      const node = entry.target as HTMLElement;
      if (registeredMeasureNodes.has(node)) pendingMeasureNodes.add(node);
    }
    scrollMetrics.invalidate();
    cancelMeasureFrame();
    flushMeasurements();
  });
  return resizeObserver;
}

function measurableHeight(node: HTMLElement): number | undefined {
  // Kept-mounted panes use display:none while inactive. Never let a hidden
  // zero overwrite either TanStack geometry or the persisted height cache.
  if (!node.isConnected || node.getClientRects().length === 0) return undefined;
  return node.offsetHeight;
}

function flushMeasurements() {
  measureFrame = undefined;
  if (pendingMeasureNodes.size === 0) return;

  // Phase 1: validate identity and read all heights before any virtualizer
  // write can trigger layout/scroll reconciliation.
  const measurements: Array<{
    index: number;
    key: VirtualScrollerItemKey;
    height: number;
  }> = [];
  for (const node of pendingMeasureNodes) {
    if (
      !registeredMeasureNodes.has(node) ||
      !measurementTargetIsCurrent(
        itemKeySnapshot,
        node.dataset.index,
        node.dataset.itemKey,
      )
    ) {
      continue;
    }
    const height = measurableHeight(node);
    const index = Number(node.dataset.index);
    const key = itemKeySnapshot[index];
    if (height !== undefined && key !== undefined) {
      measurements.push({ index, key, height });
    }
  }
  pendingMeasureNodes.clear();

  // Phase 2: resize only the index/key pairs proven current above.
  const cache = heightCache;
  let committedCount = 0;
  for (const { index, key, height } of measurements) {
    const previousHeight =
      committedMeasurementHeights.get(key) ?? cache?.get(key);
    if (!shouldCommitVirtualMeasurement(previousHeight, height)) {
      committedMeasurementHeights.set(key, height);
      continue;
    }
    instance.resizeItem(index, height);
    cache?.set(key, height);
    committedMeasurementHeights.set(key, height);
    committedCount += 1;
  }
  if (committedCount > 0) {
    syncFromVirtualizer();
    schedulePostMeasurementFollow();
  }
}

function queueMeasure(node: HTMLElement) {
  if (!registeredMeasureNodes.has(node)) return;
  pendingMeasureNodes.add(node);
  if (measureFrame === undefined) {
    measureFrame = requestAnimationFrame(flushMeasurements);
  }
}

function enqueueAllMeasurements() {
  for (const node of registeredMeasureNodes) queueMeasure(node);
}

function cancelMeasureFrame() {
  if (measureFrame === undefined) return;
  cancelAnimationFrame(measureFrame);
  measureFrame = undefined;
}

function measure(node: HTMLElement, measurementVersion: unknown) {
  let currentMeasurementVersion = measurementVersion;
  registeredMeasureNodes.add(node);
  sharedResizeObserver()?.observe(node);
  queueMeasure(node);

  return {
    update(nextMeasurementVersion: unknown) {
      if (Object.is(nextMeasurementVersion, currentMeasurementVersion)) return;
      currentMeasurementVersion = nextMeasurementVersion;
      queueMeasure(node);
    },
    destroy() {
      resizeObserver?.unobserve(node);
      registeredMeasureNodes.delete(node);
      pendingMeasureNodes.delete(node);
      if (pendingMeasureNodes.size === 0) cancelMeasureFrame();
    },
  };
}

$effect(() => {
  return () => {
    cancelFollowFrame();
    cancelJumpFrame();
    cancelMeasureFrame();
    scrollMetrics.dispose();
    postMeasurementFollowPending = false;
    resizeObserver?.disconnect();
    resizeObserver = undefined;
    registeredMeasureNodes.clear();
    pendingMeasureNodes.clear();
    committedMeasurementHeights.clear();
  };
});
</script>

<!-- A labelled region is intentionally focusable so native keyboard scrolling
     reaches the actual viewport rather than its non-scrolling wrapper. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  bind:this={viewportEl}
  class={cn(
    "virtual-scroller-viewport",
    horizontalScroll && "virtual-scroller-horizontal",
    viewportClass,
  )}
  role={viewportAriaLabel ? "region" : undefined}
  tabindex={viewportTabIndex}
  aria-label={viewportAriaLabel}
  onscroll={handleScroll}
>
  <div
    class={cn("virtual-scroller-spacer", className)}
    style:height={`${totalSize}px`}
  >
    {#each renderedVirtualRows as rendered (rendered.domKey)}
      {@const virtualRow = rendered.virtualRow}
      {@const resolved = resolveVirtualRowItem(
        items,
        virtualRow.key as VirtualScrollerItemKey,
        virtualRow.index,
        getKey,
      )}
      {#if resolved !== undefined}
        <!-- Snippet arguments are read as one object, so each one goes through
             its own `@const` (an equality-checked derived). Reading `resolved`
             or `virtualRow` there directly would re-run every row's props
             whenever the virtualizer recomputes its items. -->
        {@const item = resolved.item}
        {@const index = resolved.index}
        {@const visible =
          visibleRange !== null &&
          virtualRow.index >= visibleRange.startIndex &&
          virtualRow.index <= visibleRange.endIndex}
        <div
          class={cn("virtual-scroller-row", rowClass)}
          class:cv-auto={contentVisibility}
          data-index={virtualRow.index}
          data-item-key={rendered.encodedItemKey}
          use:measure={getMeasurementVersion?.(item, resolved.index)}
          style:transform={`translateY(${virtualRow.start}px)`}
          style:contain-intrinsic-size={contentVisibility
            ? `auto ${Math.max(1, Math.round(virtualRow.size))}px`
            : undefined}
        >
          {@render row({ item, index, visible })}
        </div>
      {/if}
    {/each}
  </div>
</div>

<style>
/* Rendered virtualization internals: the viewport scrolls and the spacer
     positions absolutely-placed rows. Escape-hatch layout scoped locally.
     Height is intentionally not set here — consumers size the viewport via
     `viewportClass` (e.g. `height: 100%` in a flex/grid cell, or `max-height`
     for an auto-sizing log box). */
.virtual-scroller-viewport {
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
  /* Reserve the scrollbar lane like every other scroll viewport, so rows keep
     the same gutter whether or not the list currently overflows. */
  scrollbar-gutter: stable;
  overflow-anchor: none;
}

.virtual-scroller-viewport.virtual-scroller-horizontal {
  overflow-x: auto;
}

.virtual-scroller-spacer {
  position: relative;
  width: 100%;
  min-width: 0;
}

.virtual-scroller-row {
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  min-width: 0;
}

/* Skip layout/paint for off-screen rows. `contain-intrinsic-size` (set inline
     from the virtualizer's known height) keeps skipped rows reporting an
     accurate height so measurement and scroll math stay correct. */
.virtual-scroller-row.cv-auto {
  content-visibility: auto;
}
</style>
