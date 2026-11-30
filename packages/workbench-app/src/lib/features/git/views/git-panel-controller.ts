import type {
  GitBranchSummary,
  GitFileChange,
  GithubPrHeadSummary,
  GithubPrHeadsResponse,
  GitChangeArea,
} from "@nervekit/contracts/git";
import type {
  GitPanelActions,
  GitPanelModel,
  GitRemoteOperation,
} from "./git-panel-types.js";
import { relativeTimeLabel } from "@nervekit/ui-kit/display/time";
import {
  panelTreeExpandableIds,
  type PanelTreeNode,
} from "@nervekit/ui-kit/components/composites/panel/panel-tree";

export function gitFileGroups(files: readonly GitFileChange[]): {
  staged: GitFileChange[];
  unstaged: GitFileChange[];
} {
  return {
    staged: files.filter((file) => file.staged),
    unstaged: files.filter((file) => file.untracked || file.worktree !== " "),
  };
}

export function gitFilesInScope(
  files: readonly GitFileChange[],
  area: GitChangeArea,
  path?: string,
): GitFileChange[] {
  const grouped = gitFileGroups(files)[area];
  if (!path) return grouped;
  return grouped.filter(
    (file) => file.path === path || file.path.startsWith(`${path}/`),
  );
}

export function gitPathspecs(files: readonly GitFileChange[]): string[] {
  return [
    ...new Set(
      files.flatMap((file) =>
        file.renamedFrom ? [file.path, file.renamedFrom] : [file.path],
      ),
    ),
  ];
}

export function gitChangeTreeFolderKey(
  area: GitChangeArea,
  path: readonly string[],
): string {
  return `${area}:group:${JSON.stringify(path)}`;
}

export function gitExpandedGroupIds<T>(
  nodes: readonly PanelTreeNode<T>[],
  area: GitChangeArea,
  collapsed: ReadonlySet<string>,
): Set<string> {
  return new Set(
    [...panelTreeExpandableIds(nodes)].filter(
      (id) => !collapsed.has(`${area}:${id}`),
    ),
  );
}

export type GitBranchDialogRow = {
  readonly branch: GitBranchSummary;
  readonly pullRequest?: GithubPrHeadSummary;
  readonly updatedLabel: string;
};

export type GitBranchDialogGroups = {
  readonly all: GitBranchDialogRow[];
  readonly local: GitBranchDialogRow[];
  readonly remote: GitBranchDialogRow[];
};

function branchHeadName(branch: GitBranchSummary): string {
  if (!branch.remote) return branch.name;
  const separator = branch.name.indexOf("/");
  return separator === -1 ? branch.name : branch.name.slice(separator + 1);
}

function branchTimestamp(branch: GitBranchSummary): number {
  if (!branch.updatedAt) return Number.NEGATIVE_INFINITY;
  const timestamp = Date.parse(branch.updatedAt);
  return Number.isNaN(timestamp) ? Number.NEGATIVE_INFINITY : timestamp;
}

/**
 * A light client-side guard so create stays disabled for obviously invalid
 * names; git check-ref-format performs the authoritative validation.
 */
