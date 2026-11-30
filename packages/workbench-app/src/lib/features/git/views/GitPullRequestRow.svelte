<script lang="ts">
import ArrowRightLeft from "@lucide/svelte/icons/arrow-right-left";
import Check from "@lucide/svelte/icons/check";
import CircleCheck from "@lucide/svelte/icons/circle-check";
import CircleSlash from "@lucide/svelte/icons/circle-slash";
import Copy from "@lucide/svelte/icons/copy";
import ExternalLink from "@lucide/svelte/icons/external-link";
import GitBranch from "@lucide/svelte/icons/git-branch";
import ListChecks from "@lucide/svelte/icons/list-checks";
import PanelRightOpen from "@lucide/svelte/icons/panel-right-open";
import GitMerge from "@lucide/svelte/icons/git-merge";
import GitPullRequest from "@lucide/svelte/icons/git-pull-request";
import GitPullRequestDraft from "@lucide/svelte/icons/git-pull-request-draft";
import Link from "@lucide/svelte/icons/link";
import MessageSquare from "@lucide/svelte/icons/message-square";
import ShieldAlert from "@lucide/svelte/icons/shield-alert";
import X from "@lucide/svelte/icons/x";
import type {
  GithubPr,
  GithubPrCore,
  GithubPrMergeMethod,
} from "@nervekit/contracts/git";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import { Badge } from "@nervekit/ui-kit/components/ui/badge";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import type { ContextMenuItem } from "@nervekit/ui-kit/components/composites/context-menu-list";
import { Spinner } from "@nervekit/ui-kit/components/ui/spinner";
import { notify } from "$lib/application/notifications/notify.svelte";
import { writeClipboardText } from "$lib/platform/clipboard/write-text";
import { ItemSurface } from "@nervekit/ui-kit/components/composites/item-surface";
import { toneTextClass } from "@nervekit/ui-kit/display/status";
import { relativeTimeLabel } from "@nervekit/ui-kit/display/time";
import {
  COMPOSER_REFERENCE_DRAG_MIME,
  serializeComposerReferenceDrag,
} from "$lib/presentation/dnd/composer-reference-drag";
import type { PrMergeFollowUp, PrMergeInfo } from "./github-pr-types";
import {
  checksTone,
  mergeAvailability,
  mergeMethodLabel,
  mergeReadiness,
  stateTone,
} from "./pr-pane-helpers";
import PrMergeConfirmDialog from "./pr/PrMergeConfirmDialog.svelte";
import {
  checksBreakdown,
  checksRunning,
  githubCheckRunOutcome,
} from "./github-pr-checks";

type Props = {
  pr: GithubPr;
  expanded: boolean;
  disabled: boolean;
  checkedOut?: boolean;
  disabledReason?: string;
  /** Where the head branch is checked out: decides the merge follow-up. */
  checkout?: "primary" | "linked";
  /** A merge of this pull request is in flight. */
  merging?: boolean;
  onOpen: () => void;
  onToggleChecks: () => void;
  /** Checks the head branch out in the primary worktree. */
  onCheckout?: () => void;
  /** Loads the head and mergeability the merge menu needs. */
  onLoadMerge?: () => Promise<PrMergeInfo>;
  onMerge?: (
    core: GithubPrCore,
    method: GithubPrMergeMethod,
    followUp: PrMergeFollowUp,
  ) => void;
};

let {
  pr,
  expanded,
  disabled,
  checkedOut = false,
  disabledReason,
  checkout,
  merging = false,
  onOpen,
  onToggleChecks,
  onCheckout,
  onLoadMerge,
  onMerge,
}: Props = $props();

const hasCheckDetails = $derived(pr.checks.runs.length > 0);
// The tone carries the outcome so far; the spinner shows checks still running.
const running = $derived(checksRunning(pr.checks));
const StateIcon = $derived(
  pr.isDraft
    ? GitPullRequestDraft
    : pr.state === "MERGED"
      ? GitMerge
      : pr.state === "CLOSED"
        ? CircleSlash
        : GitPullRequest,
);
/* The state icon carries the tone, so the row needs no extra state badge. */
const stateClass = $derived(toneTextClass[stateTone(pr)]);
const age = $derived(relativeTimeLabel(pr.updatedAt));

