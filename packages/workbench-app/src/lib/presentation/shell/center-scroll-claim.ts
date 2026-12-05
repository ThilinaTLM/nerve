/**
 * Dispatched (bubbling) from inside a center tab by a pane that positions its
 * own scroll when it remounts, e.g. read aloud jumping to the read point. The
 * tab's scroll restoration then stands down, as it does for a user scroll.
 */
export const CENTER_SCROLL_CLAIM_EVENT = "nerve:center-scroll-claim";

export function claimCenterScroll(element: HTMLElement): void {
  element.dispatchEvent(
    new Event(CENTER_SCROLL_CLAIM_EVENT, { bubbles: true }),
  );
}
