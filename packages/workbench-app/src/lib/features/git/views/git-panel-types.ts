import type { Activity } from "@nervekit/contracts/activity";
import type { GitPrFilterConfig, GitPrQuickFilter } from "../pr-filters";
import type { GitPullRequestsOverview } from "../state/pr-panel-sources.svelte";
import type { PrMergeFollowUp, PrMergeInfo } from "./github-pr-types";
import type {
  GitBranchSummary,
  GitChangeArea,
  GitFileChange,
  GithubPr,
  GithubPrCore,
  GithubPrHeadsResponse,
  GithubPrMergeMethod,
  GithubStatusResponse,
  GitRepoSummary,
  GitProjectReadError,
  GitStashEntry,
} from "@nervekit/contracts/git";

export type { FeatureCapability } from "$lib/domain/capabilities/feature-capability";
import type { FeatureCapability } from "$lib/domain/capabilities/feature-capability";

export type FileMutation = {
  readonly path: string;
  readonly action: "stage" | "unstage" | "discard";
};

export type ScopedFileMutation = {
  readonly action: "stage" | "unstage" | "discard";
  readonly area: GitChangeArea;
  readonly path?: string;
};

export type StashMutation =
  | {
      readonly action: "create";
      readonly area: GitChangeArea;
      readonly path?: string;
    }
  | {
      readonly action: "apply" | "drop";
      readonly hash: string;
    };

export type GitRemoteOperation =
  | "fetch"
  | "pull"
  | "push"
  | "sync"
  | "switch-base-and-pull";

export interface GitPanelCapabilities {
  readonly refresh: FeatureCapability;
  readonly selectRepository: FeatureCapability;
  readonly branches: FeatureCapability;
  readonly worktrees: FeatureCapability;
  readonly mutateFiles: FeatureCapability;
  readonly bulkMutateFiles: FeatureCapability;
  readonly stashes: FeatureCapability;
  readonly remote: Readonly<Record<GitRemoteOperation, FeatureCapability>>;
  readonly openPullRequest: FeatureCapability;
}

export interface GitChangesModel {
  readonly files: readonly GitFileChange[];
  readonly stagedCount: number;
  readonly unstagedCount: number;
  readonly untrackedCount: number;
}

export interface GitPanelOperationState {
  readonly fetching: boolean;
  readonly pulling: boolean;
  readonly pushing: boolean;
  readonly syncing: boolean;
  readonly switchingBaseAndPulling: boolean;
  readonly switchingBranch?: string;
  readonly deletingBranch?: string;
  readonly creatingBranch: boolean;
  readonly creatingWorktree?: boolean;
  readonly removingWorktree?: boolean;
  readonly fileMutation?: FileMutation;
  readonly bulkMutation?: ScopedFileMutation;
  readonly stashMutation?: StashMutation;
}

/** Branch-picker state for one repository, selected or not. */
export interface GitRepoBranchState {
  readonly repositoryUrl?: string;
  readonly repoSummary?: GitRepoSummary;
  readonly branches: readonly GitBranchSummary[];
  readonly prHeads?: GithubPrHeadsResponse;
  readonly loadingBranches: boolean;
  readonly loadingPrHeads: boolean;
  readonly switchingBranch?: string;
}

export interface GitPanelModel {
  /** Scopes remembered list choices (filter, expansion, selection). */
  readonly projectId?: string;
  readonly activeOperations?: readonly Activity[];
  readonly availability:
    | { readonly available: true }
    | { readonly available: false; readonly message: string };
  readonly emptyMessage?: string;
  readonly repositories: readonly GitRepoSummary[];
  readonly selectedRepository: string;
  readonly repositorySummary?: GitRepoSummary;
  readonly changes?: GitChangesModel;
  readonly branches: readonly GitBranchSummary[];
  readonly collapsedChangeTreeFolders: ReadonlySet<string>;
  readonly stashes: readonly GitStashEntry[];
  readonly github?: GithubStatusResponse;
  readonly pullRequests: readonly GithubPr[];
  readonly prHeads?: GithubPrHeadsResponse;
  readonly currentBranchPr?: GithubPr;
  readonly awaitingPullRequest?: boolean;
  readonly expectedPullRequestUrl?: string;
  /** Project-wide filter menu configuration (drafts, labels, sort). */
  readonly pullRequestFilters: GitPrFilterConfig;
  /** Project-wide quick filter of the Pull requests tab. */
  readonly pullRequestQuickFilter: GitPrQuickFilter;
  /** Every GitHub repository of the project, one entry per `owner/name`. */
  readonly pullRequestsOverview: GitPullRequestsOverview;
  readonly selectedPullRequestNumber?: number;
  readonly initialLoading: boolean;
  readonly cachedError?: string;
  readonly readErrors?: readonly GitProjectReadError[];
  readonly stale?: boolean;
  readonly refreshing: boolean;
  readonly loadingOverview: boolean;
  readonly loadingBranches: boolean;
  readonly loadingPullRequests: boolean;
  readonly loadingPrHeads: boolean;
  readonly pullRequestError?: string;
  readonly operations: GitPanelOperationState;
  readonly capabilities: GitPanelCapabilities;
  /** The failed remote operation to surface for a repository, if it is still the latest. */
  readonly lastRemoteFailure?: (repository: string) => Activity | undefined;
  /** The pull request of a worktree's current branch, for any repository. */
  readonly branchPullRequest?: (repository: string) => GithubPr | undefined;
  /** Where a pull request's head branch is checked out across `repository`'s worktrees. */
  readonly pullRequestCheckout?: (
    repository: string,
    headRefName: string,
  ) => "primary" | "linked" | undefined;
  /** A merge of the pull request is in flight. */
  readonly mergingPullRequest?: (repository: string, number: number) => boolean;
  /** Per-repository branch state so every repo can show and switch branches. */
  readonly repoBranchState: (repository: string) => GitRepoBranchState;
}

