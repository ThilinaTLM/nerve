<script lang="ts">
import { activityInbox } from "$lib/application/activity/activity-state.svelte";
import { WorkbenchShell } from "$lib/presentation/shell";
import MobileWorkbenchHost from "$lib/app/shell/mobile/MobileWorkbenchHost.svelte";
import DesktopShutdownOverlay from "$lib/app/shell/DesktopShutdownOverlay.svelte";
import SettingsHealthWatcher from "$lib/app/shell/SettingsHealthWatcher.svelte";
import ProjectConfigurationHealthWatcher from "$lib/app/shell/ProjectConfigurationHealthWatcher.svelte";
import OpenLinkHost from "$lib/app/shell/OpenLinkHost.svelte";
import ConfigurationAttentionWatcher from "$lib/app/shell/ConfigurationAttentionWatcher.svelte";
import WorkbenchEditorHost from "$lib/app/shell/WorkbenchEditorHost.svelte";
import WorkbenchPanelHost from "$lib/app/composition/hosts/WorkbenchPanelHost.svelte";
import QuickOpenHost from "$lib/app/composition/dialogs/QuickOpenHost.svelte";
import ConfigurationReviewHost from "$lib/app/composition/dialogs/ConfigurationReviewHost.svelte";
import DropToOpenHost from "$lib/app/composition/dialogs/DropToOpenHost.svelte";
import ProjectDialogHost from "$lib/app/shell/ProjectDialogHost.svelte";
import WorkbenchStatusBarHost from "$lib/app/shell/WorkbenchStatusBarHost.svelte";
import WorkbenchTitlebarHost from "$lib/app/shell/WorkbenchTitlebarHost.svelte";
import { createLaunchCatalogActivity } from "$lib/app/composition/registrations/launch-catalog-activity.svelte";
import { createAccountsActivity } from "$lib/app/composition/registrations/accounts-activity.svelte";
import { createDictationStatusActivity } from "$lib/app/composition/registrations/dictation-status-activity.svelte";
import { panelViewDescriptors } from "$lib/app/composition/registries/panel-registry";
import { responsive } from "$lib/app/shell/responsive.svelte";
import {
  activatePanelView,
  closeSheets,
  hidePanelView,
  movePanelView,
  resizeDock,
  setExtensionPanelViews,
  setSheetOpen,
  shellLayout,
  shellSheets,
  toggleDock,
} from "$lib/app/shell/shell-layout.svelte";
import { createWorkbenchGitPanelAdapter } from "$lib/features/git";
import { openFilePane } from "$lib/features/filesystem";
import BrowserNotificationPrompt from "$lib/application/notifications/BrowserNotificationPrompt.svelte";
import CriticalErrorDialog from "$lib/application/notifications/CriticalErrorDialog.svelte";
import {
  contributionsOf,
  createExtensionUiSync,
} from "$lib/features/extension-ui";
import { extensionPanelDescriptors } from "$lib/app/composition/registries/extension-panel-descriptors";
import { DiscoverStartupHost } from "$lib/app/discover";
import { GuideOverlayHost } from "$lib/app/discover/guides";
import { maintenance, workspaceSelectors } from "$lib/application/workspace";
import { onDestroy } from "svelte";
import { workbenchStartupState } from "$lib/application/startup/workbench-startup-state.svelte";
import { workspaceState } from "$lib/application/workspace/workspace-state.svelte";

