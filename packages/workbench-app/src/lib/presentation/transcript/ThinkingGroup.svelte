<script lang="ts">
import Brain from "@lucide/svelte/icons/brain";
import ChevronRight from "@lucide/svelte/icons/chevron-right";
import Markdown from "@nervekit/ui-kit/renderers/markdown/Markdown.svelte";
import { notifyCopyResult } from "@nervekit/ui-kit/browser/notifications";
import type { TranscriptItem } from "../state/transcript-types";

type ThinkingGroupItem = Pick<
  TranscriptItem,
  "id" | "text" | "redacted" | "live" | "done"
>;

type Props = {
  /** One or more consecutive thinking blocks rendered as a single group. */
  items: ThinkingGroupItem[];
  /**
   * Header-only state of a collapsible group. Set with `onCollapsedChange`:
   * a one-line header then toggles the reasoning, which is not rendered
   * while collapsed.
   */
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
};

let { items, collapsed = false, onCollapsedChange }: Props = $props();

const collapsible = $derived(Boolean(onCollapsedChange));
const showContent = $derived(!(collapsible && collapsed));

/** First heading (`**Title**`) or first sentence, without markdown marks. */
function summaryOf(text: string): string {
  const first = text.split("\n").find((line) => line.trim()) ?? "";
  const plain = first
    .replace(/^[#>\s]+/, "")
    .replace(/[*`]/g, "")
    .trim();
  if (/^\*\*[^*]+\*\*$/.test(first.trim())) return plain;
  return plain.match(/^.*?[.!?](?=\s|$)/)?.[0] ?? plain;
}

const summary = $derived(
  summaryOf(items.find((item) => item.text.trim())?.text ?? ""),
);
</script>

{#if collapsible}
  <button
    type="button"
    class="group -mx-1 flex w-[calc(100%+0.5rem)] min-w-0 items-center gap-1.5 rounded-sm px-1 py-0.5 text-left text-ui leading-6 hover:bg-hover"
    aria-expanded={!collapsed}
    onclick={() => onCollapsedChange?.(!collapsed)}
  >
    <Brain
      size={14}
      aria-hidden="true"
      class="shrink-0 text-muted-foreground"
    />
    <span class="shrink-0 font-medium text-muted-foreground">Thought</span>
    <span class="min-w-0 flex-1 truncate text-muted-foreground italic"
      >{collapsed ? summary : ""}</span
    >
    <ChevronRight
      size={14}
      aria-hidden="true"
      class={`shrink-0 text-muted-foreground transition-transform ${collapsed ? "invisible group-hover:visible" : "rotate-90"}`}
    />
  </button>
{/if}

{#if showContent}
  <div class="thinking-group" class:compact={collapsible}>
    <div class="thinking-content">
      {#each items as item, index (item.id ?? index)}
        {@const itemLive = Boolean(item.live && !item.done)}
        <div class="thinking-step" class:step-live={itemLive}>
          {#if item.redacted && !item.text}
            <p class="redacted" class:live-caret={itemLive}>
              Provider returned redacted thinking.
            </p>
          {:else}
            <Markdown
              text={item.text}
              streaming={itemLive}
              reveal
              caret={itemLive}
              onCopy={notifyCopyResult}
            />
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
.thinking-group {
  margin: 0;
  color: var(--muted-foreground);
  font-size: var(--text-body);
  line-height: 1.55;
}

/* Opened from a one-line header: sized like the tool calls around it. */
.thinking-group.compact {
  padding: 0.25rem 0 0.5rem;
  font-size: var(--text-ui);
}

.thinking-content {
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  font-style: italic;
}

.thinking-content :global(.markdown) {
  color: inherit;
  font-size: inherit;
}

.thinking-content :global(code),
.thinking-content :global(pre),
.thinking-content :global(.code-block) {
  font-style: normal;
}

/* Reasoning summaries often open sections with a bold-only paragraph
   (`**Title**`); render those as quiet step headings instead of rules. */
.thinking-content :global(.markdown > p:has(> strong:only-child)) {
  color: var(--muted-foreground);
  font-style: normal;
  font-weight: 400;
}

.thinking-content
  :global(.markdown > p:not(:first-child):has(> strong:only-child)) {
  margin-top: 0.625rem;
}

.thinking-content :global(.markdown > p > strong:only-child) {
  font-weight: inherit;
}

.redacted.live-caret::after {
  content: "";
  display: inline-block;
  width: 0.42em;
  height: 0.42em;
  margin-left: 0.3em;
  border-radius: 9999px;
  background: var(--primary);
  vertical-align: 0.1em;
  animation: stream-caret-breathe 1.1s ease-in-out infinite;
}

@media (prefers-reduced-motion: reduce) {
  .redacted.live-caret::after {
    animation: none;
    opacity: 0.7;
  }
}

.redacted {
  margin: 0;
  color: var(--muted-foreground);
}
</style>
