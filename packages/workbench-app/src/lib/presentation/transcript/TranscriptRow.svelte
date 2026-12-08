<script lang="ts">
import type { UserInputAnswer } from "@nervekit/contracts/core";
import type {
  AgentRecord,
  ApprovalWithToolCall,
  ModelInfo,
  PlanReviewRecord,
  PlanReviewResolveOptions,
  ProjectRecord,
  QueuedPromptRecord,
  UserQuestionRecord,
} from "../state/tool-types";
import type { ConversationMenuBuilders } from "../conversations/conversation-view-contracts.js";
import ToolCallCard from "../tools/ToolCallCard.svelte";
import ToolResultErrorCard from "../tools/tool-call/ToolResultErrorCard.svelte";
import Markdown from "@nervekit/ui-kit/renderers/markdown/Markdown.svelte";
import type { MermaidMarkdownBlock } from "@nervekit/ui-kit/renderers/mermaid/mermaid-blocks";
import { notifyCopyResult } from "@nervekit/ui-kit/browser/notifications";
import CompactionNoticeCard from "./notice/CompactionNoticeCard.svelte";
import UserPromptRow from "./UserPromptRow.svelte";
import TaskNoticeCard from "./notice/TaskNoticeCard.svelte";
import SystemEventNoticeCard from "./notice/SystemEventNoticeCard.svelte";
import RunStatusNoticeCard from "./notice/RunStatusNoticeCard.svelte";
import ThinkingGroup from "./ThinkingGroup.svelte";
import ToolFoldRow from "./ToolFoldRow.svelte";
import type { TranscriptDisplayNode } from "./transcript-presentation";
import type { TranscriptEntranceMotion } from "./transcript-entry-motion";
import TranscriptContextMenu from "./TranscriptContextMenu.svelte";
import { HeightFollow } from "@nervekit/ui-kit/components/composites/height-follow";
import { getConversationMotionBudget } from "./conversation-motion-context.svelte";
import { getConversationUiCapabilities } from "../context.svelte";
import MessageActions from "./MessageActions.svelte";

type Props = {
  node: TranscriptDisplayNode;
  queuedPrompt?: QueuedPromptRecord;
  onForcePushQueuedPrompts?: (
    prompt: QueuedPromptRecord,
  ) => void | Promise<void>;
  onDiscardQueuedPrompt?: (prompt: QueuedPromptRecord) => void | Promise<void>;
  onMoveQueuedPromptToComposer?: (
    prompt: QueuedPromptRecord,
  ) => void | Promise<void>;
  activeProject?: ProjectRecord;
  approvalsByToolCallId?: ReadonlyMap<string, ApprovalWithToolCall>;
  questionsByToolCallId?: ReadonlyMap<string, UserQuestionRecord>;
  reviewsByToolCallId?: ReadonlyMap<string, PlanReviewRecord>;
  outcomeUnknownToolCallIds?: ReadonlySet<string>;
  hydrateToolBodies?: boolean;
  /** Row is inside the viewport (overscan excluded); off-screen rows never animate height. */
  visible?: boolean;
  entranceMotion?: TranscriptEntranceMotion;
  onClaimEntrance?: (token: string) => boolean;
  planReviewModels?: ModelInfo[];
  planReviewModelKey?: string;
  planReviewThinkingLevel?: AgentRecord["thinkingLevel"];
  onOpenFile?: (path: string, line?: number) => void;
  onOpenTask?: (taskId: string) => void;
  onOpenMermaid?: (block: MermaidMarkdownBlock, sourceKey: string) => void;
  onAnswerUserQuestion?: (
    toolCallId: string,
    answers: Record<string, UserInputAnswer>,
  ) => void | Promise<void>;
  onDismissUserQuestion?: (toolCallId: string) => void;
  onGrantApproval?: (
    toolCallId: string,
    scope?:
      | "single_call"
      | "always_conversation"
      | "always_project"
      | "always_user",
  ) => void | Promise<void>;
  onDenyApproval?: (toolCallId: string) => void;
  onAcceptPlanReview?: (
    toolCallId: string,
    options?: PlanReviewResolveOptions,
  ) => void | Promise<void>;
  onAcceptPlanReviewInNewChat?: (
    toolCallId: string,
    options?: PlanReviewResolveOptions,
  ) => void | Promise<void>;
  onRejectPlanReview?: (toolCallId: string) => void | Promise<void>;
  onCancelCompaction?: () => void;
  /** Open folds and the open members inside them, by key. */
  expandedKeys?: ReadonlySet<string>;
  onExpandedChange?: (key: string, expanded: boolean) => void;
  /** The member a fold is taking in right now, animated as it joins. */
  absorbing?: string;
  transcriptMenu: ConversationMenuBuilders["transcriptMenu"];
};

