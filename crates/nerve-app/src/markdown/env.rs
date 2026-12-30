//! What a document needs from the view hosting it: where its links go and
//! the images it shows. The transcript has neither (`links` opens its
//! links, images are chips that open them); a file tab supplies both.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, RenderImage};

/// An image of a document, as the host has it.
#[derive(Clone)]
pub enum ImageState {
    Loading,
    Ready {
        image: Arc<RenderImage>,
        /// The image's own size in pixels (the shown raster may be a
        /// downscaled copy).
        width: u32,
        height: u32,
    },
    Failed,
}

pub type LinkHandler = Rc<dyn Fn(&str, &mut App)>;
pub type ImageLookup = Rc<dyn Fn(&str, &App) -> ImageState>;

/// Links and images of a document shown in a file tab.
#[derive(Clone)]
pub struct DocEnv {
    /// A file's page: headings scale and blocks are spaced for reading.
    pub page: bool,
    /// A link was clicked, with its `href` as written.
    pub open_link: LinkHandler,
    /// The state of the image written as `src`.
    pub image: ImageLookup,
}