async function copy(text: string) {
  try {
    await writeClipboardText(text);
  } catch {
    notify.error("Could not copy to clipboard");
  }
}
const copyLink = () => copy(pr.url);

/** Dragging the card onto the composer mentions the pull request. */
function startComposerDrag(event: DragEvent) {
  const data = event.dataTransfer;
  if (!data) return;
  data.setData(
    COMPOSER_REFERENCE_DRAG_MIME,
    serializeComposerReferenceDrag([
      { type: "pull-request", url: pr.url, number: pr.number, title: pr.title },
    ]),
  );
  data.setData("text/plain", `@${pr.url}`);
  data.effectAllowed = "copy";
}

const isOpen = $derived(pr.state === "OPEN");
/* Like the PR tab: only a branch no worktree holds can be checked out. */
const canCheckout = $derived(
  Boolean(onCheckout) && isOpen && !checkedOut && !checkout,
);
let checkoutOpen = $state(false);

// --- merge ---------------------------------------------------------------
type MergeState =
  | { status: "idle" | "loading" }
  | { status: "loaded"; info: PrMergeInfo }
  | { status: "failed"; message: string };
let mergeState = $state<MergeState>({ status: "idle" });
let mergeRequest = 0;
const canMerge = $derived(
  Boolean(onMerge && onLoadMerge) && isOpen && !pr.isDraft,
);

/** Mergeability is per viewer and changes often: read it when the menu opens. */
async function loadMerge() {
  if (!canMerge || !onLoadMerge) return;
  const request = ++mergeRequest;
  if (mergeState.status !== "loaded") mergeState = { status: "loading" };
  try {
    const info = await onLoadMerge();
    if (request === mergeRequest) mergeState = { status: "loaded", info };
  } catch (caught) {
    if (request === mergeRequest)
      mergeState = {
        status: "failed",
        message: caught instanceof Error ? caught.message : String(caught),
      };
  }
}

const mergeInfo = $derived(
  mergeState.status === "loaded" ? mergeState.info : undefined,
);
const availability = $derived(
  mergeInfo
    ? mergeAvailability(
        mergeReadiness({
          ...mergeInfo.core,
          ...mergeInfo.overview,
          checks: pr.checks,
        }),
      )
    : undefined,
);
const mergeMethods = $derived(
  (["merge", "squash", "rebase"] as const).filter((method) =>
    mergeInfo?.overview.mergeSettings.allowedMethods.includes(method),
  ),
);
const mergeStatus = $derived(
  mergeState.status === "failed"
    ? `Could not check merge status: ${mergeState.message}`
    : !availability
      ? "Checking merge status…"
      : availability.kind === "ready"
        ? undefined
        : availability.reason,
);

let mergeConfirm = $state<{
  core: GithubPrCore;
  method: GithubPrMergeMethod;
  bypass?: string;
}>();
let mergeConfirmOpen = $state(false);

function confirmMerge(method: GithubPrMergeMethod, bypass: boolean) {
  if (!mergeInfo) return;
  mergeConfirm = {
    core: mergeInfo.core,
    method,
    bypass:
      bypass && availability?.kind !== "ready"
        ? availability?.reason
        : undefined,
  };
  mergeConfirmOpen = true;
}

