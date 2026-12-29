/* The drawings of the scroll story, as data.
 *
 * All six are made of the same twelve shapes, listed from back to front, so
 * each drawing can become the next: shape 1 is the prompt, then the Lead, the
 * shield, the gear, the server and at last the phone. What only one drawing
 * has (words, icons, lines) is in `components/marketing/Story<Scene>.astro`.
 * The drawing area is 600 x 560.
 */

/* A rounded rectangle; a circle when the radius is half the size. Every shape
 * starts at the top left and runs clockwise, which keeps morphs untwisted. */
export function box(
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): string {
  const c = r * 0.4477;
  return [
    `M${x + r} ${y}`,
    `L${x + w - r} ${y}`,
    `C${x + w - c} ${y} ${x + w} ${y + c} ${x + w} ${y + r}`,
    `L${x + w} ${y + h - r}`,
    `C${x + w} ${y + h - c} ${x + w - c} ${y + h} ${x + w - r} ${y + h}`,
    `L${x + r} ${y + h}`,
    `C${x + c} ${y + h} ${x} ${y + h - c} ${x} ${y + h - r}`,
    `L${x} ${y + r}`,
    `C${x} ${y + c} ${x + c} ${y} ${x + r} ${y}Z`,
  ].join("");
}

const dot = (x: number, y: number, r: number): string =>
  box(x - r, y - r, 2 * r, 2 * r, r);

export interface Gear {
  x: number;
  y: number;
  /* Where the teeth of two gears touch. */
  pitch: number;
  teeth: number;
  /* The direction one tooth points in, in degrees. */
  tooth: number;
}

function gearPath({ x, y, pitch, teeth, tooth }: Gear): string {
  const outer = pitch + 11;
  const inner = pitch - 13;
  const turn = 360 / teeth;
  const points: string[] = [];
  for (let i = 0; i < teeth; i++) {
    for (const [part, radius] of [
      [-0.32, inner],
      [-0.17, outer - 2],
      [-0.12, outer],
      [0.12, outer],
      [0.17, outer - 2],
      [0.32, inner],
    ] as const) {
      const angle = ((tooth + (i + part) * turn) * Math.PI) / 180;
      points.push(
        `${(x + Math.cos(angle) * radius).toFixed(1)} ${(y + Math.sin(angle) * radius).toFixed(1)}`,
      );
    }
  }
  return `M${points.join("L")}Z`;
}

/* The small gear sits up and to the left of the big one. Its teeth fill the
 * big one's gaps: half a tooth further along at the point of contact. */
const CONTACT = 190;
const big: Gear = { x: 384, y: 206, pitch: 162, teeth: 22, tooth: -90 };
const smallTeeth = 10;
const smallPitch = (big.pitch * smallTeeth) / big.teeth;
const reach = big.pitch + smallPitch;
const past = ((CONTACT - big.tooth) / (360 / big.teeth)) % 1;
const small: Gear = {
  x: Math.round(big.x + reach * Math.cos((CONTACT * Math.PI) / 180)),
  y: Math.round(big.y + reach * Math.sin((CONTACT * Math.PI) / 180)),
  pitch: smallPitch,
  teeth: smallTeeth,
  tooth: CONTACT - 180 + (past + 0.5) * (360 / smallTeeth),
};

/* Keyed by the shape that becomes the gear. */
export const gears: Record<number, Gear> = { 0: small, 1: big };

export const SHIELD =
  "M300 14C346 48 404 64 466 66C468 66 470 68 470 72L470 250C470 372 402 452 300 500C198 452 130 372 130 250L130 72C130 68 132 66 134 66C196 64 254 48 300 14Z";

type Tone =
  | "panel"
  | "card"
  | "raised"
  | "sunk"
  | "steel"
  | "line"
  | "coral"
  | "ember"
  | "violet"
  | "green"
  | "amber"
  | "blue";

export interface Drawn {
  path: string;
  tone: Tone;
  /* How thick the slab is. 0 lies flat on what is behind it. */
  depth: number;
}

export interface StoryScene {
  id: "ask" | "team" | "approve" | "rust" | "headless" | "phone";
  title: string;
  text: string;
  shapes: Drawn[];
}

export const tones: Record<Tone, string> = {
  panel: "color-mix(in oklab, var(--foreground) 7%, var(--background))",
  card: "var(--surface-elevated)",
  raised: "color-mix(in oklab, var(--foreground) 12%, var(--surface-elevated))",
  sunk: "var(--story-sunk)",
  steel: "color-mix(in oklab, var(--foreground) 17%, var(--background))",
  line: "color-mix(in oklab, var(--foreground) 24%, var(--background))",
  coral: "var(--primary)",
  ember: "color-mix(in oklab, var(--primary) 68%, black)",
  violet: "var(--signal)",
  green: "var(--success)",
  amber: "var(--warning)",
  blue: "var(--info)",
};

const s = (path: string, tone: Tone, depth = 0): Drawn => ({
  path,
  tone,
  depth,
});