export interface GitPanelActions {
  readonly runBulkRemoteOperation?: (
    kind: "fetch" | "pull" | "switch-base-and-pull",
  ) => void | Promise<void>;
  /** Retry or dismiss an Activity entry (the failed-operation alert). */
  readonly retryOperation?: (operationId: string) => void | Promise<void>;
  readonly dismissOperation?: (operationId: string) => void | Promise<void>;
  readonly cancelOperation?: (operationId: string) => void | Promise<void>;
  readonly refreshAll: () => void | Promise<void>;
  readonly refreshRepository: (repository: string) => void | Promise<void>;
  readonly loadStashes: (
    repository: string,
  ) => Promise<readonly GitStashEntry[] | undefined>;
  readonly refreshBranches: (repository: string) => void | Promise<void>;
  readonly expectPullRequest?: (
    repository: string,
    branch: string,
    url: string,
  ) => void;
  readonly loadPullRequestBadges: (repository: string) => void | Promise<void>;
  readonly refreshPullRequests: (repository: string) => void | Promise<void>;
  readonly configurePullRequests: (
    filters: GitPrFilterConfig,
  ) => void | Promise<void>;
  readonly resetPullRequestConfig: () => void | Promise<void>;
  readonly setPullRequestQuickFilter: (
    quick: GitPrQuickFilter,
  ) => void | Promise<void>;
  readonly selectRepository: (repository: string) => void | Promise<void>;
  /** A branch row was hovered or focused: it may be selected soon (the server warms it). */
  readonly hintRepository?: (repository: string) => void;
  readonly createBranch: (
    repository: string,
    name: string,
  ) => boolean | void | Promise<boolean | void>;
  readonly switchBranch: (
    repository: string,
    branch: GitBranchSummary,
  ) => boolean | void | Promise<boolean | void>;
  readonly deleteBranch: (
    repository: string,
    branch: GitBranchSummary,
  ) => boolean | void | Promise<boolean | void>;
  /** Creates a linked worktree for `branch`; resolves true once it exists. */
  readonly createWorktree: (
    repository: string,
    branch: string,
    id?: string,
  ) => boolean | Promise<boolean>;
  readonly removeWorktree: (
    repository: string,
    options: { force: boolean; deleteBranch: boolean },
  ) => boolean | Promise<boolean>;
  readonly openDiff: (
    repository: string,
    file: GitFileChange,
    area: GitChangeArea,
  ) => void | Promise<void>;
  /** Opens the changed file's working-tree copy in a file tab. */
  readonly openFile: (
    repository: string,
    file: GitFileChange,
  ) => void | Promise<void>;
  readonly mutateFile: (
    repository: string,
    file: GitFileChange,
    action: FileMutation["action"],
  ) => void | Promise<void>;
  readonly mutateFileScope: (
    repository: string,
    area: GitChangeArea,
    action: ScopedFileMutation["action"],
    path?: string,
  ) => void | Promise<void>;
  readonly createStash: (
    repository: string,
    area: GitChangeArea,
    path?: string,
  ) => void | Promise<void>;
  readonly setChangeTreeFolderExpanded: (
    repository: string,
    key: string,
    expanded: boolean,
  ) => void | Promise<void>;
  readonly applyStash: (
    repository: string,
    stash: GitStashEntry,
  ) => void | Promise<void>;
  readonly dropStash: (
    repository: string,
    stash: GitStashEntry,
  ) => void | Promise<void>;
  readonly runRemoteOperation: (
    repository: string,
    operation: GitRemoteOperation,
  ) => void | Promise<void>;
  readonly selectPullRequest: (
    number: number | undefined,
  ) => void | Promise<void>;
  readonly openPullRequest: (
    repository: string,
    number: number,
  ) => void | Promise<void>;
  /** Checks out the pull request's head branch in the primary worktree of `repository`. */
  readonly checkoutPullRequest?: (
    repository: string,
    number: number,
  ) => void | Promise<void>;
  /** Loads what merging needs; rejects when GitHub cannot answer. */
  readonly loadPullRequestMerge?: (
    repository: string,
    number: number,
  ) => Promise<PrMergeInfo>;
  readonly mergePullRequest?: (
    repository: string,
    core: GithubPrCore,
    method: GithubPrMergeMethod,
    followUp: PrMergeFollowUp,
  ) => void | Promise<void>;
}

export {
  disabledCapability,
  enabledCapability,
} from "$lib/domain/capabilities/feature-capability";