const mergeMenu = $derived<ContextMenuItem>({
  type: "submenu",
  label: merging ? "Merging…" : "Merge",
  icon: GitMerge,
  disabled: merging,
  items: [
    ...(mergeStatus
      ? ([{ type: "label", label: mergeStatus }] satisfies ContextMenuItem[])
      : []),
    ...mergeMethods.map(
      (method): ContextMenuItem => ({
        label: mergeMethodLabel(method),
        disabled: availability?.kind !== "ready",
        movesFocus: true,
        onSelect: () => confirmMerge(method, false),
      }),
    ),
    ...(availability && availability.kind !== "ready" && availability.bypassable
      ? mergeMethods.length > 0
        ? ([
            { type: "separator" },
            {
              label: "Merge without waiting for requirements",
              icon: ShieldAlert,
              destructive: true,
              movesFocus: true,
              onSelect: () => confirmMerge(mergeMethods[0]!, true),
            },
          ] satisfies ContextMenuItem[])
        : []
      : []),
  ],
});

const menuItems = $derived<ContextMenuItem[]>([
  {
    label: "Open pull request",
    icon: PanelRightOpen,
    disabled,
    onSelect: onOpen,
  },
  {
    label: "Open on GitHub",
    icon: ExternalLink,
    onSelect: () => window.open(pr.url, "_blank", "noreferrer"),
  },
  ...(canCheckout || canMerge
    ? ([
        { type: "separator" },
        ...(canCheckout
          ? ([
              {
                label: "Check out branch",
                icon: ArrowRightLeft,
                disabled,
                movesFocus: true,
                onSelect: () => (checkoutOpen = true),
              },
            ] satisfies ContextMenuItem[])
          : []),
        ...(canMerge ? [mergeMenu] : []),
      ] satisfies ContextMenuItem[])
    : []),
  { type: "separator" },
  { label: "Copy link", icon: Link, onSelect: () => void copyLink() },
  {
    label: "Copy branch name",
    icon: GitBranch,
    onSelect: () => void copy(pr.headRefName),
  },
  {
    label: "Copy title",
    icon: Copy,
    onSelect: () => void copy(pr.title),
  },
  ...(hasCheckDetails
    ? ([
        { type: "separator" },
        {
          label: expanded ? "Hide check details" : "Show check details",
          icon: ListChecks,
          onSelect: onToggleChecks,
        },
      ] satisfies ContextMenuItem[])
    : []),
]);
</script>

<ItemSurface
  role="listitem"
  hover="default"
  {menuItems}
  onMenuOpenChange={(open) => {
    if (open) void loadMerge();
  }}
  ondragstart={startComposerDrag}
  class="group flex-col gap-1 px-2.5 py-2 text-ui leading-tight"
  onclick={disabled ? undefined : onOpen}
