<script lang="ts">
import type { StatusTone } from "@nervekit/ui-kit/display/status";
import type { Snippet } from "svelte";
import type { ConversationMotionProfile } from "../transcript/conversation-motion-budget";

import type {
  CardAction,
  CardGlyph,
  MetaItem,
  PrimaryArg,
} from "./card-presentation";
import CardFooter from "./CardFooter.svelte";
import CardHeader from "./CardHeader.svelte";
import ChevronRight from "@lucide/svelte/icons/chevron-right";
import LifecycleFrame from "./LifecycleFrame.svelte";

type Props = {
  status?: string;
  draftPhase?: "drafting" | "prepared";
  dotTone: StatusTone;
  dotPulse?: boolean;
  /** Named glyph override (notices, handed-off work). */
  glyph?: CardGlyph;
  /** Accessible description of the card state. */
  statusLabel?: string;
  badge: string;
  arg?: PrimaryArg;
  /** While drafting without an argument, show a skeleton in its slot. */
  argPending?: boolean;
  error?: string;
  meta?: MetaItem[];
  /** Right-aligned footer pills, e.g. "Open task" then "View details". */
  cardActions?: CardAction[];
  /** Transient footer controls (Approve/Deny, Send/Dismiss). */
  actions?: Snippet;
  footer?: boolean;
  bodyVisible?: boolean;
  layoutRevision?: string;
  /** Motion profile claimed by the latest lifecycle milestone. */
  motionProfile?: ConversationMotionProfile;
  /** Set the header (name and argument) in monospace, for tool calls. */
  monoHeader?: boolean;
  onOpenFile?: (path: string, line?: number) => void;
  /**
   * Header-only state of a collapsible card. Set with `onCollapsedChange`:
   * the header then toggles the card and the body is not rendered while
   * collapsed.
   */
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
  children?: Snippet;
};
let {
  status,
  draftPhase,
  dotTone,
  dotPulse = false,
  glyph,
  statusLabel: statusLabelOverride,
  badge,
  arg,
  argPending = false,
  error,
  meta = [],
  cardActions = [],
  actions,
  footer = true,
  bodyVisible = false,
  layoutRevision = "static",
  motionProfile = $bindable("standard"),
  monoHeader = false,
  onOpenFile,
  collapsed = false,
  onCollapsedChange,
  children,
}: Props = $props();

const collapsible = $derived(Boolean(onCollapsedChange));
const showBody = $derived(!(collapsible && collapsed));

const lifecycle = $derived.by<
  "queued" | "running" | "complete" | "error" | "idle"
>(() => {
  if (draftPhase) return "running";
  switch (status) {
    case "committed":
      return "queued";
    case "waiting":
    case "running":
      return "running";
    case "completed":
      return "complete";
    case "failed":
    case "denied":
      return "error";
    case "cancelled":
      return "idle";
    default:
      return "idle";
  }
});
const toolStatusLabel = $derived.by(() => {
  if (draftPhase) return "Preparing tool call";
  switch (status) {
    case "waiting":
      return "Needs approval";
    case "committed":
      return "Approved · queued";
    case "running":
      return "Executing tool call";
    case "completed":
      return "Tool call completed";
    case "denied":
      return "Tool call denied";
    case "failed":
      return "Tool call failed";
    case "cancelled":
      return "Tool call cancelled";
    default:
      return "Tool call status";
  }
});
const statusLabel = $derived(statusLabelOverride ?? toolStatusLabel);
const footerVisible = $derived(
  footer && (meta.length > 0 || cardActions.length > 0 || Boolean(actions)),
);
const activityVisible = $derived(
  showBody && (Boolean(error) || bodyVisible || footerVisible),
);
</script>

{#snippet header()}
  <CardHeader
    {dotTone}
    {dotPulse}
    waitingForUser={status === "waiting"}
    {statusLabel}
    {glyph}
    {badge}
    {arg}
    argPending={argPending && draftPhase === "drafting"}
    mono={monoHeader}
    singleLine={collapsible && collapsed}
    {onOpenFile}
  />
{/snippet}

<LifecycleFrame revision={layoutRevision} bind:profile={motionProfile}>
  <article
    class={collapsible
      ? collapsed
        ? "w-full"
        : "w-full pb-2"
      : "w-full py-2.5"}
    data-state={draftPhase ?? lifecycle}
  >
    {#if collapsible}
      <!-- The whole header row toggles; the argument link stays clickable above it. -->
      <div
        class="group/toggle relative -mx-1 flex min-w-0 items-start gap-2 rounded-sm px-1 py-0.5 hover:bg-hover"
      >
        <button
          type="button"
          class="absolute inset-0 rounded-sm"
          aria-expanded={!collapsed}
          aria-label={`${collapsed ? "Show" : "Hide"} ${badge} ${arg?.text ?? ""}`.trim()}
          onclick={() => onCollapsedChange?.(!collapsed)}
        ></button>
        <div class="toggle-header pointer-events-none relative min-w-0 flex-1">
          {@render header()}
        </div>
        <ChevronRight
          size={14}
          aria-hidden="true"
          class={`pointer-events-none relative mt-1 shrink-0 text-muted-foreground transition-transform ${collapsed ? "invisible group-hover/toggle:visible" : "rotate-90"}`}
        />
      </div>
    {:else}
      {@render header()}
    {/if}

    <div class={`grid min-w-0 gap-1.5${activityVisible ? " pt-1.5" : ""}`}>
      {#if showBody && error}
        <pre
          class="m-0 whitespace-pre-wrap break-words rounded-sm border border-destructive-strong bg-panel px-2.5 py-2 font-mono text-ui leading-snug text-destructive">{error}</pre>
      {/if}

      {#if showBody && bodyVisible && children}
        <div class="grid min-w-0 gap-1.5">{@render children()}</div>
      {/if}

      {#if showBody && footerVisible}
        <CardFooter {meta} {cardActions} {actions} {onOpenFile} />
      {/if}
    </div>
  </article>
</LifecycleFrame>

<style>
/* Links inside a toggling header (file paths) keep their own click. */
.toggle-header :global(.link) {
  pointer-events: auto;
}
</style>
