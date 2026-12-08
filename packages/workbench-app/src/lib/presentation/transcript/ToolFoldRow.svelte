<script lang="ts">
import ChevronRight from "@lucide/svelte/icons/chevron-right";
import Layers from "@lucide/svelte/icons/layers";
import { HeightFollow } from "@nervekit/ui-kit/components/composites/height-follow";
import * as Tooltip from "@nervekit/ui-kit/components/ui/tooltip";
import { untrack } from "svelte";
import { cubicOut } from "svelte/easing";
import { prefersReducedMotion } from "svelte/motion";
import { SvelteMap } from "svelte/reactivity";
import ToolCallCard from "../tools/ToolCallCard.svelte";
import {
  formatDuration,
  formatElapsed,
} from "../tools/views/tool-presentation-helpers";
import type { ConversationMenuBuilders } from "../conversations/conversation-view-contracts";
import ThinkingGroup from "./ThinkingGroup.svelte";
import TranscriptContextMenu from "./TranscriptContextMenu.svelte";
import { previewToolFold, summarizeToolFold } from "./tool-fold";
import {
  thinkingMenuTarget,
  type ToolFoldNode,
} from "./transcript-presentation";

type FoldMember = ToolFoldNode["items"][number];

type Props = {
  node: ToolFoldNode;
  /** Whether the group's calls are listed (groups of two or more calls). */
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Whether a member (call or reasoning) shows its body. */
  isItemOpen: (key: string) => boolean;
  onItemOpenChange: (key: string, open: boolean) => void;
  cwd?: string;
  onOpenFile?: (path: string, line?: number) => void;
  onOpenTask?: (taskId: string) => void;
  /** A member being taken in right now: it joins shrinking out of view. */
  absorbing?: string;
  transcriptMenu: ConversationMenuBuilders["transcriptMenu"];
};

let {
  node,
  open,
  onOpenChange,
  isItemOpen,
  onItemOpenChange,
  cwd,
  onOpenFile,
  onOpenTask,
  absorbing,
  transcriptMenu,
}: Props = $props();

const summary = $derived(summarizeToolFold(node));
const groupCalls = $derived(
  node.items.flatMap((item) =>
    item.kind === "tool" && item.toolCall ? [item.toolCall] : [],
  ),
);
const lastAnchor = $derived(
  node.items.findLast((item) => item.kind === "tool")?.anchorEntryId,
);
// A lone call (with its reasoning) is shorter as itself than as a group.
const grouped = $derived(summary.tools > 1);
const duration = $derived(
  summary.durationMs < 1000
    ? formatDuration(summary.durationMs)
    : formatElapsed(summary.durationMs),
);

// Height follows content only around a toggle; idle rows resize instantly.
// The group animates when it opens or closes, each member when it does, so
// the rows below a member slide instead of jumping.
const MOTION_LINGER_MS = 600;
const animating = new SvelteMap<string, ReturnType<typeof setTimeout>>();
function animate(key: string): void {
  clearTimeout(animating.get(key));
  animating.set(
    key,
    setTimeout(() => animating.delete(key), MOTION_LINGER_MS),
  );
}
$effect(() => () => {
  for (const timer of animating.values()) clearTimeout(timer);
});

// A member taken in from the recent window first shows as it just was (the
// full card or reasoning, in the same place), then a frame later shrinks and
// fades away under the group header or its own one-line header, so the rows
// below slide up instead of jumping.
const joining = $derived(
  absorbing && node.items.some((item) => item.key === absorbing)
    ? absorbing
    : undefined,
);
let joined = $state<string>();
const leaving = $derived(joining && joining !== joined ? joining : undefined);
$effect(() => {
  const key = joining;
  if (!key) return;
  let frame = requestAnimationFrame(() => {
    frame = requestAnimationFrame(() => {
      joined = key;
    });
  });
  return () => cancelAnimationFrame(frame);
});

function absorbOut(element: HTMLElement) {
  const height = element.offsetHeight;
  return {
    duration: prefersReducedMotion.current ? 0 : 320,
    easing: cubicOut,
    css: (t: number) =>
      `overflow: hidden; height: ${t * height}px; opacity: ${t * t};`,
  };
}

/** The joining member's one-line header grows in as its card leaves. */
function absorbIn(element: HTMLElement, key: string) {
  const height = element.offsetHeight;
  return {
    duration: key === joining && !prefersReducedMotion.current ? 320 : 0,
    easing: cubicOut,
    css: (t: number) =>
      `overflow: hidden; height: ${t * height}px; opacity: ${t};`,
  };
}

// Other changes in membership (a group opened while calls join) still glide.
let memberCount = 0;
$effect(() => {
  const count = node.items.length;
  if (memberCount && count !== memberCount && !untrack(() => joining)) {
    animate(node.key);
  }
  memberCount = count;
});

function toggleGroup(): void {
  animate(node.key);
  onOpenChange(!open);
}

function setItemOpen(key: string, next: boolean): void {
  animate(key);
  onItemOpenChange(key, next);
}
</script>

