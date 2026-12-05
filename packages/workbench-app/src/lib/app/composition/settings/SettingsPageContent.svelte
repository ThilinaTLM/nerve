<script lang="ts">
import {
  PageEmptyState,
  PageHeader,
} from "@nervekit/ui-kit/components/composites/page";
import TitlesSettingsPage from "$lib/features/settings/views/pages/titles/TitlesSettingsPage.svelte";
import ToolsSettingsPage from "$lib/features/settings/views/pages/tools/ToolsSettingsPage.svelte";
import SkillReviewPage from "$lib/features/settings/views/pages/skills/SkillReviewPage.svelte";
import McpServerDetailPage from "$lib/features/settings/views/pages/mcp/McpServerDetailPage.svelte";
import McpServersSettingsPage from "$lib/features/settings/views/pages/mcp/McpServersSettingsPage.svelte";
import SkillsSettingsPage from "$lib/features/settings/views/pages/skills/SkillsSettingsPage.svelte";
import ProfilesSettingsPage from "$lib/features/settings/views/pages/agent-profiles/ProfilesSettingsPage.svelte";
import { profileKindForPage } from "$lib/features/settings/views/pages/agent-profiles/profile-kind";
import type {
  ApplicationConfigurationSnapshot,
  AuthProviderMetadata,
  AvailableSkill,
  ColorTheme,
  ModelInfo,
  Settings,
  StatusResponse,
  UpdateApplicationConfigurationRequest,
  UpdateSettingsRequest,
} from "$lib/api";
import { projectView } from "$lib/features/conversations/adapters/core-context.adapter";
import { openFilePane } from "$lib/features/filesystem/state/file-tabs.svelte";
import SuggestionsSettingsPage from "./suggestions/SuggestionsSettingsPage.svelte";
import AboutSettingsPage from "./about/AboutSettingsPage.svelte";
import { releaseSelectors } from "$lib/features/releases";
import type { Project } from "@nervekit/contracts/core";
import type { SettingsPageDef } from "$lib/presentation/settings";
import {
  AccessActivityPage,
  DevicesSettingsPage,
  RemoteAccessSettingsPage,
} from "$lib/features/access";
import SettingsSubpageLinks from "./SettingsSubpageLinks.svelte";
import GeneralSettingsPage from "$lib/features/settings/views/pages/general/GeneralSettingsPage.svelte";
import ModelsSettingsPage from "$lib/features/settings/views/pages/models/ModelsSettingsPage.svelte";
import NotificationsSettingsPage from "$lib/features/settings/views/pages/notifications/NotificationsSettingsPage.svelte";
import PermissionsSettingsPage from "$lib/features/settings/views/pages/permissions/PermissionsSettingsPage.svelte";
import ProvidersSettingsPage from "$lib/features/settings/views/pages/providers/ProvidersSettingsPage.svelte";
import ShortcutsSettingsPage from "$lib/features/settings/views/pages/shortcuts/ShortcutsSettingsPage.svelte";
import AccountsSettingsPage from "$lib/features/settings/views/pages/accounts/AccountsSettingsPage.svelte";
import AccountSignInDialog from "$lib/features/settings/views/pages/accounts/AccountSignInDialog.svelte";
import { AccountSignInFlow } from "$lib/features/settings/views/pages/accounts/account-sign-in.svelte";
import BackgroundJobsSettingsPage from "$lib/features/settings/views/pages/background-jobs/BackgroundJobsSettingsPage.svelte";
import StorageSettingsPage from "$lib/features/settings/views/pages/storage/StorageSettingsPage.svelte";
import SystemSettingsPage from "$lib/features/settings/views/pages/system/SystemSettingsPage.svelte";
import DictationSettingsPage from "$lib/features/settings/views/pages/dictation/DictationSettingsPage.svelte";
import ExtensionsSettingsPage from "$lib/features/settings/views/pages/extensions/ExtensionsSettingsPage.svelte";
import WorkbenchSettingsPage from "$lib/features/settings/views/pages/workbench/WorkbenchSettingsPage.svelte";
import { contributionsOf, openExtensionPage } from "$lib/features/extension-ui";
import { ReadAloudSettings } from "$lib/features/voice";
import { hasChatGptAudioAuth } from "$lib/features/audio";
import { workspaceState } from "$lib/application/workspace/workspace-state.svelte";
import type { SettingsScopeTarget } from "$lib/features/settings/registry/settings-scope";
import type { SettingsPageControllers } from "./settings-page-controllers.svelte";

const accountSignIn = new AccountSignInFlow();

type SettingsChange = (
  patch: UpdateSettingsRequest,
  options?: { immediate?: boolean },
) => void;

/**
 * The body of one settings page for the given scope target. Rendered inside the
 * desktop settings shell and as a standalone phone settings screen.
 */
