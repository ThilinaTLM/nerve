import { conversationCatalog } from "../state/conversation-catalog.svelte";
import { compactionOperationNotice } from "$lib/presentation/state/transcript";
import type { ConversationTransientState } from "$lib/presentation/state/transcript-types";
import { promptPresentations } from "./prompt-presentation";
import { isCacheWarmEvent, withoutCacheWarms } from "./cache-warm-events";
import { permissionRuleSchema } from "@nervekit/contracts/permissions";
import type {
  TransferredConversationEvent,
  ConversationSnapshot,
  EventTreeNode,
  ToolCall,
} from "@nervekit/contracts/core";
import type {
  ConversationEntry,
  ConversationTreeNode,
  ToolCallTranscriptRecord,
  ConversationActiveRunSnapshot,
  ConversationLiveContentBlockSnapshot,
  QueuedPromptRecord,
  ApprovalRecord,
  UserQuestionRecord,
  PlanReviewRecord,
} from "$lib/presentation/view-models/conversation";
import type { ConversationRunOutcome } from "$lib/presentation/state/conversation-render-state";
import type { LiveAssistantBlock } from "../state/core-conversation-store.svelte";

type Memo<T> = { deps: readonly unknown[]; value: T };

/**
 * Returns the previously built value for `source` while `deps` are unchanged.
 * Stable row/toolCall identity lets downstream deriveds short-circuit instead
 * of re-presenting every card on each snapshot or delta.
 */
function memoized<S extends object, T>(
  cache: WeakMap<S, Memo<T>>,
  source: S,
  deps: readonly unknown[],
  build: () => T,
): T {
  const hit = cache.get(source);
  if (hit && hit.deps.every((dep, i) => Object.is(dep, deps[i])))
    return hit.value;
  const value = build();
  cache.set(source, { deps, value });
  return value;
}

const entryCache = new WeakMap<
  TransferredConversationEvent,
  Memo<ConversationEntry>
>();
const toolRecordCache = new WeakMap<object, Memo<ToolCallTranscriptRecord>>();

function toolPreviewText(value: unknown): string {
  if (typeof value === "string") return value;
  if (!value || typeof value !== "object" || Array.isArray(value)) return "";
  if ("content" in value && typeof value.content === "string")
    return value.content;
  if ("contentBlocks" in value && Array.isArray(value.contentBlocks))
    return value.contentBlocks
      .flatMap((block) =>
        block?.type === "text" && typeof block.text === "string"
          ? [block.text]
          : [],
      )
      .join("\n");
  return "";
}

