import { formatElapsedClock } from "@nervekit/ui-kit/display/time";
import type { ConversationActiveRunSnapshot } from "$lib/presentation/view-models/conversation";
import type { StatusTone } from "@nervekit/ui-kit/display/status";
import type { ConversationRunOutcome } from "../../state/conversation-render-state";
import type { TimelineItem } from "../../state/timeline";

/** Wait before any label appears, so fast replies never flash the slot. */
export const SHOW_DELAY_MS = 300;
/** Once an active label is shown, keep it at least this long. */
export const MIN_VISIBLE_MS = 400;
/** A streaming block that stops growing for this long reads as thinking. */
export const IDLE_STREAM_MS = 1500;
/** Waits longer than this soften to "Still thinking…". */
export const LONG_WAIT_MS = 20_000;
/** The elapsed timer only appears once the run is long enough to matter. */
export const TIMER_AFTER_MS = 3_000;
/** How long the completion cue stays before the slot collapses. */
export const DONE_LINGER_MS = 2_200;
/** Runs shorter than this finish silently instead of saying "Done". */
export const DONE_MIN_RUN_MS = 3_000;
/** Collapse transition budget before the row unmounts. */
export const CLOSE_MS = 300;

export type RunActivityKind =
  | "active"
  | "quiet"
  | "retry"
  | "done"
  | "stopped"
  | "failed"
  | "waiting";

/** Something the conversation still waits for after its turn ended. */
export type PendingWorkItem = {
  kind: "agent" | "command";
  id: string;
  label: string;
};
export type RunActivityTone = Extract<
  StatusTone,
  "neutral" | "warning" | "success"
>;

/** Slow spinner turn while waiting on the user or asynchronous work. */
export const WAITING_SPINNER_RATE = 0.4;

export type RunActivityView = {
  /** Whether the transcript should render the slot row at all. */
  mounted: boolean;
  /** Expanded (visible) vs collapsed; collapsing rows stay mounted briefly. */
  open: boolean;
  kind: RunActivityKind;
  /** Stable identity for label transitions; text may change within a key. */
  labelKey?: string;
  label?: string;
  tone: RunActivityTone;
  /** Remaining retry delay as a 0..1 fraction. */
  countdownFraction?: number;
  elapsedLabel?: string;
  /** Chips behind the "Waiting for" label. */
  pending?: readonly PendingWorkItem[];
  /** Spinner playback rate; 0 pauses it. */
  spinnerRate: number;
  /** The provider request has stalled long enough to offer "Retry response". */
  retryEligible?: boolean;
  /** The last run ended unfinished; offer to start the agent loop again. */
  continuable?: boolean;
};

export type RunActivityInput = {
  sending: boolean;
  activeRun?: ConversationActiveRunSnapshot;
  lastRunOutcome?: ConversationRunOutcome;
  stopping: boolean;
  /** Authoritative checkpoint operation in flight, if any. */
  compaction?: "running" | "stopping";
  /** The item the run currently stands at (`activityTail`). */
  tail?: TimelineItem;
  nowMs: number;
  /** Client time the current run was first observed as active. */
  runSeenAtMs: number;
  /** Client time the run/tail signature last changed. */
  lastChangeAtMs: number;
  /** Client time the current `lastRunOutcome` was observed ending a run. */
  outcomeSeenAtMs?: number;
  /** Sub-agents and background commands still pending once the turn ended. */
  pending?: readonly PendingWorkItem[];
  /** Client time pending work was first observed with no turn running. */
  waitingSeenAtMs?: number;
  /** Client time a Stop ended pending work that had no turn running. */
  stoppedSeenAtMs?: number;
};

export type TailPhase =
  | "prompt"
  | "streaming"
  | "settling"
  | "tool"
  | "awaiting_user"
  | "after_tools"
  | "thinking";

const HIDDEN: RunActivityView = {
  mounted: false,
  open: false,
  kind: "quiet",
  tone: "neutral",
  spinnerRate: 1,
};