export function isPlausibleBranchName(name: string): boolean {
  const trimmed = name.trim();
  return (
    trimmed.length > 0 &&
    !/\s/.test(trimmed) &&
    !trimmed.startsWith("-") &&
    !trimmed.startsWith("/") &&
    !trimmed.endsWith("/") &&
    !trimmed.includes("..") &&
    // eslint-disable-next-line no-control-regex
    !/[\u0000-\u001f~^:?*[\\]/.test(trimmed)
  );
}

/** Only local branches that are neither checked out nor the base can go. */
export function canDeleteBranch(
  branch: Pick<GitBranchSummary, "name" | "remote" | "current">,
  baseBranch: string | undefined,
): boolean {
  return !branch.remote && !branch.current && branch.name !== baseBranch;
}

export function formatBranchUpdatedLabel(
  updatedAt: string | null,
  now = Date.now(),
): string {
  const age = relativeTimeLabel(updatedAt ?? undefined, { style: "long", now });
  return age ? `Updated ${age}` : "Update time unavailable";
}

export function groupBranchesForDialog(
  branches: readonly GitBranchSummary[],
  filter: string,
  baseBranch?: string,
  prHeads?: GithubPrHeadsResponse,
  now = Date.now(),
): GitBranchDialogGroups {
  const eligiblePrs = new Map<string, GithubPrHeadSummary>();
  if (prHeads) {
    const repository = prHeads.repository.toLocaleLowerCase();
    for (const pr of prHeads.prs) {
      if (pr.headRepository?.toLocaleLowerCase() !== repository) continue;
      if (!eligiblePrs.has(pr.headRefName)) eligiblePrs.set(pr.headRefName, pr);
    }
  }
  const query = filter.trim().toLocaleLowerCase();
  const rows = branches
    .map((branch): GitBranchDialogRow => {
      const pullRequest = eligiblePrs.get(branchHeadName(branch));
      return {
        branch,
        ...(pullRequest ? { pullRequest } : {}),
        updatedLabel: formatBranchUpdatedLabel(branch.updatedAt, now),
      };
    })
    .filter(({ branch, pullRequest }) => {
      if (!query) return true;
      return [
        branch.name,
        branch.upstream ?? "",
        pullRequest ? `#${pullRequest.number}` : "",
      ].some((value) => value.toLocaleLowerCase().includes(query));
    });
  const compare = (left: GitBranchDialogRow, right: GitBranchDialogRow) => {
    if (left.branch.current !== right.branch.current)
      return left.branch.current ? -1 : 1;
    const leftBase =
      !left.branch.remote &&
      baseBranch !== undefined &&
      left.branch.name === baseBranch;
    const rightBase =
      !right.branch.remote &&
      baseBranch !== undefined &&
      right.branch.name === baseBranch;
    if (leftBase !== rightBase) return leftBase ? -1 : 1;
    const recency =
      branchTimestamp(right.branch) - branchTimestamp(left.branch);
    return recency || left.branch.name.localeCompare(right.branch.name);
  };
  return {
    all: [...rows].sort(compare),
    local: rows.filter(({ branch }) => !branch.remote).sort(compare),
    remote: rows.filter(({ branch }) => branch.remote).sort(compare),
  };
}

/**
 * Branch lists are fetched per repository, so each repo's branch picker loads
 * its own on first open. A repository is re-requested when a previous request
 * produced nothing, so an empty or failed load can still recover.
 */
export function shouldLoadRepoBranches(
  requested: ReadonlySet<string>,
  repository: string,
  cachedBranchCount: number,
): boolean {
  if (!requested.has(repository)) return true;
  return cachedBranchCount === 0;
}

/**
 * Wrap host effects with the normalized feature capabilities. Views can call
 * every action without optional callbacks; unsupported actions remain inert.
 */
export function createGitPanelActions(
  model: () => GitPanelModel,
  host: GitPanelActions,
): GitPanelActions {
  const available = () => model().availability.available;
  const pullRequests = () =>
    available() && model().capabilities.openPullRequest.enabled;
  const enabled = (operation: GitRemoteOperation) =>
    available() && model().capabilities.remote[operation].enabled;

  return {
    runBulkRemoteOperation: (kind) => {
      if (enabled(kind)) return host.runBulkRemoteOperation?.(kind);
    },
    cancelOperation: (operationId) => {
      if (
        available() &&
        model().activeOperations?.some(
          (activity) => activity.id === operationId && activity.actions.cancel,
        )
      )
        return host.cancelOperation?.(operationId);
    },
    refreshAll: () => {
      if (available() && model().capabilities.refresh.enabled)
        return host.refreshAll();
    },
    refreshRepository: (repository) => {
      if (available() && model().capabilities.refresh.enabled)
        return host.refreshRepository(repository);
    },
    loadStashes: (repository) => {
      if (available() && model().capabilities.stashes.enabled)
        return host.loadStashes(repository);
      return Promise.resolve(undefined);
    },
    refreshBranches: (repository) => {
      if (available() && model().capabilities.refresh.enabled)
        return host.refreshBranches(repository);
    },
    expectPullRequest: (repository, branch, url) =>
      host.expectPullRequest?.(repository, branch, url),
    loadPullRequestBadges: (repository) => {
      if (available() && model().capabilities.refresh.enabled)
        return host.loadPullRequestBadges(repository);
    },
    refreshPullRequests: (repository) => {
      if (available() && model().capabilities.refresh.enabled)
        return host.refreshPullRequests(repository);
    },
    configurePullRequests: (filters) => {
      if (available()) return host.configurePullRequests(filters);
    },
    resetPullRequestConfig: () => {
      if (available()) return host.resetPullRequestConfig();
    },
    setPullRequestQuickFilter: (quick) => {
      if (available()) return host.setPullRequestQuickFilter(quick);
    },
    selectRepository: (repository) => {
      if (available() && model().capabilities.selectRepository.enabled)
        return host.selectRepository(repository);
    },
    createBranch: (repository, name) => {
      if (available() && model().capabilities.branches.enabled)
        return host.createBranch(repository, name);
      return false;
    },
    switchBranch: (repository, branch) => {
      if (available() && model().capabilities.branches.enabled)
        return host.switchBranch(repository, branch);
      return false;
    },
    deleteBranch: (repository, branch) => {
      if (available() && model().capabilities.branches.enabled)
        return host.deleteBranch(repository, branch);
      return false;
    },
    createWorktree: (repository, branch, id) => {
      if (available() && model().capabilities.worktrees.enabled)
        return host.createWorktree(repository, branch, id);
      return false;
    },
    removeWorktree: (repository, options) => {
      if (available() && model().capabilities.worktrees.enabled)
        return host.removeWorktree(repository, options);
      return false;
    },
    openDiff: (repository, file, area) => {
      if (available()) return host.openDiff(repository, file, area);
    },
    openFile: (repository, file) => {
      if (available()) return host.openFile(repository, file);
    },
    mutateFile: (repository, file, action) => {
      if (available() && model().capabilities.mutateFiles.enabled)
        return host.mutateFile(repository, file, action);
    },
    mutateFileScope: (repository, area, action, path) => {
      if (available() && model().capabilities.bulkMutateFiles.enabled)
        return host.mutateFileScope(repository, area, action, path);
    },
    createStash: (repository, area, path) => {
      if (available() && model().capabilities.stashes.enabled)
        return host.createStash(repository, area, path);
    },
    setChangeTreeFolderExpanded: (repository, key, expanded) => {
      if (available())
        return host.setChangeTreeFolderExpanded(repository, key, expanded);
    },
    applyStash: (repository, stash) => {
      if (available() && model().capabilities.stashes.enabled)
        return host.applyStash(repository, stash);
    },
    dropStash: (repository, stash) => {
      if (available() && model().capabilities.stashes.enabled)
        return host.dropStash(repository, stash);
    },
    runRemoteOperation: (repository, operation) => {
      if (enabled(operation))
        return host.runRemoteOperation(repository, operation);
    },
    selectPullRequest: (number) => {
      if (available()) return host.selectPullRequest(number);
    },
    openPullRequest: (repository, number) => {
      if (pullRequests()) return host.openPullRequest(repository, number);
    },
    checkoutPullRequest: (repository, number) => {
      if (pullRequests()) return host.checkoutPullRequest?.(repository, number);
    },
    loadPullRequestMerge: (repository, number) =>
      host.loadPullRequestMerge
        ? host.loadPullRequestMerge(repository, number)
        : Promise.reject(new Error("Merging is unavailable here.")),
    mergePullRequest: (repository, core, method, followUp) => {
      if (pullRequests())
        return host.mergePullRequest?.(repository, core, method, followUp);
    },
  };
}
