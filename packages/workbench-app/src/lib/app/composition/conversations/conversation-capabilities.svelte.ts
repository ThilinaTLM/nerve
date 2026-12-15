import { blockedReviewTargets } from "$lib/application/configuration-review/blocked-review";
import { openConfigurationReview } from "$lib/application/configuration-review/configuration-review-queue.svelte";
import { createId } from "@nervekit/contracts";
import { requestConversation } from "$lib/application/startup/conversation-connection";
import { conversationDraftStore } from "$lib/application/workspace/conversation-draft-store";
import type { ConversationUiCapabilities } from "$lib/presentation/context.svelte";
import { voiceInputSession } from "$lib/features/conversations/audio/voice-input-session.svelte";
import {
  appendTranscriptText,
  voiceInputTargetKey,
} from "$lib/features/conversations/audio/voice-input-target";
import {
  getShortcutAriaLabel,
  getShortcutLabel,
} from "$lib/application/commands/command-registry";
import { dictationStatus } from "$lib/application/dictation/dictation-status.svelte";
import {
  getToolCallDetails,
  readToolCallResult,
} from "$lib/features/conversations/adapters/core-tool-details.adapter";
import {
  fileMediaUrl,
  getFileContent,
  uploadAttachment,
} from "$lib/features/filesystem/api/filesystem.api";
import { notify } from "$lib/application/notifications/notify.svelte";
import { resolveDroppedFiles } from "./dropped-files";
import { getDesktopBridge } from "$lib/platform/desktop/desktop-bridge.svelte";
import { readClipboardText } from "$lib/platform/clipboard/read-text";
import { writeClipboardText } from "$lib/platform/clipboard/write-text";
import { openSettingsPane } from "$lib/application/settings/settings-actions.svelte";
import { composerReferenceSource } from "./composer-reference-completions";
import { handleComposerCompletionAction } from "./composer-completion-actions";
import { selection } from "$lib/application/workspace/selection.svelte";
import { workspaceState } from "$lib/application/workspace/workspace-state.svelte";
import { openConversation } from "$lib/application/workspace/workspace-actions.svelte";
import { launchSelectors, siblingLaunchRuns } from "$lib/features/launches";
import type { LaunchRunState } from "$lib/presentation/transcript/notice/task-result-notice";

// Promise cache only; mutations do not drive rendered state.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const imageSources = new Map<string, Promise<string | undefined>>();

/** `data:` URL of a project image file, cached per project and path. */
function imageSource(path: string): Promise<string | undefined> {
  const projectId = selection.projectId;
  if (!projectId) return Promise.resolve(undefined);
  const key = `${projectId}\0${path}`;
  let pending = imageSources.get(key);
  if (!pending) {
    pending = getFileContent(projectId, path)
      .then((file) =>
        file.type === "image" && !file.truncated && file.dataBase64
          ? `data:${file.mimeType};base64,${file.dataBase64}`
          : undefined,
      )
      .catch(() => {
        imageSources.delete(key);
        return undefined;
      });
    imageSources.set(key, pending);
  }
  return pending;
}

/** Streaming URL of a video or audio file in the selected project. */
function mediaSource(path: string): string | undefined {
  const projectId = selection.projectId;
  return projectId ? fileMediaUrl(projectId, path) : undefined;
}

/** What a launch run has become since an exit notice named it. */
function launchRun(runId: string): LaunchRunState {
  const launches = launchSelectors.launches;
  const run = launches.find((launch) => launch.id === runId);
  if (!run) return { removed: true };
  const newest = siblingLaunchRuns(launches, runId)[0];
  return newest && newest.startedAt > run.startedAt
    ? { removed: false, newerRunStatus: newest.status }
    : { removed: false };
}

/**
 * Build the workbench capability object consumed by the shared conversation
 * transcript/tool-call components (full tool-call detail fetching + voice
 * input). Kept in web because it wires app-only services.
 */
export function workbenchConversationUiCapabilities(
  subagents?: ConversationUiCapabilities["subagents"],
  messageActions?: ConversationUiCapabilities["messageActions"],
): ConversationUiCapabilities {
  return {
    canCompactPlanBeforeImplementation: false,
    previewAgentProfile: (conversationId, profile) =>
      requestConversation("conversation.previewAgentProfile", {
        conversationId,
        profile,
      }),
    resolveConfigurationBlocked: async (toolCallId, decision) => {
      const result = await requestConversation("interaction.resolve", {
        toolCallId,
        resolutionRequestId: createId("input"),
        resolution: { kind: "configuration_blocked", decision },
      });
      if (result.status !== "resolved")
        throw new Error(
          "Configuration is still blocked. Repair the document and retry.",
        );
    },
    reviewConfigurationBlock: (diagnostics) => {
      const targets = blockedReviewTargets(diagnostics, selection.projectId);
      if (targets.length) openConfigurationReview(targets);
    },
    askUserDrafts: conversationDraftStore(),
    fetchToolCall: (toolCallId) => getToolCallDetails(toolCallId),
    readToolCallResult: (toolCallId, byteOffset, byteLimit) =>
      readToolCallResult(toolCallId, byteOffset, byteLimit),
    subagents,
    openConversation: (conversationId) => {
      void openConversation(conversationId).catch((error) =>
        notify.error(error instanceof Error ? error.message : String(error)),
      );
    },
    launchRun,
    imageSource,
    mediaSource,
    voice: {
      session: voiceInputSession,
      targetKey: voiceInputTargetKey,
      appendTranscriptText,
      setupTitle: () => dictationStatus.setupTitle,
      openSettings: () => void openSettingsPane("dictation"),
      micShortcutLabel: getShortcutLabel("composer.toggleMic"),
      micShortcutAria: getShortcutAriaLabel("composer.toggleMic"),
    },
    messageActions,
    askReply: {
      pasteImage: uploadAttachment,
      dropFiles: (files) => {
        const bridge = getDesktopBridge();
        const project = workspaceState.projects.find(
          (item) => item.id === selection.projectId,
        );
        return resolveDroppedFiles(files, {
          getPathForFile: bridge?.files?.getPathForFile,
          projectDir: project?.directory,
          upload: uploadAttachment,
          notifyError: (title, description) =>
            notify.error(title, { description }),
          notifyInfo: (message) => notify.message(message),
        });
      },
      completionSource: ({ projectId, conversationId }) =>
        composerReferenceSource(projectId, conversationId),
      onCompletionAction: (action) =>
        handleComposerCompletionAction(
          action,
          (page) => void openSettingsPane(page),
        ),
      readClipboardText,
      writeClipboardText,
      onClipboardError: (action) =>
        notify.error(`Could not ${action} using the clipboard`),
    },
  };
}
