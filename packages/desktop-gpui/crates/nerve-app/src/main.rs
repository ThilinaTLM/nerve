//! `nerve-gpui`: a native Nerve client. Uses the home's running daemon, or
//! starts one and stops it on exit, like the Electron shell.
//!
//! ```sh
//! nerve-gpui                 # $NERVE_HOME or ~/.nerve
//! nerve-gpui --slot 3        # <repo>/data/storage-3 on the slot's ports (`pnpm gpui:dev --slot 3` also builds and prepares it)
//! nerve-gpui --home <dir>    # any Nerve home
//! nerve-gpui --attach        # only connect; never start a daemon
//! nerve-gpui --theme graphite
//! ```

mod actions;
mod activity;
mod agent_view;
mod attention;
mod audio;
mod backend;
mod background_commands;
mod code_syntax;
mod command_output;
mod composer;
mod connection;
mod conversation;
mod conversation_item;
mod conversation_list;
mod desktop_identity;
mod dev;
mod diff_view;
mod files;
mod git;
mod git_diff;
mod git_ui;
mod github;
mod hub;
mod launch_output;
mod launches;
mod local_storage;
mod markdown;
mod media;
mod mermaid;
mod model;
mod notifications;
mod open_tabs;
mod panels;
mod pdf;
mod project_index;
mod projects;
mod read_aloud;
mod relative_time;
mod review;
mod sections_storage;
mod send_state;
mod settings;
mod settings_target;
mod shell;
mod tabs;
mod transcript;
mod trust;
mod views;
mod voice;

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px,
    size,
};
use gpui_platform::application;
use nerve_client::{
    Daemon, DaemonLaunch, DaemonTarget, checkout_server_main, default_home, ensure_daemon,
};
use nerve_ui::{Assets, Theme, ThemeId};

use crate::actions::Quit;
use crate::connection::OwnedDaemon;
use crate::local_storage::LocalStorage;

/// The theme's key in [`LocalStorage`].
const THEME_KEY: &str = "theme";
use crate::hub::Hub;
use crate::shell::workspace::Workspace;

struct Args {
    home: PathBuf,
    /// `--theme`, which also becomes the stored theme.
    theme: Option<ThemeId>,
    size: (f32, f32),
    /// Only connect to a running daemon.
    attach: bool,
    server_main: Option<PathBuf>,
    /// Environment for a daemon this app starts (a dev slot's ports).
    daemon_env: Vec<(String, String)>,
}

fn parse_args() -> Result<Args> {
    let mut home = None;
    let mut attach = false;
    let mut server_main = None;
    let mut daemon_env = Vec::new();
    let mut theme = None;
    let mut window_size = (1280., 840.);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--home" => home = Some(PathBuf::from(args.next().context("--home needs a path")?)),
            "--slot" => {
                let slot: u32 = args.next().context("--slot needs a number")?.parse()?;
                home = Some(repo_root()?.join("data").join(format!("storage-{slot}")));
                daemon_env = slot_env(slot);
            }
            "--attach" => attach = true,
            "--server" => {
                server_main = Some(PathBuf::from(args.next().context("--server needs a path")?))
            }
            "--theme" => {
                let key = args.next().context("--theme needs a name")?;
                theme = Some(ThemeId::from_key(&key).with_context(|| {
                    let names: Vec<_> = ThemeId::ALL.iter().map(|t| t.key()).collect();
                    format!("unknown theme {key}; one of {}", names.join(", "))
                })?);
            }
            "--size" => {
                let value = args.next().context("--size needs WxH")?;
                let (w, h) = value
                    .split_once('x')
                    .context("--size is WxH, e.g. 1280x800")?;
                window_size = (w.parse()?, h.parse()?);
            }
            "-h" | "--help" => {
                println!(
                    "nerve-gpui [--home <dir> | --slot <n>] [--attach] [--server <main.js>] [--theme <name>] [--size WxH]"
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument {other}"),
        }
    }
    Ok(Args {
        home: home.unwrap_or_else(default_home),
        theme,
        size: window_size,
        attach,
        server_main,
        daemon_env,
    })
}

