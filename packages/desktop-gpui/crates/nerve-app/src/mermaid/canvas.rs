//! A Mermaid diagram in a [`ZoomableMedia`] (ui-kit's `MermaidDiagram`):
//! copy source, download SVG, full screen and, inline, open in a tab.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, ElementId, FocusHandle, Focusable, Global,
    ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement, Render, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, rems,
};
use nerve_ui::components::{CodeBlock, ModalLayer, ModalOptions};
use nerve_ui::media::{Placement, ZoomableMedia};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::diagrams::{Diagram, Rendered, diagram};

/// Opens a diagram's source in a centre tab; the workspace installs it.
/// Without it, inline diagrams have no "Open diagram in tab".
pub struct OpenInTab(pub OpenHandler);

pub type OpenHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

impl Global for OpenInTab {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// In a document: a plain wheel scrolls the page until wheel zoom is on.
    Inline,
    /// Filling a centre tab.
    Tab,
    /// Inside the full-screen layer: the full-screen button leaves it.
    FullScreen,
}

#[derive(IntoElement)]
pub struct MermaidCanvas {
    id: ElementId,
    source: SharedString,
    file_name: SharedString,
    mode: Mode,
    copy_svg: bool,
    notice: Option<AnyElement>,
    top_start: Vec<AnyElement>,
    top_end: Vec<AnyElement>,
}

impl MermaidCanvas {
    /// Fills its parent; give the parent a size.
    pub fn new(id: impl Into<ElementId>, source: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            source: source.into(),
            file_name: "diagram".into(),
            mode: Mode::Inline,
            copy_svg: false,
            notice: None,
            top_start: Vec::new(),
            top_end: Vec::new(),
        }
    }

    /// Copy puts the SVG on the clipboard instead of the source (a file tab
    /// already has the source in its editor).
    pub fn copy_svg(mut self) -> Self {
        self.copy_svg = true;
        self
    }

    /// A `FloatingNotice` in the bottom-start corner (a parse error over the
    /// last good diagram).
    pub fn notice(mut self, notice: impl IntoElement) -> Self {
        self.notice = Some(notice.into_any_element());
        self
    }

    /// The host's item in the top-start corner.
    pub fn top_start(mut self, item: impl IntoElement) -> Self {
        self.top_start.push(item.into_any_element());
        self
    }

    /// The host's item in the top-end corner.
    pub fn top_end(mut self, item: impl IntoElement) -> Self {
        self.top_end.push(item.into_any_element());
        self
    }

    /// The download's file name stem.
    pub fn file_name(mut self, stem: impl Into<SharedString>) -> Self {
        self.file_name = stem.into();
        self
    }

    /// The diagram fills a tab: a plain wheel zooms, and there is no
    /// "Open diagram in tab".
    pub fn in_tab(mut self) -> Self {
        self.mode = Mode::Tab;
        self
    }

    fn full_screen(mut self) -> Self {
        self.mode = Mode::FullScreen;
        self
    }
}

impl RenderOnce for MermaidCanvas {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut media = ZoomableMedia::new(self.id.clone(), "Mermaid diagram")
            .wheel_zoom(self.mode != Mode::Inline);
        for item in std::mem::take(&mut self.top_start) {
            media = media.top_start(item);
        }
        for item in std::mem::take(&mut self.top_end) {
            media = media.top_end(item);
        }
        if let Some(notice) = self.notice.take() {
            media = media.notice(notice);
        }
        match diagram(&self.source, cx) {
            Diagram::Rendering => media.overlay(rendering_overlay(cx)),
            Diagram::Failed(error) => {
                media.overlay(failed_overlay(&self.id, &self.source, error, cx))
            }
            Diagram::Ready(rendered) => self.ready(media, rendered, cx),
        }
    }
}