export function eventEntry(
  event: TransferredConversationEvent,
): ConversationEntry {
  const base: ConversationEntry = {
    id: event.id,
    conversationId: event.conversationId,
    agentId: event.conversationId,
    parentEntryId: event.previousEventId ?? undefined,
    runId: event.turnId ?? undefined,
    turnId: event.turnId ?? undefined,
    kind: "message",
    role: "system",
    text: "",
    createdAt: event.createdAt,
  };
  switch (event.type) {
    case "user_message":
      return {
        ...base,
        role: "user",
        inputId: event.inputId ?? undefined,
        text: event.payload.originalText,
      };
    case "assistant_message":
      return {
        ...base,
        role: "assistant",
        liveMessageId: event.id,
        text:
          event.payload.content
            .filter((b) => b.type === "text")
            .map((b) => b.text)
            .join("\n") ||
          (event.payload.content.some((b) => b.type === "toolCall")
            ? "[Tool call: " +
              event.payload.content
                .filter((b) => b.type === "toolCall")
                .map((b) => b.name)
                .join(", ") +
              "]"
            : ""),
        usage: { ...event.payload.usage, cost: event.payload.usage.cost.total },
        details: {
          thinkingBlocks: event.payload.content
            .filter((b) => b.type === "thinking")
            .map((b) => ({ text: b.thinking, redacted: b.redacted })),
          content: event.payload.content.map((b) =>
            b.type === "thinking" ? { ...b, text: b.thinking } : b,
          ),
          stopReason: event.payload.stopReason,
          errorMessage: event.payload.errorMessage,
        },
      };
    case "tool_call_response":
      return {
        ...base,
        kind: "tool_result",
        text: toolPreviewText(event.payload.userProjection.resultPreview),
        details: {
          toolCallId: event.payload.providerCallId,
          toolRecordId: event.payload.toolCallId,
          toolName: event.payload.toolName,
          isError: event.payload.outcome === "failed",
        },
      };
    case "compaction":
      return {
        ...base,
        kind: "compaction",
        text: event.payload.summary,
        summary: event.payload.summary,
        tokensBefore: event.payload.tokensBefore,
        firstKeptEntryId: event.payload.firstKeptEventId ?? undefined,
        details: event.payload.details,
      };
    case "system_event": {
      const p = event.payload;
      if (p.subtype === "execution_state")
        return {
          ...base,
          runId: p.transition === "started" ? event.id : p.executionId,
          kind: "run_status",
          text: p.failure?.message ?? p.retry?.error ?? "",
          details: {
            type: "agent_run_retry_status",
            state: p.retry?.exhausted ? "retry_exhausted" : p.transition,
            errorMessage: p.failure?.message ?? p.retry?.error,
            failureCategory: p.failure?.category,
            attempt: p.retry?.attempt,
            maxRetries: p.retry?.maxAttempts,
            delayMs: p.retry?.delayMs,
            retryAt: p.retry
              ? new Date(
                  Date.parse(event.createdAt) + p.retry.delayMs,
                ).toISOString()
              : undefined,
          },
        };
      if (p.subtype === "task_result" && p.task.kind === "bash")
        return {
          ...base,
          kind: "task_result",
          text: p.text,
          details: {
            type: "task_result",
            event: p.outcome,
            status: p.outcome,
            exitCode: p.task.exitCode,
            output: p.text,
          },
        };
      if (p.subtype === "task_result" && p.task.kind === "launch")
        return {
          ...base,
          kind: "task_result",
          text: p.text,
          details: {
            type: "task_result",
            taskKind: "launch",
            taskId: p.task.id,
            taskName: p.task.name,
            command: p.task.command,
            event: p.outcome,
            status: p.outcome,
            exitCode: p.task.exitCode ?? undefined,
            // The first line restates the name, run, command and status for the agent.
            output: p.text.includes("\n")
              ? p.text.slice(p.text.indexOf("\n") + 1)
              : "",
          },
        };
      // Never rendered: committedTranscript drops cache refreshes before they reach the transcript.
      if (p.subtype === "cache_warm") return { ...base, text: "", details: p };
      return {
        ...base,
        kind: p.subtype === "task_result" ? "subagent_run_event" : "message",
        text: p.text,
        details: p,
      };
    }
  }
}

function toolRecord(
  snapshot: ConversationSnapshot,
  source:
    | ToolCall
    | Extract<TransferredConversationEvent, { type: "tool_call_response" }>,
  runId: string,
): ToolCallTranscriptRecord {
  return memoized(
    toolRecordCache,
    source,
    [
      "state" in source ? `${source.state}:${source.updatedAt}` : undefined,
      snapshot.conversation.projectId,
      snapshot.conversation.id,
      snapshot.config.workingDirectory,
      runId,
      conversationCatalog.toolRisks[
        "payload" in source ? source.payload.toolName : source.toolName
      ],
    ],
    () => buildToolRecord(snapshot, source, runId),
  );
}

