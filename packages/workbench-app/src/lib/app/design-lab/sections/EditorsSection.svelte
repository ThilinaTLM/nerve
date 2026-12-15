<script lang="ts">
import { Button } from "@nervekit/ui-kit/components/ui/button";
import {
  CodeDiffView,
  CodeView,
  type DiffLayout,
} from "$lib/presentation/code";
import { FloatingLayer } from "@nervekit/ui-kit/components/composites/floating-toolbar";
import CodeGoToLinePanel from "$lib/presentation/code/CodeGoToLinePanel.svelte";
import CodeMirrorFindPanel from "$lib/presentation/code/CodeMirrorFindPanel.svelte";
import { FilePane } from "$lib/presentation/files";
import type { FilePaneViewModel } from "$lib/presentation/files";
import { MermaidPane } from "$lib/presentation/mermaid";
import GitDiffPane from "$lib/features/git/views/GitDiffPane.svelte";
import MediaPlayer from "@nervekit/ui-kit/renderers/media/MediaPlayer.svelte";
import MediaTimeline from "@nervekit/ui-kit/renderers/media/MediaTimeline.svelte";
import { notifyCopyResult } from "@nervekit/ui-kit/browser/notifications";
import { brokenVideoUrl, recordedVideoUrl, toneWavUrl } from "./media-fixtures";
import GalleryGroup from "../GalleryGroup.svelte";
import GallerySpecimen from "../GallerySpecimen.svelte";

const noop = () => {};

const tsSample = `import { createServer } from "node:http";

type Handler = (req: Request) => Promise<Response>;

/** Retries a handler with exponential backoff. */
export function withRetry(handler: Handler, attempts = 3): Handler {
  return async (req) => {
    let lastError: unknown;
    for (let i = 0; i < attempts; i++) {
      try {
        return await handler(req.clone());
      } catch (error) {
        lastError = error;
        await new Promise((r) => setTimeout(r, 2 ** i * 100));
      }
    }
    throw lastError;
  };
}

const PORT = Number(process.env.PORT ?? 3000);
createServer().listen(PORT, () => console.log(\`listening on \${PORT}\`));
`;

const jsonSample = `{
  "name": "@nervekit/workbench-app",
  "private": true,
  "scripts": {
    "dev": "vite",
    "build": "vite build"
  },
  "dependencies": {
    "svelte": "^5.0.0"
  }
}
`;

const markdownSample = `# Workbench conventions

Compact desktop IDE built on **Electron** and *Svelte 5*. See \`AGENTS.md\` for the full rules.

## Checklist

- Use theme-token Tailwind utilities
- Keep controls on the shared heights
- Monospace only for code, logs and paths

| Surface | Used for |
| --- | --- |
| \`well\` | Recessed output |
| \`panel\` | Shell chrome |

\`\`\`ts
const heights = ["default", "sm"] as const;
\`\`\`

> Prefer clean, simple architecture over compatibility layers.
`;

const flowchart = `flowchart TD
  U[User prompt] --> A{Needs tools?}
  A -- yes --> T[Run tool call]
  T --> R[Collect result]
  R --> A
  A -- no --> S[Stream answer]
  S --> D((Done))`;

const diffOriginal = `export const greeting = "hello";
export const target = "world";

export function greet(): string {
  return \`\${greeting}, \${target}\`;
}
`;
const diffModified = `export const greeting = "hello";
export const target = "Nerve";

export function greet(name = target): string {
  return \`\${greeting}, \${name}!\`;
}

export const shout = () => greet().toUpperCase();
`;

function fileView(
  name: string,
  text: string,
  overrides: Partial<FilePaneViewModel> = {},
  editable = false,
): FilePaneViewModel {
  return {
    path: `/home/dev/nerve/${name}`,
    loading: false,
    content: {
      path: `/home/dev/nerve/${name}`,
      relativePath: name,
      name: name.split("/").pop() ?? name,
      size: text.length,
      type: "text",
      text,
      editable,
    },
    ...overrides,
  };
}

