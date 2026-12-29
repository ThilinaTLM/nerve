/* The scroll story: one drawing that becomes the next (`ScrollStory.astro`).
 *
 * Scene i belongs to step i, and one step is one second of the timeline. The
 * scroll drives it, so it runs backwards too. Around the border of two steps
 * the old details leave, the shapes morph, and the new details settle in; the
 * middle of a step is still, except for the loops in `story-art.css`.
 */

import { MorphSVGPlugin } from "gsap/MorphSVGPlugin";
import { gears, storyScenes } from "../../marketing/story-shapes";
import { gsap, q, qa, ScrollTrigger } from "./runtime";

gsap.registerPlugin(MorphSVGPlugin);

const GEARS = storyScenes.findIndex((scene) => scene.id === "rust");
/* Degrees per second of the big gear. */
const SPIN = 7;

interface Slab {
  parts: SVGPathElement[];
  face: SVGPathElement;
  depth: number;
  light: number;
  drawn: string;
  placed: string;
}

/* Details settle in one after the other; lines draw themselves. */
function build(
  timeline: gsap.core.Timeline,
  layers: SVGGElement[],
  at: number,
  length: number,
): void {
  const parts = layers.flatMap((layer) => qa<SVGElement>("[data-part]", layer));
  const lines = layers.flatMap((layer) =>
    qa<SVGPathElement>("[data-draw]", layer),
  );
  const step = { duration: length * 0.45, immediateRender: false };
  if (lines.length > 0)
    timeline.fromTo(
      lines,
      { strokeDasharray: "1 1", strokeDashoffset: 1 },
      {
        ...step,
        strokeDashoffset: 0,
        ease: "power1.inOut",
        stagger: { amount: length * 0.3 },
      },
      at,
    );
  timeline.fromTo(
    parts,
    { opacity: 0, y: 12 },
    {
      ...step,
      opacity: 1,
      y: 0,
      ease: "power2.out",
      stagger: { amount: length * 0.55 },
    },
    at,
  );
}