const launchActivity = createLaunchCatalogActivity();
createAccountsActivity();
createDictationStatusActivity();
createExtensionUiSync(() => workspaceSelectors.activeProject?.id);
const extensionPanels = $derived(
  extensionPanelDescriptors(
    contributionsOf(workspaceSelectors.activeProject?.id)?.panels ?? [],
  ),
);
// Once the project's contributions are known, its extension panels join (or leave) the layout.
$effect(() => {
  if (contributionsOf(workspaceSelectors.activeProject?.id))
    setExtensionPanelViews(extensionPanels);
});
const descriptors = $derived(
  [...panelViewDescriptors, ...extensionPanels].map((descriptor) =>
    descriptor.id === "launches"
      ? {
          ...descriptor,
          activity:
            launchActivity.count > 0
              ? {
                  count: launchActivity.count,
                  description: `${launchActivity.count} active saved launch ${launchActivity.count === 1 ? "configuration" : "configurations"}`,
                }
              : undefined,
        }
      : descriptor,
  ),
);
onDestroy(() => {
  maintenance.dispose();
  activityInbox.dispose();
});
$effect(() => {
  if (!workbenchStartupState.progressiveActive) return;
  maintenance.start();
  activityInbox.start();
});
$effect(() => {
  if (
    workbenchStartupState.progressiveActive &&
    workspaceState.connection === "connected"
  ) {
    maintenance.reconnect();
    void activityInbox.reconnect();
  }
});

// Phones get their own shell; compact tablets keep the dock-and-sheet layout.
const isPhone = $derived(responsive.isPhone);
const isCompact = $derived(responsive.isCompact && !isPhone);
const activeEditorTab = $derived(workspaceSelectors.activeCenterTab);
function panelViewEnabled(viewIds: readonly string[]): boolean {
  return Object.entries(shellLayout.current.docks).some(([dockId, dock]) => {
    if (!dock.activeViewId || !viewIds.includes(dock.activeViewId))
      return false;
    if (!isCompact) return !dock.collapsed;
    return dockId === "left" ? shellSheets.primary : shellSheets.secondary;
  });
}

const gitPanelEnabled = $derived(panelViewEnabled(["git", "pull-requests"]));
const pullRequestsPanelEnabled = $derived(panelViewEnabled(["pull-requests"]));
const gitPanel = createWorkbenchGitPanelAdapter({
  activeProject: () => workspaceSelectors.activeProject,
  enabled: () => gitPanelEnabled,
  pullRequestsEnabled: () => pullRequestsPanelEnabled,
  openFile: openFilePane,
});

let lastTabKey: string | undefined;
$effect(() => {
  const key = activeEditorTab
    ? `${activeEditorTab.kind}:${activeEditorTab.id}`
    : undefined;
  if (key === lastTabKey) return;
  lastTabKey = key;
  if (shellSheets.primary) closeSheets();
});

$effect(() => {
  if (!isCompact && (shellSheets.primary || shellSheets.secondary)) {
    closeSheets();
  }
});
</script>

{#snippet workbenchOverlays()}
  <SettingsHealthWatcher />
  <ProjectConfigurationHealthWatcher />
  <ConfigurationAttentionWatcher />
  <OpenLinkHost />
  <BrowserNotificationPrompt />
  <CriticalErrorDialog />
  <DiscoverStartupHost />
  <GuideOverlayHost />
  <DesktopShutdownOverlay />
{/snippet}

{#if isPhone}
  <MobileWorkbenchHost overlays={workbenchOverlays} />
{:else}
  <WorkbenchShell
    layout={shellLayout.current}
    {descriptors}
    compact={isCompact}
    primarySheetOpen={shellSheets.primary}
    secondarySheetOpen={shellSheets.secondary}
    actions={{
      onActivateView: activatePanelView,
      onMoveView: movePanelView,
      onHideView: hidePanelView,
      onToggleDock: toggleDock,
      onDockResize: resizeDock,
      onSheetOpenChange: setSheetOpen,
    }}
  >
    {#snippet titlebar()}<WorkbenchTitlebarHost />{/snippet}
    {#snippet editor()}<WorkbenchEditorHost />{/snippet}
    {#snippet panelView(viewId)}
      <WorkbenchPanelHost
        {viewId}
        gitModel={gitPanel.model}
        gitActions={gitPanel.actions}
      />
    {/snippet}
    {#snippet statusBar()}<WorkbenchStatusBarHost />{/snippet}
    {#snippet overlays()}{@render workbenchOverlays()}{/snippet}
  </WorkbenchShell>
{/if}

<ProjectDialogHost />
<DropToOpenHost />
<QuickOpenHost />
<ConfigurationReviewHost />
