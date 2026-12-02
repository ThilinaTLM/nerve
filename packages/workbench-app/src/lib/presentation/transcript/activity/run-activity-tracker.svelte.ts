import { createClock } from "../../clock/clock.svelte";
import type { ConversationActiveRunSnapshot } from "$lib/presentation/view-models/conversation";
import type { ConversationRunOutcome } from "../../state/conversation-render-state";
import type { TimelineItem } from "../../state/timeline";
import {
  deriveRunActivity,
  type PendingWorkItem,
  runActivitySignature,
  stabilizeRunActivity,
  type RunActivityView,
  type StableRunActivity,
} from "./run-activity";

export type RunActivitySource = {
  sending: boolean;
  activeRun?: ConversationActiveRunSnapshot;
  lastRunOutcome?: ConversationRunOutcome;
  stopping: boolean;
  compaction?: "running" | "stopping";
  tail?: TimelineItem;
  pending?: readonly PendingWorkItem[];
  /** Bumps when the provider request restarts, even with no new output. */
  responseRevision?: number;
};

const TICK_MS = 250;

/**
 * Owns the client-side clock and observation stamps for the run activity
 * slot. Create it in the transcript list (not the virtualized row) so row
 * recycling never resets timers. Timestamps used for show/idle/linger timing
 * are client-observed; only elapsed and retry countdowns read server times.
 */
export function createRunActivityTracker(source: () => RunActivitySource): {
  readonly view: RunActivityView;
} {
  let runSeenAtMs: number | undefined;
  let signature: string | undefined;
  let lastChangeAtMs = Date.now();
  // Outcomes present at creation belong to runs that ended before this view
  // existed; never replay their completion cue.
  let seenOutcomeRunId = source().lastRunOutcome?.runId;
  let outcomeSeenAtMs: number | undefined;
  let stable: StableRunActivity | undefined;
  let waitingSeenAtMs: number | undefined;
  // Stop pressed while only background work remained: its cue outlives the
  // request until that work has actually drained.
  let stopWhileWaiting = false;
  let stoppedSeenAtMs: number | undefined;

  const view = $derived.by(() => {
    const input = source();
    const nowMs = Math.max(clock.now, Date.now());
    const active =
      input.sending ||
      Boolean(input.activeRun && input.activeRun.status !== "interrupted");
    if (active) runSeenAtMs ??= nowMs;
    else runSeenAtMs = undefined;

    const nextSignature = runActivitySignature(
      input.activeRun,
      input.tail,
      input.responseRevision,
    );
    if (nextSignature !== signature) {
      signature = nextSignature;
      lastChangeAtMs = nowMs;
    }

    const outcomeRunId = input.lastRunOutcome?.runId;
    if (outcomeRunId !== seenOutcomeRunId) {
      seenOutcomeRunId = outcomeRunId;
      outcomeSeenAtMs = outcomeRunId ? nowMs : undefined;
    }

    if (!active && input.pending?.length) waitingSeenAtMs ??= nowMs;
    else waitingSeenAtMs = undefined;

    if (active) {
      stopWhileWaiting = false;
      stoppedSeenAtMs = undefined;
    } else if (input.stopping && input.pending?.length) {
      stopWhileWaiting = true;
    } else if (stopWhileWaiting && !input.pending?.length) {
      stopWhileWaiting = false;
      stoppedSeenAtMs = nowMs;
    }

    stable = stabilizeRunActivity(
      stable,
      deriveRunActivity({
        ...input,
        nowMs,
        runSeenAtMs: runSeenAtMs ?? nowMs,
        lastChangeAtMs,
        outcomeSeenAtMs,
        waitingSeenAtMs,
        stoppedSeenAtMs,
      }),
      nowMs,
    );
    return stable.view;
  });

  // An unfinished run's row is static until the next run; it needs no clock.
  const ticking = $derived(view.mounted && !view.continuable);
  const clock = createClock(() => (ticking ? TICK_MS : undefined));

  return {
    get view() {
      return view;
    },
  };
}
