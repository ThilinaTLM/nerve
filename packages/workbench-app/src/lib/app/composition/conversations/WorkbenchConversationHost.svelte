<script lang="ts">
import { tick, untrack } from "svelte";
import { DEFAULT_AGENT_PROFILE } from "@nervekit/contracts/agent-profiles";
import { writeClipboardText } from "$lib/platform/clipboard/write-text";
import { notify } from "$lib/application/notifications/notify.svelte";
import type { WorkbenchConversationAdapterProps } from "$lib/features/conversations/views/workbench-conversation-adapter-props";
import {
  activeRunStreamingText,
  buildActiveRunTimeline,
  CommittedTimelineProjection,
  selectVisibleCommitted,
} from "$lib/presentation/state";
import { ConversationPane } from "$lib/presentation/conversations";
import { outcomeUnknownToolCallIds } from "$lib/presentation/tools/views/tool-activity-state";
import { setConversationUiCapabilities } from "$lib/presentation/context.svelte";
import WorkbenchComposerAdapter from "./WorkbenchComposerAdapter.svelte";
import { workbenchConversationUiCapabilities } from "./conversation-capabilities.svelte";
import ConversationWelcome from "$lib/features/conversations/views/ConversationWelcome.svelte";
import { responsive } from "$lib/app/shell/responsive.svelte";
import { configurationAttention } from "$lib/application/configuration-attention/configuration-attention-state.svelte";
import {
  projectReviewEntries,
  reviewReminder,
} from "$lib/application/configuration-attention/configuration-attention";
import { openProjectSettingsPane } from "$lib/application/settings";
import ReviewMarker from "$lib/presentation/activity/ReviewMarker.svelte";
import { attentionIsland } from "$lib/application/attention-island/attention-island-state.svelte";
import { markerShown } from "$lib/application/attention-island/attention-island";
import { attentionIslandModel } from "$lib/app/shell/attention-island-model.svelte";
import { openInlineMermaidPane } from "$lib/features/filesystem";
import type { MermaidMarkdownBlock } from "@nervekit/ui-kit/renderers/mermaid/mermaid-blocks";

import {
  transcriptMenu,
  type ReadAloudMenuHandlers,
} from "$lib/features/conversations/views/conversation-menus";
import { settingsSelectors } from "$lib/features/settings";
import {
  openReadAloudSettings,
  readAloudHighlight,
  speechPlayer,
  speechRequestFor,
} from "$lib/features/voice";
import {
  messageActionsModel,
  quoteMarkdown,
  readAloudOffered,
  type MessageReadingState,
} from "$lib/features/conversations/views/conversation-menu-model";
import { focusComposer, toggleComposerMic } from "$lib/features/conversations";
import {
  voiceInputSession,
  type VoiceInputTarget,
} from "$lib/features/conversations/audio/voice-input-session.svelte";
import type {
  TranscriptMenuTarget,
  TranscriptSelection,
} from "$lib/presentation/conversations";
import { createConversationRenderProjection } from "$lib/features/conversations/state/conversation-render-projection.svelte";

import type { ComposerView } from "$lib/application/composer/composer-view.svelte";

let {
  composerView,
  activity,
  pendingWork = [],
  onOpenPendingWork,
  subagents,
  editorOverlay,
  session,
  contextActions,
  activeProject,
  activeConversation,
  activePendingConversation,
  pendingConversationActive = false,
  conversationLoading = false,
  approvals = [],
  pendingUserQuestions = [],
  pendingPlanReviews = [],
  active = true,
  entries = [],
  optimisticMessages = [],
  toolCalls = [],
  treeNodes = [],
  activeRun,
  lastRunOutcome,
  transient,
  queuedPrompts = [],
  recoveryIssues = [],
  sending = false,
  stoppable = false,
  stopping: stoppingRequested = false,
  responseRevision = 0,
  retryingResponse = false,
  composerText = "",
  models = [],
  selectedModelKey = "",
  planReviewModels = [],
  planReviewModelKey = "",
  planReviewThinkingLevel = "off",
  contextUsage,
  conversationUsage,
  agentUsage,
  agentUsageLoading,
  agentUsageError,
  contextWindow = 0,
  autoCompactAt,
  composerFocusToken = 0,
  composerEscapeToken = 0,
  micShortcutToken = 0,
  thinkingLevel = "off",
  agentProfile = DEFAULT_AGENT_PROFILE,
  agentProfiles = [],
  defaultAgentProfile,
  lockedFields,
  profileDisabled = false,
  permissionRuleSetId = "autonomous",
  permissionRuleSets = [],
  permissionRuleSetsLoading = false,
  permissionRuleSetsError,
  slashCompletions = [],
  completionSource,
  composerSuggestions = [],
  onSendSuggestion,
  onDraftSuggestion,
  onComposerChange,
  onSubmit,
  onAnswerUserQuestion,
  onDismissUserQuestion,
  onAbort,
  onCompact,
  onUsageOpenChange,
  onUsageRetry,
  onOpenRequestPreview,
  onNewConversationInProject,
  onOpenFile,
  onOpenTask,
  onModelSelectionChange,
  onAgentProfileChange,
  onPermissionRuleSetChange,
  onRefreshPermissionRuleSets,
  onOpenPermissionSettings,
  onOpenCapabilitySettings,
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
  onNavigateToEntry,
  onEditEntry,
  onForkFromEntry,
  onOpenHistory,
  rewindLocked = false,
  transcriptView = "conversation",
  onToggleHistory,
  messageStep,
  history,
}: WorkbenchConversationAdapterProps & {
  composerView?: ComposerView;
} = $props();

