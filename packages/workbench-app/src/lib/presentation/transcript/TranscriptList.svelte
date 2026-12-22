<script lang="ts">
import type { UserInputAnswer } from "@nervekit/contracts/core";
import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { autoHideScrollbar } from "./auto-hide-scrollbar";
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
import type {
  ConversationMenuBuilders,
  ProjectReviewReminder,
} from "../conversations/conversation-view-contracts.js";
import {
  VirtualScroller,
  type VirtualScrollerController,
} from "@nervekit/ui-kit/components/composites/virtual-list";
import type { TimelineItem } from "../state/timeline";
import { scrollEdges } from "@nervekit/ui-kit/components/composites/scroll-region";
import type { MermaidMarkdownBlock } from "@nervekit/ui-kit/renderers/mermaid/mermaid-blocks";
import ConversationSignal from "../conversations/ConversationSignal.svelte";
import TranscriptRow from "./TranscriptRow.svelte";
import RunActivitySlot from "./activity/RunActivitySlot.svelte";
import { activityTail, type PendingWorkItem } from "./activity/run-activity";
import { createRunActivityTracker } from "./activity/run-activity-tracker.svelte";
import type { ConversationRunActivityModel } from "../conversations/conversation-view-contracts.js";
import {
  groupConsecutiveThinking,
  type TranscriptDisplayNode,
} from "./transcript-presentation";
import {
  foldToolActivity,
  liveTranscriptStart,
  LiveTranscriptFolder,
} from "./tool-fold";
import {
  acceptedPromptRow,
  entranceEligible,
  measurementVersionForRow,
  type TimelineRowItem,
  type TranscriptRowItem,
  transcriptRowIndexOfEntry,
  userMessageRowIndexes,
  uniqueRowKey,
} from "./transcript-row-model";
import {
  TranscriptEntryMotionLedger,
  type TranscriptEntranceMotion,
} from "./transcript-entry-motion";
import { ConversationMotionBudget } from "./conversation-motion-budget";
import { provideConversationMotionBudget } from "./conversation-motion-context.svelte";
import { hasTranscriptContent } from "./transcript-content";

type Props = {
  controller?: VirtualScrollerController;
  atEnd?: boolean;
  paddingStart?: number;
  paddingEnd?: number;
  heightCacheKey?: string;
  contentVisibility?: boolean;
  transcriptLabel?: string;
  timelinePrefix: TimelineItem[];
  timelineTail: TimelineItem[];
  streamingText: string;
  sending: boolean;
  runActivity: ConversationRunActivityModel;
  queuedPrompts: QueuedPromptRecord[];
  followBottom?: boolean;
  activeProject?: ProjectRecord;
  activeProjectLabel?: string;
  projectReview?: ProjectReviewReminder;
  approvals?: ApprovalWithToolCall[];
  pendingUserQuestions?: UserQuestionRecord[];
  pendingPlanReviews?: PlanReviewRecord[];
  outcomeUnknownToolCallIds?: ReadonlySet<string>;
  active?: boolean;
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
  /** Starts the agent loop again after a run ended unfinished. */
  onContinueRun?: () => void;
  onCancelCompaction?: () => void;
  onRetryResponse?: () => void;
  onForcePushQueuedPrompts?: (
    prompt: QueuedPromptRecord,
  ) => void | Promise<void>;
  onDiscardQueuedPrompt?: (prompt: QueuedPromptRecord) => void | Promise<void>;
  onMoveQueuedPromptToComposer?: (
    prompt: QueuedPromptRecord,
  ) => void | Promise<void>;
  onOpenPendingWork?: (item: PendingWorkItem) => void;
  transcriptMenu: ConversationMenuBuilders["transcriptMenu"];
};

let {
  controller = $bindable(),
  atEnd = $bindable(true),
  paddingStart = 12,
  paddingEnd = 0,
  heightCacheKey,
  // Transcript rows change height in place as tool results hydrate and wrap.
  // Let the virtualizer observe their real layout continuously: applying
  // content-visibility here can leave a row reporting its stale intrinsic
  // height while its newly rendered body paints over the following row.
  contentVisibility = false,
  transcriptLabel = "Conversation transcript",
  timelinePrefix,
  timelineTail,
  streamingText,
  sending,
  runActivity,
  queuedPrompts,
  followBottom = true,
  activeProject,
  activeProjectLabel,
  projectReview,
  approvals = [],
  pendingUserQuestions = [],
  pendingPlanReviews = [],
  outcomeUnknownToolCallIds = new Set(),
  active = true,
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
  onContinueRun,
  onCancelCompaction,
  onRetryResponse,
  onForcePushQueuedPrompts,
  onDiscardQueuedPrompt,
  onMoveQueuedPromptToComposer,
  onOpenPendingWork,
  transcriptMenu,
}: Props = $props();

