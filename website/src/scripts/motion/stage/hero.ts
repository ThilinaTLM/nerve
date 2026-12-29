/* §1 Hero.
 *
 * On load the workbench rises into place; on scroll it lifts away slowly. The film inside it is `scripts/marketing/hero-workbench.ts`.
 */

import { allowEntrance, gsap, q, qa } from "./runtime";

export function heroStage(): void {
  const hero = q("[data-hero]");
  if (!hero) return;

  const deck = q("[data-hero-deck]", hero);
  const copy = q("[data-hero-copy]", hero);

  /* The hero owns its own entrance, so the generic reveal pass must not claim
   * these wrappers as well. */
  for (const wrapper of qa("[data-reveal]", hero)) {
    wrapper.classList.add("is-revealed");
  }

  /* The entrance moves the art and the scroll moves its wrapper, so the two
   * never write the same transform. */
  const art = q("[data-hero-workbench]", hero);
  if (art && allowEntrance) {
    gsap.from(art, {
      y: 32,
      opacity: 0,
      duration: 1.8,
      ease: "settle",
      clearProps: "transform,opacity",
    });
    /* One brightness pulse through the dendrite canvas, timed to land with
     * the deck. `dendrite-field.ts` owns the rendering. */
    gsap.delayedCall(0.8, () =>
      window.dispatchEvent(new CustomEvent("nerve:hero-charge")),
    );
  }

  const out = gsap.timeline({
    scrollTrigger: {
      trigger: hero,
      start: "top top",
      end: "bottom top",
      scrub: 0.6,
    },
    defaults: { ease: "none" },
  });
  /* Transforms, not custom properties: those are inherited, and would restyle
   * the whole drawing on every scrolled frame. */
  if (deck) out.fromTo(deck, { y: 0 }, { y: -28 }, 0);
  if (copy) out.fromTo(copy, { y: 0 }, { y: 22 }, 0);
}
