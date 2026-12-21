# PDF text selection, find and search (GPUI client)

**Status:** Implemented (WP0–WP3; WP4 partly: Xvfb QA and the 756-page frame-time check done, CJK/rotated/encrypted checked through the text dump, not in the UI) · **Labels:** feature, native, desktop-gpui, pdf, search

> Adds selectable text, copying, find and full-document search to PDF previews in the GPUI client (`packages/desktop-gpui`). Follows the native file viewer's PDF preview, which renders pages through `hayro` but has no text layer yet. Nothing here changes the daemon, the protocol or the database.

## Problem

The PDF preview draws pages as bitmaps. Users can read a PDF, change zoom and jump to a page, but they can't select a phrase, copy text out of it, or search for a word. The engine trait already has a placeholder for glyph runs (`pdf/engine.rs` `GlyphRun` / `PdfEngine::glyph_runs`), and `hayro_interpret::Device::draw_glyph_run` exposes positioned glyphs and their Unicode, but nothing extracts or uses them yet.

Unlike Markdown and transcript selection, PDF text isn't GPUI text: its glyphs are already painted into a bitmap, with arbitrary transforms, columns, fonts, rotations and writing modes. Selection and find need a text layer built from the PDF's glyph geometry, mapped back onto the rendered page.

## Current state

- **PDF view** (`crates/nerve-app/src/pdf/view.rs`, `PdfView`):
  - pages are absolutely positioned in one `ScrollHandle` scroll surface, each rendered at a zoom-dependent DPI bucket into a page bitmap (`PageCache`, `render_scale`);
  - `PX_PER_POINT = 96 / 72`, so page points map to logical pixels through `zoom`; pages are centered in the content width and placed at `tops[page]`;
  - zoom is fit-width, fit-page or custom, with Ctrl/Cmd+wheel and keys; page navigation has PgUp/PgDn, Home/End and a go-to-page `FloatingPanel`;
  - encrypted PDFs go through the password panel before opening;
  - failed/unsupported pages show an `EmptyState`.
- **PDF engine** (`pdf/engine.rs`, `pdf/hayro_engine.rs`):
  - `PdfEngine` is the seam between the view and `hayro`; `HayroEngine` owns worker threads with `Pdf`, `RenderCache` and `InterpreterSettings`;
  - `GlyphRun` and `glyph_runs()` are reserved and currently empty;
  - `hayro_interpret` provides `interpret_page`, `Device::draw_glyph_run`, `GlyphRun::glyphs()` and `Glyph::as_unicode() -> Option<BfString>`; each positioned glyph has a transform, and the run carries its writing mode. `hayro::render` uses `page.initial_transform(true)` and clips to the crop box, and the same setup is needed for text coordinates to line up with the bitmap.
- **Selection** (`nerve-ui/src/selection/`):
  - `model` (`Pos`, `Anchor`, `Selection`, word/line units), `Host`, `PointerLayer` and `Gesture` serve GPUI-rendered text (`Selectable` elements, e.g. Markdown and the transcript).
  - PDF text has no GPUI text layout: selection needs a geometry text layer and painted highlight quads, while the pointer gesture and selection semantics can be shared.
- **Find precedent**:
  - the code editor has a `FloatingPanel` find UI (`code_editor/pane.rs`) and matching in `code_editor/search.rs` (`SearchOptions`: match case, whole word, regex; `compile`, `find_all`, `MAX_MATCHES`).
  - the diff view uses the same find panel.
  - floating chrome is `FloatingLayer`, `FloatingPanel`, `FloatingToolbar` and `FloatingNotice`; panes have no full-width rows (`docs/ui/floating-toolbars.md`).

## Goals

1. Drag-select text in a PDF, with double-click for a word, triple-click for a line, Shift+click to extend, Ctrl/Cmd+A to select all text in the document, and Ctrl/Cmd+C or the context menu to copy it as plain text.
2. Highlight the selection over the rendered pages at every zoom level, across pages, and keep it anchored through scrolling, zooming and page layout changes.
3. Find in the open PDF with Ctrl/Cmd+F: a floating find panel that searches all pages, shows the match count/progress and highlights all matches plus the current one.
4. Navigate matches with Enter/Shift+Enter (and F3/Shift+F3), wrapping around the document, and scroll the current match into view across pages.
5. Share the code editor's search options and matching semantics (match case, whole word and regex), including the match cap and invalid-regex feedback.
6. Keep extraction, hit-testing and full-document search off the UI thread so rendering and input stay responsive on large documents.
7. Work with encrypted PDFs after unlocking, rotated/cropped pages, CJK text and multiple open PDF tabs (each tab keeps its own selection, query and match state).

