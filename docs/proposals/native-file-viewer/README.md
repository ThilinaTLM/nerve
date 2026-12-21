# Native file viewer, editor and previews (GPUI client)

**Status:** In progress (WP0–WP7 built; open items below) · **Labels:** feature, native, desktop-gpui, ui

> File tabs for the GPUI client (`packages/desktop-gpui`) that match the web app's:
>
> - a code editor with syntax highlighting, built on the `gpui-base` editor engine;
> - rendered previews with a Source toggle for Markdown, Mermaid and SVG;
> - preview-only views for images, audio and PDF, and for video when ffmpeg is available.
>
> All pane controls float over the content. Nothing assumes the daemon runs on the same machine as the client. Nothing here changes the database. The daemon already serves every file type except PDF, which only needs a MIME mapping.

## Documents

| Document                                   | Covers                                                                                                      |
| ------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| This README                                | Problem, parity target, goals, principles, contracts, work breakdown, acceptance                            |
| [File tab](file-tab.md)                    | `Tab::File`, document model, save and conflicts, kind detection, links, remote daemon behaviour             |
| [Floating chrome](floating-chrome.md)      | The no-full-width-rows rule, anchors per view, and moving existing panes (launch output, diff view) to it   |
| [Code editor](code-editor.md)              | `gpui-base` engine (chosen over `gpui-component` on measured cost), theming, highlighting, editing features |
| [Rendered and image previews](previews.md) | Markdown, Mermaid, SVG, raster images, binary and too-large states                                          |
| [Audio and video](media.md)                | In-process audio, video through ffmpeg, ffmpeg detection, setting and build features, the loopback relay    |
| [Diff viewer](diff-viewer.md)              | Upgrading `DiffView` for Git Changes, PR files and the file tab's Changes toggle                            |
| [PDF](pdf.md)                              | `hayro`, chosen after a PoC against Pdfium                                                                  |

## Problem

Assistant replies link to local files, often at a line. The web app opens them in a center tab where text files can be edited and Markdown, Mermaid, SVG, HTML, images, video and audio render. The GPUI client has no file tab: the Files panel and transcript links open files in the system's default app and lose the line. Where the client opens the system app, it also assumes the file is on this machine, which is false when the daemon runs elsewhere.

## Parity target (web app)

| Kind          | Extensions                                                        | Rendered view                                                 | Source/edit                 |
| ------------- | ----------------------------------------------------------------- | ------------------------------------------------------------- | --------------------------- |
| Markdown      | `.md .markdown .mdown .mkd`                                       | Markdown, highlighted code blocks, Mermaid blocks, read-aloud | CodeMirror 6                |
| Mermaid       | `.mmd .mermaid`                                                   | Diagram, "Open" to a larger view                              | CodeMirror 6                |
| SVG           | `.svg`                                                            | Image of the unsaved draft                                    | CodeMirror 6                |
| HTML          | `.html .htm`                                                      | Sandboxed iframe on a daemon capability URL                   | CodeMirror 6                |
| Code and text | ~40 known extensions, plus any UTF-8 file without NUL             | none                                                          | CodeMirror 6, ~30 languages |
| Image         | png jpg jpeg gif webp bmp avif (≤ 5 MiB inline)                   | Image                                                         | none                        |
| Video, audio  | mp4 m4v webm ogv mov mkv / mp3 wav ogg oga opus m4a aac flac weba | `<video>`/`<audio>`, Range-streamed                           | none                        |
| Anything else |                                                                   | "Binary preview unavailable"                                  | none                        |

**Where the web app implements this:**

- **Rendered kind:** `fileRenderKind` and `defaultFileDisplayMode` in `ui-kit/src/lib/display/file-display.ts`.
- **Media MIME:** `MEDIA_MIME_BY_EXTENSION` in `contracts/src/domains/filesystem/media.ts`.
- **Text vs binary:** `textExtensions` and `looksTextual` in `workbench-server/src/domains/filesystem/filesystem.service.ts`.
- **Editor:** `workbench-app/src/lib/presentation/code/`.
- **Save:** `PUT /api/filesystem/file` with `expectedRevision`, the SHA-256 of the loaded bytes. A stale revision returns 409 `FILE_REVISION_CONFLICT`. Only regular UTF-8 files ≤ 1 MiB inside the project are `editable`; larger text arrives `truncated`, or as a window around `line`.