let {
  page,
  target,
  controllers,
  itemId = "",
  sectionId,
  onOpenItem,
  onCloseItem,
  status,
  settingsDraft,
  applicationConfiguration,
  daemonCapability,
  daemonRestarting = false,
  models = [],
  authProviders = [],
  project,
  skills = [],
  skillsLoading = false,
  skillsError,
  onSettingsChange,
  onApplicationConfigurationChange,
  onRestartDaemon,
  theme,
  onThemeChange,
  phone = false,
}: {
  page: SettingsPageDef;
  /** Fixed for the lifetime of the view; every save goes to this target. */
  target: SettingsScopeTarget;
  controllers: SettingsPageControllers;
  /** Open detail item of a page with a detail view; "" shows its list. */
  itemId?: string;
  /** Section to reveal once the item has loaded. */
  sectionId?: string;
  /** Opens a detail item, optionally at one of its sections. */
  onOpenItem?: (id: string, section?: string) => void;
  /** Leaves the open detail item for the page's list. */
  onCloseItem?: () => void;
  status?: StatusResponse;
  settingsDraft?: Settings;
  applicationConfiguration?: ApplicationConfigurationSnapshot;
  daemonCapability?: {
    mode?: "local" | "remote";
    owned: boolean;
    canRestart: boolean;
  };
  daemonRestarting?: boolean;
  models?: ModelInfo[];
  authProviders?: AuthProviderMetadata[];
  project?: Project;
  skills?: AvailableSkill[];
  skillsLoading?: boolean;
  skillsError?: string;
  onSettingsChange?: SettingsChange;
  onApplicationConfigurationChange?: (
    patch: UpdateApplicationConfigurationRequest,
  ) => void;
  onRestartDaemon?: () => void;
  theme: ColorTheme;
  onThemeChange?: (theme: ColorTheme) => void;
  onSkillsRetry?: () => void;
  /** The phone screen: pages leave out what a phone should not change. */
  phone?: boolean;
} = $props();

const scope = $derived(target.kind);
const projectId = $derived(
  target.kind === "project" ? target.projectId : undefined,
);
// Layered pages show the open project (the tab's own, or the open one in a user tab) as a column.
const layerProjectId = $derived(project?.id);
const projectName = $derived(project?.name);
// Extension pages belong to a project: this one's, or the open project's in user settings.
const pagesProjectId = $derived(projectId ?? workspaceState.selectedProjectId);
const extensionPagesOf = (extensionId: string) =>
  (contributionsOf(pagesProjectId)?.pages ?? [])
    .filter((page) => page.extensionId === extensionId)
    .map((page) => ({ id: page.id, label: page.label }));
// A skill's page is `user:<name>` or `project:<name>`.
const skillItem = $derived.by(() => {
  const match = /^(user|project):(.+)$/.exec(itemId);
  return match
    ? { scope: match[1] as "user" | "project", name: match[2] }
    : { scope: "project" as const, name: itemId };
});
// The open sub-page (Titles, Shortcuts…), when the item is one.
const subpage = $derived(
  itemId
    ? page.subpages?.find((candidate) => candidate.id === itemId)
    : undefined,
);
const subpageParent = $derived({
  label: page.label,
  onBack: () => onCloseItem?.(),
});
const openExtensionPageTab = (extensionId: string, pageId: string) =>
  void openExtensionPage(pagesProjectId, extensionId, pageId);
</script>

