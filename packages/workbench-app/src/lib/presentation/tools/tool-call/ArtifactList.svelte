<script lang="ts">
import { mediaKind } from "@nervekit/contracts/filesystem";
import type { QuickScriptArtifact } from "@nervekit/contracts/tools";
import MediaPlayer from "@nervekit/ui-kit/renderers/media/MediaPlayer.svelte";
import { getConversationUiCapabilities } from "../../context.svelte";
import ImageFrame from "./ImageFrame.svelte";

type Props = {
  artifacts: readonly QuickScriptArtifact[];
  onOpenFile?: (path: string, line?: number) => void;
};
let { artifacts, onOpenFile }: Props = $props();

const mediaSource = getConversationUiCapabilities().mediaSource;

const previewable = (mediaType: string) =>
  mediaType === "image/png" || mediaType === "image/jpeg";

/** Video or audio the browser plays: the media type and the extension agree. */
function playable(
  artifact: QuickScriptArtifact,
): "video" | "audio" | undefined {
  const kind = artifact.mediaType.split("/", 1)[0];
  if (kind !== "video" && kind !== "audio") return undefined;
  return mediaKind(artifact.path) === kind ? kind : undefined;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
</script>

<ul class="m-0 list-none p-0" aria-label="Artifacts">
  {#each artifacts as artifact (artifact.handle)}
    {@const kind = playable(artifact)}
    {@const src = kind ? mediaSource?.(artifact.path) : undefined}
    <li>
      {#if previewable(artifact.mediaType)}
        <ImageFrame
          ratio={artifact.width && artifact.height
            ? artifact.width / artifact.height
            : 4 / 3}
          path={artifact.path}
          alt={artifact.handle}
          caption={`${artifact.handle} · ${formatBytes(artifact.bytes)}`}
          captionLabel="Open artifact in a file tab"
          lightBackdrop
          onOpen={onOpenFile ? () => onOpenFile(artifact.path) : undefined}
        />
      {:else if kind && src}
        <div class="grid gap-1.5 p-2">
          <MediaPlayer
            {src}
            {kind}
            variant="inline"
            fileName={artifact.path.split(/[\\/]/).at(-1) ?? artifact.handle}
            mimeType={artifact.mediaType}
            size={artifact.bytes}
          />
          <button
            type="button"
            class="min-w-0 cursor-pointer justify-self-start truncate border-0 bg-transparent p-0 text-left font-mono text-ui text-muted-foreground hover:text-foreground"
            aria-label="Open artifact in a file tab"
            title={artifact.handle}
            disabled={!onOpenFile}
            onclick={() => onOpenFile?.(artifact.path)}
            >{artifact.handle} · {formatBytes(artifact.bytes)}</button
          >
        </div>
      {:else}
        <button
          type="button"
          class="flex w-full min-w-0 cursor-pointer items-baseline gap-2 border-0 bg-transparent px-2.5 py-0.5 text-left text-ui text-muted-foreground hover:text-foreground"
          aria-label="Open artifact in a file tab"
          disabled={!onOpenFile}
          onclick={() => onOpenFile?.(artifact.path)}
        >
          <span class="min-w-0 flex-1 truncate font-mono"
            >{artifact.handle}</span
          >
          <span class="flex-none text-caption tabular-nums"
            >{formatBytes(artifact.bytes)}</span
          >
        </button>
      {/if}
    </li>
  {/each}
</ul>
