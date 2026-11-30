<script lang="ts">
import type {
  GithubPrCore,
  GithubPrMergeMethod,
} from "@nervekit/contracts/git";
import ConfirmDialog from "@nervekit/ui-kit/components/composites/confirm-dialog";
import type { PrMergeFollowUp } from "../github-pr-types";
import { mergeMethodLabel } from "../pr-pane-helpers";

type Props = {
  open?: boolean;
  core: Pick<
    GithubPrCore,
    "number" | "headRefName" | "baseRefName" | "headRefOid"
  >;
  method?: GithubPrMergeMethod;
  /** The merge bypasses these unmet requirements. */
  bypass?: string;
  /** Where the head branch is checked out: decides the merge follow-up. */
  checkout?: "primary" | "linked";
  onConfirm: (followUp: PrMergeFollowUp) => void;
};

let {
  open = $bindable(false),
  core,
  method,
  bypass,
  checkout,
  onConfirm,
}: Props = $props();

/** Primary checkout: switch it to base. Linked worktree: it is done; remove it. */
const followUp = $derived<PrMergeFollowUp>(
  checkout === "primary"
    ? "switch-base-and-pull"
    : checkout === "linked"
      ? "remove-worktree"
      : "stay",
);
const followUpText = $derived(
  checkout === "primary"
    ? ` The primary action then switches the primary checkout to ${core.baseRefName} and pulls it.`
    : checkout === "linked"
      ? ` The primary action then removes the worktree that has ${core.headRefName} checked out, and deletes the local branch. A worktree with uncommitted changes is kept.`
      : "",
);
const confirmLabel = $derived(
  checkout === "primary"
    ? bypass
      ? "Bypass, merge & update"
      : "Merge & update"
    : checkout === "linked"
      ? bypass
        ? "Bypass, merge & remove worktree"
        : "Merge & remove worktree"
      : bypass
        ? "Bypass and merge"
        : "Confirm merge",
);
</script>

<ConfirmDialog
  bind:open
  title={bypass
    ? `Bypass requirements and merge #${core.number}?`
    : `Merge pull request #${core.number}?`}
  description={`${method ? mergeMethodLabel(method) : "Merge"} will merge ${core.headRefName} into ${core.baseRefName} at head ${core.headRefOid.slice(0, 7)}.${bypass ? ` This bypasses unmet requirements: ${bypass}.` : ""}${followUpText}`}
  {confirmLabel}
  secondaryLabel={checkout ? "Merge only" : undefined}
  confirmVariant={bypass ? "destructive" : "success"}
  onConfirm={() => onConfirm(followUp)}
  onSecondary={() => onConfirm("stay")}
/>
