<!--
  An `agent.json` on a layered page: unavailable (repair), or waiting for
  review or declined (decided here: Trust opens the review dialog, Decline and
  Revoke decide on the bytes shown). The user's document names no trust state:
  it comes from the file's review and the attention model. The project's file locks its column; the
  user's file keeps its last trusted version in effect. General also shows a
  trusted project file, with Revoke; other pages only while it is not.
-->
<script lang="ts">
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import type {
  AgentScope,
  GetAgentConfigurationResult,
} from "@nervekit/contracts/agent-configuration";
import type { ConfigurationReviewTarget } from "@nervekit/contracts/configuration";
import {
  onConfigurationDecision,
  openConfigurationReview,
} from "$lib/application/configuration-review/configuration-review-queue.svelte";
import { configurationAttention } from "$lib/application/configuration-attention/configuration-attention-state.svelte";
import { untrack } from "svelte";
import { userFileTrust } from "./user-file-trust";
import ConfigurationReviewCallout from "$lib/presentation/configuration-review/ConfigurationReviewCallout.svelte";
import ProjectCapabilityTrustAction from "./ProjectCapabilityTrustAction.svelte";
import { useItemReview } from "../review/item-review.svelte";
let {
  document,
  scope,
  onReload,
  showTrusted = false,
}: {
  document?: GetAgentConfigurationResult;
  scope?: AgentScope;
  onReload: () => void | Promise<void>;
  /** Also show the trusted file, with Revoke (General only). */
  showTrusted?: boolean;
} = $props();
const fileScope = $derived(
  document?.status === "available" ? document.source.scope : scope,
);
const user = $derived(fileScope?.scope === "user");
/** The file exists and can have a decision. */
const reviewable = $derived(
  document?.status === "available" &&
    document.source.digest !== "missing" &&
    (user || !!document.trustState),
);
const target = $derived<ConfigurationReviewTarget | undefined>(
  fileScope?.scope === "project"
    ? {
        kind: "agent-preferences",
        scope: "project",
        projectId: fileScope.projectId,
        id: "agent.json",
      }
    : fileScope?.scope === "user"
      ? { kind: "agent-preferences", scope: "user", id: "agent.json" }
      : undefined,
);
const review = useItemReview(() => (reviewable ? target : undefined));
const decision = $derived.by(() => {
  if (!reviewable || document?.status !== "available") return undefined;
  if (!user) return document.trustState;
  return userFileTrust(
    configurationAttention.resources.some(
      (resource) =>
        resource.kind === "agent-preferences" &&
        resource.scope === "user" &&
        resource.state === "needs_review",
    ),
    review.current?.review?.state,
  );
});
// The user's file can change state without its document changing: each read of
// the attention model may follow a change on disk. A new version of the document
// needs a new review too, also before the bell has read it.
$effect(() => {
  if (!user) return;
  void configurationAttention.resources;
  void (document?.status === "available" && document.source.digest);
  const current = review.current;
  untrack(() => void current?.load());
});

// A decision in the review dialog changes the file's state: read it again.
$effect(() =>
  onConfigurationDecision((review) => {
    if (review.target.kind === "agent-preferences") void onReload();
  }),
);
</script>
{#if document?.status === "unavailable"}
  <Callout
    layout="block"
    tone="warning"
    text={`Configuration is unavailable: ${document.diagnostics.map((d) => d.code).join(", ")}. Review and preview a repair, then reload. Dismissal never repairs or grants trust.`}
  >
    {#snippet actions()}<ProjectCapabilityTrustAction
        {document}
        {scope}
        {onReload}
      />{/snippet}
  </Callout>
{:else if decision}
  <ConfigurationReviewCallout
    state={decision}
    subject={user ? "Your agent settings file" : "This project's settings file"}
    effect={user
      ? "the last version you trusted stays in effect, and User controls show it, read-only"
      : "the project uses your settings and its column is locked"}
    changedSinceDecision={review.current?.review?.changedSinceDecision}
    busy={review.current?.busy}
    error={review.current?.notice ?? review.current?.error}
    {showTrusted}
    onTrust={target ? () => openConfigurationReview([target]) : undefined}
    onDecline={() => void review.current?.decline()}
    onRevoke={() => void review.current?.decline()}
  />
{/if}
