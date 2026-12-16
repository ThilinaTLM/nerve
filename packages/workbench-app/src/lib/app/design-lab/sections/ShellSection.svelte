<script lang="ts">
import MobileScreen from "$lib/presentation/shell/mobile/MobileScreen.svelte";
import MobileSection from "$lib/presentation/shell/mobile/MobileSection.svelte";
import MobileListRow from "$lib/presentation/shell/mobile/MobileListRow.svelte";
import MobileActionSheet from "$lib/presentation/shell/mobile/MobileActionSheet.svelte";
import FileCodeIcon from "@lucide/svelte/icons/file-code";
import FolderTreeIcon from "@lucide/svelte/icons/folder-tree";
import GitBranchIcon from "@lucide/svelte/icons/git-branch";
import GitPullRequestIcon from "@lucide/svelte/icons/git-pull-request";
import MessageSquareIcon from "@lucide/svelte/icons/message-square";
import KanbanIcon from "@lucide/svelte/icons/kanban";
import PenLineIcon from "@lucide/svelte/icons/pen-line";
import NotebookIcon from "@lucide/svelte/icons/notebook";
import SettingsIcon from "@lucide/svelte/icons/settings";
import SquareTerminalIcon from "@lucide/svelte/icons/square-terminal";
import type { MaintenanceOperation } from "@nervekit/contracts/maintenance";
import type { Attachment } from "svelte/attachments";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { StatusDot } from "@nervekit/ui-kit/components/composites/status-dot";
import DiscoverView from "$lib/app/discover/components/DiscoverView.svelte";
import LayoutControl from "$lib/app/shell/LayoutControl.svelte";
import MaintenanceStatus from "$lib/app/shell/MaintenanceStatus.svelte";
import StatusBar from "$lib/app/shell/StatusBar.svelte";
import StatusPopover from "$lib/app/shell/StatusPopover.svelte";
import { SubscriptionUsageChip } from "$lib/features/usage";
import Titlebar from "$lib/app/shell/Titlebar.svelte";
import ActivityPopover from "$lib/presentation/activity/ActivityPopover.svelte";
import AttentionIsland from "$lib/presentation/activity/AttentionIsland.svelte";
import ReviewMarker from "$lib/presentation/activity/ReviewMarker.svelte";
import type {
  IslandConversationRow,
  IslandTrustRow,
  IslandWorkRow,
} from "$lib/presentation/activity/attention-island";
import UpdateIndicator from "$lib/app/shell/UpdateIndicator.svelte";
import Copy from "@lucide/svelte/icons/copy";
import FolderInput from "@lucide/svelte/icons/folder-input";
import Library from "@lucide/svelte/icons/library";
import Trash2 from "@lucide/svelte/icons/trash-2";
import Wrench from "@lucide/svelte/icons/wrench";
import MessageCircleQuestionMark from "@lucide/svelte/icons/message-circle-question-mark";
import Shield from "@lucide/svelte/icons/shield";
import ShieldQuestionMark from "@lucide/svelte/icons/shield-question-mark";
import Users from "@lucide/svelte/icons/users";
import NerveMark from "$lib/presentation/brand/NerveMark.svelte";
import AgentBrowserMark from "$lib/presentation/brand/AgentBrowserMark.svelte";
import BrowserValetMark from "$lib/presentation/brand/BrowserValetMark.svelte";
import NerveSkillMark from "$lib/presentation/brand/NerveSkillMark.svelte";
import MaintenanceProgressView from "$lib/presentation/maintenance/MaintenanceProgressView.svelte";
import {
  PanelHeader,
  PanelList,
  PanelRow,
  PanelView,
} from "@nervekit/ui-kit/components/composites/panel";
import DockPanel from "$lib/presentation/shell/DockPanel.svelte";
import DockTabStrip from "$lib/presentation/shell/DockTabStrip.svelte";
import EditorArea from "$lib/presentation/shell/EditorArea.svelte";
import EditorTabStrip from "$lib/presentation/shell/EditorTabStrip.svelte";
import type { DockToggle } from "$lib/presentation/shell/ShellStatusBar.svelte";
import WorkbenchShell from "$lib/presentation/shell/WorkbenchShell.svelte";
import { defaultShellLayout } from "$lib/presentation/shell/shell-layout";
import {
  DOCK_LABELS,
  type DockId,
  type PanelViewDescriptor,
  type WorkbenchTabIdentity,
  type WorkbenchTabModel,
} from "$lib/presentation/shell/shell-types";
import GalleryGroup from "../GalleryGroup.svelte";
import GallerySpecimen from "../GallerySpecimen.svelte";
import {
  labActiveProject,
  labDiscoverModel,
  labGitStatus,
  labHomeDir,
  labLatestRelease,
  labNotifications,
  labProjectOptions,
  labProjects,
  labStatus,
  labUsages,
  labVersion,
} from "./shell-fixtures";