>
  <!-- Header line: identity and actions, so the title below keeps full width. -->
  <div class="flex min-w-0 items-center gap-1.5">
    <StateIcon
      class={`size-3.5 shrink-0 ${stateClass}`}
      aria-label={pr.isDraft ? "Draft pull request" : pr.state.toLowerCase()}
    />
    <span class="shrink-0 font-mono text-foreground">#{pr.number}</span>
    <span class="min-w-0 shrink truncate text-muted-foreground">
      {pr.author ?? "unknown"}{age ? ` · ${age}` : ""}
    </span>
    {#if checkedOut}
      <span
        class="inline-flex shrink-0 text-foreground"
        role="img"
        aria-label="Checked out locally"
        title="Checked out locally"
      >
        <CircleCheck class="size-3.5" aria-hidden="true" />
      </span>
    {/if}
    <!-- Metadata stays left-aligned; only the actions hug the right edge. -->
    <span class="min-w-0 flex-1"></span>
    <span class="flex shrink-0 items-center">
      <Button
        size="icon-sm"
        variant="ghost"
        title="Copy pull request link"
        aria-label={`Copy link to PR #${pr.number}`}
        onclick={(event: MouseEvent) => {
          event.stopPropagation();
          void copyLink();
        }}
      >
        <Link aria-hidden="true" />
      </Button>
      <Button
        size="icon-sm"
        variant="ghost"
        href={pr.url}
        target="_blank"
        rel="noreferrer"
        title="Open on GitHub"
        aria-label={`Open PR #${pr.number} on GitHub`}
        onclick={(event: MouseEvent) => event.stopPropagation()}
      >
        <ExternalLink aria-hidden="true" />
      </Button>
    </span>
  </div>

  <button
    type="button"
    {disabled}
    title={disabled
      ? disabledReason
      : `${pr.title} · ${pr.baseRefName} ← ${pr.headRefName}`}
    class="cursor-pointer rounded-sm text-left focus-visible:ring-3 focus-visible:ring-focus focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
    onclick={(event) => {
      event.stopPropagation();
      onOpen();
    }}
  >
    <span class="line-clamp-2 break-words text-foreground">{pr.title}</span>
  </button>

  <div class="flex min-w-0 items-center gap-2">
    <button
      type="button"
      disabled={!hasCheckDetails}
      aria-expanded={hasCheckDetails ? expanded : undefined}
      title={hasCheckDetails
        ? `${checksBreakdown(pr.checks)} · ${expanded ? "Collapse" : "Expand"} check details`
        : "No check details"}
      class="shrink-0 rounded-sm focus-visible:ring-3 focus-visible:ring-focus focus-visible:outline-none disabled:pointer-events-none"
      onclick={(event) => {
        event.stopPropagation();
        onToggleChecks();
      }}
    >
      <Badge variant={checksTone(pr.checks)}>
        {#if running}
          <Spinner class="size-3" />
        {:else if pr.checks.status === "passing"}
          <Check class="size-3" aria-hidden="true" />
        {:else if pr.checks.status === "failing"}
          <X class="size-3" aria-hidden="true" />
        {/if}
        {pr.checks.status === "none"
          ? "no checks"
          : `${pr.checks.passed}/${pr.checks.total}`}
      </Badge>
    </button>

    {#if pr.commentCount > 0}
      <span
        class="flex shrink-0 items-center gap-1 text-muted-foreground"
        title={`${pr.commentCount} comments`}
      >
        <MessageSquare class="size-3" aria-hidden="true" />
        {pr.commentCount}
      </span>
    {/if}

    <span class="min-w-0 flex-1"></span>

    <span
      class="shrink-0 font-mono text-caption tabular-nums"
      title={`${pr.additions} additions, ${pr.deletions} deletions`}
    >
      <span class="text-success">+{pr.additions}</span>
      <span class="text-destructive">−{pr.deletions}</span>
    </span>
  </div>

  {#if expanded && hasCheckDetails}
    <div class="mt-0.5 flex flex-col gap-0.5">
      {#each pr.checks.runs as run, index (`${run.name}:${index}`)}
        {@const outcome = githubCheckRunOutcome(run.status)}
        <div class="flex min-w-0 items-center gap-1.5 pl-1 text-ui">
          <span class="min-w-0 flex-1 truncate text-muted-foreground"
            >{run.name}</span
          >
          <span
            class="flex size-4 shrink-0 items-center justify-center"
            title={run.status}
          >
            {#if outcome === "passed"}
              <Check class="size-3 text-success" aria-hidden="true" />
            {:else if outcome === "failed"}
              <X class="size-3 text-destructive" aria-hidden="true" />
            {:else}
              <Spinner class="size-3 text-warning" />
            {/if}
            <span class="sr-only">{run.status}</span>
          </span>
        </div>
      {/each}
    </div>
  {/if}
</ItemSurface>

<ConfirmDialog
  bind:open={checkoutOpen}
  title={`Check out PR #${pr.number}?`}
  description={`This switches the primary worktree to ${pr.headRefName}. Uncommitted changes stay in the working tree.`}
  confirmLabel="Check out branch"
  onConfirm={() => onCheckout?.()}
/>

{#if mergeConfirm}
  {@const pending = mergeConfirm}
  <PrMergeConfirmDialog
    bind:open={mergeConfirmOpen}
    core={pending.core}
    method={pending.method}
    bypass={pending.bypass}
    {checkout}
    onConfirm={(followUp) => onMerge?.(pending.core, pending.method, followUp)}
  />
{/if}