**What the GPUI client already has:**

- tree-sitter highlighting (`markdown/highlight.rs`, 12 grammars);
- `MarkdownDoc`;
- Mermaid via `merman`;
- the pan and zoom view (`nerve-ui/src/media/zoomable.rs`);
- read-only selection (`nerve_ui::selection`), already used by the transcript, including Copy selection and Quote selection;
- the floating chrome components (`nerve-ui/src/components/floating.rs`);
- center tabs (`tabs.rs`, with `GitDiffPane` as the template);
- the shell status bar (`shell/status_bar.rs`);
- the client's `LocalStorage`.

## Goals

1. Local file links in the transcript, tool cards and the Files panel open the file in a center tab, at the linked line.
2. A code editor for every text file the daemon marks `editable`, with auto save. A tab with unsaved changes is never closed without the user's decision. Other text opens read-only in the same view.
3. Rendered views for Markdown, Mermaid and SVG, following the unsaved draft, switched to and from Source with the tab icon, either view's context menu, or More.
4. Preview-only views for images, audio and PDF, and for video when ffmpeg is available. Binary and too-large files show a message.
5. A diff viewer with the editor's look, for Git changes, PR files and a file's own changes.
6. Every preview, and the launch output and diff panes, uses floating chrome and no full-width header or footer rows.
7. Everything works when the daemon runs on another machine.

## Non-goals

- LSP, autocompletion, vim mode, minimap. The editor choice must not rule out LSP later.
- **HTML preview.** HTML opens in the code editor. "Open in browser" opens the saved file outside Nerve, and only when the daemon is local (relative assets would be missing from a copy).
- PDF form filling and annotation editing. Editing images, PDFs or media.
- Office documents, notebooks, archives.

## Principles

- **Floating chrome only.** Pane actions float over the content in `FloatingLayer` anchors ([Floating chrome](floating-chrome.md)). Cursor position and language go in the shell status bar, not in a pane footer.
- **The daemon may be remote.** All project content is read, written and watched through the daemon (`/api/filesystem/file`, `/api/filesystem/media`, `filesystem.project.changed`). Only `files/local.rs` touches this machine's copy of a project path, and it is disabled when the daemon is remote. Client-only things are ffmpeg, its location setting, fonts for PDF, and `LocalStorage`; none of them go through the daemon. Details are in [File tab: remote daemon](file-tab.md#remote-daemon).
- **Owned wrappers.** Third-party engines (`gpui-base`, `hayro`, `symphonia`, ffmpeg) sit behind `nerve-ui`/`nerve-app` modules, so a swap stays local.

## Architecture

```mermaid
flowchart LR
  subgraph Client["GPUI client"]
    Tab["Tab::File → FilePane"] --> Doc["FileDocument<br/>(response, revision, draft)"]
    Tab --> View{"FileView by kind"}
    View --> Ed["CodeEditor<br/>(gpui-base)"]
    View --> Md["MarkdownDoc / Mermaid / SVG"]
    View --> Img["Image (img + pan/zoom)"]
    View --> Pdf["PdfView (hayro)"]
    View --> Av["Audio (symphonia) / Video (ffmpeg)"]
    Av --> Relay["Loopback relay<br/>127.0.0.1, per-file token"]
    Doc --> Http["nerve-client http"]
    Img --> Http
    Pdf --> Http
    Relay --> Http
  end
  Http -->|"GET/PUT /api/filesystem/file<br/>GET /api/filesystem/media (Range)"| Daemon[(Daemon, possibly remote)]
  Daemon -->|"filesystem.project.changed"| Tab
```

## Contract additions