setConversationUiCapabilities(
  workbenchConversationUiCapabilities(
    {
      list: () => subagents?.list() ?? [],
      open: (id) => subagents?.open(id),
    },
    {
      ...messageActionsModel({
        copyText: copyMessage,
        quoteInComposer,
        readAloud: readAloudHandlers,
      }),
      highlightReading: readAloudHighlight,
    },
  ),
);

const conversationOpen = $derived(
  Boolean(activeConversation || pendingConversationActive),
);
const activeProjectLabel = $derived(activeProject?.name);
// The project's undecided items, as one line of the welcome; the phone has no settings pages.
const welcomeReview = $derived.by(() => {
  const projectId = activeProject?.id;
  if (!projectId || responsive.isPhone) return undefined;
  const waiting = projectReviewEntries(
    configurationAttention.entriesFor(projectId),
  );
  const first = waiting[0]?.target;
  if (!first) return undefined;
  return {
    text: reviewReminder(waiting.length),
    onOpen: () =>
      void openProjectSettingsPane(
        projectId,
        first.pageId,
        first.item ? { item: first.item } : {},
      ),
  };
});
const scrollConversationId = $derived(
  activeConversation?.id ??
    (pendingConversationActive
      ? (activePendingConversation?.id ?? "pending")
      : undefined),
);

function transcriptRenderInputs() {
  return {
    entries,
    optimisticMessages,
    toolCalls,
    activeRun,
    // Projected with `sending`, so a run's start and its outcome change in the
    // same frame and the activity row never sees neither.
    lastRunOutcome,
    transient,
    queuedPrompts,
    sending,
    approvals,
    pendingUserQuestions,
    pendingPlanReviews,
  };
}

// Protocol reducers and composer state remain immediate. Only the visual
// transcript projection is coalesced, so a burst produces one child render per
// frame without delaying event cursors, approvals, or harness execution.
const renderProjection = createConversationRenderProjection({
  initialScope: untrack(() => scrollConversationId),
  initialActive: untrack(() => active),
  initialValue: untrack(transcriptRenderInputs),
});
$effect(() => {
  renderProjection.update(
    scrollConversationId,
    active,
    transcriptRenderInputs(),
  );
});
$effect(() => () => renderProjection.destroy());
const rendered = $derived(renderProjection.current);

// Keep the durable projection outside the reactive derivation. `rendered` is
// replaced for each visual commit, while these source arrays retain identity
// during pure live streaming.
const committedProjection = new CommittedTimelineProjection();
const committed = $derived.by(() =>
  committedProjection.project({
    entries: rendered.entries,
    optimisticMessages: rendered.optimisticMessages,
    toolCalls: rendered.toolCalls,
  }),
);
const liveItems = $derived.by(() =>
  buildActiveRunTimeline(
    rendered.activeRun,
    rendered.transient,
    committed.context,
  ),
);
const visibleCommitted = $derived(
  selectVisibleCommitted(
    committed.items,
    rendered.activeRun,
    rendered.transient,
    committed.context,
  ),
);
const timeline = $derived({ prefix: visibleCommitted, tail: liveItems });
const compacting = $derived(transient?.compaction?.state === "running");
const outcomeUnknownIds = $derived(outcomeUnknownToolCallIds(recoveryIssues));
const stopping = $derived(
  stoppingRequested || activeRun?.status === "aborting",
);
const streamingText = $derived(activeRunStreamingText(rendered.activeRun));
const treeEntriesById = $derived(
  new Map(treeNodes.map((node) => [node.entry.id, node.entry])),
);

