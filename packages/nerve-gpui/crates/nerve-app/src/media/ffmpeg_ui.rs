//! The "needs ffmpeg" state and the "Set ffmpeg location" panel, shared by
//! the video and Opus audio views. A view embeds one [`FfmpegGate`] as a
//! last, full-size child: while ffmpeg is missing it shows the empty state,
//! and its panel floats over the view whenever it is opened.

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{App, Context, Entity, EventEmitter, PathPromptOptions, SharedString, Window, div};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use super::ffmpeg::{self, FfmpegTools, SETTING_KEY};
use crate::local_storage::LocalStorage;

pub enum GateEvent {
    /// ffmpeg and ffprobe were found (also after a Retry or a new setting).
    Ready(Arc<FfmpegTools>),
    Missing,
    /// The missing-ffmpeg state's "Open in default app" (the host opens the file).
    Open,
    /// The missing-ffmpeg state's "Copy path".
    CopyPath,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Idle,
    Running,
}

pub struct FfmpegGate {
    /// "Video preview needs ffmpeg" or "Audio preview of Opus needs ffmpeg".
    title: SharedString,
    tools: Option<Arc<FfmpegTools>>,
    checked: bool,
    check: Check,
    panel_open: bool,
    input: Entity<TextArea>,
    error: Option<SharedString>,
    saving: bool,
    focus_pending: bool,
    _subscription: gpui::Subscription,
}

impl EventEmitter<GateEvent> for FfmpegGate {}

pub fn stored_setting(cx: &App) -> Option<String> {
    LocalStorage::get::<String>(cx, SETTING_KEY).filter(|s| !s.trim().is_empty())
}

impl FfmpegGate {
    pub fn new(title: &str, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextArea::new(cx)
                .accessible_name("ffmpeg location")
                .single_line(true)
        });
        let subscription = cx.subscribe(&input, |this: &mut Self, _, event, cx| {
            if matches!(event, TextAreaEvent::Submit) {
                this.save(cx);
            }
        });
        Self {
            title: title.to_string().into(),
            tools: None,
            checked: false,
            check: Check::Idle,
            panel_open: false,
            input,
            error: None,
            saving: false,
            focus_pending: false,
            _subscription: subscription,
        }
    }

    pub fn tools(&self) -> Option<Arc<FfmpegTools>> {
        self.tools.clone()
    }

    /// Whether the first lookup finished (found or not).
    pub fn checked(&self) -> bool {
        self.checked
    }

    /// Looks for ffmpeg on a background thread; emits `Ready` or `Missing`.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.check == Check::Running {
            return;
        }
        self.check = Check::Running;
        let setting = stored_setting(cx);
        cx.notify();
        let task = cx.background_spawn(async move { ffmpeg::resolve(setting) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.check = Check::Idle;
                this.checked = true;
                this.tools = found.clone();
                cx.emit(match found {
                    Some(tools) => GateEvent::Ready(tools),
                    None => GateEvent::Missing,
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Retry: forgets the session's answer and looks again.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        ffmpeg::clear_cache();
        self.tools = None;
        self.check(cx);
    }

    pub fn show_panel(&mut self, cx: &mut Context<Self>) {
        let current = stored_setting(cx).unwrap_or_default();
        self.input.update(cx, |i, cx| i.set_text(current, cx));
        self.error = None;
        self.panel_open = true;
        self.focus_pending = true;
        cx.notify();
    }

    fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel_open = false;
        self.error = None;
        cx.notify();
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: false,
            prompt: Some("Choose ffmpeg".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| {
                    let text = path.to_string_lossy().into_owned();
                    this.input.update(cx, |i, cx| i.set_text(text, cx));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Validates with `-version`, saves to `LocalStorage` and looks again.
    fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let text = self.input.read(cx).text().trim().to_string();
        if text.is_empty() {
            // An empty field clears the setting.
            LocalStorage::set(cx, SETTING_KEY, "");
            self.close_panel(cx);
            self.retry(cx);
            return;
        }
        self.saving = true;
        self.error = None;
        cx.notify();
        let checked = text.clone();
        let task = cx.background_spawn(async move { ffmpeg::validate_setting(&checked) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(_) => {
                        LocalStorage::set(cx, SETTING_KEY, &text);
                        this.close_panel(cx);
                        this.retry(cx);
                    }
                    Err(e) => {
                        this.error = Some(e.into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn panel(&self, cx: &mut Context<Self>) -> FloatingPanel {
        FloatingPanel::new("ffmpeg-location-panel", "ffmpeg location")
            .size(FloatingPanelSize::Large)
            .child(
                v_flex()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .child(
                        TextInput::new(&self.input)
                            .label("ffmpeg location")
                            .hint("Folder with ffmpeg and ffprobe, or the ffmpeg binary.")
                            .error(self.error.clone()),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("ffmpeg-browse", "Browse")
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener(|this, _, _, cx| this.browse(cx))),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("ffmpeg-cancel", "Cancel")
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener(|this, _, _, cx| this.close_panel(cx))),
                            )
                            .child(
                                Button::new(
                                    "ffmpeg-save",
                                    if self.saving { "Checking…" } else { "Save" },
                                )
                                .style(ButtonStyle::Solid)
                                .disabled(self.saving)
                                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                            ),
                    ),
            )
    }
}

impl Render for FfmpegGate {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if std::mem::take(&mut self.focus_pending) {
            let handle = gpui::Focusable::focus_handle(self.input.read(cx), cx);
            window.focus(&handle, cx);
        }
        let missing = self.checked && self.tools.is_none();
        let mut layer = FloatingLayer::new();
        if self.panel_open {
            layer = layer.top_end_below(self.panel(cx));
        }
        let c = &cx.theme().colors;
        div()
            .absolute()
            .inset_0()
            .when(missing, |el| el.bg(c.surface.editor).v_flex())
            .when(missing, |el| {
                el.child(
                    EmptyState::new(
                        format!("{}. Install ffmpeg, or set its location.", self.title),
                        "Nerve decodes with a separate ffmpeg program, which it looks for \
                         in its setting, the PATH and the usual install folders.",
                    )
                    .icon(IconName::VideoOff)
                    .action(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("ffmpeg-open", "Open in default app")
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(GateEvent::Open))),
                            )
                            .child(
                                Button::new("ffmpeg-copy", "Copy path")
                                    .style(ButtonStyle::Outlined)
                                    .on_click(
                                        cx.listener(|_, _, _, cx| cx.emit(GateEvent::CopyPath)),
                                    ),
                            )
                            .child(
                                Button::new("ffmpeg-retry", "Retry")
                                    .icon(IconName::RefreshCw)
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
                            )
                            .child(
                                Button::new("ffmpeg-set", "Set ffmpeg location")
                                    .style(ButtonStyle::Filled)
                                    .on_click(cx.listener(|this, _, _, cx| this.show_panel(cx))),
                            ),
                    ),
                )
            })
            .child(layer)
    }
}
