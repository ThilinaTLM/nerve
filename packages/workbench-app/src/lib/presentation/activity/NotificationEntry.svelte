<!--
  The one notification entry used across the Notifications popover: list items
  and persistent system notices share tile, type, actions and disclosure.

  Anatomy: an outlined card.
           tile (source icon + status badge, or the status icon) · title · time
           one muted line: context · detail
           progress, actions (the first is outlined), optional disclosure
           disclosed body (grouped content such as steps or conversations)
  Dismiss floats on the card's top-right corner on hover; the time stays.
  `compact` folds an entry to one line (title · context · time).
-->
<script lang="ts" module>
export type NotificationTone =
  | "attention"
  | "failed"
  | "warning"
  | "running"
  | "succeeded"
  | "cancelled"
  | "info";
export type NotificationEntryAction = {
  label: string;
  onSelect: () => void;
  destructive?: boolean;
  disabled?: boolean;
};
</script>

<script lang="ts">
import type { Component, Snippet } from "svelte";
import Ban from "@lucide/svelte/icons/ban";
import BellRing from "@lucide/svelte/icons/bell-ring";
import ChevronRight from "@lucide/svelte/icons/chevron-right";
import CircleAlert from "@lucide/svelte/icons/circle-alert";
import CircleCheck from "@lucide/svelte/icons/circle-check";
import Info from "@lucide/svelte/icons/info";
import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
import X from "@lucide/svelte/icons/x";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import { Progress } from "@nervekit/ui-kit/components/ui/progress";
import { Spinner } from "@nervekit/ui-kit/components/ui/spinner";

let {
  tone,
  icon,
  title,
  titleHint,
  context,
  detail,
  time,
  unread = false,
  progress,
  actions = [],
  onDismiss,
  disclosure,
  expanded = $bindable(false),
  interactive = false,
  highlighted = false,
  compact = false,
  children,
}: {
  tone: NotificationTone;
  /** What the entry is about (git, download, conversation…); the tone becomes a badge on it. Without it the tile shows the tone's icon. */
  icon?: Component;
  title: string;
  /** Tooltip for the title, e.g. the full path of a configuration file. */
  titleHint?: string;
  /** Where it happened. */
  context?: string;
  /** Why it needs attention, e.g. an error message. */
  detail?: string;
  time?: string;
  unread?: boolean;
  /** 0–100 while work is running. */
  progress?: number;
  actions?: NotificationEntryAction[];
  onDismiss?: () => void;
  /** Label of the toggle that reveals `children`, e.g. "3 steps". Without it `children` always show. */
  disclosure?: string;
  expanded?: boolean;
  /** The whole entry is a target (the host handles the click); adds hover feedback. */
  interactive?: boolean;
  /** Warning card for entries that block work until the user answers. */
  highlighted?: boolean;
  /** One line: title · context · time. For settled entries without detail or actions. */
  compact?: boolean;
  children?: Snippet;
} = $props();

const statusIcons = {
  attention: BellRing,
  failed: CircleAlert,
  warning: TriangleAlert,
  succeeded: CircleCheck,
  cancelled: Ban,
  info: Info,
} as const;
const statusTones = {
  attention: "text-warning",
  failed: "text-destructive",
  warning: "text-warning",
  running: "text-muted-foreground",
  succeeded: "text-success",
  cancelled: "text-muted-foreground",
  info: "text-info",
} as const;
/** Problems tint the tile; otherwise it stays neutral and the badge speaks. */
const tileTones = {
  attention: "bg-warning-subtle text-warning",
  failed: "bg-destructive-subtle text-destructive",
  warning: "bg-warning-subtle text-warning",
  running: "bg-muted text-foreground",
  succeeded: "bg-muted text-muted-foreground",
  cancelled: "bg-muted text-muted-foreground",
  info: "bg-info-subtle text-info",
} as const;
const Status = $derived(tone === "running" ? undefined : statusIcons[tone]);
const tileClass = $derived(
  highlighted
    ? "bg-popover text-warning"
    : !icon && tone === "succeeded"
      ? "bg-success-subtle text-success"
      : tileTones[tone],
);
const line = $derived([context, detail].filter(Boolean).join(" · "));
const reveal =
  "pointer-fine:opacity-0 pointer-fine:group-hover/entry:opacity-100 pointer-fine:group-focus-within/entry:opacity-100";