async function copyText(text: string) {
  await copyMessage(text);
}

async function copyMessage(text: string): Promise<boolean> {
  try {
    await writeClipboardText(text);
    return true;
  } catch {
    notify.error("Could not copy to clipboard");
    return false;
  }
}

function quoteInComposer(text: string) {
  const quoted = quoteMarkdown(text);
  if (!quoted) return;
  const existing = composerText.trimEnd();
  const prefix = existing ? `${existing}\n\n` : "";
  onComposerChange?.(`${prefix}${quoted}\n\n`);
  focusComposer();
}

async function quoteAndDictate(text: string) {
  quoteInComposer(text);
  // Let the editor apply the quote (caret moves after it) before dictation
  // places its chip at the caret.
  await tick();
  const target: VoiceInputTarget | undefined = activeConversation
    ? { kind: "conversation", id: activeConversation.id }
    : activePendingConversation
      ? { kind: "pending-conversation", id: activePendingConversation.id }
      : undefined;
  if (!target || !active) return;
  const listening =
    voiceInputSession.isTargetActive(target) &&
    (voiceInputSession.recording || voiceInputSession.transcribing);
  if (!listening) toggleComposerMic();
}

const selectionActions = $derived({
  quote: quoteInComposer,
  quoteAndDictate: voiceInputSession.isSupported()
    ? quoteAndDictate
    : undefined,
});

function openAssistantMermaid(
  block: MermaidMarkdownBlock,
  messageKey: string,
): void {
  if (!activeProject) return;
  const conversationKey =
    activeConversation?.id ?? activePendingConversation?.id ?? "pending";
  void openInlineMermaidPane({
    projectId: activeProject.id,
    sourceKey: `${conversationKey}:${messageKey}`,
    name: "Assistant diagram",
    block,
  });
}

// A reading belongs to its conversation: switching away or closing it stops it.
$effect(() => {
  const conversationId = scrollConversationId;
  if (!active) return;
  return () => speechPlayer.stopConversation(conversationId);
});

function messageReadingState(messageId: string): MessageReadingState {
  if (speechPlayer.isPlaying(messageId)) {
    return {
      status: speechPlayer.status === "playing" ? "reading" : "preparing",
    };
  }
  const error = speechPlayer.errorFor(messageId);
  return error ? { status: "failed", error } : { status: "idle" };
}

/** Read aloud actions; until it is on (Settings › App › Read aloud) they open its settings. */
function readAloudHandlers(): ReadAloudMenuHandlers | undefined {
  const speech = settingsSelectors.settingsDraft?.speech;
  const ready = Boolean(speech?.enabled && speech.engine);
  if (!readAloudOffered(ready, responsive.isPhone)) return undefined;
  return {
    ready,
    stateOf: messageReadingState,
    // Runs inside the menu click, so the player can unlock audio.
    read: (content, messageId) =>
      speechPlayer.play({
        ...speechRequestFor(content, speech?.highlight !== false),
        messageId,
        conversationId: scrollConversationId,
      }),
    stop: () => speechPlayer.stop(),
    openSettings: () => {
      speechPlayer.dismissError();
      openReadAloudSettings();
    },
  };
}

function menuForTranscript(
  target: TranscriptMenuTarget,
  selection?: TranscriptSelection,
) {
  return transcriptMenu(target, selection, {
    readAloud: readAloudHandlers(),
    treeEntriesById,
    copyText,
    quoteInComposer,
    onNavigateToEntry,
    onEditEntry,
    onForkFromEntry,
    onOpenHistory,
    rewindLocked: rewindLocked || compacting || rendered.sending,
  });
}
</script>