impl MermaidCanvas {
    fn ready(self, media: ZoomableMedia, rendered: Arc<Rendered>, cx: &App) -> ZoomableMedia {
        let picture = {
            let rendered = rendered.clone();
            move |p: Placement, window: &mut Window, cx: &mut App| {
                let scale = p.scale * window.scale_factor();
                match rendered.image(scale, p.settled, cx) {
                    Some((image, _)) => img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                        .into_any_element(),
                    None => div().into_any_element(),
                }
            }
        };
        let source = self.source.clone();
        let svg = rendered.svg.clone();
        let file_name = self.file_name.clone();
        let copied = if self.copy_svg {
            ("Copy SVG", rendered.svg.clone())
        } else {
            ("Copy Mermaid source", source.clone())
        };
        let mut media = media
            .content(rendered.width, rendered.height, picture)
            .on_copy(copied.0, move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.1.to_string()))
            })
            .on_download("Download SVG", move |_, cx| {
                download_svg(svg.clone(), &file_name, cx)
            });
        media = match self.mode {
            Mode::FullScreen => media.full_screen(true, ModalLayer::close),
            Mode::Inline | Mode::Tab => {
                let (source, file_name) = (self.source.clone(), self.file_name.clone());
                media.full_screen(false, move |window, cx| {
                    let view = cx.new(|cx| FullScreenDiagram {
                        source: source.clone(),
                        file_name: file_name.clone(),
                        focus: cx.focus_handle(),
                    });
                    ModalLayer::open(view, ModalOptions::default(), window, cx);
                })
            }
        };
        if self.mode == Mode::Inline
            && let Some(open) = cx.try_global::<OpenInTab>()
        {
            let (open, source) = (open.0.clone(), self.source.clone());
            media = media.on_open("Open diagram in tab", move |window, cx| {
                open(source.clone(), window, cx)
            });
        }
        media
    }
}

fn rendering_overlay(cx: &App) -> impl IntoElement {
    let c = &cx.theme().colors;
    v_flex()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .gap_2()
        .text_role(TextRole::Ui)
        .text_color(c.text.muted)
        .child(
            Spinner::new()
                .size(IconSize::Medium)
                .color(TextColor::Accent),
        )
        .child(div().child("Rendering diagram"))
}

fn failed_overlay(
    id: &ElementId,
    source: &SharedString,
    error: SharedString,
    cx: &App,
) -> impl IntoElement {
    let c = &cx.theme().colors;
    v_flex()
        .id((id.clone(), "failed"))
        .absolute()
        .inset_0()
        .p_4()
        .pt(rems(3.5))
        .gap_3()
        .overflow_y_scroll()
        .child(
            v_flex()
                .gap_1()
                .text_role(TextRole::Ui)
                .child(
                    div()
                        .text_color(c.destructive.fg)
                        .child("Diagram could not be rendered"),
                )
                .child(div().text_color(c.text.muted).child(error)),
        )
        .child(
            CodeBlock::new((id.clone(), "source"), source.clone()).language(Some("mermaid".into())),
        )
}

/// Asks where to save the SVG and writes it.
fn download_svg(svg: SharedString, stem: &str, cx: &mut App) {
    let directory = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .map(|home| {
            let downloads = home.join("Downloads");
            if downloads.is_dir() { downloads } else { home }
        })
        .unwrap_or_else(|| PathBuf::from("."));
    let picked = cx.prompt_for_new_path(&directory, Some(&format!("{stem}.svg")));
    cx.background_spawn(async move {
        let Ok(Ok(Some(path))) = picked.await else {
            return;
        };
        if let Err(error) = std::fs::write(&path, svg.as_bytes()) {
            log::warn!("could not save {}: {error}", path.display());
        }
    })
    .detach();
}

/// The diagram over the whole window (the web's element full screen).
/// Escape or F leaves it.
struct FullScreenDiagram {
    source: SharedString,
    file_name: SharedString,
    focus: FocusHandle,
}

impl Focusable for FullScreenDiagram {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FullScreenDiagram {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let size = window.viewport_size();
        let margin = rems(2.).to_pixels(window.rem_size());
        div()
            .track_focus(&self.focus)
            .w(size.width - margin)
            .h(size.height - margin)
            .rounded(radius::LG)
            .overflow_hidden()
            .border_1()
            .border_color(c.border.default)
            .child(
                MermaidCanvas::new("mermaid-full-screen", self.source.clone())
                    .file_name(self.file_name.clone())
                    .full_screen(),
            )
    }
}