function buildToolRecord(
  snapshot: ConversationSnapshot,
  source:
    | ToolCall
    | Extract<TransferredConversationEvent, { type: "tool_call_response" }>,
  runId: string,
): ToolCallTranscriptRecord {
  const open = "state" in source;
  const p = open ? source : source.payload;
  const status: ToolCallTranscriptRecord["status"] = open
    ? source.state === "running"
      ? "running"
      : source.state === "awaiting_input" ||
          source.state === "awaiting_approval"
        ? "waiting"
        : "committed"
    : source.payload.outcome === "indeterminate"
      ? "failed"
      : source.payload.outcome;
  const time = open ? source.updatedAt : source.createdAt;
  let interaction: ToolCallTranscriptRecord["interaction"];
  if (open && source.interaction && !source.interaction.resolution) {
    const i = source.interaction;
    const base = {
      status: "pending" as const,
      requestedAt: source.updatedAt,
      updatedAt: source.updatedAt,
    };
    if (i.kind === "configuration_blocked")
      interaction = {
        ...base,
        kind: "configuration_blocked",
        request: i.request,
      };
    if (i.kind === "approval")
      interaction = {
        ...base,
        kind: "approval",
        request: {
          risk:
            p.supervision?.effectiveRisk ??
            conversationCatalog.toolRisks[source.toolName],
          reason: i.request.reason,
          offeredScopes: [
            "single_call",
            "always_conversation",
            "always_project",
            "always_user",
          ],
          suggestedExceptions: [],
          suggestedRules: i.request.suggestedRules.flatMap((rule) => {
            const parsed = permissionRuleSchema.safeParse(rule);
            return parsed.success ? [parsed.data] : [];
          }),
        },
      };
    if (i.kind === "user_input")
      interaction = {
        ...base,
        kind: "user_input",
        request: { ...i.request, required: true },
      };
    if (i.kind === "plan_review")
      interaction = {
        ...base,
        kind: "plan_review",
        request: {
          planPath: i.request.path,
          title: i.request.title,
          summary: i.request.summary,
          slug: source.id,
          allowNewConversation: false,
        },
      };
  }

  return {
    id: open ? source.id : source.payload.toolCallId,
    projectId: snapshot.conversation.projectId,
    conversationId: snapshot.conversation.id,
    agentId: snapshot.conversation.id,
    toolName: p.toolName,
    argsPreview: open
      ? source.arguments
      : source.payload.userProjection.argsPreview,
    error:
      !open && source.payload.outcome === "failed"
        ? toolPreviewText(source.payload.userProjection.resultPreview)
        : undefined,
    resultPreview: open
      ? undefined
      : source.payload.userProjection.resultPreview,
    previewOverflow: open
      ? undefined
      : source.payload.userProjection.previewOverflow,
    status,
    phase:
      status === "committed"
        ? "drafted"
        : status === "running" || status === "waiting"
          ? "executing"
          : status,
    risk:
      p.supervision?.effectiveRisk ?? conversationCatalog.toolRisks[p.toolName],
    supervision: p.supervision
      ? {
          decision: p.supervision.decision,
          reason: p.supervision.reason,
          effectiveRisk: p.supervision.effectiveRisk,
          operations: p.supervision.operations,
        }
      : undefined,
    supervising: open && source.state === "supervising" ? true : undefined,
    // An open running call started executing when it last changed state.
    startedAt: open
      ? source.state === "running"
        ? source.updatedAt
        : undefined
      : source.payload.startedAt,
    cwd: snapshot.config.workingDirectory,
    revision: 1,
    attempt: 1,
    interaction,
    providerToolCallId: p.providerCallId ?? undefined,
    contentIndex: p.contentIndex ?? undefined,
    turnId: source.turnId ?? undefined,
    runId,
    liveMessageId: p.assistantEventId ?? undefined,
    createdAt: time,
    updatedAt: time,
    settledAt: open ? undefined : time,
  };
}

function compactionTransient(
  snapshot: ConversationSnapshot,
  events: readonly TransferredConversationEvent[],
): ConversationTransientState | undefined {
  const compaction = compactionOperationNotice(snapshot.compaction, {
    conversationId: snapshot.conversation.id,
    headEventId: snapshot.conversation.headEventId,
    pathEventIds: new Set(events.map((event) => event.id)),
  });
  return compaction ? { compaction } : undefined;
}

/**
 * Durable projection: depends on events and the snapshot fields it reads, never
 * on live streaming state, so `entries` and `toolCalls` keep identity while
 * deltas stream. Reads snapshot fields individually (no spreading/cloning) so
 * the reactive dependencies stay field-level.
 */
