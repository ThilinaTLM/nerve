//! A Markdown file rendered as a document (`MarkdownFileView`): the
//! transcript's `MarkdownDoc` at reading width, over the file's draft.
//!
//! - Front matter is hidden.
//! - Relative images resolve against the file's project path and load through
//!   the host's [`ResourceLoader`]; they are never read from the client's disk.
//! - A link to another project file emits [`MarkdownFileEvent::OpenFile`];
//!   web links open in the browser.
//! - Text is selectable (the document is one row of `nerve_ui::selection`)
//!   and Copy takes the selection, else the whole text.
//! - Draft changes render after a short pause.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, ClipboardItem, Context, ElementId, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, point, px,
    rems,
};
use nerve_ui::components::{
    FloatingLayer, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup, Scrollbar,
};
use nerve_ui::selection::{Pointer, PointerHandler, PointerLayer, RowScope, set_current_row};
use nerve_ui::style::CONTENT_INSET;
use nerve_ui::{ActiveTheme, IconName};

use super::chrome::Chrome;
use super::common;
use super::decode::decode;
use super::doc_select::DocSelect;
use super::loader::SharedLoader;
use super::paths::{file_link, resolve_relative, without_front_matter};
use crate::markdown::{DocEnv, ImageState, MarkdownDoc, RenderOptions, links};

const DEBOUNCE: Duration = Duration::from_millis(150);
const COPIED: Duration = Duration::from_millis(1500);
/// The reading measure of the page.
const PAGE_WIDTH: gpui::Rems = rems(48.);

pub enum MarkdownFileEvent {
    /// A link names another project file.
    OpenFile { path: String, line: Option<u32> },
}

type Images = Rc<RefCell<HashMap<String, ImageState>>>;

pub struct MarkdownFileView {
    id: ElementId,
    /// The file's project path, which relative addresses resolve against.
    path: SharedString,
    loader: SharedLoader,
    /// The latest draft, as given.
    draft: String,
    /// What the document shows: the draft without front matter.
    body: String,
    doc: MarkdownDoc,
    images: Images,
    image_tasks: Vec<Task<()>>,
    env: DocEnv,
    select: DocSelect,
    scroll: ScrollHandle,
    focus: FocusHandle,
    chrome: Chrome,
    pending: Option<Task<()>>,
    copied: Option<Task<()>>,
}

impl EventEmitter<MarkdownFileEvent> for MarkdownFileView {}