const tsView = fileView("src/lib/retry.ts", tsSample);
const jsonView = fileView("package.json", jsonSample, { wrapLines: false });
const markdownView = fileView("docs/CONVENTIONS.md", markdownSample);
const diffView = {
  path: "src/greeting.ts",
  repo: "/home/dev/nerve",
  area: "staged" as const,
  loading: false,
  refreshing: false,
  data: {
    binary: false as const,
    path: "src/greeting.ts",
    area: "staged" as const,
    original: diffOriginal,
    modified: diffModified,
  },
};

// Starts with unsaved edits so the changed-line markers are visible.
let draft = $state(
  jsonSample
    .replace('"vite build"', '"vite build --mode production"')
    .replace('"^5.0.0"', '"^5.1.0"'),
);
let jsonValue = $state(jsonSample);
let wrap = $state(false);
let diffLayout = $state<DiffLayout>("split");
let findQuery = $state("handler");

// Media is generated on mount: a tone, a short canvas recording, bad bytes.
let audioUrl = $state<string | undefined>();
let videoUrl = $state<string | undefined>();
let brokenUrl = $state<string | undefined>();
let timelineTime = $state(42);
$effect(() => {
  let live = true;
  const urls = [toneWavUrl(), brokenVideoUrl()];
  [audioUrl, brokenUrl] = urls;
  void recordedVideoUrl().then((url) => {
    if (!url) return;
    if (live) videoUrl = url;
    else URL.revokeObjectURL(url);
  });
  return () => {
    live = false;
    for (const url of [...urls, videoUrl]) if (url) URL.revokeObjectURL(url);
  };
});
let caseSensitive = $state(false);
let wholeWord = $state(false);
let regexp = $state(false);
</script>

