//! The rendered and image previews on one file
//! (`NERVE_GPUI_FILE_PREVIEW=<path>`), run without a daemon. The view comes
//! from the extension: Markdown, Mermaid, SVG or a raster image. The file is
//! re-read when it changes, which exercises the draft debounce.
//!
//! The project root, which relative image paths resolve against, is the
//! nearest folder above the file with a `.git` (override with
//! `NERVE_GPUI_FILE_PREVIEW_ROOT`). This is the only place the previews read
//! the local disk; the app hands them a daemon-backed loader instead.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result};
use gpui::prelude::*;
use gpui::{
    AnyView, App, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use gpui_platform::application;
use nerve_ui::components::{
    FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup, ModalLayer,
};
use nerve_ui::{ActiveTheme, Assets, Theme, ThemeId};

use crate::files::previews::{
    Chrome, ImageView, MarkdownFileEvent, MarkdownFileView, MermaidFileView, ResourceLoader,
    SharedLoader, SvgFileView,
};

/// Loads project files from a folder on this machine.
struct LocalLoader {
    root: PathBuf,
}

impl ResourceLoader for LocalLoader {
    fn load(&self, path: &str, cx: &mut App) -> Task<Result<Arc<[u8]>>> {
        let full = self.root.join(path);
        cx.background_spawn(async move {
            let bytes =
                std::fs::read(&full).with_context(|| format!("reading {}", full.display()))?;
            Ok(Arc::from(bytes))
        })
    }
}

type Updater = Box<dyn Fn(&[u8], &mut App)>;

enum Kind {
    Markdown,
    Mermaid,
    Svg,
    Image,
}

fn kind_of(path: &Path) -> Kind {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("md" | "markdown" | "mdx") => Kind::Markdown,
        Some("mmd" | "mermaid") => Kind::Mermaid,
        Some("svg") => Kind::Svg,
        _ => Kind::Image,
    }
}

fn project_root(file: &Path) -> PathBuf {
    if let Some(root) = std::env::var_os("NERVE_GPUI_FILE_PREVIEW_ROOT") {
        return PathBuf::from(root);
    }
    let dir = file.parent().unwrap_or(Path::new("."));
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .unwrap_or(dir)
        .to_path_buf()
}

pub fn run(path: PathBuf, theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    let path =
        std::fs::canonicalize(&path).with_context(|| format!("opening {}", path.display()))?;
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            log::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        nerve_ui::prelude::bind_modal_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        let title = format!("File preview: {}", path.display());
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |_, cx| cx.new(|cx| Preview::new(path, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

struct Preview {
    view: AnyView,
    _watch: Task<()>,
}

/// The tab's Rendered/Source switch, as a stand-in at the top start.
fn mode_switch() -> Chrome {
    Chrome {
        top_start: Some(std::rc::Rc::new(|_, _| {
            FloatingToolbar::new("preview-mode", "View")
                .group(
                    FloatingToolbarGroup::new()
                        .child(
                            FloatingToolbarButton::new("preview-rendered", "Rendered")
                                .text("Rendered")
                                .pressed(true),
                        )
                        .child(
                            FloatingToolbarButton::new("preview-source", "Source").text("Source"),
                        ),
                )
                .into_any_element()
        })),
        top_end: None,
    }
}

impl Preview {
    fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let root = project_root(&path);
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let loader: SharedLoader = std::rc::Rc::new(LocalLoader { root });
        let bytes = std::fs::read(&path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "diagram".into());
        // Re-reads the file when it changes and feeds the view.
        let (view, update): (AnyView, Updater) = match kind_of(&path) {
            Kind::Markdown => {
                let view: Entity<MarkdownFileView> =
                    cx.new(|cx| MarkdownFileView::new(relative.clone(), &text, loader, cx));
                view.update(cx, |v, cx| v.set_chrome(mode_switch(), cx));
                cx.subscribe(&view, |_, _, event: &MarkdownFileEvent, _| match event {
                    MarkdownFileEvent::OpenFile { path, line } => {
                        log::warn!("open file {path} at {line:?}");
                    }
                })
                .detach();
                let handle = view.clone();
                (
                    view.into(),
                    Box::new(move |bytes, cx| {
                        handle.update(cx, |v, cx| v.set_text(&String::from_utf8_lossy(bytes), cx))
                    }),
                )
            }
            Kind::Mermaid => {
                let view = cx.new(|cx| MermaidFileView::new(&text, stem, cx));
                view.update(cx, |v, cx| v.set_chrome(mode_switch(), cx));
                let handle = view.clone();
                (
                    view.into(),
                    Box::new(move |bytes, cx| {
                        handle.update(cx, |v, cx| {
                            v.set_source(&String::from_utf8_lossy(bytes), cx)
                        })
                    }),
                )
            }
            Kind::Svg => {
                let view = cx.new(|cx| SvgFileView::new(&bytes, cx));
                view.update(cx, |v, cx| v.set_chrome(mode_switch(), cx));
                let handle = view.clone();
                (
                    view.into(),
                    Box::new(move |bytes, cx| handle.update(cx, |v, cx| v.set_bytes(bytes, cx))),
                )
            }
            Kind::Image => {
                let view = cx.new(|cx| ImageView::with_bytes(Arc::from(bytes), cx));
                let handle = view.clone();
                (
                    view.into(),
                    Box::new(move |bytes, cx| {
                        handle.update(cx, |v, cx| v.set_bytes(Arc::from(bytes), cx))
                    }),
                )
            }
        };
        let watch = cx.spawn(async move |_, cx| {
            let mtime = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
            let mut seen: Option<SystemTime> = mtime(&path);
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                let now = mtime(&path);
                if now != seen {
                    seen = now;
                    if let Ok(bytes) = std::fs::read(&path) {
                        cx.update(|cx| update(&bytes, cx));
                    }
                }
            }
        });
        Self {
            view,
            _watch: watch,
        }
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .bg(cx.theme().colors.surface.chrome)
            .child(div().size_full().child(self.view.clone()))
            .children(ModalLayer::render(window, cx))
    }
}