export function storyStage(): void {
  const story = q("[data-story]");
  const stage = q("[data-story-stage]", story ?? undefined);
  const steps = q("[data-story-steps]", story ?? undefined);
  if (!story || !stage || !steps) return;

  story.dataset.live = "";
  const backs = qa<SVGGElement>("[data-story-back]", stage);
  const fronts = qa<SVGGElement>("[data-story-front]", stage);
  const copies = qa("[data-story-copy]", steps);
  const dots = qa(".story-dots span", stage);
  const wheels = qa<SVGGElement>("[data-gear]", stage);
  const last = storyScenes.length - 1;

  const slabs = qa<SVGGElement>("[data-story-shape]", stage).map(
    (group, i): Slab => {
      const parts = qa<SVGPathElement>("path", group);
      return {
        parts,
        face: parts[1]!,
        depth: storyScenes[0]!.shapes[i]!.depth,
        light: 1,
        drawn: "",
        placed: "",
      };
    },
  );

  /* `turned` is how far the gears have run, `hold` is 1 while they are gears.
   * A gear looks the same after each tooth, so its outline only ever turns by
   * a part of one, and that part goes to 0 before it morphs. */
  const spin = { turned: 0, hold: 0 };

  const paint = (): void => {
    slabs.forEach((slab, i) => {
      const [edge, , light] = slab.parts;
      const d = slab.face.getAttribute("d") ?? "";
      if (d !== slab.drawn) {
        slab.drawn = d;
        edge!.setAttribute("d", d);
        light!.setAttribute("d", d);
      }
      const gear = gears[i];
      let turn = "";
      if (gear && spin.hold > 0) {
        const tooth = 360 / gears[1]!.teeth;
        const part = gsap.utils.wrap(-tooth / 2, tooth / 2, spin.turned);
        const ratio = i === 1 ? 1 : -gears[1]!.teeth / gear.teeth;
        turn = ` rotate(${(part * ratio * spin.hold).toFixed(2)} ${gear.x} ${gear.y})`;
      }
      const placed = `${slab.depth.toFixed(2)} ${slab.light.toFixed(2)}${turn}`;
      if (placed === slab.placed) return;
      slab.placed = placed;
      edge!.setAttribute(
        "transform",
        `translate(0 ${slab.depth.toFixed(2)})${turn}`,
      );
      edge!.setAttribute("stroke-width", (slab.depth * 1.4).toFixed(2));
      slab.face.setAttribute("transform", turn);
      light!.setAttribute("transform", turn);
      light!.setAttribute("opacity", slab.light.toFixed(2));
    });
  };

  const turnGears = (_time: number, elapsed: number): void => {
    if (spin.hold < 1) return;
    spin.turned += (SPIN * Math.min(elapsed, 50)) / 1000;
    for (const wheel of wheels) {
      const i = Number(wheel.dataset.gear);
      const gear = gears[i]!;
      const ratio = i === 1 ? 1 : -gears[1]!.teeth / gear.teeth;
      wheel.setAttribute(
        "transform",
        `rotate(${(spin.turned * ratio).toFixed(2)} ${gear.x} ${gear.y})`,
      );
    }
    paint();
  };

  let scene = -1;
  let onScreen = false;
  const wake = (): void => {
    [backs, fronts].forEach((layers) =>
      layers.forEach((layer, i) =>
        layer.toggleAttribute("data-awake", onScreen && i === scene),
      ),
    );
    gsap.ticker.remove(turnGears);
    if (onScreen && scene === GEARS) gsap.ticker.add(turnGears);
  };
  const show = (next: number): void => {
    if (next === scene) return;
    scene = next;
    stage.dataset.scene = String(scene);
    dots.forEach((dot, i) => dot.toggleAttribute("data-on", i === scene));
    wake();
  };

  /* The height at which a step takes over: where its words come to rest
   * beside the drawing on wide screens, and below it on narrow ones. */
  const line = (): string =>
    matchMedia("(min-width: 860px)").matches ? "55%" : "80%";

  const film = gsap.timeline({
    defaults: { ease: "power2.inOut" },
    paused: true,
    onUpdate: paint,
  });

  for (let next = 1; next <= last; next++) {
    const before = [backs[next - 1]!, fronts[next - 1]!];
    const after = [backs[next]!, fronts[next]!];
    gsap.set(after, { autoAlpha: 0 });

    film.fromTo(
      before,
      { autoAlpha: 1 },
      { autoAlpha: 0, duration: 0.11, ease: "none", immediateRender: false },
      next - 0.33,
    );
    slabs.forEach((slab, i) => {
      const drawn = storyScenes[next]!.shapes[i]!;
      const at = next - 0.26 + (i % 6) * 0.008;
      /* Shapes with the same corners morph point by point. The shield and the
       * gears have their own, so there the plugin finds the best match. */
      const free = i in gears && next >= GEARS - 1 && next <= GEARS + 1;
      film.to(
        slab.face,
        {
          morphSVG: { shape: drawn.path, shapeIndex: free ? "auto" : 0 },
          duration: 0.32,
        },
        at,
      );
      film.to(
        slab,
        {
          depth: drawn.depth,
          light: next === GEARS && i in gears ? 0 : 1,
          duration: 0.32,
        },
        at,
      );
    });
    film.fromTo(
      after,
      { autoAlpha: 0 },
      { autoAlpha: 1, duration: 0.02, ease: "none", immediateRender: false },
      next + 0.08,
    );
    build(film, after, next + 0.08, 0.28);
  }

  film.fromTo(
    spin,
    { hold: 0 },
    { hold: 1, duration: 0.04, immediateRender: false },
    GEARS + 0.2,
  );
  film.fromTo(
    spin,
    { hold: 1 },
    { hold: 0, duration: 0.12, immediateRender: false },
    GEARS + 0.6,
  );

  copies.forEach((copy, i) => {
    const parts = [...copy.children];
    if (i > 0)
      film.fromTo(
        parts,
        { opacity: 0, y: 44 },
        { opacity: 1, y: 0, duration: 0.2, stagger: 0.05, ease: "power2.out" },
        i - 0.02,
      );
    if (i < last)
      film.fromTo(
        parts,
        { opacity: 1, y: 0 },
        {
          opacity: 0,
          y: -36,
          duration: 0.16,
          stagger: 0.03,
          ease: "power1.in",
          immediateRender: false,
        },
        i + 0.72,
      );
  });

  /* Keep the timeline as long as the steps, so scene i starts at time i. */
  film.set({}, {}, storyScenes.length);
  /* Work out every morph now, not in the middle of a scroll. */
  film.progress(1).progress(0);

  ScrollTrigger.create({
    trigger: steps,
    start: () => `top ${line()}`,
    end: () => `bottom ${line()}`,
    animation: film,
    scrub: 0.7,
    onUpdate: ({ progress }) =>
      show(Math.min(last, Math.floor(progress * storyScenes.length))),
  });

  const arrival = gsap.timeline({
    scrollTrigger: {
      trigger: stage,
      start: "top 85%",
      end: "top 20%",
      scrub: 0.7,
    },
  });
  build(arrival, [backs[0]!, fronts[0]!], 0, 1);

  show(0);
  ScrollTrigger.create({
    trigger: story,
    start: "top bottom",
    end: "bottom top",
    onToggle: ({ isActive }) => {
      onScreen = isActive;
      wake();
    },
  });
}