/**
 * The item that says what the run is doing: an open tool call wherever it
 * sits, one waiting on the user first, because the model is asked again only
 * once every call of the turn has settled. Otherwise the last item.
 */
export function activityTail(
  prefix: readonly TimelineItem[],
  tail: readonly TimelineItem[],
): TimelineItem | undefined {
  let open: TimelineItem | undefined;
  for (const items of [tail, prefix])
    for (let index = items.length - 1; index >= 0; index--) {
      const item = items[index]!;
      if (item.kind !== "tool") continue;
      const status = item.toolCall?.status;
      if (status === "waiting") return item;
      if (status === "committed" || status === "running") open ??= item;
    }
  return open ?? tail.at(-1) ?? prefix.at(-1);
}

export function tailPhase(tail: TimelineItem | undefined): TailPhase {
  if (!tail) return "thinking";
  if (tail.kind === "message") {
    if (tail.item.role === "user") return "prompt";
    if (tail.item.live && !tail.item.done) return "streaming";
    // Finished assistant output is usually the final answer; give the run
    // time to complete before calling it thinking again.
    if (tail.item.role === "assistant") return "settling";
    return "thinking";
  }
  if (tail.kind === "tool") {
    const status = tail.toolCall?.status;
    if (!status) return "tool";
    if (status === "waiting") return "awaiting_user";
    if (status === "committed" || status === "running") return "tool";
    return "after_tools";
  }
  return "thinking";
}

/**
 * Cheap identity of "something visibly changed". The caller stamps
 * `lastChangeAtMs` whenever this string changes; idle and long-wait timing
 * is measured from that stamp.
 */
export function runActivitySignature(
  activeRun: ConversationActiveRunSnapshot | undefined,
  tail: TimelineItem | undefined,
  responseRevision = 0,
): string {
  const run = activeRun
    ? `${responseRevision}:${activeRun.runId}:${activeRun.status}:${activeRun.turns.length}:${activeRun.retry?.attempt ?? 0}`
    : `${responseRevision}`;
  if (!tail) return run;
  if (tail.kind === "message") {
    return `${run}|${tail.key}:${tail.item.text.length}:${tail.item.done ? 1 : 0}`;
  }
  if (tail.kind === "tool") {
    return `${run}|${tail.key}:${tail.toolCall?.status ?? ""}:${tail.draft?.block.done ? 1 : 0}`;
  }
  return `${run}|${tail.key}`;
}

function parseMs(value: string | undefined): number | undefined {
  const parsed = value ? Date.parse(value) : Number.NaN;
  return Number.isFinite(parsed) ? parsed : undefined;
}

function runDuration(outcome: ConversationRunOutcome): number {
  const start = parseMs(outcome.startedAt);
  const end = parseMs(outcome.endedAt);
  return start !== undefined && end !== undefined
    ? Math.max(0, end - start)
    : 0;
}

/** Brief "Done in …" cue for a long run that completed while in view. */
function finishedView(input: RunActivityInput): RunActivityView {
  const outcome = input.lastRunOutcome;
  if (!outcome || input.outcomeSeenAtMs === undefined) return HIDDEN;
  const since = input.nowMs - input.outcomeSeenAtMs;
  const duration = runDuration(outcome);
  if (duration < DONE_MIN_RUN_MS) {
    return since < CLOSE_MS ? { ...HIDDEN, mounted: true } : HIDDEN;
  }
  if (since >= DONE_LINGER_MS + CLOSE_MS) return HIDDEN;
  return {
    mounted: true,
    open: since < DONE_LINGER_MS,
    kind: "done",
    labelKey: "done",
    label: `Done in ${formatElapsedClock(duration)}`,
    tone: "success",
    spinnerRate: 1,
  };
}

/**
 * A run that ended unfinished (stopped, failed, interrupted) keeps the slot
 * open with Continue until the next run starts, however long ago it ended.
 */
