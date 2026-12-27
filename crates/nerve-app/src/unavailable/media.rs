//! No audio or video in a browser yet: playback needs threads, ffmpeg and an
//! audio device. `capabilities().media` keeps the file tab from opening one.

use std::sync::Arc;

use gpui::{Context, EventEmitter, IntoElement, Render, Window};
use nerve_client::DaemonTarget;

pub enum MediaEvent {
    #[expect(dead_code)] // the file tab handles them; nothing sends them here
    Open,
    #[expect(dead_code)]
    CopyPath,
    #[expect(dead_code)]
    More(gpui::Point<gpui::Pixels>),
}

pub struct DaemonSource;

impl DaemonSource {
    pub fn new(_: DaemonTarget, _: String, _: String, _: u64, _: Option<String>) -> Self {
        Self
    }
}

macro_rules! view {
    ($name:ident, $($arg:ty),*) => {
        pub enum $name {}

        impl $name {
            pub fn new($(_: $arg,)* _cx: &mut Context<Self>) -> Self {
                unreachable!("capabilities().media is false")
            }

            pub fn with_open_action(self) -> Self {
                self
            }

            pub fn show_ffmpeg_location(&mut self, _cx: &mut Context<Self>) {}
        }

        impl EventEmitter<MediaEvent> for $name {}

        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                gpui::Empty
            }
        }
    };
}

view!(AudioView, Arc<DaemonSource>, &str);
view!(VideoView, Arc<DaemonSource>);
