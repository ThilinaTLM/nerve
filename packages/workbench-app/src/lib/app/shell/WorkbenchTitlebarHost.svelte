<script lang="ts">
import type { UnreadableConversation } from "@nervekit/contracts/activity";
import { workbenchStartupState } from "$lib/application/startup/workbench-startup-state.svelte";
import {
  UpgradeReportDialog,
  UpgradeReportNotice,
  upgradeReportDialog,
  hasUpgradeReports,
  loadUpgradeReports,
} from "$lib/features/storage-upgrade";
import SettingsHealthItem from "$lib/presentation/activity/SettingsHealthItem.svelte";
import ProjectConfigurationHealthItem from "$lib/presentation/activity/ProjectConfigurationHealthItem.svelte";
import ConfigurationAttentionItem from "$lib/presentation/activity/ConfigurationAttentionItem.svelte";
import { askAgentPrompt } from "$lib/application/configuration-attention/configuration-attention";
import { configurationAttention } from "$lib/application/configuration-attention/configuration-attention-state.svelte";
import { attentionRows } from "$lib/app/shell/configuration-attention-rows";
import { projectConfigurationHealth } from "$lib/application/project-configuration/project-configuration-health-state.svelte";
import { settingsHealth } from "$lib/application/settings/settings-health-state.svelte";
import ActivityPopover from "$lib/presentation/activity/ActivityPopover.svelte";
import AttentionIsland from "$lib/presentation/activity/AttentionIsland.svelte";
import { attentionIsland } from "$lib/application/attention-island/attention-island-state.svelte";
import { islandShown } from "$lib/application/attention-island/attention-island";
import { attentionIslandModel as island } from "$lib/app/shell/attention-island-model.svelte";
import { activityInbox } from "$lib/application/activity/activity-state.svelte";
import { unseenResults } from "$lib/application/activity/unseen-results.svelte";
import { attentionMute } from "$lib/application/notifications";
import { deriveNeedsYou } from "$lib/application/activity/needs-you";
import { buildNotifications } from "$lib/presentation/activity/notifications";
import Titlebar from "$lib/app/shell/Titlebar.svelte";
import AlertDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import { getShortcutLabel } from "$lib/application/commands/command-registry";
import { shortProjectLabel } from "$lib/domain/projects/project-tree";
import {
  buildProjectMenu,
  countAgeEligible,
  countCompletedEligible,
  countKeepEligible,
  countProjectConversations,
  PruneConversationsDialog,
  type DeleteTarget,
  type ProjectSwitcherItem,
  type ProjectTreeMenuContext,
  type PruneTarget,
} from "$lib/features/projects";
import {
  closeDesktopWindow,
  desktopRuntime,
  desktopShutdownState,
  minimizeDesktopWindow,
  toggleMaximizeDesktopWindow,
} from "$lib/platform/desktop";
import { releaseSelectors } from "$lib/features/releases";
import { openLogsPane } from "$lib/features/logs";
import { discoverTitlebarBadge, openDiscoverPane } from "$lib/app/discover";
import { guideState } from "$lib/app/discover/guides";
import { settingsSelectors } from "$lib/features/settings";
import {
  openProjectSettingsPane,
  openSettingsPane,
} from "$lib/application/settings";
import {
  deleteProjectAndRefresh,
  newConversationInProject,
  maintenance,
  selectProject,
  workspaceSelectors,
  workspaceState,
} from "$lib/application/workspace";
import {
  newConversationWithPrompt,
  openConversation,
} from "$lib/application/workspace/workspace-actions.svelte";
import {
  sidebarConversations,
  pruneProjectConversationsAndRefresh,
} from "$lib/features/projects";
import { quickProjectItems } from "$lib/features/projects";
import { responsive } from "$lib/app/shell/responsive.svelte";
import { resolveHeaderType } from "$lib/app/shell/header-type";
import {
  canUseSystemPicker,
  openFolderBrowser,
  openFolderPath,
  openFolderWithSystemPicker,
} from "$lib/app/composition/dialogs/open-folder";

const projectItems = $derived(workspaceSelectors.projectSwitcherItems);
const status = $derived(workspaceSelectors.status);
const conversations = $derived(
  sidebarConversations(workspaceSelectors.conversations),
);
const notifications = $derived(
  buildNotifications({
    activities: activityInbox.activities,
    needsYou: deriveNeedsYou({
      conversations: workspaceSelectors.conversations,
      activityById: workspaceSelectors.conversationActivityById,
      projectNameById: Object.fromEntries(
        workspaceSelectors.projects.map((project) => [
          project.id,
          project.name,
        ]),
      ),
    }),
    activeProjectId: workspaceSelectors.activeProject?.id,
    readIds: activityInbox.readIds,
  }),
);
const unseenConversationFailure = $derived(
  notifications.some(
    (item) => item.conversationId && item.kind === "failed" && item.unread,
  ),
);