function unfinishedView(outcome: ConversationRunOutcome): RunActivityView {
  const duration = formatElapsedClock(runDuration(outcome));
  const base = {
    mounted: true,
    open: true,
    spinnerRate: 1,
    continuable: true,
  };
  if (outcome.outcome === "stopped")
    return {
      ...base,
      kind: "stopped",
      labelKey: "stopped",
      label: `Stopped after ${duration}`,
      tone: "neutral",
    };
  // An interrupted run's end is the daemon's restart, not a real duration.
  const interrupted = outcome.outcome === "interrupted";
  return {
    ...base,
    kind: "failed",
    labelKey: outcome.outcome,
    label: interrupted ? "Interrupted" : `Failed after ${duration}`,
    tone: "warning",
  };
}

/** Stop acknowledged with the same stop/exit choreography as a stopped run. */
function stoppedWaitingView(input: RunActivityInput): RunActivityView {
  const since = input.nowMs - (input.stoppedSeenAtMs ?? input.nowMs);
  if (since >= DONE_LINGER_MS + CLOSE_MS) return HIDDEN;
  return {
    mounted: true,
    open: since < DONE_LINGER_MS,
    kind: "stopped",
    labelKey: "stopped",
    label: "Stopped",
    tone: "neutral",
    spinnerRate: 1,
  };
}

/** Calm, slowly spinning row while asynchronous work outlives the turn. */
function waitingView(
  input: RunActivityInput,
  pending: readonly PendingWorkItem[],
): RunActivityView {
  if (input.stopping)
    return {
      mounted: true,
      open: true,
      kind: "active",
      labelKey: "stopping",
      label: "Stopping…",
      tone: "neutral",
      spinnerRate: 1,
    };
  const since = parseMs(input.lastRunOutcome?.endedAt) ?? input.waitingSeenAtMs;
  return {
    mounted: true,
    open: true,
    kind: "waiting",
    labelKey: "waiting",
    label: "Waiting for",
    tone: "neutral",
    pending,
    elapsedLabel:
      since === undefined ? undefined : formatElapsedClock(input.nowMs - since),
    spinnerRate: WAITING_SPINNER_RATE,
  };
}

/**
 * Compaction owns the slot while the server reports it in flight. An
 * automatic one keeps the conversation's run clock; a manual one has no run,
 * so it shows no timer at all.
 */
function compactionView(input: RunActivityInput): RunActivityView {
  const run = input.activeRun;
  const stopping = input.compaction === "stopping";
  const runStart = parseMs(run?.startedAt) ?? input.runSeenAtMs;
  const runElapsed = Math.max(0, input.nowMs - runStart);
  return {
    mounted: true,
    open: true,
    kind: "active",
    labelKey: stopping ? "compaction-stopping" : "compaction",
    label: stopping ? "Stopping compaction…" : "Compacting context…",
    tone: "neutral",
    spinnerRate: 1,
    elapsedLabel:
      run && run.status !== "interrupted" && runElapsed >= TIMER_AFTER_MS
        ? formatElapsedClock(runElapsed)
        : undefined,
  };
}

