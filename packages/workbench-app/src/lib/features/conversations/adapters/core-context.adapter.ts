import type {
  TransferredConversationEvent,
  ConversationSnapshot,
  ConversationSummary,
  Project,
} from "@nervekit/contracts/core";
import type { ModelInfo } from "@nervekit/contracts/models";
import type {
  AgentRecord,
  AgentActivitySnapshot,
  ConversationRecord,
  ProjectRecord,
} from "$lib/presentation/view-models/conversation";
import { summarizeConversationUsage } from "$lib/presentation/usage/conversation-usage";
import { eventEntry } from "./core-transcript.adapter";
import { deriveSubagentTask } from "./subagent-task";

export function projectView(project: Project): ProjectRecord {
  return { ...project, dir: project.directory };
}
export function conversationView(
  snapshot: ConversationSnapshot,
): ConversationRecord {
  const c = snapshot.conversation;
  return {
    ...c,
    agentProfile: snapshot.config.agentProfile ?? "Unknown profile",
    activeAgentId: c.id,
    activeEntryId: c.headEventId ?? undefined,
    pinned: !!c.pinnedAt,
    completedAt: c.completedAt ?? undefined,
    lastUserMessageAt: c.lastUserMessageAt ?? undefined,
    runtimeStatusClearedAt: c.statusClearedAt ?? undefined,
  };
}
export function agentView(
  snapshot: ConversationSnapshot,
  child?: ConversationSummary,
  events: readonly TransferredConversationEvent[] = [],
): AgentRecord {
  const c = child ?? snapshot.conversation;
  const config = snapshot.config;
  return {
    id: c.id,
    conversationId: c.id,
    projectId: c.projectId,
    projectDir: config.workingDirectory,
    parentAgentId: child ? snapshot.conversation.id : undefined,
    lastParentPromptAt: child?.lastParentPromptAt,
    name: child?.title,
    task: child
      ? deriveSubagentTask(child.title, [
          ...events.flatMap((event) =>
            event.type === "tool_call_response" &&
            event.payload.toolName === "subagent_prompt"
              ? [
                  {
                    toolName: event.payload.toolName,
                    arguments: event.payload.arguments,
                  },
                ]
              : [],
          ),
          ...snapshot.toolCalls
            .filter((call) => call.toolName === "subagent_prompt")
            .map((call) => ({
              toolName: call.toolName,
              arguments: call.arguments,
            })),
        ])
      : undefined,
    agentProfile:
      child?.agentProfile ?? config.agentProfile ?? "Unknown profile",
    permissionRuleSetId:
      child?.permissionRuleSetId ?? config.permissionRuleSetId,
    model: child?.model ?? config.model,
    thinkingLevel: child ? undefined : config.reasoningLevel,
    systemPrompt: child ? undefined : (config.systemPrompt ?? undefined),
    createdAt: c.createdAt,
    updatedAt: c.updatedAt,
  };
}
export function conversationContext(
  snapshot: ConversationSnapshot,
  events: readonly TransferredConversationEvent[],
  models: readonly ModelInfo[] = [],
) {
  const boundary = events.findLast(
    (e) => e.type === "assistant_message" || e.type === "compaction",
  );
  const response =
    boundary?.type === "assistant_message" ? boundary.payload : undefined;
  const model = models.find(
    (m) =>
      m.provider === (response?.provider ?? snapshot.config.model?.provider) &&
      m.modelId === (response?.model ?? snapshot.config.model?.modelId),
  );
  const contextWindow = model?.contextWindow ?? 0;
  const tokens = response
    ? response.usage.input +
      response.usage.cacheRead +
      response.usage.cacheWrite
    : null;
  const conversationAgents = [
    agentView(snapshot),
    ...snapshot.children.map((child) => agentView(snapshot, child, events)),
  ];
  const agentActivities: Record<string, AgentActivitySnapshot> = {};
  // Work the lead's turn ended with: busy sub-agents (including ones idle
  // on their own background work) and background commands.
  const pendingAsyncCount =
    snapshot.children.filter(
      (child) =>
        child.status === "running" ||
        child.status === "waiting" ||
        child.pendingWork,
    ).length + snapshot.asyncBash.filter((t) => t.status === "running").length;
  for (const c of [snapshot.conversation, ...snapshot.children]) {
    const lead = c.id === snapshot.conversation.id;
    // The lead's own commands are in pendingAsyncCount; children report theirs.
    const busy = lead
      ? pendingAsyncCount > 0
      : "pendingWork" in c && c.pendingWork;
    const state: AgentActivitySnapshot["state"] =
      c.status === "running"
        ? "running"
        : c.status === "waiting"
          ? "awaiting_user"
          : c.status === "failed"
            ? "error"
            : busy
              ? "awaiting_async"
              : c.status === "interrupted"
                ? "aborted"
                : "idle";
    agentActivities[c.id] = {
      agentId: c.id,
      conversationId: c.id,
      state,
      pendingInteractionCount: lead
        ? snapshot.toolCalls.filter(
            (call) => call.interaction && !call.interaction.resolution,
          ).length
        : 0,
      pendingAsyncCount: lead ? pendingAsyncCount : 0,
      updatedAt: c.updatedAt,
    };
  }
  return {
    activeConversation: conversationView(snapshot),
    conversationAgents,
    agentActivities,
    conversationUsage: summarizeConversationUsage(
      events.map(eventEntry),
      events.flatMap((event) =>
        event.type === "system_event" && event.payload.subtype === "cache_warm"
          ? [{ ...event.payload.usage, cost: event.payload.usage.cost.total }]
          : [],
      ),
    ),
    contextUsage: {
      tokens,
      contextWindow,
      percent:
        tokens !== null && contextWindow
          ? (tokens / contextWindow) * 100
          : null,
    },
    contextWindow,
  };
}
