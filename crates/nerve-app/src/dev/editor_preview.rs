//! The code editor on one file (`NERVE_GPUI_EDITOR_PREVIEW=<path>`), run
//! without a daemon. Mod+S writes the file directly (the real version goes
//! through the daemon)
//! and the file's mtime is polled every second for the "Changed on disk"
//! notice.
//!
//! The editor pane has no header or footer rows. The line at the bottom of
//! this window is the preview's stand-in for the shell's status bar, which
//! owns the cursor, indentation, line-ending, encoding and language readouts
//! in the app.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result};
use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, px, size,
};
use gpui_platform::application;
use nerve_ui::code_editor::{CodeEditorEvent, CodeEditorPane, PaneEvent};
use nerve_ui::prelude::*;
use nerve_ui::{Assets, Theme, ThemeId};

use crate::code_syntax;
use crate::markdown::highlight::language_for_path;

pub fn run(path: PathBuf, theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    let started = Instant::now();
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    tracing::warn!(
        "editor preview: read {} bytes in {:?}",
        bytes.len(),
        started.elapsed()
    );
    application().with_assets(Assets).run(move |cx: &mut App| {
        super::start_perf(cx);
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        nerve_ui::code_editor::bind_keys(cx);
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
                    // "Nerve" first: the nerve-qa driver finds the window by that title.
                    title: Some(format!("Nerve editor preview: {}", path.display()).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Preview::new(path, text, started, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

struct Preview {
    pane: Entity<CodeEditorPane>,
    path: PathBuf,
    mtime: Option<SystemTime>,
    started: Instant,
    painted: bool,
    status: String,
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Preview {
    fn new(
        path: PathBuf,
        text: String,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let language = language_for_path(&path.to_string_lossy());
        let pane = cx.new(|cx| CodeEditorPane::new(code_syntax::factory(), window, cx));
        let opened = Instant::now();
        pane.update(cx, |pane, cx| {
            pane.editor()
                .update(cx, |editor, cx| editor.open(&text, language, window, cx));
        });
        tracing::warn!("editor preview: open() took {:?}", opened.elapsed());
        let editor = pane.read(cx).editor().clone();
        cx.subscribe(&editor, |this, editor, event: &CodeEditorEvent, cx| {
            match event {
                CodeEditorEvent::Changed | CodeEditorEvent::CursorMoved { .. } => {
                    this.status = status_line(&editor, cx);
                    cx.notify();
                }
                // The preview's stand-in for the file tab's save-on-blur.
                _ => {}
            }
        })
        .detach();
        cx.subscribe_in(
            &pane,
            window,
            |this, pane, event: &PaneEvent, window, cx| match event {
                PaneEvent::SaveRequested => this.save(pane, cx),
                PaneEvent::ReloadRequested => this.reload(pane, window, cx),
                PaneEvent::OverwriteRequested
                | PaneEvent::CompareRequested
                | PaneEvent::MoreItem(_)
                | PaneEvent::WrapChanged(_)
                | PaneEvent::HighlightOccurrencesChanged(_)
                | PaneEvent::SearchOptionsChanged(_) => {}
            },
        )
        .detach();
        // Poll the file's mtime once a second.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update(cx, |this, cx| {
                    let now = mtime(&this.path);
                    if now != this.mtime {
                        this.mtime = now;
                        this.pane
                            .update(cx, |pane, cx| pane.set_external_change(true, cx));
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let status = status_line(&editor, cx);
        Self {
            pane,
            mtime: mtime(&path),
            path,
            started,
            painted: false,
            status,
        }
    }

    fn save(&mut self, pane: &Entity<CodeEditorPane>, cx: &mut Context<Self>) {
        let editor = pane.read(cx).editor().clone();
        if !editor.read(cx).is_dirty() {
            return;
        }
        // The text as it is now is what gets saved; later keystrokes stay dirty.
        let saved = editor.read(cx).rope(cx);
        match std::fs::write(&self.path, saved.to_string()) {
            Ok(()) => {
                self.mtime = mtime(&self.path);
                editor.update(cx, |e, cx| e.mark_saved(saved, cx));
                pane.update(cx, |p, cx| p.set_save_error(None, cx));
            }
            Err(error) => {
                tracing::error!("saving {}: {error}", self.path.display());
                pane.update(cx, |p, cx| p.set_save_error(Some(error.to_string()), cx));
            }
        }
    }

    fn reload(
        &mut self,
        pane: &Entity<CodeEditorPane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(bytes) = std::fs::read(&self.path) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        self.mtime = mtime(&self.path);
        pane.update(cx, |pane, cx| {
            pane.set_external_change(false, cx);
            pane.editor().update(cx, |editor, cx| {
                editor.set_text_preserving_view(&text, window, cx)
            });
        });
    }
}

/// `Ln 21, Col 26 · Spaces: 4 · LF · UTF-8 · Rust` (plus the selection and
/// cursor count when there are any).
fn status_line(editor: &Entity<nerve_ui::code_editor::CodeEditor>, cx: &App) -> String {
    let info = editor.read(cx).status_info(cx);
    let mut parts = vec![format!("Ln {}, Col {}", info.line, info.column)];
    if info.selections > 1 {
        parts.push(format!("{} cursors", info.selections));
    }
    if info.selected_chars > 0 {
        parts.push(format!("{} selected", info.selected_chars));
    }
    parts.push(if info.indent.hard_tabs {
        format!("Tabs: {}", info.indent.size)
    } else {
        format!("Spaces: {}", info.indent.size)
    });
    parts.push(info.line_ending.label().into());
    parts.push("UTF-8".into());
    parts.push(info.language.into());
    parts.join(" · ")
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if !self.painted {
            self.painted = true;
            let started = self.started;
            // Runs after this frame is drawn.
            window.on_next_frame(move |_, _| {
                tracing::warn!(
                    "editor preview: first frame {:?} after start",
                    started.elapsed()
                );
            });
        }
        let c = &cx.theme().colors;
        div()
            // A named root so the window has an accessibility tree to drive.
            .id("editor-preview")
            .role(gpui::Role::Group)
            .aria_label("Editor preview")
            .font_family(nerve_ui::style::FONT_SANS)
            .v_flex()
            .size_full()
            .bg(c.surface.chrome)
            .child(div().flex_1().min_h_0().child(self.pane.clone()))
            // Stand-in for the shell status bar (see the module docs).
            .child(
                div()
                    .h_flex()
                    .flex_none()
                    .h(px(24.))
                    .px_3()
                    .justify_end()
                    .border_t_1()
                    .border_color(c.border.default)
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(self.status.clone()),
            )
    }
}