</script>

<div
  class={[
    "group/entry relative grid grid-cols-[1.75rem_minmax(0,1fr)] gap-x-2.5 rounded-lg border px-2 text-left",
    compact ? "items-center py-1.5" : "items-start py-2",
    highlighted
      ? "border-warning-strong bg-warning-subtle"
      : "border-border-subtle",
    interactive && "cursor-pointer",
    interactive && !highlighted && "hover:bg-hover",
  ]}
>
  <span
    class={[
      "relative flex items-center justify-center justify-self-center rounded-md",
      compact ? "size-6" : "size-7",
      tileClass,
    ]}
  >
    {#if icon}
      {@const Icon = icon}
      <Icon class={compact ? "size-3.5" : "size-4"} aria-hidden="true" />
      <!-- A tinted attention tile already says it; other tones get a badge. -->
      {#if tone !== "attention"}
        <span
          class="absolute -right-1 -bottom-1 flex size-3.5 items-center justify-center rounded-full bg-popover {statusTones[
            tone
          ]}"
        >
          {#if Status}<Status
              class="size-3"
              aria-hidden="true"
            />{:else}<Spinner class="size-3" />{/if}
        </span>
      {/if}
    {:else if Status}
      <Status class={compact ? "size-3.5" : "size-4"} aria-hidden="true" />
    {:else}
      <Spinner class={compact ? "size-3.5" : "size-4"} />
    {/if}
    {#if unread}
      <span
        class="absolute -top-0.5 -left-0.5 size-2 rounded-full border border-popover bg-info"
        role="img"
        aria-label="Unread"
      ></span>
    {/if}
  </span>
  <div class="grid min-w-0 grid-cols-1 gap-0.5">
    <div class="flex min-h-5 items-center gap-2">
      <p
        class={[
          "min-w-0 flex-1 truncate text-ui",
          tone === "cancelled" && "text-muted-foreground",
          unread && "font-medium",
        ]}
        title={titleHint ??
          (compact && context ? `${title} · ${context}` : title)}
      >
        {title}{#if compact && context}<span
            class="font-normal text-muted-foreground">&nbsp;· {context}</span
          >{/if}
      </p>
      {#if time}<span
          class="flex-none text-caption tabular-nums text-muted-foreground"
          >{time}</span
        >{/if}
    </div>
    {#if !compact && line}
      <p
        class="line-clamp-2 text-ui break-words text-muted-foreground"
        title={line}
      >
        {line}
      </p>
    {/if}
    {#if progress !== undefined}<Progress class="mt-1" value={progress} />{/if}
    {#if actions.length || disclosure}
      <div class="mt-1 flex flex-wrap items-center gap-1">
        {#each actions as action, index (action.label)}
          <Button
            variant={action.destructive
              ? "destructive"
              : index === 0
                ? "outline"
                : "ghost"}
            size="sm"
            class={!action.destructive && index > 0
              ? "text-muted-foreground hover:text-foreground"
              : undefined}
            disabled={action.disabled}
            onclick={action.onSelect}>{action.label}</Button
          >
        {/each}
        {#if disclosure}
          <Button
            variant="ghost"
            size="sm"
            class="group/disc text-muted-foreground"
            aria-expanded={expanded}
            ariaLabel={`${expanded ? "Hide" : "Show"} ${disclosure}`}
            onclick={() => (expanded = !expanded)}
            ><ChevronRight
              class="transition-transform group-aria-expanded/disc:rotate-90"
              aria-hidden="true"
            />{disclosure}</Button
          >
        {/if}
      </div>
    {/if}
    {#if children && (!disclosure || expanded)}{@render children()}{/if}
  </div>
  {#if onDismiss}
    <!-- Floats on the corner so the time never moves; touch has no hover, so it stays visible. -->
    <Button
      variant="ghost"
      size="icon-sm"
      class="absolute -top-1.5 -right-1.5 z-10 rounded-full border border-border bg-popover text-muted-foreground shadow-sm hover:bg-popover hover:text-foreground {reveal}"
      ariaLabel={`Dismiss ${title}`}
      title="Dismiss"
      onclick={onDismiss}><X aria-hidden="true" /></Button
    >
  {/if}
</div>
