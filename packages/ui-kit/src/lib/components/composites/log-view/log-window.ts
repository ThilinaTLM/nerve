import type {
  LogAfterPage,
  LogLine,
  LogPage,
  LogSource,
} from "./log-source.js";

/** What a view renders; replaced (never mutated) on every change. */
export type LogWindowSnapshot = {
  /** Loaded lines, oldest first. */
  readonly lines: readonly LogLine[];
  /** A tail has been loaded at least once. */
  readonly loaded: boolean;
  /** The tail is being (re)loaded. */
  readonly loading: boolean;
  /** Older lines can be paged in. */
  readonly hasMoreBefore: boolean;
  /** Older output was discarded by the source and cannot be loaded. */
  readonly truncated: boolean;
  /**
   * The window holds the newest lines and keeps appending new ones. Paging
   * back past the line cap gives up the newest lines and stops following
   * until `jumpToLatest`.
   */
  readonly following: boolean;
  readonly loadingEarlier: boolean;
  /** Loading older lines failed; `loadEarlier` retries. */
  readonly earlierError?: string;
  /** Loading the tail or newer lines failed; `jumpToLatest` retries. */
  readonly error?: string;
};

/** Timer functions of the window's polling; replaced by fake timers in tests. */
export type LogWindowClock = {
  setTimeout(callback: () => void, delayMs: number): unknown;
  clearTimeout(handle: unknown): void;
};

/** Tuning of a window; every field has a default. */
export type LogWindowOptions = {
  /** Lines per request. Defaults to 500. */
  pageSize?: number;
  /** Upper bound of loaded lines. Defaults to 5000. */
  maxLines?: number;
  /** Poll interval for live sources without `subscribe`. Defaults to 1000. */
  pollMs?: number;
  /** Polls back off up to this interval while nothing arrives. Defaults to 8 × `pollMs`. */
  maxPollMs?: number;
  clock?: LogWindowClock;
};

/** The state and actions behind a `LogView`; create it with `createLogWindow`. */
export interface LogWindow {
  readonly snapshot: LogWindowSnapshot;
  subscribe(listener: (snapshot: LogWindowSnapshot) => void): () => void;
  /**
   * Whether a view shows the window. The first activation loads the tail;
   * later ones catch up. Push subscriptions and polling run only while active.
   */
  setActive(active: boolean): void;
  /**
   * The reader scrolled away from the end. While held, new lines are appended
   * only while they fit under the cap, so the lines being read are never
   * trimmed; releasing catches up, or reloads the tail if lines were held back.
   */
  hold(held: boolean): void;
  /** Pages in older lines. Never rejects; failures land in `earlierError`. */
  loadEarlier(): Promise<void>;
  /** Catches up while following; otherwise (or after an error) reloads the tail. */
  jumpToLatest(): Promise<void>;
  /** Reloads the tail and follows it. */
  reload(): Promise<void>;
  /** Requests a catch-up with newer lines (coalesced). */
  refresh(): void;
  dispose(): void;
}

type Segment = { lines: LogLine[]; before: string | null };