{#if settingsDraft && subpage?.id === "activity"}
  <AccessActivityPage
    title={subpage.label}
    description={subpage.description}
    parent={subpageParent}
  />
{:else if settingsDraft && subpage}
  <PageHeader
    title={subpage.label}
    description={subpage.description}
    parent={subpageParent}
  />
  {#if subpage.id === "titles"}
    <TitlesSettingsPage
      {settingsDraft}
      {onSettingsChange}
      {models}
      {authProviders}
    />
  {:else if subpage.id === "shortcuts"}
    <ShortcutsSettingsPage />
  {:else if subpage.id === "custom-providers" || subpage.id === "custom-models"}
    <ProvidersSettingsPage {models} {authProviders} subpage={subpage.id} />
  {/if}
{:else if settingsDraft}
  {#if page.id === "agents" || page.id === "sub-agents"}
    <ProfilesSettingsPage
      kind={profileKindForPage(page.id)}
      onOpenFile={project
        ? (path) => void openFilePane({ projectId: project.id, path })
        : undefined}
      {models}
      {authProviders}
      {skills}
      {projectId}
      {projectName}
      {itemId}
      {onOpenItem}
      {onCloseItem}
    />
  {:else if page.id === "permission-rules"}
    <PermissionsSettingsPage
      {scope}
      {settingsDraft}
      controller={controllers.permissionsController}
      {projectId}
      projectName={project?.name}
      {itemId}
      {onOpenItem}
      {onCloseItem}
    />
  {:else if page.id === "workbench"}
    <WorkbenchSettingsPage
      {settingsDraft}
      {theme}
      {onThemeChange}
      {onSettingsChange}
    />
  {:else if page.id === "notifications"}
    <NotificationsSettingsPage {settingsDraft} {onSettingsChange} />
  {:else if page.id === "dictation"}
    <!-- Same check that enables the composer microphone; unknown until providers load. -->
    <DictationSettingsPage
      controller={controllers.dictationController}
      {settingsDraft}
      {onSettingsChange}
      signedIn={authProviders.length
        ? hasChatGptAudioAuth(authProviders)
        : undefined}
    />
  {:else if page.id === "read-aloud"}
    <ReadAloudSettings
      controller={controllers.readAloudController}
      {settingsDraft}
      {onSettingsChange}
    />
  {:else if page.id === "general"}
    <GeneralSettingsPage
      projectId={layerProjectId}
      {projectName}
      {models}
      {authProviders}
    />
  {:else if page.id === "suggestions"}
    <SuggestionsSettingsPage
      pageState={controllers.suggestionsPageState}
      activeProject={project ? projectView(project) : undefined}
      {itemId}
      {onOpenItem}
      {onCloseItem}
    />
  {:else if page.id === "models"}
    <ModelsSettingsPage
      controller={controllers.scopedModelsController}
      {models}
      {authProviders}
    />
  {:else if page.id === "extensions"}
    <ExtensionsSettingsPage
      projectId={layerProjectId}
      {projectName}
      controller={controllers.extensionsPageController}
      {models}
      {authProviders}
      {itemId}
      {sectionId}
      {onOpenItem}
      {onCloseItem}
      pagesOf={extensionPagesOf}
      onOpenPage={openExtensionPageTab}
    />
  {:else if page.id === "providers"}
    <ProvidersSettingsPage {models} {authProviders} />
  {:else if page.id === "tools"}
    <ToolsSettingsPage
      projectId={layerProjectId}
      {projectName}
      {models}
      {status}
    />
  {:else if page.id === "skills" && itemId && (skillItem.scope === "user" || layerProjectId)}
    <SkillReviewPage
      scope={skillItem.scope}
      projectId={layerProjectId}
      name={skillItem.name}
      onBack={() => onCloseItem?.()}
      onOpenFile={project
        ? (path) => void openFilePane({ projectId: project.id, path })
        : undefined}
    />
  {:else if page.id === "skills"}
    <SkillsSettingsPage
      projectId={layerProjectId}
      {projectName}
      {skills}
      loading={skillsLoading}
      error={skillsError}
      onOpenItem={(name) => onOpenItem?.(name)}
    />
  {:else if page.id === "mcp-servers" && itemId}
    <McpServerDetailPage
      {itemId}
      projectId={layerProjectId}
      {projectName}
      onBack={() => onCloseItem?.()}
      onOpenItem={(id) => onOpenItem?.(id)}
      onOpenFile={project
        ? (path) => void openFilePane({ projectId: project.id, path })
        : undefined}
    />
  {:else if page.id === "mcp-servers"}
    <McpServersSettingsPage
      projectId={layerProjectId}
      {projectName}
      bind:addOpen={controllers.mcpAddOpen}
      onOpenItem={(id) => onOpenItem?.(id)}
    />
  {:else if page.id === "storage"}
    <StorageSettingsPage controller={controllers.storageController} />
  {:else if page.id === "accounts"}
    <AccountsSettingsPage signIn={accountSignIn.signIn} />
    <AccountSignInDialog flow={accountSignIn} />
  {:else if page.id === "background-jobs"}
    <BackgroundJobsSettingsPage />
  {:else if page.id === "remote-access"}
    <!-- Phones manage paired devices only; listener changes could cut them off. -->
    {#if !phone}
      <RemoteAccessSettingsPage
        configuration={applicationConfiguration}
        tunnel={status?.tunnel}
        canRestartDaemon={daemonCapability?.canRestart ?? false}
        {daemonRestarting}
        onConfigurationChange={onApplicationConfigurationChange}
        {onRestartDaemon}
      />
    {/if}
    <DevicesSettingsPage />
  {:else if page.id === "system"}
    <SystemSettingsPage
      configuration={applicationConfiguration}
      {status}
      {daemonCapability}
      {daemonRestarting}
      onConfigurationChange={onApplicationConfigurationChange}
      {onRestartDaemon}
    />
  {:else if page.id === "about"}
    <AboutSettingsPage
      version={status?.version}
      latestRelease={releaseSelectors.latest}
    />
  {:else}
    <PageEmptyState
      variant="card"
      icon={page.icon}
      title={page.label}
      description="This page is being rebuilt."
    />
  {/if}
  {#if page.subpages?.length}
    <SettingsSubpageLinks
      subpages={page.subpages}
      onOpen={(id) => onOpenItem?.(id)}
    />
  {/if}
{:else}
  <div class="grid gap-1 py-12 text-center">
    <strong class="font-medium text-ui text-foreground"
      >Settings are loading</strong
    >
    <span class="text-ui text-muted-foreground"
      >Fetching the current configuration from the daemon.</span
    >
  </div>
{/if}
