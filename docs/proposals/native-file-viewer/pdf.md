# PDF

Part of [Native file viewer, editor and previews](README.md). Controls follow [Floating chrome](floating-chrome.md).

## Decision: `hayro`

The PoC compared `hayro` 0.10.0 with `pdfium-render` 0.9.8 over Pdfium chromium/8206, on 19 pages from 14 PDFs, at 150 DPI in release builds. The PoC lives outside the repo, in `/tmp/pdf-poc`.

**Test set:** an arXiv paper with math, the IRS W-9 form, a 220-page Japanese document with embedded fonts, and the 756-page PDF 1.7 spec. From pdf.js test files: blend modes, shadings, transparency, PDF 2.0, AES-256 encryption, CCITT, JPX and scans.

|                                | hayro 0.10                                                                                       | Pdfium                                                                         |
| ------------------------------ | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| Visual fidelity                | Matches Pdfium on everything above; differing pixels ≤ 2.4%, all anti-aliasing                   | Reference                                                                      |
| Render time per page (150 DPI) | 30–260 ms, often 2–5× slower than Pdfium on text-heavy pages                                     | 20–100 ms (1.7 s for the first page, cold)                                     |
| Peak memory                    | 20–56 MB                                                                                         | 31–49 MB                                                                       |
| Non-embedded CJK fonts         | Blank unless we supply a font resolver                                                           | Correct                                                                        |
| Damaged xref                   | Fails to open                                                                                    | Reconstructs it                                                                |
| Text extraction, find          | None built in. Glyphs and their Unicode are reachable through `Device::draw_glyph_run`.          | Full API                                                                       |
| Forms                          | Draws existing appearances; no filling                                                           | Full                                                                           |
| Shipping                       | Pure Rust, no `unsafe`, about +7 MB binary, `Apache-2.0 OR MIT` (all 89 dependencies permissive) | A native library per OS (8–9 MB each), loaded at runtime, signed and notarized |
| wasm32                         | Builds unchanged                                                                                 | A separate Emscripten module that our Rust wasm can't link                     |

`hayro` wins for this product. It renders as well as Pdfium on real documents, ships inside the binary on every OS, and builds for wasm. Its gaps are bounded and ours to fill, as described below. We won't add Pdfium as a second backend unless damaged files or forms turn out to matter. If they do, the `PdfEngine` trait below allows it.

## Design

- **Bytes:** the whole file through `/api/filesystem/media`, with download progress, because `hayro` parses from a byte slice. Files over 200 MB ask before downloading, which matters for a remote daemon.
- **Engine:** `nerve-app/src/pdf/` wraps `hayro` behind a small `PdfEngine` trait (open, page count, page sizes, render page at scale, glyph runs). Rendering runs on a background executor and is never on the UI thread.
- **Fonts:** a `font_resolver` serves fallback queries. CJK `CidFamily` queries resolve from system fonts through gpui's text system or font-kit (Noto CJK and platform CJK fonts). When nothing matches, a notice says "Some text uses fonts that aren't installed" instead of failing silently. Latin fallbacks use `hayro`'s bundled standard-14 substitutes.
- **View:**
  - Pages are a virtualized `list`, because pages vary in size.
  - Zoom renders at a DPI bucket (×1, ×1.5, ×2, … of 96 DPI, times the window scale), so zooming reuses cached bitmaps and re-renders only when a bucket changes. The cached bitmap is scaled in the meantime.
  - The cache is an LRU keyed by (page, bucket), with a memory budget (default 256 MB). Visible pages render first, then ±1 page.
- **Controls:**
  - `top_start`: Page N / M, which opens a small go-to-page `FloatingPanel`.
  - `bottom_end`: zoom in, zoom out, fit width, fit page.
  - Keyboard: PgUp/PgDn, Home/End, Ctrl/Cmd +/−/0.
- **Encrypted files:** a password `FloatingPanel`. The password is kept in memory only for this tab.
- **Failures:** a damaged or unsupported file shows the binary `EmptyState` with the parser's reason, Open… and Copy path.
- **Licence notices:** the Foxit font licence (`hayro-font/assets/LICENSE_FOXIT`) and the ICC profile licence (CGATS) go into the third-party notices. The licence check runs before WP5 lands.

## Later: text selection and find (WP8)

- Build text lines from `draw_glyph_run`: glyph boxes plus `as_unicode()`, grouped into words and lines by baseline and gap.
- Feed them into `nerve_ui::selection` as one `Selectable` text per page, positioned over the bitmap.
- Find runs over the extracted text and highlights boxes.
- The PoC didn't build this, so its cost and quality are the risk. A prototype on the arXiv paper and the CJK document decides whether it's good enough, or whether this is the point where Pdfium's text API earns a backend.