function dismissNotification(id: string): void {
  const finished = notifications.find(
    (item) =>
      item.id === id && item.conversationId && item.kind === "succeeded",
  );
  if (finished?.conversationId) unseenResults.delete(finished.conversationId);
  else void activityInbox.action("dismiss", id);
}

function clearFinished(): void {
  unseenResults.clear();
  void activityInbox.clear();
}
const projectIssues = $derived(
  Object.values(projectConfigurationHealth.byProject).flat(),
);
// Items waiting for review are one summary row here; the island lists them.
const attentionEntries = $derived(
  configurationAttention.entries.filter((entry) => entry.group !== "review"),
);
// The bell's list opens over the plain bell, from the island or elsewhere.
const showIsland = $derived(
  islandShown(attentionIsland.state, island.counts) && !activityInbox.open,
);
const islandPhase = $derived(
  attentionIsland.state.phase === "later"
    ? "compact"
    : attentionIsland.state.phase,
);
const attentionProjectId = $derived(configurationAttention.projectId);
const attentionRowItems = $derived(
  attentionRows(attentionEntries, {
    projectId: attentionProjectId,
    onOpenTarget: (target) => {
      activityInbox.setOpen(false);
      const options = target.item ? { item: target.item } : {};
      if (target.scope === "project" && attentionProjectId)
        void openProjectSettingsPane(
          attentionProjectId,
          target.pageId,
          options,
        );
      else void openSettingsPane(target.pageId, options);
    },
    // The agent works from the item's diagnostics; the conversation grants nothing.
    onAskAgent: (entry) => {
      activityInbox.setOpen(false);
      if (attentionProjectId)
        void newConversationWithPrompt(
          attentionProjectId,
          "forge",
          askAgentPrompt(entry),
        );
    },
    onOpenFile: (path) => {
      activityInbox.setOpen(false);
      void configurationAttention.openFile(path);
    },
  }),
);
const newConversationShortcut = getShortcutLabel("conversation.new");

let pendingDelete = $state<DeleteTarget | undefined>();
let unreadableDelete = $state<UnreadableConversation[]>();
const unreadableDeleteDescription = $derived.by(() => {
  const entries = unreadableDelete ?? [];
  const subject =
    entries.length === 1
      ? `“${entries[0].title || entries[0].id}”`
      : `${entries.length} unreadable conversations`;
  return `Delete ${subject} and all ${entries.length === 1 ? "its" : "their"} descendants? Stored messages and files will be permanently removed.`;
});
let pendingPrune = $state<PruneTarget | undefined>();
const quickLimit = $derived(
  responsive.isPhone ? 1 : responsive.isCompact ? 2 : 5,
);
const quickProjects = $derived(
  quickProjectItems(
    projectItems,
    workspaceState.selectedProjectKey,
    quickLimit,
  ),
);
const activeCenterTab = $derived(workspaceSelectors.activeCenterTab);
const settingsDraft = $derived(settingsSelectors.settingsDraft);
const headerType = $derived(
  resolveHeaderType(
    settingsDraft?.desktop.headerType ?? "auto",
    desktopRuntime.platform,
  ),
);
const discoverAttention = $derived(discoverTitlebarBadge());
const desktopQuitting = $derived(
  desktopRuntime.quitting || desktopShutdownState.quitRequested,
);
const menuContext = $derived<ProjectTreeMenuContext>({
  homeDir: status?.storage.userHome,
  newConversationShortcut,
  conversationCount: (projectId) =>
    countProjectConversations(conversations, projectId),
  maintenanceActive: maintenance.active,
  onNewConversationInProject: newConversationInProject,
  onOpenProjectSettings: (projectId) => void openProjectSettingsPane(projectId),
  requestPrune: (project) => {
    pendingPrune = {
      id: project.id,
      label: shortProjectLabel(project.dir, status?.storage.userHome),
    };
  },
  requestDelete: (target) => (pendingDelete = target),
});

function projectMenuItems(item: ProjectSwitcherItem) {
  return buildProjectMenu(item.project, menuContext);
}

function confirmDelete() {
  if (pendingDelete?.kind === "project" && !maintenance.active) {
    void deleteProjectAndRefresh(pendingDelete.id);
  }
}

function confirmPrune(
  request: Parameters<typeof pruneProjectConversationsAndRefresh>[1],
) {
  if (pendingPrune && !maintenance.active) {
    void pruneProjectConversationsAndRefresh(pendingPrune.id, request);
  }
}

