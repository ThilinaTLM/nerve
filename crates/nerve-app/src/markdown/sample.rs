//! `NERVE_GPUI_MARKDOWN_SAMPLE=1`: a window of Markdown samples that needs no
//! daemon data. `=stream` also appends the text on a timer, like a streamed
//! message, and starts over after a pause, so a recording started late still
//! sees the whole stream. The same text is `sample.md`, which the web renders for the
//! side-by-side check.

use std::time::Duration;

use gpui::TaskExt as _;
use gpui::{
    App, AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, WindowOptions, div, px, size,
};
use gpui_platform::application;
use nerve_ui::style::CONTENT_INSET;
use nerve_ui::{ActiveTheme, Assets, Theme, ThemeId};

use super::MarkdownDoc;

pub const SAMPLE: &str = include_str!("sample.md");

/// Characters appended per tick when streaming.
const STREAM_CHARS: usize = 10;
const STREAM_TICK: Duration = Duration::from_millis(30);
/// The finished text stays this long before the stream starts over.
const STREAM_PAUSE: Duration = Duration::from_secs(3);

pub struct MarkdownSample {
    doc: MarkdownDoc,
    /// Bytes of [`SAMPLE`] shown so far while streaming.
    shown: usize,
}

impl MarkdownSample {
    pub fn new(stream: bool, cx: &mut Context<Self>) -> Self {
        if stream {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(STREAM_TICK).await;
                    let done = this
                        .update(cx, |this, cx| {
                            let mut end = (this.shown + STREAM_CHARS).min(SAMPLE.len());
                            while !SAMPLE.is_char_boundary(end) {
                                end += 1;
                            }
                            this.shown = end;
                            let done = end == SAMPLE.len();
                            this.doc.update(&SAMPLE[..end], !done);
                            cx.notify();
                            done
                        })
                        .unwrap_or(true);
                    if done {
                        cx.background_executor().timer(STREAM_PAUSE).await;
                        let open = this
                            .update(cx, |this, cx| {
                                this.shown = 0;
                                this.doc.update("", true);
                                cx.notify();
                            })
                            .is_ok();
                        if !open {
                            break;
                        }
                    }
                }
            })
            .detach();
            Self {
                doc: MarkdownDoc::new("", true),
                shown: 0,
            }
        } else {
            Self {
                doc: MarkdownDoc::new(SAMPLE, false),
                shown: SAMPLE.len(),
            }
        }
    }
}

impl Render for MarkdownSample {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        div()
            .id("markdown-sample")
            .size_full()
            .bg(cx.theme().colors.surface.editor)
            .overflow_y_scroll()
            // A sideways wheel over a table or code block must not also
            // scroll the page.
            .restrict_scroll_to_axis()
            .px(CONTENT_INSET)
            .py_4()
            .child(self.doc.render(cx))
    }
}

/// Opens the sample in its own window, without a daemon. `mode` is the value
/// of `NERVE_GPUI_MARKDOWN_SAMPLE`: `stream` streams the text in.
pub fn run(mode: &str, theme: Option<ThemeId>, window_size: (f32, f32)) {
    let stream = mode == "stream";
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme.unwrap_or(ThemeId::NerveDark)));
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                // The nerve-qa driver finds its window by this title.
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Nerve".into()),
                    ..Default::default()
                }),
                app_id: Some(crate::desktop_identity::APP_ID.into()),
                ..Default::default()
            },
            move |_, cx| cx.new(|cx| MarkdownSample::new(stream, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