{#snippet reviewMarker()}
  <!-- Trust items only; conversations waiting stay in the bell island. The
       phone has no island, so the marker opens the review queue there. -->
  <ReviewMarker
    count={attentionIslandModel.counts.trust}
    pulse={attentionIsland.state.trustArrivals}
    pulsing={attentionIsland.state.phase === "arrival" &&
      attentionIsland.state.arrival?.level === "trust"}
    openLabel={responsive.isPhone ? "review them" : "show the list"}
    onOpen={() =>
      responsive.isPhone
        ? attentionIslandModel.review()
        : attentionIsland.expand()}
    onLater={() => attentionIsland.later()}
  />
{/snippet}

<ConversationPane
  model={{
    conversationId: scrollConversationId,
    open: conversationOpen,
    active,
    timeline,
    streamingText,
    sending: rendered.sending,
    runActivity: {
      activeRun: rendered.activeRun,
      lastRunOutcome: rendered.lastRunOutcome,
      stopping,
      pending: pendingWork,
      responseRevision,
      retryingResponse,
    },
    queuedPrompts: rendered.queuedPrompts,
    approvals: rendered.approvals,
    projectReview: welcomeReview,
    pendingUserQuestions: rendered.pendingUserQuestions,
    pendingPlanReviews: rendered.pendingPlanReviews,
    outcomeUnknownToolCallIds: outcomeUnknownIds,
    activeProject,
    activeProjectLabel,
    planReviewModels,
    planReviewModelKey,
    planReviewThinkingLevel,
    banner: recoveryIssues.length
      ? {
          tone: "warning",
          title: "Recovery needs review",
          message: `${recoveryIssues.length} external operation outcome${recoveryIssues.length === 1 ? " is" : "s are"} unknown. Nerve did not repeat the operation. Inspect the transcript${recoveryIssues.some((issue) => issue.actions.includes("authorize_retry")) ? ", then cancel or explicitly authorize another attempt" : " before taking any further action"}.`,
        }
      : undefined,
    emptyTitle: "Open a conversation or start a new one.",
    transcriptView,
    messageStep,
    composer: {
      text: composerText,
      disabled: !active,
      sending,
      stopping,
      compacting,
      models,
      selectedModelKey,
      thinkingLevel,
      agentProfile,
      agentProfiles,
      lockedFields,
      profileDisabled,
      permissionRuleSetId,
      permissionRuleSets,
      permissionRuleSetsLoading,
      permissionRuleSetsError,
      contextUsage,
      conversationUsage,
      agentUsage,
      agentUsageLoading,
      agentUsageError,
      contextWindow,
      autoCompactAt,
      capabilities: {
        voice: true,
        imagePaste: true,
        fileDrop: true,
        completions: true,
        suggestions: true,
        shortcuts: true,
        queueing: true,
      },
    },
  }}
  actions={{
    onOpenFile,
    onOpenTask,
    onOpenMermaid: openAssistantMermaid,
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
    onToggleHistory,
  }}
  menus={{ transcriptMenu: menuForTranscript, selectionActions }}
  {activity}
  {history}
  marker={markerShown(attentionIsland.state, attentionIslandModel.counts.trust)
    ? reviewMarker
    : undefined}
>
  {#snippet composer(activityContent)}
    <WorkbenchComposerAdapter
      {composerView}
      activity={activityContent}
      text={composerText}
      {editorOverlay}
      {session}
      {contextActions}
      {activeProject}
      {activeConversation}
      {activePendingConversation}
      {pendingConversationActive}
      {approvals}
      {pendingUserQuestions}
      {pendingPlanReviews}
      interactive={active}
      {sending}
      {stopping}
      {stoppable}
      {compacting}
      {models}
      {selectedModelKey}
      {contextUsage}
      {conversationUsage}
      {agentUsage}
      {agentUsageLoading}
      {agentUsageError}
      {contextWindow}
      {autoCompactAt}
      focusToken={composerFocusToken}
      {composerEscapeToken}
      {micShortcutToken}
      {thinkingLevel}
      {agentProfile}
      {agentProfiles}
      {lockedFields}
      {profileDisabled}
      {permissionRuleSetId}
      {permissionRuleSets}
      {permissionRuleSetsLoading}
      {permissionRuleSetsError}
      {slashCompletions}
      {completionSource}
      {composerSuggestions}
      {onSendSuggestion}
      {onDraftSuggestion}
      onChange={onComposerChange}
      {onSubmit}
      {onAbort}
      onCompact={activeConversation ? onCompact : undefined}
      {onUsageOpenChange}
      {onUsageRetry}
      {onOpenRequestPreview}
      {onModelSelectionChange}
      {onAgentProfileChange}
      {onPermissionRuleSetChange}
      {onRefreshPermissionRuleSets}
      {onOpenPermissionSettings}
      {onOpenCapabilitySettings}
      {onToggleHistory}
      historyOpen={transcriptView === "history"}
    />
  {/snippet}

  {#snippet emptyExtension()}
    {#if !conversationLoading}<ConversationWelcome
        projectSelected={Boolean(activeProject && onNewConversationInProject)}
        projectId={activeProject?.id}
        projectLabel={activeProjectLabel}
        projectPath={activeProject?.dir}
        availableProfiles={agentProfiles.map((profile) => profile.name)}
        defaultProfile={defaultAgentProfile}
        review={welcomeReview}
        onNewChat={(initialProfile) => {
          if (activeProject) {
            onNewConversationInProject?.(activeProject.dir, initialProfile);
          }
        }}
      />{/if}
  {/snippet}
</ConversationPane>
