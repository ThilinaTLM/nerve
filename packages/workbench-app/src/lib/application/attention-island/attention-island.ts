/**
 * The bell island's state, as pure transitions: what is arriving, what waits
 * in line, and whether the user folded it away with Later. Two levels wait for
 * the user: configuration that needs their trust (`trust`, warning) and
 * conversations that wait for an answer (`conversation`, info). Trust always
 * comes first. Long-running work (`work`) arrives too, but never waits in line
 * and never covers what waits for the user.
 */

import type { IslandLevel } from "$lib/presentation/activity/attention-island";

export type { IslandLevel };

export type IslandArrival =
  | { level: IslandLevel; key: string }
  /** Work (an activity id) starting to run, or its outcome. */
  | { level: "work"; key: string; stage: "running" | "finished" };

/**
 * - `arrival`: one new item shows on one line, then settles.
 * - `compact`: the bell with the count of the highest level waiting.
 * - `expanded`: the lists.
 * - `later`: hidden, with the transcript marker, until a new trust item arrives.
 */
export type IslandPhase = "arrival" | "compact" | "expanded" | "later";

export type IslandState = {
  phase: IslandPhase;
  arrival?: IslandArrival;
  /** Arrivals waiting their turn, trust first; they never stack. Never work. */
  queue: readonly IslandArrival[];
  /** Work that finished since the list was last folded: "Just finished". */
  recentWork: readonly string[];
  /** Bumped on every trust arrival: the transcript marker pulses again. */
  trustArrivals: number;
  seenTrust: ReadonlySet<string>;
  seenConversations: ReadonlySet<string>;
  /** Trust scopes (projects, or "" for none) whose first read was recorded quietly. */
  trustBaselines: ReadonlySet<string>;
  conversationsBaselined: boolean;
};

export function initialIslandState(): IslandState {
  return {
    phase: "compact",
    queue: [],
    recentWork: [],
    trustArrivals: 0,
    seenTrust: new Set(),
    seenConversations: new Set(),
    trustBaselines: new Set(),
    conversationsBaselined: false,
  };
}

const trustFirst = (a: IslandArrival, b: IslandArrival) =>
  Number(a.level !== "trust") - Number(b.level !== "trust");

function show(state: IslandState, next: IslandArrival): IslandState {
  return {
    ...state,
    phase: "arrival",
    arrival: next,
    trustArrivals: state.trustArrivals + (next.level === "trust" ? 1 : 0),
  };
}

const isWork = (arrival: IslandArrival | undefined) =>
  arrival?.level === "work";

/** The current arrival is done: the next one in line shows, else the bell. */
export function settleIsland(state: IslandState): IslandState {
  if (state.phase !== "arrival") return state;
  const [next, ...rest] = state.queue;
  if (!next) return { ...state, phase: "compact", arrival: undefined };
  return show({ ...state, queue: rest }, next);
}

/** Queues arrivals. Later lets only trust through; the open list shows them anyway. */
function enqueueArrivals(
  state: IslandState,
  arrivals: readonly IslandArrival[],
): IslandState {
  if (state.phase === "expanded") return state;
  const admitted =
    state.phase === "later"
      ? arrivals.filter((arrival) => arrival.level === "trust")
      : arrivals;
  if (!admitted.length) return state;
  const queue = [...state.queue, ...admitted].sort(trustFirst);
  // What waits for the user replaces a work line at once.
  if (state.phase === "arrival" && !isWork(state.arrival))
    return { ...state, queue };
  const [next, ...rest] = queue;
  return show({ ...state, queue: rest }, next!);
}

/**
 * Records the trust items read for one scope. The first read of a scope is
 * what was already waiting (startup, switching projects): quiet. Keys never
 * seen before arrive.
 */
export function observeTrust(
  state: IslandState,
  scope: string,
  keys: readonly string[],
): IslandState {
  const seenTrust = new Set(state.seenTrust);
  const fresh = keys.filter((key) => !seenTrust.has(key));
  for (const key of keys) seenTrust.add(key);
  if (!state.trustBaselines.has(scope))
    return {
      ...state,
      seenTrust,
      trustBaselines: new Set([...state.trustBaselines, scope]),
    };
  if (!fresh.length) return state;
  return enqueueArrivals(
    { ...state, seenTrust },
    fresh.map((key) => ({ level: "trust" as const, key })),
  );
}

