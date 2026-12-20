//! Audio or video on one local file (`NERVE_GPUI_MEDIA_PREVIEW=<path>`),
//! run without a daemon and with the local-file [`RangeSource`] (the app
//! reads files through the daemon). `NERVE_GPUI_MEDIA_AUTOPLAY=1` starts
//! playback; the ffmpeg setting is kept in a throwaway storage file under
//! the temp directory unless `NERVE_GPUI_STORAGE` is set.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui::prelude::*;
use gpui::{
    AnyView, App, Bounds, Context, IntoElement, Render, TitlebarOptions, Window, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;
use nerve_ui::{Assets, Theme, ThemeId};

use super::frame_stats::StatsRoot;
use crate::local_storage::LocalStorage;
use crate::media::{AudioView, LocalFileSource, MediaKind, VideoView};

pub fn run(path: PathBuf, theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    let source = Arc::new(
        LocalFileSource::open(&path).with_context(|| format!("opening {}", path.display()))?,
    );
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kind = MediaKind::detect(&name, None).unwrap_or(MediaKind::Video);
    let autoplay = std::env::var_os("NERVE_GPUI_MEDIA_AUTOPLAY").is_some_and(|v| v != "0");
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            log::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        nerve_ui::prelude::bind_modal_keys(cx);
        nerve_ui::text_area::bind_keys(cx);
        LocalStorage::init(&std::env::temp_dir().join("nerve-media-preview"), cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("Media preview: {name}").into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let view: AnyView = match kind {
                    MediaKind::Audio => {
                        let v = cx.new(|cx| AudioView::new(source, &name, cx).with_open_action());
                        if autoplay {
                            v.update(cx, |v, cx| v.play(cx));
                        }
                        v.into()
                    }
                    MediaKind::Video => {
                        let v = cx.new(|cx| VideoView::new(source, &name, cx).with_open_action());
                        if autoplay {
                            v.update(cx, |v, cx| v.play(cx));
                        }
                        v.into()
                    }
                };
                let _ = window;
                let root = cx.new(|_| Root { view });
                cx.new(|cx| StatsRoot::new(root, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

struct Root {
    view: AnyView,
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(self.view.clone())
    }
}