/* ---------------------------- Waiting for you ---------------------------- */

const islandTrust: IslandTrustRow[] = [
  {
    key: "profile:reviewer",
    name: "reviewer",
    kindLabel: "Sub-agent profile",
    scopeLabel: "User",
    icon: Users,
    risk: "Runs without asking",
    changed: "changed 2m ago",
  },
  {
    key: "skill:release-notes",
    name: "release-notes",
    kindLabel: "Skill",
    scopeLabel: "Project",
    icon: Library,
    risk: "May run a script",
    changed: "added 2m ago",
  },
  {
    key: "overlay:user",
    name: "permissions.json",
    kindLabel: "Permission rules",
    scopeLabel: "User",
    icon: Shield,
    changed: "changed 5m ago",
  },
];
const islandConversations: IslandConversationRow[] = [
  {
    key: "conv:release-notes",
    conversationId: "c3",
    title: "Draft release notes for 0.37",
    project: "nerve",
    waits: "asks a question",
    time: "just now",
    icon: MessageCircleQuestionMark,
  },
  {
    key: "conv:linear",
    conversationId: "c4",
    title: "Connect Linear to this project",
    project: "nerve",
    waits: "waits for your approval",
    time: "4m ago",
    icon: ShieldQuestionMark,
  },
];
const newerRelease = {
  ...labLatestRelease,
  version: "0.38.0",
  releaseUrl: "https://github.com/nervekit/nerve/releases/tag/v0.38.0",
};
let markerPulse = $state(0);
let markerPulsing = $state(false);
let markerTimer: ReturnType<typeof setTimeout> | undefined;
function replayMarker(): void {
  markerPulse += 1;
  markerPulsing = true;
  clearTimeout(markerTimer);
  markerTimer = setTimeout(() => (markerPulsing = false), 4000);
}
let islandExpanded = $state(true);
let workExpanded = $state(true);

const islandWork: IslandWorkRow[] = [
  {
    key: "work:copy",
    title: "Copying 12 items",
    detail: "src/components/Button.svelte",
    status: "running",
    progress: { completed: 3, total: 12 },
    cancellable: true,
    undoable: false,
    icon: Copy,
  },
  {
    key: "work:cleanup",
    title: "Clean storage",
    detail: "Deleting conversation history",
    status: "running",
    progress: { completed: 7, total: 12 },
    cancellable: true,
    undoable: false,
    icon: Wrench,
    facts: ["3 conversations removed", "5 launch records removed"],
  },
];
const islandTrash: IslandWorkRow = {
  key: "work:trash",
  title: "Moving \u201cnode_modules\u201d to trash",
  status: "running",
  cancellable: false,
  undoable: false,
  icon: Trash2,
};
const islandMoved: IslandWorkRow = {
  key: "work:moved",
  title: "Moved 8 items",
  status: "succeeded",
  cancellable: false,
  undoable: true,
  icon: FolderInput,
};
const islandFailed: IslandWorkRow = {
  key: "work:failed",
  title: "Moved 5 of 8 items",
  detail: "Permission denied",
  status: "failed",
  cancellable: false,
  undoable: false,
  icon: FolderInput,
};

/* ----------------------------- Panel views ----------------------------- */

// Mirrors the real layout: conversations, files, launches and notes on the
// left; git and pull requests on the right. There is no bottom dock.
const descriptors: PanelViewDescriptor[] = [
  {
    id: "conversations",
    title: "Conversations",
    icon: MessageSquareIcon,
    defaultDock: "left",
    defaultOrder: 0,
  },
  {
    id: "files",
    title: "Files",
    icon: FolderTreeIcon,
    defaultDock: "left",
    defaultOrder: 1,
  },
  {
    id: "launches",
    title: "Launches",
    icon: SquareTerminalIcon,
    defaultDock: "left",
    defaultOrder: 2,
  },
  {
    id: "notes",
    title: "Scratch notes",
    icon: NotebookIcon,
    defaultDock: "left",
    defaultOrder: 3,
  },
  {
    id: "git",
    title: "Git changes",
    icon: GitBranchIcon,
    defaultDock: "right",
    defaultOrder: 0,
  },
  {
    id: "pull-requests",
    title: "Pull requests",
    icon: GitPullRequestIcon,
    defaultDock: "right",
    defaultOrder: 1,
  },
];

const dockPairs: DockId[] = ["left", "right"];

function viewsFor(dock: DockId): PanelViewDescriptor[] {
  return descriptors.filter((descriptor) => descriptor.defaultDock === dock);
}

let activeByDock = $state<Record<DockId, string>>({
  left: "conversations",
  right: "git",
  bottom: "",
});

