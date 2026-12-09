<script lang="ts">
import type { ConversationSummary } from "@nervekit/contracts/core";
import ConversationListItem from "$lib/presentation/conversations/ConversationListItem.svelte";
import ConversationActivityIndicator from "$lib/presentation/conversations/ConversationActivityIndicator.svelte";
import {
  idleConversationActivity,
  type ConversationActivity,
} from "$lib/presentation/conversations/conversation-activity";
import ConfigurationAttentionItem from "$lib/presentation/activity/ConfigurationAttentionItem.svelte";
import NotificationEntry from "$lib/presentation/activity/NotificationEntry.svelte";
import MaterialFileIcon from "$lib/presentation/files/MaterialFileIcon.svelte";
import type { StatusTone } from "@nervekit/ui-kit/display/status";
import ArchiveIcon from "@lucide/svelte/icons/archive";
import ArrowDownToLineIcon from "@lucide/svelte/icons/arrow-down-to-line";
import BookmarkIcon from "@lucide/svelte/icons/bookmark";
import CloudDownloadIcon from "@lucide/svelte/icons/cloud-download";
import FileIcon from "@lucide/svelte/icons/file";
import GitBranchIcon from "@lucide/svelte/icons/git-branch";
import MessageSquareIcon from "@lucide/svelte/icons/message-square";
import ShieldQuestionMarkIcon from "@lucide/svelte/icons/shield-question-mark";
import FileCodeIcon from "@lucide/svelte/icons/file-code";
import FileTextIcon from "@lucide/svelte/icons/file-text";
import NotebookPenIcon from "@lucide/svelte/icons/notebook-pen";
import PlusIcon from "@lucide/svelte/icons/plus";
import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
import SquarePenIcon from "@lucide/svelte/icons/square-pen";
import StickyNoteIcon from "@lucide/svelte/icons/sticky-note";
import Trash2Icon from "@lucide/svelte/icons/trash-2";
import TriangleAlertIcon from "@lucide/svelte/icons/triangle-alert";
import XIcon from "@lucide/svelte/icons/x";
import { Badge } from "@nervekit/ui-kit/components/ui/badge";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import type { ContextMenuItem } from "@nervekit/ui-kit/components/composites/context-menu-list";
import { IconAction } from "@nervekit/ui-kit/components/composites/icon-action";
import { ItemSurface } from "@nervekit/ui-kit/components/composites/item-surface";
import {
  PanelCard,
  PanelEmpty,
  PanelHeader,
  PanelList,
  PanelRow,
  PanelRowCard,
  PanelSectionHeader,
  PanelToolbarButton,
  PanelTree,
  buildPanelTree,
} from "@nervekit/ui-kit/components/composites/panel";
import FilesPanel from "$lib/features/filesystem/views/FilesPanel.svelte";
import GitPanel from "$lib/features/git/views/GitPanel.svelte";
import PullRequestsPanel from "$lib/features/git/views/PullRequestsPanel.svelte";
import LaunchesPanel from "$lib/features/launches/views/LaunchesPanel.svelte";
import NotesPanel from "$lib/features/scratch-notes/views/NotesPanel.svelte";
import ProjectConversationNavigator from "$lib/features/projects/views/ProjectConversationNavigator.svelte";
import { ItemMenu } from "@nervekit/ui-kit/components/composites/item-menu";
import { PanelFilterBar } from "@nervekit/ui-kit/components/composites/panel-filter-bar";
import { PanelSection } from "@nervekit/ui-kit/components/composites/panel-section";
import {
  PanelSplit,
  emptyPanelSplitLayout,
} from "@nervekit/ui-kit/components/composites/panel-split";
import GalleryGroup from "../GalleryGroup.svelte";
import GallerySpecimen from "../GallerySpecimen.svelte";
import {
  conversationNavigatorProps,
  filesEmptyRoot,
  filesErrorRoot,
  filesPanelFixture,
  gitActions,
  gitChangesModel,
  launchPanelActions,
  launchPanelModel,
  navigatorSelectedConversationId,
  notesActions,
  notesEmptyProject,
  notesErrorProject,
  notesProject,
  notesProjectId,
  pullRequestsModel,
} from "./panels-fixtures";

const noop = () => {};

const longLabel =
  "packages/workbench-app/src/lib/presentation/transcript/components/a-very-long-component-name.svelte";

