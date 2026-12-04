/**
 * Pure parts of following a document reading in its scroll pane: where to
 * scroll so the read point stays in view, which way it lies once the user
 * scrolled away, and where a reading started from the pill begins.
 */

/** Vertical extent in px, relative to the top edge of the scroll viewport. */
export type VerticalSpan = { top: number; bottom: number };

/** The part of the viewport (fractions of its height) the read point is kept in. */
export const FOLLOW_BAND = { top: 0.2, bottom: 0.7 } as const;

/** Below this scroll offset the pane counts as scrolled to the top. */
const AT_TOP_PX = 4;

/**
 * The scroll offset that brings `point` back into the follow band, or
 * undefined while it is inside. A point outside lands at the band's top, so
 * the pane moves in a few larger steps rather than every sentence. A point
 * taller than the band counts as inside while its top is in the band.
 */
export function followScrollTop(input: {
  scrollTop: number;
  viewportHeight: number;
  point: VerticalSpan;
  band?: { top: number; bottom: number };
}): number | undefined {
  const { scrollTop, viewportHeight, point, band = FOLLOW_BAND } = input;
  if (viewportHeight <= 0) return undefined;
  const bandTop = viewportHeight * band.top;
  const bandBottom = viewportHeight * band.bottom;
  const topInBand = point.top >= bandTop && point.top <= bandBottom;
  const tall = point.bottom - point.top > bandBottom - bandTop;
  if (topInBand && (point.bottom <= bandBottom || tall)) return undefined;
  return Math.max(0, Math.round(scrollTop + point.top - bandTop));
}

/** Which way "Back to reading" points: up when the read point is above the viewport's middle. */
export function readPointDirection(
  point: VerticalSpan,
  viewportHeight: number,
): "up" | "down" {
  return (point.top + point.bottom) / 2 < viewportHeight / 2 ? "up" : "down";
}

/**
 * Where a reading started from the pill begins: block 0 at the top of the
 * document, else the first top-level block whose top is in the viewport, else
 * the block that spans it.
 */
export function viewportStartBlock(input: {
  scrollTop: number;
  viewportHeight: number;
  blocks: readonly VerticalSpan[];
}): number {
  const { scrollTop, viewportHeight, blocks } = input;
  if (scrollTop <= AT_TOP_PX) return 0;
  const visible = blocks.findIndex(
    (block) => block.top >= 0 && block.top < viewportHeight,
  );
  if (visible >= 0) return visible;
  const spanning = blocks.findIndex((block) => block.bottom > 0);
  return spanning >= 0 ? spanning : 0;
}

const SCROLL_KEYS = new Set([
  "ArrowUp",
  "ArrowDown",
  "PageUp",
  "PageDown",
  "Home",
  "End",
  " ",
]);

/** Keys that scroll a focused pane (a manual scroll). */
export function isScrollKey(key: string): boolean {
  return SCROLL_KEYS.has(key);
}

/** Whether a press on the scroll element itself hit its native scrollbar. */
export function pressOnScrollbar(press: {
  offsetX: number;
  offsetY: number;
  clientWidth: number;
  clientHeight: number;
}): boolean {
  return (
    press.offsetX >= press.clientWidth || press.offsetY >= press.clientHeight
  );
}
