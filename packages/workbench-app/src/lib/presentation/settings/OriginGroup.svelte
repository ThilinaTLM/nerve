<!--
  One origin group: caption (origin icon, name, count) above the card with a hover
  tooltip saying where the group comes from. With a project open the layer column
  labels sit at the right of the caption line, over the rows' LayerSwitches; a
  project-only group shows none (its caption names the project). Order groups
  Project, User, other sources, Built-in. An empty group is hidden unless
  `emptyText` is given (the user can add to it).
-->
<script lang="ts">
import {
  PageEmptyState,
  PageList,
} from "@nervekit/ui-kit/components/composites/page";
import Blocks from "@lucide/svelte/icons/blocks";
import BriefcaseBusiness from "@lucide/svelte/icons/briefcase-business";
import UserIcon from "@lucide/svelte/icons/circle-user";
import AgentBrowserMark from "../brand/AgentBrowserMark.svelte";
import BrowserValetMark from "../brand/BrowserValetMark.svelte";
import Package from "@lucide/svelte/icons/package";
import type { Component, Snippet } from "svelte";
import { GroupLabel } from "@nervekit/ui-kit/components/composites/group-label";
import ColumnLabels from "./ColumnLabels.svelte";
import HoverTip from "./HoverTip.svelte";
import { originLabel, originTip, type SettingsOrigin } from "./settings-origin";

type Props = {
  origin: SettingsOrigin;
  count?: number;
  /** The open project's name; without one there is no project column. */
  projectName?: string;
  /** Show the column labels (lists with LayerSwitches). */
  layers?: boolean;
  /** The project's settings file is not trusted: its column label carries the lock. */
  locked?: boolean;
  /** Overrides the origin's tooltip copy. */
  note?: string;
  /** Overrides the origin's icon (e.g. Nerve's skill mark for built-in skills). */
  icon?: Component<{ class?: string; "aria-hidden"?: "true" }>;
  /** Rows end with a chevron slot (lists); cards do not. */
  chevron?: boolean;
  /** Wrap children in a PageList; off for card stacks. */
  list?: boolean;
  /** Shown instead of the rows while the group is empty, with its add action. */
  emptyText?: string;
  emptyDescription?: string;
  emptyAction?: Snippet;
  actions?: Snippet;
  children: Snippet;
};

let {
  origin,
  count,
  projectName,
  layers = true,
  locked = false,
  note,
  icon: iconOverride,
  chevron = true,
  list = true,
  emptyText,
  emptyDescription,
  emptyAction,
  actions,
  children,
}: Props = $props();

const label = $derived(originLabel(origin));
const tip = $derived(note ?? originTip(origin, projectName));
const showLabels = $derived(layers && origin.kind !== "project" && count !== 0);
const originIcon = $derived(
  origin.kind === "project"
    ? BriefcaseBusiness
    : origin.kind === "user"
      ? UserIcon
      : origin.kind === "builtin"
        ? Package
        : origin.kind === "agent-browser"
          ? AgentBrowserMark
          : origin.kind === "browser-valet"
            ? BrowserValetMark
            : Blocks,
);
const icon = $derived(iconOverride ?? originIcon);
</script>

{#if count !== 0 || emptyText}
  <section class="grid gap-1.5">
    <div class="flex min-h-6 items-end gap-2 pr-[calc(--spacing(3)+1px)] pl-1">
      <div class="flex min-w-0 flex-1 items-center gap-1">
        <HoverTip {tip}><GroupLabel {label} {count} {icon} /></HoverTip>
        {#if actions}{@render actions()}{/if}
      </div>
      {#if showLabels && projectName}
        <ColumnLabels {projectName} {chevron} {locked} />
      {/if}
    </div>
    {#if count === 0 && emptyText}
      <PageEmptyState
        variant="card"
        title={emptyText}
        description={emptyDescription}
        actions={emptyAction}
      />
    {:else if list}
      <PageList ariaLabel={label}>
        {@render children()}
      </PageList>
    {:else}
      <div class="grid gap-3">{@render children()}</div>
    {/if}
  </section>
{/if}
