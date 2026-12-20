//! A raster image in the pan and zoom view (`ImageView.svelte`): zoom to
//! fit, 100%, zoom in and out, a transparency checkerboard, Copy image and
//! the `W×H · PNG · 1.2 MB` readout. The bytes come from the host; decoding
//! happens off the main thread.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, ElementId, EventEmitter, ImageSource,
    IntoElement, ObjectFit, Render, SharedString, Styled as _, StyledImage as _, Task, Window, img,
};
use nerve_ui::media::ZoomableMedia;

use super::chrome::Chrome;
use super::common;
use super::decode::{Decoded, decode};

pub enum ImageViewEvent {
    /// The bytes cannot be shown; the host offers Open in default app instead.
    Failed(SharedString),
}

enum State {
    Empty,
    Ready(Arc<Decoded>, Arc<[u8]>),
    Failed(SharedString),
}

pub struct ImageView {
    id: ElementId,
    state: State,
    chrome: Chrome,
    decoding: Option<Task<()>>,
}

impl EventEmitter<ImageViewEvent> for ImageView {}

impl ImageView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            id: ElementId::NamedInteger("image-view".into(), cx.entity_id().as_u64()),
            state: State::Empty,
            chrome: Chrome::default(),
            decoding: None,
        }
    }

    pub fn with_bytes(bytes: Arc<[u8]>, cx: &mut Context<Self>) -> Self {
        let mut view = Self::new(cx);
        view.set_bytes(bytes, cx);
        view
    }

    pub fn set_chrome(&mut self, chrome: Chrome, cx: &mut Context<Self>) {
        self.chrome = chrome;
        cx.notify();
    }

    /// Shows `bytes`. The previous image stays until the new one is decoded.
    pub fn set_bytes(&mut self, bytes: Arc<[u8]>, cx: &mut Context<Self>) {
        self.decoding = Some(cx.spawn(async move |this, cx| {
            let source = bytes.clone();
            let result = cx.background_spawn(async move { decode(&source) }).await;
            this.update(cx, |this, cx| {
                this.decoding = None;
                let previous = std::mem::replace(
                    &mut this.state,
                    match result {
                        Ok(decoded) => State::Ready(Arc::new(decoded), bytes),
                        Err(error) => {
                            let error = SharedString::from(error);
                            cx.emit(ImageViewEvent::Failed(error.clone()));
                            State::Failed(error)
                        }
                    },
                );
                if let State::Ready(decoded, _) = previous {
                    cx.drop_image(decoded.image.clone(), None);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Frees the picture's texture; call when the tab closes.
    pub fn release(&mut self, cx: &mut App) {
        if let State::Ready(decoded, _) = std::mem::replace(&mut self.state, State::Empty) {
            cx.drop_image(decoded.image.clone(), None);
        }
    }
}

impl Render for ImageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut media = ZoomableMedia::new(self.id.clone(), "Image")
            .max_fit_scale(1.)
            .wheel_zoom(true)
            .transparency_toggle();
        if let Some(item) = common::slot(&self.chrome.top_start, window, cx) {
            media = media.top_start(item);
        }
        if let Some(item) = common::slot(&self.chrome.top_end, window, cx) {
            media = media.top_end(item);
        }
        match &self.state {
            State::Empty => media.overlay(common::busy(cx)),
            State::Failed(error) => media.overlay(common::message(
                "This image can't be previewed",
                error.clone(),
                cx,
            )),
            State::Ready(decoded, bytes) => {
                let picture = decoded.image.clone();
                let (format, bytes) = (decoded.format, bytes.clone());
                media
                    .content(
                        decoded.width as f32,
                        decoded.height as f32,
                        move |_, _, _| {
                            img(ImageSource::Render(picture))
                                .size_full()
                                .object_fit(ObjectFit::Fill)
                                .into_any_element()
                        },
                    )
                    .info(decoded.readout())
                    .on_copy("Copy image", move |_, cx| {
                        let image = gpui::Image::from_bytes(format, bytes.to_vec());
                        cx.write_to_clipboard(ClipboardItem::new_image(&image));
                    })
            }
        }
    }
}
