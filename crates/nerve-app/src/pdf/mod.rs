//! The PDF view of the file tab: pages from an in-memory PDF, rendered by
//! `hayro` on a background executor
//! into a DPI-bucketed LRU bitmap cache, with floating chrome only.
//!
//! The view does no I/O: the host (the file tab) downloads the bytes from the
//! daemon and passes them to [`PdfView::new`].

mod cache;
mod engine;
mod find;
mod fonts;
mod hayro_engine;
mod hayro_text;
mod password;
mod select;
mod text;
mod text_store;
mod view;
mod view_text;
mod zoom;

#[allow(unused_imports)]
pub use self::view::{PdfEvent, PdfView, bind_keys};

/// Each page's text, or why it has none, for the text dump of the dev tools
/// (`NERVE_GPUI_PDF_TEXT`).
pub fn page_texts(
    bytes: std::sync::Arc<[u8]>,
    password: Option<&str>,
) -> Result<impl Iterator<Item = Result<String, String>>, String> {
    let engine = hayro_engine::open(bytes, password).map_err(|e| format!("{e:?}"))?;
    let count = engine.page_sizes().len();
    Ok((0..count).map(move |ix| engine.extract_text(ix).map(|page| page.text)))
}

/// Page `index` rendered at `scale` with its character boxes outlined (red
/// ink, blue spaces), for checking that the text layer lines up with the
/// bitmap (`NERVE_GPUI_PDF_TEXT_BOXES`).
pub fn text_boxes_png(
    bytes: std::sync::Arc<[u8]>,
    password: Option<&str>,
    index: usize,
    scale: f32,
) -> Result<image::RgbaImage, String> {
    let engine = hayro_engine::open(bytes, password).map_err(|e| format!("{e:?}"))?;
    let bitmap = engine.render_page(index, scale)?;
    let text = engine.extract_text(index)?;
    let mut rgba = bitmap.bgra;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let mut img =
        image::RgbaImage::from_raw(bitmap.width, bitmap.height, rgba).ok_or("bad bitmap size")?;
    let (w, h) = (img.width() as i64, img.height() as i64);
    for c in &text.chars {
        let colour = match c.kind {
            text::CharKind::Glyph => image::Rgba([230, 0, 0, 255]),
            text::CharKind::Space => image::Rgba([0, 90, 255, 255]),
            text::CharKind::Break => continue,
        };
        let r = c.rect;
        let (x0, y0, x1, y1) = (
            (r.x0 * scale) as i64,
            (r.y0 * scale) as i64,
            (r.x1 * scale) as i64,
            (r.y1 * scale) as i64,
        );
        let mut put = |x: i64, y: i64| {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                img.put_pixel(x as u32, y as u32, colour);
            }
        };
        for x in x0..=x1 {
            put(x, y0);
            put(x, y1);
        }
        for y in y0..=y1 {
            put(x0, y);
            put(x1, y);
        }
    }
    Ok(img)
}
