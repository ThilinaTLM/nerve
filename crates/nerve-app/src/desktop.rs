//! Running the app as a desktop window.

use std::path::PathBuf;

use anyhow::Result;
use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions,
    px, size,
};
use gpui_platform::application;
use nerve_client::DaemonTarget;
use nerve_ui::{Assets, ThemeId};

use crate::actions::Quit;
use crate::local_storage::LocalStorage;
use crate::shell::startup_error::StartupError;
use crate::{app_menu, desktop_identity, dev, files, markdown, shell, start};

pub struct Options {
    pub home: PathBuf,
    /// The daemon on another machine to use instead of the home's.
    pub remote: Option<Remote>,
    /// Becomes the stored theme.
    pub theme: Option<ThemeId>,
    pub size: (f32, f32),
    /// Where the system's "open" events go, into `requests`.
    pub open: mpsc::UnboundedSender<Vec<PathBuf>>,
    /// Folders to open, from this launch and later ones; an empty list only
    /// asks for the window.
    pub requests: mpsc::UnboundedReceiver<Vec<PathBuf>>,
}

pub struct Remote {
    pub target: DaemonTarget,
    /// Where the client's own state for this daemon is kept.
    pub storage: PathBuf,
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
        tracing::error!("loading fonts: {e:#}");
    }
    dev::apply_motion_override(cx);
    dev::start_perf(cx);
}

/// Runs the app until it quits. `daemon` is the daemon this process started.
pub fn run(options: Options, daemon: Option<crate::OwnedDaemon>) {
    desktop_identity::register_desktop_entry();
    let (target, storage) = match &options.remote {
        Some(remote) => {
            files::local::set_daemon_remote();
            (remote.target.clone(), Some(remote.storage.clone()))
        }
        None => (DaemonTarget::new(options.home.clone()), None),
    };
    let app = application().with_assets(Assets);
    // macOS hands folders and re-launches to the running app.
    let open = options.open.clone();
    app.on_open_urls(move |urls| {
        let paths = urls.iter().filter_map(|url| file_path(url)).collect();
        let _ = open.unbounded_send(paths);
    });
    let reopen = options.open.clone();
    app.on_reopen(move |_| {
        let _ = reopen.unbounded_send(Vec::new());
    });
    app.run(move |cx: &mut App| {
        setup(cx);
        match &storage {
            Some(dir) => LocalStorage::init_remote(dir, cx),
            None => LocalStorage::init(&options.home, cx),
        }
        start::init(options.theme, cx);
        cx.on_action(|_: &Quit, cx| shell::workspace::request_quit(cx));
        app_menu::install(cx);
        cx.on_app_quit(|_| {
            files::local::remove_copies();
            async {}
        })
        .detach();
        let window = window_options(&options, cx);
        // Only a browser is opened by a link to a conversation.
        let links = mpsc::unbounded().1;
        start::open(target, daemon, options.requests, links, window, cx);
        cx.activate(true);
    });
}

/// Shows why the app could not use or start a daemon, instead of the
/// workspace.
pub fn run_startup_failure(options: Options, message: String) {
    desktop_identity::register_desktop_entry();
    application().with_assets(Assets).run(move |cx: &mut App| {
        setup(cx);
        LocalStorage::init(&options.home, cx);
        start::init(options.theme, cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        app_menu::install(cx);
        let window = window_options(&options, cx);
        let home = options.home.clone();
        let opened = cx.open_window(window, move |_, cx| {
            cx.new(|_| StartupError::new(home, message))
        });
        // A later launch only raises the window: there is nothing to open in.
        let mut requests = options.requests;
        cx.spawn(async move |cx| {
            let Ok(window) = opened.await else { return };
            while requests.next().await.is_some() {
                let _ = window.update(cx, |_, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                });
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// What both windows share before they open.
fn setup(cx: &mut App) {
    prepare(cx);
    // Windows shows no notification for an app without an identity; a no-op
    // elsewhere.
    cx.set_app_identity(desktop_identity::APP_ID, "Nerve");
    #[cfg(target_os = "macos")]
    desktop_identity::set_dock_icon();
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

fn window_options(options: &Options, cx: &mut App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(options.size.0), px(options.size.1)), cx);
    WindowOptions {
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
    }
}

/// The path of a `file:` URL.
fn file_path(url: &str) -> Option<PathBuf> {
    let path = url.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}
