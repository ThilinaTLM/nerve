# Native file viewer and text selection (GPUI client)

**Status:** Proposed · **Labels:** feature, native, desktop-gpui, ui

> A read-only file viewer for the GPUI client (`packages/desktop-gpui`), opened from local file links in the transcript, plus read-only text selection that the viewer and the transcript's Markdown share. Follows [Native transcript](native-transcript.md). Nothing here changes the daemon or the database.

## Problem

Assistant replies link to local files, often at a line. The web app opens them in a center tab. The GPUI client has no viewer, so after [Native transcript](native-transcript.md) these links open in the system's default app and lose the line. Rendered text also can't be selected anywhere in the client: there is no way to copy part of a reply or a few lines of code.

## Current state

- **Web viewer:** `workbench-app/src/lib/features/filesystem/hosts/FileCenterHost.svelte`, with tab state in `features/filesystem/state/file-tabs.svelte.ts`. Links are recognised by `parseLocalFileHref` (`ui-kit/src/lib/display/path-links.ts`).
- **Daemon:** `GET /api/filesystem/file` and `/api/filesystem/media` (`workbench-server/src/adapters/http/routes/filesystem-content-routes.ts`), scoped to a project. The web uses both.
- **GPUI client:**
  - Highlighting (`markdown::highlight`, `language_for_path`), `MarkdownDoc`, `CodeBlock` and `Scrollbar` come from [Native transcript](native-transcript.md) WP1 and WP3.
  - `nerve-ui`'s `TextArea` (`text_area.rs`) already implements selection, hit testing and copy for editable text. gpui has no selection primitive for read-only rendered text.
  - The Files panel is a placeholder.

## Goals

1. Local file links in the transcript open the file in a center tab, at the linked line.
2. Code, Markdown and image files render; binary and very large files say so.
3. Read-only text selection with Copy, shared by the viewer and transcript Markdown. This also enables "Copy selection" in the transcript context menu.

## Non-goals

- Editing files.
- The Files panel tree. It is a separate milestone; the viewer only needs a path.

## Design

### Text selection (`nerve-ui`)

- **Primitive:** a `Selectable` text element for read-only content, built from `TextArea`'s selection model (anchor and head offsets, hit testing on shaped lines, drag, double-click word, triple-click line, Copy). Zed's `markdown` crate is the reference for multi-block selection.
- **Across rows (built for the transcript):** selection spans rows, as the browser's does on the web. Anchor and head are `(row key, text slot, source byte offset)` held by the owner, never element references, so they survive virtual-list recycling, scrolling and streaming (which only appends). Each painted `Selectable` text registers its layout, bounds and a rendered-to-source `SourceMap` in a per-frame `Host`; a pointer position snaps to the nearest registered text (by y, then x). A `PointerLayer` listens at window level (drag outside keeps working), a drag threshold keeps links, buttons and the context menu working, a drag near the list edge auto-scrolls, double click selects a word and triple click a block, Escape or a click clears. Copy gives Markdown for blocks that are fully selected and plain text for the rest, rows joined by blank lines (`selection-markdown.ts`); the context menu gets Copy selection and Quote selection. The model, `SourceMap`, hit testing and `Selectable` are in `nerve_ui::selection`; the viewer reuses them with the file's lines as one row.
- **Scopes:**
  - a code document in the viewer, with selection across lines;
  - a `MarkdownDoc` row in the transcript, with selection across its blocks.
- **Copy:** copies the selected source text. For Markdown, it copies the Markdown of the selected blocks, as the web does in `transcript/selection-markdown.ts`.
- **Context menu:** the transcript's "Copy selection" item, which [Native transcript](native-transcript.md) leaves out.

### File viewer

- **Content:** reads go through `/api/filesystem/file`, and `/api/filesystem/media` for images, scoped to the conversation's project. `nerve-client` gets typed calls for both.
- **Layout:**
  - A file tab in the center area beside the conversation, titled with the file name; the full path shows in a tooltip.
  - Multiple tabs, deduplicated by path.
- **Rendering:**
  - Code uses gpui's `uniform_list` (fixed line height) with a line-number gutter, highlighted by `markdown::highlight` within the transcript's budget.
  - Markdown files render as Markdown, with a Source toggle.
  - Images render as images.
  - Binary and very large files show a message instead.
- **Navigation:** opening at a line scrolls that line to the center and highlights it briefly.
- **Scrollbar:** the shared `Scrollbar` from [Native transcript](native-transcript.md) WP1.
- **Links:** local paths and `file://` links in transcript Markdown (a port of `parseLocalFileHref`) open here instead of in the system's default app.

## Contract additions

The filesystem request and response types for `/api/filesystem/file` and `/api/filesystem/media` are exported in `packages/contracts/scripts/export-native-client-schema.ts`, then `nerve-contracts` is regenerated. Nothing changes on the daemon.

## Work breakdown

Depends on [Native transcript](native-transcript.md) WP1 (`Scrollbar`) and WP3 (Markdown and highlighting).

1. **Selection PoC:** a `Selectable` element over a highlighted code document and over a `MarkdownDoc`. Measure the cost of hit testing in long documents, and check that selection survives re-renders while streaming.
2. **Viewer:** the tab, filesystem calls, code, Markdown, image, binary and too-large states, and opening at a line.
3. **Links and transcript selection:** route local links to the viewer, and add selection and "Copy selection" to transcript rows.

## Acceptance

- A file link in an assistant reply opens the file at its line.
- A 10,000-line file scrolls with p95 frame ≤ 16.7 ms, measured with the transcript's frame statistics.
- A Markdown file renders with a Source toggle.
- Text can be selected and copied in the viewer and in a transcript reply, including while the reply is streaming.

## Open questions

- **Selection model reuse.** Whether `TextArea`'s selection code can be shared as is, or has to be extracted into a common module first. The PoC decides this.
- **Selection in streaming rows.** The streaming Markdown tail re-parses on each update. Offsets into the source should keep the selection stable, which the PoC confirms.