const sampleConversations = [
  "Basically, I want to polish the UX in our application",
  "Make sure both of them follows the same state",
  "The plan mode present tool view not showing the body and footer",
  "Why I need to create the conversation in order to configure",
  "PR checks are failing can you fix it",
];

/* ------------------------------ Editor tabs ------------------------------ */

const initialTabs: WorkbenchTabModel[] = [
  {
    kind: "conversation",
    id: "c1",
    label: "The plan mode present tool view",
    icon: MessageSquareIcon,
    active: true,
  },
  {
    kind: "conversation",
    id: "c2",
    label: "Fix flaky reconnect test",
    icon: MessageSquareIcon,
    status: { tone: "info", pulse: true, label: "Running" },
  },
  {
    kind: "conversation",
    id: "c3",
    label: "Waiting for approval",
    icon: MessageSquareIcon,
    status: { tone: "warning", label: "Needs approval" },
  },
  {
    kind: "conversation",
    id: "c4",
    label: "Failed deploy rollback",
    icon: MessageSquareIcon,
    status: { tone: "destructive", label: "Failed" },
    error: "Run failed",
  },
  {
    kind: "file",
    id: "f1",
    label: "workbench-shell.svelte",
    icon: FileCodeIcon,
    draft: true,
  },
  {
    kind: "file",
    id: "f2",
    label: "a-really-long-file-name-that-needs-truncation-in-the-tab.config.ts",
    icon: FileCodeIcon,
    wide: true,
  },
  {
    kind: "settings",
    id: "s1",
    label: "Settings",
    icon: SettingsIcon,
    closeable: false,
  },
];

let tabs = $state<WorkbenchTabModel[]>(initialTabs.map((tab) => ({ ...tab })));
let manyTabs = $state<WorkbenchTabModel[]>(
  Array.from({ length: 16 }, (_, index) => ({
    kind: "file",
    id: `m${index}`,
    label: `module-${index + 1}.ts`,
    icon: FileCodeIcon,
    active: index === 2,
  })),
);

function activate(list: WorkbenchTabModel[], tab: WorkbenchTabIdentity) {
  for (const item of list)
    item.active = item.kind === tab.kind && item.id === tab.id;
}

function close(
  list: WorkbenchTabModel[],
  tab: WorkbenchTabIdentity,
): WorkbenchTabModel[] {
  return list.filter((item) => !(item.kind === tab.kind && item.id === tab.id));
}

function reorder(
  list: WorkbenchTabModel[],
  tab: WorkbenchTabIdentity,
  index: number,
): WorkbenchTabModel[] {
  const current = list.findIndex(
    (item) => item.kind === tab.kind && item.id === tab.id,
  );
  if (current < 0) return list;
  const next = [...list];
  const [moved] = next.splice(current, 1);
  next.splice(index, 0, moved);
  return next;
}

/* ------------------------------ Status bar ------------------------------ */

let toggles = $state<Record<DockId, boolean>>({
  left: true,
  right: true,
  bottom: false,
});
const dockToggles = $derived<DockToggle[]>(
  dockPairs.map((dock) => ({
    dock,
    label: DOCK_LABELS[dock].toLowerCase(),
    open: toggles[dock],
    onToggle: () => (toggles[dock] = !toggles[dock]),
  })),
);
let zoomLevel = $state(0);

const noop = () => {};

/* ------------------------------- Titlebar ------------------------------- */

// The titlebar renders in two specimens; each keeps its own popover state.
type TitlebarSlot = "shell" | "standalone";
let projectSwitcherOpen = $state<Record<TitlebarSlot, boolean>>({
  shell: false,
  standalone: false,
});
let activityOpen = $state<Record<TitlebarSlot, boolean>>({
  shell: false,
  standalone: false,
});

const longBranchGitStatus = {
  ...labGitStatus,
  branch: "fix/retain-resolved-plan-review-cards-with-a-long-name",
};

/* ------------------------------ Maintenance ------------------------------ */

const stamp = "2026-10-14T09:00:00.000Z";
const baseOperation = {
  id: "maint_1",
  revision: 1,
  kind: "delete_project",
  request: { kind: "delete_project", projectId: "proj_demo" },
  project: {
    id: "proj_demo",
    name: "nerve-workbench",
    directory: "/home/user/projects/nerve-workbench",
    createdAt: stamp,
    updatedAt: stamp,
  },
  status: "running",
  createdAt: stamp,
  updatedAt: stamp,
  phase: "running",
  message: "Deleting conversation history",
  cancellable: true,
  cancellationRequested: false,
  completedItems: 3,
  totalItems: 12,
  completedTargets: 0,
  totalTargets: 0,
  removedConversationCount: 3,
  removedLaunchCount: 5,
  skippedActiveAgentCount: 0,
  skippedActiveLaunchCount: 0,
  freedBytes: 0,
  warnings: [],
} as const satisfies MaintenanceOperation;