const defaultClock: LogWindowClock = {
  setTimeout: (callback, delayMs) => setTimeout(callback, delayMs),
  clearTimeout: (handle) =>
    clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/**
 * Headless window over a {@link LogSource}: initial tail, earlier pages,
 * coalesced catch-up loops, dedupe by key and a line cap.
 *
 * Lines are kept in segments, one per page, each remembering the cursor before
 * its first line, so trimming whole segments always leaves a cursor to page
 * back from. Every reload starts a new generation; responses of older
 * generations are dropped.
 */
export function createLogWindow(
  source: LogSource,
  options: LogWindowOptions = {},
): LogWindow {
  const pageSize = options.pageSize ?? 500;
  const maxLines = options.maxLines ?? 5000;
  const pollMs = options.pollMs ?? 1000;
  const maxPollMs = Math.max(pollMs, options.maxPollMs ?? pollMs * 8);
  const clock = options.clock ?? defaultClock;
  if (pageSize > maxLines)
    throw new Error("A log window's pageSize must not exceed maxLines.");

  let segments: Segment[] = [];
  const owners = new Map<string, Segment>();
  let afterCursor: string | undefined;
  let truncated = false;
  let following = true;
  let loaded = false;
  let loading = false;
  let loadingEarlier = false;
  let earlierError: string | undefined;
  let error: string | undefined;

  let generation = 0;
  let disposed = false;
  let active = false;
  let held = false;
  let heldBack = false;
  let tailRequest: Promise<void> | undefined;
  let earlierRequest: Promise<void> | undefined;
  let catchUpRunning = false;
  let catchUpRequested = false;
  let pollTimer: unknown;
  let pollDelay = pollMs;
  let unsubscribeSource: (() => void) | undefined;

  const listeners = new Set<(snapshot: LogWindowSnapshot) => void>();
  let flatLines: readonly LogLine[] = [];
  let snapshot = buildSnapshot();

  function buildSnapshot(): LogWindowSnapshot {
    return {
      lines: flatLines,
      loaded,
      loading,
      hasMoreBefore: (segments[0]?.before ?? null) !== null,
      truncated,
      following,
      loadingEarlier,
      ...(earlierError === undefined ? {} : { earlierError }),
      ...(error === undefined ? {} : { error }),
    };
  }

  function emit(linesChanged = false): void {
    if (linesChanged) flatLines = segments.flatMap((segment) => segment.lines);
    snapshot = buildSnapshot();
    for (const listener of listeners) listener(snapshot);
  }

  const lineCount = () =>
    segments.reduce((total, segment) => total + segment.lines.length, 0);

  function forget(segment: Segment): void {
    for (const line of segment.lines)
      if (owners.get(line.key) === segment) owners.delete(line.key);
  }

  /** Replaces lines already loaded; returns the new ones and whether anything changed. */
  function absorb(lines: readonly LogLine[]): {
    fresh: LogLine[];
    changed: boolean;
  } {
    const fresh: LogLine[] = [];
    const seen = new Set<string>();
    let changed = false;
    for (const line of lines) {
      if (seen.has(line.key)) continue;
      seen.add(line.key);
      const owner = owners.get(line.key);
      if (!owner) {
        fresh.push(line);
        changed = true;
        continue;
      }
      const index = owner.lines.findLastIndex(
        (candidate) => candidate.key === line.key,
      );
      const current = owner.lines[index];
      if (current && !sameLine(current, line)) {
        owner.lines[index] = line;
        changed = true;
      }
    }
    return { fresh, changed };
  }

  function replaceAll(page: LogPage): void {
    segments = [];
    owners.clear();
    const segment: Segment = { lines: [], before: page.before };
    segment.lines = absorbInto(segment, page.lines);
    segments.push(segment);
    truncated = Boolean(page.truncated);
  }

  function absorbInto(segment: Segment, lines: readonly LogLine[]): LogLine[] {
    const { fresh } = absorb(lines);
    for (const line of fresh) owners.set(line.key, segment);
    return fresh;
  }

  function append(page: LogAfterPage): boolean {
    const { fresh, changed } = absorb(page.lines);
    if (fresh.length > 0) {
      const last = segments.at(-1);
      // Small catch-up pages join the newest segment so trimming stays coarse
      // but never coarser than one page.
      const target =
        last && last.lines.length + fresh.length <= pageSize
          ? last
          : { lines: [], before: page.before };
      if (target !== last) segments.push(target);
      target.lines.push(...fresh);
      for (const line of fresh) owners.set(line.key, target);
      // Appends trim the oldest segments; they stay reachable by paging back.
      while (lineCount() > maxLines && segments.length > 1) {
        forget(segments.shift()!);
      }
    }
    if (page.truncated) truncated = true;
    return changed;
  }

  function prepend(page: LogPage): void {
    const segment: Segment = { lines: [], before: page.before };
    segment.lines = absorbInto(segment, page.lines);
    segments.unshift(segment);
    if (page.truncated) truncated = true;
    if (lineCount() <= maxLines) return;
    // Paging back past the cap gives up the newest lines: the window no
    // longer holds the live tail until it is reloaded.
    while (lineCount() > maxLines && segments.length > 1)
      forget(segments.pop()!);
    following = false;
    afterCursor = undefined;
    catchUpRequested = false;
    clearPoll();
  }

  function clearPoll(): void {
    if (pollTimer === undefined) return;
    clock.clearTimeout(pollTimer);
    pollTimer = undefined;
  }

  function schedulePoll(progressed: boolean, failed: boolean): void {
    clearPoll();
    // Arriving lines reset the interval; idle polls and failures back off.
    pollDelay = progressed ? pollMs : Math.min(pollDelay * 2, maxPollMs);
    if (disposed || !active || !following) return;
    // Pushed sources notify; poll them only to retry a failure.
    if (!failed && (!loaded || source.subscribe || !source.live())) return;
    pollTimer = clock.setTimeout(() => {
      pollTimer = undefined;
      if (!loaded || afterCursor === undefined) void reload();
      else refresh();
    }, pollDelay);
  }

  async function runCatchUp(): Promise<void> {
    const runGeneration = generation;
    catchUpRunning = true;
    clearPoll();
    let progressed = false;
    let failed = false;
    try {
      while (catchUpRequested && following && afterCursor !== undefined) {
        catchUpRequested = false;
        if (held && lineCount() + pageSize > maxLines) {
          heldBack = true;
          break;
        }
        const page = await source.after(afterCursor, pageSize);
        if (disposed || runGeneration !== generation || !following) return;
        const changed = append(page);
        progressed ||= changed;
        afterCursor = page.after;
        const recovered = error !== undefined;
        error = undefined;
        if (changed || recovered) emit(changed);
        if (page.more) catchUpRequested = true;
      }
    } catch (caught) {
      if (disposed || runGeneration !== generation) return;
      failed = true;
      error = message(caught);
      emit();
    } finally {
      if (!disposed && runGeneration === generation) {
        catchUpRunning = false;
        if (!failed && catchUpRequested && following) void runCatchUp();
        else schedulePoll(progressed, failed);
      }
    }
  }

  function refresh(): void {
    if (disposed) return;
    catchUpRequested = true;
    if (!loaded || loading || catchUpRunning || !following) return;
    void runCatchUp();
  }

  function reload(): Promise<void> {
    if (disposed) return Promise.resolve();
    const runGeneration = ++generation;
    loading = true;
    error = undefined;
    loadingEarlier = false;
    earlierError = undefined;
    earlierRequest = undefined;
    catchUpRunning = false;
    catchUpRequested = false;
    heldBack = false;
    clearPoll();
    emit();
    const request = (async () => {
      let failed = false;
      try {
        const page = await source.tail(pageSize);
        if (disposed || runGeneration !== generation) return;
        replaceAll(page);
        afterCursor = page.after;
        following = true;
        loaded = true;
      } catch (caught) {
        if (disposed || runGeneration !== generation) return;
        failed = true;
        error = message(caught);
      }
      loading = false;
      tailRequest = undefined;
      emit(!failed);
      // Hints that arrived while the tail loaded may describe newer lines.
      if (catchUpRequested && !failed) void runCatchUp();
      else schedulePoll(!failed, failed);
    })();
    tailRequest = request;
    return request;
  }

  function loadEarlier(): Promise<void> {
    if (earlierRequest) return earlierRequest;
    const cursor = segments[0]?.before ?? null;
    if (disposed || !loaded || loading || cursor === null)
      return Promise.resolve();
    const runGeneration = generation;
    loadingEarlier = true;
    earlierError = undefined;
    emit();
    const request = (async () => {
      let changed = false;
      try {
        const page = await source.before(cursor, pageSize);
        if (disposed || runGeneration !== generation) return;
        // A page that does not move the cursor would be requested forever.
        prepend(page.before === cursor ? { ...page, before: null } : page);
        changed = true;
      } catch (caught) {
        if (disposed || runGeneration !== generation) return;
        earlierError = message(caught);
      }
      loadingEarlier = false;
      earlierRequest = undefined;
      emit(changed);
    })();
    earlierRequest = request;
    return request;
  }

  function setActive(next: boolean): void {
    if (disposed || next === active) return;
    active = next;
    if (!active) {
      unsubscribeSource?.();
      unsubscribeSource = undefined;
      clearPoll();
      return;
    }
    unsubscribeSource = source.subscribe?.(refresh);
    if (!loaded && !tailRequest) void reload();
    else refresh();
  }

  function hold(next: boolean): void {
    if (disposed || next === held) return;
    held = next;
    if (held || !heldBack) {
      if (!held) refresh();
      return;
    }
    // Lines were held back; the tail is closer than catching up on them.
    if (following) void reload();
  }

  return {
    get snapshot() {
      return snapshot;
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    setActive,
    hold,
    loadEarlier,
    jumpToLatest() {
      if (disposed) return Promise.resolve();
      if (tailRequest) return tailRequest;
      if (!loaded || !following || afterCursor === undefined || error)
        return reload();
      refresh();
      return Promise.resolve();
    },
    reload,
    refresh,
    dispose() {
      if (disposed) return;
      setActive(false);
      disposed = true;
      generation++;
      listeners.clear();
    },
  };
}

function sameLine(a: LogLine, b: LogLine): boolean {
  return (
    a.text === b.text &&
    a.ts === b.ts &&
    a.stream === b.stream &&
    a.level === b.level
  );
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