export function committedTranscript(input: {
  snapshot: ConversationSnapshot;
  events: readonly TransferredConversationEvent[];
  tree?: readonly EventTreeNode[];
}) {
  const { snapshot, events } = input;
  const visibleEvents = events.filter(
    (event) =>
      !isCacheWarmEvent(event) &&
      !(
        event.type === "system_event" &&
        event.payload.subtype === "notification" &&
        event.payload.producer.startsWith("agent-profile:")
      ) &&
      !(
        event.type === "system_event" &&
        event.payload.subtype === "execution_state" &&
        ["started", "waiting", "completed", "cancelled"].includes(
          event.payload.transition,
        )
      ),
  );
  const runByTurn = new Map<string, string>();
  let executionId: string | undefined;
  for (const event of events) {
    if (
      event.type === "system_event" &&
      event.payload.subtype === "execution_state"
    )
      executionId =
        event.payload.transition === "started"
          ? event.id
          : event.payload.executionId;
    if (event.turnId && executionId) runByTurn.set(event.turnId, executionId);
  }
  const entries = visibleEvents.map((event) => {
    const bashId =
      event.type === "system_event" &&
      event.payload.subtype === "task_result" &&
      event.payload.task.kind === "bash"
        ? event.payload.task.id
        : undefined;
    const command = bashId
      ? snapshot.asyncBash.find((item) => item.id === bashId)?.command
      : undefined;
    const turnRunId = event.turnId
      ? (runByTurn.get(event.turnId) ?? event.turnId)
      : undefined;
    return memoized(entryCache, event, [turnRunId, command], () => {
      const entry = eventEntry(event);
      if (command !== undefined)
        entry.details = {
          ...(entry.details as Record<string, unknown>),
          command,
          commandPreview: command.split("\n")[0],
        };
      if (turnRunId) entry.runId = turnRunId;
      return entry;
    });
  });
  const tools = new Map<string, ToolCallTranscriptRecord>();
  const presentations = promptPresentations(snapshot, events);
  const queuedPrompts: QueuedPromptRecord[] = snapshot.queue
    .filter((q) => q.source === "user")
    .map((q) => ({
      id: q.inputId,
      presentation: presentations.get(q.inputId),
      agentId: snapshot.conversation.id,
      conversationId: snapshot.conversation.id,
      projectId: snapshot.conversation.projectId,
      text: typeof q.content === "string" ? q.content : q.content.text,
      behavior: "follow-up",
      status: "queued",
      createdAt: q.acceptedAt,
      updatedAt: q.acceptedAt,
    }));
  const execution = events.findLast(
    (e) => e.type === "system_event" && e.payload.subtype === "execution_state",
  );
  const started = events.findLast(
    (e) =>
      e.type === "system_event" &&
      e.payload.subtype === "execution_state" &&
      e.payload.transition === "started",
  );
  const runId =
    execution?.type === "system_event" &&
    execution.payload.subtype === "execution_state" &&
    execution.payload.transition !== "started"
      ? execution.payload.executionId
      : started?.id;
  const toolRunFallback = runId ?? snapshot.conversation.id;
  const toolRunId = (turnId: string | undefined) =>
    turnId ? (runByTurn.get(turnId) ?? toolRunFallback) : toolRunFallback;
  for (const e of events)
    if (e.type === "tool_call_response")
      tools.set(
        e.payload.toolCallId,
        toolRecord(snapshot, e, toolRunId(e.turnId ?? undefined)),
      );
  for (const call of snapshot.toolCalls)
    tools.set(
      call.id,
      toolRecord(snapshot, call, toolRunId(call.turnId ?? undefined)),
    );
  const transition =
    execution?.type === "system_event" &&
    execution.payload.subtype === "execution_state"
      ? execution.payload.transition
      : undefined;
  const running =
    snapshot.conversation.status === "running" ||
    snapshot.conversation.status === "waiting";
  const lastRunOutcome: ConversationRunOutcome | undefined =
    !running &&
    started &&
    execution &&
    transition &&
    ["completed", "failed", "cancelled", "interrupted"].includes(transition)
      ? {
          runId: toolRunFallback,
          startedAt: started.createdAt,
          endedAt: execution.createdAt,
          outcome:
            transition === "completed"
              ? "completed"
              : transition === "cancelled"
                ? "stopped"
                : transition === "interrupted"
                  ? "interrupted"
                  : "failed",
        }
      : undefined;
  const sourceTree = withoutCacheWarms(
    input.tree?.length
      ? input.tree
      : events.map((e) => ({
          id: e.id,
          previousEventId: e.previousEventId,
          type: e.type,
          text: eventEntry(e).text,
          toolCalls: 0,
          createdAt: e.createdAt,
        })),
    events,
  );
  // Indexed lookups: History projects every event of long conversations.
  const entriesById = new Map(entries.map((entry) => [entry.id, entry]));
  const childIdsOf = new Map<string, string[]>();
  for (const node of sourceTree) {
    if (!node.previousEventId) continue;
    const siblings = childIdsOf.get(node.previousEventId);
    if (siblings) siblings.push(node.id);
    else childIdsOf.set(node.previousEventId, [node.id]);
  }
  const treeEntry = (n: EventTreeNode) => {
    const entry = entriesById.get(n.id);
    const parentEntryId = n.previousEventId ?? undefined;
    // A hidden cache refresh between the entry and its parent is skipped.
    return entry && entry.parentEntryId !== parentEntryId
      ? { ...entry, parentEntryId }
      : entry;
  };
  const treeNodes: ConversationTreeNode[] = sourceTree.map((n) => ({
    entry: treeEntry(n) ?? {
      id: n.id,
      conversationId: snapshot.conversation.id,
      parentEntryId: n.previousEventId ?? undefined,
      role:
        n.type === "user_message"
          ? "user"
          : n.type === "assistant_message"
            ? "assistant"
            : "system",
      kind: "message",
      text: n.text,
      createdAt: n.createdAt,
    },
    childEntryIds: childIdsOf.get(n.id) ?? [],
  }));
  const approvals: (ApprovalRecord & { toolCall: ToolCallTranscriptRecord })[] =
    [];
  const pendingUserQuestions: UserQuestionRecord[] = [];
  const pendingPlanReviews: PlanReviewRecord[] = [];
  for (const call of snapshot.toolCalls) {
    const i = call.interaction;
    if (!i || i.resolution) continue;
    const base = {
      id: call.id,
      toolCallId: call.id,
      agentId: snapshot.conversation.id,
      conversationId: snapshot.conversation.id,
      projectId: snapshot.conversation.projectId,
      requestedAt: call.updatedAt,
      updatedAt: call.updatedAt,
    };
    if (i.kind === "approval")
      approvals.push({
        ...base,
        risk:
          call.supervision?.effectiveRisk ??
          conversationCatalog.toolRisks[call.toolName],
        reason: i.request.reason,
        status: "pending",
        offeredScopes: [
          "single_call",
          "always_conversation",
          "always_project",
          "always_user",
        ],
        suggestedExceptions: [],
        suggestedRules: i.request.suggestedRules.flatMap((rule) => {
          const parsed = permissionRuleSchema.safeParse(rule);
          return parsed.success ? [parsed.data] : [];
        }),
        toolCall: tools.get(call.id)!,
      });
    if (i.kind === "user_input")
      pendingUserQuestions.push({ ...base, ...i.request, status: "pending" });
    if (i.kind === "plan_review")
      pendingPlanReviews.push({
        ...base,
        slug: call.id,
        targetProfile: i.request.targetProfile,
        planPath: i.request.path,
        title: i.request.title,
        summary: i.request.summary,
        content: i.request.content,
        status: "pending",
      });
  }
  return {
    entries,
    toolCalls: [...tools.values()],
    treeNodes,
    run: {
      running,
      status:
        snapshot.conversation.status === "waiting" ? "waiting" : "running",
      runId,
      startedAt: started?.createdAt ?? snapshot.conversation.updatedAt,
      conversationId: snapshot.conversation.id,
      projectId: snapshot.conversation.projectId,
      updatedAt: snapshot.conversation.updatedAt,
    } as CommittedRunContext,
    lastRunOutcome,
    queuedPrompts,
    approvals,
    pendingUserQuestions,
    pendingPlanReviews,
    sending: running,
    transient: compactionTransient(snapshot, events),
    optimisticMessages: [],
    recoveryIssues: events.flatMap((event) =>
      event.type === "tool_call_response" &&
      event.payload.outcome === "indeterminate"
        ? [
            {
              id: event.id,
              conversationId: event.conversationId,
              code: "outcome_unknown" as const,
              message: toolPreviewText(
                event.payload.userProjection.resultPreview,
              ),
              actions: ["inspect" as const],
              createdAt: event.createdAt,
              proposalId: event.payload.toolCallId,
            },
          ]
        : [],
    ),
  };
}

