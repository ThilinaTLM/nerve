import type {
  ApprovalWithToolCall,
  PlanReviewRecord,
  QueuedPromptRecord,
  UserQuestionRecord,
} from "../state/tool-types";
import type { TranscriptDisplayNode } from "./transcript-presentation";
import type { TranscriptEntranceMotion } from "./transcript-entry-motion";
import { toolLifecycleSpec } from "../tools/lifecycle/registry";

export type TimelineRowItem = {
  kind: "timeline";
  key: string;
  node: TranscriptDisplayNode;
  entranceMotion?: TranscriptEntranceMotion;
  queuedPrompt?: QueuedPromptRecord;
};

export type TranscriptRowItem =
  | TimelineRowItem
  | { kind: "activity"; key: string };

export function acceptedPromptRow(prompt: QueuedPromptRecord): TimelineRowItem {
  const key = `input:${prompt.id}`;
  return {
    kind: "timeline",
    key,
    queuedPrompt: prompt,
    node: {
      kind: "message",
      key,
      item: {
        inputId: prompt.id,
        role: "user",
        text: prompt.text,
        createdAt: prompt.createdAt,
        optimistic: true,
      },
    },
  };
}

export function uniqueRowKey(key: string, seen: Map<string, number>): string {
  const count = seen.get(key) ?? 0;
  seen.set(key, count + 1);
  return count === 0 ? key : `${key}:duplicate:${count}`;
}

export function entranceEligible(node: TranscriptDisplayNode): boolean {
  if (node.kind === "message") return Boolean(node.item.live);
  if (node.kind === "thinking_group") {
    return node.items.some((member) => Boolean(member.item.live));
  }
  // System notices arrive mid-run, so they animate in like live content.
  if (
    node.kind === "task_result" ||
    node.kind === "system_event" ||
    node.kind === "run_status" ||
    node.kind === "compaction"
  ) {
    return true;
  }
  return node.kind === "tool" && Boolean(node.draft);
}

export interface TranscriptMeasurementContext {
  readonly approvalsByToolCallId: ReadonlyMap<string, ApprovalWithToolCall>;
  readonly questionsByToolCallId: ReadonlyMap<string, UserQuestionRecord>;
  readonly reviewsByToolCallId: ReadonlyMap<string, PlanReviewRecord>;
  readonly outcomeUnknownToolCallIds?: ReadonlySet<string>;
  readonly active: boolean;
  /** Open folds and the open members inside them. */
  readonly expandedKeys?: ReadonlySet<string>;
}

export function measurementVersionForRow(
  row: TranscriptRowItem,
  context: TranscriptMeasurementContext,
): string {
  if (row.kind === "activity") return "activity";
  const node = row.node;
  if (node.kind === "tool_fold") {
    const expanded = context.expandedKeys;
    return [
      "fold",
      expanded?.has(node.key) ? "open" : "closed",
      ...node.items.map(
        (item) => `${item.key}:${expanded?.has(item.key) ? "open" : "closed"}`,
      ),
    ].join(":");
  }
  if (node.kind === "thinking_group") {
    return node.items
      .map(
        (member) =>
          `${member.item.text.length}:${member.item.live ? "live" : "stored"}:${member.item.done ? "done" : "open"}`,
      )
      .join("|");
  }
  if (node.kind === "message") {
    const item = node.item;
    return [
      item.text.length,
      item.live ? "live" : "stored",
      item.done ? "done" : "open",
      item.optimistic ? "optimistic" : "settled",
      row.queuedPrompt?.presentation ?? "delivered",
      item.stopReason ?? "ok",
      item.errorMessage?.length ?? 0,
    ].join(":");
  }
  if (node.kind === "tool") {
    if (!node.toolCall) {
      const block = node.draft?.block;
      const progress = block?.progress;
      const lifecycle = toolLifecycleSpec(block?.toolName ?? "tool");
      return [
        "draft",
        `arg:${lifecycle.argumentRegion}`,
        `placeholder:${lifecycle.resultPlaceholder?.variant ?? "none"}`,
        block?.argsText.length ?? 0,
        block?.done ? "done" : "open",
        progress?.lineCount ?? 0,
        progress?.generatedLineCount ?? 0,
        progress?.generatedPreview?.length ?? 0,
        block?.argsText || progress?.generatedPreview
          ? "activity-visible"
          : "header-only",
      ].join(":");
    }
    const toolCallId = node.toolCall.id;
    const lifecycle = toolLifecycleSpec(node.toolCall.toolName);
    const approval = context.approvalsByToolCallId.get(toolCallId);
    const question = context.questionsByToolCallId.get(toolCallId);
    const plan = context.reviewsByToolCallId.get(toolCallId);
    return [
      "tool",
      `arg:${lifecycle.argumentRegion}`,
      `placeholder:${lifecycle.resultPlaceholder?.variant ?? "none"}`,
      node.toolCall.status,
      node.toolCall.updatedAt,
      node.liveOutput?.updatedAt ?? "no-output",
      context.active ? "body-hydrated" : "body-deferred",
      node.toolCall.status === "failed" || node.toolCall.status === "denied"
        ? "activity-error"
        : "activity-visible",
      approval ? `${approval.toolCallId}:${approval.status}` : "no-approval",
      question ? `${question.toolCallId}:${question.status}` : "no-question",
      plan ? `${plan.toolCallId}:${plan.status}` : "no-plan",
      context.outcomeUnknownToolCallIds?.has(toolCallId)
        ? "outcome-unknown"
        : "outcome-known",
    ].join(":");
  }
  if (node.kind === "task_result") {
    const notice = node.notice;
    return [
      notice.taskKind ?? "task",
      notice.event ?? "unknown",
      notice.status ?? "none",
      notice.exitCode ?? "no-exit",
      notice.signal ?? "no-signal",
      notice.taskName?.length ?? 0,
      notice.groupName?.length ?? 0,
      notice.commandPreview?.length ?? 0,
      notice.command?.length ?? 0,
      notice.output?.length ?? 0,
      notice.taskId ? "actionable" : "static",
    ].join(":");
  }
  if (node.kind === "system_event") {
    return [
      "system",
      node.notice.kind,
      node.notice.summary?.length ?? 0,
      node.notice.text.length,
    ].join(":");
  }
  if (node.kind === "run_status") {
    const notice = node.notice;
    return [
      "run",
      notice.state,
      notice.attempt ?? "no-attempt",
      notice.maxRetries ?? "no-max",
      notice.errorMessage?.length ?? 0,
    ].join(":");
  }
  if (node.kind === "compaction") {
    const notice = node.notice;
    return [
      "compaction",
      notice.state,
      notice.summaryPreview?.length ?? 0,
      notice.summary?.length ?? 0,
      notice.errorMessage?.length ?? 0,
    ].join(":");
  }
  return node.key;
}

/** Row indexes of the user messages, for previous/next message navigation. */
export function userMessageRowIndexes(
  rows: readonly TranscriptRowItem[],
): number[] {
  return rows.flatMap((row, index) =>
    row.kind === "timeline" &&
    row.node.kind === "message" &&
    row.node.item.role === "user"
      ? [index]
      : [],
  );
}

/** Row showing a stored entry's message, if it is in the transcript. */
export function transcriptRowIndexOfEntry(
  rows: readonly TranscriptRowItem[],
  entryId: string,
): number | undefined {
  const index = rows.findIndex(
    (row) =>
      row.kind === "timeline" &&
      row.node.kind === "message" &&
      (row.node.item.id === entryId ||
        row.node.item.id?.startsWith(`${entryId}:`)),
  );
  return index >= 0 ? index : undefined;
}
