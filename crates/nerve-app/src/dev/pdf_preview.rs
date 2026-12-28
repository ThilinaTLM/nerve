//! The PDF view on one file (`NERVE_GPUI_PDF_PREVIEW=<path>`), run without a
//! daemon. The only place the PDF view reads a local file: in the app the file
//! tab downloads the bytes from the daemon.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui::prelude::*;
use gpui::{App, Bounds, Focusable as _, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;
use nerve_ui::{Assets, Theme, ThemeId};

use crate::pdf::{PdfView, bind_keys};

pub fn run(path: PathBuf, theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    let bytes: Arc<[u8]> = std::fs::read(&path)
        .with_context(|| format!("reading {}", path.display()))?
        .into();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    application().with_assets(Assets).run(move |cx: &mut App| {
        super::start_perf(cx);
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        bind_keys(cx);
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
                    title: Some(format!("Nerve PDF preview: {name}").into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| PdfView::new(bytes, name, cx));
                window.focus(&view.focus_handle(cx), cx);
                if let Some(speed) = std::env::var("NERVE_GPUI_PDF_AUTOSCROLL")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                {
                    autoscroll(&view, speed, cx);
                }
                view
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

/// `NERVE_GPUI_PDF_AUTOSCROLL=<pixels per second>`: scrolls down at a steady
/// speed and logs, per second, how many frames showed a blank page.
fn autoscroll(view: &gpui::Entity<PdfView>, speed: f32, cx: &mut App) {
    use std::time::{Duration, Instant};
    let view = view.downgrade();
    cx.spawn(async move |cx| {
        // Let the first pages render.
        cx.background_executor().timer(Duration::from_secs(4)).await;
        let (mut last, mut second, mut ticks, mut blank_ticks) =
            (Instant::now(), Instant::now(), 0u32, 0u32);
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let now = Instant::now();
            let dt = (now - last).as_secs_f32();
            last = now;
            let alive = view.update(cx, |view, cx| {
                view.scroll_by(speed * dt, cx);
                ticks += 1;
                if view.blank_pages_in_view() > 0 {
                    blank_ticks += 1;
                }
            });
            if alive.is_err() {
                break;
            }
            if second.elapsed() >= Duration::from_secs(1) {
                tracing::warn!(
                    "pdf autoscroll: {blank_ticks} of {ticks} ticks showed a blank page"
                );
                (second, ticks, blank_ticks) = (Instant::now(), 0, 0);
            }
        }
    })
    .detach();
}