const motionBudget = new ConversationMotionBudget();
provideConversationMotionBudget(motionBudget);
const entranceLedger = new TranscriptEntryMotionLedger((count) =>
  motionBudget.allocateBatch(count),
);
let motionScope: string | undefined;

type PrefixRows = {
  revision: number;
  /** Turns before the recent window, folded once per prefix change. */
  rows: TimelineRowItem[];
  seenKeys: Map<string, number>;
  /** The durable live part: from the user message before the recent window. */
  current: TranscriptDisplayNode[];
};

let prefixRevision = 0;
const prefixRows = $derived.by<PrefixRows>(() => {
  const nodes = groupConsecutiveThinking(timelinePrefix);
  const split = liveTranscriptStart(nodes);
  const seenKeys = new Map<string, number>();
  const rows = foldToolActivity(nodes.slice(0, split), 0).map((node) => ({
    kind: "timeline" as const,
    key: uniqueRowKey(node.key, seenKeys),
    node,
  }));
  prefixRevision += 1;
  return {
    revision: prefixRevision,
    rows,
    seenKeys,
    current: nodes.slice(split),
  };
});
const tailDisplayNodes = $derived(groupConsecutiveThinking(timelineTail));

const liveFolder = new LiveTranscriptFolder();
const running = $derived(sending || Boolean(runActivity.activeRun));
/** Bumped when a member is admitted, to fold the live part again. */
let admitted = $state(0);

// The live part changes every streamed frame: the conversation's recent tool
// calls stay full cards while older ones are taken in by the folds.
const liveFold = $derived.by(() => {
  void admitted;
  const current = [...prefixRows.current];
  const live = [...tailDisplayNodes];
  // Thinking can materialize into the durable prefix while the next reasoning
  // block is still live. Preserve the original flat grouping at this seam.
  const lastDurable = current.at(-1);
  const firstLive = live[0];
  if (
    lastDurable?.kind === "thinking_group" &&
    firstLive?.kind === "thinking_group"
  ) {
    current.pop();
    live.shift();
    live.unshift({
      kind: "thinking_group",
      key: lastDurable.key,
      items: [...lastDurable.items, ...firstLive.items],
    });
  }
  return liveFolder.fold(
    [...current, ...live],
    heightCacheKey ?? "",
    running,
    performance.now(),
  );
});
const currentNodes = $derived(liveFold.nodes);

// Members leave the recent window one at a time, each when the folder's
// pacing allows: a card stays readable for a moment, and cards leave about
// as fast as new ones arrive.
const ABSORB_MOTION_MS = 700;
const nextAbsorb = $derived(liveFold.next);
const nextAbsorbAt = $derived(liveFold.nextAt);
/** The member being taken in right now, which its fold animates. */
let absorbing = $state<string>();
$effect(() => {
  const key = nextAbsorb;
  if (!key) return;
  const timer = setTimeout(
    () => {
      liveFolder.admit(key, performance.now());
      absorbing = key;
      admitted += 1;
    },
    Math.max(0, nextAbsorbAt - performance.now()),
  );
  return () => clearTimeout(timer);
});
$effect(() => {
  const key = absorbing;
  if (!key) return;
  const timer = setTimeout(() => {
    if (absorbing === key) absorbing = undefined;
  }, ABSORB_MOTION_MS);
  return () => clearTimeout(timer);
});

/** Open folds and the open members inside them; kept across virtualization. */
const expandedKeys = new SvelteSet<string>();
function setExpanded(key: string, expanded: boolean): void {
  if (expanded) expandedKeys.add(key);
  else expandedKeys.delete(key);
}
const compactionActivity = $derived.by(() => {
  for (const item of [...timelineTail, ...timelinePrefix].reverse()) {
    if (item.kind !== "compaction" || item.notice.state !== "running") continue;
    return item.notice.stopping ? ("stopping" as const) : ("running" as const);
  }
  return undefined;
});
const activityItem = $derived(activityTail(timelinePrefix, timelineTail));
const runActivityTracker = createRunActivityTracker(() => ({
  sending,
  activeRun: runActivity.activeRun,
  lastRunOutcome: runActivity.lastRunOutcome,
  stopping: runActivity.stopping,
  pending: runActivity.pending,
  responseRevision: runActivity.responseRevision,
  compaction: compactionActivity,
  tail: activityItem,
}));
const activityMounted = $derived(runActivityTracker.view.mounted);

