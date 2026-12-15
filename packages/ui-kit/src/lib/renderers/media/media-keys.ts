/** Seconds the arrow keys seek. */
export const MEDIA_SEEK_STEP = 5;
/** Seconds `J`/`L` seek. */
export const MEDIA_SEEK_JUMP = 10;
/** Volume change of `↑`/`↓`. */
export const MEDIA_VOLUME_STEP = 0.1;
/** One frame when the frame rate is unknown (browsers do not report it). */
export const MEDIA_FRAME_SECONDS = 1 / 30;

export type MediaKeyAction =
  | { kind: "toggle-play" }
  | { kind: "seek-by"; seconds: number }
  | { kind: "seek-to"; position: "start" | "end" }
  | { kind: "step-frame"; direction: 1 | -1 }
  | { kind: "volume-by"; amount: number }
  | { kind: "toggle-mute" }
  | { kind: "toggle-fullscreen" };

type KeyInput = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey">;

const ACTIONS: Record<string, MediaKeyAction> = {
  " ": { kind: "toggle-play" },
  k: { kind: "toggle-play" },
  ArrowLeft: { kind: "seek-by", seconds: -MEDIA_SEEK_STEP },
  ArrowRight: { kind: "seek-by", seconds: MEDIA_SEEK_STEP },
  j: { kind: "seek-by", seconds: -MEDIA_SEEK_JUMP },
  l: { kind: "seek-by", seconds: MEDIA_SEEK_JUMP },
  ",": { kind: "step-frame", direction: -1 },
  ".": { kind: "step-frame", direction: 1 },
  ArrowUp: { kind: "volume-by", amount: MEDIA_VOLUME_STEP },
  ArrowDown: { kind: "volume-by", amount: -MEDIA_VOLUME_STEP },
  m: { kind: "toggle-mute" },
  f: { kind: "toggle-fullscreen" },
  Home: { kind: "seek-to", position: "start" },
  End: { kind: "seek-to", position: "end" },
};

/**
 * The player shortcut of a key press, or undefined. Modified presses stay
 * with the app; audio has no picture, so no frame steps or full screen.
 */
export function mediaKeyAction(
  event: KeyInput,
  options: { video: boolean },
): MediaKeyAction | undefined {
  if (event.ctrlKey || event.metaKey || event.altKey) return undefined;
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  const action = ACTIONS[key];
  if (
    !options.video &&
    (action?.kind === "step-frame" || action?.kind === "toggle-fullscreen")
  )
    return undefined;
  return action;
}
