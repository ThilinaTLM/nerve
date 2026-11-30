import type { ConversationEvent } from "@nervekit/contracts/core";
import type { ToolOutputClearingMode } from "@nervekit/contracts/settings";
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
 * cleared result, so it happens in batches.
 */
export interface ToolOutputClearingPolicy {
  /** The newest tool output, up to this size, always stays intact. */
  protectTokens: number;
  /** Results smaller than this are never cleared; their stub would save little. */
  minResultTokens: number;
  /** A batch must free at least this much, so the cached prefix changes rarely. */
  minBatchTokens: number;
}

/**
 * Policies per setting mode, from replaying ~1,000 real conversations (58k requests) with cache
 * reads at 0.1× and writes at 1.25× input price. Estimated input-cost savings: conservative
 * ~12%, balanced ~18%, aggressive ~25%, each with a few batches per conversation that clears.
 * Batches under ~5k tokens pay more in re-caching than they free.
 */
const POLICIES: Record<
  Exclude<ToolOutputClearingMode, "off">,
  ToolOutputClearingPolicy
> = {
  conservative: {
    protectTokens: 20_000,
    minResultTokens: 200,
    minBatchTokens: 20_000,
  },
  balanced: {
    protectTokens: 10_000,
    minResultTokens: 200,
    minBatchTokens: 20_000,
  },
  aggressive: {
    protectTokens: 5_000,
    minResultTokens: 200,
    minBatchTokens: 10_000,
  },
};

/** The projection policy for a setting mode; undefined keeps every result intact. */
export function toolOutputClearingPolicy(
  mode: ToolOutputClearingMode,
): ToolOutputClearingPolicy | undefined {
  return mode === "off" ? undefined : POLICIES[mode];
}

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
  policy: ToolOutputClearingPolicy,
): Set<number> {
  const tokens = projected.map(({ message }) => estimateTokens(message));
  const results: number[] = [];
  const clearable = new Set<number>();
  let clearableTokens = 0;
  projected.forEach((item, index) => {
    if (item.message.role !== "toolResult") return;
    results.push(index);
    if (isClearable(item) && tokens[index] >= policy.minResultTokens) {
      clearable.add(index);
      clearableTokens += tokens[index];
    }
  });
  const cleared = new Set<number>();
  if (clearableTokens < policy.minBatchTokens) return cleared;

  const boundaries = projected.flatMap(({ message }, index) =>
    message.role === "assistant" ? [index] : [],
  );
  boundaries.push(projected.length);
  for (const boundary of boundaries) {
    // The newest results stay, including the one that crosses the protected size.
    let protectedSize = 0;
    const prunable: number[] = [];
    for (let r = results.length - 1; r >= 0; r--) {
      const index = results[r];
      if (index >= boundary) continue;
      if (protectedSize < policy.protectTokens) {
        protectedSize += cleared.has(index) ? STUB_TOKENS : tokens[index];
        continue;
      }
      if (clearable.has(index) && !cleared.has(index)) prunable.push(index);
    }
    if (!prunable.length) continue;
    const freed = prunable.reduce(
      (sum, index) => sum + tokens[index] - STUB_TOKENS,
      0,
    );
    if (freed < policy.minBatchTokens) continue;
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