## Non-goals

- OCR of scanned/image-only PDFs. A PDF without an extractable text layer gets a clear "No searchable text" state instead of guessing.
- Editing PDFs, annotations, form filling or comments.
- Searching across all project files, all open tabs, or the Files panel. Find is per PDF tab; cross-file PDF search would be a separate feature.
- Search or selection in Markdown/HTML/SVG previews (they already have their own selection; find there is out of scope).
- Changing the daemon or adding PDF parsing on the daemon.
- Pointer-anchored PDF zoom and restoring PDF scroll position after reload are separate PDF polish items, not part of this proposal.
- Text selection in PDF comments, link annotations and form widgets beyond what the page content stream exposes in the first version.

## Design

### Text extraction and page model

Extend `pdf/engine.rs` with a text result and a real extraction method on `PdfEngine`:

- `PdfEngine::extract_text(&self, index: usize) -> Result<PageText, String>` (replacing the empty `glyph_runs` placeholder, or implemented behind it).
- A `PdfPageText` contains:
  - `text: String` — extracted page text in reading order, plus a mapping from byte offsets to glyph boxes;
  - per-glyph boxes in **page points** (top-left origin, matching the rendered page), with baseline, advance, font size and writing mode;
  - explicit synthetic spaces and line breaks inserted for layout gaps (with no ink box of their own) so copy and search see words and lines;
  - page-level errors or an empty result when no text is found.

`HayroEngine` implements extraction with a `Device` that captures `draw_glyph_run` calls while `hayro_interpret::interpret_page` walks the page. The capture uses the same `page.initial_transform(true)`, crop box and transform conventions as `hayro::render`, then converts each glyph's transform through the page transform into page-point coordinates. For each glyph:

- `glyph.as_unicode()` supplies the Unicode text; missing mappings are skipped (or represented without a character) so unmapped glyphs don't create garbage words;
- the glyph's transform and advance give a box and baseline; Type3 glyphs use their bbox;
- runs are grouped into lines by baseline and writing mode, spaces are synthesized from horizontal gaps, and lines/blocks are ordered for reading. Column/block ordering is part of the prototype gate below (two-column papers must not interleave the columns).

The extraction worker is separate from the visible-page render queue: a full-document search must never block rendering the pages the user is looking at. It reuses the opened `Pdf`, its own `InterpreterCache`/`RenderCache`, and the same font resolver/settings; extraction runs on a background thread and returns results to the view.

`PageText` is cached per page in a small bounded cache (with a configurable budget, like the bitmap cache). Visible pages request their text lazily so selection is available immediately; find/search requests pages as it scans. Evicted pages re-extract on demand. Extraction errors are per page and don't fail the whole document.

### Selection

The PDF selection layer works in page points and converts to screen pixels using the page origin, `PX_PER_POINT` and the current zoom:

```text
screen x/y = page origin + page-point x/y * PX_PER_POINT * zoom
```