const menuItems: ContextMenuItem[] = [
  { type: "item", label: "Open", icon: FileIcon },
  { type: "item", label: "Rename", icon: NotebookPenIcon, shortcut: "F2" },
  { type: "separator" },
  { type: "item", label: "Delete", icon: Trash2Icon, destructive: true },
];

let selectedRow = $state("second");
let loadingRefresh = $state(true);
let titleEditing = $state(false);
let selectedConversationId = $state(navigatorSelectedConversationId);

// ── Sample data ──────────────────────────────────────────────────────────
type FileItem = { path: string[]; change?: "M" | "A" | "D" };

const projectFiles: FileItem[] = [
  { path: [".github", "workflows", "ci.yml"] },
  { path: [".nerve", "skills", "nerve-debug", "SKILL.md"] },
  { path: ["docs", "architecture.md"] },
  { path: ["packages", "workbench-app", "src", "main.ts"] },
  { path: ["packages", "ui-kit", "src", "index.ts"] },
  { path: ["scripts", "dev.mjs"] },
  { path: ["AGENTS.md"] },
  { path: ["Cargo.toml"] },
  { path: ["README.md"] },
  { path: ["package.json"] },
  { path: ["tsconfig.json"] },
];
const stagedFiles: FileItem[] = [
  {
    path: [
      "packages/workbench-app/src",
      "lib/app/gallery",
      "sections",
      "ButtonsSection.svelte",
    ],
    change: "A",
  },
  {
    path: [
      "packages/workbench-app/src",
      "lib/app/gallery",
      "sections",
      "CodeSection.svelte",
    ],
    change: "A",
  },
  {
    path: [
      "packages/workbench-app/src",
      "lib/app/gallery",
      "sections",
      "PanelsSection.svelte",
    ],
    change: "M",
  },
  {
    path: [
      "packages/workbench-app/src",
      "lib/app/gallery",
      "sections",
      "legacy.svelte",
    ],
    change: "D",
  },
  {
    path: [
      "packages/workbench-app/src",
      "lib/app/gallery",
      "gallery-sections.ts",
    ],
    change: "A",
  },
  { path: ["packages/workbench-app/src", "App.svelte"], change: "M" },
];
const pathOptions = {
  getPath: (item: FileItem) => item.path,
  getKey: (item: FileItem) => item.path.join("/"),
};
const fileNodes = buildPanelTree(projectFiles, pathOptions);
const stagedNodes = buildPanelTree(stagedFiles, pathOptions);

const changeTone: Record<NonNullable<FileItem["change"]>, StatusTone> = {
  M: "warning",
  A: "success",
  D: "destructive",
};

function fileIcon(item: FileItem) {
  const name = item.path.at(-1) ?? "";
  if (name.endsWith(".svelte") || name.endsWith(".ts")) return FileCodeIcon;
  if (name.endsWith(".md")) return FileTextIcon;
  return FileIcon;
}

const sampleConversation: ConversationSummary = {
  id: "gallery",
  projectId: "project",
  parentConversationId: null,
  parentToolCallId: null,
  title: "Review design-system cleanup",
  status: "idle",
  statusClearedAt: null,
  paused: false,
  pinnedAt: null,
  completedAt: null,
  lastUserMessageAt: null,
  createdAt: "2026-10-14T09:30:00.000Z",
  updatedAt: "2026-10-14T09:30:00.000Z",
  references: [],
  childCount: 0,
  pendingWork: false,
  pendingInput: null,
};
const activityExamples: {
  label: string;
  open: boolean;
  activity: ConversationActivity;
}[] = [
  ["idle open", "idle", "neutral", true],
  ["idle closed", "idle", "neutral", false],
  ["running", "running", "info", true],
  ["result-ready", "result-ready", "success", true],
  ["needs-user", "needs-user", "warning", true],
  ["error", "error", "destructive", true],
  ["completed", "completed", "neutral", true],
  ["aborted", "aborted", "neutral", true],
  ["awaiting-async", "awaiting-async", "warning", true],
].map(([label, indicator, tone, open]) => ({
  label: String(label),
  open: Boolean(open),
  activity: {
    ...idleConversationActivity,
    indicator: indicator as ConversationActivity["indicator"],
    tone: tone as StatusTone,
    label: String(label),
    busy: indicator === "running",
    pulse: indicator === "running",
  },
}));

