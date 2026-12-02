<script lang="ts">
import type { Snippet } from "svelte";
import ArrowLeft from "@lucide/svelte/icons/arrow-left";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import type { ComposerEditorApi } from "../composer/composer-editor-api.js";
import { pathMentionReference } from "../composer/composer-path-references.js";
import ComposerEditor from "../composer/ComposerEditor.svelte";
import ComposerShell from "../composer/ComposerShell.svelte";
import MobileComposerShell from "../composer/MobileComposerShell.svelte";
import { isMobileSurface } from "../shell/mobile/mobile-surface.js";
import ComposerToolbar from "../composer/ComposerToolbar.svelte";
import type {
  ConversationComposerModel,
  ConversationPaneActions,
} from "./conversation-view-contracts.js";

let {
  model,
  actions,
  header: headerContent,
  sendLeading: sendLeadingContent,
}: {
  model: ConversationComposerModel;
  actions: ConversationPaneActions;
  header?: Snippet;
  sendLeading?: Snippet;
} = $props();

const mobile = isMobileSurface();
const blocked = $derived(Boolean(model.disabled || model.compacting));
const editorDisabled = $derived(
  Boolean(model.editorOverlay) || (model.editorDisabled ?? blocked),
);
const submitDisabled = $derived(
  Boolean(model.editorOverlay) || (model.submitDisabled ?? Boolean(blocked)),
);
const controlsDisabled = $derived(
  model.controlsDisabled ?? (blocked || Boolean(model.sending)),
);
const placeholder = $derived(
  model.placeholder ??
    (blocked
      ? "Composer is unavailable right now"
      : model.sending
        ? "Queue a prompt for the next agent turn"
        : "Ask the agent"),
);
const sendTitle = $derived(
  model.sendTitle ??
    (model.sending ? "Queue prompt for the next agent turn" : "Send prompt"),
);

let editorApi = $state<ComposerEditorApi>();

function handleEditorReady(api: ComposerEditorApi): void {
  editorApi = api;
  actions.onEditorReady?.(api);
}

async function attachFiles(files: File[]): Promise<void> {
  const attach = actions.onAttachFile;
  if (!attach || !editorApi) return;
  const settled = await Promise.allSettled(files.map((file) => attach(file)));
  const references = settled.flatMap((result, index) =>
    result.status === "fulfilled"
      ? [
          pathMentionReference(
            result.value,
            files[index]!.type.startsWith("image/") ? "image" : undefined,
          ),
        ]
      : [],
  );
  if (references.length > 0) editorApi.insertReferences(references);
}

const attachHandler = $derived(
  actions.onAttachFile && editorApi
    ? (files: File[]) => void attachFiles(files)
    : undefined,
);

function submit(): void {
  if (!submitDisabled) actions.onSubmit?.();
}
</script>