{#snippet member(item: FoldMember, collapsed: boolean)}
  {#if item.kind === "tool"}
    <TranscriptContextMenu
      target={item.toolCall
        ? {
            kind: "tool",
            anchorEntryId: item.anchorEntryId,
            toolCall: item.toolCall,
          }
        : { kind: "tool_draft", toolName: "tool" }}
      menu={transcriptMenu}
      triggerClass="block min-w-0 select-text"
    >
      <ToolCallCard
        toolCall={item.toolCall}
        {cwd}
        {collapsed}
        onCollapsedChange={(next) => setItemOpen(item.key, !next)}
        {onOpenFile}
        {onOpenTask}
      />
    </TranscriptContextMenu>
  {:else}
    {@const target = thinkingMenuTarget(item)}
    {#if target}
      <TranscriptContextMenu
        {target}
        menu={transcriptMenu}
        triggerClass="block min-w-0 select-text"
      >
        <ThinkingGroup
          items={item.items.map((thought) => thought.item)}
          {collapsed}
          onCollapsedChange={(next) => setItemOpen(item.key, !next)}
        />
      </TranscriptContextMenu>
    {/if}
  {/if}
{/snippet}

{#snippet leavingMember(item: FoldMember)}
  <div out:absorbOut|global>
    {#if item.kind === "tool"}
      <ToolCallCard toolCall={item.toolCall} {cwd} />
    {:else}
      <ThinkingGroup items={item.items.map((thought) => thought.item)} />
    {/if}
  </div>
{/snippet}

{#snippet members()}
  {#each node.items as item (item.key)}
    <HeightFollow active={animating.has(item.key)}>
      {#if leaving === item.key}
        {@render leavingMember(item)}
      {:else}
        <div in:absorbIn={item.key}>
          {@render member(item, !isItemOpen(item.key))}
        </div>
      {/if}
    </HeightFollow>
  {/each}
{/snippet}

<!-- Spaced like a tool card, so a fold never touches the rows beside it. -->
<HeightFollow active={animating.has(node.key)}>
  <div class="py-1.5" data-tool-fold={node.key}>
    {#if grouped}
      {@const preview = previewToolFold(node)}
      <TranscriptContextMenu
        target={{
          kind: "tool_group",
          calls: groupCalls,
          anchorEntryId: lastAnchor,
          open,
          onToggle: toggleGroup,
        }}
        menu={transcriptMenu}
        triggerClass="block min-w-0"
      >
        <div class="py-0.5">
          <Tooltip.Provider delayDuration={400}>
            <Tooltip.Root>
              <!-- Reads like a card header: icon column, label, quiet facts. -->
              <Tooltip.Trigger
                class="group -mx-1 flex w-[calc(100%+0.5rem)] min-w-0 items-center gap-1.5 rounded-sm px-1 py-0.5 text-left text-ui leading-6 hover:bg-hover"
                aria-expanded={open}
                onclick={toggleGroup}
              >
                <Layers
                  size={14}
                  aria-hidden="true"
                  class={`shrink-0 ${summary.failures ? "text-warning" : "text-muted-foreground"}`}
                />
                <span class="font-medium text-foreground tabular-nums"
                  >{summary.tools} tool calls</span
                >
                <span class="text-muted-foreground tabular-nums"
                  >· {duration}</span
                >
                {#if summary.failures}
                  <span class="text-warning">· {summary.failures} failed</span>
                {/if}
                <span class="flex-1"></span>
                <ChevronRight
                  size={14}
                  aria-hidden="true"
                  class="invisible shrink-0 text-muted-foreground transition-transform group-hover:visible group-aria-expanded:visible group-aria-expanded:rotate-90"
                />
              </Tooltip.Trigger>
              {#if preview.edited.length || preview.commands.length || preview.others.length}
                <Tooltip.Content
                  side="top"
                  align="start"
                  sideOffset={4}
                  class="max-w-sm flex-col items-stretch gap-1.5 py-2"
                >
                  {#if preview.edited.length}
                    <div class="grid gap-0.5">
                      <span class="text-caption text-muted-foreground"
                        >Edited</span
                      >
                      {#each preview.edited.slice(0, 5) as file (file.path)}
                        <span class="flex min-w-0 items-baseline gap-2">
                          <span class="min-w-0 flex-1 truncate font-mono"
                            >{file.name}</span
                          >
                          {#if file.created}
                            <span class="text-success">new</span>
                          {/if}
                          {#if file.added}
                            <span class="font-mono text-success"
                              >+{file.added}</span
                            >
                          {/if}
                          {#if file.removed}
                            <span class="font-mono text-destructive"
                              >−{file.removed}</span
                            >
                          {/if}
                        </span>
                      {/each}
                      {#if preview.edited.length > 5}
                        <span class="text-muted-foreground"
                          >and {preview.edited.length - 5} more</span
                        >
                      {/if}
                    </div>
                  {/if}
                  {#if preview.commands.length}
                    <div class="grid gap-0.5">
                      <span class="text-caption text-muted-foreground">Ran</span
                      >
                      {#each preview.commands.slice(0, 3) as command, index (index)}
                        <span class="truncate font-mono">{command}</span>
                      {/each}
                    </div>
                  {/if}
                  {#if preview.others.length}
                    <span class="text-muted-foreground"
                      >{preview.others.join(" · ")}</span
                    >
                  {/if}
                </Tooltip.Content>
              {/if}
            </Tooltip.Root>
          </Tooltip.Provider>
        </div>
      </TranscriptContextMenu>
      {#if open}
        <div class="pb-1">{@render members()}</div>
      {:else if leaving}
        {@const item = node.items.find((member) => member.key === leaving)}
        {#if item}{@render leavingMember(item)}{/if}
      {/if}
    {:else}
      {@render members()}
    {/if}
  </div>
</HeightFollow>
