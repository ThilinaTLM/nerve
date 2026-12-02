import type {} from "$lib/presentation/view-models/conversation";

/**
 * Presentation-only record of how the most recent run ended. The reducer
 * captures it just before clearing `activeRun`, so the transcript can show a
 * brief "Done in …" cue, or offer Continue after an unfinished run.
 */
export interface ConversationRunOutcome {
  runId: string;
  outcome: "completed" | "stopped" | "failed" | "interrupted";
  startedAt: string;
  endedAt: string;
}
