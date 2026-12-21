# Rendered and image previews

Part of [Native file viewer, editor and previews](README.md). Controls follow [Floating chrome](floating-chrome.md).

## Rendered views (edit and preview)

Markdown, Mermaid and SVG have both a rendered and a source view; switch with the tab's leading icon, the context menu of either view, or More. Rendered is the default, except when a line is targeted or the rendered content is empty. The rendered view shows the current **draft** after a short debounce (a gpui timer), so it follows typing without rendering on every key. Source is the [code editor](code-editor.md).

- **Markdown:** the existing `MarkdownDoc`, rendered from the draft.
  - Highlighted code blocks, tables and inline Mermaid blocks, as in the transcript.
  - Links to other project files open file tabs. Relative images resolve against the file's project path and load through `/api/filesystem/media` (never the client's disk; see [remote daemon](file-tab.md#remote-daemon)).
  - Text selection and Copy reuse `nerve_ui::selection`, with the document as one row, as transcript rows do.
  - Front matter is hidden. A document that renders empty opens in Source.
  - Headings on the page scale by level and have no rules of their own; only an explicit `---` draws a separator.
  - The top-end toolbar has a reading-width control (Narrow, Normal or Full) beside Copy. The choice is remembered in `LocalStorage` (`markdown.width`) across tabs and restarts.
  - Read aloud follows [Native read aloud](../native-read-aloud.md) when it lands.
- **Mermaid:** the existing `mermaid` view (`merman` to SVG) in the shared pan and zoom view.
  - A parse error shows as a `FloatingNotice` over the last good diagram, so typing doesn't blank the view.
  - Copy SVG and full screen work as in the Diagram tab.
- **SVG:** gpui's `img()` with an `ImageSource` built from the draft bytes, rasterised by resvg.
  - `svg()` is not used, because it paints monochrome icon masks.
  - Shown in the pan and zoom view, with `W×H` from the root `viewBox`.
  - An invalid draft keeps the last good image and shows the error as a notice.

## Images

- **Rendering:** `img()` in the pan and zoom view, with zoom to fit, 100%, zoom in and out, and Copy image.
- **Bytes:** from `/api/filesystem/media`, cached by `ETag`. This avoids the 5 MiB base64 limit of the file route.
- **Formats:** gpui decodes PNG, JPEG, GIF (animated), WebP, BMP, TIFF, ICO and QOI. AVIF depends on the `image` crate features gpui enables; WP5 checks this. If it is missing, AVIF shows the binary state with Open….
- **Large images:** decoded off the main thread. Images larger than the GPU texture limit are downscaled for display, and the readout shows the real size.

## Binary, too large, unreadable

An `EmptyState` in the pane shows:

- the file name, size and reason ("Binary file", "Too large to preview", "Can't read this file");
- **Open…** (default app, or a copy when the daemon is remote);
- **Copy path**.

No toolbar rows.