export interface CommittedRunContext {
  running: boolean;
  status: "running" | "waiting";
  /** Run id derived from committed events; live blocks may supply a fallback. */
  runId: string | undefined;
  startedAt: string;
  conversationId: string;
  projectId: string;
  updatedAt: string;
}

/**
 * Live projection: depends only on live blocks, tool output and the small
 * committed run context, so a streamed delta never touches `committedTranscript`.
 */
export function liveTranscript(input: {
  run: CommittedRunContext;
  queuedPrompts: QueuedPromptRecord[];
  liveBlocks: readonly LiveAssistantBlock[];
  toolOutput: Readonly<Record<string, string>>;
  /** Live view sections of extension tools, by tool call and section. */
  toolStreams?: Readonly<Record<string, Readonly<Record<string, string>>>>;
}): ConversationActiveRunSnapshot | undefined {
  const { run, queuedPrompts, liveBlocks, toolOutput } = input;
  const toolStreams = input.toolStreams ?? {};
  if (!run.running) return undefined;
  const runId = run.runId ?? liveBlocks[0]?.turnId ?? run.conversationId;
  const startedAt = run.startedAt;
  return {
    runId,
    conversationId: run.conversationId,
    agentId: run.conversationId,
    projectId: run.projectId,
    status: run.status,
    startedAt,
    turns: [...new Set(liveBlocks.map((b) => b.turnId))].map(
      (turnId, ordinal) => ({
        turnId,
        ordinal,
        messages: [
          {
            liveMessageId: turnId,
            messageOrdinal: 0,
            startedAt,
            blocks: liveBlocks
              .filter((b) => b.turnId === turnId)
              .flatMap<ConversationLiveContentBlockSnapshot>((b) =>
                b.toolCall
                  ? [
                      {
                        kind: "tool_call_draft" as const,
                        contentBlockId: `${turnId}:${b.contentIndex}`,
                        contentIndex: b.contentIndex,
                        providerToolCallId: b.toolCall.providerCallId,
                        toolName: b.toolCall.name,
                        argsText: b.toolCall.partialArgsText,
                        progressRevision: 0,
                        done: false,
                      },
                    ]
                  : [
                      {
                        kind: b.thinking
                          ? ("thinking" as const)
                          : ("text" as const),
                        contentBlockId: `${turnId}:${b.contentIndex}`,
                        contentIndex: b.contentIndex,
                        text: b.thinking || b.text,
                        done: false,
                      },
                    ],
              ),
          },
        ],
      }),
    ),
    toolOutputsByToolCallId: Object.fromEntries(
      [
        ...new Set([...Object.keys(toolOutput), ...Object.keys(toolStreams)]),
      ].map((id) => {
        const chunks = Object.entries(toolStreams[id] ?? {}).map(
          ([stream, text]) => ({ stream, text, ts: run.updatedAt }),
        );
        return [
          id,
          {
            toolCallId: id,
            // Changes with every streamed chunk, so cached views refresh.
            text: toolOutput[id] ?? chunks.map((chunk) => chunk.text).join(""),
            chunks,
            updatedAt: run.updatedAt,
          },
        ];
      }),
    ),
    queuedPrompts,
  };
}

/** Full projection for consumers that need both parts at once. */
export function conversationTranscript(input: {
  snapshot: ConversationSnapshot;
  events: readonly TransferredConversationEvent[];
  liveBlocks: readonly LiveAssistantBlock[];
  toolOutput: Readonly<Record<string, string>>;
  toolStreams?: Readonly<Record<string, Readonly<Record<string, string>>>>;
  tree?: readonly EventTreeNode[];
}) {
  const committed = committedTranscript(input);
  return {
    ...committed,
    activeRun: liveTranscript({
      run: committed.run,
      queuedPrompts: committed.queuedPrompts,
      liveBlocks: input.liveBlocks,
      toolOutput: input.toolOutput,
      ...(input.toolStreams ? { toolStreams: input.toolStreams } : {}),
    }),
  };
}
