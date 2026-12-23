//! The seam between the PDF view and a PDF library. `hayro` is the one
//! implementation ([`super::hayro_engine`]); a Pdfium backend would be
//! another, if damaged files or forms ever matter.

use std::sync::Arc;

pub use super::text::PageText;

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

/// An open document. Methods are called from background threads.
pub trait PdfEngine: Send + Sync {
    fn page_sizes(&self) -> &[PageSize];

    /// Renders page `index` at `scale` bitmap pixels per point.
    fn render_page(&self, index: usize, scale: f32) -> Result<PageBitmap, String>;

    /// True once a render needed a font that isn't installed.
    fn missing_fonts(&self) -> bool;

    /// The text of page `index` in reading order, in page points. Runs on
    /// its own worker, so it never waits behind renders.
    fn extract_text(&self, index: usize) -> Result<PageText, String>;
}

pub type SharedEngine = Arc<dyn PdfEngine>;
