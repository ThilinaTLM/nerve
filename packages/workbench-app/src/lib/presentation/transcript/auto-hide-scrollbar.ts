import { createDebouncedTask } from "@nervekit/primitives";
import type { Attachment } from "svelte/attachments";

/** How long the scrollbar stays after the last scroll intent. */
const LINGER_MS = 1000;
/** Pointer distance from the right edge that counts as reaching for it. */
const EDGE_PX = 16;
const SCROLL_KEYS = new Set([
  "ArrowUp",
  "ArrowDown",
  "PageUp",
  "PageDown",
  "Home",
  "End",
  " ",
]);

/**
 * Shows a scroll container's scrollbar only while the user scrolls: on the
 * wheel, scroll keys, a pointer near the right edge, or while dragging the
 * thumb, then hides it `LINGER_MS` later. Scrolling the code does itself,
 * like following streamed output, never reveals it. Sets
 * `data-scrollbar="shown"` on the element the attachment is on; styles pick
 * that up (the events bubble from the scroll container inside it).
 */
export const autoHideScrollbar: Attachment<HTMLElement> = (element) => {
  let atEdge = false;
  let dragging = false;
  const hide = createDebouncedTask(() => {
    if (atEdge || dragging) return;
    delete element.dataset.scrollbar;
  }, LINGER_MS);
  const show = () => {
    element.dataset.scrollbar = "shown";
    hide.schedule();
  };
  const nearEdge = (event: PointerEvent) =>
    event.pointerType === "mouse" &&
    element.getBoundingClientRect().right - event.clientX <= EDGE_PX;

  const onPointerMove = (event: PointerEvent) => {
    const wasAtEdge = atEdge;
    atEdge = nearEdge(event);
    if (atEdge) show();
    else if (wasAtEdge) hide.schedule();
  };
  const onPointerLeave = () => {
    atEdge = false;
    if (!dragging) hide.schedule();
  };
  const onPointerDown = (event: PointerEvent) => {
    if (!nearEdge(event)) return;
    dragging = true;
    show();
  };
  const onPointerUp = () => {
    if (!dragging) return;
    dragging = false;
    hide.schedule();
  };
  // Only keys aimed at the scroll container itself (a direct child) scroll
  // it; keys typed in rows, like a question's answer box, do not.
  const onKeyDown = (event: KeyboardEvent) => {
    const target = event.target;
    if (
      SCROLL_KEYS.has(event.key) &&
      target instanceof HTMLElement &&
      target.parentElement === element
    ) {
      show();
    }
  };

  element.addEventListener("wheel", show, { passive: true });
  element.addEventListener("touchmove", show, { passive: true });
  element.addEventListener("pointermove", onPointerMove);
  element.addEventListener("pointerleave", onPointerLeave);
  element.addEventListener("pointerdown", onPointerDown);
  window.addEventListener("pointerup", onPointerUp);
  element.addEventListener("keydown", onKeyDown);
  return () => {
    hide.cancel();
    element.removeEventListener("wheel", show);
    element.removeEventListener("touchmove", show);
    element.removeEventListener("pointermove", onPointerMove);
    element.removeEventListener("pointerleave", onPointerLeave);
    element.removeEventListener("pointerdown", onPointerDown);
    window.removeEventListener("pointerup", onPointerUp);
    element.removeEventListener("keydown", onKeyDown);
  };
};
