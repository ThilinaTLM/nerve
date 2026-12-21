//! Audio and video playback for the file tab (docs/proposals/
//! native-file-viewer/media.md). The views read bytes through a
//! [`RangeSource`], so they work the same for a daemon on another machine.
//!
//! - [`AudioView`]: symphonia + rodio, plus ffmpeg for Opus.
//! - [`VideoView`]: ffmpeg child processes behind a loopback [`relay`].

pub mod audio_decode;
pub mod audio_view;
pub mod clock;
pub mod ffmpeg;
pub mod ffmpeg_ui;
pub mod pcm;
pub mod pipeline;
pub mod probe;
pub mod relay;
pub mod source;
pub mod transport;
pub mod video_view;

pub use audio_view::AudioView;
pub use source::LocalFileSource;
#[allow(unused_imports)]
pub use source::RangeSource;
pub use video_view::VideoView;

/// What the file tab's chrome must do for a media view.
pub enum MediaEvent {
    /// "Open in default app" (or "Open a copy" for a remote daemon).
    Open,
    /// "Copy path" of the missing-ffmpeg state.
    CopyPath,
    /// The More button was pressed at this point: the host shows its menu
    /// (Set ffmpeg location, Copy path).
    More(gpui::Point<gpui::Pixels>),
}

/// Which view a file opens in, from its name and the server's content type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Audio,
    Video,
}

impl MediaKind {
    pub fn detect(name: &str, content_type: Option<&str>) -> Option<MediaKind> {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
        match ext.as_str() {
            "mp3" | "wav" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "aac" | "weba" => {
                Some(MediaKind::Audio)
            }
            "mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" | "ogv" | "mpg" | "mpeg" | "ts" => {
                // `.mp4` and `.webm` may hold only sound.
                if content_type.is_some_and(|t| t.starts_with("audio/")) {
                    Some(MediaKind::Audio)
                } else {
                    Some(MediaKind::Video)
                }
            }
            _ => None,
        }
    }
}
