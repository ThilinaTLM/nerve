<script lang="ts">
import type { GithubPrMergeMethod } from "@nervekit/contracts/git";
import { GitHubPrPane, type PrMergeFollowUp } from "$lib/features/git/views";
import {
  loadPrCore,
  loadPrSection,
  selectedPrFileDiffResource,
  setActivePrRefreshDemand,
} from "$lib/features/git/state/pr-view-loader.svelte";

import { gitSelectors } from "$lib/features/git/state/git-selectors.svelte";
import { gitWorkspaceSnapshot } from "$lib/features/git/state/git-store.svelte";
import { prCheckout } from "$lib/features/git/views/git-repo-tree";
import { writeClipboardText } from "$lib/platform/clipboard/write-text";
import {
  refreshPrPane,
  retrySelectedPrFile,
  selectPrFile,
  selectPrMergeMethod,
  selectPrTab,
} from "$lib/features/git/state/pr-tabs.svelte";
import { activityInbox } from "$lib/application/activity/activity-state.svelte";
import {
  fileViewerPreferences,
  setDiffLayout,
} from "$lib/application/workspace/file-viewer-preferences.svelte";
import {
  checkoutPullRequest,
  isPrMerging,
  mergePullRequest,
} from "$lib/features/git/state/pr-merge.svelte";

const activeCenterPrView = $derived(gitSelectors.activeCenterPrView);
const activeFileDiff = $derived(selectedPrFileDiffResource(activeCenterPrView));
/** The worktree of the PR's repository that has its head branch checked out. */
const checkout = $derived(
  activeCenterPrView
    ? prCheckout(
        gitWorkspaceSnapshot(activeCenterPrView.projectId)?.summaries ?? [],
        activeCenterPrView.repo,
        activeCenterPrView.core.data?.headRefName,
      )
    : undefined,
);

function prNoticeKey(
  view: { projectId: string; repo: string; number: number },
  operation: string,
): string {
  return `git.pr:${view.projectId}:${view.repo}:${view.number}:${operation}`;
}

function prNoticeScope(view: { projectId: string; repo: string }) {
  return { projectId: view.projectId, repositoryPath: view.repo };
}

function failureMessage(caught: unknown): string {
  return caught instanceof Error ? caught.message : String(caught);
}

async function copyActivePrLink() {
  const view = activeCenterPrView;
  const url = view?.core.data?.url ?? view?.summary?.url;
  if (!view || !url) return;
  const base = {
    key: prNoticeKey(view, "copy-link"),
    scope: prNoticeScope(view),
  };
  try {
    await writeClipboardText(url);
    activityInbox.notify({
      ...base,
      title: `Copied link to PR #${view.number}`,
      status: "succeeded",
    });
  } catch (caught) {
    activityInbox.notify({
      ...base,
      title: `Could not copy link to PR #${view.number}`,
      status: "failed",
      message: failureMessage(caught),
    });
  }
}

function checkoutActivePr() {
  const view = activeCenterPrView;
  if (view)
    void checkoutPullRequest({
      projectId: view.projectId,
      repo: view.repo,
      number: view.number,
    });
}

function mergeActivePr(method: GithubPrMergeMethod, followUp: PrMergeFollowUp) {
  const view = activeCenterPrView;
  const core = view?.core.data;
  if (view && core) void mergePullRequest(view, core, method, followUp);
}

function retrySection(
  section:
    | "core"
    | "conversation"
    | "overview"
    | "commits"
    | "checks"
    | "files",
): void {
  const view = activeCenterPrView;
  if (!view) return;
  if (section === "core") void loadPrCore(view, { force: true });
  else void loadPrSection(view, section, { force: true });
}

$effect(() => {
  setActivePrRefreshDemand(activeCenterPrView?.id);
  return () => setActivePrRefreshDemand(undefined);
});
</script>

<GitHubPrPane
  view={activeCenterPrView}
  {checkout}
  onCopyLink={() => void copyActivePrLink()}
  onRefresh={() =>
    activeCenterPrView && void refreshPrPane(activeCenterPrView.id)}
  merging={activeCenterPrView ? isPrMerging(activeCenterPrView) : false}
  onCheckout={checkoutActivePr}
  onOpenExternal={() => {
    const url =
      activeCenterPrView?.core.data?.url ?? activeCenterPrView?.summary?.url;
    if (url) window.open(url, "_blank", "noopener");
  }}
  onTabChange={(tab) =>
    activeCenterPrView && selectPrTab(activeCenterPrView.id, tab)}
  onSectionRetry={retrySection}
  fileDiff={activeFileDiff}
  diffLayout={fileViewerPreferences.diffLayout}
  onDiffLayoutChange={setDiffLayout}
  onFileSelect={(path) =>
    activeCenterPrView && selectPrFile(activeCenterPrView.id, path)}
  onFileDiffRetry={() =>
    activeCenterPrView && retrySelectedPrFile(activeCenterPrView.id)}
  onMergeMethodChange={(method) =>
    activeCenterPrView && selectPrMergeMethod(activeCenterPrView.id, method)}
  onMerge={mergeActivePr}
/>