export type IslandConversationKey = { key: string; conversationId: string };

/**
 * Records the conversations waiting for the user. The first read is quiet; the
 * conversation already open never arrives, and an item arrives only once.
 */
export function observeConversations(
  state: IslandState,
  items: readonly IslandConversationKey[],
  openConversationId: string | undefined,
): IslandState {
  const seenConversations = new Set(state.seenConversations);
  const fresh = items.filter((item) => !seenConversations.has(item.key));
  for (const item of items) seenConversations.add(item.key);
  if (!state.conversationsBaselined)
    return { ...state, seenConversations, conversationsBaselined: true };
  if (!fresh.length) return state;
  return enqueueArrivals(
    { ...state, seenConversations },
    fresh
      .filter((item) => item.conversationId !== openConversationId)
      .map((item) => ({ level: "conversation" as const, key: item.key })),
  );
}

/**
 * Work arrives on one line unless something waiting for the user shows: a
 * newer work line replaces an older one. A finished stage is remembered for
 * the list's "Just finished" even when it does not show. Later and the open
 * list take no lines.
 */
export function arriveWork(
  state: IslandState,
  key: string,
  stage: "running" | "finished",
): IslandState {
  const recentWork =
    stage === "finished" && !state.recentWork.includes(key)
      ? [...state.recentWork, key]
      : state.recentWork;
  const next =
    recentWork === state.recentWork ? state : { ...state, recentWork };
  if (state.phase === "later" || state.phase === "expanded") return next;
  if (state.phase === "arrival" && !isWork(state.arrival)) return next;
  return show(next, { level: "work", key, stage });
}

/** Drops arrivals for items that no longer wait (decided, answered) or work that is gone. */
export function pruneIsland(
  state: IslandState,
  present: {
    trust: ReadonlySet<string>;
    conversations: ReadonlySet<string>;
    work?: ReadonlySet<string>;
  },
): IslandState {
  const listed = (arrival: IslandArrival) =>
    arrival.level === "work"
      ? (present.work?.has(arrival.key) ?? true)
      : (arrival.level === "trust" ? present.trust : present.conversations).has(
          arrival.key,
        );
  const queue = state.queue.filter(listed);
  const recentWork = present.work
    ? state.recentWork.filter((key) => present.work!.has(key))
    : state.recentWork;
  const next = { ...state, queue, recentWork };
  if (state.arrival && !listed(state.arrival))
    return settleIsland({ ...next, phase: "arrival" });
  return queue.length === state.queue.length &&
    recentWork.length === state.recentWork.length
    ? state
    : next;
}

export function expandIsland(state: IslandState): IslandState {
  return { ...state, phase: "expanded", arrival: undefined, queue: [] };
}

/** Folding the list reads what just finished. */
export function collapseIsland(state: IslandState): IslandState {
  return state.phase === "expanded"
    ? { ...state, phase: "compact", recentWork: [] }
    : state;
}

/** Hides the island and the marker until a new trust item arrives. */
export function laterIsland(state: IslandState): IslandState {
  return { ...state, phase: "later", arrival: undefined, queue: [] };
}

/**
 * The island replaces the bell while anything waits or work runs, while a
 * line shows, and while the list is open; unless folded away.
 */
export function islandShown(
  state: IslandState,
  counts: { trust: number; conversations: number; work?: number },
): boolean {
  if (state.phase === "later") return false;
  if (counts.trust + counts.conversations + (counts.work ?? 0) > 0) return true;
  return (
    (state.phase === "arrival" && state.arrival !== undefined) ||
    (state.phase === "expanded" && state.recentWork.length > 0)
  );
}

/** The transcript marker shows trust items only. */
export function markerShown(state: IslandState, trustCount: number): boolean {
  return state.phase !== "later" && trustCount > 0;
}