impl Focusable for MarkdownFileView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MarkdownFileView {
    /// `path` is the file's project-relative path.
    pub fn new(
        path: impl Into<SharedString>,
        text: &str,
        loader: SharedLoader,
        cx: &mut Context<Self>,
    ) -> Self {
        let images: Images = Rc::default();
        let view = cx.weak_entity();
        let path: SharedString = path.into();
        let env = DocEnv {
            page: true,
            open_link: {
                let path = path.clone();
                Rc::new(move |href, cx| match file_link(&path, href) {
                    Some(link) => {
                        view.update(cx, |_, cx| {
                            cx.emit(MarkdownFileEvent::OpenFile {
                                path: link.path,
                                line: link.line,
                            })
                        })
                        .ok();
                    }
                    None => links::open(href, cx),
                })
            },
            image: {
                let images = images.clone();
                Rc::new(move |src, _| {
                    images
                        .borrow()
                        .get(src)
                        .cloned()
                        .unwrap_or(ImageState::Loading)
                })
            },
        };
        let body = without_front_matter(text).to_string();
        let mut this = Self {
            id: ElementId::NamedInteger("markdown-file".into(), cx.entity_id().as_u64()),
            path,
            loader,
            draft: text.to_string(),
            doc: MarkdownDoc::new(&body, false),
            body,
            images,
            image_tasks: Vec::new(),
            env,
            select: DocSelect::new(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            chrome: Chrome::default(),
            pending: None,
            copied: None,
        };
        this.load_images(cx);
        this
    }

    pub fn set_chrome(&mut self, chrome: Chrome, cx: &mut Context<Self>) {
        self.chrome = chrome;
        cx.notify();
    }

    /// Shows the draft `text` after a short pause, so typing does not render
    /// on every key.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if text == self.draft {
            return;
        }
        let text = text.to_string();
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            this.update(cx, |this, cx| {
                this.pending = None;
                this.apply(text, cx);
            })
            .ok();
        }));
    }

    fn apply(&mut self, text: String, cx: &mut Context<Self>) {
        self.body = without_front_matter(&text).to_string();
        self.draft = text;
        self.doc.update(&self.body, false);
        // The offsets the selection pointed at may be gone.
        self.select.clear();
        self.load_images(cx);
        cx.notify();
    }

    /// Loads the images again (the files they name changed on disk).
    pub fn reload_images(&mut self, cx: &mut Context<Self>) {
        self.images.borrow_mut().clear();
        self.image_tasks.clear();
        self.load_images(cx);
        cx.notify();
    }

    /// Frees the images' textures; call when the tab closes.
    pub fn release(&mut self, cx: &mut App) {
        for (_, state) in self.images.borrow_mut().drain() {
            if let ImageState::Ready { image, .. } = state {
                cx.drop_image(image, None);
            }
        }
        self.image_tasks.clear();
    }

    /// Starts loading the pictures the document shows that are not loaded.
    fn load_images(&mut self, cx: &mut Context<Self>) {
        for src in self.doc.image_sources() {
            if self.images.borrow().contains_key(&src) {
                continue;
            }
            let Some(path) = resolve_relative(&self.path, &src) else {
                self.images.borrow_mut().insert(src, ImageState::Failed);
                continue;
            };
            self.images
                .borrow_mut()
                .insert(src.clone(), ImageState::Loading);
            let bytes = self.loader.load(&path, cx);
            self.image_tasks.push(cx.spawn(async move |this, cx| {
                let state = match bytes.await {
                    Ok(bytes) => cx
                        .background_spawn(async move { decode(&bytes) })
                        .await
                        .map(|d| ImageState::Ready {
                            image: d.image,
                            width: d.width,
                            height: d.height,
                        })
                        .unwrap_or_else(|error| {
                            log::debug!("markdown image {path}: {error}");
                            ImageState::Failed
                        }),
                    Err(error) => {
                        log::debug!("markdown image {path}: {error:#}");
                        ImageState::Failed
                    }
                };
                this.update(cx, |this, cx| {
                    this.images.borrow_mut().insert(src, state);
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    /// The selection, else the whole draft.
    fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self
            .select
            .selected_text(&self.body, &self.doc)
            .unwrap_or_else(|| self.draft.clone());
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        let outcome = self.select.pointer(event);
        if outcome.changed {
            cx.notify();
        }
        outcome.consumed
    }

    fn key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        let key = &event.keystroke;
        let m = &key.modifiers;
        if m.alt {
            return false;
        }
        if m.platform || m.control {
            return match key.key.as_str() {
                "c" if !self.select.is_empty() => {
                    self.copy(cx);
                    true
                }
                "a" => {
                    self.select.select_all(self.body.len());
                    cx.notify();
                    true
                }
                _ => false,
            };
        }
        if key.key == "escape" && self.select.clear() {
            cx.notify();
            return true;
        }
        let page = self.scroll.bounds().size.height * 0.9;
        let step = |delta: Pixels| self.scroll_by(delta);
        match key.key.as_str() {
            "up" => step(px(-48.)),
            "down" => step(px(48.)),
            "pageup" => step(-page),
            "pagedown" => step(page),
            "space" if self.focus.is_focused(window) => step(if m.shift { -page } else { page }),
            "home" => step(px(-1e9)),
            "end" => step(px(1e9)),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn scroll_by(&self, delta: Pixels) {
        let offset = self.scroll.offset();
        let max = self.scroll.max_offset().y;
        let y = (offset.y - delta).clamp(-max, px(0.));
        self.scroll.set_offset(point(offset.x, y));
    }
}

impl Render for MarkdownFileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.select.prepare(&self.scroll, window);
        let colors = cx.theme().colors.clone();
        // Texts built now join the selection as row 0.
        set_current_row(
            cx,
            Some(RowScope {
                host: self.select.host.clone(),
                row: 0,
            }),
        );
        let document = self.doc.render_in(
            RenderOptions {
                slot: Some(0),
                ..RenderOptions::default()
            },
            Some(&self.env),
            cx,
        );
        set_current_row(cx, None);
        let empty = self.body.trim().is_empty();

        let view = cx.weak_entity();
        let pointer: PointerHandler = Rc::new(move |event, _, cx| {
            view.update(cx, |this, cx| this.pointer(event, cx))
                .unwrap_or(false)
        });
        let page = div()
            .id((self.id.clone(), "scroll"))
            .size_full()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .w_full()
                    .max_w(PAGE_WIDTH)
                    .mx_auto()
                    .px(CONTENT_INSET)
                    .pt(rems(3.5))
                    .pb(rems(4.))
                    .when(!empty, |el| el.child(document)),
            );

        let mut layer = FloatingLayer::new();
        if let Some(item) = common::slot(&self.chrome.top_start, window, cx) {
            layer = layer.top_start(item);
        }
        layer = layer.top_end(
            FloatingToolbar::new((self.id.clone(), "actions"), "Actions").group(
                FloatingToolbarGroup::new().child(
                    FloatingToolbarButton::new((self.id.clone(), "copy"), "Copy")
                        .icon(if self.copied.is_some() {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                ),
            ),
        );
        if let Some(item) = common::slot(&self.chrome.top_end, window, cx) {
            layer = layer.top_end(item);
        }
        div()
            .id(self.id.clone())
            .role(Role::Document)
            .aria_label("Rendered Markdown")
            .relative()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(colors.surface.editor)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(PointerLayer::new(page, pointer).host(self.select.host.clone()))
            .child(Scrollbar::new(
                (self.id.clone(), "scrollbar"),
                self.scroll.clone(),
            ))
            .when(empty, |el| {
                el.child(common::message(
                    "Nothing to show",
                    "This file has no visible Markdown.",
                    cx,
                ))
            })
            .child(layer)
    }
}
