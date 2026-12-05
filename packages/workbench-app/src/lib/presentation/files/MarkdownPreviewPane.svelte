<!--
@component
Rendered Markdown file preview with Scroll to top/bottom and read aloud: the
bottom-end bar (speaker and player), a context menu to read from a block or a selection, the
sentence highlight and follow-scrolling while the document is read.
-->

<script lang="ts">
import { untrack } from "svelte";
import Copy from "@lucide/svelte/icons/copy";
import SquareDashedText from "@lucide/svelte/icons/square-dashed-text";
import Volume2 from "@lucide/svelte/icons/volume-2";
import ContextMenuList, {
  type ContextMenuItem,
} from "@nervekit/ui-kit/components/composites/context-menu-list";
import {
  FloatingLayer,
  FloatingNotice,
} from "@nervekit/ui-kit/components/composites/floating-toolbar";
import { ScrollArea } from "@nervekit/ui-kit/components/ui/scroll-area";
import Markdown from "@nervekit/ui-kit/renderers/markdown/Markdown.svelte";
import type { MermaidMarkdownBlock } from "@nervekit/ui-kit/renderers/mermaid/mermaid-blocks";
import { selectedTextForTranscriptRow } from "../transcript/transcript-context-selection.js";
import type {
  DocumentReadAloudCapability,
  ReadAloudDocument,
} from "./document-read-aloud.js";
import DocumentReaderBar from "./DocumentReaderBar.svelte";

type Props = {
  /** What is rendered and read. */
  document: ReadAloudDocument;
  linkBasePath?: string;
  sourceLineStart: number;
  /** Shown under the content. */
  status?: string;
  readAloud?: DocumentReadAloudCapability;
  /** Reports the result of copying a code block (the owner shows it). */
  onCopy?: (ok: boolean, what: string) => void;
  onOpenFile?: (path: string, line?: number) => void;
  onOpenMermaid?: (block: MermaidMarkdownBlock) => void;
};

let {
  document: doc,
  linkBasePath,
  sourceLineStart,
  status,
  readAloud,
  onCopy,
  onOpenFile,
  onOpenMermaid,
}: Props = $props();

let viewport = $state<HTMLElement | null>(null);
const follow = $derived(readAloud?.follow(() => doc.id));
$effect(() => {
  if (viewport && follow) return follow.attach(viewport);
});

// Scroll to top/bottom are disabled at that end; content resizes move the end too.
let content = $state<HTMLElement | null>(null);
let atTop = $state(true);
let atBottom = $state(true);
$effect(() => {
  const scroller = viewport;
  if (!scroller) return;
  const measure = () => {
    atTop = scroller.scrollTop <= 1;
    atBottom =
      scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1;
  };
  measure();
  scroller.addEventListener("scroll", measure, { passive: true });
  const resize = new ResizeObserver(measure);
  resize.observe(scroller);
  if (content) resize.observe(content);
  return () => {
    scroller.removeEventListener("scroll", measure);
    resize.disconnect();
  };
});

function scrollToEnd(end: "top" | "bottom"): void {
  if (!viewport) return;
  // While reading this counts as a manual scroll: "Back to reading" appears.
  follow?.scrolledAway();
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  viewport.scrollTo({
    top: end === "top" ? 0 : viewport.scrollHeight,
    behavior: reduced ? "instant" : "smooth",
  });
}

const reading = $derived(readAloud?.reading(doc.id));
const notice = $derived(readAloud?.notice(doc.id));
$effect(() => {
  if (!notice || !readAloud) return;
  const capability = readAloud;
  const id = doc.id;
  untrack(() => capability.noticeShown(id));
});
const menuEnabled = $derived(
  Boolean(readAloud && (readAloud.ready || readAloud.offerSetup)),
);

// What was right-clicked: the block under the pointer and a selection in the document.
let menuBlock = $state<number | undefined>();
let menuSelection = $state<string | undefined>();

function captureMenuTarget(event: MouseEvent): void {
  menuBlock = follow?.blockAt(event.target);
  menuSelection = selectedTextForTranscriptRow(
    window.getSelection(),
    event.currentTarget as Node,
  );
}

const menuItems = $derived.by((): ContextMenuItem[] => {
  if (!readAloud) return [];
  const capability = readAloud;
  const selection = menuSelection;
  const items: ContextMenuItem[] = [];
  if (capability.ready) {
    items.push({
      label: "Read from here",
      icon: Volume2,
      onSelect: () =>
        capability.readFrom(doc, menuBlock ?? follow?.startBlock() ?? 0),
    });
    if (selection)
      items.push({
        label: "Read selection",
        icon: SquareDashedText,
        onSelect: () => capability.readSelection(doc, selection),
      });
  } else if (capability.offerSetup) {
    items.push({
      label: "Set up read aloud",
      icon: Volume2,
      movesFocus: true,
      onSelect: () => capability.openSetup(),
    });
  }
  if (selection) {
    items.push(
      { type: "separator" },
      {
        label: "Copy selection",
        icon: Copy,
        onSelect: () => capability.copySelection(selection),
      },
    );
  }
  return items;
});

function skip(direction: 1 | -1): void {
  readAloud?.skip(direction);
  follow?.backToReading();
}
</script>

<div class="group/pane relative min-h-0 min-w-0">
  <ScrollArea
    class="h-full min-h-0 min-w-0"
    viewportClass="p-4"
    orientation="both"
    bind:viewportRef={viewport}
  >
    <div role="presentation" oncontextmenucapture={captureMenuTarget}>
      <ContextMenuList
        items={menuItems}
        triggerClass="block"
        disabled={!menuEnabled}
        nativeTouch
      >
        <!-- pb-24 lets the last lines scroll above the reader bar. -->
        <div
          class="mx-auto max-w-6xl px-1 pb-24 pt-0.5"
          bind:this={content}
          {@attach readAloud?.highlight(doc.id)}
        >
          <Markdown
            text={doc.markdown}
            trimCodeBlocks={false}
            frontmatter={doc.frontmatter}
            {linkBasePath}
            {sourceLineStart}
            {onOpenFile}
            {onOpenMermaid}
            onCopy={(ok) => onCopy?.(ok, "code block")}
          />
        </div>
      </ContextMenuList>
    </div>
    {#if status}
      <p class="mt-4 text-ui text-muted-foreground">{status}</p>
    {/if}
  </ScrollArea>

  <FloatingLayer class="pr-5">
    {#snippet bottomStart()}
      {#if notice}
        <FloatingNotice onDismiss={() => readAloud?.dismissNotice()}
          >{notice}</FloatingNotice
        >
      {/if}
    {/snippet}
    {#snippet bottomEnd()}
      <DocumentReaderBar
        {reading}
        readable={readAloud?.ready ?? false}
        alwaysVisible={readAloud?.alwaysVisible ?? false}
        {atTop}
        {atBottom}
        onScrollTop={() => scrollToEnd("top")}
        onScrollBottom={() => scrollToEnd("bottom")}
        speed={readAloud?.speed ?? 1}
        speeds={readAloud?.speeds ?? []}
        following={follow?.following ?? true}
        onRead={() => readAloud?.readFrom(doc, follow?.startBlock() ?? 0)}
        onPause={() => readAloud?.pause()}
        onResume={() => readAloud?.resume()}
        onSkip={skip}
        onStop={() => readAloud?.stop()}
        onSpeed={(speed) => readAloud?.setSpeed(speed)}
        onBackToReading={() => follow?.backToReading()}
      />
    {/snippet}
  </FloatingLayer>
</div>
