//! Running the app as a desktop window.

use std::path::PathBuf;

use anyhow::Result;
use gpui::{
    App, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px, size,
};
use gpui_platform::application;
use nerve_client::DaemonTarget;
use nerve_ui::{Assets, ThemeId};

use crate::actions::Quit;
use crate::local_storage::LocalStorage;
use crate::{desktop_identity, dev, files, markdown, shell, start};

pub struct Options {
    pub home: PathBuf,
    /// Becomes the stored theme.
    pub theme: Option<ThemeId>,
    pub size: (f32, f32),
}

/// Opens the developer window an environment variable asks for instead of the
/// workspace; `None` when none is set. Returns when the window closes.
pub fn run_preview(theme: Option<ThemeId>, size: (f32, f32)) -> Option<Result<()>> {
    let dark = theme.unwrap_or(ThemeId::NerveDark);
    if std::env::var_os("NERVE_GPUI_MOTION_DEMO").is_some() {
        return Some(dev::motion_demo::run(dark, size));
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_EDITOR_PREVIEW") {
        return Some(dev::editor_preview::run(PathBuf::from(path), dark, size));
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_FILE_PREVIEW") {
        return Some(dev::file_preview::run(PathBuf::from(path), dark, size));
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_PDF_TEXT") {
        return Some(dev::pdf_text::run(std::path::Path::new(&path)));
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_PDF_PREVIEW") {
        return Some(dev::pdf_preview::run(PathBuf::from(path), dark, size));
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_MEDIA_PREVIEW") {
        return Some(dev::media_preview::run(PathBuf::from(path), dark, size));
    }
    if let Some(lines) = std::env::var("NERVE_GPUI_LOG_PREVIEW")
        .ok()
        .and_then(|n| n.parse().ok())
    {
        return Some(dev::log_preview::run(lines, dark, size));
    }
    if std::env::var_os("NERVE_GPUI_TREE_PREVIEW").is_some() {
        return Some(dev::tree_preview::run(dark, size));
    }
    if std::env::var_os("NERVE_GPUI_SECTIONS_PREVIEW").is_some() {
        return Some(dev::sections_preview::run(dark, size));
    }
    if let Ok(scenario) = std::env::var("NERVE_GPUI_ATTENTION_PREVIEW") {
        return Some(dev::attention_preview::run(scenario, dark, size));
    }
    if std::env::var_os("NERVE_GPUI_ISLAND_PREVIEW").is_some() {
        return Some(dev::island_preview::run(dark, size));
    }
    if let Ok(mode) = std::env::var("NERVE_GPUI_MARKDOWN_SAMPLE") {
        markdown::sample::run(&mode, theme, size);
        return Some(Ok(()));
    }
    if let Some(fixture) = dev::fixture::Fixture::from_env() {
        desktop_identity::register_desktop_entry();
        application().with_assets(Assets).run(move |cx: &mut App| {
            prepare(cx);
            dev::fixture::open(fixture, theme, size, cx);
        });
        return Some(Ok(()));
    }
    None
}

fn prepare(cx: &mut App) {
    if let Err(e) = nerve_ui::load_fonts(cx) {
        log::error!("loading fonts: {e:#}");
    }
    dev::apply_motion_override(cx);
    dev::start_perf(cx);
}

/// Runs the app until it quits. `daemon` is the daemon this process started.
pub fn run(options: Options, daemon: Option<crate::OwnedDaemon>) {
    desktop_identity::register_desktop_entry();
    let target = DaemonTarget::new(options.home.clone());
    application().with_assets(Assets).run(move |cx: &mut App| {
        prepare(cx);
        LocalStorage::init(&options.home, cx);
        start::init(options.theme, cx);
        cx.on_action(|_: &Quit, cx| shell::workspace::request_quit(cx));
        cx.on_app_quit(|_| {
            files::local::remove_copies();
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(options.size.0), px(options.size.1)), cx);
        let window = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                // A dev window must not pass for the real one.
                title: Some(
                    shell::title_bar::dev_slot(&options.home)
                        .map_or_else(|| "Nerve".into(), |slot| format!("Nerve (dev {slot})"))
                        .into(),
                ),
                appears_transparent: true,
                traffic_light_position: Some(shell::title_bar::initial_traffic_light_position(px(
                    nerve_ui::style::DEFAULT_REM_SIZE,
                ))),
            }),
            // Our own title bar and, on Linux, frame (shadow, rounded
            // corners); macOS keeps its traffic lights over the
            // transparent title bar, Windows its system frame.
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some(desktop_identity::APP_ID.into()),
            icon: desktop_identity::window_icon(),
            window_min_size: Some(size(px(720.), px(480.))),
            ..Default::default()
        };
        start::open(target, daemon, window, cx);
        cx.activate(true);
    });
}
