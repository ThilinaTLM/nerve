export type IdleTimerClock = {
  setTimeout(callback: () => void, delayMs: number): unknown;
  clearTimeout(handle: unknown): void;
};

export type IdleTimer = {
  /** Whether the chrome may hide (playing, nothing holds it). */
  setEnabled(enabled: boolean): void;
  /** Pointer or key activity: shows the chrome and restarts the countdown. */
  activity(): void;
  /** Hides at once (a tap on touch), when enabled. */
  hide(): void;
  dispose(): void;
};

const browserClock: IdleTimerClock = {
  setTimeout: (callback, delayMs) => globalThis.setTimeout(callback, delayMs),
  clearTimeout: (handle) =>
    globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/**
 * Auto-hide of player chrome: idle after `delayMs` without activity while
 * enabled; never idle while disabled. `onChange` fires only on changes.
 */
export function createIdleTimer(options: {
  delayMs: number;
  onChange: (idle: boolean) => void;
  clock?: IdleTimerClock;
}): IdleTimer {
  const clock = options.clock ?? browserClock;
  let enabled = false;
  let idle = false;
  let handle: unknown;

  const set = (next: boolean) => {
    if (next === idle) return;
    idle = next;
    options.onChange(next);
  };
  const stop = () => {
    if (handle !== undefined) clock.clearTimeout(handle);
    handle = undefined;
  };
  const restart = () => {
    stop();
    if (enabled)
      handle = clock.setTimeout(() => {
        handle = undefined;
        set(true);
      }, options.delayMs);
  };

  return {
    setEnabled(next) {
      if (next === enabled) return;
      enabled = next;
      set(false);
      restart();
    },
    activity() {
      set(false);
      restart();
    },
    hide() {
      if (!enabled) return;
      stop();
      set(true);
    },
    dispose() {
      enabled = false;
      stop();
    },
  };
}
