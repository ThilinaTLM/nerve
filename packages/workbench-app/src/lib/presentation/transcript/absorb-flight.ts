/**
 * The chip that carries a member into its collapsed tool group: it leaves
 * from where the member's card was and lands on the group's icon. It lives
 * in a fixed overlay on the document, so the virtual list can move or
 * recycle rows under it; the target is read every frame because the group
 * header moves while the gap the card left closes.
 */

const FLIGHT_MS = 560;
const LAND_MS = 360;

type Flight = {
  label: string;
  /** Where the member's card was when it started to leave. */
  from: DOMRect;
  /** The group icon. */
  target: HTMLElement;
  /** Called once when the chip lands, or right away when it cannot fly. */
  onLand: () => void;
};

/** Visible part of the scroller the target sits in. */
function visibleArea(target: HTMLElement): DOMRect | undefined {
  return target.closest(".virtual-scroller-viewport")?.getBoundingClientRect();
}

function inside(rect: DOMRect, area: DOMRect): boolean {
  return rect.bottom > area.top && rect.top < area.bottom;
}

function easeInOut(t: number): number {
  return t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
}

/**
 * Flies a chip into the group. Without a visible start and target (a group
 * header scrolled out of view) there is nothing to follow, so it lands at
 * once. Returns a cancel that removes the chip and still lands.
 */
export function flyIntoGroup({
  label,
  from,
  target,
  onLand,
}: Flight): () => void {
  let landed = false;
  const land = () => {
    if (landed) return;
    landed = true;
    onLand();
  };
  const area = visibleArea(target);
  if (
    !area ||
    !inside(from, area) ||
    !inside(target.getBoundingClientRect(), area)
  ) {
    land();
    return () => {};
  }

  const chip = document.createElement("div");
  chip.setAttribute("aria-hidden", "true");
  chip.className =
    "pointer-events-none fixed top-0 left-0 z-50 flex h-6 origin-left items-center whitespace-nowrap rounded-full border border-primary-strong bg-card px-2.5 font-mono text-caption text-foreground shadow-overlay";
  chip.textContent = label;
  document.body.append(chip);

  const start = { x: from.left + 8, y: from.top + 4 };
  const began = performance.now();
  let frame = 0;
  const step = (now: number) => {
    const t = Math.min(1, (now - began) / FLIGHT_MS);
    const eased = easeInOut(t);
    const icon = target.getBoundingClientRect();
    if (!target.isConnected) {
      finish();
      return;
    }
    const end = { x: icon.left - 4, y: icon.top - 4 };
    // A slight bow toward the icon column on the left, never across the text.
    const bow = -Math.sin(Math.PI * eased) * 10;
    const x = start.x + (end.x - start.x) * eased + bow;
    const y = start.y + (end.y - start.y) * eased;
    chip.style.transform = `translate(${x}px, ${y}px) scale(${1 - 0.65 * eased})`;
    chip.style.opacity = String(t < 0.8 ? 1 : (1 - t) / 0.2);
    if (t < 1) frame = requestAnimationFrame(step);
    else finish();
  };
  const finish = () => {
    cancelAnimationFrame(frame);
    chip.remove();
    if (!landed && target.isConnected) bump(target);
    land();
  };
  frame = requestAnimationFrame(step);
  return finish;
}

/** The icon takes the member in: it bumps and sends out a ring. */
function bump(icon: HTMLElement): void {
  const box = icon.getBoundingClientRect();
  const ring = document.createElement("div");
  ring.setAttribute("aria-hidden", "true");
  ring.className =
    "pointer-events-none fixed top-0 left-0 z-50 size-3.5 rounded-full border border-primary";
  ring.style.translate = `${box.left + box.width / 2 - 7}px ${box.top + box.height / 2 - 7}px`;
  document.body.append(ring);
  ring
    .animate(
      [
        { transform: "scale(0.6)", opacity: 0.7 },
        { transform: "scale(2.2)", opacity: 0 },
      ],
      { duration: LAND_MS + 120, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
    )
    .finished.then(
      () => ring.remove(),
      () => ring.remove(),
    );
  icon.animate(
    [
      { transform: "scale(1)" },
      { transform: "scale(1.3)", offset: 0.35 },
      { transform: "scale(1)" },
    ],
    { duration: LAND_MS, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
  );
}