let {
  node,
  queuedPrompt,
  onForcePushQueuedPrompts,
  onDiscardQueuedPrompt,
  onMoveQueuedPromptToComposer,
  activeProject,
  approvalsByToolCallId = new Map(),
  questionsByToolCallId = new Map(),
  reviewsByToolCallId = new Map(),
  outcomeUnknownToolCallIds = new Set(),
  hydrateToolBodies = true,
  visible = true,
  entranceMotion,
  onClaimEntrance,
  planReviewModels = [],
  planReviewModelKey = "",
  planReviewThinkingLevel = "off",
  onOpenFile,
  onOpenTask,
  onOpenMermaid,
  onAnswerUserQuestion,
  onDismissUserQuestion,
  onGrantApproval,
  onDenyApproval,
  onAcceptPlanReview,
  onAcceptPlanReviewInNewChat,
  onRejectPlanReview,
  onCancelCompaction,
  expandedKeys = new Set(),
  onExpandedChange,
  absorbing,
  transcriptMenu,
}: Props = $props();

const thinkingMenuTarget = $derived.by(() => {
  if (node.kind !== "thinking_group") return undefined;
  const first = node.items[0]?.item;
  if (!first) return undefined;
  return {
    kind: "thinking" as const,
    item: {
      ...first,
      text: node.items.map((member) => member.item.text).join("\n\n"),
    },
  };
});

const noticeMenuTarget = $derived.by(() => {
  switch (node.kind) {
    case "tool_result_error":
      return {
        kind: "tool_result_error" as const,
        toolName: node.toolName,
        error: node.error,
      };
    case "run_status":
      return { kind: "run_status" as const, notice: node.notice };
    case "compaction":
      return { kind: "compaction" as const, notice: node.notice };
    case "task_result":
      return { kind: "task_result" as const, notice: node.notice };
    case "system_event":
      return { kind: "system_event" as const, notice: node.notice };
    default:
      return undefined;
  }
});

const messageState = $derived.by<"running" | "complete" | "static">(() => {
  if (node.kind !== "message") return "static";
  const item = node.item;
  if (item.role === "assistant" && item.live) {
    return item.done ? "complete" : "running";
  }
  return "static";
});

const messageActions = getConversationUiCapabilities().messageActions;
// Finished assistant replies get the Copy / Quote / Read aloud row.
const showMessageActions = $derived(
  Boolean(messageActions) &&
    node.kind === "message" &&
    node.item.role === "assistant" &&
    !(node.item.live && !node.item.done) &&
    Boolean(node.item.text.trim()),
);

// Markdown uses callback identity to retain its lazy Mermaid enhancement. Keep
// this handler stable so unrelated transcript updates do not remount diagrams.
function openMessageMermaid(block: MermaidMarkdownBlock): void {
  if (node.kind !== "message" || node.item.role !== "assistant") return;
  onOpenMermaid?.(block, node.item.liveMessageId ?? node.item.id ?? node.key);
}

// Height motion: the row is the single owner. It follows content growth while
// the row is in flight and for a short window after, so completion milestones
// (result bodies, footer chips) grow in too. Idle rows resize instantly.
const ACTIVE_LINGER_MS = 1000;
const LIVE_TOOL_STATUSES = new Set(["waiting", "committed", "running"]);
const inFlight = $derived.by(() => {
  switch (node.kind) {
    case "tool":
      return (
        Boolean(node.draft) ||
        Boolean(node.liveOutput) ||
        LIVE_TOOL_STATUSES.has(node.toolCall?.status ?? "")
      );
    case "message":
      return Boolean(node.item.live);
    case "thinking_group":
      return node.items.some((member) => member.item.live && !member.item.done);
    default:
      return false;
  }
});
let lingering = $state(false);
let wasInFlight = false;
$effect(() => {
  const current = inFlight;
  const settledNow = wasInFlight && !current;
  wasInFlight = current;
  if (!settledNow) return;
  lingering = true;
  const timer = setTimeout(() => (lingering = false), ACTIVE_LINGER_MS);
  return () => clearTimeout(timer);
});
const motionBudget = getConversationMotionBudget();
const readMotionProfile = () => motionBudget?.currentProfile() ?? "standard";