- **Positions:** a selection anchor/head is `{ page, byte offset }` in the page text, so it survives zoom, scroll, relayout and pages being unmounted. Word/line units work from the page's line/word boundaries; Shift+click extends from the existing anchor. Cross-page ranges are ordered by page index then byte offset.
- **Hit testing:** pointer position maps to page-local points, then to the nearest line and glyph box. Clicks on blank page margins clear selection; drags past a page edge or across a page gap extend to the nearest text position. Dragging near the viewport top/bottom auto-scrolls using the existing selection `Gesture`/`edge_scroll` helpers.
- **Painting:** for visible pages, paint translucent highlight quads for the selected glyph ranges over the page bitmap, in page coordinates, clipped to each page. Synthetic spaces paint the gap between the adjacent glyph boxes; line breaks don't paint. Selection uses the existing selection colour token; find matches use a distinct match colour (add a theme token if the current palette has no suitable one).
- **Copy:** Ctrl/Cmd+C copies the selected text in reading order: spaces from synthetic gaps, `\n` between lines, and a blank line between pages (or a single newline across pages; pick one in the prototype and use it consistently). The context menu offers Copy (when a selection exists), Select all, and Find… . Copy puts plain text on the clipboard, matching the Markdown preview.
- **Keys:** bind in the `PdfView` context: Ctrl/Cmd+C copy, Ctrl/Cmd+A select all document text, Ctrl/Cmd+F find, Escape clear selection/close find as appropriate. Keep existing PDF navigation keys working; Ctrl/Cmd+wheel zoom remains unchanged.
- **Empty text:** when a page has no extractable text (scan), drag does nothing and the view doesn't claim a selection. Copy remains disabled.
- **Accessibility:** selection and find controls have accessible labels; the find panel reports match count and page; focus returns to the PDF surface on close.

### Find and full-document search

- **Panel:** a `FloatingPanel` opened with Ctrl/Cmd+F (and from the context menu), anchored top-end so it doesn't cover the page toolbar or zoom bar. It contains:
  - a query `TextInput`, auto-focused and selected when opened;
  - previous/next buttons, a match count (`3 of 27`, `No matches`, `Searching… page 12 of 220`), close button;
  - match case, whole word and regex toggles, matching the code editor's find panel; remember options in the view/session (or reuse `LocalStorage` if the editor already persists them);
  - invalid-regex feedback inline, as the editor panel does.
- **Matching:** extract the editor's matching pieces (`SearchOptions`, `compile`, `find_all`, `MAX_MATCHES`) into a reusable `nerve-ui` module rather than duplicating regex/word/case logic. Build a normalized search string per page from extracted text, mapping every normalized byte range back to `{ page, byte offset }` for highlighting. Normalization treats layout spaces and line breaks as searchable whitespace. Hyphenated line breaks are an open question below; the first version must at least not miss a word simply because it crossed a line wrap.
- **Scanning:** a query starts a generation-tagged background scan over pages in document order. Results stream into the view as pages complete, so match counts grow progressively and the first match can be jumped to without waiting for the whole document. Changing the query, closing the tab or closing the panel cancels/supersedes the old scan (drop stale results by generation). Extraction uses the page-text cache; repeated searches over the same PDF are fast.
- **Highlights and navigation:**
  - all matches are painted on visible pages, with the current match stronger/outlined; the active match's page is scrolled into view if needed (vertically centered when outside the viewport, horizontally when clipped);
  - Enter/next moves forward, Shift+Enter/previous moves backward, wrapping at the ends; F3/Shift+F3 do the same while the PDF has focus;
  - opening find selects the current query if present, and Enter with an empty query does nothing; Escape closes the panel and clears match highlights but keeps a text selection unless the selection itself is cleared;
  - matches are ordered by page and byte offset; the count is capped at the shared `MAX_MATCHES` limit with a `20,000+ matches` indication.
- **State:** each PDF tab owns its text cache handle, selection, find query/options/open state and current match. Inactive tabs don't scan.

### Data flow

```mermaid
flowchart LR
  Pdf[Opened PDF bytes] --> Engine[PdfEngine / hayro_engine]
  Engine -->|render| Bitmap[PageCache bitmap]
  Engine -->|interpret_page + Device| Text[PageText cache]
  Text --> Select[Selection: hit test, quads, copy]
  Text --> Find[Find: normalize, match, scan]
  Select --> View[PdfView overlay + context menu]
  Find --> View
  View -->|zoom/scroll| Quads[Highlight quads in page points]
```

## Work packages

1. **WP0: Extraction prototype and quality gate.**
   - Build a small `hayro_interpret` extraction prototype using `Device::draw_glyph_run`, `page.initial_transform(true)` and the crop box.
   - Test against the real documents used for the PDF PoC: an arXiv paper (math/multi-column), the IRS W-9, the CJK document, the PDF 1.7 spec, plus rotated/cropped pages, encrypted PDFs and a scanned PDF.
   - Check Unicode, spaces/line breaks, reading order, positions against the rendered bitmap, extraction time per page and memory.
   - Decide whether `hayro` extraction is good enough. If not, use the existing `PdfEngine` seam to evaluate a text-extraction backend (e.g. Pdfium) without changing the view design.
   - Done when the test set's copy order and box alignment are acceptable and the extraction approach is recorded in this proposal or an implementation note.
