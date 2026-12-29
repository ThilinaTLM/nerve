/* Plays the hero film on the drawn window (`HeroWorkbench.astro`).
 *
 * The markup holds every chapter in its finished state. Each chapter has one
 * GSAP timeline that plays the way there, so one clock drives the camera, the
 * typing, the steps and the chapter bar, and pausing stops all of them. The
 * film waits for the window to be in view and stops when it leaves.
 *
 * With reduced motion GSAP is not loaded, and a chapter button shows that
 * chapter finished.
 */

import type { gsap as Gsap } from "gsap";
import { heroPrompts } from "./hero-prompts";

/* A shot: the point of the window at the centre of the frame, as a fraction
 * of its size from the middle, then zoom and angles. */
type Shot = {
  x: number;
  y: number;
  zoom: number;
  rx: number;
  ry: number;
  rz: number;
};

const MOVE = 2.8;
const ENTER = 0.8;
const TYPE = 0.036;
const RUN = 1.1;
const FINAL_HOLD = 3.2;
/* A little longer than the cross-fade of the chapter parts in CSS. */
const FADE = 0.75;
/* How much of the art must show before the film starts, and to keep it going. */
const START_AT = 0.5;
const STOP_AT = 0.12;

const art = document.querySelector<HTMLElement>("[data-hero-workbench]");
if (art) void start(art);

async function start(art: HTMLElement): Promise<void> {
  const chapters = [
    ...art.querySelectorAll<HTMLButtonElement>("[data-wb-chapter]"),
  ];
  const select = (index: number) => {
    art.dataset.chapter = String(index);
    for (const [at, button] of chapters.entries())
      button.setAttribute("aria-pressed", String(at === index));
  };

  if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
    for (const [index, button] of chapters.entries())
      button.addEventListener("click", () => select(index));
    art.classList.add("is-ready");
    return;
  }

  const { gsap } = await import("gsap");
  film(art, chapters, select, gsap);
  art.classList.add("is-ready");
}

