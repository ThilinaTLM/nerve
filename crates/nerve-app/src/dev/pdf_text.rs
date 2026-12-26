//! `NERVE_GPUI_PDF_TEXT=<path>` (optional `NERVE_GPUI_PDF_PASSWORD`): prints
//! the text layer of every page, as copy and find see it, with a form feed
//! between pages and the extraction time per page on stderr. For checking
//! reading order and spacing against other extractors (`pdftotext`).
//!
//! With `NERVE_GPUI_PDF_TEXT_BOXES=<page>:<out.png>` it instead writes that
//! page (1-based) rendered at 2× with every character box outlined.

use std::io::Write as _;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context as _, Result, anyhow};

pub fn run(path: &Path) -> Result<()> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let password = std::env::var("NERVE_GPUI_PDF_PASSWORD").ok();
    if let Ok(spec) = std::env::var("NERVE_GPUI_PDF_TEXT_BOXES") {
        let (page, out) = spec
            .split_once(':')
            .context("NERVE_GPUI_PDF_TEXT_BOXES is <page>:<out.png>")?;
        let page: usize = page.parse().context("page number")?;
        let img =
            crate::pdf::text_boxes_png(bytes.into(), password.as_deref(), page.max(1) - 1, 2.0)
                .map_err(|e| anyhow!(e))?;
        img.save(out).with_context(|| format!("writing {out}"))?;
        return Ok(());
    }
    let start = Instant::now();
    let pages =
        crate::pdf::page_texts(bytes.into(), password.as_deref()).map_err(|e| anyhow!(e))?;
    let mut out = std::io::stdout().lock();
    let (mut count, mut slowest) = (0usize, (0usize, 0f64));
    let mut last = Instant::now();
    for (ix, page) in pages.enumerate() {
        let ms = last.elapsed().as_secs_f64() * 1000.0;
        if ms > slowest.1 {
            slowest = (ix, ms);
        }
        match page {
            Ok(text) => write!(out, "{text}\n\u{c}")?,
            Err(e) => write!(out, "[page {}: {e}]\n\u{c}", ix + 1)?,
        }
        count += 1;
        last = Instant::now();
    }
    let total = start.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "{count} pages in {total:.0} ms ({:.1} ms/page), slowest page {} at {:.1} ms",
        total / count.max(1) as f64,
        slowest.0 + 1,
        slowest.1
    );
    Ok(())
}