let motionProjectionKey: string | undefined;
let projectedEntranceMotions: ReadonlyMap<string, TranscriptEntranceMotion> =
  new SvelteMap();
const rows = $derived.by<TranscriptRowItem[]>(() => {
  const seenKeys = new SvelteMap(prefixRows.seenKeys);
  const stableRows = prefixRows.rows;
  const liveRows: TimelineRowItem[] = currentNodes.map((node) => ({
    kind: "timeline",
    key: uniqueRowKey(node.key, seenKeys),
    node,
  }));
  const timelineRows = [...stableRows, ...liveRows];
  const scope = heightCacheKey ?? "__default-transcript__";
  if (scope !== motionScope) {
    motionScope = scope;
    motionBudget.reset();
  }
  const liveStructure = liveRows
    .map((row) => `${row.key}:${entranceEligible(row.node) ? 1 : 0}`)
    .join("|");
  const nextMotionKey = `${scope}\0${prefixRows.revision}\0${liveStructure}`;
  if (nextMotionKey !== motionProjectionKey) {
    motionProjectionKey = nextMotionKey;
    projectedEntranceMotions = entranceLedger.project(
      scope,
      timelineRows.map((row) => ({
        key: row.key,
        eligible: entranceEligible(row.node),
      })),
    );
  }
  const result: TranscriptRowItem[] = [
    ...stableRows,
    ...liveRows.map((row) => ({
      ...row,
      entranceMotion: projectedEntranceMotions.get(row.key),
    })),
  ];
  for (const prompt of queuedPrompts) result.push(acceptedPromptRow(prompt));
  // Keep activity below accepted prompts, so delivery doesn't move the bubble.
  if (activityMounted) {
    result.push({ kind: "activity", key: "__activity__" });
  }
  return result;
});
/** Row indexes of the user messages, for previous/next message navigation. */
export function messageRowIndexes(): number[] {
  return userMessageRowIndexes(rows);
}

/** Row index of a stored entry's message, when it is in this transcript. */
export function rowIndexOfEntry(entryId: string): number | undefined {
  return transcriptRowIndexOfEntry(rows, entryId);
}

const approvalsByToolCallId = $derived(
  new Map(approvals.map((item) => [item.toolCallId, item])),
);
const questionsByToolCallId = $derived(
  new Map(pendingUserQuestions.map((item) => [item.toolCallId, item])),
);
const reviewsByToolCallId = $derived(
  new Map(pendingPlanReviews.map((item) => [item.toolCallId, item])),
);
const structureVersion = $derived(
  `${prefixRows.revision}\0${currentNodes
    .map((node) => node.key)
    .join("|")}\0${activityMounted ? "activity" : ""}\0${queuedPrompts
    .map((prompt) => prompt.id)
    .join("|")}`,
);

function claimEntrance(key: string, token: string): boolean {
  return entranceLedger.claim(key, token);
}

function getMeasurementVersionForRow(row: TranscriptRowItem): string {
  return measurementVersionForRow(row, {
    approvalsByToolCallId,
    questionsByToolCallId,
    reviewsByToolCallId,
    outcomeUnknownToolCallIds,
    active,
    expandedKeys,
  });
}

const showEmptyRun = $derived(
  !hasTranscriptContent({
    timelineLength: timelinePrefix.length + timelineTail.length,
    streamingText,
    sending,
    queuedPromptCount: queuedPrompts.length,
  }),
);

let canScrollUp = $state(false);
let canScrollDown = $state(false);

function updateScrollShadows(viewport: HTMLElement) {
  const edges = scrollEdges(viewport);
  canScrollUp = edges.top;
  canScrollDown = edges.bottom;
}

$effect(() => {
  const viewport = controller?.getViewportElement();
  if (!viewport) return;
  const update = () => updateScrollShadows(viewport);
  update();
  viewport.addEventListener("scroll", update, { passive: true });
  const observer = new ResizeObserver(update);
  observer.observe(viewport);
  const spacer = viewport.firstElementChild;
  if (spacer instanceof HTMLElement) observer.observe(spacer);
  return () => {
    viewport.removeEventListener("scroll", update);
    observer.disconnect();
  };
});
</script>

