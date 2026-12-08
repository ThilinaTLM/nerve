/** Rows of the transcript's virtual list that are in view. */
type VisibleRows = { first: number; firstStart: number };

function visibleRows(viewport: HTMLElement): VisibleRows | undefined {
  const bounds = viewport.getBoundingClientRect();
  let first = Infinity;
  let firstStart = Infinity;
  let last = -1;
  for (const row of viewport.querySelectorAll<HTMLElement>(
    ":scope > * > .virtual-scroller-row",
  )) {
    const index = Number(row.dataset.index);
    if (!Number.isFinite(index)) continue;
    const rect = row.getBoundingClientRect();
    if (rect.bottom <= bounds.top + 4 || rect.top >= bounds.bottom - 4)
      continue;
    first = Math.min(first, index);
    last = Math.max(last, index);
    if (rect.top >= bounds.top - 4) firstStart = Math.min(firstStart, index);
  }
  if (first === Infinity) return undefined;
  return { first, firstStart: Math.min(firstStart, last + 1) };
}

/**
 * The user message row to jump to from the current scroll position: the
 * previous one above the first fully visible row, or the next one below the
 * first visible row. Undefined at either end.
 */
export function messageStepTarget(
  viewport: HTMLElement,
  messageRows: readonly number[],
  direction: -1 | 1,
): number | undefined {
  const current = visibleRows(viewport) ?? { first: 0, firstStart: 0 };
  return direction < 0
    ? messageRows.findLast((index) => index < current.firstStart)
    : messageRows.find((index) => index > current.first);
}