export const storyScenes: StoryScene[] = [
  {
    id: "ask",
    title: "Give it a task.",
    text: "One prompt to the Lead.",
    shapes: [
      s(box(66, 36, 468, 260, 20), "panel", 6),
      s(box(24, 206, 552, 246, 28), "card", 10),
      s(box(48, 318, 150, 44, 12), "raised", 2),
      s(box(84, 386, 92, 42, 13), "violet", 3),
      s(box(186, 386, 134, 42, 13), "raised", 3),
      s(box(330, 386, 128, 42, 13), "raised", 3),
      s(box(512, 384, 46, 46, 14), "coral", 4),
      s(box(466, 386, 40, 42, 13), "card"),
      s(box(214, 108, 268, 38, 14), "raised", 2),
      s(box(98, 162, 236, 10, 5), "line"),
      s(box(98, 182, 170, 10, 5), "line"),
      s(box(57, 327, 26, 26, 7), "blue"),
    ],
  },
  {
    id: "team",
    title: "A team picks it up.",
    text: "The Lead splits the work. Sub-agents run in parallel.",
    shapes: [
      s(box(167, 438, 266, 98, 22), "card", 7),
      s(box(170, 18, 260, 104, 28), "coral", 9),
      s(box(10, 172, 266, 98, 22), "card", 7),
      s(box(324, 188, 266, 98, 22), "card", 7),
      s(box(10, 300, 266, 98, 22), "card", 7),
      s(box(324, 316, 266, 98, 22), "card", 7),
      s(box(26, 190, 60, 60, 17), "violet", 3),
      s(box(340, 206, 60, 60, 17), "violet", 3),
      s(box(26, 318, 60, 60, 17), "violet", 3),
      s(box(340, 334, 60, 60, 17), "violet", 3),
      s(box(183, 456, 60, 60, 17), "blue", 3),
      s(box(190, 38, 64, 64, 18), "ember"),
    ],
  },
  {
    id: "approve",
    title: "You make the calls.",
    text: "Risky steps wait for your approval.",
    shapes: [
      s(box(4, 62, 104, 42, 14), "card", 4),
      s(SHIELD, "coral", 11),
      s(box(76, 214, 448, 208, 24), "card", 10),
      s(box(98, 352, 176, 48, 14), "coral", 4),
      s(box(286, 352, 98, 48, 14), "raised", 4),
      s(box(4, 128, 104, 42, 14), "card", 4),
      s(dot(300, 126, 50), "ember"),
      s(box(98, 284, 404, 50, 12), "sunk"),
      s(dot(530, 83, 21), "green", 3),
      s(dot(530, 149, 21), "green", 3),
      s(box(98, 232, 40, 40, 12), "amber", 2),
      s(dot(34, 309, 9), "amber"),
    ],
  },
  {
    id: "rust",
    title: "Written in Rust.",
    text: "A native app and a native server, built to stay fast with many agents.",
    shapes: [
      s(gearPath(small), "violet", 8),
      s(gearPath(big), "coral", 12),
      s(box(20, 306, 344, 218, 18), "card", 10),
      s(box(414, 402, 150, 122, 20), "steel", 9),
      s(box(432, 420, 114, 86, 13), "sunk"),
      s(box(130, 470, 218, 36, 10), "raised", 2),
      s(dot(384, 206, 84), "panel"),
      s(box(0, 34, 104, 7, 3.5), "line"),
      s(box(52, 14, 128, 7, 3.5), "violet"),
      s(box(4, 262, 132, 7, 3.5), "line"),
      s(box(40, 280, 74, 7, 3.5), "coral"),
      s(box(314, 474, 28, 28, 8), "coral"),
    ],
  },
  {
    id: "headless",
    title: "Run it headless.",
    text: "The server needs no screen. Leave it on a machine that stays on.",
    shapes: [
      s(
        "M104 32L520 32C520 32 520 32 520 32L520 276C499 301 477 327 456 352L40 352C40 352 40 352 40 352L40 84C61 67 83 49 104 32Z",
        "line",
      ),
      s(box(40, 84, 416, 270, 14), "steel", 8),
      s(box(96, 384, 486, 144, 18), "sunk", 10),
      s(box(58, 102, 380, 70, 10), "raised", 3),
      s(box(58, 184, 380, 70, 10), "raised", 3),
      s(box(58, 266, 380, 70, 10), "raised", 3),
      s(box(72, 116, 128, 42, 8), "sunk"),
      s(box(72, 198, 128, 42, 8), "sunk"),
      s(box(72, 280, 128, 42, 8), "sunk"),
      s(box(520, 366, 34, 20, 5), "coral", 3),
      s(box(470, 366, 34, 20, 5), "violet", 3),
      s(dot(418, 137, 7), "green"),
    ],
  },
  {
    id: "phone",
    title: "Take it with you.",
    text: "Connect from a browser or the Android app, over your own Tailscale network.",
    shapes: [
      s(box(8, 366, 256, 158, 18), "card", 8),
      s(box(322, 10, 252, 532, 44), "panel", 10),
      s(box(338, 250, 220, 178, 18), "card", 5),
      s(box(352, 374, 114, 40, 12), "coral", 3),
      s(box(474, 374, 70, 40, 12), "raised", 3),
      s(box(338, 462, 220, 50, 17), "raised", 2),
      s(box(8, 52, 238, 60, 13), "steel", 5),
      s(box(116, 222, 84, 84, 24), "ember", 6),
      s(box(8, 122, 238, 60, 13), "steel", 5),
      s(box(414, 108, 144, 40, 15), "raised"),
      s(box(352, 310, 192, 46, 11), "sunk"),
      s(dot(222, 82, 6), "green"),
    ],
  },
];