<div class="flex flex-col gap-10">
  <GalleryGroup
    title="In context"
    description="A center tab as the app shows it (about 900×520): code and rendered Markdown through FilePane, plus the staged diff."
  >
    <GallerySpecimen
      title="Code file (read-only)"
      description="FilePane → CodeView with the status bar and read-only note."
      source="presentation/files/FilePane"
      usage="1 file · editor"
      layout="bare"
    >
      <div
        class="h-[520px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <FilePane
          view={tsView}
          onOpenFile={noop}
          onToggleWrap={noop}
          onToggleSelectionMatches={noop}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="Rendered Markdown"
      description="Markdown files open rendered by default."
      source="presentation/files/FilePane"
      usage="1 file · editor"
      layout="bare"
    >
      <div
        class="h-[520px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <FilePane view={markdownView} onOpenFile={noop} />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="Staged diff (inline)"
      description="GitDiffPane → CodeDiffView, unified view."
      source="features/git/views/GitDiffPane"
      usage="1 file · editor"
      layout="bare"
    >
      <div
        class="h-[520px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <GitDiffPane view={diffView} onRefresh={noop} />
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="File pane states"
    description="Variations on the same pane that actually occur."
  >
    <GallerySpecimen
      title="JSON, editable with unsaved-change markers"
      description="Editable files mark changed lines against the saved text; Ctrl/⌘+S saves."
      source="presentation/files/FilePane"
      usage="1 file · editor"
      layout="bare"
    >
      <div
        class="h-[260px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <FilePane
          view={fileView(
            "package.json",
            jsonSample,
            { draft, dirty: draft !== jsonSample },
            true,
          )}
          onChange={(next) => (draft = next)}
          onSave={noop}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="Truncated and read-only"
      description="Large files show a preview and a footer note instead of editing."
      source="presentation/files/FilePane"
      usage="1 file · editor"
      layout="bare"
    >
      <div
        class="h-[200px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <FilePane
          view={{
            ...jsonView,
            content: jsonView.content
              ? { ...jsonView.content, truncated: true }
              : undefined,
          }}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="Loading and error"
      source="presentation/files/FilePane"
      usage="1 file · editor"
      layout="bare"
    >
      <div class="grid w-[900px] max-w-full gap-4 md:grid-cols-2">
        <div class="h-80 overflow-hidden rounded-md border">
          <FilePane view={{ path: "src/big.ts", loading: true }} />
        </div>
        <div class="h-80 overflow-hidden rounded-md border">
          <FilePane
            view={{
              path: "src/missing.ts",
              loading: false,
              error: "ENOENT: no such file or directory",
            }}
          />
        </div>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Code editors"
    description="The CodeMirror pieces behind FilePane and dialogs."
  >
    <GallerySpecimen
      title="CodeView — read-only"
      description="Syntax highlighting, line numbers, folding, find (Ctrl/⌘+F), go to line (Ctrl+G), context menu (right-click)."
      source="presentation/code/CodeView"
      usage="1 file · editor"
      layout="stack"
    >
      <div class="flex gap-2">
        <Button variant="outline" active={wrap} onclick={() => (wrap = !wrap)}
          >Wrap: {wrap ? "on" : "off"}</Button
        >
      </div>
      <div
        class="h-[260px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <CodeView
          text={tsSample}
          language="typescript"
          {wrap}
          onToggleWrap={() => (wrap = !wrap)}
          ariaLabel="TypeScript sample"
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="CodeDiffView"
      description="Read-only diff with change navigation (Alt+↑/↓, F7), collapsed unchanged lines, the overview ruler and the unified/side-by-side toggle."
      source="presentation/code/CodeDiffView"
      usage="2 files · git diff, PR files"
      layout="stack"
    >
      <div
        class="h-[320px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <CodeDiffView
          original={diffOriginal}
          modified={diffModified}
          path="src/greeting.ts"
          layout={diffLayout}
          onLayoutChange={(next) => (diffLayout = next)}
        />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="CodeView — editable"
      description="Editable JSON as used in the model-definition dialog; shown enabled and disabled. Find and replace with Ctrl+H (⌥⌘F)."
      source="presentation/code/CodeView"
      usage="1 file · dialogs"
      layout="stack"
    >
      <div class="grid w-[900px] max-w-full gap-4 md:grid-cols-2">
        <div class="h-48 overflow-hidden rounded-md border">
          <CodeView
            text={jsonValue}
            language="json"
            editable
            wrap
            onChange={(next) => (jsonValue = next)}
            ariaLabel="JSON editor"
          />
        </div>
        <div class="h-48 overflow-hidden rounded-md border">
          <CodeView
            text={jsonSample}
            language="json"
            editable
            wrap
            disabled
            class="opacity-60"
            ariaLabel="Disabled JSON editor"
          />
        </div>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="CodeMirrorFindPanel"
      description="The find and replace bar (Ctrl/⌘+F, Ctrl+H / ⌥⌘F in editable views): query, replacement, case, whole word, regexp, match status."
      source="presentation/code/CodeMirrorFindPanel"
      usage="1 file · code view"
      layout="bare"
    >
      <div
        class="relative h-32 w-[900px] max-w-full overflow-hidden rounded-md border bg-background"
      >
        <FloatingLayer>
          {#snippet topEnd()}
            <CodeMirrorFindPanel
              query={findQuery}
              {caseSensitive}
              {wholeWord}
              {regexp}
              status="1 of 3"
              valid
              canReplace
              replaceOpen
              onQueryChange={(v) => (findQuery = v)}
              onCaseSensitiveChange={(v) => (caseSensitive = v)}
              onWholeWordChange={(v) => (wholeWord = v)}
              onRegexpChange={(v) => (regexp = v)}
              onPrevious={noop}
              onNext={noop}
              onClose={noop}
            />
          {/snippet}
        </FloatingLayer>
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="CodeGoToLinePanel"
      description="Go to line (Ctrl+G): line number or line:column, with range hint."
      source="presentation/code/CodeGoToLinePanel"
      usage="1 file · code view"
      layout="bare"
    >
      <div
        class="relative h-32 w-[900px] max-w-full overflow-hidden rounded-md border bg-background"
      >
        <FloatingLayer>
          {#snippet topEnd()}
            <CodeGoToLinePanel
              currentLine={12}
              firstLine={1}
              lastLine={240}
              onGo={noop}
              onClose={noop}
            />
          {/snippet}
        </FloatingLayer>
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Media"
    description="Video and audio files in a file tab (pane) and quick_script artifacts in a tool call (inline). The lab plays generated media; the app streams files from /api/filesystem/media."
  >
    <GallerySpecimen
      title="MediaPlayer — pane, video"
      description="Readout, Copy frame, Download, picture-in-picture, full screen and the speed/loop menu; transport in the bottom anchor. The chrome fades after 2.5 s of playback without activity."
      source="renderers/media/MediaPlayer"
      usage="FilePane"
      layout="bare"
    >
      <div
        class="grid h-[420px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        {#if videoUrl}
          <MediaPlayer
            src={videoUrl}
            kind="video"
            fileName="recording.webm"
            mimeType="video/webm"
            size={184_320}
            onCopy={(ok) => notifyCopyResult(ok, "frame")}
          />
        {/if}
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="MediaPlayer — pane, audio"
      description="No picture: the chrome never hides."
      source="renderers/media/MediaPlayer"
      usage="FilePane"
      layout="bare"
    >
      <div
        class="grid h-[280px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        {#if audioUrl}
          <MediaPlayer
            src={audioUrl}
            kind="audio"
            fileName="speech.wav"
            mimeType="audio/wav"
            size={264_644}
          />
        {/if}
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="MediaPlayer — inline video · inline audio"
      description="Artifacts in a tool call: a frame with a compact bar on hover or while playing, and a one-row audio player. Starting one pauses the others."
      source="renderers/media/MediaPlayer"
      usage="ArtifactList"
      layout="stack"
    >
      {#if videoUrl}
        <MediaPlayer
          src={videoUrl}
          kind="video"
          variant="inline"
          fileName="recording.webm"
        />
      {/if}
      {#if audioUrl}
        <MediaPlayer
          src={audioUrl}
          kind="audio"
          variant="inline"
          fileName="speech.wav"
        />
      {/if}
    </GallerySpecimen>

    <GallerySpecimen
      title="MediaPlayer — error"
      description="A file the browser cannot decode: pane and inline, each with Download."
      source="renderers/media/MediaPlayer"
      usage="FilePane · ArtifactList"
      layout="stack"
    >
      {#if brokenUrl}
        <div
          class="grid h-[240px] w-[900px] max-w-full overflow-hidden rounded-md border"
        >
          <MediaPlayer
            src={brokenUrl}
            kind="video"
            fileName="corrupt.mp4"
            mimeType="video/mp4"
            size={256}
          />
        </div>
        <MediaPlayer
          src={brokenUrl}
          kind="video"
          variant="inline"
          fileName="corrupt.mp4"
        />
      {/if}
    </GallerySpecimen>

    <GallerySpecimen
      title="MediaTimeline"
      description="Played and buffered ranges, the time under the pointer; arrow keys seek 5 s. Unknown duration disables it."
      source="renderers/media/MediaTimeline"
      usage="MediaTransport"
      layout="stack"
    >
      <div class="flex max-w-md flex-col gap-3 pt-6">
        <MediaTimeline
          currentTime={timelineTime}
          duration={180}
          buffered={[
            { start: 0, end: 75 },
            { start: 120, end: 140 },
          ]}
          onSeek={(seconds) => (timelineTime = seconds)}
        />
        <MediaTimeline currentTime={0} duration={0} onSeek={noop} />
      </div>
    </GallerySpecimen>
  </GalleryGroup>

  <GalleryGroup
    title="Diagrams"
    description="Mermaid files open rendered in their own tab."
  >
    <GallerySpecimen
      title="MermaidPane — ready"
      description="Pan (drag), zoom (toolbar, Ctrl+wheel) and fit."
      source="presentation/mermaid/MermaidPane"
      usage="2 files · editor"
      layout="bare"
    >
      <div
        class="h-[420px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <MermaidPane source={flowchart} />
      </div>
    </GallerySpecimen>

    <GallerySpecimen
      title="MermaidPane — error"
      source="presentation/mermaid/MermaidPane"
      usage="2 files · editor"
      layout="bare"
    >
      <div
        class="h-[200px] w-[900px] max-w-full overflow-hidden rounded-md border"
      >
        <MermaidPane error="The file could not be read: permission denied." />
      </div>
    </GallerySpecimen>
  </GalleryGroup>
</div>
