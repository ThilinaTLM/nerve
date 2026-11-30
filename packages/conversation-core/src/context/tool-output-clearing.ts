import type { ConversationEvent } from "@nervekit/contracts/core";
import type { AgentResultProfileId } from "@nervekit/contracts/tools";
import { estimateTokens } from "@nervekit/harness/compaction";
import { formatByteSize } from "@nervekit/tools/result-projection";
import type { Message, ProjectedMessage } from "./context-projection.js";

type ToolResponseEvent = Extract<
  ConversationEvent,
  { type: "tool_call_response" }
>;

/**
 * When older tool output leaves the provider-visible history. Sizes are estimated tokens.
 *
 * Clearing rewrites earlier messages, so the provider re-caches everything after the first
 * cleared result: about `(cacheWrite - cacheRead) × invalidated ≈ 1.15 × invalidated` input
 * tokens once. Each later request saves `cacheRead × cleared ≈ 0.1 × cleared`. Requiring
 * `cleared ≥ 0.4 × invalidated` pays the rewrite back within about 30 requests, well under
 * the typical run between compactions.
 */
export interface ToolOutputClearingSettings {
  /** The newest tool output, up to this size, always stays intact. */
  protectTokens: number;
  /** Results smaller than this are never cleared; their stub would save little. */
  minResultTokens: number;
  /** A batch must free at least this much. */
  minBatchTokens: number;
  /** A batch must free at least this share of the history it invalidates. */
  minBatchShare: number;
}

export const DEFAULT_TOOL_OUTPUT_CLEARING: ToolOutputClearingSettings = {
  protectTokens: 40_000,
  minResultTokens: 500,
  minBatchTokens: 20_000,
  minBatchShare: 0.4,
};

/** Stub size used for planning; the real stub is built only for cleared results. */
const STUB_TOKENS = 60;
const STATUS_LINE_MAX_CHARS = 120;
/** Answers and sub-agent reports are the agent's only copy of decisions it acts on. */
const KEPT_PROFILES = new Set<AgentResultProfileId>([
  "human_response",
  "delegation_report",
]);
/** Their projection ends with the process footer (`exit 1 · 12.4s`). */
const FOOTER_PROFILES = new Set<AgentResultProfileId>([
  "process_output",
  "script_output",
]);

/**
 * Indices of tool results to replace with a stub. A pure function of the projected history:
 * it replays the decision at every earlier request (each assistant message) so results cleared
 * then stay cleared now, and the prefix only changes when a new batch is worth it.
 */
export function planToolOutputClearing(
  projected: ProjectedMessage[],
  settings: ToolOutputClearingSettings = DEFAULT_TOOL_OUTPUT_CLEARING,
): Set<number> {
  const tokens = projected.map(({ message }) => estimateTokens(message));
  const results: number[] = [];
  const clearable = new Set<number>();
  let clearableTokens = 0;
  projected.forEach((item, index) => {
    if (item.message.role !== "toolResult") return;
    results.push(index);
    if (isClearable(item) && tokens[index] >= settings.minResultTokens) {
      clearable.add(index);
      clearableTokens += tokens[index];
    }
  });
  const cleared = new Set<number>();
  if (clearableTokens < settings.minBatchTokens) return cleared;

  const boundaries = projected.flatMap(({ message }, index) =>
    message.role === "assistant" ? [index] : [],
  );
  boundaries.push(projected.length);
  for (const boundary of boundaries) {
    // The newest results stay, including the one that crosses the protected size.
    let protectedSize = 0;
    let prunable: number[] = [];
    for (let r = results.length - 1; r >= 0; r--) {
      const index = results[r];
      if (index >= boundary) continue;
      if (protectedSize < settings.protectTokens) {
        protectedSize += cleared.has(index) ? STUB_TOKENS : tokens[index];
        continue;
      }
      if (clearable.has(index) && !cleared.has(index)) prunable.push(index);
    }
    if (!prunable.length) continue;
    prunable = prunable.reverse();
    const freed = prunable.reduce(
      (sum, index) => sum + tokens[index] - STUB_TOKENS,
      0,
    );
    if (freed < settings.minBatchTokens) continue;
    let invalidated = 0;
    for (let index = prunable[0]; index < boundary; index++)
      invalidated += cleared.has(index) ? STUB_TOKENS : tokens[index];
    if (freed < settings.minBatchShare * invalidated) continue;
    for (const index of prunable) cleared.add(index);
  }
  return cleared;
}

function isClearable({ event, message }: ProjectedMessage): boolean {
  if (event.type !== "tool_call_response" || message.role !== "toolResult")
    return false;
  const profile = event.payload.agentProjectionSnapshot?.profile;
  if (profile && KEPT_PROFILES.has(profile)) return false;
  // Images have no single readable file to point back to.
  return event.payload.agentProjection.every((block) => block.type === "text");
}

/** Replacement content for a cleared result: size, recovery path and the process status line. */
export function clearedToolOutputText(
  response: ToolResponseEvent,
  outputPath: string | undefined,
): string {
  const text = response.payload.agentProjection
    .map((block) => (block.type === "text" ? block.text : ""))
    .join("\n");
  const snapshot = response.payload.agentProjectionSnapshot;
  const bytes = snapshot?.originalTextBytes ?? Buffer.byteLength(text);
  const lines = snapshot?.originalTextLines ?? text.split("\n").length;
  const recovery = outputPath
    ? `Full output: ${outputPath}`
    : "Run the call again if you need it.";
  const notice = `[Older tool output cleared from context: ${formatByteSize(bytes)}, ${lines} lines. ${recovery}]`;
  const status =
    snapshot && FOOTER_PROFILES.has(snapshot.profile)
      ? text.trimEnd().split("\n").at(-1)
      : undefined;
  return status && status.length <= STATUS_LINE_MAX_CHARS
    ? `${notice}\n${status}`
    : notice;
}

export function clearedToolResultMessage(
  message: Message,
  text: string,
): Message {
  return message.role === "toolResult"
    ? { ...message, content: [{ type: "text", text }] }
    : message;
}
