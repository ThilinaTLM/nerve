//! The seam between the PDF view and a PDF library. `hayro` is the one
//! implementation ([`super::hayro_engine`]); a Pdfium backend would be
//! another, if damaged files or forms ever matter.

use std::sync::Arc;

/// A page's size in PDF points (1/72 inch), rotation applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// A rendered page: BGRA, 8 bits per channel, opaque (the page is painted on
/// white), the byte order gpui uploads.
pub struct PageBitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The file is encrypted and no password was given.
    PasswordRequired,
    /// The password given doesn't open the file.
    WrongPassword,
    /// Damaged, or uses something the engine can't read (the reason).
    Unreadable(String),
}

/// Text of one glyph run on a page, in page points (top-left origin). Reserved
/// for text selection and find (WP8); no engine produces them yet.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphRun {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// An open document. Methods are called from background threads.
pub trait PdfEngine: Send + Sync {
    fn page_sizes(&self) -> &[PageSize];

    /// Renders page `index` at `scale` bitmap pixels per point.
    fn render_page(&self, index: usize, scale: f32) -> Result<PageBitmap, String>;

    /// True once a render needed a font that isn't installed.
    fn missing_fonts(&self) -> bool;

    #[allow(dead_code)]
    fn glyph_runs(&self, _index: usize) -> Vec<GlyphRun> {
        Vec::new()
    }
}

pub type SharedEngine = Arc<dyn PdfEngine>;
