//! The log view on a fixed number of lines (`NERVE_GPUI_LOG_PREVIEW=<n>`),
//! run without a daemon: a few lines must show from the top, many follow the
//! end.

use std::rc::Rc;

use anyhow::Result;
use gpui::prelude::*;
use gpui::{App, Bounds, Context, Render, Window, WindowBounds, WindowOptions, div, px, size};
use gpui_platform::application;
use nerve_ui::components::log_window::{LogAfterPage, LogLine, LogPage};
use nerve_ui::{Assets, Theme, ThemeId};

use crate::views::log_view::{LogFuture, LogSource, LogView, LogWindow};

/// Hosts the log view the way a launch's output tab does.
struct Host(gpui::Entity<LogView>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        nerve_ui::v_flex()
            .relative()
            .child(div().flex_1().min_h_0().child(self.0.clone()))
    }
}

/// `(lines, grows)`: a growing source starts with one line and adds one a second.
struct Fixed(usize, bool);

impl LogSource for Fixed {
    fn tail(&self, _limit: usize) -> LogFuture<LogPage> {
        let line = LogLine::new("0", "line 0: output of the command");
        let (lines, after) = if self.1 {
            (vec![line], "0".to_string())
        } else {
            (
                (0..self.0)
                    .map(|i| {
                        LogLine::new(i.to_string(), format!("line {i}: output of the command"))
                    })
                    .collect(),
                String::new(),
            )
        };
        Box::pin(async move {
            Ok(LogPage {
                lines,
                before: None,
                after,
                truncated: false,
            })
        })
    }

    fn before(&self, _: &str, _: usize) -> LogFuture<LogPage> {
        Box::pin(async { Ok(LogPage::default()) })
    }

    fn after(&self, cursor: &str, _: usize) -> LogFuture<LogAfterPage> {
        let next = cursor.parse::<usize>().map_or(0, |i| i + 1);
        let total = self.0;
        let cursor = cursor.to_string();
        Box::pin(async move {
            let mut page = LogPage {
                after: cursor,
                ..LogPage::default()
            };
            if next < total {
                page.lines = vec![LogLine::new(
                    next.to_string(),
                    format!("line {next}: output of the command"),
                )];
                page.after = next.to_string();
            }
            Ok(LogAfterPage { page, more: false })
        })
    }

    fn live(&self) -> bool {
        self.1
    }
}

pub fn run(lines: usize, theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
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
                ..Default::default()
            },
            move |_, cx| {
                let logs = cx.new(|cx| {
                    let mut logs = LogWindow::new(Rc::new(Fixed(
                        lines,
                        std::env::var_os("NERVE_GPUI_LOG_GROW").is_some(),
                    )));
                    logs.set_active(true, cx);
                    logs
                });
                let view = cx.new(|cx| LogView::new("log-preview", logs, cx).command("make build"));
                cx.new(|_| Host(view))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
