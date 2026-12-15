<script lang="ts">
import { untrack } from "svelte";
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import FileText from "@lucide/svelte/icons/file-text";
import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
import ImageViewer from "@nervekit/ui-kit/renderers/media/ImageViewer.svelte";
import MediaPlayer from "@nervekit/ui-kit/renderers/media/MediaPlayer.svelte";
import { FloatingNotice } from "@nervekit/ui-kit/components/composites/floating-toolbar";
import { isRenderedContentEmpty } from "@nervekit/ui-kit/display/file-display";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import Code from "@lucide/svelte/icons/code";
import type { MermaidMarkdownBlock } from "@nervekit/ui-kit/renderers/mermaid/mermaid-blocks";
import { notifyCopyResult } from "@nervekit/ui-kit/browser/notifications";
import { ScrollArea } from "@nervekit/ui-kit/components/ui/scroll-area";
import { Spinner } from "@nervekit/ui-kit/components/ui/spinner";
import { CodeView } from "$lib/presentation/code";
import { MermaidPane } from "$lib/presentation/mermaid";
import { resolveFilePaneModel } from "./file-pane-model.js";
import type {
  FileMediaUrl,
  FilePaneViewModel,
  HtmlPreviewViewModel,
} from "./file-pane-contracts.js";
import HtmlPreviewPane from "./HtmlPreviewPane.svelte";
import MarkdownPreviewPane from "./MarkdownPreviewPane.svelte";
import type {
  DocumentReadAloudCapability,
  ReadAloudDocument,
} from "./document-read-aloud.js";

let {
  view,
  onOpenFile,
  onOpenMermaid,
  highlightSelectionMatches = false,
  onToggleSelectionMatches,
  onToggleWrap,
  onChange,
  onSave,
  htmlPreview,
  htmlPreviewUnavailable,
  onHtmlResourceMessage,
  onRetryHtmlPreview,
  onShowSource,
  documentId,
  readAloud,
  mediaUrl,
}: {
  view?: FilePaneViewModel;
  onOpenFile?: (path: string, line?: number) => void;
  onOpenMermaid?: (block: MermaidMarkdownBlock) => void;
  highlightSelectionMatches?: boolean;
  onToggleSelectionMatches?: () => void;
  onToggleWrap?: () => void;
  onChange?: (text: string) => void;
  onSave?: () => void;
  htmlPreview?: HtmlPreviewViewModel;
  htmlPreviewUnavailable?: string;
  onHtmlResourceMessage?: (data: unknown) => void;
  onRetryHtmlPreview?: () => void;
  /** Switches a rendered file to its source, e.g. from an empty preview. */
  onShowSource?: () => void;
  /** The file tab's id, which keys a Markdown document's reading. */
  documentId?: string;
  /** Read aloud in the Markdown preview; without it the preview has none. */
  readAloud?: DocumentReadAloudCapability;
  /** Streaming URL of video and audio files; without it they show as binary. */
  mediaUrl?: FileMediaUrl;
} = $props();

