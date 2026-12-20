//! The PDF view of the file tab (docs/proposals/native-file-viewer/pdf.md):
//! pages from an in-memory PDF, rendered by `hayro` on a background executor
//! into a DPI-bucketed LRU bitmap cache, with floating chrome only.
//!
//! The view does no I/O: the host (the file tab) downloads the bytes from the
//! daemon and passes them to [`PdfView::new`].

mod cache;
mod engine;
mod fonts;
mod hayro_engine;
mod password;
mod view;
mod zoom;

#[allow(unused_imports)]
pub use self::view::{PdfEvent, PdfView, bind_keys};