{#if showEmptyRun}
  <ConversationSignal
    title="The cursor is yours."
    message="Bring the question. Nerve will bring the map, the tools, and the follow-through."
    projectId={activeProject?.id}
    projectLabel={activeProjectLabel}
    projectPath={activeProject?.dir}
    review={projectReview}
  />
{:else}
  <!-- `isolate` keeps the scroll fades' z-index inside the transcript, so
       overlays that rise over it from the composer (activity island) stay on top. -->
  <!-- The conversation controller owns the direct VirtualScroller viewport.
       Nested tool-output scrollports still use generic tab restoration. Keep
       the viewport a direct child of this ownership boundary. -->
  <!-- The scrollbar shows only while the user scrolls, so streamed output
       growing the transcript does not keep a creeping thumb in view. -->
  <div
    class="transcript-scroll relative isolate h-full min-h-0 overflow-hidden"
    data-center-scroll-restoration="self"
    {@attach autoHideScrollbar}
  >
    <VirtualScroller
      bind:controller
      bind:atEnd
      items={rows}
      getKey={(row) => row.key}
      {structureVersion}
      {heightCacheKey}
      getMeasurementVersion={getMeasurementVersionForRow}
      {contentVisibility}
      estimateSize={() => 120}
      overscan={10}
      anchor="end"
      followOutput={followBottom}
      scrollEndThreshold={32}
      {paddingStart}
      {paddingEnd}
      gap={2}
      viewportTabIndex={0}
      viewportAriaLabel={transcriptLabel}
      viewportClass="@container h-full px-[calc(var(--conversation-content-inset,1.5rem)/2)]"
    >
      {#snippet row({ item, visible })}
        {#if item.kind === "timeline"}
          <TranscriptRow
            node={item.node}
            {visible}
            entranceMotion={item.entranceMotion}
            onClaimEntrance={(token) => claimEntrance(item.key, token)}
            hydrateToolBodies={active}
            {expandedKeys}
            onExpandedChange={setExpanded}
            {absorbing}
            {activeProject}
            {approvalsByToolCallId}
            {questionsByToolCallId}
            {reviewsByToolCallId}
            {outcomeUnknownToolCallIds}
            {planReviewModels}
            {planReviewModelKey}
            {planReviewThinkingLevel}
            {onOpenFile}
            {onOpenTask}
            {onOpenMermaid}
            {onAnswerUserQuestion}
            {onDismissUserQuestion}
            {onGrantApproval}
            {onDenyApproval}
            {onAcceptPlanReview}
            {onAcceptPlanReviewInNewChat}
            {onRejectPlanReview}
            {onCancelCompaction}
            {transcriptMenu}
            queuedPrompt={item.queuedPrompt}
            {onForcePushQueuedPrompts}
            {onDiscardQueuedPrompt}
            {onMoveQueuedPromptToComposer}
          />
        {:else if item.kind === "activity"}
          <RunActivitySlot
            view={runActivityTracker.view}
            onOpenPending={onOpenPendingWork}
            {onRetryResponse}
            retrying={runActivity.retryingResponse}
            onContinue={onContinueRun}
          />
        {/if}
      {/snippet}
    </VirtualScroller>
    <div
      class="pointer-events-none absolute top-0 right-3 left-0 z-2 h-6 bg-linear-to-b from-background to-transparent opacity-0 transition-opacity duration-150"
      class:opacity-100={canScrollUp}
      aria-hidden="true"
    ></div>
    <div
      class="pointer-events-none absolute right-3 bottom-0 left-0 z-2 h-6 bg-linear-to-t from-background to-transparent opacity-0 transition-opacity duration-150"
      class:opacity-100={canScrollDown}
      aria-hidden="true"
    ></div>
  </div>
{/if}

<style>
/* Hidden until the user scrolls (see `autoHideScrollbar`); the lane stays
   reserved, so showing it never shifts the rows. */
.transcript-scroll > :global(.virtual-scroller-viewport) {
  /* Fade from the thumb color at zero alpha: from plain `transparent`
     (transparent black) the in-between frames render as a dark thumb. */
  scrollbar-color: rgb(from var(--border) r g b / 0) transparent;
  transition: scrollbar-color 200ms ease-out;
}

.transcript-scroll:global([data-scrollbar="shown"])
  > :global(.virtual-scroller-viewport) {
  scrollbar-color: var(--border) transparent;
  transition-duration: 80ms;
}
</style>