const resolved = $derived(
  view ? resolveFilePaneModel(view, { mediaUrl }) : undefined,
);
const file = $derived(view?.content);
const showRawText = $derived(
  file?.type === "text" &&
    resolved &&
    !(resolved.renderKind && resolved.displayMode === "rendered"),
);
const previewText = $derived(
  file?.type === "text" ? (view?.draft ?? file.text ?? "") : "",
);
const rendered = $derived(
  file?.type === "text" &&
    Boolean(resolved?.renderKind) &&
    resolved?.displayMode === "rendered",
);
const previewEmpty = $derived(
  rendered &&
    resolved?.renderKind !== undefined &&
    isRenderedContentEmpty(resolved.renderKind, previewText),
);
const svgPreviewSrc = $derived(
  rendered && resolved?.renderKind === "svg"
    ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(previewText)}`
    : undefined,
);
// The Markdown document of this tab, also while its source is shown: a
// changed draft or reloaded file stops its reading.
const markdownDocument = $derived.by((): ReadAloudDocument | undefined => {
  if (file?.type !== "text" || resolved?.renderKind !== "markdown")
    return undefined;
  return {
    id: documentId ?? file.path,
    title: file.name,
    markdown: previewText,
    frontmatter: (file.lineStart ?? 1) === 1,
  };
});
$effect(() => {
  const document = markdownDocument;
  if (document && documentId && readAloud)
    untrack(() => readAloud.track(document));
});
const showMarkdownPreview = $derived(
  Boolean(markdownDocument) &&
    resolved?.displayMode === "rendered" &&
    !view?.error,
);
const showMermaidPreview = $derived(
  file?.type === "text" &&
    resolved?.renderKind === "mermaid" &&
    resolved.displayMode === "rendered",
);
</script>

<section class="grid h-full min-h-0 min-w-0 bg-background">
  {#if showRawText && file?.type === "text" && resolved}
    <div class="flex min-h-0 min-w-0 flex-col">
      {#if view?.saveError}
        <Callout layout="strip" tone="destructive" class="border-b border-t-0">
          Save failed: {view.saveError}
        </Callout>
      {/if}
      <CodeView
        class="min-h-0 flex-1"
        text={view?.draft ?? file.text ?? ""}
        language={resolved.language}
        lineStart={resolved.lineStart}
        targetLine={resolved.targetLine}
        wrap={view?.wrapLines}
        ariaLabel={`File contents: ${resolved.filePath}`}
        onCopy={(ok) => notifyCopyResult(ok, "selection")}
        {highlightSelectionMatches}
        {onToggleSelectionMatches}
        {onToggleWrap}
        editable={Boolean(file.editable && !file.truncated)}
        originalText={file.editable && !file.truncated
          ? (file.text ?? "")
          : undefined}
        statusBar
        {onChange}
        {onSave}
      >
        {#snippet statusMessage()}
          {#if view?.saving}
            Saving…
          {:else if file.truncated}
            Preview truncated{resolved.targetLine
              ? " around the selected line"
              : ""}. Editing is unavailable.
          {:else if !file.editable}
            <span
              title="Only small, regular text files inside the project can be edited."
              >Read-only</span
            >
          {/if}
        {/snippet}
      </CodeView>
    </div>
  {:else if previewEmpty && file?.type === "text" && resolved}
    <div
      class="grid min-h-72 place-items-center content-center gap-1.5 p-4 text-center text-muted-foreground"
    >
      <FileText class="size-7 text-primary" strokeWidth={1.7} />
      <strong class="font-medium text-foreground">This file is empty</strong>
      <p class="m-0 max-w-xl text-ui">
        There is nothing to preview yet{file.editable
          ? ". Write the content in the source view."
          : "."}
      </p>
      {#if onShowSource}
        <Button variant="outline" class="mt-2" onclick={onShowSource}>
          <Code />
          {file.editable ? "Edit source" : "Show source"}
        </Button>
      {/if}
    </div>
  {:else if svgPreviewSrc && file?.type === "text" && resolved}
    <ImageViewer
      src={svgPreviewSrc}
      alt={`SVG preview: ${resolved.filePath}`}
      fileName={file.name}
      mimeType="image/svg+xml"
      onCopy={(ok) => notifyCopyResult(ok, "SVG markup")}
    >
      {#snippet notices()}
        {#if view?.dirty}
          <FloatingNotice>Previewing unsaved changes.</FloatingNotice>
        {/if}
      {/snippet}
    </ImageViewer>
  {:else if resolved?.imageSrc && file}
    <ImageViewer
      src={resolved.imageSrc}
      alt={file.relativePath ?? file.name}
      fileName={file.name}
      mimeType={file.mimeType}
      onCopy={(ok) => notifyCopyResult(ok, "image")}
    />
  {:else if file?.type === "text" && resolved?.renderKind === "html" && resolved.displayMode === "rendered"}
    <HtmlPreviewPane
      preview={htmlPreview}
      unavailable={htmlPreviewUnavailable}
      title={`HTML preview: ${resolved.filePath}`}
      dirty={view?.dirty}
      onResourceMessage={onHtmlResourceMessage}
      onRetry={onRetryHtmlPreview}
    />
  {:else if showMermaidPreview && file?.type === "text" && resolved}
    <MermaidPane
      source={view?.draft ?? file.text ?? ""}
      truncated={file.truncated}
      ariaLabel={`Mermaid diagram: ${resolved.filePath}`}
      fileName={file.name.replace(/\.[^.]+$/, "")}
      unsaved={view?.dirty}
    />
  {:else if showMarkdownPreview && markdownDocument && file?.type === "text" && resolved}
    <MarkdownPreviewPane
      document={markdownDocument}
      linkBasePath={resolved.linkBasePath}
      sourceLineStart={file.lineStart ?? 1}
      status={view?.dirty
        ? "Previewing unsaved changes."
        : file.truncated
          ? `Preview truncated${resolved.targetLine ? " around the selected line" : ""}.`
          : undefined}
      readAloud={documentId ? readAloud : undefined}
      onCopy={notifyCopyResult}
      {onOpenFile}
      {onOpenMermaid}
    />
  {:else if resolved?.mediaKind && resolved.mediaSrc && file}
    <MediaPlayer
      src={resolved.mediaSrc}
      kind={resolved.mediaKind}
      fileName={file.name}
      mimeType={file.mimeType}
      size={file.size}
      onCopy={(ok) => notifyCopyResult(ok, "frame")}
    />
  {:else}
    <ScrollArea class="min-h-0 min-w-0" viewportClass="p-4" orientation="both">
      {#if !view}
        <div
          class="grid min-h-72 place-items-center content-center gap-1.5 text-center text-muted-foreground"
        >
          <FileText class="size-7 text-primary" strokeWidth={1.7} />
          <strong class="font-medium text-foreground">No file selected</strong>
          <p class="m-0 max-w-xl text-ui">
            Open a file from a tool result to view it here.
          </p>
        </div>
      {:else if view.loading && !file}
        <div
          class="grid min-h-72 place-items-center content-center gap-1.5 text-center text-muted-foreground"
        >
          <Spinner class="size-7 text-primary" />
          <strong class="font-medium text-foreground">Loading file</strong>
          <p class="m-0 max-w-xl font-mono text-ui">{view.path}</p>
        </div>
      {:else if view.error}
        <div
          class="grid min-h-72 place-items-center content-center gap-1.5 text-center text-muted-foreground"
        >
          <TriangleAlert class="size-7 text-destructive" strokeWidth={1.7} />
          <strong class="font-medium text-foreground"
            >Could not open file</strong
          >
          <p class="m-0 max-w-xl text-ui">{view.error}</p>
        </div>
      {:else}
        <div
          class="grid min-h-72 place-items-center content-center gap-1.5 text-center text-muted-foreground"
        >
          <FileText class="size-7 text-primary" strokeWidth={1.7} />
          <strong class="font-medium text-foreground"
            >Binary preview unavailable</strong
          >
          <p class="m-0 max-w-xl text-ui">
            {file
              ? `${file.name} is ${file.size.toLocaleString()} bytes and cannot be rendered in the browser preview.`
              : "This file can be opened as metadata only for now."}
          </p>
        </div>
      {/if}
    </ScrollArea>
  {/if}
</section>
