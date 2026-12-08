<script lang="ts">
import type { StatusTone } from "@nervekit/ui-kit/display/status";

import type { CardGlyph, PrimaryArg } from "./card-presentation";
import ExpandBadge from "./ExpandBadge.svelte";
import StatusGlyph from "./StatusGlyph.svelte";
import SlotText from "./SlotText.svelte";

type Props = {
  dotTone: StatusTone;
  dotPulse?: boolean;
  waitingForUser?: boolean;
  statusLabel: string;
  /** Named glyph override (notices, handed-off work). */
  glyph?: CardGlyph;
  badge: string;
  arg?: PrimaryArg;
  /** The argument is not known yet: reserve its slot with a skeleton. */
  argPending?: boolean;
  /** Tool call headers set the name and argument in monospace. */
  mono?: boolean;
  /** Keep the header to one line, ending a long argument with an ellipsis. */
  singleLine?: boolean;
  /** Set on a collapsible card: the status glyph wears the expand badge. */
  expanded?: boolean;
  onOpenFile?: (path: string, line?: number) => void;
};

let {
  dotTone,
  dotPulse = false,
  waitingForUser = false,
  statusLabel,
  glyph,
  badge,
  arg,
  argPending = false,
  mono = false,
  singleLine = false,
  expanded,
  onOpenFile,
}: Props = $props();
</script>

<div class="card-header" class:mono class:single-line={singleLine}>
  {#snippet status(className: string)}
    <StatusGlyph
      tone={dotTone}
      pulse={dotPulse}
      {waitingForUser}
      label={statusLabel}
      {glyph}
      size={14}
      class={className}
    />
  {/snippet}
  {#if expanded === undefined}
    {@render status("mr-1.5 align-middle")}
  {:else}
    <ExpandBadge open={expanded} class="mr-1.5 align-middle"
      >{@render status("")}</ExpandBadge
    >
  {/if}<span class="badge">{badge}</span>{#if argPending && !arg}
    <SlotText
      width="w-40"
      streaming
      class="ml-2 text-ui text-muted-foreground"
    />
  {:else if arg}
    {#if arg.openPath}
      <button
        class="arg link"
        class:whitespace-pre-wrap={arg.preserveWhitespace}
        type="button"
        title={arg.text}
        onclick={() => onOpenFile?.(arg.openPath!, arg.line)}>{arg.text}</button
      >
    {:else if arg.href}
      <a
        class="arg link"
        class:whitespace-pre-wrap={arg.preserveWhitespace}
        href={arg.href}
        target="_blank"
        rel="noreferrer noopener"
        title={arg.text}>{arg.text}</a
      >
    {:else}
      <span
        class="arg"
        class:whitespace-pre-wrap={arg.preserveWhitespace}
        title={arg.text}>{arg.text}</span
      >
    {/if}
  {/if}
</div>

<style>
/* Inline flow lets long arguments wrap flush to the left edge. Tool call
 * headers (`mono`) show tool names, commands and paths in monospace; notices
 * keep the sans face. */
.card-header {
  min-width: 0;
  line-height: 1.5;
}

.card-header.single-line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.card-header.single-line .arg {
  white-space: nowrap;
}

.card-header.mono {
  font-family: var(--font-mono);
}

.badge {
  font-size: var(--text-ui);
  font-weight: 600;
  color: var(--foreground);
}

.arg {
  margin-left: 0.5rem;
  color: var(--muted-foreground);
  font-size: var(--text-ui);
  overflow-wrap: anywhere;
  word-break: break-word;
}

.arg.link {
  border: 0;
  background: transparent;
  color: var(--primary);
  cursor: pointer;
  padding: 0;
  text-align: left;
  text-decoration: none;
}

.arg.link:hover {
  color: var(--foreground);
}
</style>
