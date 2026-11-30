import { SvelteSet } from "svelte/reactivity";
import type {
  GithubPrCore,
  GithubPrMergeMethod,
} from "@nervekit/contracts/git";
import { activityInbox } from "$lib/application/activity/activity-state.svelte";
import { queryClient, queryKeys } from "$lib/platform/query/client";
import {
  getGithubPrCore,
  getGithubPrOverview,
  mergeGithubPr,
  startGitOperation,
} from "../api/git.api";
import type { PrMergeFollowUp, PrMergeInfo } from "../views/github-pr-types";
import { prCheckout } from "../views/git-repo-tree";
import { invalidateGit } from "./git-context.svelte";
import { removeGitRepoWorktree } from "./git-panel-mutations.svelte";
import { gitState } from "./git-state.svelte";
import { gitWorkspaceSnapshot } from "./git-store.svelte";
import { observeGitOperationStart } from "./git-operation-tracking";
import { needsClientFailureNotice } from "./pr-mutation-feedback";
import { queueMergedPrFollowUp } from "./pr-merge-follow-up";
import { refreshPrSnapshot, writePrCore } from "./pr-store.svelte";
import {
  refreshCurrentPr,
  GIT_RESOURCE_STALE_MS,
} from "./pr-view-loader.svelte";

type PrRef = { projectId: string; repo: string; number: number };

const merging = new SvelteSet<string>();
const mergeKey = (ref: PrRef) =>
  JSON.stringify([ref.projectId, ref.repo, ref.number]);

export function isPrMerging(ref: PrRef): boolean {
  return merging.has(mergeKey(ref));
}

function noticeKey(ref: PrRef, operation: string): string {
  return `git.pr:${ref.projectId}:${ref.repo}:${ref.number}:${operation}`;
}

function noticeScope(ref: PrRef) {
  return { projectId: ref.projectId, repositoryPath: ref.repo };
}

function failureMessage(caught: unknown): string {
  return caught instanceof Error ? caught.message : String(caught);
}

/** Open PR tabs showing this pull request. */
function openViews(ref: PrRef) {
  return Object.values(gitState.prViews).filter(
    (view) =>
      view.projectId === ref.projectId &&
      view.repo === ref.repo &&
      view.number === ref.number,
  );
}

/**
 * Head and mergeability for merging outside an open PR tab (the list's context
 * menu). Shares the PR tab's query cache, so either one warms the other.
 */
export async function loadPrMergeInfo(ref: PrRef): Promise<PrMergeInfo> {
  const section = (name: "core" | "overview") =>
    queryKeys.git.prSection(ref.projectId, ref.repo, ref.number, name);
  const [core, overview] = await Promise.all([
    queryClient.fetchQuery({
      queryKey: section("core"),
      queryFn: () => getGithubPrCore(ref.projectId, ref.repo, ref.number),
      staleTime: GIT_RESOURCE_STALE_MS,
    }),
    queryClient.fetchQuery({
      queryKey: section("overview"),
      queryFn: () => getGithubPrOverview(ref.projectId, ref.repo, ref.number),
      staleTime: GIT_RESOURCE_STALE_MS,
    }),
  ]);
  return { core, overview };
}

/** Checks out the pull request's head branch in `repo` (Activity reports progress). */
export async function checkoutPullRequest(ref: PrRef): Promise<void> {
  try {
    const input = { ...ref, kind: "checkout" as const };
    const { operationId } = await startGitOperation(input);
    observeGitOperationStart(activityInbox, input, operationId);
    // Repository events refresh state after actual success.
  } catch (caught) {
    activityInbox.notify({
      key: noticeKey(ref, "checkout"),
      title: `Could not start checkout of PR #${ref.number}`,
      status: "failed",
      message: failureMessage(caught),
      scope: noticeScope(ref),
    });
  }
}

async function applyMergedPr(ref: PrRef, core: GithubPrCore): Promise<void> {
  const merged = { ...core, state: "MERGED" };
  for (const view of openViews(ref))
    if (view.core.data) view.core.data = { ...view.core.data, state: "MERGED" };
  writePrCore(ref.projectId, ref.repo, merged);
  await refreshPrSnapshot(ref.projectId, ref.repo, ref.number);
  await queryClient.invalidateQueries({
    queryKey: queryKeys.git.pr(ref.projectId, ref.repo, ref.number),
  });
}

/**
 * Merges at `core.headRefOid`, then runs the local follow-up: the primary
 * checkout switches to the base branch and pulls, a linked worktree is removed.
 */
export async function mergePullRequest(
  ref: PrRef,
  core: GithubPrCore,
  method: GithubPrMergeMethod,
  followUp: PrMergeFollowUp,
): Promise<void> {
  const key = mergeKey(ref);
  if (merging.has(key)) return;
  merging.add(key);
  const scope = noticeScope(ref);
  const notice = noticeKey(ref, "merge");
  const postMergeFailure = (title: string, caught: unknown) =>
    activityInbox.notify({
      key: noticeKey(ref, "merge-follow-up"),
      title,
      status: "failed",
      message: failureMessage(caught),
      scope,
    });
  const succeeded = (title = `Merged pull request #${ref.number}`) =>
    activityInbox.notify({ key: notice, title, status: "succeeded", scope });

  try {
    try {
      await mergeGithubPr(
        ref.projectId,
        ref.repo,
        ref.number,
        method,
        core.headRefOid,
      );
    } catch (caught) {
      // The server publishes its own failed Activity for rejected merges.
      if (needsClientFailureNotice(caught))
        activityInbox.notify({
          key: notice,
          title: `Could not merge PR #${ref.number}`,
          status: "failed",
          message: failureMessage(caught),
          scope,
        });
      return;
    }

    try {
      await applyMergedPr(ref, core);
    } catch (caught) {
      postMergeFailure(
        `PR #${ref.number} merged, but its status could not refresh`,
        caught,
      );
    }

    // Decided again after the merge: the worktrees may have changed meanwhile.
    const target = prCheckout(
      gitWorkspaceSnapshot(ref.projectId)?.summaries ?? [],
      ref.repo,
      core.headRefName,
    );
    let localUpdateQueued = false;
    if (followUp === "remove-worktree" && target?.kind === "linked") {
      succeeded();
      localUpdateQueued = true;
      // Reports its own success or failure; uncommitted changes keep the worktree.
      await removeGitRepoWorktree(ref.projectId, target.repo.relativePath, {
        force: false,
        deleteBranch: true,
      });
    } else if (
      followUp === "switch-base-and-pull" &&
      target?.kind === "primary"
    ) {
      try {
        await queueMergedPrFollowUp(
          {
            projectId: ref.projectId,
            repo: target.repo.relativePath,
            number: ref.number,
            baseBranch: core.baseRefName,
          },
          {
            start: startGitOperation,
            activities: activityInbox,
            notify: succeeded,
          },
        );
        localUpdateQueued = true;
      } catch (caught) {
        postMergeFailure(
          `PR #${ref.number} merged, but the local branch update could not start`,
          caught,
        );
      }
    }

    if (!localUpdateQueued) succeeded();
    invalidateGit(ref.projectId);
    try {
      // Refreshes the shared snapshot and every open tab's visible sections.
      const views = openViews(ref);
      await (views.length > 0
        ? Promise.all(views.map((view) => refreshCurrentPr(view)))
        : refreshPrSnapshot(ref.projectId, ref.repo, ref.number));
    } catch (caught) {
      postMergeFailure(
        `PR #${ref.number} merged, but Git state could not refresh`,
        caught,
      );
    }
  } finally {
    merging.delete(key);
  }
}
