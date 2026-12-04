import { untrack } from "svelte";
import { claimCenterScroll } from "$lib/presentation/shell/center-scroll-claim";
import {
  followScrollTop,
  isScrollKey,
  pressOnScrollbar,
  readPointDirection,
  viewportStartBlock,
  type VerticalSpan,
} from "./read-aloud-follow";
import { resolveHighlightTargets } from "./read-aloud-highlight";
import { speechPlayer } from "./speech-player.svelte";

const MARKDOWN_ROOT = ".markdown-rendered";

function prefersReducedMotion(): boolean {
  return (
    typeof matchMedia !== "undefined" &&
    matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function editable(target: EventTarget | null): boolean {
  return (
    target instanceof Element &&
    Boolean(target.closest("input, textarea, select, [contenteditable]"))
  );
}

/**
 * Follows the reading of the document `key()` in its scroll pane: keeps the
 * sentence (or block) being read in the follow band with smooth scrolling. A
 * wheel, touch, key or scrollbar scroll by the user stops following (the
 * reading goes on) until `backToReading`.
 */
export class ReadAloudFollow {
  following = $state(true);
  direction = $state<"up" | "down">("down");

  #key: () => string | undefined;
  #viewport: HTMLElement | undefined;

  constructor(key: () => string | undefined) {
    this.#key = key;
  }

  /** Watches `viewport` (the scroll element); returns the cleanup. */
  attach(viewport: HTMLElement): () => void {
    this.#viewport = viewport;
    const manual = () => this.scrolledAway();
    const onKey = (event: KeyboardEvent) => {
      if (isScrollKey(event.key) && !editable(event.target)) manual();
    };
    const onPress = (event: PointerEvent) => {
      if (event.target !== viewport) return;
      if (
        pressOnScrollbar({
          offsetX: event.offsetX,
          offsetY: event.offsetY,
          clientWidth: viewport.clientWidth,
          clientHeight: viewport.clientHeight,
        })
      )
        manual();
    };
    const onScroll = () => {
      if (!this.following) this.#updateDirection();
    };
    const passive = { passive: true } as const;
    viewport.addEventListener("wheel", manual, passive);
    viewport.addEventListener("touchmove", manual, passive);
    viewport.addEventListener("keydown", onKey);
    viewport.addEventListener("pointerdown", onPress);
    viewport.addEventListener("scroll", onScroll, passive);

    // Returning to a document being read (the pane remounts) jumps to the
    // read point as soon as the Markdown has rendered, not at the next sentence.
    // The tab's scroll restoration would put back the old position, so the
    // pane claims its scroll first (again next frame, after the tab activates).
    let rendered: MutationObserver | undefined;
    let claimFrame: number | undefined;
    if (untrack(() => this.#reading())) {
      this.following = true;
      claimCenterScroll(viewport);
      claimFrame = requestAnimationFrame(() => {
        claimFrame = undefined;
        claimCenterScroll(viewport);
        if (this.#reading() && this.following)
          this.#scrollToReadPoint("instant");
      });
      if (!this.#scrollToReadPoint("instant")) {
        rendered = new MutationObserver(() => {
          if (!this.#reading() || !this.following) rendered?.disconnect();
          else if (this.#scrollToReadPoint("instant")) rendered?.disconnect();
        });
        rendered.observe(viewport, { childList: true, subtree: true });
      }
    }

    const stopWatching = $effect.root(() => {
      $effect(() => {
        if (!this.#reading()) {
          this.following = true;
          return;
        }
        // The read point moves with the highlight or the block.
        void speechPlayer.highlight;
        void speechPlayer.currentBlock;
        untrack(() => {
          if (this.following) this.#scrollToReadPoint("smooth");
        });
      });
    });

    return () => {
      rendered?.disconnect();
      if (claimFrame !== undefined) cancelAnimationFrame(claimFrame);
      stopWatching();
      viewport.removeEventListener("wheel", manual);
      viewport.removeEventListener("touchmove", manual);
      viewport.removeEventListener("keydown", onKey);
      viewport.removeEventListener("pointerdown", onPress);
      viewport.removeEventListener("scroll", onScroll);
      if (this.#viewport === viewport) this.#viewport = undefined;
    };
  }

  /** Scrolls back to the read point now and follows again. */
  backToReading(): void {
    this.following = true;
    this.#scrollToReadPoint("smooth");
  }

  /** A manual scroll while reading: stop following (the reading goes on). */
  scrolledAway(): void {
    if (!this.#reading()) return;
    this.following = false;
    this.#updateDirection();
  }

  startBlock(): number {
    const viewport = this.#viewport;
    const container = viewport?.querySelector(MARKDOWN_ROOT);
    if (!viewport || !container) return 0;
    const origin = viewport.getBoundingClientRect().top;
    return viewportStartBlock({
      scrollTop: viewport.scrollTop,
      viewportHeight: viewport.clientHeight,
      blocks: Array.from(container.children, (element) => {
        const rect = element.getBoundingClientRect();
        return { top: rect.top - origin, bottom: rect.bottom - origin };
      }),
    });
  }

  blockAt(target: EventTarget | null): number | undefined {
    let node: Element | null =
      target instanceof Element
        ? target
        : target instanceof Node
          ? target.parentElement
          : null;
    while (node?.parentElement) {
      const parent: Element = node.parentElement;
      if (parent.matches(MARKDOWN_ROOT))
        return Array.prototype.indexOf.call(parent.children, node);
      node = parent;
    }
    return undefined;
  }

  #reading(): boolean {
    const key = this.#key();
    return Boolean(key && speechPlayer.isReading(key));
  }

  /** Brings the read point into the follow band; false while it cannot be measured yet. */
  #scrollToReadPoint(behavior: "instant" | "smooth"): boolean {
    const viewport = this.#viewport;
    const point = this.#readPoint();
    if (!viewport || !point || viewport.clientHeight <= 0) return false;
    const top = followScrollTop({
      scrollTop: viewport.scrollTop,
      viewportHeight: viewport.clientHeight,
      point,
    });
    if (top !== undefined)
      viewport.scrollTo({
        top,
        behavior: prefersReducedMotion() ? "instant" : behavior,
      });
    return true;
  }

  #updateDirection(): void {
    const viewport = this.#viewport;
    const point = this.#readPoint();
    if (viewport && point)
      this.direction = readPointDirection(point, viewport.clientHeight);
  }

  /** The sentence (or block) being read, relative to the viewport's top edge. */
  #readPoint(): VerticalSpan | undefined {
    const viewport = this.#viewport;
    const container = viewport?.querySelector(MARKDOWN_ROOT);
    if (!viewport || !container) return undefined;
    const rects: DOMRect[] = [];
    const highlight = speechPlayer.highlight;
    if (highlight && highlight.key === this.#key()) {
      const { ranges, blocks } = resolveHighlightTargets(
        container,
        highlight.segments,
        true,
      );
      for (const target of [...ranges, ...blocks])
        rects.push(target.getBoundingClientRect());
    }
    if (!rects.length && speechPlayer.currentBlock !== undefined) {
      const block = container.children[speechPlayer.currentBlock];
      if (block) rects.push(block.getBoundingClientRect());
    }
    if (!rects.length) return undefined;
    const origin = viewport.getBoundingClientRect().top;
    return {
      top: Math.min(...rects.map((rect) => rect.top)) - origin,
      bottom: Math.max(...rects.map((rect) => rect.bottom)) - origin,
    };
  }
}