function openProjectBrowser() {
  openFolderBrowser();
}

let systemPickerAvailable = $state(false);
$effect(() => {
  let current = true;
  void canUseSystemPicker().then((available) => {
    if (current) systemPickerAvailable = available;
  });
  return () => {
    current = false;
  };
});

function useSystemPicker() {
  void openFolderWithSystemPicker(workspaceSelectors.activeProject?.directory);
}

async function handleDesktopClose() {
  const closeToTray = settingsDraft?.desktop.closeToTray ?? false;
  if (!closeToTray) {
    desktopShutdownState.quitRequested = true;
    desktopRuntime.quitting = true;
  }
  try {
    await closeDesktopWindow({ closeToTray });
  } catch (caught) {
    if (!closeToTray) {
      desktopShutdownState.quitRequested = false;
      desktopRuntime.quitting = false;
    }
    workspaceState.error =
      caught instanceof Error ? caught.message : String(caught);
  }
}
/** Every notice action that opens a dialog goes through here: the dialog is hosted below, outside the popover, and the popover closes first. */
function fromPopover(open: () => void): void {
  activityInbox.setOpen(false);
  open();
}
let reportsLoaded = false;
$effect(() => {
  if (
    !reportsLoaded &&
    workbenchStartupState.progressiveActive &&
    workspaceState.connection === "connected"
  ) {
    reportsLoaded = true;
    void loadUpgradeReports();
  }
});
</script>