let filterQuery = $state("");
let filterScope = $state("all");
let sectionOpen = $state(true);
let splitLayout = $state(emptyPanelSplitLayout());
const splitAreas = [
  { id: "jobs", minPx: 64, headerPx: 32, resizeLabel: "Resize jobs" },
  { id: "logs", minPx: 96, headerPx: 32 },
];
</script>

{#snippet rowActions()}
  <PanelToolbarButton icon={NotebookPenIcon} label="Rename" dense />
  <PanelToolbarButton icon={Trash2Icon} label="Delete" dense />
{/snippet}

{#snippet fileLeading(item: FileItem)}
  {@const Icon = fileIcon(item)}
  <Icon class="size-3.5" aria-hidden="true" />
{/snippet}

{#snippet changeLeading(item: FileItem)}
  <span class="w-3 flex-none text-center text-ui font-medium"
    >{item.change}</span
  >
{/snippet}

<div class="flex flex-col gap-10">
  <GalleryGroup
    title="In context"
    description="The real dock panel views, fed with local mock data, at the 280px dock width on the panel surface."
  >
    <GallerySpecimen
      title="Dock panels at 280px"
      source="features/*/views"
      usage="ProjectConversationNavigator · FilesPanel · GitPanel · PullRequestsPanel · LaunchesPanel · NotesPanel"
      surface="panel"
      layout="bare"
      description="Production views with mock models; actions are no-ops. Click a conversation to move the selection."
    >
      <div class="flex flex-wrap items-start gap-6">
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <ProjectConversationNavigator
            {...conversationNavigatorProps}
            {selectedConversationId}
            onOpenConversation={(id) => (selectedConversationId = id)}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <FilesPanel
            {...filesPanelFixture}
            rootMenu={() => menuItems}
            itemMenu={() => menuItems}
            onRefresh={noop}
            onRetry={noop}
            onActivate={noop}
            onExpansionChange={noop}
            onDragStart={noop}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <GitPanel model={gitChangesModel} actions={gitActions} />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <PullRequestsPanel model={pullRequestsModel} actions={gitActions} />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <LaunchesPanel
            model={launchPanelModel}
            actions={launchPanelActions}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <NotesPanel
            projectId={notesProjectId}
            project={notesProject}
            actions={notesActions}
          />
        </div>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="Dock panel states"
      source="features/*/views"
      usage="FilesPanel · NotesPanel"
      surface="panel"
      layout="bare"
      description="The same views in their no-project, empty and load-error states."
    >
      <div class="flex flex-wrap items-start gap-6">
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <FilesPanel
            {...filesPanelFixture}
            projectName={undefined}
            root={undefined}
            nodes={[]}
            rootMenu={() => menuItems}
            itemMenu={() => menuItems}
            onRefresh={noop}
            onRetry={noop}
            onActivate={noop}
            onExpansionChange={noop}
            onDragStart={noop}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <FilesPanel
            {...filesPanelFixture}
            root={filesEmptyRoot}
            nodes={[]}
            rootMenu={() => menuItems}
            itemMenu={() => menuItems}
            onRefresh={noop}
            onRetry={noop}
            onActivate={noop}
            onExpansionChange={noop}
            onDragStart={noop}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <FilesPanel
            {...filesPanelFixture}
            root={filesErrorRoot}
            nodes={[]}
            rootMenu={() => menuItems}
            itemMenu={() => menuItems}
            onRefresh={noop}
            onRetry={noop}
            onActivate={noop}
            onExpansionChange={noop}
            onDragStart={noop}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <NotesPanel actions={notesActions} />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <NotesPanel
            projectId={notesProjectId}
            project={notesEmptyProject}
            actions={notesActions}
          />
        </div>
        <div class="h-150 w-70 overflow-hidden rounded-md border">
          <NotesPanel
            projectId={notesProjectId}
            project={notesErrorProject}
            actions={notesActions}
          />
        </div>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Filter, sections & split"
    description="Panel building blocks generalized from the Git panel; extensions get the same ones through the SDK."
  >
    <GallerySpecimen
      title="PanelFilterBar"
      source="ui-kit composites/panel-filter-bar"
      usage="GitPanel · GitPullRequestsContent"
      surface="panel"
      layout="stack"
      description="Search field and scope chips with counts, under a PanelHeader."
    >
      <div class="w-70 max-w-full">
        <PanelFilterBar
          bind:query={filterQuery}
          bind:scope={filterScope}
          placeholder="Filter repos or branches"
          ariaLabel="Filter repositories"
          scopeLabel="Show"
          scopes={[
            { value: "all", label: "All", count: 6 },
            { value: "changed", label: "Changed", count: 2 },
            { value: "attention", label: "Attention", count: 0 },
          ]}
        />
      </div>
    </GallerySpecimen>
    <GallerySpecimen
      title="PanelSection"
      source="ui-kit composites/panel-section"
      usage="GitPanel"
      surface="panel"
      layout="stack"
      description="Collapsible section; the header line stays as the collapsed state and its actions do not toggle it."
    >
      <div class="w-70 max-w-full">
        <PanelSection title="Changes" count={3} bind:open={sectionOpen}>
          {#snippet actions()}
            <IconAction icon={RefreshCwIcon} label="Refresh" onclick={noop} />
          {/snippet}
          <p class="py-1 text-ui text-muted-foreground">Working tree clean.</p>
        </PanelSection>
      </div>
    </GallerySpecimen>
    <GallerySpecimen
      title="PanelSplit"
      source="ui-kit composites/panel-split"
      usage="GitSplitLayout"
      surface="panel"
      layout="bare"
      description="Stacked collapsible areas sharing the height, with draggable dividers (arrows move, Enter resets)."
    >
      <div class="h-80 w-70 overflow-hidden rounded-md border">
        <PanelSplit areas={splitAreas} bind:layout={splitLayout}>
          {#snippet area({ area, open, toggle, measure, overflows })}
            <PanelSection
              title={area.id === "jobs" ? "Jobs" : "Logs"}
              {open}
              onOpenChange={toggle}
              keepMounted
              class="h-full min-h-0 px-2"
              bodyClass={overflows
                ? "min-h-0 flex-1 overflow-y-auto"
                : "min-h-0 flex-1 overflow-hidden"}
            >
              <div {@attach measure} class="pb-2 text-ui text-muted-foreground">
                {area.id === "jobs"
                  ? "build · test · deploy"
                  : "No output yet."}
              </div>
            </PanelSection>
          {/snippet}
        </PanelSplit>
      </div>
    </GallerySpecimen>
    <GallerySpecimen
      title="ItemMenu"
      source="ui-kit composites/item-menu"
      usage="PanelRow · PanelTree · PanelRowCard · ItemSurface"
      surface="panel"
      layout="stack"
      description="Right-click menu of an item through a swappable renderer; extension frames register one that asks the host to draw it."
    >
      <ItemMenu items={menuItems} triggerClass="block w-70 max-w-full">
        <div
          class="rounded-md border border-dashed px-3 py-2 text-ui text-muted-foreground"
        >
          Right-click here
        </div>
      </ItemMenu>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Frame & toolbar"
    description="Every panel is a PanelView with a PanelHeader in the banner slot."
  >
    <GallerySpecimen
      title="PanelHeader"
      source="panels/PanelHeader"
      usage="6 files · git, editor, projects, notes, launches"
      surface="card"
      layout="stack"
      description="Title, count, optional trailing icon actions; truncates long titles."
    >
      <div class="w-70 max-w-full">
        <PanelHeader title="Conversations" count={158} />
        <PanelHeader title="Notes" count={0}>
          {#snippet trailing()}
            <PanelToolbarButton icon={PlusIcon} label="Add note" />
          {/snippet}
        </PanelHeader>
        <PanelHeader
          title="A very long panel title that has to truncate before the actions"
          count={128}
        >
          {#snippet trailing()}
            <PanelToolbarButton icon={RefreshCwIcon} label="Refresh" />
          {/snippet}
        </PanelHeader>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="PanelToolbarButton"
      source="panels/PanelToolbarButton"
      usage="10 files · git, launches, notes, editor, projects"
      surface="card"
      description="Icon-only ghost (default and dense), loading, disabled; and outline with showLabel. Hover for the tooltip title."
    >
      <PanelToolbarButton icon={PlusIcon} label="Default" />
      <PanelToolbarButton icon={PlusIcon} label="Dense" dense />
      <PanelToolbarButton
        icon={RefreshCwIcon}
        label="Loading"
        loading={loadingRefresh}
        onclick={() => (loadingRefresh = !loadingRefresh)}
      />
      <PanelToolbarButton icon={PlusIcon} label="Disabled" disabled />
      <PanelToolbarButton
        icon={ArchiveIcon}
        label="Stashes"
        variant="outline"
        showLabel
      >
        {#snippet badge()}
          <Badge variant="neutral">1</Badge>
        {/snippet}
      </PanelToolbarButton>
      <PanelToolbarButton
        icon={CloudDownloadIcon}
        label="Fetch"
        variant="outline"
        showLabel
      />
      <PanelToolbarButton
        icon={RefreshCwIcon}
        label="Sync"
        variant="outline"
        showLabel
        loading
      />
      <PanelToolbarButton
        icon={PlusIcon}
        label="Disabled"
        variant="outline"
        showLabel
        disabled
      />
    </GallerySpecimen>

    <GallerySpecimen
      title="PanelSectionHeader"
      source="panels/PanelSectionHeader"
      usage="2 files · projects, launches"
      surface="card"
      layout="stack"
      description="Static group heading (date groups, Runs); sticky within the scroll region."
    >
      <div class="w-70 max-w-full">
        <PanelSectionHeader title="Today" count={11} />
        <PanelSectionHeader title="Runs" count={3}>
          {#snippet actions()}
            <PanelToolbarButton icon={Trash2Icon} label="Prune history" dense />
          {/snippet}
        </PanelSectionHeader>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Rows"
    description="PanelRow is the base row of every panel. Selection uses bg-selected."
  >
    <GallerySpecimen
      title="PanelRow — tone, state, mono, dense, indent"
      source="panels/PanelRow"
      usage="5 files · launches, panels, git, projects"
      surface="card"
      layout="stack"
      description="Tone (git change colours), active, selected, mono labels, dense (20px) rows and indent steps."
    >
      <div class="grid gap-6 md:grid-cols-2">
        <PanelList ariaLabel="States" class="w-70 max-w-full">
          <PanelRow label="Default" />
          <PanelRow label="Warning (modified)" tone="warning" />
          <PanelRow label="Success (added)" tone="success" />
          <PanelRow label="Destructive (deleted)" tone="destructive" />
          <PanelRow label="Active" active />
          <PanelRow label="Selected" selected />
          <PanelRow label="Disabled" disabled />
          <PanelRow label="Mono label" mono />
        </PanelList>
        <PanelList ariaLabel="Dense and indent" class="w-70 max-w-full">
          <PanelRow dense label="dense row" />
          <PanelRow dense label="dense + indent 1" indent={1} />
          <PanelRow dense label="dense + indent 2" indent={2} />
          <PanelRow label="default row" description="28px" />
          <PanelRow
            labelLines={2}
            label="Two-line label that wraps onto a second line when it is long enough to need it"
          />
          <PanelRow label={longLabel} />
        </PanelList>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="PanelRow — menu and actions"
      source="panels/PanelRow"
      usage="5 files · launches, panels, git, projects"
      surface="card"
      layout="stack"
      description="Right-click for menuItems; actions are hidden until hover/focus unless alwaysShowActions."
    >
      <PanelList ariaLabel="Menu and actions" class="w-70 max-w-full">
        {#each ["first", "second", "third"] as id (id)}
          <PanelRow
            label="Row {id}"
            selected={selectedRow === id}
            {menuItems}
            onclick={() => (selectedRow = id)}
          />
        {/each}
        <PanelRow label="Hover to reveal actions" actions={rowActions} />
        <PanelRow
          dense
          label="Always show actions"
          alwaysShowActions
          actions={rowActions}
        />
      </PanelList>
    </GallerySpecimen>

    <GallerySpecimen
      title="PanelRowCard + ItemSurface (row)"
      source="panels/PanelRowCard"
      usage="3 files · launches, projects (ItemSurface: 7 files · git, projects, panels)"
      surface="card"
      layout="stack"
      description="PanelRowCard wraps rows in the ItemSurface 'row' tone; selected adds the selection treatment. ItemSurface tone='row' with hover default/soft is also used directly for pull-request rows."
    >
      <div class="grid w-70 max-w-full gap-1.5">
        <PanelRowCard>
          <PanelRow
            hoverable={false}
            label="Default card"
            description="Wraps rows"
          />
        </PanelRowCard>
        <PanelRowCard selected {menuItems}>
          <PanelRow
            hoverable={false}
            label="Selected card"
            description="aria-current list item"
          />
        </PanelRowCard>
        <ItemSurface
          tone="row"
          hover="default"
          class="flex-col gap-1 px-3 py-2.5"
          role="listitem"
        >
          <span class="truncate text-ui">Fix plan review body and footer</span>
          <span class="truncate text-ui text-muted-foreground"
            >#423 · fix/retain-resolved-plan-review-cards</span
          >
        </ItemSurface>
        <ItemSurface
          tone="row"
          hover="soft"
          selected
          class="flex-col gap-1 px-3 py-2.5"
          role="listitem"
        >
          <span class="truncate text-ui">Selected surface</span>
          <span class="truncate text-ui text-muted-foreground">#421 · main</span
          >
        </ItemSurface>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="PanelCard"
      source="panels/PanelCard"
      usage="1 file · notes"
      surface="card"
      layout="stack"
      description="Scratch-note card: editable title (double-click), meta and actions."
    >
      <div class="grid w-70 max-w-full gap-2">
        <PanelCard
          title={titleEditing ? "Rename me" : "Release checklist"}
          titleHint="Double-click to rename"
          {titleEditing}
          onTitleDblClick={() => (titleEditing = true)}
          onTitleCommit={() => (titleEditing = false)}
          onTitleCancel={() => (titleEditing = false)}
          icon={StickyNoteIcon}
        >
          {#snippet meta()}
            <span>2m ago</span>
          {/snippet}
          {#snippet actions()}
            <IconAction
              icon={Trash2Icon}
              label="Delete note"
              tone="destructive"
            />
          {/snippet}
          <p class="px-3 pb-2 text-ui text-muted-foreground">
            Verify migrations, then tag the release.
          </p>
        </PanelCard>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="PanelList + PanelTree"
      source="panels/PanelTree"
      usage="PanelList 5 files · git, launches, projects, dialogs; PanelTree 3 files · git, editor"
      surface="card"
      layout="bare"
      description="Keyboard-navigable tree: tone, selection, menu, item/group actions, and without disclosure arrows (folder icon carries state)."
    >
      <div class="flex flex-wrap items-start gap-6">
        <div class="w-70 max-w-full">
          <PanelTree
            nodes={stagedNodes}
            ariaLabel="Changes"
            itemLeading={changeLeading}
            getItemTone={(item) =>
              item.change ? changeTone[item.change] : undefined}
            getItemSelected={(item) =>
              item.path.at(-1) === "PanelsSection.svelte"}
            getItemMenuItems={() => menuItems}
          >
            {#snippet itemActions()}
              <PanelToolbarButton icon={XIcon} label="Discard" dense />
            {/snippet}
            {#snippet groupActions()}
              <PanelToolbarButton
                icon={ArrowDownToLineIcon}
                label="Unstage folder"
                dense
              />
            {/snippet}
          </PanelTree>
        </div>
        <div class="w-70 max-w-full">
          <PanelTree
            nodes={fileNodes}
            ariaLabel="Files without arrows"
            showGroupDisclosure={false}
            itemLeading={fileLeading}
          />
        </div>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup title="Banners & empty states">
    <GallerySpecimen
      title="PanelEmpty"
      source="panels/PanelEmpty"
      usage="4 files · editor, projects, notes, launches"
      surface="card"
      layout="bare"
      description="Empty and error states: no project, empty project, no notes, no launches."
    >
      <div class="grid gap-6 md:grid-cols-2 xl:grid-cols-4">
        <PanelEmpty
          icon={FileIcon}
          title="No project selected"
          description="Select a project to browse its files."
        />
        <PanelEmpty icon={TriangleAlertIcon} title="Could not load files">
          {#snippet action()}
            <Button variant="outline" size="sm">Retry</Button>
          {/snippet}
        </PanelEmpty>
        <PanelEmpty
          icon={SquarePenIcon}
          title="No scratch notes yet"
          description="Notes are scoped to this project."
        />
        <PanelEmpty
          icon={BookmarkIcon}
          title="No launch configurations yet"
          description="Create a launch configuration to run it anytime."
        />
      </div>
    </GallerySpecimen>
  </GalleryGroup>
  <GalleryGroup title="Shared presentation">
    <GallerySpecimen
      title="ConversationListItem"
      source="presentation/conversations/ConversationListItem.svelte"
      layout="stack"
    >
      {#each ["idle", "selected", "running"] as state (state)}
        <ConversationListItem
          conversation={{
            ...sampleConversation,
            id: state,
            title:
              state === "running"
                ? "Investigate reconnect failure"
                : "Review design-system cleanup",
          }}
          isActive={state === "selected"}
          isOpen={state !== "idle"}
          activity={state === "running"
            ? activityExamples[2].activity
            : idleConversationActivity}
          onOpenConversation={() => {}}
        />
      {/each}
    </GallerySpecimen>
    <GallerySpecimen
      title="ConversationActivityIndicator"
      source="presentation/conversations/ConversationActivityIndicator.svelte"
      layout="stack"
    >
      {#each activityExamples as example (example.label)}
        <div class="flex items-center gap-3 text-ui text-foreground">
          <ConversationActivityIndicator
            activity={example.activity}
            variant="rail"
            isOpen={example.open}
          />{example.label}
        </div>
      {/each}
    </GallerySpecimen>
    <GallerySpecimen
      title="NotificationEntry"
      source="presentation/activity/NotificationEntry.svelte"
      layout="stack"
    >
      <NotificationEntry
        tone="attention"
        icon={ShieldQuestionMarkIcon}
        title="Approval needed"
        context="infra · Rotate staging credentials"
        time="2m"
        unread
        interactive
        highlighted
      />
      <NotificationEntry
        tone="running"
        icon={CloudDownloadIcon}
        title="Download Whisper small"
        context="182 of 466 MB"
        time="1m 04s"
        progress={39}
        actions={[{ label: "Stop", onSelect: () => {} }]}
      />
      <NotificationEntry
        tone="failed"
        icon={GitBranchIcon}
        title="Push"
        context="nerve"
        detail="Updates were rejected because the remote contains work you do not have."
        time="25m"
        actions={[
          { label: "Retry", onSelect: () => {} },
          { label: "View logs", onSelect: () => {}, disabled: true },
        ]}
        onDismiss={() => {}}
      />
      <NotificationEntry
        tone="succeeded"
        icon={MessageSquareIcon}
        title="Agent finished"
        context="Design-system cleanup"
        time="40m"
        interactive
        compact
        onDismiss={() => {}}
      />
    </GallerySpecimen>
    <GallerySpecimen
      title="ConfigurationAttentionItem"
      source="presentation/activity/ConfigurationAttentionItem.svelte"
      usage="Activity bell"
      layout="stack"
      description="Configuration that waits for the user's review or does not work, in two groups."
    >
      <ConfigurationAttentionItem
        rows={[
          {
            key: "skill",
            group: "review",
            title: "Skill release-notes",
            context: "In this project, from the repository",
            detail: "Not used until you approve it.",
            actions: [{ label: "Review", onSelect: () => {} }],
          },
          {
            key: "extension",
            group: "broken",
            title: "Extension team-board can't load",
            context: "Yours, every project",
            detail: 'dist/manifest.json: Unrecognized key: "apiVersion"',
            actions: [
              { label: "Ask the agent to fix", onSelect: () => {} },
              { label: "Details", onSelect: () => {} },
            ],
          },
        ]}
      />
    </GallerySpecimen>
    <GallerySpecimen
      title="MaterialFileIcon"
      source="presentation/files/MaterialFileIcon.svelte"
      usage="Files, Git changes, PR files, quick open, search"
      layout="stack"
      description="Material icon theme by name; folders switch icon when open."
    >
      {#each [{ name: "src", kind: "directory", open: false }, { name: "src", kind: "directory", open: true }, { name: "package.json", kind: "file", open: false }, { name: "main.rs", kind: "file", open: false }, { name: "App.svelte", kind: "file", open: false }] as const as icon (`${icon.name}-${icon.open}`)}
        <div class="flex items-center gap-1.5 text-ui text-foreground">
          <MaterialFileIcon
            name={icon.name}
            kind={icon.kind}
            open={icon.open}
          />{icon.name}{icon.open ? " (open)" : ""}
        </div>
      {/each}
    </GallerySpecimen>
  </GalleryGroup>
</div>
