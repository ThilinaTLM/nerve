/**
 * Measures how many list items fit inside a region so a list can fill the
 * available space exactly and hand the remainder to a "See more" affordance
 * instead of scrolling. Items may be bare rows or row cards, so the stride is
 * taken from the list's first child plus the list's row gap.
 */
export interface PanelRowFitOptions {
  /** Region that bounds the list; its height defines the budget. */
  readonly region: () => HTMLElement | null | undefined;
  /** Optional footer inside the region reserved below the list. */
  readonly footer?: () => HTMLElement | null | undefined;
  /** Total row count; re-measures whenever it changes. */
  readonly total: () => number;
}

export interface PanelRowFit {
  /** Rows that fit right now. Starts unbounded so the first paint is complete. */
  readonly count: number;
  /**
   * Region height that shows every row without a footer, in pixels; 0 until
   * measured. Hosts use it to reserve space whose size does not depend on
   * `count`.
   */
  readonly naturalHeight: number;
}

export function createPanelRowFit(options: PanelRowFitOptions): PanelRowFit {
  let count = $state(Number.MAX_SAFE_INTEGER);
  let naturalHeight = $state(0);
  let rowHeight = 0;
  let frame: number | undefined;

  function measure(): void {
    const region = options.region();
    const list = region?.querySelector<HTMLElement>("[data-panel-list]");
    if (!region || !list) return;

    const listStyle = getComputedStyle(list);
    const rowGap = Number.parseFloat(listStyle.rowGap) || 0;
    const item = list.firstElementChild;
    if (item) rowHeight = item.getBoundingClientRect().height + rowGap;
    if (rowHeight <= 0) return;

    const listPadding =
      Number.parseFloat(listStyle.paddingTop) +
      Number.parseFloat(listStyle.paddingBottom);
    const footerHeight =
      options.footer?.()?.getBoundingClientRect().height ?? 0;
    const regionTop = region.getBoundingClientRect().top;
    const listTop = list.getBoundingClientRect().top;
    const total = options.total();
    const natural =
      total > 0
        ? listTop - regionTop + listPadding + total * rowHeight - rowGap
        : 0;
    if (natural !== naturalHeight) naturalHeight = natural;
    // Measuring from the list's top keeps section headers above it out of the budget.
    const available =
      region.getBoundingClientRect().bottom -
      listTop -
      footerHeight -
      listPadding;
    // Allow a small subpixel tolerance so app zoom and rem rounding do not
    // unnecessarily leave room for an additional complete row.
    // The last item carries no trailing gap, so give the budget one back.
    const next = Math.max(0, Math.floor((available + rowGap + 2) / rowHeight));
    if (next !== count) count = next;
  }

  function schedule(): void {
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      frame = undefined;
      measure();
    });
  }

  $effect(() => {
    const region = options.region();
    if (!region || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(schedule);
    observer.observe(region);
    schedule();
    return () => {
      observer.disconnect();
      if (frame !== undefined) cancelAnimationFrame(frame);
    };
  });

  $effect(() => {
    options.total();
    options.footer?.();
    queueMicrotask(schedule);
  });

  return {
    get count() {
      return count;
    },
    get naturalHeight() {
      return naturalHeight;
    },
  };
}