function film(
  art: HTMLElement,
  chapters: HTMLButtonElement[],
  select: (index: number) => void,
  gsap: typeof Gsap,
): void {
  const all = (name: string, root: ParentNode = art) => [
    ...root.querySelectorAll<HTMLElement>(`[data-wb-${name}]`),
  ];
  const one = (name: string, root: ParentNode = art) => all(name, root)[0]!;

  const camera = one("camera");
  const frame = art.querySelector<HTMLElement>(".wb-frame")!;
  const composer = one("composer");
  const input = one("input");
  const caret = one("caret");
  const placeholder = one("placeholder");
  const pause = one("pause");
  const fills = all("fill");
  const narrow = matchMedia("(max-width: 60rem)");
  const restScale = Number(getComputedStyle(art).getPropertyValue("--rest"));

  /* Camera ---------------------------------------------------------------- */

  const wide = (): Shot =>
    narrow.matches
      ? { x: 0, y: 0, zoom: 1, rx: 9, ry: -5, rz: 1 }
      : { x: 0, y: 0, zoom: 1, rx: 10, ry: -10, rz: 1.5 };

  /* On a wide screen the camera only leans towards `target`. On a narrow one
   * it centres it and fits its width. Layout offsets ignore transforms, so
   * this reads the same during a move. */
  const towards = (target: HTMLElement, zoom: number, ry: number): Shot => {
    let left = target.offsetWidth / 2;
    let top = target.offsetHeight / 2;
    for (
      let node: HTMLElement | null = target;
      node && node !== camera;
      node = node.offsetParent as HTMLElement | null
    ) {
      left += node.offsetLeft;
      top += node.offsetTop;
    }
    const x = left / camera.offsetWidth - 0.5;
    const y = top / camera.offsetHeight - 0.5;
    if (!narrow.matches)
      return { x: x * 0.2, y: y * 0.12, zoom, rx: 8, ry, rz: 1 };
    const fit = (frame.clientWidth * 0.9) / (target.offsetWidth * restScale);
    return {
      x,
      y: y * 0.7,
      zoom: Math.min(1.2, Math.max(0.8, fit)),
      rx: 7,
      ry: ry / 2,
      rz: 0.6,
    };
  };

  const shot = wide();
  const aim = () => {
    camera.style.transform =
      `scale(${(shot.zoom * restScale).toFixed(4)}) ` +
      `rotateX(${shot.rx.toFixed(3)}deg) rotateY(${shot.ry.toFixed(3)}deg) ` +
      `rotateZ(${shot.rz.toFixed(3)}deg) ` +
      `translate(${(-50 - shot.x * 100).toFixed(3)}%, ${(-50 - shot.y * 100).toFixed(3)}%)`;
  };

  /* Script ---------------------------------------------------------------- */

  /* Writes a chapter as a sequence: `now` is where the next thing goes, so
   * one thing happens at a time unless a step says otherwise. */
  const write = (index: number) => {
    const tl = gsap.timeline({
      paused: true,
      defaults: { ease: "power2.out", force3D: false },
      onUpdate: () => gsap.set(fills[index]!, { scaleX: tl.progress() }),
      onComplete: () => play((index + 1) % chapters.length),
    });
    /* Apart from `tl`, because a chapter is rewound and the camera is not. */
    const lens = gsap.timeline({ paused: true });
    const scene = art.querySelector<HTMLElement>(`[data-wb-scene="${index}"]`)!;
    let now = 0.5;
    let cameraFree = 0;

    const hold = (seconds: number) => {
      now += seconds;
    };
    const look = (to: () => Shot) => {
      const at = Math.max(now, cameraFree);
      let target: Shot | undefined;
      const value = (key: keyof Shot) => () => (target ??= to())[key];
      lens.to(
        shot,
        {
          x: value("x"),
          y: value("y"),
          zoom: value("zoom"),
          rx: value("rx"),
          ry: value("ry"),
          rz: value("rz"),
          duration: MOVE,
          ease: "sine.inOut",
          onUpdate: aim,
        },
        at,
      );
      cameraFree = at + MOVE;
    };
    /* Let the camera arrive before the next thing happens. */
    const arrive = () => {
      now = Math.max(now, cameraFree - 0.5);
    };
    const enter = (target: HTMLElement, y = 12) => {
      tl.from(target, { opacity: 0, y, duration: ENTER }, now);
      now += ENTER;
    };
    /* A status ring turning until its check takes over. */
    const run = (root: HTMLElement, from: number, seconds: number) => {
      const ring = one("ring", root);
      tl.fromTo(
        ring,
        { opacity: 1, rotation: 0 },
        { rotation: 300 * seconds, duration: seconds, ease: "none" },
        from,
      );
      tl.to(ring, { opacity: 0, duration: 0.3 }, from + seconds - 0.15);
      tl.from(
        one("check", root),
        { opacity: 0, scale: 0.6, transformOrigin: "50% 50%", duration: 0.5 },
        from + seconds,
      );
    };
    const step = (row: HTMLElement) => {
      run(row, now, RUN + 0.4);
      enter(row);
      hold(RUN);
    };
    const draw = (path: HTMLElement, at: number, seconds: number) =>
      tl.from(
        path,
        {
          strokeDashoffset: 1,
          opacity: 0,
          duration: seconds,
          ease: "sine.inOut",
        },
        at,
      );

    const prompt = () => {
      const { text } = heroPrompts[index]!;
      const typed = { length: 0 };
      look(() => towards(composer, 1.06, -7));
      hold(1.2);
      tl.to(placeholder, { opacity: 0, duration: 0.3 }, now);
      tl.set(input, { opacity: 1 }, now + 0.3);
      tl.to(caret, { opacity: 1, duration: 0.3 }, now);
      tl.to(
        typed,
        {
          length: text.length,
          duration: text.length * TYPE,
          ease: "none",
          inherit: false,
          onUpdate: () => {
            input.textContent = text.slice(0, Math.round(typed.length));
          },
        },
        now + 0.3,
      );
      hold(0.3 + text.length * TYPE + 0.7);
      tl.to(
        one("send"),
        { scale: 0.9, duration: 0.18, yoyo: true, repeat: 1 },
        now,
      );
      tl.to([input, caret], { opacity: 0, duration: 0.35 }, now + 0.2);
      tl.to(placeholder, { opacity: 1, duration: 0.5 }, now + 0.5);
      hold(0.5);
      look(() => towards(scene, 1.04, -8));
      enter(one("bubble", scene));
      hold(0.5);
    };

    const finish = () => {
      look(wide);
      now = Math.max(now, cameraFree) + FINAL_HOLD;
      tl.set({}, {}, now);
    };

    return {
      tl,
      lens,
      scene,
      look,
      arrive,
      hold,
      enter,
      step,
      run,
      draw,
      prompt,
      finish,
      at: () => now,
    };
  };

  /* Chapters -------------------------------------------------------------- */

  const scripts: ((s: ReturnType<typeof write>) => void)[] = [
    (s) => {
      const [split, contract] = all("step", s.scene);
      const team = one("team");
      const agents = all("agent");
      s.prompt();
      s.step(split!);
      s.look(() => towards(team, 1.1, -5));
      s.tl.from(one("island"), { opacity: 0, duration: ENTER }, s.at() + 0.8);
      s.enter(one("lead"));
      s.hold(0.4);
      const wires = all("wire");
      const reports = all("report");
      for (const [index, agent] of agents.entries()) {
        const at = s.at() + index * 0.45;
        s.draw(wires[index]!, at, 0.9);
        s.tl.from(agent, { opacity: 0, x: -8, duration: 0.7 }, at + 0.6);
        const done = 3 + index * 0.55;
        s.run(agent, at + 0.6, done);
        s.tl.fromTo(
          reports[index]!,
          { strokeDashoffset: 0.15, opacity: 1 },
          {
            strokeDashoffset: -1,
            duration: 1.1,
            ease: "sine.inOut",
            immediateRender: false,
          },
          at + 0.8 + done,
        );
      }
      s.hold(7);
      s.look(() => towards(s.scene, 1.05, -8));
      s.step(contract!);
      s.enter(one("reply", s.scene));
      s.finish();
    },
    (s) => {
      const [reproduce, edit, verify, open] = all("step", s.scene);
      s.prompt();
      s.step(reproduce!);
      s.step(edit!);
      s.enter(one("diff", s.scene));
      s.hold(1.4);
      s.step(verify!);
      s.step(open!);
      s.look(() => towards(one("pr"), 1.09, -12));
      s.hold(1);
      const older = one("older-pr");
      s.tl.from(
        older,
        {
          y: () => -Number.parseFloat(getComputedStyle(older).marginTop),
          duration: 1.2,
          ease: "sine.inOut",
        },
        s.at(),
      );
      s.hold(0.7);
      s.enter(one("pr"), 18);
      s.hold(0.5);
      s.enter(one("pr-checks"), 0);
      s.hold(1.2);
      s.enter(one("reply", s.scene));
      s.finish();
    },
    (s) => {
      const [read, ...creates] = all("step", s.scene);
      s.prompt();
      s.step(read!);
      s.look(() => towards(one("launches"), 1.08, -4));
      for (const [index, create] of creates.entries()) {
        s.step(create);
        if (index === 0) {
          s.arrive();
          s.draw(one("forge-link"), s.at(), 1);
          s.hold(0.7);
        }
        s.enter(all("launch")[index]!, 16);
        s.hold(0.6);
      }
      s.hold(0.8);
      s.enter(one("reply", s.scene));
      s.finish();
    },
    (s) => {
      const [pick, send] = all("tap");
      const tap = (target: HTMLElement) => {
        s.tl.fromTo(
          target,
          { opacity: 0, scale: 1.5 },
          { opacity: 1, scale: 1, duration: 0.5 },
          s.at(),
        );
        s.tl.to(
          target,
          { opacity: 0, scale: 1.7, duration: 0.7 },
          s.at() + 0.6,
        );
        s.hold(0.6);
      };
      s.prompt();
      s.enter(one("intro", s.scene));
      s.hold(0.4);
      s.enter(one("ask"));
      s.hold(1.2);
      s.look(() => towards(one("phone"), 1.08, -12));
      s.hold(0.5);
      s.tl.from(
        one("phone"),
        { opacity: 0, y: 70, duration: 1.6, ease: "power3.out" },
        s.at(),
      );
      s.hold(3);
      tap(pick!);
      s.enter(one("picked"), 0);
      s.hold(0.6);
      tap(send!);
      s.hold(0.6);
      s.look(wide);
      s.arrive();
      s.enter(one("answered"), 0);
      s.hold(0.3);
      s.enter(one("reply", s.scene));
      s.finish();
    },
  ];

  /* Playback -------------------------------------------------------------- */

  type Run = {
    index: number;
    tl: gsap.core.Timeline;
    lens: gsap.core.Timeline;
  };
  let current: Run | undefined;
  let leaving: Run | undefined;
  let restart: gsap.core.Tween | undefined;
  let shown = 0;
  let started = false;
  let paused = false;
  let ratio = 0;

  const sync = () => {
    const moving = started && ratio >= STOP_AT && !paused;
    current?.tl.paused(!moving);
    current?.lens.paused(!moving);
    restart?.paused(!moving);
    art.classList.toggle("is-moving", moving);
    art.classList.toggle("is-paused", paused);
    pause.setAttribute(
      "aria-label",
      paused ? "Play the animation" : "Pause the animation",
    );
  };

  /* Puts a chapter's parts back to their finished state in the markup. */
  const putBack = () => {
    if (!leaving) return;
    leaving.tl.revert();
    leaving = undefined;
    input.textContent = "";
  };

  const begin = (index: number) => {
    putBack();
    leaving = current;
    current = undefined;
    if (leaving) {
      leaving.tl.pause();
      leaving.lens.kill();
      gsap.to([input, caret], { opacity: 0, duration: 0.3 });
      gsap.to(placeholder, { opacity: 1, duration: 0.5 });
      /* Its parts are faded out by then, or are about to be written again. */
      if (leaving.index === index) putBack();
      else gsap.delayedCall(FADE, putBack);
    }
    shown = index;
    select(index);
    const script = write(index);
    scripts[index]!(script);
    current = { index, tl: script.tl, lens: script.lens };
    gsap.set(fills[index]!, { scaleX: 0 });
    sync();
  };

  const partsOf = (index: number) =>
    camera.querySelectorAll<HTMLElement>(`[data-in="${index}"]`);

  /* A chapter that is already on screen fades out before it starts over. */
  const play = (index: number) => {
    const clear = () => {
      for (const part of partsOf(shown)) part.style.opacity = "";
    };
    restart?.kill();
    restart = undefined;
    if (index !== shown) {
      clear();
      begin(index);
      return;
    }
    current?.tl.pause();
    for (const part of partsOf(index)) part.style.opacity = "0";
    restart = gsap.delayedCall(FADE, () => {
      restart = undefined;
      clear();
      begin(index);
    });
    sync();
  };

  for (const [index, button] of chapters.entries())
    button.addEventListener("click", () => {
      started = true;
      paused = false;
      play(index);
    });

  pause.addEventListener("click", () => {
    paused = !paused;
    sync();
  });

  new IntersectionObserver(
    ([entry]) => {
      ratio = entry?.intersectionRatio ?? 0;
      if (ratio >= START_AT && !started) {
        started = true;
        play(0);
      }
      sync();
    },
    { threshold: [0, STOP_AT, START_AT] },
  ).observe(frame);
}
