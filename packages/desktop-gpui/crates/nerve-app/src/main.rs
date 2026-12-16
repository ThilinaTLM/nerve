//! `nerve-gpui`: a native Nerve client. Connects to a running daemon.
//!
//! ```sh
//! nerve-gpui                 # $NERVE_HOME or ~/.nerve
//! nerve-gpui --slot 3        # <repo>/data/storage-3 (a `pnpm dev --slot 3` daemon)
//! nerve-gpui --home <dir>    # any Nerve home
//! nerve-gpui --theme graphite
//! ```

mod markdown;
mod store;
mod transcript;
mod views;

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, actions, px,
    size,
};
use gpui_platform::application;
use nerve_client::{DaemonTarget, default_home};
use nerve_ui::{Assets, Theme, ThemeId};

use crate::store::Store;
use crate::views::workspace::Workspace;

actions!(nerve, [Quit, NewConversation, FocusComposer]);

struct Args {
    home: PathBuf,
    theme: ThemeId,
    size: (f32, f32),
}

fn parse_args() -> Result<Args> {
    let mut home = None;
    let mut theme = ThemeId::NerveDark;
    let mut window_size = (1280., 840.);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--home" => home = Some(PathBuf::from(args.next().context("--home needs a path")?)),
            "--slot" => {
                let slot: u32 = args.next().context("--slot needs a number")?.parse()?;
                home = Some(repo_root()?.join("data").join(format!("storage-{slot}")));
            }
            "--theme" => {
                let key = args.next().context("--theme needs a name")?;
                theme = ThemeId::from_key(&key).with_context(|| {
                    let names: Vec<_> = ThemeId::ALL.iter().map(|t| t.key()).collect();
                    format!("unknown theme {key}; one of {}", names.join(", "))
                })?;
            }
            "--size" => {
                let value = args.next().context("--size needs WxH")?;
                let (w, h) = value
                    .split_once('x')
                    .context("--size is WxH, e.g. 1280x800")?;
                window_size = (w.parse()?, h.parse()?);
            }
            "-h" | "--help" => {
                println!("nerve-gpui [--home <dir> | --slot <n>] [--theme <name>] [--size WxH]");
                std::process::exit(0);
            }
            other => bail!("unknown argument {other}"),
        }
    }
    Ok(Args {
        home: home.unwrap_or_else(default_home),
        theme,
        size: window_size,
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
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args = parse_args()?;
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            log::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(args.theme));
        nerve_ui::text_area::bind_keys(cx);
        cx.bind_keys([
            KeyBinding::new(nerve_ui::secondary!("q"), Quit, None),
            KeyBinding::new(nerve_ui::secondary!("n"), NewConversation, None),
            KeyBinding::new(nerve_ui::secondary!("l"), FocusComposer, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let target = DaemonTarget::new(args.home.clone());
        let bounds = Bounds::centered(None, size(px(args.size.0), px(args.size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    ..Default::default()
                }),
                app_id: Some("dev.nerve.gpui".into()),
                window_min_size: Some(size(px(720.), px(480.))),
                ..Default::default()
            },
            move |window, cx| {
                let store = cx.new(|cx| Store::new(target, cx));
                let workspace = cx.new(|cx| Workspace::new(store, cx));
                window.focus(&workspace.read(cx).focus_handle.clone(), cx);
                workspace
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
