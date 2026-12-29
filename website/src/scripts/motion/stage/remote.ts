import { gsap, q, ScrollTrigger } from "./runtime";

/* The phones start as one and fan out as they scroll into view, while the
 * network behind them draws itself (`RemoteSection.astro` and
 * `StoryNetwork.astro` turn --fan into places and line lengths). */
export function remoteStage(): void {
  const phones = q("[data-remote-phones]");
  if (!phones) return;
  gsap.fromTo(
    phones,
    { "--fan": 0 },
    {
      "--fan": 1,
      ease: "none",
      scrollTrigger: {
        trigger: phones,
        start: "top 85%",
        end: "top 20%",
        scrub: 0.8,
      },
    },
  );

  /* Its impulses run only while someone can see them. */
  const net = q("[data-remote-net]", phones);
  if (!net) return;
  ScrollTrigger.create({
    trigger: phones,
    start: "top bottom",
    end: "bottom top",
    onToggle: ({ isActive }) => net.toggleAttribute("data-awake", isActive),
  });
}