2. **WP1: Engine text extraction and cache.**
   - Add `PageText` types and `PdfEngine::extract_text` in `pdf/engine.rs`; implement in `hayro_engine.rs` with a dedicated background worker and run tests.
   - Implement line/word/space synthesis, page transform/crop/rotation mapping, per-page errors and the bounded page-text cache.
   - Add pure unit tests in `pdf/tests/text.rs` (ordering, spaces, ligatures/Unicode, rotated boxes, crop, empty page).
3. **WP2: Selection and copy.**
   - Add the PDF text layer/hit-testing and selection state; wire pointer gestures, double/triple-click, Shift+click, auto-scroll and keyboard/context-menu actions.
   - Paint selection quads over visible page bitmaps at any zoom/scroll; keep anchors in page points/byte offsets.
   - Implement multi-page copy formatting; handle password-unlocked and textless pages.
   - Tests for geometry mapping, selection units, cross-page ranges and copy output.
4. **WP3: Find and full-document search.**
   - Extract/share `SearchOptions` matching in `nerve-ui`; add normalized page text with offset maps.
   - Add the `FloatingPanel` find UI, options toggles, progress/count states, generation cancellation and background scan.
   - Paint all/current match highlights, implement Enter/Shift+Enter/F3 navigation, wrap and scroll-into-view.
   - Tests for normalization/mapping, incremental scan cancellation, caps, options and wrap/navigation.
5. **WP4: QA, accessibility and performance.**
   - Add fixtures/tests for encrypted, scanned/textless, CJK, rotated and multi-page selection; use `gpui-qa` for screenshots of selection/find states at multiple zooms and widths.
   - Run performance checks on the 756-page PDF and large pages; confirm background scanning never blocks rendering or input.
   - Update `packages/desktop-gpui/README.md` known gaps and the design-system note if a new token/primitive is added.

## Acceptance

- Drag-selecting text in a single-column PDF highlights the same characters at 50%, 100% and 200% zoom, after scrolling and after zooming, and Ctrl/Cmd+C copies the selected text with sensible spaces and line breaks. Selection across pages and double/triple-click/Shift+click work.
- Selection and copy work on CJK text, rotated pages and encrypted PDFs after entering the password. A scanned PDF has no selectable text and reports no text layer rather than selecting invisible garbage.
- Ctrl/Cmd+F opens the find panel; searching a multi-page PDF finds matches on every page, shows incremental progress/count, highlights all matches and the active match, and Enter/Shift+Enter/F3 wrap and scroll the active match into view. Match case, whole word and regex options behave like the code editor's find; invalid regex shows an error; closing the panel clears match highlights and keeps any text selection.
- A query change or tab close cancels the old scan; a second search over the same PDF does not re-extract cached pages; per-tab find state doesn't leak between tabs.
- On the 756-page PDF in a release build, scrolling and zooming while a find scan runs keep p95 frame time at or below 16.7 ms (measured with the `gpui-qa` performance trace); extraction and scanning happen off the UI thread.
- On the prototype test set, copied text and match highlights align with the rendered page and reading order is correct for single-column text and two-column papers; known extraction exceptions are documented.
- No changes to the daemon, protocol, database or web app.

## WP0 result: `hayro` extraction is good enough

Implemented in `pdf/text.rs` (layout, pure, tests in `pdf/tests/text.rs`) and `pdf/hayro_text.rs` (the capture `Device`). Checked with `NERVE_GPUI_PDF_TEXT=<pdf>` (text dump, timings) and `NERVE_GPUI_PDF_TEXT_BOXES=<page>:<png>` (character boxes over the rendered page) against `pdftotext` (`-cropbox` for cropped pages):