let entering = $state(false);
let activeEntrance = $state<TranscriptEntranceMotion>();
let claimedEntranceToken: string | undefined;
$effect(() => {
  const motion = entranceMotion;
  if (!motion || motion.token === claimedEntranceToken) return;
  claimedEntranceToken = motion.token;
  if (onClaimEntrance?.(motion.token)) {
    activeEntrance = motion;
    entering = true;
  }
});
</script>

<div
  class="transcript-row-content"
  class:transcript-enter-standard={entering &&
    activeEntrance?.profile === "standard"}
  class:transcript-enter-compact={entering &&
    activeEntrance?.profile === "compact"}
  class:transcript-enter-minimal={entering &&
    activeEntrance?.profile === "minimal"}
  style:--transcript-enter-delay={activeEntrance
    ? `${activeEntrance.delayMs}ms`
    : undefined}
  onanimationend={(event) => {
    if (event.target !== event.currentTarget) return;
    entering = false;
    activeEntrance = undefined;
  }}
>
  <HeightFollow
    active={inFlight || lingering}
    {visible}
    profile={readMotionProfile}
  >
    {#if node.kind === "tool"}
      <div
        class="relative min-w-0 px-[calc(var(--conversation-content-inset,1.5rem)/2)]"
      >
        <!-- Keep one stable trigger across the whole tool lifecycle; it is inert
         (not removed) while only a draft exists, so the handoff to the real
         tool menu causes no layout shift. -->
        <TranscriptContextMenu
          target={node.toolCall
            ? {
                kind: "tool",
                anchorEntryId: node.anchorEntryId,
                toolCall: node.toolCall,
              }
            : {
                kind: "tool_result_error",
                toolName: node.draft?.block.toolName ?? "tool",
                error: "",
              }}
          menu={transcriptMenu}
          disabled={!node.toolCall}
          triggerClass="block min-w-0 select-text"
        >
          <ToolCallCard
            draft={node.draft}
            toolCall={node.toolCall}
            liveOutput={node.liveOutput}
            cwd={activeProject?.dir}
            pendingApproval={node.toolCall &&
            approvalsByToolCallId.get(node.toolCall.id)?.status === "pending"
              ? approvalsByToolCallId.get(node.toolCall.id)
              : undefined}
            pendingUserQuestion={node.toolCall
              ? questionsByToolCallId.get(node.toolCall.id)
              : undefined}
            hydrateBody={hydrateToolBodies}
            outcomeUnknown={node.toolCall
              ? outcomeUnknownToolCallIds.has(node.toolCall.id)
              : false}
            pendingPlanReview={node.toolCall
              ? reviewsByToolCallId.get(node.toolCall.id)
              : undefined}
            {onOpenFile}
            {onOpenTask}
            {planReviewModels}
            {planReviewModelKey}
            {planReviewThinkingLevel}
            {onAnswerUserQuestion}
            {onDismissUserQuestion}
            {onGrantApproval}
            {onDenyApproval}
            {onAcceptPlanReview}
            {onAcceptPlanReviewInNewChat}
            {onRejectPlanReview}
          />
        </TranscriptContextMenu>
      </div>
    {:else if node.kind === "tool_fold"}
      <div
        class="relative min-w-0 px-[calc(var(--conversation-content-inset,1.5rem)/2)]"
      >
        <ToolFoldRow
          {node}
          open={expandedKeys.has(node.key)}
          onOpenChange={(open) => onExpandedChange?.(node.key, open)}
          isItemOpen={(key) => expandedKeys.has(key)}
          onItemOpenChange={(key, open) => onExpandedChange?.(key, open)}
          {absorbing}
          cwd={activeProject?.dir}
          {onOpenFile}
          {onOpenTask}
        />
      </div>
    {:else if noticeMenuTarget}
      <TranscriptContextMenu
        target={noticeMenuTarget}
        menu={transcriptMenu}
        triggerClass="block select-text"
      >
        <div
          class="relative min-w-0 px-[calc(var(--conversation-content-inset,1.5rem)/2)]"
        >
          {#if node.kind === "tool_result_error"}
            <ToolResultErrorCard toolName={node.toolName} error={node.error} />
          {:else if node.kind === "run_status"}
            <RunStatusNoticeCard notice={node.notice} />
          {:else if node.kind === "compaction"}
            <CompactionNoticeCard notice={node.notice} {onCancelCompaction} />
          {:else if node.kind === "task_result"}
            <TaskNoticeCard notice={node.notice} {onOpenTask} />
          {:else if node.kind === "system_event"}
            <SystemEventNoticeCard notice={node.notice} {onOpenFile} />
          {/if}
        </div>
      </TranscriptContextMenu>
    {:else if node.kind === "thinking_group" && thinkingMenuTarget}
      <TranscriptContextMenu
        target={thinkingMenuTarget}
        menu={transcriptMenu}
        triggerClass="select-text"
      >
        <article
          class="transcript-entry assistant thinking-entry"
          data-state="static"
        >
          <div class="message-body">
            <ThinkingGroup items={node.items.map((member) => member.item)} />
          </div>
        </article>
      </TranscriptContextMenu>
    {:else if node.kind === "message" && node.item.role === "user"}
      <UserPromptRow
        item={node.item}
        prompt={queuedPrompt}
        onForcePush={onForcePushQueuedPrompts}
        onDiscard={onDiscardQueuedPrompt}
        onMoveToComposer={onMoveQueuedPromptToComposer}
        {transcriptMenu}
      />
    {:else if node.kind === "message"}
      <TranscriptContextMenu
        target={{ kind: "message", item: node.item }}
        menu={transcriptMenu}
        triggerClass={`select-text ${node.item.role === "user" ? "block" : ""}`}
      >
        <article
          class={`transcript-entry ${node.item.role} ${node.item.live ? "streaming" : ""}`}
          data-state={messageState}
          data-actions={showMessageActions ? "" : undefined}
        >
          <div class="message-body">
            {#if node.item.text}
              <!-- Only finished messages are highlighted; a stable id keeps the attachment from rebuilding per streamed token. -->
              {@const readingId =
                node.item.live && !node.item.done ? undefined : node.item.id}
              <div
                class="message-content"
                data-quotable={node.item.role === "assistant" ? "" : undefined}
                {@attach messageActions?.highlightReading?.(readingId)}
              >
                <Markdown
                  text={node.item.text}
                  trimCodeBlocks={node.item.role !== "assistant"}
                  streaming={Boolean(node.item.live && !node.item.done)}
                  reveal={node.item.role === "assistant"}
                  caret={Boolean(node.item.live && !node.item.done)}
                  linkBasePath={activeProject?.dir}
                  {onOpenFile}
                  onOpenMermaid={node.item.role === "assistant" && onOpenMermaid
                    ? openMessageMermaid
                    : undefined}
                  onCopy={notifyCopyResult}
                />
              </div>
            {/if}
            {#if node.item.stopReason === "error" && node.item.errorMessage?.trim()}
              <pre
                class="mt-2 whitespace-pre-wrap break-words rounded-md border border-destructive-strong bg-destructive-subtle p-3 font-mono text-ui text-destructive">{node.item.errorMessage.trim()}</pre>
            {/if}
          </div>
          {#if showMessageActions && messageActions}
            <MessageActions item={node.item} actions={messageActions} />
          {/if}
        </article>
      </TranscriptContextMenu>
    {/if}
  </HeightFollow>
</div>

<style>
.transcript-row-content {
  min-width: 0;
}

.transcript-entry {
  position: relative;
  width: 100%;
  min-width: 0;
  max-width: 100%;
  padding: 0.75rem;
  border-bottom: 0;
}

/* The action row brings its own button padding below the text. */
.transcript-entry[data-actions] {
  padding-bottom: 0.25rem;
}

.message-body {
  position: relative;
  min-width: 0;
  overflow: hidden;
}

.message-content {
  min-width: 0;
  color: var(--foreground);
  font-size: var(--text-body);
}
</style>