const runningOperation: MaintenanceOperation = {
  ...baseOperation,
  warnings: [],
  currentItem: {
    conversationId: "conv_01HZYABCDEF",
    title:
      "Refactor session store and a very long conversation title that truncates",
    stage: "tool_projections",
    removedRows: 18420,
    detachedLinks: 2,
  },
};

const operations: { title: string; operation: MaintenanceOperation }[] = [
  {
    title: "Preparing (indeterminate)",
    operation: {
      ...baseOperation,
      status: "queued",
      phase: "preparing",
      message: "Preparing to remove the project",
      completedItems: 0,
      removedConversationCount: 0,
      removedLaunchCount: 0,
      warnings: [],
    },
  },
  { title: "Running with current item", operation: runningOperation },
  {
    title: "Failed",
    operation: {
      ...baseOperation,
      status: "failed",
      message: "Project removal failed",
      cancellable: false,
      error: "SQLITE_BUSY: database is locked while deleting history records.",
      warnings: [],
    },
  },
];
let mobileActionsOpen = $state(false);

// The status popovers and the maintenance chip show their real panels open
// without a click. Open panels portal to the page body, so they open only
// while their frame is fully on screen: off-screen they would stretch the
// page, and they would trail their chips out of the catalog as it scrolls.
let usageOpen = $state(false);
let layoutOpen = $state(false);
let daemonOpen = $state(false);
let maintenanceOpen = $state(false);

function openWhileVisible(
  setOpen: (open: boolean) => void,
): Attachment<HTMLElement> {
  return (frame) => {
    const observer = new IntersectionObserver(
      ([entry]) => setOpen(entry?.isIntersecting ?? false),
      { threshold: 0.95 },
    );
    observer.observe(frame);
    return () => observer.disconnect();
  };
}
</script>