| Document                                                                             | Pages | Words vs `pdftotext`                                          | Order similarity                                                                          | Time                       |
| ------------------------------------------------------------------------------------ | ----- | ------------------------------------------------------------- | ----------------------------------------------------------------------------------------- | -------------------------- |
| arXiv 1706.03762 (math, author grid, figures)                                        | 15    | 98%                                                           | 85% (rotated figure labels: ours reads them after the body, `pdftotext` interleaves them) | 2.9 ms/page                |
| TraceMonkey (two-column)                                                             | 14    | 98%                                                           | 94% (figure labels)                                                                       | 3–6 ms/page                |
| IRS W-9 (form)                                                                       | 6     | 100%                                                          | 97%                                                                                       | 4 ms/page                  |
| PDF 32000-2008 (RC4-encrypted, empty user password)                                  | 756   | 99%                                                           | 98%                                                                                       | 1.7 ms/page, 1.3 s for all |
| CJK (Japanese, Chinese, Korean, typst)                                               | 1     | 87%, same glyphs lost as `pdftotext` (font without ToUnicode) | 90%                                                                                       | 2 ms                       |
| arXiv turned 90° (`/Rotate`), TraceMonkey with a crop box, W-9 with AES-256 password |       | as the originals; a crop box keeps only visible glyphs        |                                                                                           |                            |
| Scanned page (image only)                                                            | 1     | no text, as expected                                          |                                                                                           |                            |

Character boxes line up with the rendered ink on normal, rotated, cropped and CJK pages.

Decisions taken in the prototype:

- **Glyph boxes** are the advance width × a fixed em box (ascent 0.88, descent −0.22) through the page transform, not outlines; vertical fonts use a 1-em advance. Glyphs whose centre is outside the crop box are dropped.
- **Invisible text** (render mode 3, OCR layers) is kept: it is the only text a scanned-with-OCR PDF has. Duplicate glyphs at the same position (fill then stroke, fake bold) are dropped.
- **Unmapped glyphs** (no Unicode) add no text but stay as placeholders, so a line with a few unmapped glyphs isn't split in two.
- **Ligatures** U+FB00–FB06 expand to letters (copy and find see `fi`, not `ﬁ`); soft hyphens show as `-`.
- **Reading order** applies Breuel's rules to lines (not blocks): a line comes before another below it that it overlaps horizontally, or before one to its right unless a line between them spans both. Two-column papers read column by column, full-width headings restart the columns. Lines in other directions than the dominant one (rotated figure labels, margin stamps) read after it.
- **Separators**: `\n` between lines, a space for gaps over 0.15 em or a space glyph the PDF drew; copy joins pages with a blank line.

Known exceptions: vertical CJK text set with horizontal fonts and per-glyph positioning (Chrome's print of `writing-mode: vertical-rl`) reads one character per line, like `pdftotext`; real vertical fonts (Identity-V) follow their writing mode. Author grids in papers read row by row.

## Risks and open questions

- **Extraction quality is the main risk.** `hayro` has no built-in text API; reading order, multi-column layouts, ligatures, missing ToUnicode maps, Type3 fonts, vertical/CJK writing and rotated text all need the WP0 prototype to validate. If `hayro` is insufficient, Pdfium behind `PdfEngine` is the fallback, at the cost of shipping a native library per OS (the trade-off that favoured `hayro` initially).
- **Reading order vs geometry.** Text can be drawn in arbitrary order; the text layer should order lines/blocks geometrically, not just by drawing order. Two-column and form layouts need explicit column handling; RTL and vertical writing modes may need follow-up rules.
- **Search across line breaks and hyphenation.** Standard PDF find usually treats line wraps as whitespace and may match hyphenated words across lines. Decide the normalization rules in WP0/WP3 and test them against the real documents.
- **Glyph boxes and transforms.** The bitmap is rendered through `page.initial_transform(true)`, crop box and zoom bucket; glyph transforms must go through the same mapping. Rotated pages, crop offsets and hinting/scaling differences can make highlight edges drift; verify against rendered ink and account for bitmap bucket vs logical page coordinates.
- **Unmapped glyphs and invisible text.** Glyphs without Unicode, duplicate/shadow text, hidden OCR layers or annotations can pollute search; skip unmapped glyphs and validate whether invisible text render modes should be excluded.
- **Large documents.** Cache text separately from bitmaps with a bounded budget; avoid holding all pages if not needed. Search should stream results and remain cancellable on query change/tab close.
- **Copy formatting.** Decide line/page separators and whether synthetic spaces or dehyphenation are applied on copy; keep the same rules documented and tested.