/** Pure projection of run state into the tail activity slot. */
export function deriveRunActivity(input: RunActivityInput): RunActivityView {
  const run = input.activeRun;
  const active = input.sending || Boolean(run && run.status !== "interrupted");
  if (input.compaction) return compactionView(input);
  if (!active) {
    if (input.pending?.length) return waitingView(input, input.pending);
    if (input.stoppedSeenAtMs !== undefined) return stoppedWaitingView(input);
    const outcome = input.lastRunOutcome;
    if (outcome && outcome.outcome !== "completed")
      return unfinishedView(outcome);
    return finishedView(input);
  }
  if (run?.status === "interrupted") return HIDDEN;

  const now = input.nowMs;
  const runStart = parseMs(run?.startedAt) ?? input.runSeenAtMs;
  const runElapsed = Math.max(0, now - runStart);
  const base = {
    mounted: true,
    open: now - input.runSeenAtMs >= SHOW_DELAY_MS,
    elapsedLabel:
      runElapsed >= TIMER_AFTER_MS ? formatElapsedClock(runElapsed) : undefined,
    spinnerRate: 1,
  };
  const quiet = (label?: string): RunActivityView => ({
    ...base,
    kind: "quiet",
    tone: "neutral",
    spinnerRate: 0.8,
    ...(label ? { label, labelKey: label } : {}),
  });

  if (input.stopping || run?.status === "aborting") {
    return {
      ...base,
      kind: "active",
      labelKey: "stopping",
      label: "Stopping…",
      tone: "neutral",
    };
  }

  if (run?.status === "retrying" && run.retry) {
    const retry = run.retry;
    const retryAt = parseMs(retry.retryAt);
    const remaining = retryAt === undefined ? 0 : Math.max(0, retryAt - now);
    const seconds = Math.ceil(remaining / 1000);
    const attempt = `(${retry.attempt}/${retry.maxRetries})`;
    return {
      ...base,
      kind: "retry",
      labelKey: `retry:${retry.attempt}`,
      label:
        seconds > 0
          ? `Provider error · retrying in ${seconds}s ${attempt}`
          : `Retrying ${attempt}…`,
      tone: "warning",
      countdownFraction:
        retry.delayMs > 0 ? Math.min(1, remaining / retry.delayMs) : 0,
    };
  }

  const phase = tailPhase(input.tail);
  if (run?.status === "waiting" || phase === "awaiting_user") {
    // Human time is open-ended, so no ticking clock while the run is parked
    // on an approval, question, or plan review. The spinner keeps a slow,
    // calm turn so the run still reads as alive rather than frozen.
    return {
      ...quiet("Waiting for you"),
      elapsedLabel: undefined,
      spinnerRate: WAITING_SPINNER_RATE,
    };
  }
  if (phase === "tool") return quiet();

  const waited = Math.max(0, now - input.lastChangeAtMs);
  if (
    (phase === "streaming" || phase === "settling") &&
    waited < IDLE_STREAM_MS
  ) {
    return quiet();
  }
  if (waited < SHOW_DELAY_MS) return quiet();

  const longWait = waited >= LONG_WAIT_MS;
  const label = longWait
    ? "Still thinking…"
    : phase === "after_tools"
      ? "Reading results…"
      : !run || run.turns.length === 0
        ? "Starting…"
        : "Thinking…";
  return {
    ...base,
    kind: "active",
    labelKey: label,
    label,
    tone: "neutral",
    spinnerRate: longWait ? 0.5 : 1,
    ...(longWait ? { retryEligible: true } : {}),
  };
}

export type StableRunActivity = {
  view: RunActivityView;
  activeSince: number;
};

/**
 * Hold an active label for `MIN_VISIBLE_MS` so fast tool loops or short
 * stream pauses never flicker it. Elapsed/open state always stays current.
 */
export function stabilizeRunActivity(
  previous: StableRunActivity | undefined,
  next: RunActivityView,
  nowMs: number,
): StableRunActivity {
  const prev = previous?.view;
  if (
    prev?.kind === "active" &&
    next.mounted &&
    next.kind === "quiet" &&
    !next.label &&
    nowMs - previous!.activeSince < MIN_VISIBLE_MS
  ) {
    return {
      view: {
        ...next,
        kind: prev.kind,
        label: prev.label,
        labelKey: prev.labelKey,
        tone: prev.tone,
        spinnerRate: prev.spinnerRate,
      },
      activeSince: previous!.activeSince,
    };
  }
  // A row already on screen (e.g. Continue) stays open through the next run's
  // show delay instead of collapsing and reopening.
  if (
    prev?.open &&
    next.mounted &&
    !next.open &&
    (next.kind === "active" || next.kind === "quiet")
  ) {
    next = { ...next, open: true };
  }
  const becameActive = next.kind === "active" && prev?.kind !== "active";
  return {
    view: next,
    activeSince: becameActive ? nowMs : (previous?.activeSince ?? nowMs),
  };
}