- Export `filesystemFileQuerySchema`, `filesystemFileResponseSchema` and `filesystemFileSaveRequestSchema` in `packages/contracts/scripts/export-native-client-schema.ts`, then regenerate `nerve-contracts`.
- `nerve-client/src/http.rs` gets:
  - `file_content`;
  - `save_file`;
  - `media`, a byte stream with Range and `ETag`, plus progress for large downloads.
- Daemon: add `.pdf` → `application/pdf` to `MEDIA_MIME_BY_EXTENSION`, which also lets the web app recognise PDFs. Nothing else changes.

## Work breakdown

Depends on [Native transcript](../native-transcript.md) WP1 (`Scrollbar`) and WP3 (Markdown and highlighting), both done.

0. **Editor integration spike:** see [Code editor: spike](code-editor.md#wp0-spike).
1. **Floating chrome and diff viewer:** launch output moves to `FloatingLayer` ([Floating chrome](floating-chrome.md)), and `DiffView` gets the upgrade in [Diff viewer](diff-viewer.md). This doesn't depend on the rest and can land first.
2. **File tab and plumbing:**
   - contracts and `nerve-client` calls;
   - `Tab::File`, `FilePane` and kind detection;
   - a read-only code view;
   - binary and too-large states;
   - opening at a line;
   - links from the transcript, tool cards and the Files panel;
   - remote-daemon behaviour.
3. **Editor:**
   - `nerve-ui::CodeEditor`;
   - dirty state with the tab's leading dot (and a preview's Save button dot), save and conflicts;
   - auto save and the close guard (tabs and app quit);
   - find and replace, go to line;
   - status bar readouts;
   - the extra grammars.
4. **Rendered views:** Markdown (with daemon-served relative images), Mermaid and SVG, with the draft preview and a Rendered/Source switch on the tab icon, in both views' context menus and in More.
5. **Images and PDF:** images, then PDF (`hayro`, font fallback, page cache).
6. **Audio:** `symphonia` + `rodio`, transport bar.
7. **Video:**
   - ffmpeg detection, the location setting and the missing-ffmpeg state;
   - the relay, probe, decode, A/V sync and seek;
   - Opus audio through ffmpeg.
8. **Later:** PDF text selection and find (glyph extraction).

## Acceptance

- A file link in an assistant reply opens the file at its line, with a local and with a remote daemon.
- A 10,000-line file scrolls and types with p95 frame ≤ 16.7 ms, measured with the transcript's frame statistics. A 200,000-line file stays usable.
- Saving a file edited on disk since load shows the conflict notice and keeps the draft. A clean tab reloads itself when the file changes.
- Markdown, Mermaid and SVG open rendered with a Source toggle, and the rendered view follows the unsaved draft.
- Images, audio and PDF render or play without ffmpeg.
- With ffmpeg available, a 720p MP4 plays with audio in sync and seeks. Without it, the video tab says so, offers the location setting, and Retry picks up a newly installed ffmpeg without a restart.
- The daemon token never appears on an ffmpeg command line.
- No file, launch output or diff pane has a full-width header or footer row.
- With auto save after delay, an edit reaches disk about 1 s after typing stops. A conflict stops auto save and shows the notice.
- Closing a dirty tab, or quitting with one, always asks first. Save and close keeps the tab open if the save fails.
- A Git diff of a 5,000-line file is fully syntax-highlighted and shows word-level changes.

## Open items

- **Not yet verified live:** open-at-line from a transcript link or tool-card path, the missing-ffmpeg screen, AVIF fallback, and the over-200 MB PDF prompt.
- **PDF:** Ctrl/Cmd+wheel zoom is not anchored at the pointer yet; reloading a PDF loses its scroll position (`PdfView` has no `set_bytes`).
- **LogView:** a report that a short log shows only its last line did not reproduce in the dev preview; it needs a check against a real launch run.
- **Media:** gpui 0.3 has no hidden cursor style, so the cursor doesn't hide while video plays.

## Open questions

- **Editor look and feel:** the WP0 dev preview collects user feedback before WP3 ([Code editor](code-editor.md#wp0-spike)).
- **PDF text:** whether text selection and find in PDFs are needed in the first release, or can follow (WP8).