{#snippet header()}
  {#if headerContent}
    {@render headerContent()}
  {:else if model.hint}
    <p class="flex items-center gap-1 text-ui text-muted-foreground">
      {model.hint}
    </p>
  {/if}
{/snippet}

{#snippet toolbar()}
  <ComposerToolbar
    {controlsDisabled}
    profileDisabled={model.profileDisabled ?? blocked}
    agentProfile={model.agentProfile}
    agentProfiles={model.agentProfiles}
    pendingAgentProfiles={model.pendingAgentProfiles}
    onReviewAgentProfile={actions.onReviewAgentProfile}
    lockedFields={model.lockedFields}
    modelDisabled={model.modelDisabled ??
      (blocked || model.models.length === 0)}
    session={model.session}
    contextActions={model.contextActions}
    onAgentProfileChange={actions.onAgentProfileChange}
    permissionRuleSetId={model.permissionRuleSetId}
    permissionRuleSets={model.permissionRuleSets}
    permissionRuleSetsLoading={model.permissionRuleSetsLoading}
    permissionRuleSetsError={model.permissionRuleSetsError}
    permissionShortcut={model.permissionShortcut}
    permissionShortcutAria={model.permissionShortcutAria}
    profileShortcut={model.profileShortcut}
    profileShortcutAria={model.profileShortcutAria}
    contextUsage={model.contextUsage}
    conversationUsage={model.conversationUsage}
    agentUsage={model.agentUsage}
    agentUsageLoading={model.agentUsageLoading}
    agentUsageError={model.agentUsageError}
    onUsageOpenChange={actions.onUsageOpenChange}
    onUsageRetry={actions.onUsageRetry}
    contextWindow={model.contextWindow ?? 0}
    autoCompactAt={model.autoCompactAt}
    compacting={model.compacting}
    compactDisabled={blocked || !actions.onCompact}
    onCompact={actions.onCompact}
    onOpenRequestPreview={actions.onOpenRequestPreview}
    models={model.models}
    selectedModelKey={model.selectedModelKey}
    thinkingLevel={model.thinkingLevel}
    modelEmptyMessage={model.modelEmptyMessage ??
      "No models available. Configure a provider in this host."}
    onModelSelectionChange={actions.onModelSelectionChange}
    onPermissionRuleSetChange={actions.onPermissionRuleSetChange}
    onRefreshPermissionRuleSets={actions.onRefreshPermissionRuleSets}
    onOpenPermissionSettings={actions.onOpenPermissionSettings}
    onOpenCapabilitySettings={actions.onOpenCapabilitySettings}
    capabilityConfiguration={model.capabilityConfiguration}
    capabilitySkills={model.capabilitySkills}
    capabilityLoading={model.capabilityLoading}
    capabilityDisabled={model.capabilityDisabled ?? controlsDisabled}
    capabilityError={model.capabilityError}
    capabilityScopeKey={model.capabilityScopeKey}
    subagentControlsEnabled={model.subagentControlsEnabled}
    capabilitySubagentProfiles={model.capabilitySubagentProfiles}
    onCapabilityPatch={actions.onCapabilityPatch}
    onResetCapabilities={actions.onResetCapabilities}
    onRefreshCapabilities={actions.onRefreshCapabilities}
    onAttachFiles={mobile ? undefined : attachHandler}
    attachDisabled={editorDisabled}
    onToggleHistory={actions.onToggleHistory}
    historyOpen={model.historyOpen}
    historyShortcut={model.historyShortcut}
  />
{/snippet}

{#snippet editor()}
  <div class="relative">
    <ComposerEditor
      value={model.text}
      disabled={editorDisabled}
      {placeholder}
      slashCompletions={model.slashCompletions}
      completionSource={model.completionSource}
      focusToken={model.focusToken ?? 0}
      enterSends={!mobile}
      onChange={actions.onComposerChange}
      onSubmit={submit}
      onReady={handleEditorReady}
      slashContext={{
        profile: model.agentProfile,
        profiles: model.agentProfiles,
        pendingProfiles: model.pendingAgentProfiles,
        running: Boolean(model.showStop ?? model.sending),
      }}
      onSlashCommand={actions.onSlashCommand}
      onCompletionAction={actions.onCompletionAction}
      onPasteImage={actions.onPasteImage}
      onDropFiles={actions.onDropFiles}
      onReadClipboardText={actions.onReadClipboardText}
      onWriteClipboardText={actions.onWriteClipboardText}
      onClipboardError={actions.onClipboardError}
    />
    {#if model.editorOverlay}
      {@const overlay = model.editorOverlay}
      <div
        class="pointer-events-none absolute inset-0 flex items-center justify-center"
        data-testid="composer-editor-overlay"
      >
        <Button
          type="button"
          class="pointer-events-auto"
          title={overlay.message}
          onclick={overlay.onAction}
        >
          <ArrowLeft />
          {overlay.actionLabel}
        </Button>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet sendLeading()}
  {#if sendLeadingContent}{@render sendLeadingContent()}{/if}
{/snippet}

{#if mobile}
  <MobileComposerShell
    agentProfile={model.agentProfile}
    pendingApproval={model.pendingApproval}
    pendingQuestion={model.pendingQuestion}
    pendingPlan={model.pendingPlan}
    showStop={model.showStop ?? model.sending}
    stopping={model.stopping}
    stopDisabled={!actions.onAbort || model.stopping}
    stopAriaLabel={model.stopAriaLabel}
    stopShortcutAria={model.stopShortcutAria}
    stopTitle={model.stopTitle}
    {submitDisabled}
    sendAriaLabel={model.sendAriaLabel ?? "Send prompt"}
    {sendTitle}
    onAbort={actions.onAbort}
    onSubmit={submit}
    onGoToQuestion={actions.onGoToQuestion}
    {header}
    {toolbar}
    {editor}
    {sendLeading}
    onAttachFiles={attachHandler}
    attachDisabled={editorDisabled}
  />
{:else}
  <ComposerShell
    agentProfile={model.agentProfile}
    pendingApproval={model.pendingApproval}
    pendingQuestion={model.pendingQuestion}
    pendingPlan={model.pendingPlan}
    showStop={model.showStop ?? model.sending}
    stopping={model.stopping}
    stopDisabled={!actions.onAbort || model.stopping}
    stopAriaLabel={model.stopAriaLabel}
    stopShortcutAria={model.stopShortcutAria}
    stopTitle={model.stopTitle}
    {submitDisabled}
    sendAriaLabel={model.sendAriaLabel ?? "Send prompt"}
    {sendTitle}
    onAbort={actions.onAbort}
    onSubmit={submit}
    onGoToQuestion={actions.onGoToQuestion}
    {header}
    {toolbar}
    {editor}
    {sendLeading}
  />
{/if}