/// A dev slot's daemon settings, as `scripts/development/storage-slot.ts`
/// assigns them: HTTP on 43967 + 2(n-1), mobile HTTPS on the next port.
fn slot_env(slot: u32) -> Vec<(String, String)> {
    let http = 43967 + 2 * (slot.max(1) - 1);
    [
        ("NERVE_HOST", "127.0.0.1".to_string()),
        ("NERVE_PORT", http.to_string()),
        ("NERVE_HTTPS_PORT", (http + 1).to_string()),
        ("NERVE_ALLOW_REMOTE", "0".to_string()),
        ("NERVE_MOBILE_HTTPS", "1".to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// Uses the home's daemon or starts one; `None` when this app does not own it.
fn start_daemon(args: &Args, target: &DaemonTarget) -> Result<Option<OwnedDaemon>> {
    if args.attach {
        return Ok(None);
    }
    let server_main = match &args.server_main {
        Some(path) => path.clone(),
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| checkout_server_main(&exe))
            .or_else(|| checkout_server_main(&std::env::current_dir().ok()?))
            .context("no Nerve checkout found for the daemon; pass --server <workbench-server main.js> or --attach")?,
    };
    let launch = DaemonLaunch {
        server_main,
        node: std::env::var_os("NERVE_NODE").unwrap_or_else(|| "node".into()),
        env: args.daemon_env.clone(),
    };
    Ok(match ensure_daemon(target, &launch)? {
        Daemon::Existing => None,
        Daemon::Owned { supervisor, states } => Some((supervisor, states)),
    })
}

/// The Nerve checkout (the directory with pnpm-workspace.yaml) above the
/// current directory, for `--slot`.
fn repo_root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    cwd.ancestors()
        .find(|dir| dir.join("pnpm-workspace.yaml").exists())
        .map(Path::to_path_buf)
        .context("--slot must run inside the Nerve repository")
}

fn main() -> Result<()> {
    nerve_ui::init_text_rendering_env();
    // The SVG parser warns about every unsupported detail of a rendered diagram.
    let log_filter = "warn,usvg=error,simplecss=error";
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(log_filter)).init();
    let args = parse_args()?;
    if std::env::var_os("NERVE_GPUI_MOTION_DEMO").is_some() {
        return dev::motion_demo::run(args.theme.unwrap_or(ThemeId::NerveDark), args.size);
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_EDITOR_PREVIEW") {
        return dev::editor_preview::run(
            PathBuf::from(path),
            args.theme.unwrap_or(ThemeId::NerveDark),
            args.size,
        );
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_FILE_PREVIEW") {
        return dev::file_preview::run(
            PathBuf::from(path),
            args.theme.unwrap_or(ThemeId::NerveDark),
            args.size,
        );
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_PDF_TEXT") {
        return dev::pdf_text::run(std::path::Path::new(&path));
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_PDF_PREVIEW") {
        return dev::pdf_preview::run(
            PathBuf::from(path),
            args.theme.unwrap_or(ThemeId::NerveDark),
            args.size,
        );
    }
    if let Some(path) = std::env::var_os("NERVE_GPUI_MEDIA_PREVIEW") {
        return dev::media_preview::run(
            PathBuf::from(path),
            args.theme.unwrap_or(ThemeId::NerveDark),
            args.size,
        );
    }
    if let Some(lines) = std::env::var("NERVE_GPUI_LOG_PREVIEW")
        .ok()
        .and_then(|n| n.parse().ok())
    {
        return dev::log_preview::run(lines, args.theme.unwrap_or(ThemeId::NerveDark), args.size);
    }
    if std::env::var_os("NERVE_GPUI_TREE_PREVIEW").is_some() {
        return dev::tree_preview::run(args.theme.unwrap_or(ThemeId::NerveDark), args.size);
    }
    if std::env::var_os("NERVE_GPUI_SECTIONS_PREVIEW").is_some() {
        return dev::sections_preview::run(args.theme.unwrap_or(ThemeId::NerveDark), args.size);
    }
    if let Ok(scenario) = std::env::var("NERVE_GPUI_ATTENTION_PREVIEW") {
        return dev::attention_preview::run(
            scenario,
            args.theme.unwrap_or(ThemeId::NerveDark),
            args.size,
        );
    }
    if std::env::var_os("NERVE_GPUI_ISLAND_PREVIEW").is_some() {
        return dev::island_preview::run(args.theme.unwrap_or(ThemeId::NerveDark), args.size);
    }
    if let Ok(mode) = std::env::var("NERVE_GPUI_MARKDOWN_SAMPLE") {
        markdown::sample::run(&mode, args.theme, args.size);
        return Ok(());
    }
    desktop_identity::register_desktop_entry();
    let target = DaemonTarget::new(args.home.clone());
    let fixture = dev::fixture::Fixture::from_env();
    let owned = match fixture {
        Some(_) => None,
        None => start_daemon(&args, &target)?,
    };
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            log::error!("loading fonts: {e:#}");
        }
        dev::apply_motion_override(cx);
        dev::start_perf(cx);
        if let Some(fixture) = fixture {
            dev::fixture::open(fixture, args.theme, args.size, cx);
            return;
        }
        LocalStorage::init(&args.home, cx);
        let theme = match args.theme {
            Some(theme) => {
                LocalStorage::set(cx, THEME_KEY, theme.key());
                theme
            }
            None => LocalStorage::get::<String>(cx, THEME_KEY)
                .and_then(|key| ThemeId::from_key(&key))
                .unwrap_or(ThemeId::NerveDark),
        };
        cx.set_global(Theme::new(theme));
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        nerve_ui::components::tree::bind_keys(cx);
        nerve_ui::code_editor::bind_keys(cx);
        crate::pdf::bind_keys(cx);
        panels::files::bind_keys(cx);
        panels::git::bind_keys(cx);
        panels::launches::bind_keys(cx);
        actions::bind_keys(cx);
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

        let bounds = Bounds::centered(None, size(px(args.size.0), px(args.size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(shell::title_bar::initial_traffic_light_position(
                        px(nerve_ui::style::DEFAULT_REM_SIZE),
                    )),
                }),
                // Our own title bar and, on Linux, frame (shadow, rounded
                // corners); macOS keeps its traffic lights over the
                // transparent title bar, Windows its system frame.
                window_decorations: Some(WindowDecorations::Client),
                app_id: Some(desktop_identity::APP_ID.into()),
                icon: desktop_identity::window_icon(),
                window_min_size: Some(size(px(720.), px(480.))),
                ..Default::default()
            },
            move |window, cx| {
                let hub = cx.new(|cx| Hub::new(target, owned, cx));
                cx.new(|cx| Workspace::new(hub, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
