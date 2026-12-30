//! Rendered and image previews of a file tab: Markdown, Mermaid, SVG and
//! raster images.
//!
//! These are views over bytes or text the host gives them. None of them does
//! daemon or disk I/O: a Markdown file's images arrive through the host's
//! [`ResourceLoader`]. Their floating chrome is one `FloatingLayer` per view;
//! the host adds its own items (Save, More) through [`Chrome`].
//!
//! Text views (`MarkdownFileView`, `MermaidFileView`, `SvgFileView`) take the
//! draft and render it after a short pause. The file tab picks the default
//! mode with [`renders_empty`] (a document that shows nothing opens in
//! Source).

#![allow(unused_imports)] // The host (file tab) uses the full API.

mod chrome;
mod common;
mod decode;
mod doc_select;
mod front_matter;
mod image_view;
mod loader;
mod markdown_view;
mod mermaid_view;
mod paths;
mod svg_view;

pub use chrome::{Chrome, ChromeSlot};
#[cfg(test)]
pub(crate) use decode::svg_renderer;
pub use decode::{Decoded, MAX_TEXTURE_SIDE, decode, format_size};
pub use image_view::{ImageView, ImageViewEvent};
pub use loader::{ResourceLoader, SharedLoader};
pub use markdown_view::{MarkdownFileEvent, MarkdownFileView, ReadingWidth};
pub use mermaid_view::MermaidFileView;
pub use paths::{
    FileLink, file_link, front_matter_len, renders_empty, resolve_relative, without_front_matter,
};
pub use svg_view::SvgFileView;