{#snippet settingsHealthItem()}
  <SettingsHealthItem
    health={settingsHealth.notice.health}
    pending={settingsHealth.notice.pending}
    error={settingsHealth.notice.error}
    onReset={(id) => fromPopover(() => (settingsHealth.resetId = id))}
    onReload={(id) => void settingsHealth.resolve({ id, action: "reload" })}
    onRetry={() => void settingsHealth.refresh()}
  />
{/snippet}

{#snippet attentionItems()}
  <UpgradeReportNotice
    onDetails={() => fromPopover(() => (upgradeReportDialog.open = true))}
  />
  {#if settingsHealth.notice.health.invalid.length || settingsHealth.notice.error}
    {@render settingsHealthItem()}
  {/if}
  {#if attentionRowItems.length || island.counts.trust}
    <ConfigurationAttentionItem
      rows={attentionRowItems}
      review={{
        count: island.counts.trust,
        onOpen: () => {
          activityInbox.setOpen(false);
          attentionIsland.expand();
        },
      }}
    />
  {/if}
  {#if projectIssues.length}
    <ProjectConfigurationHealthItem
      issues={projectIssues}
      projectName={(id) =>
        workspaceSelectors.projects.find((project) => project.id === id)?.name}
      pending={projectConfigurationHealth.pending}
      error={projectConfigurationHealth.error}
      onOpen={(issue) => {
        activityInbox.setOpen(false);
        void projectConfigurationHealth.open(issue);
      }}
      onReload={(issue) => void projectConfigurationHealth.reload(issue)}
      onReset={(issue) =>
        fromPopover(() => projectConfigurationHealth.requestReset(issue))}
    />
  {/if}
{/snippet}

<Titlebar
  projects={quickProjects}
  projectOptions={projectItems}
  activeProjectKey={workspaceState.selectedProjectKey}
  homeDir={status?.storage.userHome}
  desktop={desktopRuntime.isDesktop}
  developmentSlot={desktopRuntime.developmentSlot}
  {headerType}
  maximized={desktopRuntime.windowState.maximized}
  closeToTray={settingsDraft?.desktop.closeToTray ?? false}
  quitting={desktopQuitting}
  settingsActive={activeCenterTab?.kind === "settings"}
  discoverActive={activeCenterTab?.kind === "discover" ||
    guideState.mode !== "closed"}
  discoverBadge={discoverAttention}
  logsActive={activeCenterTab?.kind === "logs"}
  applicationLogsEnabled={status?.capabilities.applicationLogs ?? false}
  currentVersion={status?.version}
  latestRelease={releaseSelectors.latest}
  buildProjectMenuItems={projectMenuItems}
  bind:projectSwitcherOpen={workspaceState.projectSwitcherOpen}
  onOpenProject={openProjectBrowser}
  onOpenProjectPath={(path) => void openFolderPath(path)}
  onUseSystemPicker={systemPickerAvailable ? useSystemPicker : undefined}
  onSelectProject={(projectId) => void selectProject(projectId)}
  onOpenLogs={() => openLogsPane()}
  onOpenDiscover={openDiscoverPane}
  onOpenSettings={() => void openSettingsPane()}
  onMinimize={() => void minimizeDesktopWindow()}
  onToggleMaximize={() => void toggleMaximizeDesktopWindow()}
  onClose={() => void handleDesktopClose()}
>
  {#snippet activity()}
    {#if showIsland}
      <AttentionIsland
        phase={islandPhase}
        arrival={island.arrival}
        trust={island.trustRows}
        conversations={island.conversationRows}
        work={island.workRows}
        finished={island.recentWorkRows}
        onCancelWork={(row) => island.cancelWork(row)}
        onUndoWork={(row) => island.undoWork(row)}
        onDismissWork={(row) => island.dismissWork(row)}
        onExpand={() => attentionIsland.expand()}
        onCollapse={() => attentionIsland.collapse()}
        onLater={() => attentionIsland.later()}
        onReview={(row) => island.review(row.key)}
        onReviewAll={() => island.review()}
        onOpenConversation={(row) => island.openConversation(row)}
        onAllNotifications={() => {
          attentionIsland.dismiss();
          activityInbox.setOpen(true);
        }}
        onHover={(hovered) => attentionIsland.hover(hovered)}
      />
    {:else}
      <ActivityPopover
        items={notifications}
        error={activityInbox.error}
        unseenFailure={activityInbox.unseenFailure || unseenConversationFailure}
        muted={attentionMute.muted}
        attention={settingsHealth.notice.health.invalid.length ||
        settingsHealth.notice.error ||
        projectIssues.length ||
        attentionRowItems.length ||
        island.counts.trust ||
        hasUpgradeReports()
          ? attentionItems
          : undefined}
        open={activityInbox.open}
        onOpenChange={activityInbox.setOpen}
        onOpenItem={(item) => {
          if (item.conversationId) {
            activityInbox.setOpen(false);
            void openConversation(item.conversationId);
          } else if (item.settingsPage) {
            activityInbox.setOpen(false);
            void openSettingsPane(item.settingsPage);
          }
        }}
        onAction={(intent, item) => {
          if (intent === "open") {
            if (item.conversationId) {
              activityInbox.setOpen(false);
              void openConversation(item.conversationId);
            }
          } else if (intent === "settings") {
            if (item.settingsPage) {
              activityInbox.setOpen(false);
              void openSettingsPane(item.settingsPage);
            }
          } else void activityInbox.action(intent, item.id);
        }}
        onDeleteConversations={(entries) =>
          fromPopover(() => (unreadableDelete = entries))}
        onDismiss={dismissNotification}
        onClearFinished={clearFinished}
        onToggleMute={() =>
          attentionMute.muted ? attentionMute.unmute() : attentionMute.mute()}
        onViewed={activityInbox.markRead}
      />
    {/if}
  {/snippet}
</Titlebar>

<UpgradeReportDialog home={status?.storage.home} />

<AlertDialog
  open={pendingDelete?.kind === "project"}
  title="Remove project?"
  description={pendingDelete
    ? `This removes “${pendingDelete.label}” from Nerve and deletes its Nerve conversations. Files on disk are not deleted.`
    : ""}
  confirmLabel="Remove"
  destructive
  onConfirm={confirmDelete}
  onOpenChange={(open) => {
    if (!open) pendingDelete = undefined;
  }}
/>

<PruneConversationsDialog
  open={!!pendingPrune}
  projectLabel={pendingPrune?.label ?? ""}
  totalCount={pendingPrune
    ? countProjectConversations(conversations, pendingPrune.id)
    : 0}
  ageEligible={(days) =>
    pendingPrune ? countAgeEligible(conversations, pendingPrune.id, days) : 0}
  keepEligible={(keep) =>
    pendingPrune ? countKeepEligible(conversations, pendingPrune.id, keep) : 0}
  completedEligible={() =>
    pendingPrune ? countCompletedEligible(conversations, pendingPrune.id) : 0}
  disabled={maintenance.active}
  onConfirm={confirmPrune}
  onOpenChange={(open) => {
    if (!open) pendingPrune = undefined;
  }}
/>

<AlertDialog
  open={!!unreadableDelete?.length}
  title={unreadableDelete?.length === 1
    ? "Delete unreadable conversation?"
    : "Delete unreadable conversations?"}
  description={unreadableDeleteDescription}
  confirmLabel={unreadableDelete?.length === 1
    ? "Delete"
    : `Delete ${unreadableDelete?.length ?? 0}`}
  destructive
  onConfirm={() => {
    if (unreadableDelete?.length)
      void activityInbox.deleteConversations(
        unreadableDelete.map((entry) => entry.id),
      );
  }}
  onOpenChange={(open) => {
    if (!open) unreadableDelete = undefined;
  }}
/>