<div class="flex flex-col gap-10">
  <GalleryGroup
    title="In context"
    description="The full workbench frame: the real titlebar and status bar views with mock data, left and right docks, editor tabs. Docks are resizable; the real frame fills the window (here 600px tall)."
  >
    <GallerySpecimen
      title="WorkbenchShell"
      source="presentation/shell/WorkbenchShell"
      usage="1 file · shell"
      layout="bare"
    >
      <div class="[&_.app-frame]:h-150! overflow-hidden rounded-md border">
        <WorkbenchShell
          layout={defaultShellLayout(descriptors, { collapsed: [] })}
          {descriptors}
        >
          {#snippet titlebar()}
            {@render titlebarView("shell")}
          {/snippet}
          {#snippet editor()}
            <EditorArea
              tabs={tabs.slice(0, 5)}
              onSelect={(tab) => activate(tabs, tab)}
              onClose={noop}
              onNew={noop}
            >
              {#snippet content()}
                <div class="p-4 text-ui text-muted-foreground">
                  Editor content
                </div>
              {/snippet}
            </EditorArea>
          {/snippet}
          {#snippet panelView(viewId)}
            {@render panelBody(viewId)}
          {/snippet}
          {#snippet statusBar()}
            {@render statusBarView()}
          {/snippet}
        </WorkbenchShell>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Waiting for you"
    description="The bell island and the transcript marker: configuration waiting for the user's trust (warning) and conversations waiting for an answer (info)."
  >
    <GallerySpecimen
      title="AttentionIsland"
      source="presentation/activity/AttentionIsland"
      usage="1 file · titlebar"
      description="The titlebar bell while something waits. Compact shows the highest level waiting; Arrival shows one new item for about 4 s (trust first, never stacked); Expanded grows down into the lists. Click the compact bell to expand; Escape or a click outside folds it."
      surface="panel"
      layout="stack"
    >
      <div class="flex flex-wrap items-center justify-end gap-6">
        <AttentionIsland
          phase="compact"
          trust={islandTrust}
          conversations={islandConversations}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <AttentionIsland
          phase="compact"
          trust={[]}
          conversations={islandConversations}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <AttentionIsland
          phase="arrival"
          arrival={{ level: "trust", row: islandTrust[0]! }}
          trust={islandTrust}
          conversations={islandConversations}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <AttentionIsland
          phase="arrival"
          arrival={{ level: "conversation", row: islandConversations[0]! }}
          trust={islandTrust}
          conversations={islandConversations}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
      </div>
      <div class="flex min-h-120 justify-end rounded-md border bg-panel p-1.5">
        <AttentionIsland
          phase={islandExpanded ? "expanded" : "compact"}
          trust={islandTrust}
          conversations={islandConversations}
          onExpand={() => (islandExpanded = true)}
          onCollapse={() => (islandExpanded = false)}
          onLater={() => (islandExpanded = false)}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="AttentionIsland · work"
      source="presentation/activity/AttentionIsland"
      usage="1 file · titlebar"
      description="Long-running work (file copy, move, trash; maintenance) in the same morph, in neutral tones. Work still running after 400 ms arrives on one line with its count, current item, Cancel and a hairline of progress; then the bell shows its progress (3/12, or 2 · 42% for several). Its outcome arrives when its line showed, when it failed or when it offers Undo. What waits for the user always takes the line; running work then shrinks to a small spinner beside it."
      surface="panel"
      layout="stack"
    >
      <div class="flex flex-col items-end gap-3">
        <AttentionIsland
          phase="arrival"
          arrival={{ level: "work", row: islandWork[0]! }}
          trust={[]}
          conversations={[]}
          work={islandWork.slice(0, 1)}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <AttentionIsland
          phase="arrival"
          arrival={{ level: "work", row: islandTrash }}
          trust={[]}
          conversations={[]}
          work={[islandTrash]}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <AttentionIsland
          phase="arrival"
          arrival={{ level: "work", row: islandMoved }}
          trust={[]}
          conversations={[]}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <AttentionIsland
          phase="arrival"
          arrival={{ level: "work", row: islandFailed }}
          trust={[]}
          conversations={[]}
          onExpand={noop}
          onCollapse={noop}
          onLater={noop}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
        <div class="flex items-center gap-6">
          <AttentionIsland
            phase="compact"
            trust={[]}
            conversations={[]}
            work={islandWork.slice(0, 1)}
            onExpand={noop}
            onCollapse={noop}
            onLater={noop}
            onReview={noop}
            onReviewAll={noop}
            onOpenConversation={noop}
            onAllNotifications={noop}
          />
          <AttentionIsland
            phase="compact"
            trust={[]}
            conversations={[]}
            work={islandWork}
            onExpand={noop}
            onCollapse={noop}
            onLater={noop}
            onReview={noop}
            onReviewAll={noop}
            onOpenConversation={noop}
            onAllNotifications={noop}
          />
          <AttentionIsland
            phase="compact"
            trust={[]}
            conversations={islandConversations}
            work={islandWork}
            onExpand={noop}
            onCollapse={noop}
            onLater={noop}
            onReview={noop}
            onReviewAll={noop}
            onOpenConversation={noop}
            onAllNotifications={noop}
          />
        </div>
      </div>
      <div class="flex min-h-120 justify-end rounded-md border bg-panel p-1.5">
        <AttentionIsland
          phase={workExpanded ? "expanded" : "compact"}
          trust={[]}
          conversations={islandConversations.slice(0, 1)}
          work={islandWork}
          finished={[islandMoved, islandFailed]}
          onExpand={() => (workExpanded = true)}
          onCollapse={() => (workExpanded = false)}
          onLater={() => (workExpanded = false)}
          onReview={noop}
          onReviewAll={noop}
          onOpenConversation={noop}
          onAllNotifications={noop}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="ReviewMarker"
      source="presentation/activity/ReviewMarker"
      usage="1 file · conversation pane"
      description="Top centre of every conversation pane while configuration waits for trust; never for conversations. Tinted warning on the popover base with a fade band under the tab strip. It pulses three times with the island's arrival (off with reduced motion, stops on hover); ✕ is Later."
      surface="background"
      layout="stack"
    >
      <div
        class="relative h-40 overflow-hidden rounded-md border bg-background"
      >
        <p class="px-6 pt-4 text-body text-muted-foreground">
          The transcript scrolls under the band, so the marker never sits on a
          line of text.
        </p>
        <ReviewMarker
          count={islandTrust.length}
          pulse={markerPulse}
          pulsing={markerPulsing}
          onOpen={noop}
          onLater={noop}
        />
      </div>
      <div>
        <Button variant="outline" size="sm" onclick={replayMarker}
          >Replay arrival</Button
        >
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="UpdateIndicator"
      source="app/shell/UpdateIndicator · features/releases/ReleaseCommands"
      usage="1 file · titlebar"
      description="Nothing while the version is current; an Update button at the titlebar button's height once a newer stable release exists. Its popover has the commands to run it. The version itself is in the daemon status popover and Settings › About."
      surface="panel"
    >
      <UpdateIndicator
        currentVersion={labVersion}
        latestRelease={newerRelease}
      />
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Titlebar & status bar"
    description="Window chrome on the panel surface."
  >
    <GallerySpecimen
      title="ShellTitlebar"
      source="app/shell/Titlebar → presentation/shell/ShellTitlebar"
      usage="1 file · shell"
      description="The real Titlebar view: NerveMark, ProjectSwitcher (four quick projects, one active, one running), Activity bell, Discover (setup dot), logs and settings (the version is current, so no Update button). The switcher and bell open their real popovers."
      surface="panel"
      layout="stack"
    >
      <div class="overflow-hidden rounded-md border">
        {@render titlebarView("standalone")}
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="ShellStatusBar"
      source="app/shell/StatusBar → presentation/shell/ShellStatusBar"
      usage="1 file · shell"
      description="The real StatusBar view: project path, git branch with change and ahead counts, SubscriptionUsageChip, LayoutControl and StatusPopover. Every chip opens its real popover; dock toggles are interactive."
      surface="panel"
      layout="stack"
    >
      <div class="overflow-hidden rounded-md border">
        {@render statusBarView()}
      </div>
      <p class="text-ui text-muted-foreground">
        Pending approvals add a warning chip; a reconnecting daemon swaps the
        connection dot.
      </p>
      <div class="overflow-hidden rounded-md border">
        <StatusBar
          activeProject={labActiveProject.project}
          connection="reconnecting"
          gitStatus={labGitStatus}
          pendingApprovals={2}
          onOpenPendingApproval={noop}
          subscriptionUsages={labUsages}
          status={labStatus}
          homeDir={labHomeDir}
          {zoomLevel}
          {dockToggles}
          onZoomLevelChange={(level) => (zoomLevel = level)}
        />
      </div>
      <p class="text-ui text-muted-foreground">
        Narrow window (640px): the left cluster truncates before the right
        chips.
      </p>
      <div class="w-160 max-w-full overflow-hidden rounded-md border">
        <StatusBar
          activeProject={labActiveProject.project}
          connection="connected"
          live
          gitStatus={longBranchGitStatus}
          subscriptionUsages={labUsages}
          status={labStatus}
          homeDir={labHomeDir}
          {zoomLevel}
          {dockToggles}
          onZoomLevelChange={(level) => (zoomLevel = level)}
        />
      </div>
      <p class="text-ui text-muted-foreground">
        Phone (below 640px): project name instead of path, no branch or layout
        chips, compact usage and connection dot.
      </p>
      <div class="w-96 max-w-full overflow-hidden rounded-md border">
        <StatusBar
          activeProject={labActiveProject.project}
          connection="connected"
          live
          phone
          gitStatus={labGitStatus}
          subscriptionUsages={labUsages}
          status={labStatus}
          homeDir={labHomeDir}
          {dockToggles}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="Status popovers"
      source="features/usage/SubscriptionUsageChip · app/shell/LayoutControl · app/shell/StatusPopover"
      usage="2 files · shell, mobile"
      description="The real status-bar chips with their panels open: usage (md), layout (sm) and daemon (sm) rise from their chips while this frame is on screen. Clicking outside closes them; click a chip to reopen."
      surface="panel"
      layout="bare"
    >
      <div
        class="flex min-h-104 flex-wrap items-end justify-center gap-4 rounded-md border bg-panel p-2"
        {@attach openWhileVisible((open) => {
          usageOpen = open;
          layoutOpen = open;
          daemonOpen = open;
        })}
      >
        <!-- Each slot is as wide as its panel, which opens end-aligned. -->
        <div class="flex w-80 justify-end">
          <SubscriptionUsageChip usages={labUsages} bind:open={usageOpen} />
        </div>
        <div class="flex w-64 justify-end">
          <LayoutControl
            {zoomLevel}
            {dockToggles}
            onZoomLevelChange={(level) => (zoomLevel = level)}
            bind:open={layoutOpen}
          />
        </div>
        <div class="flex w-64 justify-end">
          <StatusPopover
            connection="connected"
            live
            status={labStatus}
            bind:open={daemonOpen}
          />
        </div>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Docks"
    description="Icon-only tab strips and panels for the left and right docks (no bottom dock in this build)."
  >
    <GallerySpecimen
      title="DockTabStrip"
      source="presentation/shell/DockTabStrip"
      usage="2 files · shell"
      description="Left and right dock strips. Right-click a tab for the move/hide menu."
      surface="panel"
      layout="stack"
    >
      {#each dockPairs as dock (dock)}
        <div class="w-70 overflow-hidden rounded-md border">
          <DockTabStrip
            {dock}
            views={viewsFor(dock)}
            activeViewId={activeByDock[dock]}
            onSelect={(id) => (activeByDock[dock] = id)}
            onMove={noop}
            onHide={noop}
          />
        </div>
      {/each}
    </GallerySpecimen>

    <GallerySpecimen
      title="DockPanel"
      source="presentation/shell/DockPanel"
      usage="1 file · shell"
      description="Tab strip plus panel body at 280px, the usual dock width."
      surface="panel"
      layout="bare"
    >
      <div class="flex flex-wrap gap-4">
        {#each dockPairs as dock (dock)}
          <div class="h-80 w-70 overflow-hidden rounded-md border">
            <DockPanel
              {dock}
              views={viewsFor(dock)}
              activeViewId={activeByDock[dock]}
              onSelect={(id) => (activeByDock[dock] = id)}
              onMove={noop}
              onHide={noop}
            >
              {#snippet panelView(viewId)}
                {@render panelBody(viewId)}
              {/snippet}
            </DockPanel>
          </div>
        {/each}
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Editor tabs"
    description="Center tabs: conversations, files, settings, logs."
  >
    <GallerySpecimen
      title="EditorTabStrip"
      source="presentation/shell/EditorTabStrip"
      usage="2 files · shell"
      description="Active, running, needs approval, failed, draft (unsaved dot), long name (wide), non-closeable. The + is a split button: the chevron lists extension pages. Click, close, drag to reorder, right-click."
      surface="panel"
      layout="stack"
    >
      <div class="overflow-hidden rounded-md border">
        <EditorTabStrip
          {tabs}
          newShortcut="Ctrl+T"
          onSelect={(tab) => activate(tabs, tab)}
          onClose={(tab) => (tabs = close(tabs, tab))}
          onReorder={(tab, index) => (tabs = reorder(tabs, tab, index))}
          onRefresh={noop}
          onCloseOther={noop}
          onCloseLeft={noop}
          onCloseRight={noop}
          onNew={noop}
          newMenuSections={[
            {
              entries: [
                {
                  key: "canvas",
                  label: "Drawing Canvas",
                  icon: PenLineIcon,
                  onSelect: noop,
                },
                {
                  key: "board",
                  label: "Task Board",
                  icon: KanbanIcon,
                  onSelect: noop,
                },
              ],
            },
          ]}
        />
      </div>
      <Button
        variant="outline"
        size="sm"
        class="self-start"
        onclick={() => (tabs = initialTabs.map((tab) => ({ ...tab })))}
        >Reset tabs</Button
      >
      <p class="text-ui text-muted-foreground">
        Overflowing strip (scroll chevrons) in a 640px center area:
      </p>
      <div class="w-160 max-w-full overflow-hidden rounded-md border">
        <EditorTabStrip
          tabs={manyTabs}
          onSelect={(tab) => activate(manyTabs, tab)}
          onClose={(tab) => (manyTabs = close(manyTabs, tab))}
          onNew={noop}
        />
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Maintenance & brand"
    description="Progress shown in the status bar and storage settings; the Nerve mark in the titlebar."
  >
    <GallerySpecimen
      title="MaintenanceProgressView"
      source="presentation/maintenance/MaintenanceProgressView"
      usage="2 files · shell, settings"
      description="Preparing, running with current item, failed."
      surface="card"
      layout="bare"
    >
      <div class="grid gap-4 md:grid-cols-3">
        {#each operations as item (item.title)}
          <div
            class="flex min-w-0 flex-col gap-2 rounded-md border bg-popover p-3"
          >
            <span class="text-ui text-muted-foreground">{item.title}</span>
            <MaintenanceProgressView
              operation={item.operation}
              onCancel={noop}
            />
          </div>
        {/each}
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="MaintenanceStatus"
      source="app/shell/MaintenanceStatus"
      usage="2 files · shell, mobile"
      description="The status-bar chip for a running cleanup (3/12 items), open on its real progress panel while this frame is on screen. Cancel is a no-op."
      surface="panel"
      layout="bare"
    >
      <div
        class="flex min-h-88 items-end justify-center rounded-md border bg-panel p-2"
        {@attach openWhileVisible((open) => (maintenanceOpen = open))}
      >
        <MaintenanceStatus
          operation={runningOperation}
          onCancel={noop}
          bind:open={maintenanceOpen}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="NerveMark"
      source="presentation/brand/NerveMark"
      usage="2 files · shell"
      description="Titlebar size (size-5) and a large reference; inherits currentColor."
    >
      <NerveMark class="size-5 text-foreground" label="Nerve" />
      <NerveMark class="size-16 text-primary" label="Nerve" />
    </GallerySpecimen>

    <GallerySpecimen
      title="Skill source marks"
      source="presentation/brand/AgentBrowserMark, BrowserValetMark, NerveSkillMark"
      usage="2 files · settings, composer"
      description="Agent Browser, Browser Valet and built-in Nerve skills: group captions of Settings › Skills and the composer skills menu (size-3), and a large reference; inherit currentColor."
    >
      <AgentBrowserMark class="size-3 text-muted-foreground" />
      <BrowserValetMark class="size-3 text-muted-foreground" />
      <NerveSkillMark class="size-3 text-muted-foreground" />
      <AgentBrowserMark class="size-16" />
      <BrowserValetMark class="size-16" />
      <NerveSkillMark class="size-16" />
    </GallerySpecimen>
  </GalleryGroup>
  <GalleryGroup title="Shared presentation">
    <GallerySpecimen
      title="MobileScreen"
      source="presentation/shell/mobile/MobileScreen.svelte"
      layout="stack"
    >
      <div class="w-96">
        <MobileScreen title="Conversations" subtitle="nerve" onBack={() => {}}
          ><MobileSection title="Recent"
            ><MobileListRow
              title="Design-system cleanup"
              detail="Review shared components"
              selected
            /><MobileListRow
              title="Reconnect tests"
              tone="info"
              detail="Running"
              onclick={() => (mobileActionsOpen = true)}
            /></MobileSection
          ></MobileScreen
        >
      </div>
    </GallerySpecimen>
    <GallerySpecimen
      title="MobileSection"
      source="presentation/shell/mobile/MobileSection.svelte"
      layout="stack"
    >
      <div class="w-96">
        <MobileSection title="Projects" meta="2"
          ><MobileListRow title="nerve" selected /><MobileListRow
            title="Documentation"
          /></MobileSection
        >
      </div>
    </GallerySpecimen>
    <GallerySpecimen
      title="MobileListRow"
      source="presentation/shell/mobile/MobileListRow.svelte"
      layout="stack"
    >
      <div class="w-96">
        <MobileListRow
          title="Review complete"
          detail="All checks passed"
          tone="success"
        /><MobileListRow
          title="Needs approval"
          detail="Run the build"
          tone="warning"
        />
      </div>
    </GallerySpecimen>
    <GallerySpecimen
      title="MobileActionSheet"
      source="presentation/shell/mobile/MobileActionSheet.svelte"
      layout="stack"
    >
      <div class="w-96">
        <MobileListRow
          title="Conversation actions"
          detail="Tap to open the action sheet"
          onclick={() => (mobileActionsOpen = true)}
        /><MobileActionSheet
          open={mobileActionsOpen}
          title="Design-system cleanup"
          items={[
            { label: "Open", onSelect: () => {} },
            { label: "Rename", disabled: true },
            { label: "Delete", destructive: true, onSelect: () => {} },
          ]}
          onOpenChange={(open) => (mobileActionsOpen = open)}
        />
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Discover"
    description="The Discover center tab: the real DiscoverView with the shipped news and tips and mock guide progress. Actions are no-ops."
  >
    <GallerySpecimen
      title="DiscoverView"
      source="app/discover/components/DiscoverView"
      usage="1 file · discover"
      description="Featured release news, artwork cards, archived updates, Get set up with a must-do guide and tours, completed guides and tips."
      layout="bare"
    >
      <div class="h-200 overflow-hidden rounded-md border">
        <DiscoverView
          model={labDiscoverModel}
          workbenchBlocked={false}
          onStartGuide={noop}
          onMarkCompleted={noop}
          onAction={noop}
          onSetAutoOpen={noop}
        />
      </div>
    </GallerySpecimen>
  </GalleryGroup>
</div>

{#snippet titlebarView(slot: TitlebarSlot)}
  <Titlebar
    projects={labProjects}
    projectOptions={labProjectOptions}
    activeProjectKey={labActiveProject.key}
    homeDir={labHomeDir}
    currentVersion={labVersion}
    latestRelease={labLatestRelease}
    applicationLogsEnabled
    discoverBadge={{ kind: "dot" }}
    bind:projectSwitcherOpen={projectSwitcherOpen[slot]}
    onOpenProject={noop}
    onOpenProjectPath={noop}
    onSelectProject={noop}
    onOpenLogs={noop}
    onOpenDiscover={noop}
    onOpenSettings={noop}
  >
    {#snippet activity()}
      <ActivityPopover
        items={labNotifications}
        open={activityOpen[slot]}
        onOpenChange={(open) => (activityOpen[slot] = open)}
        onOpenItem={noop}
        onAction={noop}
        onDismiss={noop}
        onClearFinished={noop}
        onToggleMute={noop}
      />
    {/snippet}
  </Titlebar>
{/snippet}

{#snippet statusBarView()}
  <StatusBar
    activeProject={labActiveProject.project}
    connection="connected"
    live
    gitStatus={labGitStatus}
    subscriptionUsages={labUsages}
    status={labStatus}
    homeDir={labHomeDir}
    {zoomLevel}
    {dockToggles}
    onZoomLevelChange={(level) => (zoomLevel = level)}
  />
{/snippet}

{#snippet panelBody(viewId: string)}
  {#if viewId === "conversations"}
    <PanelView>
      <PanelHeader title="Conversations" count={158} class="px-2" />
      <PanelList ariaLabel="Conversations" class="gap-1 pb-0">
        {#each sampleConversations as title, index (title)}
          <PanelRow label={title} labelLines={2} active={index === 2}>
            {#snippet leading()}
              <StatusDot
                tone={index === 2 ? "info" : "neutral"}
                size="md"
                variant={index === 2 ? "solid" : "outline"}
              />
            {/snippet}
          </PanelRow>
        {/each}
      </PanelList>
    </PanelView>
  {:else}
    <div class="p-3 text-ui text-muted-foreground">
      Panel body for “{viewId}”. See the Panels page for real content.
    </div>
  {/if}
{/snippet}
